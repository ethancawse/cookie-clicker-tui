//! The starry background behind the tree (`Game.DrawBackground` while
//! `Game.OnAscend`, `main.js:15196-15237`) and `#ascendBG`.
//!
//! The game never clears this canvas: each frame paints star layer 1 at 50%,
//! star layer 2 at a pulsing alpha `a2` and adds both nebula rings at 50%. The
//! picture is that recurrence's fixed point:
//! `X = lerp(S1, S2, a2 / d) + 0.5 / d · N` with `d = 0.5 + 0.5 · a2`.

use rayon::prelude::*;

use cookie_engine::GameState;

use super::gfx::{bilinear_wrap, rotated, store};
use crate::tui::font::RgbaBitmap;
use crate::tui::screen::{BlitOpts, ScreenBuffer};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{self, Css, PxRect};
use crate::ui::state::AscendCam;

pub(super) fn render(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, g: &GameState, cam: &AscendCam) {
    let t = g.t as f64;
    let z = cam.zoom;
    let (off_x, off_y) = (-cam.x, -cam.y);
    let (cx, cy) = (css.vw / 2.0, css.vh / 2.0);

    let s1 = z * (1.0 + (t * 0.0027).cos() * 0.05);
    let base = BlitOpts { keep_text: false, ..Default::default() };
    stars(screen, sprites, css, s1, (cx + off_x * 0.25 * s1, cy + off_y * 0.25 * s1), &base);

    if g.prefs.fancy {
        let a2 = 0.5 * (0.5 + (t * 0.02).sin() * 0.3);
        let d = 0.5 + 0.5 * a2;
        let s2 = 2.0 * z * (1.0 + (t * 0.002).sin() * 0.07);
        let opts = BlitOpts { alpha_scale: a2 / d, ..Default::default() };
        stars(screen, sprites, css, s2, (cx + off_x * 0.25 * s2, cy + off_y * 0.25 * s2), &opts);

        // Wispy nebula around the tree's center, added with `lighter`.
        let center = (cx + off_x * z, cy + off_y * z);
        let ring = BlitOpts { additive: true, alpha_scale: 0.5 / d, ..Default::default() };
        let r1 = (600.0 + 150.0 * (t * 0.007).sin()) * z;
        rotated(screen, sprites, css, "heavenRing1.jpg", None, center, quantize(r1), t * 0.001, &ring);
        let r2 = (600.0 + 150.0 * (t * 0.0037).sin()) * z;
        rotated(screen, sprites, css, "heavenRing2.jpg", None, center, quantize(r2), t * 0.001 - t * 0.0017, &ring);
    }

    // `#ascendBG`: `shadedBorders.png` stretched over the screen.
    css::image(screen, sprites, css, "shadedBorders.png", None, &PxRect::new(0.0, 0.0, css.vw, css.vh), &BlitOpts::default());
}

/// Ring sizes step by 8 CSS px: the soft rings hide the steps and the
/// rotated bitmaps stay cached for several frames.
fn quantize(s: f64) -> (f64, f64) {
    let q = (s / 8.0).round().max(1.0) * 8.0;
    (q, q)
}

/// `fillPattern(starbg.jpg, 0, 0, w, h, 1024·s, 1024·s, ox, oy)` over the viewport.
fn stars(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, scale: f64, origin: (f64, f64), opts: &BlitOpts) {
    let Some(img) = sprites.load_image("starbg.jpg") else {
        return;
    };
    let z = css.zoom;
    let (w, h) = ((css.vw * z).round() as usize, (css.vh * z).round() as usize);
    if w == 0 || h == 0 {
        return;
    }
    // 1/512 scale steps move a far edge by about a pixel.
    let q = (scale * 512.0).round().max(1.0);
    let tile = q / 512.0 * 1024.0 * z;
    let ox = (origin.0 * z).rem_euclid(tile).round();
    let oy = (origin.1 * z).rem_euclid(tile).round();
    let key = format!("asc-stars:{q}:{ox},{oy}:{w}x{h}");
    let Some(bmp) = screen.cached_surface(&key, || {
        let k = img.width as f64 / tile;
        let mut data = vec![0u8; w * h * 4];
        data.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
            let v = (y as f64 + 0.5 - oy) * k;
            for x in 0..w {
                let u = (x as f64 + 0.5 - ox) * k;
                store(&mut row[x * 4..x * 4 + 4], bilinear_wrap(&img, u, v));
            }
        });
        Some(RgbaBitmap { width: w, height: h, data })
    }) else {
        return;
    };
    screen.blit_device(&key, &bmp, 0, 0, opts);
}
