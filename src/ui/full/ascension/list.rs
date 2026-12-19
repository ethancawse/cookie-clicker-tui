//! The heavenly upgrade list (Tab on the ascension screen), drawn with the
//! game's own vocabulary: a `.smallFramed` panel under `#ascendBox`,
//! `a.option` filter buttons and rows of 48px icons with `.price.heavenly`.
//! The scroll position counts rows, as the keyboard handler does.

use cookie_engine::data::UPGRADES;
use cookie_engine::GameState;

use super::chrome::{FRAMED_EDGE, SMALL_FRAMED};
use super::gfx::{css_box, BoxShadow, BoxStyle, Edge, Fill};
use crate::tui::screen::{BlitOpts, HitAction, ScreenBuffer, TooltipSource, WheelAction};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::ascension::{assigned_upgrade, HeavenlyTree};
use crate::ui::css::{self, text_width, Align, Css, Family, Font, PxRect, Shadow, TextStyle};
use crate::ui::helpers::fmt;
use crate::ui::state::UiState;

const ROW_H: f64 = 56.0;
const SHADOW_1PX: &[Shadow] = &[Shadow::new(0.0, 1.0, 1.0, 0xff000000)];
const OPTION_SHADOWS: &[BoxShadow] = &[
    BoxShadow::outer(0.0, 0.0, 1.0, 2.0, 0x80000000),
    BoxShadow::outer(0.0, 2.0, 4.0, 0.0, 0x40000000),
    BoxShadow::inset(0.0, 0.0, 2.0, 2.0, 0xff000000),
    BoxShadow::inset(0.0, 1.0, 0.0, 1.0, 0x80ffffff),
];

pub(super) fn render(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    css: &Css,
    tree: &HeavenlyTree,
) {
    let pw = (css.vw - 40.0).min(560.0);
    let panel = PxRect::new(((css.vw - pw) / 2.0).round(), 172.0, pw, (css.vh - 184.0).max(120.0));
    css_box(screen, sprites, css, &panel, &SMALL_FRAMED, "smallFramed");

    // `a.option` filters; `:hover` (and the active one) light the border white.
    let cur = state.ascend_list_filter.clone();
    let font = Font::new(Family::Tahoma, 12.0);
    let mut fx = panel.x + 10.0;
    for (fid, label) in [("available", "Available"), ("owned", "Owned"), ("all", "All Heavenly Upgrades")] {
        let r = PxRect::new(fx, panel.y + 10.0, text_width(&TextStyle::new(font, 0), label) + 18.0, 22.0);
        let lit = cur == fid || css.hover(state, &r);
        let edge = if lit { Edge::Colors([0xffffffff; 4]) } else { FRAMED_EDGE };
        let style = BoxStyle { radius: 2.0, border: 1.0, edge, fill: Fill::Framed, shadows: OPTION_SHADOWS };
        css_box(screen, sprites, css, &r, &style, if lit { "optionLit" } else { "option" });
        let text = if lit { TextStyle::new(font, 0xffffffff) } else { TextStyle::new(font, 0xffcccccc).shadows(SHADOW_1PX) };
        css::text_in(screen, css, &r, Align::Center, label, &text);
        let mut hit = css.hit(format!("ascListFilter-{fid}"), &r, 54);
        hit.on_click = Some(HitAction::AscendListFilter(fid.to_string()));
        screen.add_hit(hit);
        fx = r.right() + 4.0;
    }

    // Same filter and order as the cell list: by price, then id.
    let mut ids = [0usize; UPGRADES.len()];
    let mut n = 0;
    for &id in tree.shown() {
        let bought = g.upgrades[id].bought;
        let include = match cur.as_str() {
            "available" => !bought && tree.open[id],
            "owned" => bought,
            _ => true,
        };
        if include {
            ids[n] = id;
            n += 1;
        }
    }
    let list = &mut ids[..n];
    list.sort_unstable_by(|&a, &b| g.upgrade_price(a).total_cmp(&g.upgrade_price(b)).then(a.cmp(&b)));

    let area = PxRect::new(panel.x + 10.0, panel.y + 42.0, panel.w - 20.0, panel.h - 52.0);
    let rows = ((area.h / ROW_H).floor() as usize).max(1);
    let max_scroll = n.saturating_sub(rows);
    let scroll = state.scroll_get("ascendList").min(max_scroll);
    state.scroll_set("ascendList", scroll);
    let mut wheel = css.hit("ascendListScroll", &area, 46);
    wheel.on_wheel = Some(WheelAction::Scroll { key: "ascendList".to_string(), step: 2, max: max_scroll });
    screen.add_hit(wheel);

    if n == 0 {
        let style = TextStyle::new(Font::new(Family::Tahoma, 13.0), 0xff999999).shadows(SHADOW_1PX);
        css::text_in(screen, css, &PxRect::new(area.x, area.y, area.w, 40.0), Align::Center, "No heavenly upgrades in this category.", &style);
        return;
    }
    let row_w = if n > rows {
        css::scrollbar(screen, css, &PxRect::new(area.right() - 17.0, area.y, 17.0, rows as f64 * ROW_H), n as f64 * ROW_H, scroll as f64 * ROW_H);
        area.w - 21.0
    } else {
        area.w
    };

    let name_style = TextStyle::new(Font::new(Family::Tahoma, 13.0).bold(), 0xffffffff).shadows(SHADOW_1PX);
    let price_font = Font::new(Family::Tahoma, 12.0).bold();
    for (i, &uid) in list.iter().skip(scroll).take(rows).enumerate() {
        let u = &UPGRADES[uid];
        let st = &g.upgrades[uid];
        let open = tree.open[uid];
        let row = PxRect::new(area.x, area.y + i as f64 * ROW_H, row_w, ROW_H);
        if css.hover(state, &row) {
            css::fill(screen, css, &row, 0x1affffff);
        }
        let dim = BlitOpts { alpha_scale: if open || st.bought { 1.0 } else { 0.5 }, ..Default::default() };
        let icon = assigned_upgrade(g, uid).map_or(u.icon, |a| UPGRADES[a].icon);
        css::icon(screen, sprites, css, "icons.png", icon, &PxRect::new(row.x + 4.0, row.y + 4.0, 48.0, 48.0), &dim);
        let text_x = row.x + 60.0;
        let text_w = row.w - 64.0;
        css::text_in(screen, css, &PxRect::new(text_x, row.y + 9.0, text_w, 16.0), Align::Left, u.name, &name_style.opacity(dim.alpha_scale));
        let line2 = PxRect::new(text_x, row.y + 29.0, text_w, 16.0);
        if st.bought {
            let s = if u.name.starts_with("Permanent upgrade slot ") {
                format!("Owned: {} (click to set)", assigned_upgrade(g, uid).map_or("Empty", |a| UPGRADES[a].name))
            } else {
                "Owned".to_string()
            };
            css::text_in(screen, css, &line2, Align::Left, &s, &TextStyle::new(price_font, 0xffffffcc).shadows(SHADOW_1PX));
        } else {
            // `.price.heavenly`: green when affordable, `.disabled` red otherwise.
            let can = open && g.upgrade_can_buy(uid);
            css::image(screen, sprites, css, "heavenlyMoney.png", None, &PxRect::new(text_x, line2.y + 1.0, 16.0, 16.0), &dim);
            let color = if can { 0xff66ff66 } else { 0xffff6666 };
            let style = TextStyle::new(price_font, color).shadows(SHADOW_1PX).opacity(dim.alpha_scale);
            css::text_in(screen, css, &line2.inset(0.0, 0.0, 0.0, 18.0), Align::Left, &fmt(g, g.upgrade_price(uid), 0), &style);
        }
        let mut hit = css.hit(format!("ascListItem-{uid}"), &row, 52);
        hit.on_click = Some(HitAction::AscendClickNode(uid));
        hit.tooltip = Some(TooltipSource::Upgrade(uid, "ascend"));
        screen.add_hit(hit);
    }
}
