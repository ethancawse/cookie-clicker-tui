//! `#backgroundCanvas` behind the column and `#backgroundLeftCanvas`, drawn
//! like `Game.DrawBackground`: wallpaper, cookie shower, shine, big cookie,
//! cursors, milk, wrinklers, special tabs, particles and shaded borders.

use std::cell::RefCell;
use std::fmt::Write as _;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

use rayon::prelude::*;

use cookie_engine::data::DRAGON_LEVELS;
use cookie_engine::state::Wrinkler;
use cookie_engine::GameState;

use crate::tui::font::RgbaBitmap;
use crate::tui::screen::{BlitOpts, HitAction, ScreenBuffer, TooltipSource, WheelAction};
use crate::tui::sprites::{DecodedImage, SpriteAtlas};
use crate::ui::css::{self, measure, Family, Font, PxRect, TextStyle};
use crate::ui::full::View;
use crate::ui::helpers::{cookie_icons, fmt, get_loc, get_milk_visual};
use crate::ui::left_panel::{special_tab_tooltip, wrinkler_tooltip};
use crate::ui::state::UiState;

use super::gfx;

/// splitmix64: stable pseudo-random streams for the original's `Math.random()`
/// particles, so every redraw of a frame shows the same particles.
fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn unit(seed: u64, k: u64) -> f64 {
    (mix(seed ^ k.wrapping_mul(0x2545_f491_4f6c_dd1d)) >> 11) as f64 / (1u64 << 53) as f64
}

/// A particle on layer 2 (`Game.particlesDraw(2)`), resolved for this frame.
struct Particle {
    x: f64,
    y: f64,
    size: f64,
    rot: f64,
    icon: [u16; 2],
    opacity: f64,
}

impl Particle {
    fn queue(self, batch: &mut gfx::Batch, sprites: &mut SpriteAtlas, css: &css::Css, g: &GameState) {
        let (file, src) = if g.season == "fools" {
            ("smallDollars.png", [((self.rot * 100.0) as usize % 8) as f64 * 64.0, 0.0, 64.0, 64.0])
        } else {
            ("icons.png", [self.icon[0] as f64 * 48.0, self.icon[1] as f64 * 48.0, 48.0, 48.0])
        };
        let s = (src[2] * self.size).round();
        batch.rotated(sprites, css, file, Some(src), (self.x, self.y), (s, s), self.rot, self.opacity);
    }
}

/// The canvas box and `Game.cookieOriginX/Y`.
pub struct Frame {
    /// `#backgroundLeftCanvas`: `#sectionLeft` in whole CSS px.
    pub r: PxRect,
    pub ox: f64,
    pub oy: f64,
}

impl Frame {
    pub fn new(v: &View) -> Self {
        let l = v.lay.left;
        let r = PxRect::new(l.x, l.y, l.w.floor(), l.h.floor());
        Frame { r, ox: r.x + (r.w / 2.0).floor(), oy: r.y + (r.h * 0.4).floor() }
    }
}

/// `Game.particleAdd`'s icon pick.
fn pick_icon(g: &GameState, icons: &[[u16; 2]], seed: u64) -> [u16; 2] {
    if g.bakery_name.eq_ignore_ascii_case("ortiel") || unit(seed, 7) < 1.0 / 10000.0 {
        [17, 5]
    } else {
        icons[(unit(seed, 8) * icons.len() as f64) as usize % icons.len()]
    }
}

/// Window wallpaper (`Game.Background`: the background tiled at 512px, faded
/// toward the next grandmapocalypse stage, under `shadedBordersSoft.png`
/// stretched over the window) and the column's `.blackGradient` and
/// `.blackFiller`, at device resolution. Opaque; cached until it changes.
fn wallpaper(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, v: &View, f: &Frame, g: &GameState) -> Option<(String, Arc<RgbaBitmap>)> {
    let css = &v.css;
    let (bg, fade, fade_a) = crate::ui::full::background_pics(g);
    // elderWrathD creeps by 0.1% a frame; 1/64 steps keep the layer cached.
    let fade_a = (fade_a.clamp(0.0, 1.0) * 64.0).round() / 64.0;
    let base = sprites.load_image(&format!("{bg}.jpg"))?;
    let over = sprites.load_image(&format!("{fade}.jpg"))?;
    let borders = sprites.load_image("shadedBordersSoft.png")?;
    let grad = sprites.load_image("blackGradient.png")?;
    let (vw, vh, z) = (v.lay.vw, v.lay.vh, css.zoom);
    let (lx, ly) = (f.r.x, f.r.y);
    let (x0, y0, x1, y1) = css.dev_rect(&f.r);
    let (w, h) = ((x1 - x0).max(0) as usize, (y1 - y0).max(0) as usize);
    let key = format!("lc-wall:{bg}:{fade}:{fade_a}:{vw}x{vh}:{lx},{ly}:{w}x{h}:{z}");
    let bmp = screen.cached_surface(&key, || {
        let (bw, bh) = (borders.width as f64, borders.height as f64);
        let (gw, gh) = (grad.width as f64, grad.height as f64);
        let mut data = vec![0u8; w * h * 4];
        data.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
            let cy = ly + (y as f64 + 0.5) / z;
            for x in 0..w {
                let px = &mut row[x * 4..x * 4 + 4];
                if cy >= 300.0 + gh {
                    px.copy_from_slice(&[0, 0, 0, 255]);
                    continue;
                }
                let cx = lx + (x as f64 + 0.5) / z;
                let tile = |img: &DecodedImage| {
                    let (iw, ih) = (img.width as f64, img.height as f64);
                    gfx::sample(img, cx.rem_euclid(512.0) * iw / 512.0, cy.rem_euclid(512.0) * ih / 512.0, [0.0, 0.0, iw, ih], true)
                };
                let mut p = tile(&base);
                if fade_a > 0.0 {
                    let o = tile(&over);
                    for k in 0..4 {
                        p[k] = p[k] * (1.0 - fade_a) + o[k] * fade_a;
                    }
                }
                for layer in [
                    Some(gfx::sample(&borders, cx / vw * bw, cy / vh * bh, [0.0, 0.0, bw, bh], true)),
                    (cy >= 300.0).then(|| gfx::sample(&grad, gw / 2.0, cy - 300.0, [0.0, 0.0, gw, gh], true)),
                ]
                .into_iter()
                .flatten()
                {
                    for k in 0..4 {
                        p[k] = layer[k] + p[k] * (1.0 - layer[3]);
                    }
                }
                px.copy_from_slice(&gfx::unpremultiply(p));
            }
        });
        Some(RgbaBitmap { width: w, height: h, data })
    })?;
    Some((key, bmp))
}

/// A `fillPattern` of 512px tiles scrolling down: `pic` at `alpha`, its
/// pattern offset, and whether it is drawn with `'lighter'`.
struct Pattern {
    img: Arc<DecodedImage>,
    alpha: f64,
    y: f64,
    lighter: bool,
}

impl Pattern {
    /// `fillPattern(pic, 0, 0, w, h+512, 512, 512, 0, floor(t)%512)`.
    fn new(sprites: &mut SpriteAtlas, pic: &str, t: f64, alpha: f64, lighter: bool) -> Option<Pattern> {
        let y = (t.floor() as i64).rem_euclid(512) as f64;
        Some(Pattern { img: sprites.load_image(pic)?, alpha, y: if y > 0.0 { y - 512.0 } else { 0.0 }, lighter })
    }
}

/// The second shine, when enabled, rotates in reverse at half opacity.
struct Shine {
    sin: f64,
    cos: f64,
    alpha: f32,
    mirrored: bool,
}

struct Column {
    tile_offsets: [usize; 2],
    rotation: Option<(f64, f64)>,
}

impl Column {
    fn new(cx: f64, sox: f64, patterns: &[Option<Pattern>; 2], shine: &Shine) -> Self {
        let dx = cx - sox;
        Self {
            tile_offsets: patterns.each_ref().map(|p| p.as_ref().map_or(0, |p| (cx as usize % p.img.width) * 4)),
            rotation: (dx.abs() < 256.0).then(|| (dx * shine.cos, dx * shine.sin)),
        }
    }
}

// Keep the original division's rounding, including at half-byte blend boundaries.
const CHANNEL: [f32; 256] = {
    let mut table = [0.0; 256];
    let mut i = 0;
    while i < table.len() {
        table[i] = i as f32 / 255.0;
        i += 1;
    }
    table
};

#[inline]
fn composite(c: &mut [f32; 4], rgba: &[u8], opacity: f32, lighter: bool) {
    if rgba[3] == 0 {
        return;
    }
    let a = CHANNEL[rgba[3] as usize] * opacity;
    let src = [CHANNEL[rgba[0] as usize] * a, CHANNEL[rgba[1] as usize] * a, CHANNEL[rgba[2] as usize] * a, a];
    if lighter {
        for k in 0..4 {
            c[k] = (c[k] + src[k]).min(1.0);
        }
    } else {
        for k in 0..4 {
            c[k] = src[k] + c[k] * (1.0 - a);
        }
    }
}

thread_local! {
    /// The previous frame's composed canvas layer and what it shows: redrawn
    /// as is when nothing moved, else recomposed in place once the compositor
    /// has released it.
    static UNDER: RefCell<Option<(String, Arc<Vec<u32>>)>> = const { RefCell::new(None) };
    static COLUMNS: RefCell<Vec<Column>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn release_under_layer() {
    UNDER.take();
    COLUMNS.take();
}

/// Everything `Game.DrawBackground` paints on `#backgroundLeftCanvas` before
/// the falling cookies and the big cookie (cookie shower, snow, hearts and
/// the shine), composed like a canvas (`'lighter'` adds within the canvas)
/// and then over the wallpaper. Changes every frame, so it is composed into a
/// reused buffer and blitted uncached.
#[allow(clippy::too_many_arguments)]
fn under_layer(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    v: &View,
    f: &Frame,
    g: &GameState,
    patterns: &[Option<Pattern>; 2],
    (pic, rotation, lighter): (&str, Shine, bool),
) {
    let css = &v.css;
    let Some((wall_key, wall)) = wallpaper(screen, sprites, v, f, g) else {
        return;
    };
    let z = css.zoom;
    let (w, h) = (wall.width, wall.height);
    let (x0, y0, ..) = css.dev_rect(&f.r);
    // The shine image upscaled to its 512px box once, then rotated by lookup.
    let shine = sprites.load_image(pic).and_then(|img| {
        let s = (512.0 * z).round() as usize;
        let key = format!("lc-shine:{pic}:{s}");
        screen.cached_surface(&key, || Some(gfx::scaled(&img, [0.0, 0.0, img.width as f64, img.height as f64], s, s)))
    });
    let (sox, soy) = (f.ox - f.r.x, f.oy - f.r.y);
    let opaque = BlitOpts { keep_text: false, ..Default::default() };

    let mut key = format!("{wall_key}:{sox},{soy}:{pic}:{lighter}:{}:{}:{}:{}",
        rotation.sin, rotation.cos, rotation.alpha, rotation.mirrored);
    for p in patterns.iter().flatten() {
        let _ = write!(key, "|{:p}:{}:{}:{}", Arc::as_ptr(&p.img), p.alpha, p.y, p.lighter);
    }
    let (last, mut buf) = UNDER.with(|u| u.borrow_mut().take()).unwrap_or_default();
    if last == key {
        screen.blit_device_pixels(Arc::clone(&buf), w, h, x0, y0, &opaque);
        UNDER.with(|u| *u.borrow_mut() = Some((key, buf)));
        return;
    }
    if Arc::get_mut(&mut buf).is_none() {
        buf = Arc::new(Vec::new());
    }
    let out = Arc::get_mut(&mut buf).expect("unique");
    out.resize(w * h, 0);
    let mut columns = COLUMNS.take();
    columns.clear();
    columns.extend((0..w).map(|x| Column::new((x as f64 + 0.5) / z, sox, patterns, &rotation)));
    out.par_chunks_mut(w).with_min_len(8).enumerate().for_each(|(y, row)| {
        let cy = (y as f64 + 0.5) / z;
        let dy = cy - soy;
        let shine = shine.as_ref().filter(|_| dy.abs() < 256.0);
        let (ys, yc) = (dy * rotation.sin, dy * rotation.cos);
        let tiles = patterns.each_ref().map(|p| p.as_ref().map(|p| {
            let start = (cy - p.y) as usize % p.img.height * p.img.width * 4;
            (&p.img.data[start..], p.alpha as f32, p.lighter)
        }));
        let wall_row = &wall.data[y * w * 4..][..w * 4];
        // Early bakeries have no rain. Outside the glow, the original
        // wallpaper bytes are already the final RGB; skip float blending.
        if shine.is_none() && tiles.iter().all(Option::is_none) {
            for (px, wd) in row.iter_mut().zip(wall_row.chunks_exact(4)) {
                *px = u32::from_be_bytes([255, wd[0], wd[1], wd[2]]);
            }
            return;
        }
        for ((px, wd), col) in row.iter_mut().zip(wall_row.chunks_exact(4)).zip(&columns) {
            let mut c = [0.0f32; 4];
            for (tile, offset) in tiles.iter().zip(col.tile_offsets) {
                if let Some((data, alpha, add)) = tile {
                    composite(&mut c, &data[offset..offset + 4], *alpha, *add);
                }
            }
            if let (Some(up), Some((xc, xs))) = (shine, col.rotation) {
                let mut draw = |x: f64, y: f64, alpha| {
                    let u = (x + 256.0) * z;
                    let v = (y + 256.0) * z;
                    let s = up.width as f64;
                    if u >= 0.0 && v >= 0.0 && u < s && v < s {
                        let i = (v as usize * up.width + u as usize) * 4;
                        composite(&mut c, &up.data[i..i + 4], alpha, lighter);
                    }
                };
                draw(xc + ys, -xs + yc, rotation.alpha);
                if rotation.mirrored {
                    draw(xc - ys, xs + yc, rotation.alpha * 0.5);
                }
            }
            let k = 1.0 - c[3];
            let ch = |n: usize| (c[n] * 255.0 + wd[n] as f32 * k + 0.5) as u8 as u32;
            *px = 0xff00_0000 | (ch(0) << 16) | (ch(1) << 8) | ch(2);
        }
    });
    COLUMNS.set(columns);
    screen.blit_device_pixels(Arc::clone(&buf), w, h, x0, y0, &opaque);
    UNDER.with(|u| *u.borrow_mut() = Some((key, buf)));
}

#[cfg(test)]
mod tests {
    use super::composite;

    #[test]
    fn rain_and_shine_match_direct_channel_division() {
        for byte in 0..=255u8 {
            let rgba = [byte, 255 - byte, 127, byte];
            for (alpha, lighter) in [(0.125, false), (0.75, true), (0.37, false), (1.0, true)] {
                let mut actual = [0.02, 0.3, 0.64, 0.65];
                let mut expected = actual;
                let a = byte as f32 / 255.0 * alpha;
                for k in 0..4 {
                    let src = if k == 3 { a } else { rgba[k] as f32 / 255.0 * a };
                    expected[k] = if lighter {
                        (expected[k] + src).min(1.0)
                    } else {
                        src + expected[k] * (1.0 - a)
                    };
                }
                composite(&mut actual, &rgba, alpha, lighter);
                assert_eq!(actual, expected);
            }
        }
    }
}

/// `inRect`: is `(x, y)` (relative to the wrinkler) inside the rotated
/// `{w:100, h:200, r, o:10}` rectangle?
fn in_rect(x: f64, y: f64, r: f64) -> bool {
    let (w, h, o) = (100.0, 200.0, 10.0);
    let dx = x + (-r).sin() * -(h / 2.0 - o);
    let dy = y + (-r).cos() * -(h / 2.0 - o);
    let h1 = dx.hypot(dy);
    let a = dy.atan2(dx) - r;
    let (x2, y2) = (a.cos() * h1, a.sin() * h1);
    x2 > -0.5 * w && x2 < 0.5 * w && y2 > -0.5 * h && y2 < 0.5 * h
}

struct WrinklerPose {
    x: f64,
    y: f64,
    /// Degrees, after the fancy wobble and the hurt shake.
    r: f64,
    selected: bool,
}

/// `Game.UpdateWrinklers` position and angle for this frame.
fn wrinkler_pose(g: &GameState, f: &Frame, wr: &Wrinkler, mouse: Option<(f64, f64)>, max: f64, taken: bool) -> WrinklerPose {
    let t = g.t as f64;
    let id = wr.id as f64;
    let fancy = g.prefs.fancy;
    let mut d = 128.0 * (2.0 - wr.close);
    let mut r = id / max * 360.0;
    if fancy {
        d += (t * 0.05 + id).cos() * 4.0;
        r += (t * 0.05 + id).sin() * 4.0;
    }
    let x = f.ox + r.to_radians().sin() * d;
    let y = f.oy + r.to_radians().cos() * d;
    if fancy {
        r += (t * 0.09 + id).sin() * 4.0;
    }
    let selected = !taken && mouse.is_some_and(|(mx, my)| mx < f.r.right() && in_rect(mx - x, my - y, -r.to_radians()));
    // The hover shake, random twitches (1% a frame, fading by 5/fps) and the
    // engine's click hurt.
    let mut hurt = wr.hurt;
    if selected {
        hurt = hurt.max(0.25);
    }
    if !g.prefs.not_scary {
        for back in 0..6u64 {
            let seed = mix(g.t.saturating_sub(back).wrapping_mul(131) ^ (wr.id as u64) << 32);
            if unit(seed, 1) < 0.01 {
                hurt = hurt.max(unit(seed, 2) - back as f64 * 5.0 / g.fps);
            }
        }
    }
    if hurt > 0.0 {
        r += t.sin() * hurt * 18.0;
    }
    WrinklerPose { x, y, r, selected }
}

/// The point `(px, py)` of a wrinkler's rotated frame.
fn along(p: &WrinklerPose, px: f64, py: f64) -> (f64, f64) {
    let (s, c) = p.r.to_radians().sin_cos();
    (p.x + px * c + py * s, p.y - px * s + py * c)
}

/// A link of the "Eye of the wrinkler" chain: `#000` fill and 1px `#fff`
/// stroke at 0.65 alpha.
fn chain_link(screen: &mut ScreenBuffer, css: &css::Css, cx: f64, cy: f64, rad: f64) {
    let z = css.zoom;
    let rad = (rad * 4.0).round() / 4.0;
    let rect = PxRect::new(cx - rad - 1.0, cy - rad - 1.0, rad * 2.0 + 2.0, rad * 2.0 + 2.0);
    let key = format!("lc-link:{rad}");
    let opts = BlitOpts { alpha_scale: 0.65, ..Default::default() };
    css::paint(screen, css, &rect, &key, &opts, move |x, y, w, h| {
        let d = (x as f64 + 0.5 - w as f64 / 2.0).hypot(y as f64 + 0.5 - h as f64 / 2.0) / z;
        let fill = (rad - d + 0.5).clamp(0.0, 1.0);
        let stroke = (1.0 - (d - rad).abs() * z).clamp(0.0, 1.0);
        let a = stroke + fill * (1.0 - stroke);
        if a <= 0.0 {
            return [0; 4];
        }
        let c = (255.0 * stroke / a).round() as u8;
        [c, c, c, (a * 255.0).round() as u8]
    });
}

/// "Eye of the wrinkler": the hovered wrinkler's swallowed cookies over the
/// big cookie, chained to the wrinkler.
fn eye_of_the_wrinkler(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &css::Css, g: &GameState, f: &Frame, p: &WrinklerPose, sucked: f64) {
    let (x, y) = (f.ox, f.oy);
    let font = Font::new(Family::Merriweather, 14.0);
    let label = get_loc(g, "Swallowed:");
    let amount = fmt(g, sucked, 0);
    let width = measure(&font, &label, 0.0).max(measure(&font, &amount, 0.0)).ceil();
    let (xo, yo) = (x - width / 2.0 - 16.0, y - 4.0);
    let dist = (p.x - xo).hypot(p.y - yo).floor();
    let angle = -(yo - p.y).atan2(xo - p.x) + PI / 2.0;
    for i in 0..(dist / 12.0).floor() as i32 {
        let i = i as f64;
        let rad = 4.0 + if g.prefs.fancy { 2.0 * (-(g.t as f64) * 0.2 + i * 0.3).sin().powi(4) } else { 0.0 };
        chain_link(screen, css, p.x + angle.sin() * i * 12.0, p.y + angle.cos() * i * 12.0, rad);
    }
    let bx = PxRect::new(x - width / 2.0 - 18.0, y - 23.0, width + 36.0, 38.0);
    css::fill(screen, css, &bx, 0xa6000000);
    let inner = bx.inset(1.0, 1.0, 1.0, 1.0);
    for edge in [
        PxRect::new(inner.x, inner.y, inner.w, 1.0),
        PxRect::new(inner.x, inner.bottom() - 1.0, inner.w, 1.0),
        PxRect::new(inner.x, inner.y + 1.0, 1.0, inner.h - 2.0),
        PxRect::new(inner.right() - 1.0, inner.y + 1.0, 1.0, inner.h - 2.0),
    ] {
        css::fill(screen, css, &edge, 0xa6ffffff);
    }
    let style = TextStyle::new(font, 0xffffffff);
    let lw = css::text_width(&style, &label);
    css::text(screen, css, x + 14.0 - lw / 2.0, y - 8.0, &label, &style);
    let aw = css::text_width(&style, &amount);
    css::text(screen, css, x + 10.0 - aw / 2.0, y + 8.0, &amount, &style);
    let s = (54.0 + 2.0 * (g.t as f64 * 0.4).sin()).round();
    let icon = PxRect::new(x - width / 2.0 - 16.0 - s / 2.0, y - 4.0 - s / 2.0, s, s);
    gfx::image(screen, sprites, css, "icons.png", Some([27.0 * 48.0, 26.0 * 48.0, 48.0, 48.0]), &icon, &BlitOpts::default());
}

/// `Game.BigCookieSizeT` from the mouse: pressed 0.98, hovered 1.05.
fn big_cookie_target(state: &UiState, hover: bool, now: f64) -> f64 {
    if (hover && state.mouse.down) || now - state.last_cookie_click_ms < 100.0 {
        0.98
    } else if hover {
        1.05
    } else {
        1.0
    }
}

pub fn render(screen: &mut ScreenBuffer, state: &mut UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View, f: &Frame, now: f64) {
    let css = &v.css;
    let t = g.t as f64;
    let fancy = g.prefs.fancy;
    let mouse = css.mouse(state);
    let good = g.buffs.values().any(|b| b.aura == 1);
    let bad = g.buffs.values().any(|b| b.aura == 2);
    let show_dragon = g.has_buff("Dragonflight").is_some() || g.has_buff("Dragon Harvest").is_some();
    let plain = BlitOpts::default();
    let (ox, oy) = (f.ox, f.oy);

    css::clip(screen, css, &f.r);

    let mut icons = std::mem::take(&mut state.cookie_icons);
    icons.clear();
    let mut icon = |seed| {
        if icons.is_empty() {
            cookie_icons(g, &mut icons);
        }
        pick_icon(g, &icons, seed)
    };
    let mut crumbs = gfx::Batch::new("crumbs");
    // Whether the canvas under the borders is mostly covered, so `'lighter'`
    // there adds onto canvas pixels rather than painting over the wallpaper.
    let mut covered = false;

    if g.prefs.particles {
        let mut patterns = [None, None];
        if g.elder_wrath_d <= 1.5 || g.prefs.not_scary {
            let pic = if g.cookies_ps >= 1000.0 {
                "cookieShower3.png"
            } else if g.cookies_ps >= 500.0 {
                "cookieShower2.png"
            } else if g.cookies_ps >= 50.0 {
                "cookieShower1.png"
            } else {
                ""
            };
            if !pic.is_empty() {
                let a = if g.elder_wrath_d >= 1.0 && !g.prefs.not_scary {
                    1.0 - (g.elder_wrath_d.min(1.5) - 1.0) / 0.5
                } else {
                    1.0
                };
                patterns[0] = Pattern::new(sprites, pic, t * 2.0, a, false);
            }
        }
        if g.season == "christmas" {
            patterns[1] = Pattern::new(sprites, "snow2.jpg", t * 2.5, 0.75, true);
        }
        if g.season == "valentines" {
            patterns[1] = Pattern::new(sprites, "heartStorm.png", t * 2.5, 1.0, false);
        }
        covered = patterns.iter().any(Option::is_some);
        let r = ((t * 0.5) % 360.0).floor().to_radians();
        let (pic, mult) = if good {
            ("shineGold.png", 1.0)
        } else if bad {
            ("shineRed.png", 1.0)
        } else if g.bg_type == 2 || g.bg_type == 4 {
            ("shine.png", 0.5)
        } else {
            ("shine.png", 1.0)
        };
        let shine = Shine { sin: r.sin(), cos: r.cos(), alpha: 0.5 * mult, mirrored: true };
        under_layer(screen, sprites, v, f, g, &patterns, (pic, shine, good && fancy));

        // Layer 0: a cookie from the top every `ceil(fps/min(10,cps))` frames,
        // each falling for two seconds.
        if g.cookies_ps > 0.0 && g.cookies > 0.0 {
            let every = (g.fps / g.cookies_ps.min(10.0)).ceil().max(1.0) as u64;
            let life = (g.fps * 2.0) as u64;
            let mut st = g.t.saturating_sub(life - 1).div_ceil(every) * every;
            let mut falling = gfx::Batch::new("falling");
            while st <= g.t {
                let age = (g.t - st) as f64;
                let seed = mix(st ^ 0x5eed_0000);
                let gy = 0.2 + 0.1 * unit(seed, 1);
                let x = f.r.x + (unit(seed, 2) * f.r.w).floor();
                let y = f.r.y - 64.0 + gy * age * (age + 1.0) / 2.0;
                let rot = (unit(seed, 3) * 360.0).floor().to_radians();
                let alpha = 1.0 - age / life as f64;
                if g.season == "fools" {
                    let src = [((seed >> 20) % 8) as f64 * 64.0, 0.0, 64.0, 64.0];
                    falling.rotated(sprites, css, "smallDollars.png", Some(src), (x, y), (64.0, 64.0), rot, alpha);
                } else {
                    let ic = icon(seed);
                    let src = [ic[0] as f64 * 48.0, ic[1] as f64 * 48.0, 48.0, 48.0];
                    falling.rotated(sprites, css, "icons.png", Some(src), (x, y), (48.0, 48.0), rot, alpha);
                }
                st += every;
            }
            falling.flush(screen, css, &f.r);
        }

        if g.reincarnate_timer > 0 && g.reincarnate_duration > 0 {
            let a = 1.0 - g.reincarnate_timer as f64 / g.reincarnate_duration as f64;
            css::fill(screen, css, &f.r, ((a.clamp(0.0, 1.0) * 255.0).round() as u32) << 24);
        }
    } else {
        let shine = Shine { sin: 0.0, cos: 1.0, alpha: 0.5, mirrored: false };
        under_layer(screen, sprites, v, f, g, &[None, None], ("shine.png", shine, false));
    }

    if show_dragon {
        let s = (300.0 * (1.0 + (t * 0.013).sin() * 0.1)).round() * 2.0;
        let y = oy - s / (1.4 + 0.2 * (t * 0.01).sin());
        gfx::image(screen, sprites, css, "dragonBG.png", None, &PxRect::new(ox - s / 2.0, y, s, s), &plain);
    }

    // Big cookie: `256*Game.BigCookieSize`.
    let hover = mouse.is_some_and(|(mx, my)| (mx - ox).hypot(my - oy) < 128.0);
    let target = big_cookie_target(state, hover, now);
    let spring = state.step_big_cookie(target, g.prefs.wobbly, now);
    let size = if g.reincarnate_timer > 0 { g.big_cookie_size } else { spring };
    let s = 256.0 * size;
    if fancy {
        gfx::image(screen, sprites, css, "cookieShadow.png", None, &PxRect::new(ox - s / 2.0, oy - s / 2.0 + 20.0, s, s), &plain);
    }
    if g.season == "easter" {
        let (nw, nh) = (304.0 * 0.98 * size, 161.0 * 0.98 * size);
        gfx::image(screen, sprites, css, "nest.png", None, &PxRect::new(ox - nw / 2.0, oy - nh / 2.0 + 130.0, nw, nh), &plain);
    }
    gfx::image(screen, sprites, css, "perfectCookie.png", None, &PxRect::new(ox - s / 2.0, oy - s / 2.0, s, s), &plain);
    if good && g.prefs.particles {
        let seed = mix(g.t ^ 0x6c17);
        let o = BlitOpts { alpha_scale: unit(seed, 1) * 0.65 + 0.1, additive: true, ..Default::default() };
        let gs = (unit(seed, 2) * 30.0 + 5.0).round();
        let a = unit(seed, 3) * TAU;
        let d = s * 0.9 * unit(seed, 4) / 2.0;
        let rect = PxRect::new(ox - gs / 2.0 + a.sin() * d, oy - gs / 2.0 + a.cos() * d, gs, gs);
        gfx::image(screen, sprites, css, "glint.png", None, &rect, &o);
    }
    let mut cookie_hit = css.hit_ellipse("bigCookie", &PxRect::new(ox - 128.0, oy - 128.0, 256.0, 256.0), 14);
    cookie_hit.on_click = Some(HitAction::ClickBigCookie);
    cookie_hit.on_wheel = Some(WheelAction::BigCookieTriggerFinger);
    screen.add_hit(cookie_hit);

    // Cursors: ring `n = i/50`, each 7.2° past the previous one.
    if g.prefs.cursors {
        let alpha = if show_dragon { 0.25 } else { 1.0 };
        let spin = if fancy { t * 0.1 } else { 0.0 };
        let mut ring = gfx::Batch::new("cursors");
        for i in 0..g.buildings[0].amount as usize {
            let n = (i / 50) as f64;
            let mut w = 0.0;
            if fancy {
                let s = (t * 0.025 + ((i as f64 + n * 12.0) % 25.0) / 25.0 * TAU).sin();
                w = if s > 0.997 { 1.5 } else if s > 0.994 { 0.5 } else { 0.0 };
            }
            w *= -4.0;
            if fancy {
                w += ((n + t * 0.01) * PI / 2.0).sin() * 4.0;
            }
            let d = 140.0 + n * 16.0 + w;
            let deg = 7.2 * (i as f64 + 1.0) + 3.6 * (n + 1.0) - spin;
            let (sa, ca) = deg.to_radians().sin_cos();
            let (cx, cy) = (ox + 16.0 * ca - d * sa, oy + 16.0 * sa + d * ca);
            if cx < f.r.x - 24.0 || cx > f.r.right() + 24.0 || cy < f.r.y - 24.0 || cy > f.r.bottom() + 24.0 {
                continue;
            }
            ring.rotated(sprites, css, "cursor.png", Some([0.0, 0.0, 32.0, 32.0]), (cx, cy), (32.0, 32.0), deg.to_radians(), alpha);
        }
        ring.flush(screen, css, &f.r);
    }

    // Milk: one 480px row of the milk texture scrolling sideways, black below.
    if g.prefs.milk {
        let h = f.r.h;
        let x = (t * 2.0 - (g.milk_h - g.milk_hd) * 2000.0 + 960.0).rem_euclid(480.0).floor();
        let mut y = g.milk_hd * h;
        let mut a = 1.0;
        if g.reincarnate_timer > 0 && g.reincarnate_duration > 0 {
            let k = 1.0 - (1.0 - g.reincarnate_timer as f64 / g.reincarnate_duration as f64).powi(2) * 2.0;
            y *= k;
            a *= k;
        }
        if y > 0.0 && a > 0.0 {
            let o = BlitOpts { alpha_scale: 0.95 * a.min(1.0), ..Default::default() };
            let pic = get_milk_visual(g).pic;
            let top = f.r.bottom() - y;
            let mut xx = if x > 0.0 { x - 480.0 } else { 0.0 };
            while xx < f.r.w {
                gfx::image(screen, sprites, css, pic, None, &PxRect::new(f.r.x + xx, top, 480.0, 480.0), &o);
                xx += 480.0;
            }
            if y > 480.0 {
                let black = PxRect::new(f.r.x, top + 480.0, f.r.w, y - 480.0);
                css::paint(screen, css, &black, "fill000000", &o, |_, _, _, _| [0, 0, 0, 255]);
            }
        }
        if g.milk_progress > 0.1 && h * 0.4 + 128.0 - 16.0 > (1.0 - g.milk_hd) * h {
            state.cookie_dunked = true;
        }
    }

    // Wrinklers.
    let max = g.get_wrinklers_max().max(1) as f64;
    let mut selected: Option<(WrinklerPose, f64)> = None;
    let mut bodies = gfx::Batch::new("wrinklers");
    for wr in g.wrinklers.iter().filter(|w| w.phase > 0) {
        let p = wrinkler_pose(g, f, wr, mouse, max, selected.is_some());
        let id = wr.id as f64;
        let alpha = wr.close.clamp(0.0, 1.0);
        let sw = (50.0 + (t * 0.2 + id * 3.0).sin()).round() * 2.0;
        let sh = ((200.0 + 5.0 * (t * 0.2 - 2.0 + id * 3.0).sin()) / 2.0).round() * 2.0;
        let rot = (-(p.r / 2.0).round() * 2.0).to_radians();
        let c = sh / 2.0 - 10.0;
        if fancy {
            let (cx, cy) = along(&p, 0.0, c);
            bodies.rotated(sprites, css, "wrinklerShadow.png", None, (cx, cy + 30.0), (sw, sh), rot, alpha);
        }
        let pic = if wr.kind == 1 {
            "shinyWrinkler.png"
        } else if g.season == "christmas" {
            "winterWrinkler.png"
        } else {
            "wrinkler.png"
        };
        bodies.rotated(sprites, css, pic, None, along(&p, 0.0, c), (sw, sh), rot, alpha);
        if g.prefs.not_scary {
            let blink = (t * 0.003 + id * 11.0 + 137.0 + (t * 0.017 + id * 13.0).sin()).sin() > 0.9997;
            let eyes = if blink { "wrinklerBlink.png" } else { "wrinklerGooglies.png" };
            let at = along(&p, 0.0, c + (t * 0.2 + id * 3.0 + 1.2).sin());
            bodies.rotated(sprites, css, eyes, None, at, (sw, sh), rot, alpha);
        }
        let seed = mix(g.t.wrapping_mul(977) ^ (wr.id as u64) << 32 ^ 0x5417);
        if wr.kind == 1 && g.prefs.particles && unit(seed, 1) < 0.3 {
            // The glint is additive over this wrinkler: draw the run so far first.
            bodies.flush(screen, css, &f.r);
            let gs = (unit(seed, 2) * 30.0 + 5.0).round();
            let (gx, gy) = along(&p, unit(seed, 3) * 50.0 - 25.0, unit(seed, 4) * 200.0);
            let go = BlitOpts { alpha_scale: (unit(seed, 5) * 0.65 + 0.1) * alpha, additive: true, ..Default::default() };
            gfx::image(screen, sprites, css, "glint.png", None, &PxRect::new(gx - gs / 2.0, gy - gs / 2.0, gs, gs), &go);
        }
        // Crumbs from a feeding wrinkler: 3% a frame, one second each.
        if g.prefs.particles && wr.phase == 2 {
            for back in 0..g.fps as u64 {
                let s = mix(g.t.saturating_sub(back).wrapping_mul(31) ^ (wr.id as u64) << 40 ^ 0xc4b);
                if unit(s, 1) >= 0.03 {
                    continue;
                }
                let age = back as f64;
                let gy = 0.2 + 0.1 * unit(s, 2);
                Particle {
                    x: p.x + (unit(s, 3) * 4.0 - 2.0) * age,
                    y: p.y + (unit(s, 4) * -2.0 - 2.0) * age + gy * age * (age + 1.0) / 2.0,
                    size: unit(s, 5) * 0.5 + 0.5,
                    rot: (unit(s, 6) * 360.0).floor().to_radians(),
                    icon: icon(s),
                    opacity: 1.0 - age / g.fps,
                }.queue(&mut crumbs, sprites, css, g);
            }
        }
        // Hit box: the bounds of the rotated 100×200 rectangle.
        let rr = p.r.to_radians();
        let (ex, ey) = (50.0 * rr.cos().abs() + 100.0 * rr.sin().abs(), 50.0 * rr.sin().abs() + 100.0 * rr.cos().abs());
        let (hx, hy) = (p.x + 90.0 * rr.sin(), p.y + 90.0 * rr.cos());
        let mut hit = css.hit(format!("wrinkler-{}", wr.id), &PxRect::new(hx - ex, hy - ey, ex * 2.0, ey * 2.0), 24);
        hit.on_click = Some(HitAction::ClickWrinkler(wr.id));
        hit.tooltip = Some(TooltipSource::Static(wrinkler_tooltip(g, wr)));
        screen.add_hit(hit);
        if p.selected {
            selected = Some((p, wr.sucked));
        }
    }
    bodies.flush(screen, css, &f.r);
    if let Some((p, sucked)) = selected {
        if g.has("Eye of the wrinkler") || g.sesame {
            eye_of_the_wrinkler(screen, sprites, css, g, f, &p, sucked);
        }
    }

    if g.has("Shimmering veil [off]") {
        let add = BlitOpts { additive: true, ..Default::default() };
        let s = (300.0 + (t * 0.037).sin() * 20.0).round();
        gfx::rotated(screen, sprites, css, "shimmeringVeil.png", None, (ox, oy), (s, s), -t * 0.01, 360, &add);
        if g.prefs.particles {
            for i in 0..6 {
                let tt = t + i as f64 * 15.0;
                let r = (tt % 30.0) / 30.0;
                let a = ((tt / 30.0).floor() * 30.0 * 6.0 - i as f64 * 30.0) * 0.01;
                let size = (32.0 * (1.0 - (r * 2.0 - 1.0).powi(2))).round();
                if size < 1.0 {
                    continue;
                }
                let (xx, yy) = (ox + a.sin() * (110.0 + r * 16.0), oy + a.cos() * (110.0 + r * 16.0));
                gfx::image(screen, sprites, css, "glint.png", None, &PxRect::new(xx - size / 2.0, yy - size / 2.0, size, size), &add);
            }
        }
    }

    state.cookie_icons = icons;
    special_tabs(screen, sprites, css, g, f, mouse);

    // Layer 2: click crumbs, wrinkler crumbs and "+N" numbers.
    let (cell_w, cell_h) = (css.cw / css.zoom, css.ch / css.zoom);
    for c in &state.crumb_particles {
        let age = ((now - c.created_at_ms).max(0.0) / 1000.0 * g.fps).floor();
        if age >= g.fps {
            continue;
        }
        let xd = c.vx / 0.65;
        let yd = -2.0 - ((-c.vy - 1.1) / 1.4).clamp(0.0, 1.0) * 2.0;
        Particle {
            x: (c.x + 0.5) * cell_w + xd * age,
            y: (c.y + 0.5) * cell_h + yd * age + 0.25 * age * (age + 1.0) / 2.0,
            size: c.scale,
            rot: c.angle,
            icon: [c.icon[0] as u16, c.icon[1] as u16],
            opacity: 1.0 - age / g.fps,
        }.queue(&mut crumbs, sprites, css, g);
    }
    crumbs.flush(screen, css, &f.r);
    let font = Font::new(Family::Merriweather, 20.0);
    for p in &state.click_particles {
        let age = (now - p.created_at_ms).max(0.0) / 1000.0 * g.fps;
        let opacity = 1.0 - age / (g.fps * 4.0);
        if opacity <= 0.0 {
            continue;
        }
        let x = p.x.map_or(ox, |x| (x + 0.5) * cell_w);
        let y = p.y.map_or(oy - 8.0, |y| (y + 0.5) * cell_h) - 2.0 * age;
        let style = TextStyle::new(font, 0xffffffff).opacity(opacity);
        let w = css::text_width(&style, &p.text);
        css::text(screen, css, x - w / 2.0, y, &p.text, &style);
    }

    // Shaded borders over the canvas; gold and additive during good buffs.
    let (borders, add) = if good {
        ("shadedBordersGold.png", fancy && covered)
    } else if bad {
        ("shadedBordersRed.png", false)
    } else {
        ("shadedBordersSoft.png", false)
    };
    gfx::image(screen, sprites, css, borders, None, &f.r, &BlitOpts { additive: add, ..Default::default() });
    css::unclip(screen);
}

/// `Game.DrawSpecial` with the hover boxes of `Game.UpdateSpecial`.
fn special_tabs(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &css::Css, g: &GameState, f: &Frame, mouse: Option<(f64, f64)>) {
    let n = g.special_tabs.len();
    if n == 0 {
        return;
    }
    let t = g.t as f64;
    let mut y = f.r.y + f.r.h - 24.0 - 48.0 * n as f64;
    for (i, tab) in g.special_tabs.iter().enumerate() {
        let selected = g.special_tab == *tab;
        let (x, hs) = if selected { (f.r.x + 48.0, 2.0) } else { (f.r.x + 24.0, 1.0) };
        let hover = mouse.is_some_and(|(mx, my)| (mx - x).abs() <= 24.0 * hs && (my - y).abs() <= 24.0 * hs);
        if hover || selected {
            let r = if g.prefs.fancy { ((t * 0.5) % 360.0).floor() } else { 0.0 };
            let o = BlitOpts { alpha_scale: 0.75, ..Default::default() };
            gfx::rotated(screen, sprites, css, "shine.png", None, (x, y), (64.0, 64.0), r.to_radians(), 360, &o);
        }
        let (pic, frame) = if tab == "santa" {
            ("santa.png", g.santa_level)
        } else {
            ("dragon.png", DRAGON_LEVELS[g.dragon_level.min(DRAGON_LEVELS.len() - 1)].pic as usize)
        };
        let (dx, dy) = if !g.prefs.fancy {
            (0.0, 0.0)
        } else if selected {
            (0.0, -6.0)
        } else {
            ((t * 0.2 + i as f64).sin() * 3.0, -(t * 0.2 + i as f64).cos().abs() * 6.0)
        };
        // Drawn at a fractional position, as the canvas does.
        let src = [96.0 * frame as f64, 0.0, 96.0, 96.0];
        gfx::rotated(screen, sprites, css, pic, Some(src), (x + dx, y + dy), (48.0, 48.0), 0.0, 1, &BlitOpts::default());
        let mut hit = css.hit(format!("specialTab-{tab}"), &PxRect::new(x - 24.0 * hs, y - 24.0 * hs, 48.0 * hs, 48.0 * hs), 28);
        hit.on_click = Some(HitAction::ToggleSpecialTab(tab.clone()));
        hit.tooltip = Some(TooltipSource::Static(special_tab_tooltip(g, tab)));
        screen.add_hit(hit);
        y += 48.0;
    }
}
