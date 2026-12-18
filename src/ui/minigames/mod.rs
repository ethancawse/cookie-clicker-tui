pub mod garden;
pub mod grimoire;
pub mod market;
pub mod pantheon;

use cookie_engine::GameState;

use crate::tui::screen::{HitAction, HitRegion, ScreenBuffer, WheelAction, ATTR_BOLD, THEME};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::menu_style::{button, ButtonOpts};
use crate::ui::state::{PanelRect, UiState};

const BRASS: i32 = 0xffca78;
const BLUE: i32 = 0x98caff;
const MINT: i32 = 0x7ce4b5;
const CORAL: i32 = 0xff8787;

// Activity titles and counters are ASCII. On small headers keep the live
// counter rather than letting the title push it under the window controls.
fn minimal_title(
    screen: &mut ScreenBuffer,
    rect: PanelRect,
    edge: i32,
    title: &str,
    detail: &str,
    color: i32,
) {
    let (x, y) = (rect.x, rect.y);
    let bg = Some(THEME.bg_panel_alt);
    let room = (edge - x - 1).max(0);
    screen.set_cell(x, y, '▌', BRASS, bg, ATTR_BOLD);
    if detail.is_empty() || room >= (title.len() + detail.len() + 1) as i32 {
        let pad = i32::from(room >= (title.len() + detail.len() + 2) as i32);
        screen.draw_text(x + 1 + pad, y, title, THEME.text, bg, ATTR_BOLD, room as usize);
    }
    if !detail.is_empty() {
        screen.draw_right(x + 1, y, room, detail, color, bg, ATTR_BOLD);
    }
}

/// Return the exclusive right edge available for the rest of the header.
fn header_controls(screen: &mut ScreenBuffer, state: &UiState, rect: PanelRect) -> i32 {
    let close_x = (rect.x + rect.w - 4).max(rect.x);
    let label = if state.minigame_expanded { "Split" } else { "Expand" };
    let minimal = screen.minimal;
    let width = label.len() as i32 + if minimal && rect.w < 36 { 0 } else { 2 };
    let expand_x = close_x - width - 1;
    if expand_x > rect.x + 2 {
        button(
            screen, state, expand_x, rect.y, width, label,
            ButtonOpts {
                id: "mgExpand".into(),
                z: 20,
                fg: Some(if minimal { BLUE } else { THEME.text_muted }),
                on_click: Some(HitAction::ToggleMinigameExpand),
                ..Default::default()
            },
        );
    }
    button(
        screen, state, close_x, rect.y, 3, if minimal { "×" } else { "x" },
        ButtonOpts {
            id: "mgClose".into(),
            z: 20,
            fg: Some(if minimal { CORAL } else { THEME.red }),
            on_click: Some(HitAction::CloseMinigame),
            ..Default::default()
        },
    );
    if expand_x > rect.x + 2 {
        (expand_x - 1).max(rect.x + 1)
    } else {
        (close_x - 1).max(rect.x + 1)
    }
}

/// A list that fits should not intercept wheel events meant for the buildings.
#[allow(clippy::too_many_arguments)]
fn list_scroll(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    rect: PanelRect,
    key: &str,
    id: &str,
    total: usize,
    visible: usize,
    step: i32,
) -> usize {
    let max = total.saturating_sub(visible);
    let pos = state.scroll_get(key);
    let start = pos.min(max);
    if start != pos {
        state.scroll_set(key, start);
    }
    if max > 0 {
        let mut hit = HitRegion::new(id, rect.x, rect.y, rect.w, rect.h, 19);
        hit.on_wheel = Some(WheelAction::Scroll {
            key: key.into(),
            step: step.min(visible as i32),
            max,
        });
        screen.add_hit(hit);
        screen.draw_scrollbar(rect.x + rect.w - 1, rect.y, rect.h, start, total, visible);
    }
    start
}

fn icon_size(screen: &ScreenBuffer, w: i32, h: i32) -> (f64, f64) {
    let ratio = screen.cell_aspect();
    let width = (w as f64).min(h as f64 / ratio);
    (width, width * ratio)
}

pub fn render_minigame(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    bid: usize,
    rect: PanelRect,
) {
    match bid {
        2 => garden::render_garden(screen, state, g, sprites, rect),
        5 => market::render_market(screen, state, g, sprites, rect),
        6 => pantheon::render_pantheon(screen, state, g, sprites, rect),
        7 => grimoire::render_grimoire(screen, state, g, sprites, rect),
        _ => {}
    }
}
