//! `#products`: the `#storeBulk` bar and one 64px `.product` per building.

use cookie_engine::data::BUILDINGS;
use cookie_engine::GameState;

use super::{hit, over, paint, pre_bar, pre_style, section_label, visible, BEAM};
use crate::tui::screen::{BlitOpts, HitAction, HitRegion, ScreenBuffer, TooltipSource};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{self, line_metrics, wrap, Align, Css, Family, Font, PxRect, Shadow, TextStyle, SHADOW_SOFT, STORE_W};
use crate::ui::helpers::{building_name, fmt};
use crate::ui::right_panel::compute_bulk_price;
use crate::ui::state::{PanelRect, UiState};

const BULK_H: f64 = 32.0;
const PRODUCT_H: f64 = 64.0;

/// `.product .content`: `text-shadow` inherited by the price line.
const CONTENT_SHADOWS: [Shadow; 2] = [Shadow::new(0.0, 2.0, 6.0, 0xff000000), Shadow::new(0.0, 1.0, 1.0, 0xff000000)];
/// `.product .content .owned`.
const OWNED_SHADOW: [Shadow; 1] = [Shadow::new(0.0, 0.0, 8.0, 0xffffffff)];

const BULK_TIP: &str = "You can also press <b>Ctrl</b> to bulk-buy or sell <b>10</b> of a building at a time, or <b>Shift</b> for <b>100</b>.";

/// `#products` below its beam: the bulk bar and every product, including
/// the `toggledOff` ones that keep their place while invisible.
pub(super) fn height() -> f64 {
    BEAM + BULK_H + BUILDINGS.len() as f64 * PRODUCT_H
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    css: &Css,
    vp: &PxRect,
    sec: &PxRect,
    top: f64,
    hovered: bool,
    live: bool,
) {
    let beam = PxRect::new(vp.x, top, STORE_W, BEAM);
    if visible(vp, &beam) {
        css::horizontal_beam(screen, sprites, css, &beam);
        if hovered {
            section_label(screen, css, g, vp.x, top, "Buildings");
        }
    }
    let bar = PxRect::new(vp.x, top + BEAM, STORE_W, BULK_H);
    if visible(vp, &bar) {
        bulk_bar(screen, state, g, sprites, css, vp, &bar, live);
    }

    let selling = g.buy_mode == -1;
    let mut last_locked = 0;
    for (bid, b) in g.buildings.iter().enumerate() {
        let def = &BUILDINGS[bid];
        // `Game.Draw`: a product unlocks once its base price was earned;
        // only the first two locked ones after an unlocked one show.
        let locked = !(b.unlocked || b.bought > 0 || b.amount > 0 || g.cookies_earned >= def.base_price);
        last_locked = if locked { last_locked + 1 } else { 0 };
        let r = PxRect::new(vp.x, top + BEAM + BULK_H + bid as f64 * PRODUCT_H, STORE_W, PRODUCT_H);
        if last_locked > 2 || !visible(vp, &r) {
            continue;
        }
        let price = compute_bulk_price(g, bid);
        let mut hover = false;
        if let Some(mut h) = hit(css, format!("product-{bid}"), &r, vp, 15) {
            hover = over(state, live, &h);
            h.on_click = Some(HitAction::BuyBuilding(bid));
            h.on_right_click = Some(HitAction::SellBuilding(bid));
            h.tooltip = Some(if locked {
                TooltipSource::Static(format!(
                    "<div class=\"name\">???</div><div class=\"line\"></div>Price: <b>{}</b> cookies<br><small>Earn more cookies to reveal this building.</small>",
                    fmt(g, price, 0)
                ))
            } else {
                TooltipSource::Building(bid)
            });
            screen.add_hit(h);
        }
        draw_product(screen, sprites, css, g, sec, &r, bid, price, locked, selling, hover, state.mouse.down);
    }
}

#[allow(clippy::too_many_arguments)]
fn bulk_bar(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    css: &Css,
    vp: &PxRect,
    bar: &PxRect,
    live: bool,
) {
    pre_bar(screen, sprites, css, bar);
    if let Some(mut h) = hit(css, "storeBulkTip", bar, vp, 16) {
        h.tooltip = Some(TooltipSource::Static(BULK_TIP.to_string()));
        screen.add_hit(h);
    }

    // `#storeBulkBuy` at the top and `#storeBulkSell` 1px off the bottom of
    // the first 60px column. When cells are too tall to stack them, they
    // share the column's cells side by side.
    let buy = PxRect::new(bar.x, bar.y, 60.0, 16.0);
    let sell = PxRect::new(bar.x, bar.bottom() - 17.0, 60.0, 16.0);
    let cell = |r: &PxRect| css.cells(&r.intersect(vp));
    let (mut cb, mut cs) = (cell(&buy), cell(&sell));
    if cb.h == 0 || cs.h == 0 || cb.y + cb.h > cs.y {
        let col = cell(&PxRect::new(bar.x, bar.y, 60.0, BULK_H));
        let half = col.w / 2;
        cb = PanelRect { w: half, ..col };
        cs = PanelRect { x: col.x + half, w: col.w - half, ..col };
    }
    for (i, (label, id, r, cells)) in [("Buy", "storeBuyMode", buy, cb), ("Sell", "storeSellMode", sell, cs)].into_iter().enumerate() {
        let mut lit = (i == 0) == (g.buy_mode == 1);
        if cells.w > 0 && cells.h > 0 {
            let mut h = HitRegion::new(id, cells.x, cells.y, cells.w, cells.h, 17);
            lit |= over(state, live, &h);
            h.on_click = Some(HitAction::StoreBulk(i as i32));
            screen.add_hit(h);
        }
        // `.storeBulkMode { padding: 1px 0 }`
        css::text_in(screen, css, &r.inset(1.0, 0.0, 1.0, 0.0), Align::Center, &g.loc.t(label), &pre_style(lit));
    }

    // `.storeBulkAmount`s float after the 60px padding; `#storeBulkMax` is
    // `visibility: hidden` while buying.
    let amounts: [(&str, &str, i32); 4] = [("1", "1", 1), ("10", "10", 10), ("100", "100", 100), ("all", "All", -1)];
    let count = if g.buy_mode == 1 { 3 } else { 4 };
    for (i, &(label, tag, val)) in amounts[..count].iter().enumerate() {
        let r = PxRect::new(bar.x + 60.0 * (i + 1) as f64, bar.y, 60.0, BULK_H);
        let mut lit = g.buy_bulk == val;
        if let Some(mut h) = hit(css, format!("storeBulk-{tag}"), &r, vp, 17) {
            lit |= over(state, live, &h);
            h.on_click = Some(HitAction::StoreBulk(i as i32 + 2));
            screen.add_hit(h);
        }
        let text = if val == -1 { g.loc.t(label) } else { label.to_string() };
        // `padding: 9px 0` around a 14px line.
        css::text_in(screen, css, &r.inset(9.0, 0.0, 9.0, 0.0), Align::Center, &text, &pre_style(lit));
    }
}

/// `buildings.png` column and row: `[0, icon]` unlocked, `[1, icon]` locked
/// (`.icon.off`), Business Day's `[2|3, icon]`, and the Grandmapocalypse
/// grandmas of `iconFunc`.
fn product_icon(g: &GameState, bid: usize, locked: bool) -> (u16, u16) {
    let row = BUILDINGS[bid].icon;
    if g.season == "fools" {
        return (if locked { 3 } else { 2 }, row);
    }
    if locked {
        return (1, row);
    }
    if bid == 1 && g.elder_wrath > 0 {
        if g.prefs.not_scary {
            return (3, 2);
        }
        return [(0, 1), (0, 2), (1, 2), (2, 2)][(g.elder_wrath as usize).min(3)];
    }
    (0, row)
}

/// `displayName`: English names shrink in a `<span>` (font scale, upward
/// shift); Business Day and other languages use `.longProductName` past 12
/// characters.
struct DisplayName {
    text: String,
    scale: f64,
    lift: f64,
    long: bool,
}

fn display_name(g: &GameState, bid: usize) -> DisplayName {
    let text = building_name(g, bid);
    if g.season == "fools" || !g.loc.is_en {
        let long = text.chars().count() > 12;
        return DisplayName { text, scale: 1.0, lift: 0.0, long };
    }
    let (scale, lift) = match bid {
        7 | 9 => (0.9, 2.0),
        11 => (0.8, 3.0),
        12 | 16 => (0.65, 4.0),
        14 => (0.85, 2.0),
        15 => (0.8, 4.0),
        _ => (1.0, 0.0),
    };
    let text = if bid == 12 { "Antim. condenser".to_string() } else { text };
    DisplayName { text, scale, lift, long: false }
}

/// `filter: brightness(115%)` on a color.
fn brighten(argb: u32, k: f64) -> u32 {
    let [a, r, g, b] = argb.to_be_bytes();
    let f = |c: u8| ((c as f64 * k).round().min(255.0)) as u32;
    ((a as u32) << 24) | (f(r) << 16) | (f(g) << 8) | f(b)
}

#[allow(clippy::too_many_arguments)]
fn draw_product(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    css: &Css,
    g: &GameState,
    sec: &PxRect,
    r: &PxRect,
    bid: usize,
    price: f64,
    locked: bool,
    selling: bool,
    hover: bool,
    pressed: bool,
) {
    let b = &g.buildings[bid];
    let enabled = if g.buy_mode == 1 { g.cookies >= price } else { b.amount > 0 };
    // `.product:hover { filter: brightness(115%) }`
    let k = if hover { 1.15 } else { 1.0 };
    let opts = BlitOpts { brightness: k, ..Default::default() };

    // `storeTile.jpg`, shifted by `:nth-child` (`#storeBulk` is child 1).
    let sy = ((6 - bid % 4) % 4) as f64 * PRODUCT_H;
    css::image(screen, sprites, css, "storeTile.jpg", Some([0.0, sy, STORE_W, PRODUCT_H]), r, &opts);
    // `.selling .product`, `:hover` and `.enabled:active` inset glows.
    let glow = match (selling, hover, hover && pressed && enabled) {
        (false, _, true) => Some(0xff000000),
        (true, _, true) => Some(0xffff9999),
        (true, true, _) => Some(0xffff6666),
        (true, false, _) => Some(0xffcc0000),
        (false, true, _) => Some(0xffffeedd),
        (false, false, _) => None,
    };
    if let Some(color) = glow {
        paint::inset_shadow(screen, css, r, 16.0, brighten(color, k), &BlitOpts::default());
    }
    // `.icon { filter: drop-shadow(0 3px 2px #000) }`
    let (col, row) = product_icon(g, bid, locked);
    let (sx, sy) = (col as f64 * 64.0, row as f64 * 64.0);
    let icon = PxRect::new(r.x, r.y, 64.0, 64.0);
    if let Some(img) = sprites.load_image("buildings.png") {
        paint::drop_shadow(screen, css, &format!("bld:{col},{row}"), &icon, 3.0, 2.0, |u, v| paint::alpha_at(&img, sx + u, sy + v));
    }
    css::image(screen, sprites, css, "buildings.png", Some([sx, sy, 64.0, 64.0]), &icon, &opts);

    // `.content`: `left: 64px; top: 6px; padding: 4px`.
    let content = PxRect::new(r.x + 68.0, r.y + 10.0, STORE_W - 72.0, PRODUCT_H - 20.0);
    let white = brighten(0xffffffff, k);
    let title_h = if locked {
        let style = TextStyle::new(Font::new(Family::Merriweather, 28.0), white).shadows(SHADOW_SOFT);
        css::text_in(screen, css, &PxRect::new(content.x, content.y, content.w, 28.0), Align::Left, "???", &style);
        28.0
    } else {
        let name = display_name(g, bid);
        // `.productName` / `.longProductName { font-size: 17px; line-height: 90%; padding-right: 50px }`
        let (size, line_h, width) = if name.long { (17.0, 17.0 * 0.9, content.w - 50.0) } else { (28.0, 28.0, content.w) };
        let block_font = Font::new(Family::Merriweather, size).bold();
        let font = block_font.sized(size * name.scale);
        let style = TextStyle::new(font, white).shadows(SHADOW_SOFT).spacing(-1.0);
        let baseline = line_metrics(&block_font).baseline_in(line_h) - name.lift;
        let lines = wrap(&font, &name.text, width);
        for (i, line) in lines.iter().enumerate() {
            css::text(screen, css, content.x, content.y + i as f64 * line_h + baseline, line, &style);
        }
        lines.len() as f64 * line_h
    };

    // The price line: `.priceMult` then `.price` (padding-left 18px for the
    // `money.png` `:before`), 13px Tahoma on a 13px line.
    let body = Font::new(Family::Tahoma, 13.0).bold();
    let baseline = content.y + title_h + line_metrics(&body).baseline_in(13.0);
    let mut x = content.x;
    if g.buy_bulk > 1 {
        let style = TextStyle::new(body, brighten(0xffffffcc, k)).shadows(&CONTENT_SHADOWS);
        x += css::text(screen, css, x, baseline, &format!("x{} ", g.buy_bulk), &style);
    }
    let ascent = line_metrics(&body).ascent;
    css::image(screen, sprites, css, "money.png", None, &PxRect::new(x, baseline - ascent + 2.0, 16.0, 16.0), &opts);
    let price_color = if enabled { 0xff66ff66 } else { 0xffff6666 };
    let style = TextStyle::new(body, brighten(price_color, k)).shadows(&CONTENT_SHADOWS);
    css::text(screen, css, x + 18.0, baseline, &fmt(g, price.round(), 0), &style);

    // `.owned`: `right: 8px; bottom: 5px`, 40px at 20% opacity.
    if !locked && b.amount > 0 {
        let style = TextStyle::new(Font::new(Family::Merriweather, 40.0), 0xff000000)
            .shadows(&OWNED_SHADOW)
            .spacing(-2.5)
            .opacity(0.2);
        let owned = PxRect::new(r.x + 64.0, r.y + 13.0, STORE_W - 72.0, 40.0);
        css::text_in(screen, css, &owned, Align::Right, &b.amount.to_string(), &style);
    }

    // `.product { opacity: 0.6 }` unless unlocked and affordable: let 40%
    // of what lies behind show through.
    if locked || !enabled {
        css::clip(screen, css, r);
        paint::backdrop(screen, sprites, css, g, sec, 0.4);
        css::unclip(screen);
    }
}
