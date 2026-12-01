//! Native playback: the resolved googlevideo URL is downloaded in the background in 4 MiB
//! ranges (googlevideo throttles open-ended ranges, see src-tauri/src/server.rs) into memory;
//! the decoder reads from that buffer and only waits when it gets ahead of the download.
//! AAC in MP4 is decoded by symphonia through rodio.
use anyhow::{Result, anyhow};
use rodio::{Decoder, Source};
use std::io::{Read, Seek, SeekFrom};
use std::sync::{Arc, Condvar, Mutex};

const CHUNK: u64 = 4 * 1024 * 1024;

#[derive(Default)]
struct Buf {
    data: Vec<u8>,
    done: bool,
}

/// A whole track, filling up in the background. Reads block until the bytes are there.
/// shortcut: keeps the whole track in RAM (~3–5 MB per song); fine for one track plus a
/// prefetched next one, upgrade to a ranged cache if we ever buffer more.
#[derive(Clone)]
pub struct StreamBuf {
    shared: Arc<(Mutex<Buf>, Condvar)>,
    pos: u64,
    len: u64,
}

impl StreamBuf {
    /// Start downloading `url` (`len` bytes) on the tokio runtime.
    pub fn fetch(http: reqwest::Client, url: String, len: u64) -> Self {
        let shared = Arc::new((Mutex::new(Buf { data: Vec::with_capacity(len as usize), done: false }), Condvar::new()));
        let bg = shared.clone();
        tokio::spawn(async move {
            if let Err(e) = download(&http, &url, len, &bg).await {
                eprintln!("stream download failed: {e:#}");
            }
            bg.0.lock().unwrap().done = true;
            bg.1.notify_all();
        });
        Self { shared, pos: 0, len }
    }

    pub fn len(&self) -> u64 {
        self.len
    }
}

async fn download(http: &reqwest::Client, url: &str, len: u64, shared: &(Mutex<Buf>, Condvar)) -> Result<()> {
    let mut from = 0;
    while from < len {
        let to = (from + CHUNK).min(len) - 1;
        let mut r = http.get(url).header(reqwest::header::RANGE, format!("bytes={from}-{to}")).send().await?.error_for_status()?;
        while let Some(c) = r.chunk().await? {
            shared.0.lock().unwrap().data.extend_from_slice(&c);
            shared.1.notify_all();
        }
        from = to + 1;
        if shared.0.lock().unwrap().data.len() as u64 != from {
            return Err(anyhow!("short read from googlevideo"));
        }
    }
    Ok(())
}

impl Read for StreamBuf {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let (m, cv) = &*self.shared;
        let mut b = m.lock().unwrap();
        while b.data.len() as u64 <= self.pos && !b.done {
            b = cv.wait(b).unwrap();
        }
        let start = self.pos as usize;
        if start >= b.data.len() {
            return Ok(0); // end of track, or the download failed
        }
        let n = out.len().min(b.data.len() - start);
        out[..n].copy_from_slice(&b.data[start..start + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for StreamBuf {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let p = match to {
            SeekFrom::Start(n) => n as i64,
            SeekFrom::End(d) => self.len as i64 + d,
            SeekFrom::Current(d) => self.pos as i64 + d,
        };
        if p < 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "seek before start"));
        }
        self.pos = p as u64;
        Ok(self.pos)
    }
}

/// Open a decoder on a stream. Blocks until the container header is downloaded, so call it
/// off the UI thread.
pub fn decoder(src: StreamBuf) -> Result<Decoder<StreamBuf>> {
    let len = src.len();
    Ok(Decoder::builder().with_data(src).with_byte_len(len).with_seekable(true).with_gapless(true).with_hint("m4a").build()?)
}

/// The output device and the queue of decoded tracks. rodio plays appended sources back to
/// back, which is what gapless next-track will build on.
pub struct Audio {
    // Dropping the device sink stops all sound, so it lives as long as the player.
    _sink: rodio::MixerDeviceSink,
    pub player: Arc<rodio::Player>,
}

impl Audio {
    pub fn open() -> Result<Self> {
        let sink = rodio::DeviceSinkBuilder::open_default_sink()?;
        let player = Arc::new(rodio::Player::connect_new(sink.mixer()));
        Ok(Self { _sink: sink, player })
    }
}

/// Replace whatever plays with `dec` and start it.
pub fn play_now(player: &rodio::Player, dec: Decoder<StreamBuf>) {
    player.clear();
    player.append(dec);
    player.play();
}

/// Headless check used by `--measure`: decode `secs` seconds without an output device.
pub fn decode_for(dec: &mut Decoder<StreamBuf>, secs: u64) -> usize {
    let rate = dec.sample_rate().get() as usize * dec.channels().get() as usize;
    dec.by_ref().take(rate * secs as usize).count()
}
