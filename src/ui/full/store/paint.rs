//! Painters the store needs beyond `css`: the window backdrop under
//! `#sectionRight`, inset `box-shadow`s and `filter: drop-shadow`.

use std::cell::OnceCell;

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

/// Alpha (0..1) of `img` at image coordinates, nearest pixel.
pub(super) fn alpha_at(img: &DecodedImage, x: f64, y: f64) -> f64 {
    let sx = (x.max(0.0) as usize).min(img.width - 1);
    let sy = (y.max(0.0) as usize).min(img.height - 1);
    img.data[(sy * img.width + sx) * 4 + 3] as f64 / 255.0
}

/// What shows through `#sectionRight`: `#backgroundCanvas` under the
/// section's `rgba(0,0,0,0.5)`. `alpha` lets a caller lay it over a painted
/// box to emulate that box's group `opacity`.
pub(super) fn backdrop(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, g: &GameState, sec: &PxRect, alpha: f64) {
    crate::ui::full::window_background(screen, sprites, css, g, sec, 0.5, alpha);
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
