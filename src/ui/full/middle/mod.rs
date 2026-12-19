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
use crate::ui::helpers::get_background_theme;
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

/// `Game.bg`, `Game.bgFade` and `Game.bgR` (`main.js:15260-15293`): the
/// default background crossfading into the grandmapocalypse ones as
/// `elderWrathD` creeps toward the wrath level, or the chosen background.
fn background_pics(g: &GameState) -> (&'static str, &'static str, f64) {
    if g.bg_type != 0 && g.ascension_mode != 1 {
        let pic = get_background_theme(g).pic;
        return (pic, pic, 0.0);
    }
    let default = if g.season == "fools" { "bgMoney" } else { "bgBlue" };
    let d = g.elder_wrath_d;
    if d < 1.0 || g.prefs.not_scary {
        (default, default, 0.0)
    } else if d < 2.0 {
        (default, "grandmas1", d - 1.0)
    } else if d < 3.0 {
        ("grandmas1", "grandmas2", d - 2.0)
    } else {
        ("grandmas2", "grandmas3", d - 3.0)
    }
}

/// `#backgroundCanvas` behind the middle section: the window background tiled
/// from the viewport origin under a stretched `shadedBordersSoft.png`.
pub(crate) fn window_background(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, g: &GameState, v: &View, r: &PxRect) {
    if r.is_empty() {
        return;
    }
    let css = &v.css;
    let opts = BlitOpts { keep_text: false, ..Default::default() };
    let (bg, fade, ratio) = background_pics(g);
    css::tiled(screen, sprites, css, &format!("{bg}.jpg"), r, (-r.x, -r.y), (true, true), &opts);
    if ratio > 0.0 {
        let fade_opts = BlitOpts { alpha_scale: ratio.min(1.0), ..opts };
        css::tiled(screen, sprites, css, &format!("{fade}.jpg"), r, (-r.x, -r.y), (true, true), &fade_opts);
    }
    let (vw, vh) = (v.lay.vw.max(1.0), v.lay.vh.max(1.0));
    let src = [r.x / vw * 256.0, r.y / vh * 256.0, r.w / vw * 256.0, r.h / vh * 256.0];
    css::image(screen, sprites, css, "shadedBordersSoft.png", Some(src), r, &opts);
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
