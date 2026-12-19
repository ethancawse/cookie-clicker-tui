//! `#shimmers`: golden/wrath cookies and reindeer with the transforms of
//! `Game.shimmerTypes[...].updateFunc` (`main.js:5389`, `main.js:5775`).

use cookie_engine::state::Shimmer;
use cookie_engine::GameState;

use crate::tui::screen::{HitAction, ScreenBuffer};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::PxRect;
use crate::ui::full::View;
use crate::ui::overlays::shimmer_tooltip;
use crate::ui::state::UiState;

use super::paint;

/// `#shimmers { filter: drop-shadow(0 4px 4px rgba(0,0,0,.75)) }`.
const SHADOW: (f64, f64, f64, u32) = (0.0, 4.0, 4.0, 0xbf000000);
/// `.shimmer:hover { filter: brightness(125%) drop-shadow(0 0 3px #fff) }`.
const HOVER_GLOW: (f64, f64, f64, u32) = (0.0, 0.0, 3.0, 0xffffffff);

/// Box, rotation and scale of a shimmer in CSS px.
pub struct Pose {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub deg: f64,
    pub scale: f64,
    pub opacity: f64,
}

/// The original's transform for `s` at game time `t`, with the engine's
/// window coordinates mapped to a `vw`×`vh` CSS viewport.
pub fn pose(s: &Shimmer, g: &GameState, vw: f64, vh: f64) -> Pose {
    let id = s.id as f64;
    let dur = (s.dur * g.fps).max(1.0);
    let (kx, ky) = (vw / g.window_w.max(1.0), vh / g.window_h.max(1.0));
    if s.kind == "reindeer" {
        let curve = 1.0 - ((s.life / dur) * 2.0 - 1.0).powi(12);
        Pose {
            x: s.x * kx + vw * (1.0 - s.life / dur),
            y: s.y * ky - (s.life * 0.1).sin().abs() * 128.0,
            w: 167.0,
            h: 212.0,
            deg: (s.life * 0.2 + 0.3).sin() * 10.0,
            scale: s.size_mult * (1.0 + (id * 0.53).sin() * 0.1),
            // The engine has not stepped a fresh reindeer yet: show it at
            // the engine's opacity instead of the curve's zero.
            opacity: if (s.life - dur).abs() < 2.0 { s.opacity } else { curve }.clamp(0.0, 1.0),
        }
    } else {
        let curve = 1.0 - ((s.life / dur) * 2.0 - 1.0).powi(4);
        let t = g.t as f64;
        let (deg, scale) = if g.prefs.fancy {
            (
                (id * 0.69).sin() * 24.0 + (t * (0.35 + (id * 0.97).sin() * 0.15) + id).sin() * (3.0 + (id * 0.36).sin() * 2.0),
                s.size_mult * (1.0 + (id * 0.53).sin() * 0.2) * curve * (1.0 + (0.06 + (id * 0.41).sin() * 0.05) * (t * (0.25 + (id * 0.73).sin() * 0.15) + id).sin()),
            )
        } else {
            (0.0, 1.0)
        };
        Pose { x: s.x * kx, y: s.y * ky, w: 96.0, h: 96.0, deg, scale, opacity: s.opacity.clamp(0.0, 1.0) }
    }
}

fn sprite(s: &Shimmer, g: &GameState) -> (&'static str, [f64; 4]) {
    if s.kind == "reindeer" {
        return ("frostedReindeer.png", [0.0, 0.0, 167.0, 212.0]);
    }
    let cell = |file, cx: f64, cy: f64| (file, [cx * 96.0, cy * 96.0, 96.0, 96.0]);
    match g.season.as_str() {
        "valentines" => cell("hearts.png", (s.id % 8) as f64, 0.0),
        "easter" => cell("bunnies.png", (s.id % 4) as f64, if s.wrath { 1.0 } else { 0.0 }),
        "fools" => cell(if s.wrath { "wrathContract.png" } else { "contract.png" }, 0.0, 0.0),
        "halloween" if s.wrath => cell("spookyCookie.png", 0.0, 0.0),
        _ => cell(if s.wrath { "wrathCookie.png" } else { "goldCookie.png" }, 0.0, 0.0),
    }
}

pub fn render(screen: &mut ScreenBuffer, state: &UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    let css = &v.css;
    for s in &g.shimmers {
        let p = pose(s, g, css.vw, css.vh);
        if p.opacity < screen.min_sprite_opacity() || p.scale <= 0.0 {
            continue;
        }
        let (sw, sh) = (p.w * p.scale, p.h * p.scale);
        let r = PxRect::new(p.x + (p.w - sw) / 2.0, p.y + (p.h - sh) / 2.0, sw, sh);
        if r.right() <= 0.0 || r.x >= css.vw {
            continue;
        }
        let hover = css.hover(state, &r);
        let (file, src) = sprite(s, g);
        let shadows: &[(f64, f64, f64, u32)] = if hover { &[SHADOW, HOVER_GLOW] } else { &[SHADOW] };
        paint::transformed(screen, sprites, css, file, src, (p.x, p.y, p.w, p.h), p.deg, p.scale, shadows, if hover { 1.25 } else { 1.0 }, p.opacity);
        let mut hit = if s.kind == "reindeer" { css.hit(format!("shimmer-{}", s.id), &r, 93) } else { css.hit_ellipse(format!("shimmer-{}", s.id), &r, 93) };
        hit.on_click = Some(HitAction::ClickShimmer(s.id));
        hit.tooltip = Some(shimmer_tooltip(s));
        screen.add_hit(hit);
    }
}
