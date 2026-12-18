//! Minigame panels (`.rowSpecial`): Garden, Stock Market, Pantheon, Grimoire.

use cookie_engine::GameState;

use crate::tui::screen::ScreenBuffer;
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::PxRect;
use crate::ui::full::View;
use crate::ui::minigames::render_minigame;
use crate::ui::state::UiState;

/// Height in CSS px of building `bid`'s `.rowSpecial` box at width `w`.
pub fn panel_height(_g: &GameState, _state: &UiState, bid: usize, _w: f64) -> f64 {
    match bid {
        2 => 352.0,
        5 => 844.0,
        6 => 220.0,
        _ => 143.0,
    }
}

/// Draw building `bid`'s minigame into its `.rowSpecial` box `r`.
pub fn render(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    v: &View,
    bid: usize,
    r: PxRect,
) {
    render_minigame(screen, state, g, sprites, bid, v.css.cells(&r));
}
