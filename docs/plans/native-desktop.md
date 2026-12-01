# Native desktop UI (no WebView)

Goal: on desktop YT Music is **one process** with **low RAM**. Today a Windows install runs the
Rust process (~23 MB) plus WebView2's own group of 7 processes (~190 MB). WebView2 is
multi-process by design (browser, GPU, renderer, utility, crashpad…), so no tuning gets it to one
process. Android keeps the current Tauri/WebView app.

Prototype: [`desktop/`](../../desktop) (`yt-music-native`). Measurements: see the end.

**Hard rule: the design stays exactly as it is today (1:1).** The native window copies the web UI
with the same sizes, colours, spacing, fonts, icons and texts, at every window size; see
"Design parity" below for how that is checked.

## What is reused

The Rust core is mostly Tauri-free already.

| Module (`src-tauri/src`) | Tauri? | In the native app |
|---|---|---|
| `yt.rs`, `models.rs`, `account.rs`, `secrets.rs`, `secure_store.rs`, `ytdlp.rs` | no | used as-is (the prototype compiles them via `#[path]`) |
| `jsplayer.rs` (challenge solver) | small hook | webview runner is `cfg(not(ytm_native))`; native always uses QuickJS (cached per player id, so only the first solve is slow) |
| `db.rs`, `player.rs` (queue), `lyrics.rs`, `recommend.rs`, `color.rs`, `share.rs`, `vault.rs`, `state.rs` | no | reusable as-is |
| `downloads.rs`, `integrations.rs` (Discord, hotkeys) | `AppHandle`/`emit` for progress | replace `emit` with a channel/callback |
| `playback.rs` | Tauri commands + events | the logic moves to a plain `Player` service the UI calls directly |
| `media.rs` (Windows SMTC via souvlaki) | `AppHandle` | keep souvlaki, drive it from the native player |
| `auth.rs` (Google sign-in) | opens a webview window | see risks |
| `update.rs` | `tauri-plugin-updater` | see risks |
| `server.rs` (local axum server for `<audio>`) | no | **not needed**: native playback reads streams directly |
| `commands.rs` | Tauri commands | dropped; the UI calls the core functions |

## Choices

**UI: Slint 1.19** (winit backend, software renderer).
- One process; with the software renderer there is no GPU context at all (OpenGL/D3D drivers alone
  add tens of MB to a process). The femtovg/Skia renderers stay available if animations need them.
- Retained mode: only changed regions are redrawn, idle CPU ≈ 0 (egui redraws the whole frame on
  every event and needs a GPU context; iced 0.14 is wgpu-first and its API still changes a lot).
- Declarative `.slint` markup with CSS-like properties (radius, clip, borders, gradients, shadows,
  animations, absolute positioning): the current design can be copied number for number, which is
  what the 1:1 rule needs (egui and iced draw their own widget look and would need a renderer of
  their own to match).
- The software renderer draws SVG icons and the Geist variable font itself, so `ui/icons.js` and
  `ui/fonts` are used directly (exported by `desktop/tools/gen-assets.mjs`).
- Windows, macOS, Linux from one code base. License: Slint is GPLv3 / royalty-free / commercial;
  YT Music is GPL-3.0, so the GPL option fits.

**Audio: rodio 0.23 + symphonia (AAC, isomp4)**, output via cpal (WASAPI / CoreAudio / ALSA-Pulse).
- The app already resolves `itag 140` AAC-in-MP4 streams; symphonia decodes them in pure Rust.
- HTTP: the stream is downloaded in 4 MiB ranges (googlevideo throttles open-ended ranges, same as
  `server.rs`) into an in-memory buffer the decoder reads; seeking works once the bytes are there.
- Gapless: rodio's player plays appended sources back to back, and the decoder is opened with
  symphonia's gapless mode (trims encoder delay/padding where the container signals it; still to
  verify on YouTube's DASH m4a files). Next-track = append the prefetched next decoder before the
  current one ends.
- **Gap: Opus.** Offline downloads default to Opus (`.webm`); symphonia has no Opus decoder.
  Options: download AAC for desktop, or add libopus (`opus`/`audiopus` crates, C build) for
  `.webm` files. Decision needed before Phase 3.

## Phases

1. **Prototype** (this branch): the window shell (title bar, sidebar, capsule, volume bubble,
   background light) and the search page, 1:1 with the web UI; playback with play/pause/seek/
   next; headless `--measure` mode for RAM numbers and the parity check.
2. **Core split**: move the Tauri-free modules into a `ytm-core` crate used by both `src-tauri`
   and `desktop` (replaces the `#[path]` includes); turn `playback.rs` into a UI-agnostic service
   with a channel for events (now-playing, position, queue).
3. **Feature parity**, every screen 1:1 and checked with the parity tool: home, album/artist/playlist pages, library (likes, playlists, history),
   queue + gapless next, lyrics, downloads + offline, settings, i18n (uk/en/ru), light theme,
   equalizer (rodio filters), sleep timer, Discord presence, media keys/SMTC (souvlaki), tray.
4. **Ship**: self-update, installer, CI job for `yt-music-native` on Windows (then macOS/Linux),
   switch the desktop release asset over once parity is reached.

## Risks

- **Google sign-in** needs a browser only during login. Plan: open the system browser on a
  loopback-redirect page or show a one-off login window (a WebView2/WKWebView created only for
  login and destroyed after — the extra processes live for a minute, not all the time). Cookies
  are then stored by `account.rs`/`secure_store.rs` as today.
- **Self-update without `tauri-plugin-updater`**: keep the same `latest.json` + minisign signature
  format; download, verify with `minisign-verify`, swap the exe (rename running exe, write new,
  restart) — the `self-replace` crate does the Windows part. Existing Tauri installs need one last
  Tauri update that installs the native build.
- **Media keys / SMTC**: souvlaki is already a dependency on Windows; on Windows it needs an HWND
  (`winit`'s raw window handle from Slint), on Linux MPRIS (D-Bus), on macOS
  MPNowPlayingInfoCenter. souvlaki 0.9 covers all three.
- **Text rendering**: Chromium on Windows draws light-on-dark text with more contrast than Slint's
  rasterizer, so the same weight looks thinner natively. The prototype compensates with
  calibrated weights (400→460, 500→600, 600→670; the variable font allows it), chosen by
  comparing ink density with the web UI. The exact fix would be Slint's Skia renderer
  (`renderer-skia-software`, the rasterizer Chromium uses) at the cost of binary size and some
  RAM: to try once a visible window can be tested. Also to check on a scaled screen (125–150%).
- **Look**: the web UI already has no live blur (`--blur: none`, solid `--surface-dense`), so
  nothing in the current design is out of Slint's reach. Colour emoji (🦀) render via the system
  font, as in the web UI.
- **Accessibility**: Slint exposes AccessKit; check screen readers on the custom widgets.
- **QuickJS solver**: first signed-in (18+) solve takes seconds (parsing the 2.5 MB player);
  cached afterwards, same as the Tauri app's test path.

## Design parity

`desktop/tools/parity/compare.ps1` renders both UIs with the same made-up data (the README
screenshot data: `desktop/tools/parity/mock-tauri.js` for the web UI, `desktop/src/mock.rs` for
the native one), hidden (headless Edge, and `yt-music-native --measure @mock`), at 1440×900,
1280×800 (the default window) and 1000×700 (icon-only sidebar), and diffs them pixel by pixel.
Sizes come from the computed styles of the web UI (the script also saves them as JSON).

| Window | Pixels that differ by more than 24/255 |
|---|---|
| 1440×900 | 2.2% |
| 1280×800 | 2.6% |
| 1000×700 | 1.6% |

What's left is glyph edges (two different text rasterizers) and the playing row's equalizer bars
(animated in both apps; the web screenshot harness turns animations off). Layout, colours,
covers, icons, borders, the capsule and the background light match pixel for pixel.

Web UI (left) and native (right), 1280×800:

| Web (WebView2) | Native (Slint) |
|---|---|
| ![web](native-desktop-web.png) | ![native](native-desktop-prototype.png) |

Diff (red = differs): ![diff](native-desktop-diff.png)

## Prototype measurements

`desktop/measure.ps1` runs `yt-music-native --measure <query>` hidden: a real search, the whole
search page with its covers (loaded at display size × screen scale), the real window tree drawn
by the software renderer into an off-screen buffer, then the first song resolved and 15 s of AAC
decoded without an audio device. RAM is sampled after that, with the page, covers and the song
buffer still alive. Windows 11, release build, scale 100%, 2026-12-02:

| Query | Songs / covers | Processes | Working set | Private |
|---|---|---|---|---|
| daft punk | 20 / 71 | **1** (no children) | 51.1 MB | 34.8 MB |
| okean elzy | 20 / 57 | **1** (no children) | 43.3 MB | 27.0 MB |

Today's Tauri app (owner's numbers): 1 + 7 WebView2 processes, ~23 MB + ~190 MB.

**Not measured** (would need a visible window or sound on the owner's PC): the OS window and its
softbuffer surface (~4 MB at 1280×800), the WASAPI output stream, and the interactive window in
general. Expect a few MB more than the table; to check, run `cargo run --release` in `desktop/`
and look at Task Manager.

Other numbers from the same runs: search ~0.7 s, all covers ~0.6 s, stream ready to decode
0.25–0.35 s after the click, 15 s of AAC decoded in ~13 ms. Binary: 20 MB (not yet trimmed).

## Prototype: what works, what doesn't

Works: the shell 1:1 with the web UI (custom title bar with drag/minimize/maximize/close, sidebar
in both widths, search field with Ctrl+K, capsule player, volume bubble, background light from
the cover colour, toasts), the search page (top result, songs, other songs, videos, artists,
albums, playlists), click to play, play/pause, prev/next within the list, the next song when one
ends, seek on the capsule line, volume. Texts in en/uk/ru from `ui/i18n.js` (`YTM_LANG`).
Run: `cd desktop && cargo run --release`.

Not done: home and the other pages, the full-screen player, library (likes, playlists, history:
the sidebar shows the built-ins only), sign-in, downloads/offline (and Opus), lyrics, queue,
shuffle/repeat, context menus, settings, light theme, media keys/SMTC, tray, self-update, CI job.
The interactive window has been built but not opened on the owner's PC.
