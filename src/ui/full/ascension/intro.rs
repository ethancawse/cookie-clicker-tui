//! The ascend intro (`#game.ascendIntro`, `main.js:15547-15640`): the screen
//! goes black except the left section's canvas, where the big cookie shakes,
//! cracks into ten chunks that fly apart inside two rotating nebula rings,
//! flashes white, fades to black, and the milk drains.

use std::f64::consts::TAU;

use cookie_engine::GameState;

use super::gfx::rotated;
use crate::tui::screen::{BlitOpts, ScreenBuffer};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{self, Css, PxRect};
use crate::ui::full::View;
use crate::ui::helpers::get_milk_visual;

/// `Math.random()` stand-in that stays put within a frame.
fn jitter(t: u64, i: u64) -> f64 {
    let mut x = t.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ i.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 31;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 29;
    (x >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
}

pub(super) fn render(screen: &mut ScreenBuffer, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    let css = &v.css;
    let full = PxRect::new(0.0, 0.0, css.vw, css.vh);
    css::fill(screen, css, &full, 0xff000000);

    let left = v.lay.left;
    css::clip(screen, css, &left);
    crumble(screen, g, sprites, css, &left);
    milk(screen, g, sprites, css, &left);
    css::image(screen, sprites, css, "shadedBordersSoft.png", None, &left, &BlitOpts::default());
    css::unclip(screen);
}

fn crumble(screen: &mut ScreenBuffer, g: &GameState, sprites: &mut SpriteAtlas, css: &Css, area: &PxRect) {
    let dur = g.ascend_duration.max(2) as f64;
    let bp = dur * 0.5;
    let timer = g.ascend_timer as f64;
    let t_frames = g.t as f64;
    let t_base = ((timer - bp) / (dur - bp)).max(0.0);
    let t = t_base.sqrt();
    let shake = if timer < bp { timer / bp } else { 0.0 };
    let x = area.x + (area.w / 2.0).floor() + jitter(g.t, 0) * 10.0 * shake;
    let y = area.y + (area.h * 0.4).floor() + jitter(g.t, 1) * 10.0 * shake;

    if t_base > 0.0 {
        let ring = BlitOpts { additive: true, alpha_scale: 1.0 - t.sqrt(), ..Default::default() };
        let s1 = 600.0 * (0.5 + t_base.powf(0.6));
        rotated(screen, sprites, css, "heavenRing1.jpg", None, (x, y), (s1, s1), t_frames * 0.007, &ring);
        let s2 = 600.0 * (0.5 + (1.0 - t_base).powf(0.4));
        rotated(screen, sprites, css, "heavenRing2.jpg", None, (x, y), (s2, s2), t_frames * 0.005, &ring);
    }

    // The chunks and halo turn as one group.
    let group = t * -0.1 * TAU;
    let (gc, gs) = (group.cos(), group.sin());
    let place = |lx: f64, ly: f64| (x + lx * gc - ly * gs, y + lx * gs + ly * gc);
    let s = 256.0 * (t / 2.0 + 1.0);
    const CHUNKS: [usize; 10] = [7, 6, 3, 2, 8, 1, 9, 5, 0, 4];
    let chunk = BlitOpts { alpha_scale: 1.0 - t, ..Default::default() };
    for (i, &c) in CHUNKS.iter().enumerate() {
        let d = t * (80.0 + ((i + 2) % 3) as f64 * 40.0);
        let a = -(((c + 4) % 10) as f64 / 10.0) * TAU;
        let jx = jitter(g.t, 2 + i as u64 * 2) * 5.0 * shake;
        let jy = jitter(g.t, 3 + i as u64 * 2) * 5.0 * shake;
        let center = place(a.sin() * d + jx, a.cos() * d + jy);
        let src = [256.0 * c as f64, 0.0, 256.0, 256.0];
        rotated(screen, sprites, css, "brokenCookie.png", Some(src), center, (s, s), group, &chunk);
    }
    let halo = if timer < bp { timer / bp } else { 1.0 - (9.0 * t).min(1.0) };
    if halo > 0.0 {
        let opts = BlitOpts { alpha_scale: halo, ..Default::default() };
        rotated(screen, sprites, css, "brokenCookieHalo.png", None, place(0.0, 0.0), (s * 1.5, s * 1.5), group, &opts);
    }

    // Flares: nine spokes shooting out while it charges.
    if timer < bp {
        let tf = timer / bp;
        let flicker = if g.t % 2 == 0 { 0.5 } else { 1.0 };
        let opts = BlitOpts { alpha_scale: (1.0 - tf) * flicker, ..Default::default() };
        for i in 0..9 {
            let phase = tf * 9.0 + i as f64 * 2.7;
            if (phase.floor() as i64) % 2 == 0 {
                continue;
            }
            let t2 = (phase % 1.0).powf(1.5);
            let (sw, sh) = ((1.0 - t2 * 0.5) * 96.0, (0.5 + t2 * 1.5) * 96.0);
            let a = TAU / 9.0 * i as f64;
            let ly = -sh / 2.0 - 32.0 - (1.0 - t2) * 256.0;
            let center = (x - ly * a.sin(), y + ly * a.cos());
            rotated(screen, sprites, css, "shineSpoke.png", None, center, (sw, sh), a, &opts);
        }
    }

    // White flash at the break, then fade to black.
    if t_base > 0.0 && t_base < 0.1 {
        let a = ((1.0 - t_base / 0.1) * 255.0).round() as u32;
        css::fill(screen, css, area, (a << 24) | 0xffffff);
    }
    if t_base > 0.8 {
        let a = ((t_base - 0.8) / 0.2 * 255.0).round().min(255.0) as u32;
        css::fill(screen, css, area, a << 24);
    }
}

/// The milk sinks out of view while the cookie charges.
fn milk(screen: &mut ScreenBuffer, g: &GameState, sprites: &mut SpriteAtlas, css: &Css, area: &PxRect) {
    if !g.prefs.milk {
        return;
    }
    let bp = (g.ascend_duration.max(2) as f64) * 0.5;
    let k = 1.0 - (g.ascend_timer as f64 / bp).powi(2) * 2.0;
    let h = g.milk_hd * area.h * k;
    if h <= 0.0 || k <= 0.0 {
        return;
    }
    let pic = get_milk_visual(g).pic;
    let top = area.bottom() - h;
    let mut off = ((g.t as f64 * 2.0 - (g.milk_h - g.milk_hd) * 2000.0 + 960.0) % 480.0).floor();
    if off > 0.0 {
        off = off % 480.0 - 480.0;
    }
    let opts = BlitOpts { alpha_scale: 0.95 * k, ..Default::default() };
    let mut x = off;
    while x < area.w + 480.0 {
        css::image(screen, sprites, css, pic, None, &PxRect::new(area.x + x, top, 480.0, 480.0), &opts);
        x += 480.0;
    }
    if h > 480.0 {
        let a = ((0.95 * k) * 255.0).round() as u32;
        css::fill(screen, css, &PxRect::new(area.x, top + 480.0, area.w, h - 480.0), a << 24);
    }
}
