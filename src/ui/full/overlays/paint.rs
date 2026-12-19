//! Box chrome from `style.css` painted per device pixel: `.framed` (border
//! image, noise background, shaded borders, box-shadows), `a.option`, `.crate`,
//! `.tag`, `.line`, `.block`, inputs, feathers and `filter: drop-shadow`.
//! Every painter is cached by its key and size through [`css::paint`].

use crate::tui::font::RgbaBitmap;
use crate::tui::screen::{BlitOpts, ScreenBuffer};
use crate::tui::sprites::{resample_region, SpriteAtlas};
use crate::ui::css::{self, Align, Css, Family, Font, PxRect, Shadow, TextStyle};

use super::html::{SH_CLOSE, SH_CLOSE_HOVER};

fn erf(x: f64) -> f64 {
    // Abramowitz & Stegun 7.1.26
    let s = x.signum();
    let x = x.abs();
    let t = 1.0 / (1.0 + 0.3275911 * x);
    let y = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * (-x * x).exp();
    s * y
}

/// Coverage of a blurred edge: 1 well inside (d << 0), 0 well outside.
fn blur_cov(d: f64, sigma: f64) -> f64 {
    if sigma <= 0.0 {
        return (0.5 - d).clamp(0.0, 1.0);
    }
    0.5 * (1.0 - erf(d / (sigma * std::f64::consts::SQRT_2)))
}

/// Signed distance from (`x`, `y`) to a rounded rectangle (negative inside).
fn sdf(x: f64, y: f64, x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> f64 {
    let cx = (x0 + x1) / 2.0;
    let cy = (y0 + y1) / 2.0;
    let hx = (x1 - x0) / 2.0 - r;
    let hy = (y1 - y0) / 2.0 - r;
    let qx = (x - cx).abs() - hx;
    let qy = (y - cy).abs() - hy;
    let out = (qx.max(0.0)).hypot(qy.max(0.0));
    out + qx.max(qy).min(0.0) - r
}

fn argb_px(c: u32, a: f64) -> [u8; 4] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8, ((c >> 24) as f64 * a).round().clamp(0.0, 255.0) as u8]
}

fn over(top: [f64; 4], bottom: [f64; 4]) -> [f64; 4] {
    // straight-alpha "source over"; channels 0..255, alpha 0..1
    let a = top[3] + bottom[3] * (1.0 - top[3]);
    if a <= 0.0 {
        return [0.0; 4];
    }
    let mix = |t: f64, b: f64| (t * top[3] + b * bottom[3] * (1.0 - top[3])) / a;
    [mix(top[0], bottom[0]), mix(top[1], bottom[1]), mix(top[2], bottom[2]), a]
}

fn to_px(c: [f64; 4]) -> [u8; 4] {
    [c[0].round() as u8, c[1].round() as u8, c[2].round() as u8, (c[3] * 255.0).round().clamp(0.0, 255.0) as u8]
}

fn rgb(c: u32) -> [f64; 3] {
    [((c >> 16) & 255) as f64, ((c >> 8) & 255) as f64, (c & 255) as f64]
}

fn opts(alpha: f64) -> BlitOpts {
    BlitOpts { alpha_scale: alpha, ..Default::default() }
}

/// `background-color` with `border-radius`.
pub fn rrect(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, argb: u32, radius: f64, alpha: f64) {
    if argb >> 24 == 0 || alpha <= 0.0 {
        return;
    }
    if radius <= 0.0 {
        let px = argb_px(argb, 1.0);
        css::paint(screen, css, r, &format!("rr{argb:08x}"), &opts(alpha), move |_, _, _, _| px);
        return;
    }
    let z = css.zoom;
    css::paint(screen, css, r, &format!("rr{argb:08x}:{radius}"), &opts(alpha), move |x, y, w, h| {
        let d = sdf(x as f64 + 0.5, y as f64 + 0.5, 0.0, 0.0, w as f64, h as f64, radius * z);
        argb_px(argb, (0.5 - d).clamp(0.0, 1.0))
    });
}

/// `.line` with its `:before`/`:after` dark lines.
pub fn line(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, alpha: f64) {
    let area = PxRect::new(r.x, r.y - 1.0, r.w, 3.0);
    let z = css.zoom;
    css::paint(screen, css, &area, "dotline", &opts(alpha), move |x, y, w, _| {
        let row = ((y as f64 + 0.5) / z) as usize;
        let fx = x as f64 + 0.5;
        let tri = |len: f64| if fx >= len { 0.0 } else { 0.25 * (1.0 - (2.0 * fx / len - 1.0).abs()) };
        match row {
            1 => argb_px(0xffffffff, tri(w as f64)),
            _ => argb_px(0xff000000, tri(w as f64 * 0.9)),
        }
    });
}

/// `filter: drop-shadow(dx dy blur #000)` of an image region drawn at `dst`.
#[allow(clippy::too_many_arguments)]
pub fn drop_shadow(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, file: &str, src: Option<[f64; 4]>, dst: &PxRect, off: (f64, f64), blur: f64, alpha: f64) {
    if !screen.css_filters {
        return;
    }
    let Some(img) = sprites.load_image(file) else {
        return;
    };
    let [sx, sy, sw, sh] = src.unwrap_or([0.0, 0.0, img.width as f64, img.height as f64]);
    let (x0, y0, x1, y1) = css.dev_rect(dst);
    let (w, h) = ((x1 - x0).max(0) as usize, (y1 - y0).max(0) as usize);
    if w == 0 || h == 0 {
        return;
    }
    let sigma = blur / 2.0 * css.zoom;
    let pad = (sigma * 3.0).ceil() as usize + 1;
    let key = format!("css-dshadow:{file}:{sx},{sy},{sw},{sh}:{w}x{h}:{sigma}");
    let Some(bmp) = screen.cached_surface(&key, || {
        let src = resample_region(&img, sx, sy, sw, sh, w, h);
        let (bw, bh) = (w + pad * 2, h + pad * 2);
        let mut a = vec![0f32; bw * bh];
        for y in 0..h {
            for x in 0..w {
                a[(y + pad) * bw + x + pad] = src.data[(y * w + x) * 4 + 3] as f32 / 255.0;
            }
        }
        blur_alpha(&mut a, bw, bh, sigma);
        Some(alpha_bitmap(&a, bw, bh, 0x000000, 1.0))
    }) else {
        return;
    };
    let dx = x0 + (off.0 * css.zoom).round() as i32 - pad as i32;
    let dy = y0 + (off.1 * css.zoom).round() as i32 - pad as i32;
    screen.blit_device(&key, &bmp, dx, dy, &opts(alpha));
}

/// Gaussian blur approximated by three box blurs.
pub fn blur_alpha(a: &mut [f32], w: usize, h: usize, sigma: f64) {
    if sigma <= 0.0 {
        return;
    }
    let r = ((sigma * sigma * 4.0 + 1.0).sqrt() / 2.0).round().max(1.0) as usize;
    let mut tmp = vec![0f32; a.len()];
    for _ in 0..3 {
        box_pass(a, &mut tmp, w, h, r, true);
        box_pass(&tmp, a, w, h, r, false);
    }
}

fn box_pass(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize, horizontal: bool) {
    let (n, lines) = if horizontal { (w, h) } else { (h, w) };
    let idx = |line: usize, i: usize| if horizontal { line * w + i } else { i * w + line };
    let norm = 1.0 / (2 * r + 1) as f32;
    for line in 0..lines {
        let mut acc = 0f32;
        for i in 0..=r.min(n - 1) {
            acc += src[idx(line, i)];
        }
        for i in 0..n {
            dst[idx(line, i)] = acc * norm;
            let add = i + r + 1;
            if add < n {
                acc += src[idx(line, add)];
            }
            if i >= r {
                acc -= src[idx(line, i - r)];
            }
        }
    }
}

pub fn alpha_bitmap(a: &[f32], w: usize, h: usize, rgb: u32, strength: f32) -> RgbaBitmap {
    let mut data = vec![0u8; w * h * 4];
    for (i, v) in a.iter().enumerate() {
        data[i * 4] = (rgb >> 16) as u8;
        data[i * 4 + 1] = (rgb >> 8) as u8;
        data[i * 4 + 2] = rgb as u8;
        data[i * 4 + 3] = (v * strength * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    RgbaBitmap { width: w, height: h, data }
}

/// `.tag`: colored pill with a darkening gradient.
pub fn tag(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, bg: u32, alpha: f64) {
    let z = css.zoom;
    let c = rgb(bg);
    css::paint(screen, css, r, &format!("tag{bg:08x}"), &opts(alpha), move |x, y, w, h| {
        let d = sdf(x as f64 + 0.5, y as f64 + 0.5, 0.0, 0.0, w as f64, h as f64, 3.0 * z);
        let cov = (0.5 - d).clamp(0.0, 1.0);
        let t = (y as f64 + 0.5) / h as f64;
        let k = 0.3 * (1.0 - t);
        let p = over([0.0, 0.0, 0.0, k], [c[0], c[1], c[2], 1.0]);
        to_px([p[0], p[1], p[2], cov * ((bg >> 24) as f64 / 255.0)])
    });
}

/// `.block`: 1px `rgba(255,255,255,0.1)` border, radius 4, soft black
/// inner and outer 1px shadows.
pub fn block(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, alpha: f64) {
    let z = css.zoom;
    let area = PxRect::new(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0);
    css::paint(screen, css, &area, "block", &opts(alpha), move |x, y, w, h| {
        let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
        let m = 2.0 * z;
        let d = sdf(px, py, m, m, w as f64 - m, h as f64 - m, 4.0 * z) / z;
        let border = if (-1.0..0.0).contains(&d) { 0.1 } else { 0.0 };
        let outer = if d >= 0.0 { 0.6 * blur_cov(d, 0.5) } else { 0.0 };
        let inner = if d < -1.0 { 0.6 * blur_cov(-(d + 1.0), 0.5) } else { 0.0 };
        if border > 0.0 {
            let p = over([255.0, 255.0, 255.0, border], [0.0, 0.0, 0.0, 0.0]);
            to_px(p)
        } else {
            to_px([0.0, 0.0, 0.0, outer.max(inner)])
        }
    });
}

/// The outer `box-shadow` of `.framed` / `a.option`:
/// `0 0 1px 2px rgba(0,0,0,.5), 0 2px 4px rgba(0,0,0,.25)`.
fn outer_shadow(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, alpha: f64) {
    let z = css.zoom;
    let m = 8.0;
    let area = PxRect::new(r.x - m, r.y - m, r.w + 2.0 * m, r.h + 2.0 * m);
    css::paint(screen, css, &area, "framedOuter", &opts(alpha), move |x, y, w, h| {
        let (px, py) = ((x as f64 + 0.5) / z, (y as f64 + 0.5) / z);
        let (bw, bh) = (w as f64 / z - 2.0 * m, h as f64 / z - 2.0 * m);
        let d = sdf(px, py, m, m, m + bw, m + bh, 0.0);
        if d < 0.0 {
            return [0, 0, 0, 0];
        }
        let a1 = 0.5 * blur_cov(d - 2.0, 0.5);
        let d2 = sdf(px, py, m, m + 2.0, m + bw, m + 2.0 + bh, 0.0);
        let a2 = 0.25 * blur_cov(d2, 2.0);
        to_px([0.0, 0.0, 0.0, a1 + a2 * (1.0 - a1)])
    });
}

/// `background: url(shadedBordersSoft.png) 100% 100%, url(darkNoise.jpg)`.
fn noise_bg(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, r: &PxRect, pad: &PxRect, alpha: f64) {
    let o = BlitOpts { alpha_scale: alpha, keep_text: false, ..Default::default() };
    css::fill(screen, css, r, 0xff000000);
    css::tiled(screen, sprites, css, "darkNoise.jpg", r, (pad.x - r.x, pad.y - r.y), (true, true), &o);
    css::image(screen, sprites, css, "shadedBordersSoft.png", None, pad, &o);
}

/// `.framed`: `frameBorder.png 3 round` border image over the noise
/// background, with its inner and outer shadows. `r` is the border box.
pub fn framed(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, r: &PxRect, alpha: f64) {
    outer_shadow(screen, css, r, alpha);
    let pad = r.inset(3.0, 3.0, 3.0, 3.0);
    noise_bg(screen, sprites, css, r, &pad, alpha);
    // inset 0 0 6px 1px rgba(0,0,0,.5) on the padding box
    let z = css.zoom;
    css::paint(screen, css, &pad, "framedInset", &opts(alpha), move |x, y, w, h| {
        let (px, py) = ((x as f64 + 0.5) / z, (y as f64 + 0.5) / z);
        let e = px.min(py).min(w as f64 / z - px).min(h as f64 / z - py);
        to_px([0.0, 0.0, 0.0, 0.5 * blur_cov(e - 1.0, 3.0)])
    });
    border_image(screen, sprites, css, r, alpha);
}

/// `border-image: url(frameBorder.png) 3 round` with a 3px border.
fn border_image(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, r: &PxRect, alpha: f64) {
    let Some(img) = sprites.load_image("frameBorder.png") else {
        return;
    };
    let z = css.zoom;
    css::paint(screen, css, r, "frameBorder", &opts(alpha), move |x, y, w, h| {
        let (cx, cy) = ((x as f64 + 0.5) / z, (y as f64 + 0.5) / z);
        let (bw, bh) = (w as f64 / z, h as f64 / z);
        let edge = |c: f64, len: f64| -> Option<f64> {
            // Position in the 9px source along one axis; None in the middle.
            if c < 3.0 {
                Some(c)
            } else if c >= len - 3.0 {
                Some(6.0 + (c - (len - 3.0)))
            } else {
                let l = len - 6.0;
                let n = (l / 3.0).round().max(1.0);
                let tile = l / n;
                Some(3.0 + ((c - 3.0) % tile) / tile * 3.0)
            }
        };
        let in_x = cx < 3.0 || cx >= bw - 3.0;
        let in_y = cy < 3.0 || cy >= bh - 3.0;
        if !in_x && !in_y {
            return [0, 0, 0, 0];
        }
        let (Some(sx), Some(sy)) = (edge(cx, bw), edge(cy, bh)) else {
            return [0, 0, 0, 0];
        };
        let (sx, sy) = ((sx as usize).min(8), (sy as usize).min(8));
        let i = (sy * img.width + sx) * 4;
        [img.data[i], img.data[i + 1], img.data[i + 2], img.data[i + 3]]
    });
}

/// `a.option` (and `.framed.close`): 1px bevelled border, noise background,
/// inset shadows. White border on `:hover`.
pub fn option(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, r: &PxRect, hover: bool, alpha: f64) {
    outer_shadow(screen, css, r, alpha);
    let pad = r.inset(1.0, 1.0, 1.0, 1.0);
    noise_bg(screen, sprites, css, r, &pad, alpha);
    let z = css.zoom;
    css::paint(screen, css, r, if hover { "optionChromeH" } else { "optionChrome" }, &opts(alpha), move |x, y, w, h| {
        let (px, py) = ((x as f64 + 0.5) / z, (y as f64 + 0.5) / z);
        let (bw, bh) = (w as f64 / z, h as f64 / z);
        let (t, b, l, rr) = (py, bh - py, px, bw - px);
        let m = t.min(b).min(l).min(rr);
        if m < 1.0 {
            let c = if hover {
                0xffffff
            } else if m == t {
                0xece2b6
            } else if m == rr {
                0x875526
            } else if m == b {
                0x733726
            } else {
                0xdfbc9a
            };
            let c = rgb(c);
            return to_px([c[0], c[1], c[2], 1.0]);
        }
        let (et, eb, el, er) = (t - 1.0, b - 1.0, l - 1.0, rr - 1.0);
        let light = if eb >= -1.0 && (et < 2.0 || el < 1.0 || er < 1.0) { 0.5 } else { 0.0 };
        let e = et.min(eb).min(el).min(er);
        let dark = blur_cov(e - 2.0, 1.0);
        to_px(over([0.0, 0.0, 0.0, dark], [255.0, 255.0, 255.0, light]))
    });
}

/// `.crate` with its `upgradeFrame.png` frame, or `.crate.noFrame`.
#[allow(clippy::too_many_arguments)]
pub fn crate_box(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, r: &PxRect, file: &str, src: [f64; 2], enabled: bool, highlighted: bool, hover: bool, noframe: bool, alpha: f64) {
    let lifted = hover || highlighted;
    let r = if lifted { r.offset(0.0, -1.0) } else { *r };
    let a = if noframe && !(enabled || hover) { alpha * 0.3 } else { alpha };
    if !noframe {
        rrect(screen, css, &r, 0x40000000, 0.0, a);
    }
    let icon_src = [src[0], src[1], 48.0, 48.0];
    drop_shadow(screen, sprites, css, file, Some(icon_src), &r, (0.0, 3.0), 2.0, a);
    css::image(screen, sprites, css, file, Some(icon_src), &r, &opts(a));
    if !noframe {
        let fx = if !enabled {
            60.0
        } else if lifted {
            120.0
        } else {
            0.0
        };
        let fr = PxRect::new(r.x - 6.0, r.y - 6.0, 60.0, 60.0);
        css::image(screen, sprites, css, "upgradeFrame.png", Some([fx, 0.0, 60.0, 60.0]), &fr, &opts(a));
    } else if highlighted {
        // box-shadow: 0 0 12px -4px #fff inset, 0 0 0 1px rgba(255,255,255,.65)
        let z = css.zoom;
        let area = PxRect::new(r.x - 1.0, r.y - 1.0, r.w + 2.0, r.h + 2.0);
        css::paint(screen, css, &area, "crateHighlight", &opts(a), move |x, y, w, h| {
            let (px, py) = ((x as f64 + 0.5) / z - 1.0, (y as f64 + 0.5) / z - 1.0);
            let (bw, bh) = (w as f64 / z - 2.0, h as f64 / z - 2.0);
            if px < 0.0 || py < 0.0 || px >= bw || py >= bh {
                return argb_px(0xffffffff, 0.65);
            }
            let e = px.min(py).min(bw - px).min(bh - py);
            argb_px(0xffffffff, blur_cov(e + 4.0, 6.0))
        });
    }
}

/// `input[type=text]` (white field) or a read-only one (transparent).
#[allow(clippy::too_many_arguments)]
pub fn input(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, value: &str, placeholder: &str, caret: Option<usize>, align: Align, readonly: bool, font: Font, alpha: f64) {
    field(screen, css, r, readonly, alpha);
    let inner = r.inset(1.0, 2.0, 1.0, 2.0);
    css::clip(screen, css, &inner);
    let (text, color) = if value.is_empty() { (placeholder, 0xff757575) } else { (value, if readonly { 0xffcccccc } else { 0xff000000 }) };
    let shadows: &[Shadow] = if readonly { &[Shadow::new(0.0, 1.0, 0.0, 0xff000000)] } else { &[] };
    let st = TextStyle::new(font, color).shadows(shadows).opacity(alpha);
    let tw = css::text_width(&st, text);
    // Keep the caret in view for long values.
    let caret_x = caret.map(|c| css::text_width(&st, &value.chars().take(c).collect::<String>()));
    let mut x = match align {
        Align::Left => inner.x,
        Align::Center => inner.x + (inner.w - tw) / 2.0,
        Align::Right => inner.right() - tw,
    };
    if let Some(cx) = caret_x {
        if x + cx > inner.right() - 1.0 {
            x = inner.right() - 1.0 - cx;
        }
    }
    let line = PxRect::new(x, inner.y, tw, inner.h);
    css::text_in(screen, css, &line, Align::Left, text, &st);
    if let Some(cx) = caret_x {
        let c = PxRect::new((x + cx).round(), inner.y + 1.0, 1.0, inner.h - 2.0);
        rrect(screen, css, &c, if readonly { 0xffffffff } else { 0xff000000 }, 0.0, alpha);
    }
    css::unclip(screen);
}

fn field(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, readonly: bool, alpha: f64) {
    let z = css.zoom;
    css::paint(screen, css, r, if readonly { "fieldRO" } else { "field" }, &opts(alpha), move |x, y, w, h| {
        let (px, py) = ((x as f64 + 0.5) / z, (y as f64 + 0.5) / z);
        let (bw, bh) = (w as f64 / z, h as f64 / z);
        let d = sdf(px, py, 0.0, 0.0, bw, bh, if readonly { 0.0 } else { 4.0 });
        let cov = (0.5 - d * z).clamp(0.0, 1.0);
        if cov <= 0.0 {
            return [0, 0, 0, 0];
        }
        let (t, b, l, rr) = (py, bh - py, px, bw - px);
        let m = t.min(b).min(l).min(rr);
        if m < 1.0 {
            if readonly {
                return to_px([255.0, 255.0, 255.0, 0.25 * cov]);
            }
            let c = rgb(if m == t {
                0xece2b6
            } else if m == rr {
                0x875526
            } else if m == b {
                0x733726
            } else {
                0xdfbc9a
            });
            return to_px([c[0], c[1], c[2], cov]);
        }
        if readonly {
            return [0, 0, 0, 0];
        }
        // inset 0 0 0 1px rgba(0,0,0,.5), 0 1px 2px rgba(0,0,0,.5)
        let ring: f64 = if m < 2.0 { 0.5 } else { 0.0 };
        let top = 0.5 * blur_cov(t - 2.0, 1.0);
        to_px(over([0.0, 0.0, 0.0, ring.max(top)], [255.0, 255.0, 255.0, cov]))
    });
}

/// A `textarea`: characters wrap anywhere (`word-wrap: break-word` on a code).
#[allow(clippy::too_many_arguments)]
pub fn textarea(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, value: &str, font: Font, color: u32, caret: Option<usize>, alpha: f64) {
    let readonly = color != 0xff000000;
    field(screen, css, r, readonly, alpha);
    let inner = r.inset(3.0, 3.0, 3.0, 3.0);
    css::clip(screen, css, &inner);
    let st = TextStyle::new(font, color).opacity(alpha);
    let lh = 15.0;
    let mut line = String::new();
    let mut lw = 0.0;
    let mut y = inner.y;
    let mut n = 0usize;
    let mut caret_at = None;
    for ch in value.chars() {
        let cw = css::text_width(&st, &ch.to_string());
        if lw + cw > inner.w && !line.is_empty() {
            css::text_in(screen, css, &PxRect::new(inner.x, y, inner.w, lh), Align::Left, &line, &st);
            line.clear();
            lw = 0.0;
            y += lh;
            if y > inner.bottom() {
                break;
            }
        }
        if caret == Some(n) {
            caret_at = Some((inner.x + lw, y));
        }
        line.push(ch);
        lw += cw;
        n += 1;
    }
    if !line.is_empty() && y <= inner.bottom() {
        css::text_in(screen, css, &PxRect::new(inner.x, y, inner.w, lh), Align::Left, &line, &st);
    }
    if caret.is_some() && caret_at.is_none() {
        caret_at = Some((inner.x + lw, y));
    }
    if let Some((cx, cy)) = caret_at {
        rrect(screen, css, &PxRect::new(cx.round(), cy + 1.0, 1.0, lh - 2.0), color | 0xff000000, 0.0, alpha);
    }
    css::unclip(screen);
}

/// `#prompt h3:before/:after`: the feathers either side of the title.
pub fn feathers(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, r: &PxRect, alpha: f64) {
    let o = opts(alpha);
    css::image(screen, sprites, css, "featherLeft.png", None, &PxRect::new(r.x - 39.0, r.y - 4.0, 39.0, 23.0), &o);
    css::image(screen, sprites, css, "featherRight.png", None, &PxRect::new(r.right(), r.y - 4.0, 39.0, 23.0), &o);
}

/// `.langSelectButton` box-shadows (normal and `:hover`/`.selected`).
pub fn lang_button(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, hl: bool, alpha: f64) {
    let z = css.zoom;
    let area = PxRect::new(r.x - 4.0, r.y - 4.0, r.w + 8.0, r.h + 12.0);
    css::paint(screen, css, &area, if hl { "langHl" } else { "lang" }, &opts(alpha), move |x, y, w, h| {
        let (px, py) = ((x as f64 + 0.5) / z - 4.0, (y as f64 + 0.5) / z - 4.0);
        let (bw, bh) = (w as f64 / z - 8.0, h as f64 / z - 12.0);
        let d = sdf(px, py, 0.0, 0.0, bw, bh, 3.0);
        if d >= 0.0 {
            // outer: 0 2px 2px #000 (hover: 0 4px 2px 2px #000)
            let (dy, spread) = if hl { (4.0, 2.0) } else { (2.0, 0.0) };
            let d2 = sdf(px, py, -spread, dy - spread, bw + spread, bh + dy + spread, 3.0);
            return to_px([0.0, 0.0, 0.0, blur_cov(d2, 1.0)]);
        }
        let e = -d;
        let bg = if hl { [50.0, 50.0, 50.0, 0.25] } else { [0.0, 0.0, 0.0, 0.0] };
        let glow = if hl { 0.6 * blur_cov(e - 2.0 - (py - 1.0).max(0.0) * 0.0, 2.0) } else { 0.2 * blur_cov(e - (py >= 1.0) as u8 as f64, 2.0) };
        let mut c = over([128.0, 255.0, 255.0, glow], bg);
        let top = if hl { if e < 1.0 { 1.0 } else { 0.0 } } else if py < 1.0 { 0.5 } else { 0.0 };
        c = over([255.0, 255.0, 255.0, top], c);
        to_px(c)
    });
}

/// `.close` "x" (Comic Sans MS bold 16px), drawn at the padding-box origin
/// of a `.close` element whose content box starts at (`x`, `y`) with line
/// height `lh`.
pub fn close_x(screen: &mut ScreenBuffer, css: &Css, x: f64, y: f64, lh: f64, hover: bool, alpha: f64) -> f64 {
    let font = Font::new(Family::ComicSans, 16.0).bold();
    let st = TextStyle::new(font, if hover { 0xffffffff } else { 0xffcccccc })
        .shadows(if hover { SH_CLOSE_HOVER } else { SH_CLOSE })
        .opacity(alpha);
    css::text_in(screen, css, &PxRect::new(x, y, 0.0, lh), Align::Left, "x", &st)
}

/// Width of the `.close` "x".
pub fn close_w() -> f64 {
    css::measure(&Font::new(Family::ComicSans, 16.0).bold(), "x", 0.0)
}

/// A screen-blended linear gradient (`mix-blend-mode: screen`), used by
/// crate and building tooltips: `linear-gradient(125deg, c 0%, transparent 20%)`.
pub fn corner_glow(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, c: u32) {
    let ang = 125f64.to_radians();
    let (dx, dy) = (ang.sin(), -ang.cos());
    let col = rgb(c);
    let o = BlitOpts { additive: true, ..Default::default() };
    css::paint(screen, css, r, &format!("glow{c:06x}"), &o, move |x, y, w, h| {
        let (w, h) = (w as f64, h as f64);
        let len = (w * dx).abs() + (h * dy).abs();
        let t = ((x as f64 + 0.5 - w / 2.0) * dx + (y as f64 + 0.5 - h / 2.0) * dy) / len + 0.5;
        let a = (1.0 - t / 0.2).clamp(0.0, 1.0);
        to_px([col[0], col[1], col[2], a])
    });
}

/// An image region drawn like a CSS box of `w`×`h` at (`x`, `y`) with
/// `transform: rotate(deg) scale(s)` about its center, plus an optional
/// `filter: drop-shadow` (offset, blur, color with alpha) and `brightness`.
#[allow(clippy::too_many_arguments)]
pub fn transformed(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    css: &Css,
    file: &str,
    src: [f64; 4],
    (x, y, w, h): (f64, f64, f64, f64),
    deg: f64,
    scale: f64,
    shadows: &[(f64, f64, f64, u32)],
    brightness: f64,
    alpha: f64,
) {
    let Some(img) = sprites.load_image(file) else {
        return;
    };
    let z = css.zoom;
    // Quantize so animation frames share cache entries.
    let deg = (deg * 4.0).round() / 4.0;
    let scale = (scale * 200.0).round() / 200.0;
    if scale <= 0.0 {
        return;
    }
    let (sw, sh) = (w * scale * z, h * scale * z);
    let (sin, cos) = deg.to_radians().sin_cos();
    let bw = (sw * cos.abs() + sh * sin.abs()).ceil() as usize + 2;
    let bh = (sw * sin.abs() + sh * cos.abs()).ceil() as usize + 2;
    let key = format!("css-rot:{file}:{:?}:{w}x{h}:{deg}:{scale}:{z}", src);
    let Some(bmp) = screen.cached_surface(&key, || {
        let mut data = vec![0u8; bw * bh * 4];
        let (cx, cy) = (bw as f64 / 2.0, bh as f64 / 2.0);
        let (kx, ky) = (src[2] / sw, src[3] / sh);
        for dy in 0..bh {
            for dx in 0..bw {
                let (px, py) = (dx as f64 + 0.5 - cx, dy as f64 + 0.5 - cy);
                // inverse rotation into the scaled, unrotated box
                let u = px * cos + py * sin + sw / 2.0;
                let v = -px * sin + py * cos + sh / 2.0;
                if u < -1.0 || v < -1.0 || u > sw + 1.0 || v > sh + 1.0 {
                    continue;
                }
                let p = bilinear(&img, src, u * kx - 0.5, v * ky - 0.5);
                data[(dy * bw + dx) * 4..(dy * bw + dx) * 4 + 4].copy_from_slice(&p);
            }
        }
        Some(RgbaBitmap { width: bw, height: bh, data })
    }) else {
        return;
    };
    let ox = ((x + w / 2.0) * z - bw as f64 / 2.0).round() as i32;
    let oy = ((y + h / 2.0) * z - bh as f64 / 2.0).round() as i32;
    let shadows = if screen.css_filters { shadows } else { &[] };
    for (i, &(sx, sy, blur, color)) in shadows.iter().enumerate() {
        let sigma = blur / 2.0 * z;
        let pad = (sigma * 3.0).ceil() as usize + 1;
        let skey = format!("{key}:sh{i}:{sigma}:{color:08x}");
        let Some(sb) = screen.cached_surface(&skey, || {
            let (ew, eh) = (bw + pad * 2, bh + pad * 2);
            let mut a = vec![0f32; ew * eh];
            for yy in 0..bh {
                for xx in 0..bw {
                    a[(yy + pad) * ew + xx + pad] = bmp.data[(yy * bw + xx) * 4 + 3] as f32 / 255.0;
                }
            }
            blur_alpha(&mut a, ew, eh, sigma);
            Some(alpha_bitmap(&a, ew, eh, color & 0xffffff, (color >> 24) as f32 / 255.0))
        }) else {
            continue;
        };
        let o = BlitOpts { alpha_scale: alpha, keep_text: false, ..Default::default() };
        screen.blit_device(&skey, &sb, ox + (sx * z).round() as i32 - pad as i32, oy + (sy * z).round() as i32 - pad as i32, &o);
    }
    let brightness = if screen.css_filters { brightness } else { 1.0 };
    let o = BlitOpts { alpha_scale: alpha, brightness, keep_text: false, ..Default::default() };
    screen.blit_device(&key, &bmp, ox, oy, &o);
}

fn bilinear(img: &crate::tui::sprites::DecodedImage, src: [f64; 4], u: f64, v: f64) -> [u8; 4] {
    let (x0, y0) = (u.floor(), v.floor());
    let (fx, fy) = (u - x0, v - y0);
    let mut acc = [0f64; 4];
    for (dx, dy, wgt) in [(0.0, 0.0, (1.0 - fx) * (1.0 - fy)), (1.0, 0.0, fx * (1.0 - fy)), (0.0, 1.0, (1.0 - fx) * fy), (1.0, 1.0, fx * fy)] {
        let (sx, sy) = (x0 + dx, y0 + dy);
        if sx < 0.0 || sy < 0.0 || sx >= src[2] || sy >= src[3] || wgt <= 0.0 {
            continue;
        }
        let (ix, iy) = ((src[0] + sx) as usize, (src[1] + sy) as usize);
        if ix >= img.width || iy >= img.height {
            continue;
        }
        let i = (iy * img.width + ix) * 4;
        let a = img.data[i + 3] as f64 / 255.0 * wgt;
        acc[0] += img.data[i] as f64 * a;
        acc[1] += img.data[i + 1] as f64 * a;
        acc[2] += img.data[i + 2] as f64 * a;
        acc[3] += a;
    }
    if acc[3] <= 0.0 {
        return [0, 0, 0, 0];
    }
    [(acc[0] / acc[3]).round() as u8, (acc[1] / acc[3]).round() as u8, (acc[2] / acc[3]).round() as u8, (acc[3] * 255.0).round().min(255.0) as u8]
}

/// `.particle.title`: `background: rgba(0,0,0,.5)`, `border-radius: 16px`,
/// `box-shadow: 0 0 8px 8px rgba(0,0,0,.5)`.
pub fn particle_plate(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, alpha: f64) {
    let z = css.zoom;
    let m = 20.0;
    let area = PxRect::new(r.x - m, r.y - m, r.w + 2.0 * m, r.h + 2.0 * m);
    css::paint(screen, css, &area, "particlePlate", &opts(alpha), move |x, y, w, h| {
        let (px, py) = ((x as f64 + 0.5) / z, (y as f64 + 0.5) / z);
        let (bw, bh) = (w as f64 / z - 2.0 * m, h as f64 / z - 2.0 * m);
        let d = sdf(px, py, m, m, m + bw, m + bh, 16.0_f64.min(bh / 2.0).min(bw / 2.0));
        let inside = (0.5 - d * z).clamp(0.0, 1.0);
        let shadow = if d > 0.0 { blur_cov(d - 8.0, 4.0) } else { 0.0 };
        to_px([0.0, 0.0, 0.0, 0.5 * inside + 0.5 * shadow * (1.0 - inside)])
    });
}
