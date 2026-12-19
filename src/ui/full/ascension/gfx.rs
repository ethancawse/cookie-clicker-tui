//! Pixel helpers for the ascension screen: canvas-style rotated `drawImage`,
//! CSS boxes (border colors or `border-image`, backgrounds, `box-shadow`s) and
//! `filter: drop-shadow`.

use std::f64::consts::{SQRT_2, TAU};

use rayon::prelude::*;

use crate::tui::font::RgbaBitmap;
use crate::tui::screen::{BlitOpts, ScreenBuffer};
use crate::tui::sprites::{resample_region, DecodedImage, SpriteAtlas};
use crate::tui::text::gaussian_blur;
use crate::ui::css::{self, Css, PxRect};

/// Premultiplied texel; transparent outside `b` (`[x0, y0, x1, y1]`).
#[inline]
fn texel(img: &DecodedImage, x: i64, y: i64, b: &[i64; 4]) -> [f32; 4] {
    if x < b[0] || y < b[1] || x >= b[2] || y >= b[3] {
        return [0.0; 4];
    }
    let i = (y as usize * img.width + x as usize) * 4;
    let d = &img.data[i..i + 4];
    let a = d[3] as f32 / 255.0;
    [d[0] as f32 * a, d[1] as f32 * a, d[2] as f32 * a, a]
}

#[inline]
fn mix4(p00: [f32; 4], p10: [f32; 4], p01: [f32; 4], p11: [f32; 4], tx: f32, ty: f32) -> [f32; 4] {
    let mut o = [0.0; 4];
    for k in 0..4 {
        let top = p00[k] + (p10[k] - p00[k]) * tx;
        let bot = p01[k] + (p11[k] - p01[k]) * tx;
        o[k] = top + (bot - top) * ty;
    }
    o
}

/// Premultiplied bilinear sample at image px `(u, v)`, transparent outside `b`.
#[inline]
pub(super) fn bilinear(img: &DecodedImage, u: f64, v: f64, b: &[i64; 4]) -> [f32; 4] {
    let (x, y) = (u - 0.5, v - 0.5);
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = (fx as i64, fy as i64);
    mix4(
        texel(img, ix, iy, b),
        texel(img, ix + 1, iy, b),
        texel(img, ix, iy + 1, b),
        texel(img, ix + 1, iy + 1, b),
        (x - fx) as f32,
        (y - fy) as f32,
    )
}

/// Premultiplied bilinear sample of a repeating image.
#[inline]
pub(super) fn bilinear_wrap(img: &DecodedImage, u: f64, v: f64) -> [f32; 4] {
    let (w, h) = (img.width as i64, img.height as i64);
    let (x, y) = (u - 0.5, v - 0.5);
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = ((fx as i64).rem_euclid(w), (fy as i64).rem_euclid(h));
    let (ix1, iy1) = ((ix + 1) % w, (iy + 1) % h);
    let b = [0, 0, w, h];
    mix4(
        texel(img, ix, iy, &b),
        texel(img, ix1, iy, &b),
        texel(img, ix, iy1, &b),
        texel(img, ix1, iy1, &b),
        (x - fx) as f32,
        (y - fy) as f32,
    )
}

/// Premultiplied float → straight RGBA bytes.
#[inline]
pub(super) fn store(px: &mut [u8], p: [f32; 4]) {
    if p[3] <= 0.002 {
        px.copy_from_slice(&[0, 0, 0, 0]);
        return;
    }
    let a = p[3].min(1.0);
    px[0] = (p[0] / a).round().clamp(0.0, 255.0) as u8;
    px[1] = (p[1] / a).round().clamp(0.0, 255.0) as u8;
    px[2] = (p[2] / a).round().clamp(0.0, 255.0) as u8;
    px[3] = (a * 255.0).round() as u8;
}

/// `ctx.translate(cx, cy); ctx.rotate(angle); ctx.drawImage(file, sx, sy, sw, sh,
/// -w/2, -h/2, w, h)` in CSS px. Sizes snap to 2 device px and the angle to
/// 1/720 turn so slowly animated draws reuse cached bitmaps.
#[allow(clippy::too_many_arguments)]
pub(super) fn rotated(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    css: &Css,
    file: &str,
    src: Option<[f64; 4]>,
    center: (f64, f64),
    size: (f64, f64),
    angle: f64,
    opts: &BlitOpts,
) {
    let Some(img) = sprites.load_image(file) else {
        return;
    };
    let z = css.zoom;
    let [sx, sy, sw, sh] = src.unwrap_or([0.0, 0.0, img.width as f64, img.height as f64]);
    let dw = (size.0 * z / 2.0).round() * 2.0;
    let dh = (size.1 * z / 2.0).round() * 2.0;
    if dw < 1.0 || dh < 1.0 || sw <= 0.0 || sh <= 0.0 {
        return;
    }
    let turn = ((angle / TAU * 720.0).round() as i64).rem_euclid(720);
    let a = turn as f64 / 720.0 * TAU;
    let (c, s) = (a.cos(), a.sin());
    let bw = (dw * c.abs() + dh * s.abs()).ceil() as usize + 2;
    let bh = (dw * s.abs() + dh * c.abs()).ceil() as usize + 2;
    let key = format!("asc-rot:{file}:{sx},{sy},{sw},{sh}:{dw}x{dh}:{turn}");
    let Some(bmp) = screen.cached_surface(&key, || {
        let mut data = vec![0u8; bw * bh * 4];
        let bounds = [sx.floor() as i64, sy.floor() as i64, (sx + sw).ceil() as i64, (sy + sh).ceil() as i64];
        let (hx, hy) = (bw as f64 / 2.0, bh as f64 / 2.0);
        let (kx, ky) = (sw / dw, sh / dh);
        data.par_chunks_mut(bw * 4).enumerate().for_each(|(y, row)| {
            let ry = y as f64 + 0.5 - hy;
            for x in 0..bw {
                let rx = x as f64 + 0.5 - hx;
                let lx = rx * c + ry * s;
                let ly = -rx * s + ry * c;
                if lx.abs() > dw / 2.0 + 1.0 || ly.abs() > dh / 2.0 + 1.0 {
                    continue;
                }
                let p = bilinear(&img, sx + (lx + dw / 2.0) * kx, sy + (ly + dh / 2.0) * ky, &bounds);
                store(&mut row[x * 4..x * 4 + 4], p);
            }
        });
        Some(RgbaBitmap { width: bw, height: bh, data })
    }) else {
        return;
    };
    let x0 = (center.0 * z - bw as f64 / 2.0).round() as i32;
    let y0 = (center.1 * z - bh as f64 / 2.0).round() as i32;
    screen.blit_device(&key, &bmp, x0, y0, opts);
}

/// A rectangle snapped to device pixels, as Chrome paints box edges.
pub(super) fn snap(css: &Css, r: &PxRect) -> PxRect {
    let (x0, y0, x1, y1) = css.dev_rect(r);
    let z = css.zoom;
    PxRect::new(x0 as f64 / z, y0 as f64 / z, (x1 - x0) as f64 / z, (y1 - y0) as f64 / z)
}

/* --------------------------------------------------------------------------
   CSS boxes
   -------------------------------------------------------------------------- */

#[derive(Clone, Copy, Debug)]
pub(super) struct BoxShadow {
    pub x: f64,
    pub y: f64,
    pub blur: f64,
    pub spread: f64,
    /// `0xAARRGGBB`.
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

#[derive(Clone, Copy, Debug)]
pub(super) enum Edge {
    /// `border-color` top, right, bottom, left (`0xAARRGGBB`).
    Colors([u32; 4]),
    /// `border-image: url(img/frameBorder.png) 3 round` with a 3px border.
    FrameImage,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Fill {
    Color(u32),
    /// `.framed`/`.smallFramed`: `#000` under `darkNoise.jpg` (tiled) under
    /// `shadedBordersSoft.png` (100% 100%), both from the padding box.
    Framed,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct BoxStyle<'a> {
    pub radius: f64,
    pub border: f64,
    pub edge: Edge,
    pub fill: Fill,
    /// In CSS order: the first entry paints on top.
    pub shadows: &'a [BoxShadow],
}

fn erf(x: f64) -> f64 {
    // Abramowitz & Stegun 7.1.26.
    let s = x.signum();
    let x = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * x);
    let y = 1.0
        - (((((1.061_405_429 * t - 1.453_152_027) * t) + 1.421_413_741) * t - 0.284_496_736) * t + 0.254_829_592)
            * t
            * (-x * x).exp();
    s * y
}

fn phi(x: f64) -> f64 {
    0.5 * (1.0 + erf(x / SQRT_2))
}

/// Anti-aliased coverage of the rounded rectangle `r` (`[x0, y0, x1, y1]`) at `(x, y)`.
fn rrect(x: f64, y: f64, r: [f64; 4], rad: f64, z: f64) -> f64 {
    let (hw, hh) = ((r[2] - r[0]) / 2.0, (r[3] - r[1]) / 2.0);
    if hw <= 0.0 || hh <= 0.0 {
        return 0.0;
    }
    let rad = rad.clamp(0.0, hw.min(hh));
    let qx = (x - (r[0] + hw)).abs() - (hw - rad);
    let qy = (y - (r[1] + hh)).abs() - (hh - rad);
    let sd = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad;
    (0.5 - sd * z).clamp(0.0, 1.0)
}

/// A shadow shape: a rounded rectangle blurred with a Gaussian of `blur / 2`.
fn shape(x: f64, y: f64, r: [f64; 4], rad: f64, blur: f64, z: f64) -> f64 {
    if blur * z < 0.5 {
        return rrect(x, y, r, rad, z);
    }
    if r[2] <= r[0] || r[3] <= r[1] {
        return 0.0;
    }
    let s = blur / 2.0;
    (phi((x - r[0]) / s) - phi((x - r[2]) / s)) * (phi((y - r[1]) / s) - phi((y - r[3]) / s))
}

#[inline]
fn over(acc: &mut [f32; 4], argb: u32, a: f64) {
    let a = (a * ((argb >> 24) & 0xff) as f64 / 255.0).clamp(0.0, 1.0) as f32;
    if a <= 0.0 {
        return;
    }
    let k = 1.0 - a;
    acc[0] = ((argb >> 16) & 0xff) as f32 * a + acc[0] * k;
    acc[1] = ((argb >> 8) & 0xff) as f32 * a + acc[1] * k;
    acc[2] = (argb & 0xff) as f32 * a + acc[2] * k;
    acc[3] = a + acc[3] * k;
}

#[inline]
fn over_px(acc: &mut [f32; 4], p: [f32; 4], a: f32) {
    let k = 1.0 - p[3] * a;
    for i in 0..3 {
        acc[i] = p[i] * a + acc[i] * k;
    }
    acc[3] = p[3] * a + acc[3] * k;
}

/// Paint a CSS box (outer shadows, background, inset shadows, border) at `r`
/// (the border box, snapped to device px). `key` names the style variant.
pub(super) fn css_box(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, r: &PxRect, style: &BoxStyle, key: &str) {
    let r = snap(css, r);
    let z = css.zoom;
    let pad = style
        .shadows
        .iter()
        .filter(|s| !s.inset)
        .map(|s| s.x.abs().max(s.y.abs()) + s.spread + s.blur * 1.5)
        .fold(0.0f64, f64::max)
        .ceil()
        + 1.0;
    let outer = PxRect::new(r.x - pad, r.y - pad, r.w + 2.0 * pad, r.h + 2.0 * pad);
    let (bx0, by0, bx1, by1) = css.dev_rect(&outer);
    let (bw, bh) = ((bx1 - bx0).max(0) as usize, (by1 - by0).max(0) as usize);
    if bw == 0 || bh == 0 {
        return;
    }
    let full_key = format!("asc-box:{key}:{}x{}:{z}", r.w, r.h);
    let framed = matches!(style.fill, Fill::Framed);
    let noise = if framed { sprites.load_image("darkNoise.jpg") } else { None };
    let shade = if framed { sprites.load_image("shadedBordersSoft.png") } else { None };
    let frame = if matches!(style.edge, Edge::FrameImage) { sprites.load_image("frameBorder.png") } else { None };
    let style = *style;
    let Some(bmp) = screen.cached_surface(&full_key, || {
        let (w, h, b, rad) = (r.w, r.h, style.border, style.radius);
        let bb = [0.0, 0.0, w, h];
        let pb = [b, b, w - b, h - b];
        let rad_in = (rad - b).max(0.0);
        let mut data = vec![0u8; bw * bh * 4];
        for y in 0..bh {
            let ly = (y as f64 + 0.5) / z - pad;
            for x in 0..bw {
                let lx = (x as f64 + 0.5) / z - pad;
                let mut acc = [0f32; 4];
                let cov_b = rrect(lx, ly, bb, rad, z);
                for s in style.shadows.iter().rev().filter(|s| !s.inset) {
                    let sr = [-s.spread + s.x, -s.spread + s.y, w + s.spread + s.x, h + s.spread + s.y];
                    let srad = if rad > 0.0 { rad + s.spread } else { 0.0 };
                    over(&mut acc, s.color, shape(lx, ly, sr, srad, s.blur, z) * (1.0 - cov_b));
                }
                if cov_b > 0.0 {
                    match style.fill {
                        Fill::Color(c) => over(&mut acc, c, cov_b),
                        Fill::Framed => {
                            over(&mut acc, 0xff000000, cov_b);
                            if let Some(n) = &noise {
                                let nx = ((lx - b).floor() as i64).rem_euclid(n.width as i64);
                                let ny = ((ly - b).floor() as i64).rem_euclid(n.height as i64);
                                let p = texel(n, nx, ny, &[0, 0, n.width as i64, n.height as i64]);
                                over_px(&mut acc, p, cov_b as f32);
                            }
                            if let Some(sh) = &shade {
                                let (sw, shh) = (sh.width as f64, sh.height as f64);
                                let u = ((lx - b) / (w - 2.0 * b)).clamp(0.0, 1.0) * sw;
                                let v = ((ly - b) / (h - 2.0 * b)).clamp(0.0, 1.0) * shh;
                                let edge = [0, 0, sh.width as i64, sh.height as i64];
                                let p = bilinear(sh, u.clamp(0.5, sw - 0.5), v.clamp(0.5, shh - 0.5), &edge);
                                over_px(&mut acc, p, cov_b as f32);
                            }
                        }
                    }
                }
                let cov_p = rrect(lx, ly, pb, rad_in, z);
                if cov_p > 0.0 {
                    for s in style.shadows.iter().rev().filter(|s| s.inset) {
                        let hole = [b + s.x + s.spread, b + s.y + s.spread, w - b + s.x - s.spread, h - b + s.y - s.spread];
                        let hrad = (rad_in - s.spread).max(0.0);
                        over(&mut acc, s.color, (1.0 - shape(lx, ly, hole, hrad, s.blur, z)) * cov_p);
                    }
                }
                match style.edge {
                    Edge::Colors(cols) => {
                        let band = (cov_b - cov_p).max(0.0);
                        if band > 0.0 {
                            let d = [ly, w - lx, h - ly, lx];
                            let side = (0..4).min_by(|&i, &j| d[i].total_cmp(&d[j])).unwrap_or(0);
                            over(&mut acc, cols[side], band);
                        }
                    }
                    Edge::FrameImage => {
                        if let Some(f) = &frame {
                            let inside = (0.0..w).contains(&lx) && (0.0..h).contains(&ly);
                            if inside && (lx < b || ly < b || lx >= w - b || ly >= h - b) {
                                let slice = |p: f64, len: f64| -> i64 {
                                    if p < b {
                                        (p / b * 3.0) as i64
                                    } else if p >= len - b {
                                        6 + ((p - (len - b)) / b * 3.0) as i64
                                    } else {
                                        let n = ((len - 2.0 * b) / b).round().max(1.0);
                                        let tw = (len - 2.0 * b) / n;
                                        3 + (((p - b) % tw) / tw * 3.0) as i64
                                    }
                                };
                                let p = texel(f, slice(lx, w).clamp(0, 8), slice(ly, h).clamp(0, 8), &[0, 0, 9, 9]);
                                over_px(&mut acc, p, 1.0);
                            }
                        }
                    }
                }
                let i = (y * bw + x) * 4;
                store(&mut data[i..i + 4], acc);
            }
        }
        Some(RgbaBitmap { width: bw, height: bh, data })
    }) else {
        return;
    };
    screen.blit_device(&full_key, &bmp, bx0, by0, &BlitOpts::default());
}

/// `src` of `file` scaled into `dst` with `filter: drop-shadow(dx dy blur color)`.
#[allow(clippy::too_many_arguments)]
pub(super) fn drop_shadowed(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    css: &Css,
    file: &str,
    src: Option<[f64; 4]>,
    dst: &PxRect,
    shadow: (f64, f64, f64, u32),
    opts: &BlitOpts,
) {
    if !screen.css_filters {
        css::image(screen, sprites, css, file, src, dst, opts);
        return;
    }
    let Some(img) = sprites.load_image(file) else {
        return;
    };
    let z = css.zoom;
    let [sx, sy, sw, sh] = src.unwrap_or([0.0, 0.0, img.width as f64, img.height as f64]);
    let (x0, y0, x1, y1) = css.dev_rect(dst);
    let (w, h) = ((x1 - x0).max(0) as usize, (y1 - y0).max(0) as usize);
    if w == 0 || h == 0 {
        return;
    }
    let (dx, dy, blur, color) = shadow;
    let pad = ((blur * 1.5 + dx.abs().max(dy.abs())) * z).ceil() as usize + 1;
    let key = format!("asc-drop:{file}:{sx},{sy},{sw},{sh}:{w}x{h}:{z}:{dx},{dy},{blur},{color:08x}");
    let Some(bmp) = screen.cached_surface(&key, || {
        let base = resample_region(&img, sx, sy, sw, sh, w, h);
        let (bw, bh) = (w + 2 * pad, h + 2 * pad);
        let (ox, oy) = ((dx * z).round() as isize, (dy * z).round() as isize);
        let mut alpha = vec![0f32; bw * bh];
        for y in 0..h {
            for x in 0..w {
                let (tx, ty) = ((x + pad) as isize + ox, (y + pad) as isize + oy);
                if tx >= 0 && ty >= 0 && (tx as usize) < bw && (ty as usize) < bh {
                    alpha[ty as usize * bw + tx as usize] = base.data[(y * w + x) * 4 + 3] as f32 / 255.0;
                }
            }
        }
        let blurred = gaussian_blur(&alpha, bw, bh, blur * z / 2.0);
        let mut data = vec![0u8; bw * bh * 4];
        for y in 0..bh {
            for x in 0..bw {
                let mut acc = [0f32; 4];
                over(&mut acc, color, blurred[y * bw + x] as f64);
                if (pad..pad + w).contains(&x) && (pad..pad + h).contains(&y) {
                    let i = ((y - pad) * w + (x - pad)) * 4;
                    let d = &base.data[i..i + 4];
                    let a = d[3] as f32 / 255.0;
                    over_px(&mut acc, [d[0] as f32 * a, d[1] as f32 * a, d[2] as f32 * a, a], 1.0);
                }
                let i = (y * bw + x) * 4;
                store(&mut data[i..i + 4], acc);
            }
        }
        Some(RgbaBitmap { width: bw, height: bh, data })
    }) else {
        return;
    };
    screen.blit_device(&key, &bmp, x0 - pad as i32, y0 - pad as i32, opts);
}
