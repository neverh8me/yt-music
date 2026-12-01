//! Made-up data for `--measure @mock`: the same artists, titles and gradient covers as the
//! web UI's screenshot harness (README screenshots), so both UIs can be compared side by side.
use crate::models::*;

const COLORS: [(&str, &str); 12] = [
    ("#ff7a59", "#5b8cff"), ("#3ddc97", "#ff5c74"), ("#9e73ff", "#ffb547"), ("#22c1c3", "#fdbb2d"),
    ("#ff5ea8", "#5b6cff"), ("#43e97b", "#38f9d7"), ("#f857a6", "#ff5858"), ("#4facfe", "#00f2fe"),
    ("#fa709a", "#fee140"), ("#30cfd0", "#330867"), ("#a18cd1", "#fbc2eb"), ("#f6d365", "#fda085"),
];
const ARTISTS: [&str; 6] = ["Nova Lane", "The Hollow Pines", "Mira Vale", "Echo Park Kids", "Juno Reyes", "Static Bloom"];
const TITLES: [&str; 24] = [
    "Neon Afterglow", "Midnight Shift", "Without You", "Paper Planes", "Glass Houses", "Slow Burn", "Coastline",
    "Northern Lights", "Golden Hour", "Second Wind", "Velvet Sky", "Low Tide", "Wildfire", "Satellites", "Polaroid",
    "Heartbeat City", "After Rain", "Echoes", "Daydream", "Firefly", "Blue Hour", "Runaway", "Gravity", "Moonlit",
];

/// Cover `i` (referenced as a "mock:<i>" URL) drawn at `px`×`px`: the harness's SVG — a
/// diagonal two-colour gradient with a 14% white circle — rasterized directly.
pub fn cover_pixels(i: usize, px: u32) -> slint::SharedPixelBuffer<slint::Rgba8Pixel> {
    let hex = |s: &str| crate::ambient::parse_hex(s).unwrap().map(f32::from);
    let (a, b) = (hex(COLORS[i % COLORS.len()].0), hex(COLORS[i % COLORS.len()].1));
    let s = px as f32 / 544.0;
    let (cx, cy, r) = ((140 + (i * 53) % 260) as f32 * s, (160 + (i * 37) % 220) as f32 * s, (90 + (i * 17) % 80) as f32 * s);
    let mut buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(px, px);
    for (k, p) in buf.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = ((k as u32 % px) as f32 + 0.5, (k as u32 / px) as f32 + 0.5);
        let t = (x + y) / (2.0 * px as f32);
        // circle coverage with a 1 px soft edge
        let c = (r - ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() + 0.5).clamp(0.0, 1.0) * 0.14;
        let ch = |n: usize| ((a[n] + (b[n] - a[n]) * t) * (1.0 - c) + 255.0 * c).round() as u8;
        *p = slint::Rgba8Pixel { r: ch(0), g: ch(1), b: ch(2), a: 255 };
    }
    buf
}

fn cover(i: usize) -> Option<String> {
    Some(format!("mock:{i}"))
}

fn artist_ref(i: usize) -> ArtistRef {
    ArtistRef { id: Some(format!("ar{}", i % ARTISTS.len())), name: ARTISTS[i % ARTISTS.len()].into() }
}

pub fn track(i: usize) -> Track {
    Track {
        id: format!("tr{i}"),
        title: TITLES[i % TITLES.len()].into(),
        artists: vec![artist_ref(i)],
        album: Some(AlbumRef { id: format!("al{}", i % 6), name: TITLES[(i + 5) % TITLES.len()].into() }),
        duration: Some(160 + (i as u32 * 23) % 110),
        cover: cover(i),
        plays: Some(1_200_000 + i as u64 * 734_211),
    }
}

pub fn search() -> SearchResults {
    SearchResults {
        tracks: (0..12).map(track).collect(),
        videos: vec![],
        albums: (0..4)
            .map(|i| AlbumCard {
                id: format!("al{i}"),
                title: TITLES[(i + 5) % TITLES.len()].into(),
                artists: vec![artist_ref(i)],
                year: Some(2026 - (i as u16 % 4)),
                cover: cover(i + 3),
                kind: if i % 3 != 0 { "album".into() } else { "single".into() },
            })
            .collect(),
        artists: (0..3)
            .map(|i| ArtistCard { id: format!("ar{i}"), name: ARTISTS[i].into(), cover: cover(i + 7), subscribers: Some(2_400_000 - i as u64 * 310_000) })
            .collect(),
        playlists: [(3, "Neon Nights"), (4, "Synthwave Essentials")]
            .into_iter()
            .map(|(i, t)| PlaylistCard { id: format!("pl{i}"), title: t.into(), author: Some("YouTube Music".into()), cover: cover(i + 9), count: Some(40 + i as u64 * 7) })
            .collect(),
    }
}

pub fn liked(id: &str) -> bool {
    id.strip_prefix("tr").and_then(|n| n.parse::<usize>().ok()).is_some_and(|n| (2..16).contains(&n))
}

pub fn downloaded(id: &str) -> bool {
    matches!(id, "tr1" | "tr3" | "tr6")
}
