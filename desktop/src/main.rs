//! YT Music — native desktop UI prototype: one process, no WebView.
//! Slint UI drawn 1:1 after the web UI, rodio/symphonia playback, on top of the app's own
//! Rust core (search and stream resolving are the same modules the Tauri app uses).
//!
//! `yt-music-native --measure <query|@mock> [out.png] [WxH]` runs headless: it searches
//! (`@mock`: the README screenshot data), loads the covers, renders the real window
//! off-screen, and for a real query resolves and decodes 15 s of the first song without an
//! audio device; then it waits 15 s so RAM can be sampled.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Shared with the Tauri app (src-tauri/src), compiled here without Tauri.
#[allow(dead_code, unused_imports)]
#[path = "../../src-tauri/src/account.rs"]
mod account;
#[allow(dead_code)]
#[path = "../../src-tauri/src/color.rs"]
mod color;
// only for yt.rs's own tests, until the library (phase 3) needs them
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../src-tauri/src/db.rs"]
mod db;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../src-tauri/src/share.rs"]
mod share;
#[allow(dead_code, unused_imports)]
#[path = "../../src-tauri/src/jsplayer.rs"]
mod jsplayer;
#[allow(dead_code, unused_imports)]
#[path = "../../src-tauri/src/models.rs"]
mod models;
#[allow(dead_code, unused_imports)]
#[path = "../../src-tauri/src/secrets.rs"]
mod secrets;
#[allow(dead_code, unused_imports)]
#[path = "../../src-tauri/src/secure_store.rs"]
mod secure_store;
#[allow(dead_code, unused_imports)]
#[path = "../../src-tauri/src/yt.rs"]
mod yt;
#[allow(dead_code, unused_imports)]
#[path = "../../src-tauri/src/ytdlp.rs"]
mod ytdlp;

mod ambient;
mod audio;
mod i18n;
mod mock;

use anyhow::{Context, Result, bail};
use models::{SearchResults, Track};
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

slint::include_modules!();

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36";
/// Cover sizes as displayed (logical px); loaded at that × the screen scale, no larger.
const ROW_PX: f32 = 40.0;
const RAIL_PX: f32 = 44.0;
const TOP_PX: f32 = 112.0;
/// cards are 184–260 px wide depending on the window
const CARD_PX: f32 = 240.0;
/// mock_tauri.js cover_color
const MOCK_TINT: [u8; 3] = [0x7a, 0x3c, 0xff];

struct App {
    yt: yt::Yt,
    http: reqwest::Client,
    i18n: i18n::I18n,
    /// `--measure @mock`: the screenshot harness's data, liked and downloaded marks included
    mock: bool,
    /// The lists on the page, as the UI shows them: top songs, the other songs, videos.
    lists: Mutex<[Vec<Track>; 3]>,
    /// What plays: (list, index)
    now: Mutex<Option<(usize, usize)>>,
    /// A stream is being resolved/opened (the player is empty but not finished).
    loading: AtomicBool,
}

/// Where a loaded cover goes.
enum Slot {
    Track(String),
    Card(String),
    Top,
}

struct CoverJob {
    slot: Slot,
    url: String,
    px: u32,
}

fn main() -> Result<()> {
    let rt = tokio::runtime::Runtime::new()?;
    let _guard = rt.enter();
    let args: Vec<String> = std::env::args().collect();
    let measuring = args.get(1).map(String::as_str) == Some("--measure");

    // Own data dir: the prototype must not touch the real app's library or session.
    // shortcut: LOCALAPPDATA or the temp dir; use the platform data dir when this becomes the app.
    let data_dir = std::env::var_os("YTUBEM_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("YT Music Native")))
        .unwrap_or_else(|| std::env::temp_dir().join("yt-music-native"));
    std::fs::create_dir_all(&data_dir)?;
    let key = secrets::get_or_create(&data_dir, "native-session", None)?;
    let app = Arc::new(App {
        yt: yt::Yt::new(data_dir.join("rustypipe"), data_dir.join("bin"), &key)?,
        http: reqwest::Client::builder().user_agent(UA).connect_timeout(Duration::from_secs(10)).build()?,
        i18n: i18n::I18n::new(),
        mock: measuring && args.get(2).map(String::as_str) == Some("@mock"),
        lists: Mutex::new([vec![], vec![], vec![]]),
        now: Mutex::new(None),
        loading: AtomicBool::new(false),
    });

    if measuring {
        let q = args.get(2).context("--measure <query|@mock> [out.png] [WxH]")?;
        let size = args.get(4).and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
        return measure(&rt, &app, q, args.get(3).map(PathBuf::from), size.unwrap_or((1440, 900)));
    }
    run_ui(app)
}

// ------------------------------------------------------------ data → UI rows

fn fmt_time(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

fn artist_names(t: &Track) -> String {
    t.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
}

/// app.js `thumb`: ask Google's image hosts for the size we show.
fn thumb(url: &str, px: u32) -> String {
    if (url.contains("googleusercontent.com") || url.contains("ggpht.com"))
        && let Some(eq) = url.rfind('=')
        && !url[eq..].contains('/')
        && url[eq + 1..].starts_with('w')
    {
        return format!("{}=w{px}-h{px}-l90-rj", &url[..eq]);
    }
    url.to_string()
}

fn track_row(app: &App, t: &Track, plays_col: bool) -> TrackRow {
    let album = if plays_col {
        t.plays.map(|n| app.i18n.t_with("tr.plays", "n", &app.i18n.compact(n))).unwrap_or_default()
    } else {
        t.album.as_ref().map(|a| a.name.clone()).unwrap_or_default()
    };
    TrackRow {
        id: t.id.as_str().into(),
        title: t.title.as_str().into(),
        artist: artist_names(t).into(),
        album: album.into(),
        duration: t.duration.map(|d| fmt_time(d as u64)).unwrap_or_default().into(),
        cover: Image::default(),
        liked: app.mock && mock::liked(&t.id),
        downloaded: app.mock && mock::downloaded(&t.id),
    }
}

fn card(id: &str, title: &str, sub: String, round: bool) -> Card {
    Card { id: id.into(), title: title.into(), sub: sub.into(), cover: Image::default(), has_cover: false, round }
}

/// Fill the search page; returns the covers still to load.
fn show_results(ui: &AppWindow, app: &App, q: &str, r: SearchResults) -> Vec<CoverJob> {
    let i = &app.i18n;
    let scale = ui.window().scale_factor();
    let mut jobs = Vec::new();
    let mut job = |slot: Slot, url: &Option<String>, px: f32| {
        if let Some(u) = url {
            jobs.push(CoverJob { slot, url: u.clone(), px: (px * scale).ceil() as u32 });
        }
    };
    let top: Vec<Track> = r.tracks.into_iter().take(20).collect();
    let has_top = !r.artists.is_empty();
    let (first, rest) = if has_top { top.split_at(top.len().min(5)) } else { (&top[..0], &top[..]) };
    for t in top.iter().chain(&r.videos) {
        job(Slot::Track(t.id.clone()), &t.cover, ROW_PX);
    }
    let rows = |ts: &[Track], plays: bool| ModelRc::new(VecModel::from(ts.iter().map(|t| track_row(app, t, plays)).collect::<Vec<_>>()));
    ui.set_top_tracks(rows(first, false));
    ui.set_rest_tracks(rows(rest, false));
    ui.set_videos(rows(&r.videos, true));

    let artist_sub = |a: &models::ArtistCard| a.subscribers.map(|n| i.t_with("subscribers", "n", &i.compact(n))).unwrap_or_else(|| i.t("kind.artist"));
    ui.set_has_top(has_top);
    if let Some(a) = r.artists.first() {
        ui.set_top(card(&a.id, &a.name, String::new(), true));
        job(Slot::Top, &a.cover, TOP_PX);
    }
    let cards = |v: Vec<Card>| ModelRc::new(VecModel::from(v));
    for a in &r.artists {
        job(Slot::Card(a.id.clone()), &a.cover, CARD_PX);
    }
    for a in &r.albums {
        job(Slot::Card(a.id.clone()), &a.cover, CARD_PX);
    }
    for p in &r.playlists {
        job(Slot::Card(p.id.clone()), &p.cover, CARD_PX);
    }
    ui.set_artists(cards(r.artists.iter().map(|a| card(&a.id, &a.name, artist_sub(a), true)).collect()));
    ui.set_albums(cards(
        r.albums
            .iter()
            .map(|a| {
                let kind = if a.kind.is_empty() { String::new() } else { i.t(&format!("kind.{}", a.kind)) };
                let names = a.artists.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(", ");
                let sub = [a.year.map(|y| y.to_string()).unwrap_or_default(), kind, names].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                card(&a.id, &a.title, sub, false)
            })
            .collect(),
    ));
    ui.set_playlists(cards(
        r.playlists
            .iter()
            .map(|p| {
                let sub = p.author.clone().unwrap_or_else(|| p.count.map(|n| i.tn("tracks", n)).unwrap_or_else(|| i.t("kind.playlist")));
                card(&p.id, &p.title, sub, false)
            })
            .collect(),
    ));
    let empty = top.is_empty() && r.videos.is_empty() && r.artists.is_empty() && r.albums.is_empty() && r.playlists.is_empty();
    ui.set_heading(i.t_with("search.results", "q", q).into());
    ui.set_page(if empty { 3 } else { 2 });
    *app.lists.lock().unwrap() = [first.to_vec(), rest.to_vec(), r.videos];
    jobs
}

fn set_cover(ui: &AppWindow, slot: &Slot, img: Image) {
    match slot {
        Slot::Track(id) => {
            for m in [ui.get_top_tracks(), ui.get_rest_tracks(), ui.get_videos()] {
                for i in 0..m.row_count() {
                    if let Some(mut r) = m.row_data(i).filter(|r| r.id == id.as_str()) {
                        r.cover = img.clone();
                        m.set_row_data(i, r);
                    }
                }
            }
        }
        Slot::Card(id) => {
            for m in [ui.get_artists(), ui.get_albums(), ui.get_playlists()] {
                for i in 0..m.row_count() {
                    if let Some(mut c) = m.row_data(i).filter(|c| c.id == id.as_str()) {
                        c.cover = img.clone();
                        c.has_cover = true;
                        m.set_row_data(i, c);
                    }
                }
            }
        }
        Slot::Top => {
            let mut c = ui.get_top();
            c.cover = img;
            c.has_cover = true;
            ui.set_top(c);
        }
    }
}

/// Download a cover and shrink it (the pixel buffer is Send; `Image` is not).
async fn load_cover(http: &reqwest::Client, url: &str, px: u32) -> Result<SharedPixelBuffer<Rgba8Pixel>> {
    if let Some(i) = url.strip_prefix("mock:") {
        return Ok(mock::cover_pixels(i.parse()?, px));
    }
    let bytes = http.get(thumb(url, px)).send().await?.error_for_status()?.bytes().await?;
    let img = image::load_from_memory(&bytes)?.resize_to_fill(px, px, image::imageops::FilterType::Triangle).to_rgba8();
    Ok(SharedPixelBuffer::clone_from_slice(img.as_raw(), img.width(), img.height()))
}

/// The cover's colour (color.rs, as the Tauri app's `cover_color`) for the ambient light.
async fn tint_of(http: &reqwest::Client, url: &str) -> Result<[u8; 3]> {
    if url.starts_with("mock:") {
        return Ok(MOCK_TINT);
    }
    let bytes = http.get(thumb(url, 120)).send().await?.error_for_status()?.bytes().await?;
    let hex = tokio::task::spawn_blocking(move || color::dominant(&bytes)).await??;
    ambient::parse_hex(&hex).context("bad colour")
}

/// Texts, the sidebar and the default light: everything that doesn't come from a search.
fn setup(ui: &AppWindow, app: &App) {
    let i = &app.i18n;
    let tr = ui.global::<Tr>();
    tr.set_search_ph(i.t("top.searchPh").into());
    tr.set_nav_home(i.t("nav.homeBtn").into());
    tr.set_nav_search(i.t("nav.search").into());
    tr.set_nav_library(i.t("nav.library").into());
    tr.set_rail_yours(i.t("rail.yours").into());
    tr.set_lib_yt(i.t("lib.yt").into());
    tr.set_search_title(i.t("search.title").into());
    tr.set_search_hint(i.t("search.hint").into());
    tr.set_search_songs(i.t("search.songs").into());
    tr.set_search_videos(i.t("search.videos").into());
    tr.set_search_artists(i.t("search.artists").into());
    tr.set_search_albums(i.t("search.albums").into());
    tr.set_search_playlists(i.t("search.playlists").into());
    tr.set_search_none(i.t("search.none").into());
    tr.set_kind_artist(i.t("kind.artist").into());

    // shortcut: the library isn't wired yet (no DB); the built-ins show 0 outside @mock.
    let (liked, offline) = if app.mock { (14, 3) } else { (0, 0) };
    let tile = |n: i32, title: &str, sub: String| RailItem { title: title.into(), sub: sub.into(), cover: Image::default(), has_cover: false, tile: n };
    let with_cover = |c: usize, title: &str, sub: String| RailItem {
        title: title.into(),
        sub: sub.into(),
        cover: Image::from_rgba8(mock::cover_pixels(c, (RAIL_PX * ui.window().scale_factor()).ceil() as u32)),
        has_cover: true,
        tile: 0,
    };
    let mut items = vec![
        tile(1, &i.t("lib.liked"), format!("{} · {}", i.t("lib.playlist"), i.tn("tracks", liked))),
        tile(2, &i.t("lib.downloads"), format!("{} · {}", i.t("lib.offline"), i.tn("tracks", offline))),
        tile(3, &i.t("lib.history"), i.t("lib.historySub")),
    ];
    let mut yt_items = vec![];
    if app.mock {
        items.push(with_cover(4, "Night Drive", format!("{} · {}", i.t("lib.playlist"), i.tn("tracks", 24))));
        items.push(with_cover(2, "Morning Run", format!("{} · {}", i.t("lib.playlist"), i.tn("tracks", 18))));
        yt_items.push(with_cover(10, "Daily Mix", "YouTube Music".into()));
        yt_items.push(with_cover(11, "Chill Mornings", "YouTube Music".into()));
        ui.set_account_letter("A".into());
    }
    ui.set_rail_items(ModelRc::new(VecModel::from(items)));
    ui.set_rail_yt_items(ModelRc::new(VecModel::from(yt_items)));
    ui.set_ambient(Image::from_rgb8(ambient::render(ambient::DEFAULT_TINT)));
    // YTM_WEIGHTS=regular,medium,semibold,bold: for calibrating against the web UI
    if let Ok(w) = std::env::var("YTM_WEIGHTS") {
        let v: Vec<i32> = w.split(',').filter_map(|x| x.parse().ok()).collect();
        if let [r, m, s, b] = v[..] {
            let g = ui.global::<Weight>();
            g.set_regular(r);
            g.set_medium(m);
            g.set_semibold(s);
            g.set_bold(b);
        }
    }
}

/// Show `t` in the capsule and mark its row.
fn show_now(ui: &AppWindow, app: &App, t: &Track) {
    let cover = [ui.get_top_tracks(), ui.get_rest_tracks(), ui.get_videos()]
        .iter()
        .find_map(|m| m.iter().find(|r| r.id == t.id.as_str()).map(|r| r.cover));
    ui.set_has_now(true);
    ui.set_playing_id(t.id.as_str().into());
    ui.set_now_title(t.title.as_str().into());
    ui.set_now_artist(artist_names(t).into());
    ui.set_now_liked(app.mock && mock::liked(&t.id));
    ui.set_now_cover(cover.unwrap_or_default());
    ui.set_progress(0.0);
}

// ------------------------------------------------------------ the window

/// Resolve an AAC stream, start downloading it and open a decoder (blocking until the header is in).
async fn open_stream(app: &App, id: &str) -> Result<rodio::Decoder<audio::StreamBuf>> {
    let info = app.yt.stream(id, yt::Codec::Aac).await?;
    if info.codec != yt::Codec::Aac {
        bail!("no AAC stream for {id} (got {}); Opus playback is not in the prototype", info.mime);
    }
    let len = info
        .size
        .or_else(|| yt::url_param(&info.url, "clen").and_then(|c| c.parse().ok()))
        .context("stream size unknown")?;
    let src = audio::StreamBuf::fetch(app.http.clone(), info.url, len);
    tokio::task::spawn_blocking(move || audio::decoder(src)).await?
}

fn toast(ui: &AppWindow, msg: String) {
    ui.set_toast(msg.into());
    let weak = ui.as_weak();
    slint::Timer::single_shot(Duration::from_millis(3000), move || {
        if let Some(ui) = weak.upgrade() {
            ui.set_toast(SharedString::default());
        }
    });
}

fn play(ui: &AppWindow, app: &Arc<App>, player: &Arc<rodio::Player>, list: usize, idx: usize) {
    let Some(t) = app.lists.lock().unwrap().get(list).and_then(|l| l.get(idx)).cloned() else { return };
    *app.now.lock().unwrap() = Some((list, idx));
    show_now(ui, app, &t);
    ui.set_playing(false);
    app.loading.store(true, Ordering::Relaxed);
    player.clear();
    let (weak, app, player) = (ui.as_weak(), app.clone(), player.clone());
    let (weak2, app2, cover) = (weak.clone(), app.clone(), t.cover.clone());
    tokio::spawn(async move {
        if let Some(url) = &cover
            && let Ok(tint) = tint_of(&app2.http, url).await
        {
            let buf = ambient::render(tint);
            let _ = weak2.upgrade_in_event_loop(move |ui| ui.set_ambient(Image::from_rgb8(buf)));
        }
    });
    tokio::spawn(async move {
        let res = open_stream(&app, &t.id).await;
        // a newer click wins
        if app.now.lock().unwrap().is_some_and(|n| n != (list, idx)) {
            return;
        }
        let err = match res {
            Ok(dec) => {
                audio::play_now(&player, dec);
                None
            }
            Err(e) => Some(format!("{e:#}")),
        };
        app.loading.store(false, Ordering::Relaxed);
        let _ = weak.upgrade_in_event_loop(move |ui| match err {
            None => ui.set_playing(true),
            Some(e) => toast(&ui, e),
        });
    });
}

fn run_ui(app: Arc<App>) -> Result<()> {
    // Software renderer: no GPU context (OpenGL/D3D drivers alone cost tens of MB per process).
    slint::BackendSelector::new().renderer_name("software".into()).select()?;
    let ui = AppWindow::new()?;
    setup(&ui, &app);
    let audio = audio::Audio::open().context("no audio output device")?;
    let player = audio.player.clone();
    player.set_volume(ui.get_volume() / 100.0);

    let (weak, a) = (ui.as_weak(), app.clone());
    ui.on_search(move |q| {
        let (weak, app) = (weak.clone(), a.clone());
        if let Some(ui) = weak.upgrade() {
            ui.set_heading(app.i18n.t_with("search.results", "q", &q).into());
            ui.set_page(1);
        }
        tokio::spawn(async move {
            let r = app.yt.search(&q).await;
            let app2 = app.clone();
            let _ = weak.clone().upgrade_in_event_loop(move |ui| {
                let jobs = match r {
                    Ok(r) => show_results(&ui, &app2, &q, r),
                    Err(e) => {
                        ui.set_error_text(format!("{e:#}").into());
                        ui.set_page(4);
                        return;
                    }
                };
                for j in jobs {
                    let (weak, http) = (weak.clone(), app2.http.clone());
                    tokio::spawn(async move {
                        let Ok(buf) = load_cover(&http, &j.url, j.px).await else { return };
                        let _ = weak.upgrade_in_event_loop(move |ui| set_cover(&ui, &j.slot, Image::from_rgba8(buf)));
                    });
                }
            });
        });
    });

    let (weak, a, p) = (ui.as_weak(), app.clone(), player.clone());
    ui.on_play(move |list, idx| {
        if let Some(ui) = weak.upgrade() {
            play(&ui, &a, &p, list as usize, idx as usize);
        }
    });

    let step = {
        let (weak, a, p) = (ui.as_weak(), app.clone(), player.clone());
        move |d: isize| {
            let Some(ui) = weak.upgrade() else { return };
            let Some((list, idx)) = *a.now.lock().unwrap() else { return };
            let len = a.lists.lock().unwrap()[list].len() as isize;
            let j = idx as isize + d;
            if (0..len).contains(&j) {
                play(&ui, &a, &p, list, j as usize);
            }
        }
    };
    let s = step.clone();
    ui.on_next(move || s(1));
    let s = step.clone();
    ui.on_prev(move || s(-1));

    let (weak, a, p) = (ui.as_weak(), app.clone(), player.clone());
    ui.on_toggle(move || {
        let Some(ui) = weak.upgrade() else { return };
        if p.empty() {
            if let Some((list, idx)) = *a.now.lock().unwrap() {
                play(&ui, &a, &p, list, idx);
            }
        } else if p.is_paused() {
            p.play();
            ui.set_playing(true);
        } else {
            p.pause();
            ui.set_playing(false);
        }
    });

    let (weak, a, p) = (ui.as_weak(), app.clone(), player.clone());
    ui.on_seek(move |frac| {
        let Some(ui) = weak.upgrade() else { return };
        let Some((list, idx)) = *a.now.lock().unwrap() else { return };
        let dur = a.lists.lock().unwrap()[list].get(idx).and_then(|t| t.duration).unwrap_or(0) as f32;
        ui.set_progress(frac);
        let p = p.clone();
        // try_seek waits for the audio thread, which may wait for the download: keep it off the UI thread.
        tokio::task::spawn_blocking(move || {
            if let Err(e) = p.try_seek(Duration::from_secs_f32(frac * dur)) {
                eprintln!("seek failed: {e}");
            }
        });
    });

    let p = player.clone();
    ui.on_volume_changed(move |v| p.set_volume(v / 100.0));

    let weak = ui.as_weak();
    ui.on_win_min(move || {
        if let Some(ui) = weak.upgrade() {
            ui.window().set_minimized(true);
        }
    });
    let weak = ui.as_weak();
    ui.on_win_max(move || {
        if let Some(ui) = weak.upgrade() {
            let m = !ui.window().is_maximized();
            ui.window().set_maximized(m);

        }
    });
    ui.on_win_close(|| {
        let _ = slint::quit_event_loop();
    });
    let weak = ui.as_weak();
    ui.on_win_drag(move || {
        use slint::winit_030::WinitWindowAccessor;
        if let Some(ui) = weak.upgrade() {
            ui.window().with_winit_window(|w| {
                let _ = w.drag_window();
            });
        }
    });

    // Position, play state, and the next song when one ends.
    let timer = slint::Timer::default();
    let (weak, a) = (ui.as_weak(), app.clone());
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(250), move || {
        let Some(ui) = weak.upgrade() else { return };
        if a.loading.load(Ordering::Relaxed) {
            return;
        }
        if player.empty() {
            if ui.get_playing() {
                ui.set_playing(false);
                step(1); // the song ended
            }
            return;
        }
        ui.set_playing(!player.is_paused());
        let Some((list, idx)) = *a.now.lock().unwrap() else { return };
        let dur = a.lists.lock().unwrap()[list].get(idx).and_then(|t| t.duration).unwrap_or(0);
        if dur > 0 {
            ui.set_progress(player.get_pos().as_secs_f32() / dur as f32);
        }
    });

    ui.run()?;
    drop(audio);
    Ok(())
}

// ------------------------------------------------------------ --measure

/// Headless platform: the real window tree, drawn by the software renderer into a pixel
/// buffer instead of an OS window.
struct Headless(std::rc::Rc<slint::platform::software_renderer::MinimalSoftwareWindow>);

impl slint::platform::Platform for Headless {
    fn create_window_adapter(&self) -> Result<std::rc::Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
}

fn measure(rt: &tokio::runtime::Runtime, app: &Arc<App>, q: &str, png: Option<PathBuf>, (w, h): (u32, u32)) -> Result<()> {
    use slint::platform::software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType};
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Headless(window.clone()))).map_err(|e| anyhow::anyhow!("{e:?}"))?;
    window.set_size(slint::PhysicalSize::new(w, h));
    let ui = AppWindow::new()?;
    setup(&ui, app);
    ui.show()?;

    let t0 = std::time::Instant::now();
    let (shown_q, r) = if app.mock { ("neon", mock::search()) } else { (q, rt.block_on(app.yt.search(q))?) };
    ui.set_query(shown_q.into());
    println!("search: {} songs in {:?}", r.tracks.len(), t0.elapsed());
    let jobs = show_results(&ui, app, shown_q, r);
    let t0 = std::time::Instant::now();
    let covers = rt.block_on(futures_util::future::join_all(jobs.iter().map(|j| load_cover(&app.http, &j.url, j.px))));
    let mut loaded = 0;
    for (j, c) in jobs.iter().zip(covers) {
        if let Ok(buf) = c {
            set_cover(&ui, &j.slot, Image::from_rgba8(buf));
            loaded += 1;
        }
    }
    println!("covers: {loaded}/{} loaded in {:?}", jobs.len(), t0.elapsed());

    let first = app.lists.lock().unwrap().iter().flatten().next().cloned().context("no songs")?;
    *app.now.lock().unwrap() = Some((0, 0));
    show_now(&ui, app, &first);
    if let Some(url) = &first.cover {
        ui.set_ambient(Image::from_rgb8(ambient::render(rt.block_on(tint_of(&app.http, url)).unwrap_or(ambient::DEFAULT_TINT))));
    }
    if app.mock {
        ui.set_volume(70.0);
    }

    let mut frame = vec![PremultipliedRgbaColor::default(); (w * h) as usize];
    slint::platform::update_timers_and_animations();
    window.draw_if_needed(|r| {
        r.render(&mut frame, w as usize);
    });
    if let Some(path) = png {
        let raw: Vec<u8> = frame.iter().flat_map(|p| [p.red, p.green, p.blue, p.alpha]).collect();
        image::RgbaImage::from_raw(w, h, raw).context("frame")?.save(&path)?;
        println!("frame saved to {}", path.display());
    }

    let mut _dec = None;
    if !app.mock {
        let t0 = std::time::Instant::now();
        let mut dec = rt.block_on(open_stream(app, &first.id))?;
        println!("stream: decoder ready in {:?}", t0.elapsed());
        let t0 = std::time::Instant::now();
        let samples = audio::decode_for(&mut dec, 15);
        println!("decode: {samples} samples (15 s) in {:?}", t0.elapsed());
        _dec = Some(dec); // the song buffer stays in memory, as while playing
    }
    // Keep the page, covers and stream buffer alive while RAM is sampled from outside.
    println!("READY");
    std::thread::sleep(Duration::from_secs(15));
    drop(ui);
    Ok(())
}
