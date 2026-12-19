//! Full mode: the game drawn in CSS pixels after `index.html` and `style.css`.
//!
//! Every area renders from a [`View`]: the frame's unit conversion plus the
//! three-column `FullLayout`. Classic and Minimal modes keep the cell renderers
//! in the sibling modules.

pub mod ascension;
pub mod left;
pub mod menus;
pub mod middle;
pub mod minigames;
pub mod overlays;
pub mod store;

use cookie_engine::GameState;

use crate::tui::screen::ScreenBuffer;
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{self, Css, FullLayout};
use crate::ui::state::{Layout, UiState};

/// Unit conversion and column layout for one Full-mode frame.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub css: Css,
    pub lay: FullLayout,
}

impl View {
    /// `Some` exactly when the screen renders Full mode.
    pub fn of(screen: &ScreenBuffer) -> Option<View> {
        let css = Css::of(screen)?;
        Some(View { css, lay: FullLayout::new(&css) })
    }

    /// The columns in cells, for code that positions by cell.
    pub fn cell_layout(&self) -> Layout {
        let c = &self.css;
        let l = &self.lay;
        let left = c.cells(&l.left);
        let mid = c.cells(&l.mid);
        let right = c.cells(&l.right);
        Layout {
            left,
            left_beam_x: c.cells(&l.left_beam).x,
            mid,
            right_beam_x: c.cells(&l.right_beam).x,
            right,
        }
    }
}

/// The game screen below the overlays: the three sections and both beams,
/// or the ascension screen.
pub fn render(screen: &mut ScreenBuffer, state: &mut UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    if g.on_ascend || g.ascend_timer > 0 {
        ascension::render(screen, state, g, sprites, v);
        return;
    }
    left::render(screen, state, g, sprites, v);
    middle::render(screen, state, g, sprites, v);
    css::vertical_beam(screen, sprites, &v.css, &v.lay.left_beam);
    css::vertical_beam(screen, sprites, &v.css, &v.lay.right_beam);
    store::render(screen, state, g, sprites, v);
    // `.reincarnating`: both separators and the middle and right sections stay
    // at `opacity: 0` on `#game`'s black until the intro ends.
    if g.reincarnate_timer > 0 {
        let l = &v.lay;
        css::fill(screen, &v.css, &css::PxRect::new(l.left_beam.x, 0.0, l.vw - l.left_beam.x, l.vh), 0xff000000);
    }
}
