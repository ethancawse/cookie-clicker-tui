//! `#sectionLeft`: bakery name, cookie counter, big cookie, milk, buffs and
//! wrinklers over the season background.

use cookie_engine::GameState;

use crate::tui::screen::ScreenBuffer;
use crate::tui::sprites::SpriteAtlas;
use crate::ui::full::View;
use crate::ui::left_panel::render_left_panel;
use crate::ui::state::UiState;

pub fn render(screen: &mut ScreenBuffer, state: &mut UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    render_left_panel(screen, state, g, sprites, v.css.cells(&v.lay.left));
}
