//! Painters the store needs beyond `css`: the window backdrop under
//! `#sectionRight`, inset `box-shadow`s and `filter: drop-shadow`.

use std::cell::OnceCell;

use cookie_engine::data::ALL_BGS;
use cookie_engine::GameState;

use crate::tui::screen::{BlitOpts, ScreenBuffer};
use crate::tui::sprites::{DecodedImage, SpriteAtlas};
use crate::ui::css::{self, Css, PxRect};

/// Standard normal CDF (Abramowitz–Stegun 7.1.26, error < 1.5e-7).
fn phi(x: f64) -> f64 {
    let z = x.abs() / std::f64::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.327_591_1 * z);
    let poly = t * (0.254_829_592 + t * (-0.284_496_736 + t * (1.421_413_741 + t * (-1.453_152_027 + t * 1.061_405_429))));
    let erf = 1.0 - poly * (-z * z).exp();
    0.5 * (1.0 + if x < 0.0 { -erf } else { erf })
}

fn sample_nearest(img: &DecodedImage, x: f64, y: f64) -> [f64; 4] {
    let sx = (x.max(0.0) as usize).min(img.width - 1);
    let sy = (y.max(0.0) as usize).min(img.height - 1);
    let i = (sy * img.width + sx) * 4;
    [img.data[i] as f64, img.data[i + 1] as f64, img.data[i + 2] as f64, img.data[i + 3] as f64]
}

/// Bilinear sample at image coordinates (pixel centers at +0.5), clamped.
fn sample_linear(img: &DecodedImage, x: f64, y: f64) -> [f64; 4] {
    let fx = (x - 0.5).clamp(0.0, (img.width - 1) as f64);
    let fy = (y - 0.5).clamp(0.0, (img.height - 1) as f64);
    let (x0, y0) = (fx as usize, fy as usize);
    let (x1, y1) = ((x0 + 1).min(img.width - 1), (y0 + 1).min(img.height - 1));
    let (tx, ty) = (fx - x0 as f64, fy - y0 as f64);
    let px = |x: usize, y: usize, c: usize| img.data[(y * img.width + x) * 4 + c] as f64;
    let mut out = [0.0; 4];
    for (c, o) in out.iter_mut().enumerate() {
        let top = px(x0, y0, c) * (1.0 - tx) + px(x1, y0, c) * tx;
        let bot = px(x0, y1, c) * (1.0 - tx) + px(x1, y1, c) * tx;
        *o = top * (1.0 - ty) + bot * ty;
    }
    out
}

/// Alpha (0..1) of `img` at image coordinates, nearest pixel.
pub(super) fn alpha_at(img: &DecodedImage, x: f64, y: f64) -> f64 {
    sample_nearest(img, x, y)[3] / 255.0
}

/// `Game.DrawBackground`: the window background, the one it fades to and
/// the fade (`Game.bg`, `Game.bgFade`, `Game.bgR`), following the displayed
/// wrath `elderWrathD`.
fn window_bg(g: &GameState) -> (&'static str, &'static str, f64) {
    if g.bg_type != 0 && g.ascension_mode != 1 {
        if let Some(bg) = ALL_BGS.get(g.bg_type) {
            return (bg.pic, bg.pic, 0.0);
        }
    }
    let base = if g.season == "fools" { "bgMoney" } else { "bgBlue" };
    let d = g.elder_wrath_d;
    if d < 1.0 || g.prefs.not_scary {
        (base, base, 0.0)
    } else if d < 2.0 {
        (base, "grandmas1", d - 1.0)
    } else if d < 3.0 {
        ("grandmas1", "grandmas2", d - 2.0)
    } else {
        ("grandmas2", "grandmas3", d - 3.0)
    }
}

/// What shows through `#sectionRight`: `#backgroundCanvas` (the window
/// background tiled at 512px from the window origin, cross-faded, then
/// `shadedBordersSoft.png` stretched over the window) under the section's
/// `rgba(0,0,0,0.5)`. `alpha` lets a caller lay it over a painted box to
/// emulate that box's group `opacity`.
pub(super) fn backdrop(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, g: &GameState, sec: &PxRect, alpha: f64) {
    let (pic, fade_pic, fade) = window_bg(g);
    // Quantized so a running fade reuses a bounded set of surfaces.
    let fade = (fade.clamp(0.0, 1.0) * 32.0).round() / 32.0;
    let bg = sprites.load_image(&format!("{pic}.jpg"));
    let fade_img = if fade > 0.0 { sprites.load_image(&format!("{fade_pic}.jpg")) } else { None };
    let (Some(bg), Some(shade)) = (bg, sprites.load_image("shadedBordersSoft.png")) else {
        css::fill(screen, css, sec, ((alpha * 255.0).round() as u32) << 24);
        return;
    };
    let (x0, y0, _, _) = css.dev_rect(sec);
    let (z, vw, vh) = (css.zoom, css.vw, css.vh);
    let key = format!("store-backdrop:{pic}:{fade_pic}:{fade}:{x0},{y0}:{vw:.1}x{vh:.1}");
    let opts = BlitOpts { alpha_scale: alpha, keep_text: false, ..Default::default() };
    css::paint(screen, css, sec, &key, &opts, |x, y, _, _| {
        let vx = (x0 as f64 + x as f64 + 0.5) / z;
        let vy = (y0 as f64 + y as f64 + 0.5) / z;
        // `fillPattern` draws each 512px tile with `drawImage`, smoothing
        // the 256px grandma backgrounds and clamping at tile edges.
        let tile = |img: &DecodedImage| {
            let (sx, sy) = (vx.rem_euclid(512.0) * img.width as f64 / 512.0, vy.rem_euclid(512.0) * img.height as f64 / 512.0);
            if img.width == 512 && img.height == 512 { sample_nearest(img, sx, sy) } else { sample_linear(img, sx, sy) }
        };
        let mut b = tile(&bg);
        if let Some(f) = &fade_img {
            let o = tile(f);
            for c in 0..3 {
                b[c] = b[c] * (1.0 - fade) + o[c] * fade;
            }
        }
        let s = sample_linear(&shade, vx * shade.width as f64 / vw, vy * shade.height as f64 / vh);
        let a = s[3] / 255.0;
        let mix = |c: usize| ((b[c] * (1.0 - a) + s[c] * a) * 0.5).round() as u8;
        [mix(0), mix(1), mix(2), 255]
    });
}

/// `box-shadow: 0 0 <blur> <color> inset` over `r` (`color` is `0xAARRGGBB`).
pub(super) fn inset_shadow(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, blur: f64, color: u32, opts: &BlitOpts) {
    let sigma = (blur / 2.0 * css.zoom).max(1e-3);
    let [a, red, green, blue] = color.to_be_bytes();
    let key = format!("store-inset:{blur}:{color:08x}");
    css::paint(screen, css, r, &key, opts, |x, y, w, h| {
        let edge = |p: usize, n: usize| phi((p as f64 + 0.5) / sigma) + phi((n as f64 - p as f64 - 0.5) / sigma) - 1.0;
        let inside = edge(x, w) * edge(y, h);
        [red, green, blue, ((1.0 - inside) * a as f64).round() as u8]
    });
}

/// `filter: drop-shadow(0 <dy> <blur> #000)` of a shape over `r`.
/// `mask(u, v)` is the shape's alpha at CSS px `(u, v)` from `r`'s corner;
/// `key` must identify the shape.
#[allow(clippy::too_many_arguments)]
pub(super) fn drop_shadow<M>(screen: &mut ScreenBuffer, css: &Css, key: &str, r: &PxRect, dy: f64, blur: f64, mask: M)
where
    M: Fn(f64, f64) -> f64,
{
    let sigma = blur / 2.0;
    let m = (sigma * 3.0).ceil();
    let out = PxRect::new(r.x - m, r.y + dy - m, r.w + 2.0 * m, r.h + 2.0 * m);
    let z = css.zoom;
    let grid: OnceCell<Vec<f32>> = OnceCell::new();
    let opts = BlitOpts { keep_text: false, ..Default::default() };
    css::paint(screen, css, &out, &format!("store-drop:{key}:{blur}"), &opts, |x, y, w, h| {
        let a = grid.get_or_init(|| {
            let mut src = vec![0f32; w * h];
            for j in 0..h {
                let v = (j as f64 + 0.5) * out.h / h as f64 - m;
                if v < 0.0 || v >= r.h {
                    continue;
                }
                for i in 0..w {
                    let u = (i as f64 + 0.5) * out.w / w as f64 - m;
                    if u >= 0.0 && u < r.w {
                        src[j * w + i] = mask(u, v) as f32;
                    }
                }
            }
            blur_gauss(&mut src, w, h, sigma * z);
            src
        });
        [0, 0, 0, (a[y * w + x].clamp(0.0, 1.0) * 255.0).round() as u8]
    });
}

/// Separable Gaussian blur in place.
fn blur_gauss(buf: &mut [f32], w: usize, h: usize, sigma: f64) {
    if sigma <= 0.0 {
        return;
    }
    let rad = (sigma * 3.0).ceil() as isize;
    let kernel: Vec<f32> = (-rad..=rad).map(|i| (-((i * i) as f64) / (2.0 * sigma * sigma)).exp() as f32).collect();
    let sum: f32 = kernel.iter().sum();
    let kernel: Vec<f32> = kernel.into_iter().map(|k| k / sum).collect();
    let mut tmp = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            for (k, kv) in kernel.iter().enumerate() {
                let sx = x as isize + k as isize - rad;
                if sx >= 0 && (sx as usize) < w {
                    acc += buf[y * w + sx as usize] * kv;
                }
            }
            tmp[y * w + x] = acc;
        }
    }
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            for (k, kv) in kernel.iter().enumerate() {
                let sy = y as isize + k as isize - rad;
                if sy >= 0 && (sy as usize) < h {
                    acc += tmp[sy as usize * w + x] * kv;
                }
            }
            buf[y * w + x] = acc;
        }
    }
}
