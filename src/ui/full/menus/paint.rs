//! Boxes of the menu pages: `.framed`/`a.option`/`.sliderBox` frames, range
//! inputs, `.section` and `.subsection .title` headers, `.block`, `.menuClose`
//! and CSS `drop-shadow` filters, all as cached device-pixel painters.

use std::sync::Arc;

use crate::tui::font::RgbaBitmap;
use crate::tui::screen::{BlitOpts, ScreenBuffer};
use crate::tui::sprites::{resample_region, DecodedImage, SpriteAtlas};
use crate::ui::css::{self, line_metrics, Align, Css, Family, Font, PxRect, Shadow, TextStyle, SHADOW_SOFT};

/// `border-color: #ece2b6 #875526 #733726 #dfbc9a` (top right bottom left).
pub const FRAME: [u32; 4] = [0xece2b6, 0x875526, 0x733726, 0xdfbc9a];
pub const FRAME_HOVER: [u32; 4] = [0xffffff; 4];
pub const FRAME_WARNING: [u32; 4] = [0xcc0000; 4];
pub const FRAME_WARNING_HOVER: [u32; 4] = [0xff3333; 4];

/// Standard normal CDF.
pub fn phi(x: f64) -> f64 {
    // Abramowitz-Stegun 7.1.26 on erf.
    let z = x / std::f64::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.3275911 * z.abs());
    let y = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * (-z * z).exp();
    0.5 * (1.0 + if z >= 0.0 { y } else { -y })
}

/// Coverage of a Gaussian-blurred rectangle at `(u, v)`.
fn rect_cov(u: f64, v: f64, x0: f64, y0: f64, x1: f64, y1: f64, sigma: f64) -> f64 {
    if sigma <= 0.0 {
        return if u >= x0 && u < x1 && v >= y0 && v < y1 { 1.0 } else { 0.0 };
    }
    (phi((u - x0) / sigma) - phi((u - x1) / sigma)) * (phi((v - y0) / sigma) - phi((v - y1) / sigma))
}

fn over(dst: [f64; 4], rgb: u32, a: f64) -> [f64; 4] {
    let (r, g, b) = (((rgb >> 16) & 255) as f64, ((rgb >> 8) & 255) as f64, (rgb & 255) as f64);
    let out_a = a + dst[3] * (1.0 - a);
    if out_a <= 0.0 {
        return [0.0; 4];
    }
    let mix = |s: f64, d: f64| (s * a + d * dst[3] * (1.0 - a)) / out_a;
    [mix(r, dst[0]), mix(g, dst[1]), mix(b, dst[2]), out_a]
}

fn px(c: [f64; 4]) -> [u8; 4] {
    [c[0].round() as u8, c[1].round() as u8, c[2].round() as u8, (c[3] * 255.0).round().clamp(0.0, 255.0) as u8]
}

fn sample(img: &DecodedImage, x: f64, y: f64) -> [f64; 4] {
    let ix = (x.floor() as isize).rem_euclid(img.width as isize) as usize;
    let iy = (y.floor() as isize).rem_euclid(img.height as isize) as usize;
    let i = (iy * img.width + ix) * 4;
    let d = &img.data;
    [d[i] as f64, d[i + 1] as f64, d[i + 2] as f64, d[i + 3] as f64 / 255.0]
}

/// `.framed, a.option, .sliderBox`: 1px bevel border, `shadedBordersSoft.png`
/// stretched over tiled `darkNoise.jpg`, the inset and outer box-shadows.
pub fn frame(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, c: &Css, r: &PxRect, border: [u32; 4], alpha: f64) {
    let (Some(noise), Some(soft)) = (sprites.load_image("darkNoise.jpg"), sprites.load_image("shadedBordersSoft.png")) else {
        return;
    };
    const PAD: f64 = 5.0;
    let outer = r.inset(-PAD, -PAD, -PAD, -PAD);
    let (bw, bh, z) = (r.w, r.h, c.zoom);
    let key = format!("menu-frame:{:06x}{:06x}{:06x}{:06x}:{bw:.1}x{bh:.1}:{z}", border[0], border[1], border[2], border[3]);
    let opts = BlitOpts { alpha_scale: alpha, ..Default::default() };
    css::paint(screen, c, &outer, &key, &opts, move |x, y, _, _| {
        let u = (x as f64 + 0.5) / z - PAD;
        let v = (y as f64 + 0.5) / z - PAD;
        if u < 0.0 || v < 0.0 || u >= bw || v >= bh {
            // box-shadow: 0 0 1px 2px rgba(0,0,0,.5), 0 2px 4px rgba(0,0,0,.25)
            let a1 = 0.5 * rect_cov(u, v, -2.0, -2.0, bw + 2.0, bh + 2.0, 0.5);
            let a2 = 0.25 * rect_cov(u, v - 2.0, 0.0, 0.0, bw, bh, 2.0);
            return px([0.0, 0.0, 0.0, a1 + a2 * (1.0 - a1)]);
        }
        let edge_l = u < 1.0;
        let edge_r = u >= bw - 1.0;
        let edge_t = v < 1.0;
        let edge_b = v >= bh - 1.0;
        if edge_l || edge_r || edge_t || edge_b {
            let col = if edge_t { border[0] } else if edge_b { border[2] } else if edge_l { border[3] } else { border[1] };
            // border-radius: 2px leaves the corner pixel partly covered.
            let corner = (edge_l || edge_r) && (edge_t || edge_b);
            return px(over([0.0; 4], col, if corner { 0.4 } else { 1.0 }));
        }
        // Padding box: shadedBordersSoft (100% 100%) over darkNoise.
        let (pu, pv) = (u - 1.0, v - 1.0);
        let (pw, ph) = (bw - 2.0, bh - 2.0);
        let n = sample(&noise, pu, pv);
        let mut col = [n[0], n[1], n[2], 1.0];
        let s = sample(&soft, pu / pw * soft.width as f64, pv / ph * soft.height as f64);
        col = over(col, ((s[0] as u32) << 16) | ((s[1] as u32) << 8) | s[2] as u32, s[3]);
        // inset 0 1px 0 1px rgba(255,255,255,.5)
        if pu < 1.0 || pu >= pw - 1.0 || pv < 2.0 {
            col = over(col, 0xffffff, 0.5);
        }
        // inset 0 0 2px 2px #000
        let d = pu.min(pv).min(pw - pu).min(ph - pv);
        col = over(col, 0, phi((2.0 - d) / 1.0));
        px(col)
    });
}

/// Inner content box of an `a.option`.
pub const OPT_PAD: (f64, f64) = (4.0, 8.0);

/// `font-family: Merriweather; font-variant: small-caps; font-weight: bold`.
pub fn fancy(size: f64) -> Font {
    Font::new(Family::Merriweather, size).bold().small_caps()
}

pub const TEXT_SHADOW_1PX: &[Shadow] = &[Shadow::new(0.0, 1.0, 1.0, 0xff000000)];

/// One `a.option` button drawn at its border box `r` with right/left/center
/// aligned label lines.
#[allow(clippy::too_many_arguments)]
pub fn option_button(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    c: &Css,
    r: &PxRect,
    lines: &[String],
    font: Font,
    align: Align,
    border: [u32; 4],
    color: u32,
    alpha: f64,
) {
    frame(screen, sprites, c, r, border, alpha);
    let lh = font.size;
    let content = r.inset(1.0 + OPT_PAD.0, 1.0 + OPT_PAD.1, 1.0 + OPT_PAD.0, 1.0 + OPT_PAD.1);
    let style = TextStyle::new(font, 0xff000000 | color).shadows(TEXT_SHADOW_1PX).opacity(alpha);
    for (i, line) in lines.iter().enumerate() {
        let lr = PxRect::new(content.x, content.y + i as f64 * lh, content.w, lh);
        css::text_in(screen, c, &lr, align, line, &style);
    }
}

/// `.prefButton:after`: the 3px status light at `right: 3px; top: 50%`.
pub fn pref_light(screen: &mut ScreenBuffer, c: &Css, r: &PxRect, on: bool, alpha: f64) {
    let cx = r.right() - 1.0 - 3.0 - 1.5;
    let cy = r.y + 1.0 + (r.h - 2.0) / 2.0 - 1.0 + 1.5;
    let pad = 8.0;
    let area = PxRect::new(cx - pad, cy - pad, pad * 2.0, pad * 2.0);
    let z = c.zoom;
    let opts = BlitOpts { alpha_scale: alpha, ..Default::default() };
    css::paint(screen, c, &area, &format!("menu-light:{on}:{z}"), &opts, move |x, y, _, _| {
        let u = (x as f64 + 0.5) / z - pad;
        let v = (y as f64 + 0.5) / z - pad;
        // The 3px dot, rounded (border-radius 4px on a 3px box).
        let dot = (1.75 - u.hypot(v)).clamp(0.0, 1.0) * rect_cov(u, v, -1.5, -1.5, 1.5, 1.5, 0.0).max(0.0);
        if on {
            // box-shadow: 0 0 2px 0 #3cf, 0 0 6px 1px #33f
            let g2 = rect_cov(u, v, -2.5, -2.5, 2.5, 2.5, 3.0);
            let g1 = rect_cov(u, v, -1.5, -1.5, 1.5, 1.5, 1.0);
            let mut col = over([0.0; 4], 0x3333ff, g2);
            col = over(col, 0x33ccff, g1);
            px(over(col, 0xffffff, dot))
        } else {
            // rgba(255,255,255,.15) with box-shadow 1px 1px 0 rgba(255,255,255,.3)
            let sh = (1.75 - (u - 1.0).hypot(v - 1.0)).clamp(0.0, 1.0);
            let col = over([0.0; 4], 0xffffff, 0.3 * sh * (1.0 - dot));
            px(over(col, 0xffffff, 0.15 * dot))
        }
    });
}

/// `input[type=range]` (200x12 track, 12x12 thumb) with value 0..=100.
pub fn range(screen: &mut ScreenBuffer, c: &Css, r: &PxRect, value: f64, hover: bool) {
    let z = c.zoom;
    let pad = 6.0;
    let track = r.inset(-pad, -pad, -pad, -pad);
    let (w, h) = (r.w, r.h);
    css::paint(screen, c, &track, &format!("menu-range:{w:.1}x{h:.1}:{z}"), &BlitOpts::default(), move |x, y, _, _| {
        let u = (x as f64 + 0.5) / z - pad;
        let v = (y as f64 + 0.5) / z - pad;
        let inside = rounded(u, v, w, h, 4.0);
        // box-shadow: 0 0 4px #000
        let outer = rect_cov(u, v, 0.0, 0.0, w, h, 2.0);
        let mut col = over([0.0; 4], 0, outer * (1.0 - inside));
        if inside > 0.0 {
            let mut t = [0x99 as f64, 0x99 as f64, 0x99 as f64, 1.0];
            // inset 0 2px 3px rgba(0,0,0,.5)
            let a = 0.5 * (1.0 - rect_cov(u, v - 2.0, 0.0, 0.0, w, h, 1.5));
            t = over(t, 0, a);
            col = over(col, ((t[0] as u32) << 16) | ((t[1] as u32) << 8) | t[2] as u32, inside);
        }
        px(col)
    });
    let tx = r.x + (r.w - 12.0) * (value / 100.0).clamp(0.0, 1.0);
    let thumb = PxRect::new(tx, r.y, 12.0, 12.0);
    let base: u32 = if hover { 0xffffff } else { 0xcccccc };
    let area = thumb.inset(-pad, -pad, -pad, -pad);
    css::paint(screen, c, &area, &format!("menu-thumb:{base:06x}:{z}"), &BlitOpts::default(), move |x, y, _, _| {
        let u = (x as f64 + 0.5) / z - pad;
        let v = (y as f64 + 0.5) / z - pad;
        let inside = rounded(u, v, 12.0, 12.0, 4.0);
        // 0 1px 3px 1px rgba(0,0,0,.5)
        let sh = 0.5 * rect_cov(u, v - 1.0, -1.0, -1.0, 13.0, 13.0, 1.5);
        let mut col = over([0.0; 4], 0, sh * (1.0 - inside));
        if inside > 0.0 {
            // inset 0 0 4px #fff
            let d = u.min(v).min(12.0 - u).min(12.0 - v);
            let glow = 1.0 - phi(d / 2.0);
            let mut t = over([0.0, 0.0, 0.0, 1.0], base, 1.0);
            t = over(t, 0xffffff, (glow * 2.0).min(1.0));
            col = over(col, ((t[0] as u32) << 16) | ((t[1] as u32) << 8) | t[2] as u32, inside);
        }
        px(col)
    });
}

/// Coverage of a `w`x`h` box with `border-radius: rad` at `(u, v)`.
fn rounded(u: f64, v: f64, w: f64, h: f64, rad: f64) -> f64 {
    if u < 0.0 || v < 0.0 || u >= w || v >= h {
        return 0.0;
    }
    let cx = u.clamp(rad, w - rad);
    let cy = v.clamp(rad, h - rad);
    let d = (u - cx).hypot(v - cy);
    (rad - d + 0.5).clamp(0.0, 1.0)
}

/// Horizontal `linear-gradient` with alpha stops at even intervals.
fn stops(t: f64, s: &[f64]) -> f64 {
    let n = s.len() - 1;
    let p = (t * n as f64).clamp(0.0, n as f64);
    let i = (p.floor() as usize).min(n - 1);
    s[i] + (s[i + 1] - s[i]) * (p - i as f64)
}

/// `.section`: centered small-caps title between two fading hairlines on a
/// dark center band. `r` is the section box (42px tall).
pub fn section(screen: &mut ScreenBuffer, c: &Css, r: &PxRect, title: &str) {
    let z = c.zoom;
    let (w, h) = (r.w, r.h);
    css::paint(screen, c, r, &format!("menu-section:{w:.1}x{h:.1}:{z}"), &BlitOpts::default(), move |x, y, _, _| {
        let t = (x as f64 + 0.5) / z / w;
        let v = (y as f64 + 0.5) / z;
        if v < 1.0 || v >= h - 1.0 {
            [255, 255, 255, (stops(t, &[0.0, 0.0, 0.25, 0.0, 0.0]) * 255.0).round() as u8]
        } else {
            [0, 0, 0, (stops(t, &[0.0, 0.0, 0.5, 0.0, 0.0]) * 255.0).round() as u8]
        }
    });
    const SH: &[Shadow] = &[
        Shadow::new(0.0, -2.0, 6.0, 0x99ffffc8),
        Shadow::new(0.0, 1.0, 0.0, 0xff646464),
        Shadow::new(0.0, 2.0, 4.0, 0xff000000),
    ];
    let font = Font::new(Family::Merriweather, 28.0).small_caps();
    let style = TextStyle::new(font, 0xffffffff).shadows(SH);
    let line = PxRect::new(r.x + 16.0, r.y + 7.0, r.w - 32.0, 28.0);
    css::text_in(screen, c, &line, Align::Center, title, &style);
}

/// `.subsection div.title`: left black fade, half-width hairlines and the
/// title lines (22px, or 16px for `.update.small`). `r` is the title box.
pub fn subsection_title(screen: &mut ScreenBuffer, c: &Css, r: &PxRect, lines: &[String], size: f64, color: u32, alpha: f64) {
    let z = c.zoom;
    let (w, h) = (r.w, r.h);
    let line_w = (w - 16.0) * 0.5;
    let opts = BlitOpts { alpha_scale: alpha, ..Default::default() };
    css::paint(screen, c, r, &format!("menu-subtitle:{w:.1}x{h:.1}:{z}"), &opts, move |x, y, _, _| {
        let u = (x as f64 + 0.5) / z;
        let v = (y as f64 + 0.5) / z;
        if (v < 1.0 || v >= h - 1.0) && u < line_w {
            [255, 255, 255, (0.25 * (1.0 - u / line_w) * 255.0).round() as u8]
        } else {
            [0, 0, 0, (stops(u / w, &[0.5, 0.0, 0.0, 0.0]) * 255.0).round() as u8]
        }
    });
    let font = Font::new(Family::Merriweather, size);
    let style = TextStyle::new(font, 0xff000000 | color).shadows(SHADOW_SOFT).opacity(alpha);
    for (i, text) in lines.iter().enumerate() {
        let line = PxRect::new(r.x + 16.0, r.y + 7.0 + i as f64 * size, r.w - 16.0, size);
        css::text_in(screen, c, &line, Align::Left, text, &style);
    }
}

/// `.block`: 1px `rgba(255,255,255,.1)` rounded border with 1px black
/// shadows on both sides.
pub fn block(screen: &mut ScreenBuffer, c: &Css, r: &PxRect) {
    let z = c.zoom;
    let (w, h) = (r.w, r.h);
    let area = r.inset(-2.0, -2.0, -2.0, -2.0);
    css::paint(screen, c, &area, &format!("menu-block:{w:.1}x{h:.1}:{z}"), &BlitOpts::default(), move |x, y, _, _| {
        let u = (x as f64 + 0.5) / z - 2.0;
        let v = (y as f64 + 0.5) / z - 2.0;
        let outer = rounded(u, v, w, h, 4.0);
        let inner = rounded(u - 1.0, v - 1.0, w - 2.0, h - 2.0, 3.0);
        let ring = (outer - inner).max(0.0);
        let near_out = rounded(u + 1.0, v + 1.0, w + 2.0, h + 2.0, 5.0) - outer;
        let near_in = inner - rounded(u - 2.0, v - 2.0, w - 4.0, h - 4.0, 2.0);
        let mut col = over([0.0; 4], 0, 0.45 * (near_out.max(0.0) + near_in.max(0.0)).min(1.0));
        col = over(col, 0xffffff, 0.1 * ring);
        px(col)
    });
}

/// `.menuClose`: top-right `x` with a 36px bottom-left radius, its shadows
/// and hover tint. `r` is the box.
pub fn menu_close(screen: &mut ScreenBuffer, c: &Css, r: &PxRect, hover: bool) {
    let z = c.zoom;
    let (w, h) = (r.w, r.h);
    let pad = 14.0;
    let area = PxRect::new(r.x - pad, r.y, r.w + pad, r.h + pad);
    let sd = move |u: f64, v: f64| -> f64 {
        // Signed distance to the box with only the bottom-left corner rounded.
        let rad = 36.0;
        if u < rad && v > h - rad {
            (u - rad).hypot(v - (h - rad)) - rad
        } else {
            let dx = (-u).max(u - w);
            let dy = (-v).max(v - h);
            if dx > 0.0 || dy > 0.0 {
                dx.max(0.0).hypot(dy.max(0.0))
            } else {
                dx.max(dy)
            }
        }
    };
    css::paint(screen, c, &area, &format!("menu-close:{hover}:{w:.1}x{h:.1}:{z}"), &BlitOpts::default(), move |x, y, _, _| {
        let u = (x as f64 + 0.5) / z - pad;
        let v = (y as f64 + 0.5) / z;
        let d = sd(u, v);
        let inside = (0.5 - d).clamp(0.0, 1.0);
        // -2px 2px 8px #000 outside the box.
        let shadow = phi(-sd(u + 2.0, v - 2.0) / 4.0);
        let mut col = over([0.0; 4], 0, shadow * (1.0 - inside));
        if inside > 0.0 {
            let mut fill = [0.0; 4];
            if hover {
                fill = over(fill, 0xffffff, 0.05);
            }
            // inset 2px -2px 8px rgba(255,255,255,.1)
            let lit = phi(sd(u - 2.0, v + 2.0) / 4.0);
            fill = over(fill, 0xffffff, 0.1 * lit);
            col = [fill[0], fill[1], fill[2], fill[3] * inside + col[3] * (1.0 - inside)];
        }
        px(col)
    });
    const SH: &[Shadow] = &[Shadow::new(0.0, 0.0, 2.0, 0xff000000), Shadow::new(0.0, 0.0, 1.0, 0xff000000)];
    const SH_HOVER: &[Shadow] = &[Shadow::new(0.0, 0.0, 2.0, 0xffffffff)];
    let font = Font::new(Family::ComicSans, 24.0).bold();
    let style = TextStyle::new(font, 0xffffffff).shadows(if hover { SH_HOVER } else { SH });
    let baseline = r.y + 4.0 + line_metrics(&font).baseline_in(24.0);
    css::text(screen, c, r.x + 18.0, baseline, "x", &style);
}

/// Width of the `.menuClose` box.
pub fn menu_close_w() -> f64 {
    css::measure(&Font::new(Family::ComicSans, 24.0).bold(), "x", 0.0) + 30.0
}

/// `filter: drop-shadow(0 3px 2px #000)` of `src` of `file` drawn into `dst`:
/// the blurred alpha only. Draw the image itself afterwards.
pub fn drop_shadow(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, c: &Css, file: &str, src: [f64; 4], dst: &PxRect, alpha: f64) {
    if !screen.css_filters {
        return;
    }
    let (x0, y0, x1, y1) = c.dev_rect(dst);
    let (w, h) = ((x1 - x0).max(0) as usize, (y1 - y0).max(0) as usize);
    if w == 0 || h == 0 {
        return;
    }
    let sigma = c.zoom; // 2px blur radius = stdDeviation 1 CSS px
    let pad = (sigma * 3.0).ceil() as usize;
    let key = format!("menu-dshadow:{file}:{},{},{},{}:{w}x{h}", src[0], src[1], src[2], src[3]);
    let img: Option<Arc<DecodedImage>> = sprites.load_image(file);
    let Some(img) = img else {
        return;
    };
    let Some(bmp) = screen.cached_surface(&key, || {
        let shape = resample_region(&img, src[0], src[1], src[2], src[3], w, h);
        let (bw, bh) = (w + pad * 2, h + pad * 2);
        let mut a = vec![0f32; bw * bh];
        for y in 0..h {
            for x in 0..w {
                a[(y + pad) * bw + x + pad] = shape.data[(y * w + x) * 4 + 3] as f32 / 255.0;
            }
        }
        let a = blur(&a, bw, bh, sigma);
        let mut data = vec![0u8; bw * bh * 4];
        for (i, v) in a.iter().enumerate() {
            data[i * 4 + 3] = (v * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        Some(RgbaBitmap { width: bw, height: bh, data })
    }) else {
        return;
    };
    let off = (3.0 * c.zoom).round() as i32;
    let opts = BlitOpts { alpha_scale: alpha, ..Default::default() };
    screen.blit_device(&key, &bmp, x0 - pad as i32, y0 - pad as i32 + off, &opts);
}

fn blur(src: &[f32], w: usize, h: usize, sigma: f64) -> Vec<f32> {
    let r = (sigma * 3.0).ceil() as isize;
    let k: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f64 / (2.0 * sigma * sigma)).exp() as f32).collect();
    let sum: f32 = k.iter().sum();
    let k: Vec<f32> = k.iter().map(|v| v / sum).collect();
    let mut tmp = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            for (j, kv) in k.iter().enumerate() {
                let sx = x as isize + j as isize - r;
                if sx >= 0 && (sx as usize) < w {
                    acc += src[y * w + sx as usize] * kv;
                }
            }
            tmp[y * w + x] = acc;
        }
    }
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            for (j, kv) in k.iter().enumerate() {
                let sy = y as isize + j as isize - r;
                if sy >= 0 && (sy as usize) < h {
                    acc += tmp[sy as usize * w + x] * kv;
                }
            }
            out[y * w + x] = acc;
        }
    }
    out
}

/// A sprite with its `drop-shadow(0 3px 2px #000)`.
#[allow(clippy::too_many_arguments)]
pub fn shadowed(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, c: &Css, file: &str, src: [f64; 4], dst: &PxRect, alpha: f64) {
    drop_shadow(screen, sprites, c, file, src, dst, alpha);
    css::image(screen, sprites, c, file, Some(src), dst, &BlitOpts { alpha_scale: alpha, ..Default::default() });
}

/// `icons.png` cell `[x, y]` as a source rect.
pub fn icon_src(icon: [u16; 2]) -> [f64; 4] {
    [icon[0] as f64 * 48.0, icon[1] as f64 * 48.0, 48.0, 48.0]
}
