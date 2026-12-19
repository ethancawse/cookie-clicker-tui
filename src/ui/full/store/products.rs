//! `#products`: the `#storeBulk` bar and one 64px `.product` per building.

use std::cell::RefCell;

use cookie_engine::data::BUILDINGS;
use cookie_engine::loc::LocEntry;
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

    // Only the last CSS-space layout per product; screen owns the device
    // bitmaps. Prices, affordability, hover, and hits still update every frame.
    thread_local! {
        static TEXT: RefCell<[ProductText; BUILDINGS.len()]> = RefCell::new(std::array::from_fn(ProductText::new));
    }
    let multiplier = (g.buy_bulk > 1).then(|| format!("x{} ", g.buy_bulk));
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
        TEXT.with_borrow_mut(|text| {
            draw_product(screen, sprites, css, g, sec, &r, bid, price, locked, hover, state.mouse.down, multiplier.as_deref(), &mut text[bid]);
        });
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
        let translated = (val == -1).then(|| g.loc.t(label));
        // `padding: 9px 0` around a 14px line.
        css::text_in(screen, css, &r.inset(9.0, 0.0, 9.0, 0.0), Align::Center, translated.as_deref().unwrap_or(label), &pre_style(lit));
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

struct Title {
    source: Option<String>,
    english: bool,
    font: Font,
    line_h: f64,
    baseline: f64,
    lines: Vec<String>,
}

struct ProductText {
    name_key: String,
    title: Option<Title>,
    price: Option<(u64, bool, String)>,
    owned: Option<(u32, String, f64)>,
}

impl ProductText {
    fn new(bid: usize) -> Self {
        let name_key = format!("[Building name {}]{}", bid + 1, BUILDINGS[bid].name);
        Self { name_key, title: None, price: None, owned: None }
    }

    fn title(&mut self, g: &GameState, bid: usize) -> &Title {
        // Compare the actual translation behind `building_name`, not the
        // language id: switching saves can replace even the fallback table.
        // None distinguishes Business Day's fixed name from all translations.
        let source = (g.season != "fools").then(|| {
            match g.loc.strings.get(&self.name_key).or_else(|| g.loc.fallback.get(&self.name_key)) {
                Some(LocEntry::Single(s)) => s.as_str(),
                Some(LocEntry::Plural(v)) => v.first().map_or("", String::as_str),
                None => "",
            }
        });
        if !self.title.as_ref().is_some_and(|t| t.english == g.loc.is_en && t.source.as_deref() == source) {
            let name = display_name(g, bid);
            // `.longProductName`: 17px, 90% line height and 50px right padding.
            let width = STORE_W - 72.0;
            let (size, line_h, width) = if name.long { (17.0, 17.0 * 0.9, width - 50.0) } else { (28.0, 28.0, width) };
            let block_font = Font::new(Family::Merriweather, size).bold();
            let font = block_font.sized(size * name.scale);
            self.title = Some(Title {
                source: source.map(str::to_owned),
                english: g.loc.is_en,
                font,
                line_h,
                baseline: line_metrics(&block_font).baseline_in(line_h) - name.lift,
                lines: wrap(&font, &name.text, width),
            });
        }
        self.title.as_ref().unwrap()
    }

    fn price(&mut self, g: &GameState, price: f64) -> &str {
        let rounded = price.round();
        let key = (rounded.to_bits(), g.prefs.format);
        if !self.price.as_ref().is_some_and(|&(p, f, _)| (p, f) == key) {
            self.price = Some((key.0, key.1, fmt(g, rounded, 0)));
        }
        &self.price.as_ref().unwrap().2
    }

    fn owned(&mut self, amount: u32, style: &TextStyle) -> (&str, f64) {
        if !self.owned.as_ref().is_some_and(|&(n, _, _)| n == amount) {
            let text = amount.to_string();
            let width = css::text_width(style, &text);
            self.owned = Some((amount, text, width));
        }
        let (_, text, width) = self.owned.as_ref().unwrap();
        (text, *width)
    }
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
    hover: bool,
    pressed: bool,
    multiplier: Option<&str>,
    text: &mut ProductText,
) {
    let selling = g.buy_mode == -1;
    let b = &g.buildings[bid];
    let enabled = if g.buy_mode == 1 { g.cookies >= price } else { b.amount > 0 };
    // `.product:hover { filter: brightness(115%) }`
    let k = if hover && screen.css_filters { 1.15 } else { 1.0 };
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
    if screen.css_filters {
        if let Some(img) = sprites.load_image("buildings.png") {
            paint::drop_shadow(screen, css, &format!("bld:{col},{row}"), &icon, 3.0, 2.0, |u, v| paint::alpha_at(&img, sx + u, sy + v));
        }
    }
    css::image(screen, sprites, css, "buildings.png", Some([sx, sy, 64.0, 64.0]), &icon, &opts);

    // `.content`: `left: 64px; top: 6px; padding: 4px`.
    let content = PxRect::new(r.x + 68.0, r.y + 10.0, STORE_W - 72.0, PRODUCT_H - 20.0);
    let white = brighten(0xffffffff, k);
    let title_h = if locked {
        let style = TextStyle::new(Font::new(Family::Merriweather, 28.0), white).shadows(SHADOW_SOFT);
        css::text(screen, css, content.x, content.y + line_metrics(&style.font).baseline_in(28.0), "???", &style);
        28.0
    } else {
        let title = text.title(g, bid);
        let style = TextStyle::new(title.font, white).shadows(SHADOW_SOFT);
        for (i, line) in title.lines.iter().enumerate() {
            css::text(screen, css, content.x, content.y + i as f64 * title.line_h + title.baseline, line, &style);
        }
        title.lines.len() as f64 * title.line_h
    };

    // The price line: `.priceMult` then `.price` (padding-left 18px for the
    // `money.png` `:before`), 13px Tahoma on a 13px line.
    let body = Font::new(Family::Tahoma, 13.0).bold();
    let metrics = line_metrics(&body);
    let baseline = content.y + title_h + metrics.baseline_in(13.0);
    let mut x = content.x;
    if let Some(multiplier) = multiplier {
        let style = TextStyle::new(body, brighten(0xffffffcc, k)).shadows(&CONTENT_SHADOWS);
        x += css::text(screen, css, x, baseline, multiplier, &style);
    }
    let ascent = metrics.ascent;
    css::image(screen, sprites, css, "money.png", None, &PxRect::new(x, baseline - ascent + 2.0, 16.0, 16.0), &opts);
    let price_color = if enabled { 0xff66ff66 } else { 0xffff6666 };
    let style = TextStyle::new(body, brighten(price_color, k)).shadows(&CONTENT_SHADOWS);
    css::text(screen, css, x + 18.0, baseline, text.price(g, price), &style);

    // `.owned`: `right: 8px; bottom: 5px`, 40px at 20% opacity.
    if !locked && b.amount > 0 {
        let style = TextStyle::new(Font::new(Family::Merriweather, 40.0), 0xff000000)
            .shadows(&OWNED_SHADOW)
            .spacing(-2.5)
            .opacity(0.2);
        let owned = PxRect::new(r.x + 64.0, r.y + 13.0, STORE_W - 72.0, 40.0);
        let (label, width) = text.owned(b.amount, &style);
        let baseline = owned.y + line_metrics(&style.font).baseline_in(owned.h);
        css::text(screen, css, owned.right() - width, baseline, label, &style);
    }

    // `.product { opacity: 0.6 }` unless unlocked and affordable: let 40%
    // of what lies behind show through.
    if locked || !enabled {
        css::clip(screen, css, r);
        paint::backdrop(screen, sprites, css, g, sec, 0.4);
        css::unclip(screen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_text_tracks_replaced_translations_season_and_number_style() {
        let mut g = GameState::new();
        g.season.clear();
        let mut text = ProductText::new(0);
        let key = text.name_key.clone();
        g.loc.fallback.insert(key.clone(), LocEntry::Single("Fallback".into()));
        assert_eq!(text.title(&g, 0).lines, ["Fallback"]);
        g.loc.strings.insert(key.clone(), LocEntry::Single("Replacement".into()));
        assert_eq!(text.title(&g, 0).lines, ["Replacement"]);
        g.season = "fools".into();
        assert_eq!(text.title(&g, 0).lines.join(" "), BUILDINGS[0].fool_name);
        g.season.clear();
        g.loc.strings.remove(&key);
        assert_eq!(text.title(&g, 0).lines, ["Fallback"]);

        g.prefs.format = false;
        let short = text.price(&g, 1_000_000.0).to_owned();
        g.prefs.format = true;
        assert_ne!(text.price(&g, 1_000_000.0), short);
        assert_eq!(text.price(&g, 123.6), "124");
    }
}
