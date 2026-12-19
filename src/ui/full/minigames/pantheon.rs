//! Pantheon (`minigamePantheon.js`): `#templeSlots`, `#templeInfo` with the
//! worship swaps and lump refill, the `#templeGods` roster and the dragged
//! spirit (`#templeDrag`).

use cookie_engine::data::PANTHEON_GODS;
use cookie_engine::state::now_ms;
use cookie_engine::GameState;

use crate::tui::screen::{BlitOpts, HitAction, ScreenBuffer, TooltipSource};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{self, flow, wrap, Align, Css, Family, Font, PxRect, Run, Shadow, TextStyle};
use crate::ui::helpers::fmt_time;
use crate::ui::state::UiState;

use super::{
    animate, argb, card, center_start, icon, lump_refill, per_line, round_rect, sprite, transformed, Ctx, BOUNCE, EASE,
};

const GOD_W: f64 = 60.0;
const GOD_H: f64 = 74.0;
/// Line box of a row of `.templeGod` inline-blocks.
const LINE_H: f64 = 76.0;
const PAD_X: f64 = 24.0;
const INFO: Font = Font::new(Family::Tahoma, 11.0);
const INFO_SHADOW: &[Shadow] = &[Shadow::new(-1.0, 1.0, 0.0, 0xff000000)];
/// `.templeGem1..3` in `icons.png`.
const GEMS: [[f64; 2]; 3] = [[1104.0, 720.0], [1128.0, 720.0], [1104.0, 744.0]];

/// `#templeSwaps`: `Worship swaps: <span class="titleFont">2/3</span> (next in …)`.
fn swaps_runs(g: &GameState) -> [(String, bool); 3] {
    let m = &g.pantheon;
    let full = g.loc.fmt("Worship swaps: %1", &["\u{1}"]);
    let (before, after) = full.split_once('\u{1}').unwrap_or((full.as_str(), ""));
    let mut after = after.to_string();
    if m.swaps < 3 {
        let hours = match m.swaps {
            0 => 16.0,
            1 => 4.0,
            _ => 1.0,
        };
        let t2 = m.swap_t + hours * 3_600_000.0 - now_ms();
        let next = g.loc.fmt("next in %1", &[&fmt_time(g, (t2 / 1000.0 + 1.0) * g.fps)]);
        after.push_str(&format!(" ({next})"));
    }
    [(before.to_string(), false), (format!("{}/3", m.swaps), true), (after, false)]
}

fn run_style(g: &GameState, title: bool) -> TextStyle<'static> {
    if title {
        let c = if g.pantheon.swaps > 0 { 0xffffffff } else { 0xffcc0000 };
        TextStyle::new(Font::new(Family::Merriweather, 11.0), c).shadows(INFO_SHADOW)
    } else {
        TextStyle::new(INFO, argb(0.75, 0xffffff)).shadows(INFO_SHADOW)
    }
}

/// `#templeInfo` width and its text's line count for content width `cw`.
fn info_box(g: &GameState, cw: f64) -> (f64, usize) {
    let runs = swaps_runs(g);
    let natural: f64 = runs.iter().map(|(s, t)| css::text_width(&run_style(g, *t), s)).sum();
    let w = (natural + 48.0).min(cw);
    let text: String = runs.iter().map(|(s, _)| s.as_str()).collect();
    (w, wrap(&INFO, &text, (w - 48.0).max(0.0)).len().max(1))
}

/// Spirits in `#templeGods`: unslotted ones in id order, plus the dragged
/// spirit's placeholder while it is not over a slot.
fn roster(g: &GameState, state: &UiState, over_slot: bool) -> Vec<usize> {
    let drag = state.dragging_god_id;
    (0..PANTHEON_GODS.len())
        .filter(|&id| {
            if drag == Some(id) {
                !over_slot
            } else {
                g.pantheon.god_slot[id] < 0
            }
        })
        .collect()
}

struct Geo {
    x0: f64,
    cw: f64,
    slots_y: f64,
    slot_lines: usize,
    info: PxRect,
    info_lines: usize,
    gods_y: f64,
}

fn geometry(g: &GameState, r: &PxRect) -> Geo {
    let cw = (r.w - 2.0 * PAD_X).max(0.0);
    let slot_lines = 3usize.div_ceil(per_line(GOD_W, cw));
    let slots_y = r.y + 8.0;
    let (iw, info_lines) = info_box(g, cw);
    let info_h = 16.0 + 1.0 + 11.0 * info_lines as f64;
    let info = PxRect::new(r.x + PAD_X + (cw - iw) / 2.0, slots_y + LINE_H * slot_lines as f64 + 12.0, iw, info_h);
    Geo { x0: r.x + PAD_X, cw, slots_y, slot_lines, info, info_lines, gods_y: info.bottom() }
}

pub fn height(g: &GameState, state: &UiState, w: f64) -> f64 {
    let geo = geometry(g, &PxRect::new(0.0, 0.0, w, 0.0));
    let n = roster(g, state, false).len();
    let rows = n.div_ceil(per_line(GOD_W, geo.cw - 16.0)).max(1);
    geo.gods_y + 16.0 + rows as f64 * LINE_H + 4.0
}

/// Icon box of a `.templeGod` card at `r` (`.templeIcon` margins).
fn icon_rect(r: &PxRect, in_slot: bool, hover: bool) -> PxRect {
    let top = if in_slot { 2.0 } else { 12.0 };
    PxRect::new(r.x + 6.0, r.y + top - if hover { 1.0 } else { 0.0 }, 48.0, 48.0)
}

#[allow(clippy::too_many_arguments)]
fn spirit(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    css: &Css,
    g: &GameState,
    id: usize,
    r: &PxRect,
    in_slot: bool,
    hover_ms: Option<f64>,
    active: bool,
    dragged: bool,
    lifted: bool,
) {
    let hover = hover_ms.is_some();
    let rect = r.offset(0.0, if active { 1.0 } else if hover || lifted { -1.0 } else { 0.0 });
    let row = if active { 2 } else if hover { 1 } else { 0 };
    // `.templeGodN` columns by id; the dragged card loses its column class.
    let col = if dragged { 0 } else { id % 4 };
    card(screen, sprites, css, &rect, col, row, hover || lifted, !in_slot, 1.0);
    let mut ic = icon_rect(&rect, in_slot, hover);
    if let (true, Some(ms)) = (g.prefs.fancy, hover_ms) {
        ic = transformed(&ic, animate(BOUNCE, ms, 800.0, true, EASE), 24.0, 48.0);
    }
    icon(screen, sprites, css, PANTHEON_GODS[id].icon, &ic, true, &BlitOpts::default());
}

pub fn render(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    cx: &mut Ctx,
    r: PxRect,
) {
    let css = cx.css;
    let m = &g.pantheon;
    super::backdrop(screen, sprites, &css, &r, "BGpantheon.jpg");
    let geo = geometry(g, &r);
    let drag = state.dragging_god_id;
    let down = state.mouse.down;

    // `#templeSlots`: Diamond, Ruby, Jade at `top:-4px/0/4px`.
    let per = per_line(GOD_W, geo.cw);
    let mut slot_rects = [PxRect::default(); 3];
    for (s, slot_rect) in slot_rects.iter_mut().enumerate() {
        let (line, col) = (s / per, s % per);
        let in_line = (3 - line * per).min(per);
        let x = center_start(geo.x0, geo.cw, in_line as f64 * GOD_W) + col as f64 * GOD_W;
        *slot_rect = PxRect::new(x, geo.slots_y + line as f64 * LINE_H + (s as f64 - 1.0) * 4.0, GOD_W, GOD_H);
    }
    let hovered_slot = slot_rects.iter().position(|sr| css.hover(state, sr));
    for (s, sr) in slot_rects.iter().enumerate() {
        let hover = hovered_slot == Some(s);
        let hover_ms = if drag.is_none() { cx.hover_ms(state, &format!("pantheonSlot-{s}"), sr) } else { None };
        let occupant = usize::try_from(m.slot[s]).ok().filter(|&id| drag != Some(id));
        let row = if hover && down { 2 } else if hover { 1 } else { 0 };
        card(screen, sprites, &css, sr, s, row, false, true, 1.0);
        if let Some(id) = occupant {
            spirit(screen, sprites, &css, g, id, sr, true, hover_ms, hover_ms.is_some() && down, false, false);
        }
        // `.templeGod .templeGem{left:18px;bottom:8px}`, above the spirit.
        let gem = PxRect::new(sr.x + 18.0, sr.bottom() - 32.0, 24.0, 24.0);
        let [gx, gy] = GEMS[s];
        sprite(screen, sprites, &css, "icons.png", [gx, gy, 24.0, 24.0], &gem, true, &BlitOpts::default());

        let mut hit = cx.region(format!("pantheonSlot-{s}"), sr, 22);
        hit.on_click = Some(HitAction::PantheonClickSlot(s));
        if let Ok(id) = usize::try_from(m.slot[s]) {
            hit.on_right_click = Some(HitAction::PantheonUnslot(id));
            hit.drag_god = Some(id);
        }
        hit.drop_slot = Some(s);
        hit.tooltip = Some(TooltipSource::PantheonSlot(s));
        cx.add(screen, hit, sr);
    }

    // `#templeInfo`: a dark pill with the lump refill and the swaps line.
    let info = geo.info;
    round_rect(screen, &css, &info, 16.0, 0xbf000000);
    let runs = swaps_runs(g);
    let styled: Vec<Run> = runs.iter().map(|(s, t)| Run::new(s.clone(), run_style(g, *t))).collect();
    let text_w = (info.w - 48.0).max(0.0);
    let swaps = PxRect::new(info.x + 32.0, info.y + 8.0, text_w, 1.0 + 11.0 * geo.info_lines as f64);
    flow(Some(screen), &css, swaps.x, swaps.y, swaps.w, Some(11.0), Align::Center, &styled);
    let mut shit = cx.region("pantheonSwapsInfo", &swaps, 20);
    shit.tooltip = Some(TooltipSource::Static(
        "<div style=\"padding:8px;width:320px;font-size:11px;text-align:center;\">Each time you slot a spirit, you use up one worship swap.<div class=\"line\"></div>If you have 2 swaps left, the next one will refill after 1 hour.<br>If you have 1 swap left, the next one will refill after 4 hours.<br>If you have 0 swaps left, you will get one after 16 hours.<div class=\"line\"></div>Unslotting a spirit costs no swaps.</div>".to_string(),
    ));
    cx.add(screen, shit, &swaps);
    let lump = PxRect::new(info.x + 6.0, info.y + 2.0, 24.0, 24.0);
    lump_refill(screen, sprites, cx, state, &lump);
    let mut lhit = cx.region("pantheonRefill", &lump, 20);
    lhit.on_click = Some(HitAction::PantheonRefillLump);
    lhit.tooltip = Some(TooltipSource::PantheonRefill);
    cx.add(screen, lhit, &lump);

    // `#templeGods`: the roster, centered lines of 60x74 cards.
    let list = roster(g, state, hovered_slot.is_some());
    let per = per_line(GOD_W, geo.cw - 16.0);
    for (i, &id) in list.iter().enumerate() {
        let (line, col) = (i / per, i % per);
        let in_line = (list.len() - line * per).min(per);
        let x = center_start(geo.x0 + 8.0, geo.cw - 16.0, in_line as f64 * GOD_W) + col as f64 * GOD_W;
        let gr = PxRect::new(x, geo.gods_y + 8.0 + line as f64 * LINE_H, GOD_W, GOD_H);
        if drag == Some(id) || !cx.visible(&gr) {
            // `.templeGodPlaceholder`: an invisible gap.
            continue;
        }
        let hover_ms = if drag.is_none() { cx.hover_ms(state, &format!("pantheonGod-{id}"), &gr) } else { None };
        // A spirit picked by click (to place with a second click) stays lifted.
        let picked = state.selected_god_id == Some(id);
        spirit(screen, sprites, &css, g, id, &gr, false, hover_ms, hover_ms.is_some() && down, false, picked);
        let mut hit = cx.region(format!("pantheonGod-{id}"), &gr, 22);
        hit.on_click = Some(HitAction::PantheonClickGod(id));
        hit.on_right_click = Some(HitAction::PantheonUnslot(id));
        hit.drag_god = Some(id);
        hit.tooltip = Some(TooltipSource::PantheonGod(id));
        cx.add(screen, hit, &gr);
    }

    // `#templeDrag`: the dragged spirit follows the mouse or snaps to a slot.
    if let (Some(id), Some((mx, my))) = (drag, css.mouse(state)) {
        let at = match hovered_slot {
            Some(s) => slot_rects[s],
            None => PxRect::new(mx - GOD_W / 2.0, my - 32.0, GOD_W, GOD_H),
        };
        spirit(screen, sprites, &css, g, id, &at, false, None, false, true, true);
    }
}
