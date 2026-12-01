# Native desktop UI (no WebView)

Goal: on desktop YT Music is **one process** with **low RAM**. Today a Windows install runs the
Rust process (~23 MB) plus WebView2's own group of 7 processes (~190 MB). WebView2 is
multi-process by design (browser, GPU, renderer, utility, crashpad…), so no tuning gets it to one
process. Android keeps the current Tauri/WebView app.

Prototype: [`desktop/`](../../desktop) (`yt-music-native`). Measurements: see the end.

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
- Declarative `.slint` markup with CSS-like properties (radius, clip, gradients, animations): the
  closest of the three to the current dark theme and capsule player. `ListView` virtualizes rows.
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

1. **Prototype** (this branch): window, search, result list with covers, play/pause/seek.
   Headless `--measure` mode for RAM numbers.
2. **Core split**: move the Tauri-free modules into a `ytm-core` crate used by both `src-tauri`
   and `desktop` (replaces the `#[path]` includes); turn `playback.rs` into a UI-agnostic service
   with a channel for events (now-playing, position, queue).
3. **Feature parity**: home, album/artist/playlist pages, library (likes, playlists, history),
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
- **Look**: Slint does radius, clip, gradients, shadows and animations; it has no backdrop blur
  (the glass capsule) — use solid translucent colors instead.
- **Fonts / text**: Slint shapes text itself; Ukrainian/Cyrillic fine, emoji in titles need a
  color-emoji fallback check.
- **Accessibility**: Slint exposes AccessKit; check screen readers on the custom widgets.
- **QuickJS solver**: first signed-in (18+) solve takes seconds (parsing the 2.5 MB player);
  cached afterwards, same as the Tauri app's test path.

## Prototype measurements

`desktop/measure.ps1` runs `yt-music-native --measure <query>` hidden: search, ~40 covers
(downscaled to 96 px), the real window tree drawn by the software renderer into an off-screen
buffer, then the first song resolved and 15 s of AAC decoded without an audio device. RAM is
sampled after that, with the list, covers and the song buffer still alive.
Windows 11, release build, 2026-12-02:

| Query | Results / covers | Processes | Working set | Private |
|---|---|---|---|---|
| daft punk | 40 / 40 | **1** (no children) | 41.7 MB | 26.2 MB |
| okean elzy | 39 / 39 | **1** (no children) | 37.1 MB | 22.1 MB |

Today's Tauri app (owner's numbers): 1 + 7 WebView2 processes, ~23 MB + ~190 MB.

**Not measured** (would need a visible window or sound on the owner's PC): the OS window and its
softbuffer surface (~2.7 MB at 1000×680), the WASAPI output stream, and the interactive window
in general. Expect a few MB more than the table; to check, run
`cargo run --release` in `desktop/` and look at Task Manager.

Other numbers from the same runs: search 0.7–1.0 s, covers 0.25–1.0 s, stream ready to decode
0.35–0.7 s after the click, 15 s of AAC decoded in 13–94 ms. Binary: 19.6 MB (not yet trimmed).

![Off-screen frame from --measure](native-desktop-prototype.png)

## Prototype: what works, what doesn't

Works: search (songs + videos), list with covers, click to play, play/pause, seek (slider),
position. Run: `cd desktop && cargo run --release`.

Not done: queue/next/gapless, home and other pages, library, sign-in, downloads/offline (and
Opus), lyrics, settings, media keys/SMTC, tray, light theme, self-update, the accent color of the
slider (still the Fluent style's blue), CI job.
