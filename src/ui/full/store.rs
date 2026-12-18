//! `#sectionRight`: the store with switches, upgrades, bulk buttons and
//! products, scrolled with its own scrollbar.

use cookie_engine::GameState;

use crate::tui::screen::ScreenBuffer;
use crate::tui::sprites::SpriteAtlas;
use crate::ui::full::View;
use crate::ui::right_panel::render_right_panel;
use crate::ui::state::UiState;

pub fn render(screen: &mut ScreenBuffer, state: &mut UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    render_right_panel(screen, state, g, sprites, v.css.cells(&v.lay.right));
}
