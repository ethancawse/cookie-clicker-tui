//! `#particles`: `Game.Popup` text particles (`Game.textParticlesAdd`,
//! `main.js:6070`) — a 400px-wide centered `.particle.title` whose bottom edge
//! sits at the popup point, animated by `riseUpLinger` (4s ease-out).

use cookie_engine::state::now_ms;
use cookie_engine::GameState;

use crate::tui::screen::ScreenBuffer;
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{Align, Family, Font, PxRect};
use crate::ui::full::View;
use crate::ui::state::UiState;

use super::html::{self, Ctx, Inh, Width, SH_PARTICLE};
use super::paint;

/// CSS `ease-out`: cubic-bezier(0, 0, 0.58, 1).
fn ease_out(t: f64) -> f64 {
    // Solve x(s) = t for the bezier parameter, then return y(s).
    let (x1, x2) = (0.0, 0.58);
    let bx = |s: f64| 3.0 * (1.0 - s) * (1.0 - s) * s * x1 + 3.0 * (1.0 - s) * s * s * x2 + s * s * s;
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..30 {
        let mid = (lo + hi) / 2.0;
        if bx(mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let s = (lo + hi) / 2.0;
    3.0 * (1.0 - s) * s * s + s * s * s
}

/// `riseUpLinger` at `t` seconds: (translateY, opacity).
pub fn rise_up_linger(t: f64) -> (f64, f64) {
    let p = (t / 4.0).clamp(0.0, 1.0);
    if p < 0.01 {
        (0.0, ease_out(p / 0.01))
    } else if p < 0.2 {
        (-32.0 * ease_out((p - 0.01) / 0.19), 1.0)
    } else {
        (-32.0, 1.0 - ease_out((p - 0.2) / 0.8))
    }
}

pub fn render(screen: &mut ScreenBuffer, state: &UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    if state.popups.is_empty() {
        return;
    }
    let css = &v.css;
    let now = now_ms();
    let root = Inh {
        font: Font::new(Family::Merriweather, 24.0),
        color: 0xffffffff,
        shadows: SH_PARTICLE,
        lh: 24.0,
        lh_factor: Some(1.0),
        align: Align::Center,
        ..Inh::framed()
    };
    for p in &state.popups {
        let t = (now - p.created_at_ms) / 1000.0;
        if !(0.0..4.0).contains(&t) {
            continue;
        }
        let (dy, opacity) = rise_up_linger(t);
        if opacity < screen.min_sprite_opacity() {
            continue;
        }
        let (x, y) = match (p.term_x, p.term_y) {
            (Some(cx), Some(cy)) => ((cx as f64 + 0.5) * css.cw / css.zoom, (cy as f64 + 0.5) * css.ch / css.zoom),
            _ if p.x != 0.0 || p.y != 0.0 => (p.x * css.vw / g.window_w.max(1.0), p.y * css.vh / g.window_h.max(1.0)),
            _ => (css.vw / 2.0, css.vh * 0.4),
        };
        // `x` clamped to bounds ± 200, `y` below the top bar (`App`: 32px).
        let x = x.max(200.0).min(css.vw - 200.0).floor();
        let y = y.max(64.0).floor();
        let doc = html::layout_cached(&p.text, Ctx::Particle, root, Width::Fixed(400.0));
        let r = PxRect::new(x - 200.0, y - doc.h + dy, 400.0, doc.h);
        // `.particle.title`: rgba(0,0,0,.5), radius 16, 0 0 8px 8px shadow.
        paint::particle_plate(screen, css, &r, opacity);
        html::paint(screen, sprites, css, state, &doc, r.x, r.y, &[], opacity);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rise_up_linger_rises_then_fades() {
        assert!(rise_up_linger(0.0).1.abs() < 1e-9);
        assert_eq!(rise_up_linger(0.8), (-32.0, 1.0));
        let (dy, a) = rise_up_linger(2.4);
        assert_eq!(dy, -32.0);
        assert!(a > 0.0 && a < 0.5);
    }
}
