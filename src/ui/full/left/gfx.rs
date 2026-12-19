//! Canvas `drawImage` for `#backgroundLeftCanvas`: bilinear scaling (Chrome's
//! default image smoothing) and rotation about a center, cached per size and
//! quantized angle.

use crate::tui::font::RgbaBitmap;
use crate::tui::screen::{BlitOpts, ScreenBuffer};
use crate::tui::sprites::{resample_region, DecodedImage, SpriteAtlas};
use crate::ui::css::{Css, PxRect};

/// Premultiplied bilinear sample at source position `(u, v)` (texel centers
/// at `.5`) inside `r = [x0, y0, x1, y1]`. Outside texels are clamped to the
/// edge when `clamp`, else transparent. Returns `[r·a, g·a, b·a, a]`, `a` in 0..1.
#[inline]
pub fn sample(img: &DecodedImage, u: f64, v: f64, r: [f64; 4], clamp: bool) -> [f64; 4] {
    let fx = u - 0.5;
    let fy = v - 0.5;
    let ix = fx.floor();
    let iy = fy.floor();
    let tx = fx - ix;
    let ty = fy - iy;
    let mut acc = [0.0; 4];
    for (dy, wy) in [(0.0, 1.0 - ty), (1.0, ty)] {
        if wy <= 0.0 {
            continue;
        }
        let mut sy = iy + dy;
        if clamp {
            sy = sy.clamp(r[1], r[3] - 1.0);
        } else if sy < r[1] || sy >= r[3] {
            continue;
        }
        let row = sy as usize * img.width;
        for (dx, wx) in [(0.0, 1.0 - tx), (1.0, tx)] {
            if wx <= 0.0 {
                continue;
            }
            let mut sx = ix + dx;
            if clamp {
                sx = sx.clamp(r[0], r[2] - 1.0);
            } else if sx < r[0] || sx >= r[2] {
                continue;
            }
            let i = (row + sx as usize) * 4;
            let a = img.data[i + 3] as f64 * (wx * wy) / 255.0;
            acc[0] += img.data[i] as f64 * a;
            acc[1] += img.data[i + 1] as f64 * a;
            acc[2] += img.data[i + 2] as f64 * a;
            acc[3] += a;
        }
    }
    acc
}

/// Premultiplied accumulator to straight RGBA.
#[inline]
pub fn unpremultiply(p: [f64; 4]) -> [u8; 4] {
    if p[3] <= 1.0 / 512.0 {
        return [0; 4];
    }
    [
        (p[0] / p[3]).round().clamp(0.0, 255.0) as u8,
        (p[1] / p[3]).round().clamp(0.0, 255.0) as u8,
        (p[2] / p[3]).round().clamp(0.0, 255.0) as u8,
        (p[3] * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

/// Source rectangle as `[x0, y0, x1, y1]`, clamped to the image.
fn bounds(img: &DecodedImage, src: [f64; 4]) -> [f64; 4] {
    let x0 = src[0].clamp(0.0, img.width as f64);
    let y0 = src[1].clamp(0.0, img.height as f64);
    [x0, y0, (src[0] + src[2]).clamp(x0, img.width as f64), (src[1] + src[3]).clamp(y0, img.height as f64)]
}

/// `src` of `img` scaled to `w`×`h` device px: area-averaged when shrinking
/// on both axes, bilinear otherwise.
pub fn scaled(img: &DecodedImage, src: [f64; 4], w: usize, h: usize) -> RgbaBitmap {
    let [sx, sy, sw, sh] = src;
    if sw >= w as f64 && sh >= h as f64 {
        return resample_region(img, sx, sy, sw, sh, w, h);
    }
    let r = bounds(img, src);
    let mut data = vec![0u8; w * h * 4];
    if r[2] <= r[0] || r[3] <= r[1] {
        return RgbaBitmap { width: w, height: h, data };
    }
    let (kx, ky) = (sw / w as f64, sh / h as f64);
    for y in 0..h {
        let v = sy + (y as f64 + 0.5) * ky;
        for x in 0..w {
            let u = sx + (x as f64 + 0.5) * kx;
            let i = (y * w + x) * 4;
            data[i..i + 4].copy_from_slice(&unpremultiply(sample(img, u, v, r, true)));
        }
    }
    RgbaBitmap { width: w, height: h, data }
}

fn whole(img: &DecodedImage, src: Option<[f64; 4]>) -> [f64; 4] {
    src.unwrap_or([0.0, 0.0, img.width as f64, img.height as f64])
}

/// `ctx.drawImage(file, sx, sy, sw, sh, dst.x, dst.y, dst.w, dst.h)`.
pub fn image(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    css: &Css,
    file: &str,
    src: Option<[f64; 4]>,
    dst: &PxRect,
    opts: &BlitOpts,
) {
    let Some(img) = sprites.load_image(file) else {
        return;
    };
    let src = whole(&img, src);
    let (x0, y0, x1, y1) = css.dev_rect(dst);
    let (w, h) = ((x1 - x0).max(0) as usize, (y1 - y0).max(0) as usize);
    if w == 0 || h == 0 || src[2] <= 0.0 || src[3] <= 0.0 {
        return;
    }
    let key = format!("lc-img:{file}:{},{},{},{}:{w}x{h}", src[0], src[1], src[2], src[3]);
    let Some(bmp) = screen.cached_surface(&key, || Some(scaled(&img, src, w, h))) else {
        return;
    };
    screen.blit_device(&key, &bmp, x0, y0, opts);
}

/// `ctx.translate(cx, cy); ctx.rotate(angle); ctx.drawImage(file, src, -w/2, -h/2, w, h)`.
/// `angle` (radians, clockwise) is quantized to `steps` per turn.
#[allow(clippy::too_many_arguments)]
pub fn rotated(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    css: &Css,
    file: &str,
    src: Option<[f64; 4]>,
    (cx, cy): (f64, f64),
    (w, h): (f64, f64),
    angle: f64,
    steps: u32,
    opts: &BlitOpts,
) {
    let Some(img) = sprites.load_image(file) else {
        return;
    };
    let src = whole(&img, src);
    let z = css.zoom;
    let (uw, uh) = ((w * z).round(), (h * z).round());
    if uw < 1.0 || uh < 1.0 || src[2] <= 0.0 || src[3] <= 0.0 {
        return;
    }
    let tau = std::f64::consts::TAU;
    let step = ((angle.rem_euclid(tau) / tau) * steps as f64).round() as u32 % steps;
    let a = step as f64 / steps as f64 * tau;
    let (sin, cos) = a.sin_cos();
    let bw = (uw * cos.abs() + uh * sin.abs()).ceil() as usize + 3;
    let bh = (uw * sin.abs() + uh * cos.abs()).ceil() as usize + 3;
    // Canvas draws at fractional positions; bake the quarter-pixel phase in.
    let left = cx * z - bw as f64 / 2.0;
    let top = cy * z - bh as f64 / 2.0;
    let (x0, y0) = (left.floor(), top.floor());
    let fx = ((left - x0) * 4.0).round() / 4.0;
    let fy = ((top - y0) * 4.0).round() / 4.0;
    let key = format!("lc-rot:{file}:{},{},{},{}:{uw}x{uh}:{step}/{steps}:{fx},{fy}", src[0], src[1], src[2], src[3]);
    let Some(bmp) = screen.cached_surface(&key, || {
        let r = bounds(&img, src);
        let (kx, ky) = (src[2] / uw, src[3] / uh);
        let mut data = vec![0u8; bw * bh * 4];
        for y in 0..bh {
            let dy = y as f64 + 0.5 - fy - bh as f64 / 2.0;
            for x in 0..bw {
                let dx = x as f64 + 0.5 - fx - bw as f64 / 2.0;
                // Rotate the destination offset back into the image frame.
                let ux = dx * cos + dy * sin + uw / 2.0;
                let uy = -dx * sin + dy * cos + uh / 2.0;
                if ux < -1.0 || uy < -1.0 || ux > uw + 1.0 || uy > uh + 1.0 {
                    continue;
                }
                let p = sample(&img, src[0] + ux * kx, src[1] + uy * ky, r, false);
                let i = (y * bw + x) * 4;
                data[i..i + 4].copy_from_slice(&unpremultiply(p));
            }
        }
        Some(RgbaBitmap { width: bw, height: bh, data })
    }) else {
        return;
    };
    screen.blit_device(&key, &bmp, x0 as i32, y0 as i32, opts);
}

/// Rounded-rectangle coverage at device pixel `(x, y)` of a `w`×`h` box with
/// corner radius `rad` (device px), anti-aliased over one pixel.
#[inline]
pub fn rounded_coverage(x: usize, y: usize, w: usize, h: usize, rad: [f64; 4]) -> f64 {
    let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
    let (w, h) = (w as f64, h as f64);
    // [top-left, top-right, bottom-right, bottom-left]
    let (r, cx, cy) = if px < rad[0] && py < rad[0] {
        (rad[0], rad[0], rad[0])
    } else if px > w - rad[1] && py < rad[1] {
        (rad[1], w - rad[1], rad[1])
    } else if px > w - rad[2] && py > h - rad[2] {
        (rad[2], w - rad[2], h - rad[2])
    } else if px < rad[3] && py > h - rad[3] {
        (rad[3], rad[3], h - rad[3])
    } else {
        return 1.0;
    };
    (r - (px - cx).hypot(py - cy) + 0.5).clamp(0.0, 1.0)
}

/// `background: argb; border-radius: rad` (CSS px, clockwise from top-left).
pub fn rounded_fill(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, rad: [f64; 4], argb: u32) {
    let z = css.zoom;
    let rad = rad.map(|v| v * z);
    let [cr, cg, cb] = [(argb >> 16) as u8, (argb >> 8) as u8, argb as u8];
    let a = (argb >> 24) as f64;
    let key = format!("lc-round:{argb:08x}:{:?}", rad);
    crate::ui::css::paint(screen, css, r, &key, &BlitOpts::default(), move |x, y, w, h| {
        [cr, cg, cb, (a * rounded_coverage(x, y, w, h, rad)).round() as u8]
    });
}
