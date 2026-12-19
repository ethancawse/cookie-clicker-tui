//! `#tooltip`: the framed hover box and its anchoring rules from
//! `Game.tooltip.update` (`main.js:2319`).

use cookie_engine::data::{Pool, UPGRADES};
use cookie_engine::GameState;

use crate::tui::screen::{HitRegion, ScreenBuffer, TooltipSource};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::PxRect;
use crate::ui::full::View;
use crate::ui::overlays::resolve_tooltip;
use crate::ui::state::UiState;

use super::html::{self, Ctx, Inh, Width};
use super::paint;

/// `Game.tooltip.origin` plus `Game.onCrate`.
enum Origin {
    /// Store products and upgrades: left of the store column.
    Store(Option<PxRect>),
    /// Crates outside the store (`'top'` attachment, notes): centered above.
    Crate(PxRect),
    /// `'this'`: centered above the element.
    This(PxRect),
    /// `'left'` crates (buffs).
    LeftCrate(PxRect),
    /// `'bottom'`: below the mouse.
    Bottom,
}

fn element_rect(v: &View, hit: &HitRegion) -> PxRect {
    match hit.px {
        Some([x, y, w, h]) => PxRect::new(x, y, w, h),
        None => v.css.px(&crate::ui::state::PanelRect { x: hit.x, y: hit.y, w: hit.w, h: hit.h }),
    }
}

fn origin(v: &View, hit: &HitRegion, src: &TooltipSource) -> Origin {
    let r = element_rect(v, hit);
    match src {
        TooltipSource::Building(_) => Origin::Store(None),
        TooltipSource::Upgrade(_, "store") => Origin::Store(Some(r)),
        TooltipSource::Upgrade(..) | TooltipSource::Achiev(_) => Origin::Crate(r),
        TooltipSource::Lump | TooltipSource::Ascend => Origin::Bottom,
        TooltipSource::Static(_) if hit.id.starts_with("noteBox-") => Origin::Crate(r),
        TooltipSource::Static(_) if hit.id.starts_with("buff-") => Origin::LeftCrate(r),
        _ => Origin::This(r),
    }
}

/// Tooltip border box (x, y) for a box of `w`×`h` per `Game.tooltip.update`.
/// The anchor gets these coordinates and `#tooltip` sits 4px inside it
/// (`.framed { margin: 4px }`).
fn place(o: &Origin, w: f64, h: f64, mouse: (f64, f64), vw: f64, vh: f64) -> (f64, f64) {
    let (mx, my) = mouse;
    let ch = h - 6.0; // clientHeight: without the 3px borders
    let (x, y) = match o {
        Origin::Store(crate_r) => {
            let x = vw - 332.0 - w;
            let y = crate_r.map_or(my - 32.0, |r| r.y - 42.0);
            (x, y.min(vh - h - 44.0).max(0.0))
        }
        Origin::Crate(r) => {
            let x = (r.x + r.w / 2.0 - w / 2.0 - 8.0).min(vw - w - 16.0).max(0.0);
            let mut y = r.y - h - 16.0;
            if y < 0.0 {
                y = r.bottom();
            }
            (x, y)
        }
        Origin::LeftCrate(r) => {
            let mut x = r.x - w - 16.0;
            let y = (r.y + r.h / 2.0 - h / 2.0 - 38.0).min(vh - h - 19.0).max(0.0);
            if x < 0.0 {
                x = r.right();
            }
            (x, y)
        }
        Origin::This(r) => {
            let mut x = (r.x + r.w / 2.0 - w / 2.0 - 8.0).min(vw - w - 16.0).max(0.0);
            let mut y = r.y - ch - 48.0;
            if y < 0.0 {
                y = r.bottom() - 24.0;
            }
            if y + h + 40.0 > vh {
                x = r.right() + 8.0;
                y = (r.y + r.h / 2.0 - h / 2.0 - 38.0).min(vh - h - 19.0).max(0.0);
            }
            (x, y)
        }
        Origin::Bottom => {
            let x = (mx - w / 2.0 - 8.0).min(vw - w - 16.0).max(0.0);
            let y = (my + 24.0).min(vh - h - 64.0).max(0.0);
            (x, y)
        }
    };
    (x + 4.0, y + 4.0)
}

pub fn render(screen: &mut ScreenBuffer, state: &mut UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    state.tooltip_rect = None;
    let hit = if state.minigame_focus.is_empty() {
        screen.hits.hit_test(state.mouse.x, state.mouse.y, |r| r.tooltip.is_some())
    } else {
        screen.hits.find_by_id(&state.minigame_focus)
    };
    let Some(hit) = hit.cloned() else { return };
    let Some(src) = hit.tooltip.as_ref() else { return };
    let html = resolve_tooltip(g, src);
    if html.is_empty() {
        return;
    }
    let css = &v.css;
    let mouse = if state.minigame_focus.is_empty() {
        css.mouse(state).unwrap_or((0.0, 0.0))
    } else {
        let r = element_rect(v, &hit);
        (r.x + r.w / 2.0, r.y + r.h / 2.0)
    };
    // The game's tooltips set their own width (`min-width:350px`, `width:…`);
    // fall back to a readable measure for bare text.
    let width = if html.contains("width:") { Width::MinContent } else { Width::Fit(300.0) };
    let doc = html::layout_cached(&html, Ctx::Tooltip, Inh::framed(), width);
    // `.framed`: 3px border, 4px 8px padding.
    let (bw, bh) = (doc.w + 22.0, doc.h + 14.0);
    let o = origin(v, &hit, src);
    let (x, mut y) = place(&o, bw, bh, mouse, css.vw, css.vh);
    if state.tip_last_key != hit.id {
        state.tip_last_key = hit.id.clone();
        state.tip_scroll = 0;
    }
    // Taller than the window: `[`/`]` scroll it in 20px steps.
    let overflow = (bh - css.vh).max(0.0);
    let steps = (overflow / 20.0).ceil() as usize;
    state.tip_scroll = state.tip_scroll.min(steps);
    if overflow > 0.0 {
        y = -(state.tip_scroll as f64 * 20.0).min(overflow);
    }
    let r = PxRect::new(x, y, bw, bh);
    paint::framed(screen, sprites, css, &r, 1.0);
    if html.contains("id=\"tooltipCrate\"") || html.contains("id=\"tooltipBuilding\"") {
        let prestige = matches!(src, TooltipSource::Upgrade(uid, _) if UPGRADES.get(*uid).is_some_and(|u| u.pool == Pool::Prestige));
        let glow = PxRect::new(r.x + 4.0, r.y + 4.0, r.w - 8.0, r.h - 8.0);
        paint::corner_glow(screen, css, &glow, if prestige { 0x0f7382 } else { 0x322828 });
    }
    html::paint(screen, sprites, css, state, &doc, x + 11.0, y + 7.0, &[], 1.0);
    state.tooltip_rect = Some(css.cells(&r));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_tooltips_sit_left_of_the_store_and_crate_tooltips_above_the_crate() {
        // Captured from the game at 1400x800: Grandma (388x310) with the mouse
        // at y=330 → (684, 302); store upgrade crate at top 65 → (692, 27).
        assert_eq!(place(&Origin::Store(None), 388.0, 310.0, (1205.0, 330.0), 1400.0, 800.0), (684.0, 302.0));
        let crate_r = PxRect::new(1149.0, 65.0, 48.0, 48.0);
        assert_eq!(place(&Origin::Store(Some(crate_r)), 380.0, 205.0, (1175.0, 90.0), 1400.0, 800.0), (692.0, 27.0));
        // A crate near the top flips below it.
        let top = PxRect::new(100.0, 10.0, 48.0, 48.0);
        let (_, y) = place(&Origin::Crate(top), 300.0, 100.0, (0.0, 0.0), 1400.0, 800.0);
        assert_eq!(y, 58.0 + 4.0);
    }
}
