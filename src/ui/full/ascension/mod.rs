//! The ascension screen (`#ascend`, `Game.UpdateAscend`,
//! `Game.BuildAscendTree`) and the ascend intro, in CSS px.
//!
//! Layers, bottom to top: the star canvas and `#ascendBG`, the heavenly tree
//! (or the upgrade list), `#ascendOverlay`, `#versionNumber`.

mod chrome;
mod gfx;
mod intro;
mod list;
mod sky;
mod tree;

use cookie_engine::GameState;

use crate::tui::screen::{ScreenBuffer, WheelAction};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::ascension::HeavenlyTree;
use crate::ui::css::PxRect;
use crate::ui::full::View;
use crate::ui::state::UiState;

pub fn render(screen: &mut ScreenBuffer, state: &mut UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    let css = &v.css;
    if g.ascend_timer > 0 && !g.on_ascend {
        intro::render(screen, g, sprites, v);
        chrome::version(screen, css, g);
        return;
    }

    sky::render(screen, sprites, css, g, &state.ascend_cam);
    let tree = HeavenlyTree::new(g);
    let map = state.ascend_view != "list";
    if map {
        // `#ascend { cursor: move }`: drag anywhere to pan, wheel to zoom.
        let mut pan = css.hit("ascendCanvasPan", &PxRect::new(0.0, 0.0, css.vw, css.vh), 45);
        pan.on_wheel = Some(WheelAction::AscendZoom);
        screen.add_hit(pan);
        let blocked = [chrome::box_rect(css), chrome::info_rect(css)];
        tree::render(screen, state, g, sprites, css, &tree, &blocked);
    } else {
        list::render(screen, state, g, sprites, css, &tree);
    }
    chrome::render(screen, state, g, sprites, css, map);
    chrome::version(screen, css, g);
}
