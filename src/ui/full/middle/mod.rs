//! `#sectionMiddle`: news ticker and menu buttons (`#comments`), sugar lumps,
//! and `#centerArea` with the muted-buildings shelf, building rows, the open
//! minigame's `.rowSpecial` box, or the open menu.

mod comments;
mod diorama;
mod paint;
mod rows;

use cookie_engine::data::BUILDINGS;
use cookie_engine::GameState;

use crate::tui::screen::{BlitOpts, HitRegion, ScreenBuffer};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{self, Css, PxRect, SCROLLBAR_W};
use crate::ui::full::{menus, View};
use crate::ui::state::UiState;

/// `#centerArea` scrollTop in CSS px.
pub const SCROLL_KEY: &str = "centerArea";
/// Largest scrollTop of the last frame, for keyboard scrolling.
const SCROLL_MAX_KEY: &str = "centerArea.max";
/// Visible height of the last frame, for page scrolling.
const SCROLL_PAGE_KEY: &str = "centerArea.page";
/// Chrome scrolls 100px per wheel notch and 40px per arrow key.
const WHEEL_STEP: i32 = 100;
const ARROW_STEP: i32 = 40;

/// `#comments` height: 16px padding + 64px + 32px padding.
pub(crate) const COMMENTS_H: f64 = 112.0;

pub fn render(screen: &mut ScreenBuffer, state: &mut UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    let View { css, lay } = *v;
    let section = PxRect::new(lay.mid.x - 16.0, 0.0, lay.mid.w + 16.0, lay.vh);
    css::clip(screen, &css, &section);
    let area = lay.center;
    if g.on_menu.is_empty() {
        rows::render(screen, state, g, sprites, v);
    } else {
        menu_background(screen, sprites, &css, &area);
        menus::render(screen, state, g, sprites, v, area);
    }
    comments::render(screen, state, g, sprites, v);
    comments::render_lumps(screen, state, g, sprites, v);
    css::unclip(screen);
}

/// `#game.onMenu #centerArea`: `shadedBorders.png` at 100% over `darkNoise.jpg` on black.
fn menu_background(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, area: &PxRect) {
    let opts = BlitOpts { keep_text: false, ..Default::default() };
    css::fill(screen, css, area, 0xff000000);
    css::tiled(screen, sprites, css, "darkNoise.jpg", area, (0.0, 0.0), (true, true), &opts);
    let shade = PxRect::new(area.x, area.y, (area.w - SCROLLBAR_W).max(0.0), area.h);
    css::image(screen, sprites, css, "shadedBorders.png", None, &shade, &opts);
}

/// `#backgroundCanvas` showing through the middle section, which has no
/// background of its own.
pub(crate) fn window_background(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, g: &GameState, v: &View, r: &PxRect) {
    crate::ui::full::window_background(screen, sprites, &v.css, g, r, 1.0, 1.0);
}

/// A hit region for `r`, never smaller than the cell under its center so
/// thin CSS boxes stay clickable.
pub(crate) fn hit(css: &Css, id: impl Into<String>, r: &PxRect, z: i32) -> HitRegion {
    let mut h = css.hit(id, r, z);
    if h.w <= 0 || h.h <= 0 {
        let cell = css.px(&crate::ui::state::PanelRect { x: 0, y: 0, w: 1, h: 1 });
        h.x = ((r.x + r.w / 2.0) / cell.w).floor() as i32;
        h.y = ((r.y + r.h / 2.0) / cell.h).floor() as i32;
        h.w = 1;
        h.h = 1;
    }
    h
}

/// The building whose minigame is open, if it can show.
pub(crate) fn open_minigame(state: &UiState, g: &GameState) -> Option<usize> {
    state
        .open_minigame
        .as_deref()
        .and_then(|name| BUILDINGS.iter().position(|b| b.name == name))
        .filter(|&bid| g.ascension_mode != 1 && g.is_minigame_ready(bid))
}

/// Keyboard scrolling of `#centerArea`: `delta` ±1 is an arrow key, larger
/// steps are pages.
pub fn scroll_by_keys(state: &mut UiState, delta: i32) {
    let max = state.scroll_get(SCROLL_MAX_KEY);
    let step = if delta.abs() <= 1 {
        delta * ARROW_STEP
    } else {
        delta.signum() * (state.scroll_get(SCROLL_PAGE_KEY) as f64 * 0.875).round() as i32
    };
    state.scroll_by(SCROLL_KEY, step, max);
}
