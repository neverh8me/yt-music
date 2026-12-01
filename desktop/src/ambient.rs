//! #ambient from styles.css: the cover colour as two soft radial lights at 50% opacity over
//! the background, drawn once per colour into a small image the window stretches to fit.
//! The CSS gradients are sized in % of the window, so stretching keeps their geometry.
use slint::{Rgb8Pixel, SharedPixelBuffer};

const W: u32 = 240;
const H: u32 = 150;
const BG: [f32; 3] = [5.0, 5.0, 7.0]; // --bg
/// --tint-a before a cover colour is known
pub const DEFAULT_TINT: [u8; 3] = [0x2a, 0x2a, 0x35];

pub fn render(tint: [u8; 3]) -> SharedPixelBuffer<Rgb8Pixel> {
    let mut buf = SharedPixelBuffer::<Rgb8Pixel>::new(W, H);
    let layer = |u: f32, v: f32, cx: f32, cy: f32, rx: f32, ry: f32, a: f32| {
        // radial-gradient(rx ry at cx cy, tint a, transparent 70%)
        let t = (((u - cx) / rx).powi(2) + ((v - cy) / ry).powi(2)).sqrt();
        a * (1.0 - t / 0.7).max(0.0)
    };
    for (i, px) in buf.make_mut_slice().iter_mut().enumerate() {
        let (u, v) = (((i as u32 % W) as f32 + 0.5) / W as f32, ((i as u32 / W) as f32 + 0.5) / H as f32);
        let a1 = layer(u, v, 0.12, 0.08, 0.60, 0.55, 0.45);
        let a2 = layer(u, v, 0.60, 0.50, 0.50, 0.50, 0.18);
        // both layers are the same colour: alpha-composite them, then #ambient's opacity .5
        let a = (a1 + a2 * (1.0 - a1)) * 0.5;
        let mix = |c: usize| (BG[c] * (1.0 - a) + tint[c] as f32 * a).round() as u8;
        *px = Rgb8Pixel { r: mix(0), g: mix(1), b: mix(2) };
    }
    buf
}

/// "#rrggbb" → rgb (color.rs output).
pub fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let s = s.strip_prefix('#')?;
    let v = u32::from_str_radix(s, 16).ok().filter(|_| s.len() == 6)?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

#[test]
fn glow_is_brightest_top_left() {
    let b = render([0x7a, 0x3c, 0xff]);
    let px = b.as_slice();
    let top_left = px[(H / 12 * W + W / 8) as usize];
    let bottom_right = px[((H - 1) * W + W - 1) as usize];
    assert!(top_left.b > 50 && bottom_right.b < 15, "{top_left:?} {bottom_right:?}");
    assert_eq!(parse_hex("#7a3cff"), Some([0x7a, 0x3c, 0xff]));
}
