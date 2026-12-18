//! `#sectionMiddle`: news ticker and menu buttons (`#comments`), sugar lumps,
//! and `#centerArea` with building rows, minigame panels or the open menu.

use cookie_engine::data::BUILDINGS;
use cookie_engine::GameState;

use crate::tui::screen::ScreenBuffer;
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{self, PxRect, SCROLLBAR_W};
use crate::ui::full::{menus, minigames, View};
use crate::ui::middle_panel::render_middle_panel;
use crate::ui::state::UiState;

pub fn render(screen: &mut ScreenBuffer, state: &mut UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    let View { css, lay } = *v;
    render_middle_panel(screen, state, g, sprites, css.cells(&lay.mid), |_, _, _, _, _, _| {});
    let area = lay.center;
    if !g.on_menu.is_empty() {
        menus::render(screen, state, g, sprites, v, area);
        return;
    }
    let open_bid = state
        .open_minigame
        .as_deref()
        .and_then(|name| BUILDINGS.iter().position(|b| b.name == name))
        .filter(|&bid| g.ascension_mode != 1 && g.is_minigame_ready(bid));
    if let Some(bid) = open_bid {
        let w = area.w - SCROLLBAR_W;
        let r = PxRect::new(area.x, area.y, w, minigames::panel_height(g, state, bid, w));
        css::clip(screen, &css, &area);
        css::fill(screen, &css, &r, 0xff000000);
        minigames::render(screen, state, g, sprites, v, bid, r);
        css::unclip(screen);
    }
}
