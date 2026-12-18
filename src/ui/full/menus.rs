//! `#menu`: Options (`prefs`), Statistics (`stats`, including achievements)
//! and Info (`log`), drawn into `#centerArea` with its scrollbar.

use cookie_engine::GameState;

use crate::tui::screen::ScreenBuffer;
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::PxRect;
use crate::ui::full::View;
use crate::ui::middle_panel::render_menu_body;
use crate::ui::state::UiState;

/// Draw the open menu (`g.on_menu`) into the `#centerArea` box `area`.
pub fn render(screen: &mut ScreenBuffer, state: &mut UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View, area: PxRect) {
    render_menu_body(screen, state, g, sprites, v.css.cells(&area));
}
