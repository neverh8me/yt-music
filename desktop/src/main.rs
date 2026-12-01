//! YT Music — native desktop UI prototype: one process, no WebView.
//! Slint UI + rodio/symphonia playback on top of the app's own Rust core
//! (search and stream resolving are the same modules the Tauri app uses).
//!
//! `yt-music-native --measure <query> [png]` runs headless: it searches, loads the covers,
//! renders the real window off-screen (software renderer), resolves and decodes 15 s of the
//! first song without opening an audio device, then waits 15 s so RAM can be sampled.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Shared with the Tauri app (src-tauri/src), compiled here without Tauri.
#[allow(dead_code, unused_imports)]
#[path = "../../src-tauri/src/account.rs"]
mod account;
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

mod audio;

use anyhow::{Context, Result, bail};
use models::Track;
use slint::{Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

slint::include_modules!();

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36";
/// Covers are kept at list size, not the 500+ px YouTube serves.
const COVER_PX: u32 = 96;

struct App {
    yt: yt::Yt,
    http: reqwest::Client,
    /// The tracks shown in the list, in row order.
    results: Mutex<Vec<Track>>,
}

fn main() -> Result<()> {
    let rt = tokio::runtime::Runtime::new()?;
    let _guard = rt.enter();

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
        results: Mutex::new(Vec::new()),
    });

    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--measure") {
        let q = args.get(2).context("--measure <query> [out.png]")?;
        return measure(&rt, &app, q, args.get(3).map(PathBuf::from));
    }
    run_ui(app)
}

fn fmt_time(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

fn subtitle(t: &Track) -> String {
    t.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
}

fn row(t: &Track) -> TrackRow {
    TrackRow {
        id: t.id.as_str().into(),
        title: t.title.as_str().into(),
        subtitle: subtitle(t).into(),
        duration: t.duration.map(|d| fmt_time(d as u64)).unwrap_or_default().into(),
        cover: Image::default(),
    }
}

async fn search(app: &App, q: &str) -> Result<Vec<Track>> {
    let r = app.yt.search(q).await?;
    Ok(r.tracks.into_iter().chain(r.videos).collect())
}

/// Download a cover and shrink it to list size (the pixel buffer is Send; `Image` is not).
async fn cover(http: &reqwest::Client, url: &str) -> Result<SharedPixelBuffer<Rgba8Pixel>> {
    let bytes = http.get(url).send().await?.error_for_status()?.bytes().await?;
    let img = image::load_from_memory(&bytes)?.resize_to_fill(COVER_PX, COVER_PX, image::imageops::FilterType::Triangle).to_rgba8();
    Ok(SharedPixelBuffer::clone_from_slice(img.as_raw(), img.width(), img.height()))
}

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

fn run_ui(app: Arc<App>) -> Result<()> {
    // Software renderer: no GPU context (OpenGL/D3D drivers alone cost tens of MB per process).
    slint::BackendSelector::new().renderer_name("software".into()).select()?;
    let ui = AppWindow::new()?;
    let audio = audio::Audio::open().context("no audio output device")?;
    let player = audio.player.clone();

    let weak = ui.as_weak();
    let a = app.clone();
    ui.on_search(move |q| {
        let (weak, app) = (weak.clone(), a.clone());
        if let Some(ui) = weak.upgrade() {
            ui.set_status("Searching…".into());
        }
        tokio::spawn(async move {
            let tracks = match search(&app, &q).await {
                Ok(t) => t,
                Err(e) => {
                    let msg: SharedString = format!("Search failed: {e:#}").into();
                    let _ = weak.upgrade_in_event_loop(move |ui| ui.set_status(msg));
                    return;
                }
            };
            let covers: Vec<(usize, String, String)> =
                tracks.iter().enumerate().filter_map(|(i, t)| Some((i, t.id.clone(), t.cover.clone()?))).collect();
            *app.results.lock().unwrap() = tracks.clone();
            let _ = weak.upgrade_in_event_loop(move |ui| {
                let rows: Vec<TrackRow> = tracks.iter().map(row).collect();
                ui.set_status(if rows.is_empty() { "Nothing found".into() } else { SharedString::default() });
                ui.set_tracks(ModelRc::new(VecModel::from(rows)));
            });
            for (i, id, url) in covers {
                let (weak, http) = (weak.clone(), app.http.clone());
                tokio::spawn(async move {
                    let Ok(buf) = cover(&http, &url).await else { return };
                    let _ = weak.upgrade_in_event_loop(move |ui| {
                        let model = ui.get_tracks();
                        // A newer search may have replaced the list meanwhile.
                        if let Some(mut r) = model.row_data(i).filter(|r| r.id == id) {
                            r.cover = Image::from_rgba8(buf);
                            model.set_row_data(i, r);
                        }
                    });
                });
            }
        });
    });

    let weak = ui.as_weak();
    let (a, p) = (app.clone(), player.clone());
    ui.on_play(move |i| {
        let Some(t) = a.results.lock().unwrap().get(i as usize).cloned() else { return };
        let Some(ui) = weak.upgrade() else { return };
        if let Some(r) = ui.get_tracks().row_data(i as usize) {
            ui.set_now_cover(r.cover);
        }
        ui.set_now_title(t.title.as_str().into());
        ui.set_now_artist(subtitle(&t).into());
        ui.set_duration(t.duration.unwrap_or(0) as f32);
        ui.set_duration_text(fmt_time(t.duration.unwrap_or(0) as u64).into());
        ui.set_position(0.0);
        ui.set_status("Loading…".into());
        let (weak, app, player) = (weak.clone(), a.clone(), p.clone());
        tokio::spawn(async move {
            let msg: SharedString = match open_stream(&app, &t.id).await {
                Ok(dec) => {
                    audio::play_now(&player, dec);
                    SharedString::default()
                }
                Err(e) => format!("Can't play: {e:#}").into(),
            };
            let _ = weak.upgrade_in_event_loop(move |ui| ui.set_status(msg));
        });
    });

    let p = player.clone();
    ui.on_toggle(move || if p.is_paused() { p.play() } else { p.pause() });

    let p = player.clone();
    ui.on_seek(move |secs| {
        let p = p.clone();
        // try_seek waits for the audio thread, which may wait for the download: keep it off the UI thread.
        tokio::task::spawn_blocking(move || {
            if let Err(e) = p.try_seek(Duration::from_secs_f32(secs.max(0.0))) {
                eprintln!("seek failed: {e}");
            }
        });
    });

    // Position and play state; ticks only while the window is open.
    let timer = slint::Timer::default();
    let weak = ui.as_weak();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(500), move || {
        let Some(ui) = weak.upgrade() else { return };
        let playing = !player.empty() && !player.is_paused();
        ui.set_playing(playing);
        if playing {
            let pos = player.get_pos().as_secs_f32();
            ui.set_position(pos);
            ui.set_position_text(fmt_time(pos as u64).into());
        }
    });

    ui.run()?;
    drop(audio);
    Ok(())
}

/// Headless platform for `--measure`: the real window tree, drawn by the software renderer
/// into a pixel buffer instead of an OS window.
struct Headless(std::rc::Rc<slint::platform::software_renderer::MinimalSoftwareWindow>);

impl slint::platform::Platform for Headless {
    fn create_window_adapter(&self) -> Result<std::rc::Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
}

fn measure(rt: &tokio::runtime::Runtime, app: &Arc<App>, q: &str, png: Option<PathBuf>) -> Result<()> {
    use slint::platform::software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType};
    let (w, h) = (1000u32, 680u32);
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Headless(window.clone()))).map_err(|e| anyhow::anyhow!("{e:?}"))?;
    window.set_size(slint::PhysicalSize::new(w, h));
    let ui = AppWindow::new()?;
    ui.show()?;

    let t0 = std::time::Instant::now();
    let tracks = rt.block_on(search(app, q))?;
    println!("search: {} results in {:?}", tracks.len(), t0.elapsed());
    let t0 = std::time::Instant::now();
    let covers = rt.block_on(futures_util::future::join_all(
        tracks.iter().map(|t| async { cover(&app.http, t.cover.as_deref()?).await.ok() }),
    ));
    println!("covers: {} loaded in {:?}", covers.iter().flatten().count(), t0.elapsed());
    let rows: Vec<TrackRow> = tracks
        .iter()
        .zip(covers)
        .map(|(t, c)| TrackRow { cover: c.map(Image::from_rgba8).unwrap_or_default(), ..row(t) })
        .collect();
    let first = tracks.first().context("no results")?;
    ui.set_now_title(first.title.as_str().into());
    ui.set_now_artist(subtitle(first).into());
    ui.set_now_cover(rows[0].cover.clone());
    ui.set_duration(first.duration.unwrap_or(0) as f32);
    ui.set_duration_text(fmt_time(first.duration.unwrap_or(0) as u64).into());
    ui.set_position_text("0:15".into());
    ui.set_position(15.0);
    ui.set_playing(true);
    ui.set_tracks(ModelRc::new(VecModel::from(rows)));

    let mut frame = vec![PremultipliedRgbaColor::default(); (w * h) as usize];
    slint::platform::update_timers_and_animations();
    let drawn = window.draw_if_needed(|r| {
        r.render(&mut frame, w as usize);
    });
    println!("rendered: {drawn}");
    if let Some(path) = png {
        let raw: Vec<u8> = frame.iter().flat_map(|p| [p.red, p.green, p.blue, p.alpha]).collect();
        image::RgbaImage::from_raw(w, h, raw).context("frame")?.save(&path)?;
        println!("frame saved to {}", path.display());
    }

    let t0 = std::time::Instant::now();
    let mut dec = rt.block_on(open_stream(app, &first.id))?;
    println!("stream: decoder ready in {:?}", t0.elapsed());
    let t0 = std::time::Instant::now();
    let samples = audio::decode_for(&mut dec, 15);
    println!("decode: {samples} samples (15 s) in {:?}", t0.elapsed());
    // Keep the list, covers and stream buffer alive while RAM is sampled from outside.
    println!("READY");
    std::thread::sleep(Duration::from_secs(15));
    drop(ui);
    Ok(())
}
