//! CSS box painting the middle column needs beyond `css.rs`: rounded boxes
//! with per-side border colors and `box-shadow` lists, `filter: drop-shadow`
//! under sprite cells, and cached whole-bitmap layers.

use std::cell::RefCell;
use std::fmt::{Arguments, Write};

use crate::tui::font::RgbaBitmap;
use crate::tui::screen::{BlitOpts, ScreenBuffer};
use crate::tui::sprites::{resample_region, SpriteAtlas};
use crate::ui::css::{Css, PxRect};

/// One `box-shadow` entry in CSS px; `color` is `0xAARRGGBB`.
#[derive(Clone, Copy, Debug)]
pub struct BoxShadow {
    pub x: f64,
    pub y: f64,
    pub blur: f64,
    pub spread: f64,
    pub color: u32,
    pub inset: bool,
}

impl BoxShadow {
    pub const fn outer(x: f64, y: f64, blur: f64, spread: f64, color: u32) -> Self {
        Self { x, y, blur, spread, color, inset: false }
    }
    pub const fn inset(x: f64, y: f64, blur: f64, spread: f64, color: u32) -> Self {
        Self { x, y, blur, spread, color, inset: true }
    }
}

/// A CSS box: `border-radius` (tl, tr, br, bl), `background-color`, a solid
/// border with per-side colors (top, right, bottom, left) and `box-shadow`s
/// listed as in CSS (first on top).
#[derive(Clone, Copy, Debug)]
pub struct BoxStyle<'a> {
    pub radii: [f64; 4],
    pub bg: u32,
    pub border: f64,
    pub border_colors: [u32; 4],
    pub shadows: &'a [BoxShadow],
}

impl<'a> BoxStyle<'a> {
    pub const fn new(radius: f64, bg: u32, shadows: &'a [BoxShadow]) -> Self {
        Self { radii: [radius; 4], bg, border: 0.0, border_colors: [0; 4], shadows }
    }
}

/// `.framed`/`.smallFramed` border colors (`style.css:770`).
pub const FRAME_BORDER: [u32; 4] = [0xffece2b6, 0xff875526, 0xff733726, 0xffdfbc9a];

/// Signed distance (CSS px) from `p` to a rounded box `[0, w] x [0, h]`
/// grown by `grow`, with per-corner radii.
fn rounded_sd(px: f64, py: f64, w: f64, h: f64, radii: [f64; 4], grow: f64) -> f64 {
    let (x0, y0, x1, y1) = (-grow, -grow, w + grow, h + grow);
    if x1 <= x0 || y1 <= y0 {
        return f64::INFINITY;
    }
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let corner = match (px < cx, py < cy) {
        (true, true) => 0,
        (false, true) => 1,
        (false, false) => 2,
        (true, false) => 3,
    };
    let base = radii[corner];
    let r = if base > 0.0 { (base + grow).max(0.0) } else { 0.0 };
    let r = r.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0);
    let qx = (px - cx).abs() - ((x1 - x0) / 2.0 - r);
    let qy = (py - cy).abs() - ((y1 - y0) / 2.0 - r);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

fn erf(x: f64) -> f64 {
    // Abramowitz & Stegun 7.1.26.
    let s = x.signum();
    let x = x.abs();
    let t = 1.0 / (1.0 + 0.3275911 * x);
    let y = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * (-x * x).exp();
    s * y
}

/// Coverage of a shape at signed distance `sd`, antialiased over one device
/// pixel or blurred like a CSS shadow (`sigma = blur / 2`).
fn coverage(sd: f64, blur: f64, zoom: f64) -> f64 {
    if blur <= 0.0 {
        (0.5 - sd * zoom).clamp(0.0, 1.0)
    } else {
        0.5 * (1.0 - erf(sd / (blur / 2.0) / std::f64::consts::SQRT_2))
    }
}

fn over(dst: &mut [f64; 4], argb: u32, alpha: f64) {
    let a = ((argb >> 24) as f64 / 255.0) * alpha.clamp(0.0, 1.0);
    if a <= 0.0 {
        return;
    }
    let (r, g, b) = (((argb >> 16) & 0xff) as f64, ((argb >> 8) & 0xff) as f64, (argb & 0xff) as f64);
    dst[0] = r * a + dst[0] * (1.0 - a);
    dst[1] = g * a + dst[1] * (1.0 - a);
    dst[2] = b * a + dst[2] * (1.0 - a);
    dst[3] = a + dst[3] * (1.0 - a);
}

/// How far outer shadows reach beyond the border box.
fn outer_extent(style: &BoxStyle) -> f64 {
    style
        .shadows
        .iter()
        .filter(|s| !s.inset)
        .map(|s| s.x.abs().max(s.y.abs()) + s.blur * 1.5 + s.spread.max(0.0))
        .fold(0.0, f64::max)
        .ceil()
}

/// Paint the box `r` with `style`. `key` must identify the style.
pub fn draw_box(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, key: &str, style: &BoxStyle) {
    let ext = outer_extent(style);
    let area = PxRect::new(r.x - ext, r.y - ext, r.w + 2.0 * ext, r.h + 2.0 * ext);
    let (w, h) = (r.w, r.h);
    let z = css.zoom;
    let st = *style;
    let pad_radii = st.radii.map(|v| (v - st.border).max(0.0));
    let paint_key = format!("mbox:{key}:{w}x{h}");
    crate::ui::css::paint(screen, css, &area, &paint_key, &BlitOpts::default(), move |x, y, _, _| {
        let px = (x as f64 + 0.5) / z - ext;
        let py = (y as f64 + 0.5) / z - ext;
        let box_cov = coverage(rounded_sd(px, py, w, h, st.radii, 0.0), 0.0, z);
        let mut acc = [0.0f64; 4];
        for s in st.shadows.iter().rev().filter(|s| !s.inset) {
            let sd = rounded_sd(px - s.x, py - s.y, w, h, st.radii, s.spread);
            over(&mut acc, s.color, coverage(sd, s.blur, z) * (1.0 - box_cov));
        }
        if st.bg >> 24 != 0 {
            over(&mut acc, st.bg, box_cov);
        }
        let (bw, pw, ph) = (st.border, w - 2.0 * st.border, h - 2.0 * st.border);
        let pad_cov = coverage(rounded_sd(px - bw, py - bw, pw, ph, pad_radii, 0.0), 0.0, z);
        for s in st.shadows.iter().rev().filter(|s| s.inset) {
            let sd = rounded_sd(px - bw - s.x, py - bw - s.y, pw, ph, pad_radii, -s.spread);
            over(&mut acc, s.color, pad_cov * (1.0 - coverage(sd, s.blur, z)));
        }
        if bw > 0.0 {
            let ring = (box_cov - pad_cov).max(0.0);
            if ring > 0.0 {
                let d = [py, w - px, h - py, px];
                let side = (0..4).min_by(|&a, &b| d[a].total_cmp(&d[b])).unwrap_or(0);
                over(&mut acc, st.border_colors[side], ring);
            }
        }
        if acc[3] <= 0.0 {
            return [0, 0, 0, 0];
        }
        let a = acc[3];
        [(acc[0] / a).round() as u8, (acc[1] / a).round() as u8, (acc[2] / a).round() as u8, (a * 255.0).round() as u8]
    });
}

/// Blit a whole cached bitmap built at device resolution for `r`.
pub fn cached<F>(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, key: Arguments<'_>, opts: &BlitOpts, build: F)
where
    F: FnOnce(usize, usize) -> RgbaBitmap,
{
    let (x0, y0, x1, y1) = css.dev_rect(r);
    let (w, h) = ((x1 - x0).max(0) as usize, (y1 - y0).max(0) as usize);
    if w == 0 || h == 0 {
        return;
    }
    thread_local! {
        static KEY: RefCell<String> = const { RefCell::new(String::new()) };
    }
    KEY.with_borrow_mut(|full_key| {
        full_key.clear();
        write!(full_key, "{key}:{w}x{h}").unwrap();
        if let Some(bmp) = screen.cached_surface(full_key, || Some(build(w, h))) {
            screen.blit_device(full_key, &bmp, x0, y0, opts);
        }
    });
}

/// `filter: drop-shadow(0 dy blur #000)` under `src` of `file` drawn into
/// `dst`. Draws only the shadow; draw the image itself afterwards.
#[allow(clippy::too_many_arguments)]
pub fn drop_shadow(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    css: &Css,
    file: &str,
    src: [f64; 4],
    dst: &PxRect,
    dy: f64,
    blur: f64,
    alpha: f64,
) {
    if !screen.css_filters {
        return;
    }
    let Some(img) = sprites.load_image(file) else {
        return;
    };
    let pad = (blur * 1.5).ceil();
    let area = PxRect::new(dst.x - pad, dst.y - pad + dy, dst.w + 2.0 * pad, dst.h + 2.0 * pad);
    let (dw, dh) = {
        let (x0, y0, x1, y1) = css.dev_rect(dst);
        ((x1 - x0).max(0) as usize, (y1 - y0).max(0) as usize)
    };
    if dw == 0 || dh == 0 {
        return;
    }
    let z = css.zoom;
    let opts = BlitOpts { alpha_scale: alpha, ..Default::default() };
    cached(screen, css, &area, format_args!("mdrop:{file}:{src:?}:{blur}:{z}:{dw}x{dh}"), &opts, |w, h| {
        let icon = resample_region(&img, src[0], src[1], src[2], src[3], dw, dh);
        let off = (pad * z).round() as usize;
        let mut a = vec![0f32; w * h];
        for y in 0..dh {
            for x in 0..dw {
                let (tx, ty) = (x + off, y + off);
                if tx < w && ty < h {
                    a[ty * w + tx] = icon.data[(y * dw + x) * 4 + 3] as f32 / 255.0;
                }
            }
        }
        let sigma = (blur / 2.0 * z) as f32;
        if sigma > 0.0 {
            let rad = (sigma * 3.0).ceil() as isize;
            let kernel: Vec<f32> = (-rad..=rad).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
            let sum: f32 = kernel.iter().sum();
            let kernel: Vec<f32> = kernel.iter().map(|k| k / sum).collect();
            let mut tmp = vec![0f32; w * h];
            for y in 0..h {
                for x in 0..w {
                    let mut s = 0.0;
                    for (k, kv) in kernel.iter().enumerate() {
                        let sx = x as isize + k as isize - rad;
                        if sx >= 0 && (sx as usize) < w {
                            s += a[y * w + sx as usize] * kv;
                        }
                    }
                    tmp[y * w + x] = s;
                }
            }
            for y in 0..h {
                for x in 0..w {
                    let mut s = 0.0;
                    for (k, kv) in kernel.iter().enumerate() {
                        let sy = y as isize + k as isize - rad;
                        if sy >= 0 && (sy as usize) < h {
                            s += tmp[sy as usize * w + x] * kv;
                        }
                    }
                    a[y * w + x] = s;
                }
            }
        }
        let mut data = vec![0u8; w * h * 4];
        for (i, v) in a.iter().enumerate() {
            data[i * 4 + 3] = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        RgbaBitmap { width: w, height: h, data }
    });
}
