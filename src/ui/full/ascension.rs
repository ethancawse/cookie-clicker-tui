//! The ascension screen: heavenly upgrade tree, `#ascendBox` and reincarnate.

use cookie_engine::GameState;

use crate::tui::screen::ScreenBuffer;
use crate::tui::sprites::SpriteAtlas;
use crate::ui::ascension::render_ascension_screen;
use crate::ui::full::View;
use crate::ui::state::UiState;

pub fn render(screen: &mut ScreenBuffer, state: &mut UiState, g: &GameState, sprites: &mut SpriteAtlas, _v: &View) {
    render_ascension_screen(screen, state, g, sprites);
}
