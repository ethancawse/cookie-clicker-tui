//! Stock Market (`minigameMarket.js`): `#bankHeader` (profits line, office,
//! brokers, loans), the `.bankGood` cards and `#bankGraphBox` with the price
//! graph canvas.

use cookie_engine::data::{MARKET_GOODS, MARKET_OFFICES};
use cookie_engine::GameState;

use crate::tui::font::RgbaBitmap;
use crate::tui::screen::{BlitOpts, HitAction, ScreenBuffer, TooltipSource};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{self, flow, Align, Css, Family, Font, PxRect, Run, Shadow, TextStyle};
use crate::ui::helpers::{fmt, fmt_time};
use crate::ui::state::UiState;

use super::{argb, box_shadows, center_start, icon, per_line, round_rect, BoxShadow, Ctx};

const PAD: f64 = 4.0;
const GOOD_W: f64 = 156.0;
const GOOD_H: f64 = 80.0;
const GRAPH_H: f64 = 300.0;
const SMALL: Font = Font::new(Family::Tahoma, 10.0);
const SMALL_BOLD: Font = Font::new(Family::Tahoma, 10.0).bold();
const SYMBOL_SHADOW: &[Shadow] = &[Shadow::new(0.0, 1.0, 0.0, 0xff000000)];
/// Unit conversion for layout-only `flow` measurements.
const MEASURE: Css = Css { zoom: 1.0, cw: 10.0, ch: 20.0, vw: 0.0, vh: 0.0 };
const UP: u32 = 0xff73f21e;
const DOWN: u32 = 0xfff21e3c;

/// `M.colBases`: bg, line1, line2, low, high, highlight.
const COLS: [[u32; 6]; 2] = [
    [0xffffff, 0xeeeeee, 0xcccccc, 0xce2549, 0x79c600, 0x000000],
    [0x1f2836, 0x273545, 0x384b61, 0x3153a3, 0xc4971a, 0xa6abad],
];

fn en(g: &GameState) -> bool {
    g.loc.lang_id == "EN"
}

#[derive(Clone, Copy, PartialEq)]
enum Btn {
    Buy,
    Sell,
}

/// `.bankButton` width: text plus `padding:2px 6px` and a 1px border.
fn btn_w(text: &str, min: f64) -> f64 {
    css::text_width(&TextStyle::new(SMALL_BOLD, 0), text).max(min) + 14.0
}

enum AtomKind {
    Icon([u16; 2]),
    Symbol(String),
    Button { text: String, kind: Btn, off: bool, id: String, action: Option<HitAction>, tip: TooltipSource },
}

struct Atom {
    w: f64,
    kind: AtomKind,
}

/// One inline-block group of `#bankHeader`'s second line.
struct Group {
    id: &'static str,
    tip: Option<TooltipSource>,
    atoms: Vec<Atom>,
}

/// Drawable piece of the header with its box.
struct Piece<'a> {
    rect: PxRect,
    atom: &'a Atom,
}

struct Header {
    groups: Vec<Group>,
    profits: Vec<Run<'static>>,
    profits_h: f64,
    h: f64,
}

fn profits_runs(g: &GameState) -> Vec<Run<'static>> {
    let m = &g.market;
    let base = TextStyle::new(SMALL, argb(0.5, 0xffffff));
    let mut balance = format!("{}${}", if m.profit < 0.0 { "-" } else { "" }, fmt(g, m.profit.abs(), 2));
    let bal_style = if m.profit > 0.0 {
        balance.push('▲');
        TextStyle::new(SMALL, UP)
    } else if m.profit < 0.0 {
        balance.push('▼');
        TextStyle::new(SMALL, DOWN)
    } else {
        base
    };
    let full = g.loc.fmt("Profits: %1. All prices are in $econds of your highest raw cookies per second.", &["\u{1}"]);
    let (before, after) = full.split_once('\u{1}').unwrap_or((full.as_str(), ""));
    let mut runs = vec![Run::new(before, base), Run::new(balance, bal_style)];
    match after.split_once("$econds") {
        Some((a, b)) if en(g) => {
            runs.push(Run::new(a, base));
            runs.push(Run::new("$", TextStyle::new(SMALL, 0xffffffff)));
            runs.push(Run::new(format!("econds{b}"), base));
        }
        _ => runs.push(Run::new(after, base)),
    }
    let frames = g.fps * m.seconds_per_tick - m.tick_t + 30.0;
    runs.push(Run::new(format!(" {}", g.loc.fmt("Next tick in %1.", &[&fmt_time(g, frames)])), base));
    runs
}

fn groups(g: &GameState) -> Vec<Group> {
    let m = &g.market;
    let mut out = Vec::with_capacity(3);
    let level = m.office_level.min(MARKET_OFFICES.len() - 1);
    let office = &MARKET_OFFICES[level];
    let mut atoms = vec![
        Atom { w: 16.0, kind: AtomKind::Icon(office.icon) },
        Atom { w: 136.0, kind: AtomKind::Symbol(office.name.to_string()) },
    ];
    if office.cost_cursors > 0 {
        let text = if en(g) {
            format!("Upgrade ({} cursors)", office.cost_cursors)
        } else {
            g.loc.fmt("Upgrade for %1", &[&format!("{} {}", office.cost_cursors, g.loc.t("cursors"))])
        };
        let cursors = &g.buildings[0];
        let off = !(cursors.amount >= office.cost_cursors && cursors.level >= office.cost_cursor_lvl);
        atoms.push(Atom {
            w: btn_w(&text, 0.0) + 1.0,
            kind: AtomKind::Button {
                text,
                kind: Btn::Buy,
                off,
                id: "bankOfficeBtn".into(),
                action: Some(HitAction::MarketUpgradeOffice),
                tip: TooltipSource::MarketOffice,
            },
        });
    }
    out.push(Group { id: "bankOffice", tip: Some(TooltipSource::MarketOffice), atoms });

    let max_brokers = g.market_get_max_brokers();
    let brokers = if en(g) {
        match m.brokers {
            0 => "no brokers".to_string(),
            1 => "1 broker".to_string(),
            n => format!("{n} brokers"),
        }
    } else {
        format!("{} {}", g.loc.t("Brokers:"), m.brokers)
    };
    let hire = g.loc.t("Hire");
    let off = !(m.brokers < max_brokers && g.cookies >= g.market_get_broker_price());
    out.push(Group {
        id: "bankBrokers",
        tip: Some(TooltipSource::MarketBrokers),
        atoms: vec![
            Atom { w: 16.0, kind: AtomKind::Icon([1, 33]) },
            Atom { w: 104.0, kind: AtomKind::Symbol(brokers) },
            Atom {
                w: btn_w(&hire, 0.0) + 1.0,
                kind: AtomKind::Button {
                    text: hire,
                    kind: Btn::Buy,
                    off,
                    id: "bankBrokerBtn".into(),
                    action: (m.brokers < max_brokers).then_some(HitAction::MarketBuyBroker),
                    tip: TooltipSource::MarketBrokers,
                },
            },
        ],
    });

    let mut loans = Vec::new();
    for (id, min_level) in [(1u8, 2usize), (2, 4), (3, 5)] {
        if m.office_level < min_level {
            continue;
        }
        let text = if en(g) {
            ["1st loan", "2nd loan", "3rd loan"][id as usize - 1].to_string()
        } else {
            g.loc.fmt("Loan #%1", &[&id.to_string()])
        };
        let busy = g.has_buff(&format!("Loan {id}")).is_some() || g.has_buff(&format!("Loan {id} (interest)")).is_some();
        loans.push(Atom {
            w: btn_w(&text, 0.0) + 1.0,
            kind: AtomKind::Button {
                text,
                kind: Btn::Sell,
                off: busy,
                id: format!("bankLoanBtn-{id}"),
                action: (!busy).then_some(HitAction::MarketTakeLoan(id)),
                tip: TooltipSource::MarketLoan(id),
            },
        });
    }
    out.push(Group { id: "", tip: None, atoms: loans });
    out
}

/// Greedy line breaking of widths inside `avail`: `(start, end, width)`.
fn lines(widths: impl Iterator<Item = f64>, avail: f64) -> Vec<(usize, usize, f64)> {
    let mut out = Vec::new();
    let (mut start, mut cur) = (0, 0.0);
    let mut n = 0;
    for (i, w) in widths.enumerate() {
        if i > start && cur + w > avail + 0.01 {
            out.push((start, i, cur));
            start = i;
            cur = 0.0;
        }
        cur += w;
        n = i + 1;
    }
    if n > start {
        out.push((start, n, cur));
    }
    out
}

/// Inner line height: the half-scale icon needs 20px, buttons 17px.
fn inner_line_h(atoms: &[Atom]) -> f64 {
    if atoms.iter().any(|a| matches!(a.kind, AtomKind::Icon(_))) {
        20.0
    } else if atoms.is_empty() {
        0.0
    } else {
        17.0
    }
}

/// Lay out the header's second line; returns its height and, when `out` is
/// given, the positioned pieces plus each group's box.
fn layout_groups<'a>(
    groups: &'a [Group],
    x0: f64,
    y0: f64,
    cw: f64,
    mut out: Option<(&mut Vec<Piece<'a>>, &mut Vec<(usize, PxRect)>)>,
) -> f64 {
    let gw: Vec<f64> = groups.iter().map(|gr| (8.0 + gr.atoms.iter().map(|a| a.w).sum::<f64>()).min(cw)).collect();
    let mut y = y0;
    for (a, b, line_w) in lines(gw.iter().copied(), cw) {
        let mut x = center_start(x0, cw, line_w);
        let mut line_h: f64 = 0.0;
        for (gi, group) in groups.iter().enumerate().take(b).skip(a) {
            let inner = gw[gi] - 8.0;
            let mut gy = y;
            for (ia, ib, iw) in lines(group.atoms.iter().map(|at| at.w), inner) {
                let atoms = &group.atoms[ia..ib];
                let lh = inner_line_h(atoms);
                if let Some((pieces, _)) = out.as_mut() {
                    let with_icon = lh == 20.0;
                    let mut ax = center_start(x + 4.0, inner, iw);
                    for atom in atoms {
                        let rect = match &atom.kind {
                            AtomKind::Icon(_) => PxRect::new(ax - 2.0, gy - 4.0, 24.0, 24.0),
                            AtomKind::Symbol(_) => PxRect::new(ax, gy + 2.55, atom.w, 14.0),
                            AtomKind::Button { .. } => {
                                PxRect::new(ax, gy + if with_icon { 1.55 } else { 0.0 }, atom.w - 1.0, 16.0)
                            }
                        };
                        pieces.push(Piece { rect, atom });
                        ax += atom.w;
                    }
                }
                gy += lh;
            }
            let gh = gy - y;
            if let Some((_, boxes)) = out.as_mut() {
                boxes.push((gi, PxRect::new(x, y, gw[gi], gh)));
            }
            line_h = line_h.max(if gh > 0.0 { gh } else { 13.0 });
            x += gw[gi];
        }
        y += line_h;
    }
    y - y0
}

fn header(g: &GameState, x0: f64, cw: f64) -> Header {
    let profits = profits_runs(g);
    let profits_h = flow(None, &MEASURE, x0 + 4.0, 0.0, (cw - 8.0).max(0.0), Some(10.0), Align::Center, &profits) + 2.0;
    let groups = groups(g);
    let h = profits_h + layout_groups(&groups, x0, 0.0, cw, None);
    Header { groups, profits, profits_h, h }
}

fn active_goods(g: &GameState) -> impl Iterator<Item = usize> + '_ {
    g.market.goods.iter().filter(|gd| gd.active).map(|gd| gd.id)
}

pub fn height(g: &GameState, w: f64) -> f64 {
    let cw = (w - 2.0 * PAD).max(0.0);
    let n = active_goods(g).count();
    let rows = n.div_ceil(per_line(GOOD_W + 4.0, cw));
    2.0 * PAD + header(g, PAD, cw).h + rows as f64 * (GOOD_H + 4.0) + GRAPH_H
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
    super::backdrop(screen, sprites, &css, &r, "BGmarket.jpg");
    let x0 = r.x + PAD;
    let y0 = r.y + PAD;
    let cw = (r.w - 2.0 * PAD).max(0.0);
    let hd = header(g, x0, cw);

    // Profits line.
    flow(Some(screen), &css, x0 + 4.0, y0 + 1.0, (cw - 8.0).max(0.0), Some(10.0), Align::Center, &hd.profits);

    // Office, brokers and loans.
    let mut pieces = Vec::new();
    let mut boxes = Vec::new();
    layout_groups(&hd.groups, x0, y0 + hd.profits_h, cw, Some((&mut pieces, &mut boxes)));
    for (gi, rect) in &boxes {
        let group = &hd.groups[*gi];
        if let Some(tip) = &group.tip {
            let mut hit = cx.region(group.id, rect, 20);
            hit.tooltip = Some(tip.clone());
            cx.add(screen, hit, rect);
        }
    }
    for p in &pieces {
        match &p.atom.kind {
            AtomKind::Icon(ic) => icon(screen, sprites, &css, *ic, &p.rect, true, &BlitOpts::default()),
            AtomKind::Symbol(text) => symbol(screen, &css, &p.rect, text, 0xffffffff),
            AtomKind::Button { text, kind, off, id, action, tip } => {
                button(screen, &css, state, &p.rect, text, *kind, *off);
                let mut hit = cx.region(id.clone(), &p.rect, 21);
                hit.on_click = action.clone();
                hit.tooltip = Some(tip.clone());
                cx.add(screen, hit, &p.rect);
            }
        }
    }

    // `.bankGood` cards.
    let goods: Vec<usize> = active_goods(g).collect();
    let per = per_line(GOOD_W + 4.0, cw);
    let goods_y = y0 + hd.h;
    let mut hovered = None;
    for (i, &gid) in goods.iter().enumerate() {
        let (line, col) = (i / per, i % per);
        let in_line = (goods.len() - line * per).min(per);
        let x = center_start(x0, cw, in_line as f64 * (GOOD_W + 4.0)) + col as f64 * (GOOD_W + 4.0) + 2.0;
        let gr = PxRect::new(x, goods_y + line as f64 * (GOOD_H + 4.0) + 2.0, GOOD_W, GOOD_H);
        if css.hover(state, &gr) {
            hovered = Some(gid);
        }
        if cx.visible(&gr.inset(-4.0, 0.0, 0.0, -4.0)) {
            good(screen, state, g, sprites, cx, gid, &gr);
        }
    }

    // `#bankGraphBox`.
    let gb = PxRect::new(x0, goods_y + goods.len().div_ceil(per) as f64 * (GOOD_H + 4.0), cw, GRAPH_H);
    if cx.visible(&gb) {
        graph(screen, state, g, sprites, cx, &gb, (r.w - 22.0).max(1.0), hovered);
    }
}

/// `.bankSymbol` box (`background:#333`) with centered bold text.
fn symbol(screen: &mut ScreenBuffer, css: &Css, r: &PxRect, text: &str, color: u32) {
    css::fill(screen, css, r, 0xff333333);
    let st = TextStyle::new(SMALL_BOLD, color).shadows(SYMBOL_SHADOW);
    css::text_in(screen, css, &PxRect::new(r.x, r.y + 2.0, r.w, 10.0), Align::Center, text, &st);
}

/// `.bankButton` (`.bankButtonBuy` / `.bankButtonSell` / `.bankButtonOff`).
fn button(screen: &mut ScreenBuffer, css: &Css, state: &UiState, r: &PxRect, text: &str, kind: Btn, off: bool) {
    let hover = css.hover(state, r);
    let (light, dark): (u32, u32) = match (off, kind) {
        (true, _) => (0x999999, 0x666666),
        (false, Btn::Buy) => (0xa358ff, 0x3a52bc),
        (false, Btn::Sell) => (0x94cd50, 0x1b7a2f),
    };
    let opacity: f64 = if off {
        0.6
    } else if hover {
        1.0
    } else {
        0.8
    };
    let color = if hover && state.mouse.down { 0xffffff } else { light };
    let b = css.zoom.round().max(1.0) as usize;
    let key = format!("mgBankBtn:{light:06x}:{dark:06x}:{opacity}");
    let (l, d) = (light.to_be_bytes(), dark.to_be_bytes());
    let a = (opacity * 255.0).round() as u8;
    css::paint(screen, css, r, &key, &BlitOpts::default(), move |x, y, w, h| {
        if x < b || y < b {
            [l[1], l[2], l[3], a]
        } else if x + b >= w || y + b >= h {
            [d[1], d[2], d[3], a]
        } else {
            [0; 4]
        }
    });
    let st = TextStyle::new(SMALL_BOLD, 0xff000000 | color).opacity(opacity);
    css::text_in(screen, css, &PxRect::new(r.x, r.y + 3.0, r.w, 10.0), Align::Center, text, &st);
}

/// `linear-gradient(to right,transparent,#333,#333,transparent)` row.
fn gradient_row(screen: &mut ScreenBuffer, css: &Css, r: &PxRect) {
    css::paint(screen, css, r, "mgBankGrad", &BlitOpts::default(), |x, _, w, _| {
        let t = (x as f64 + 0.5) / w as f64;
        let a = if t < 1.0 / 3.0 {
            t * 3.0
        } else if t > 2.0 / 3.0 {
            (1.0 - t) * 3.0
        } else {
            1.0
        };
        [0x33, 0x33, 0x33, (a * 255.0).round() as u8]
    });
}

/// `M.goodDelta` as `draw` prints it: `-17.74%`, `3.10%`, `2.00%`.
fn delta_text(v: f64) -> String {
    let s = format!("{v}");
    let pad = if v == v.floor() {
        ".00"
    } else if (v * 10.0) == (v * 10.0).floor() {
        "0"
    } else {
        ""
    };
    format!("{s}{pad}%")
}

fn good(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    cx: &mut Ctx,
    gid: usize,
    r: &PxRect,
) {
    let css = cx.css;
    let gd = &g.market.goods[gid];
    let def = &MARKET_GOODS[gid];
    // `.bankHidden{opacity:0.75;background:transparent;box-shadow:none}`.
    let op = if gd.hidden { 0.75 } else { 1.0 };
    if !gd.hidden {
        box_shadows(screen, &css, r, &[BoxShadow::new(0.0, 0.0, 0.0, 1.0, 0x1affffff)], 1.0);
        css::fill(screen, &css, r, 0xe6000000);
        box_shadows(screen, &css, r, &[BoxShadow::inset(2.0, 2.0, 4.0, 0.0, 0x80000000)], 1.0);
    }
    let dim = argb(0.7 * op, 0xffffff);
    let base = TextStyle::new(SMALL_BOLD, dim).shadows(SYMBOL_SHADOW);

    // Symbol and change.
    let sym = PxRect::new(r.x, r.y + 1.0, r.w, 14.0);
    css::fill(screen, &css, &sym, argb(op, 0x333333));
    let delta = g.market_good_delta(gid, 0);
    let change = format!("{}{}", delta_text(delta), if delta >= 0.0 { '▲' } else { '▼' });
    let change_color = if delta >= 0.0 { UP } else { DOWN };
    let runs = [
        Run::new(format!("{} ", def.symbol), base),
        Run::new(change, TextStyle::new(SMALL, change_color).shadows(SYMBOL_SHADOW).opacity(op)),
    ];
    flow(Some(screen), &css, sym.x, sym.y + 2.0, sym.w, Some(10.0), Align::Center, &runs);

    // Value and stock rows.
    let val_row = PxRect::new(r.x, r.y + 16.0, r.w, 14.0);
    let stock_row = PxRect::new(r.x, r.y + 31.0, r.w, 14.0);
    gradient_row(screen, &css, &val_row);
    gradient_row(screen, &css, &stock_row);
    let white = TextStyle::new(SMALL_BOLD, argb(op, 0xffffff)).shadows(SYMBOL_SHADOW);
    let runs = [
        Run::new(format!("{} ", g.loc.t("value:")), base),
        Run::new(format!("${}", fmt(g, gd.val, 2)), white),
    ];
    flow(Some(screen), &css, val_row.x, val_row.y + 2.0, val_row.w, Some(10.0), Align::Center, &runs);
    let max_stock = g.market_get_good_max_stock(gid);
    let stock_style = if gd.stock > 0 { TextStyle::new(SMALL_BOLD, argb(op, 0x33ff00)).shadows(SYMBOL_SHADOW) } else { base };
    let runs = [
        Run::new(format!("{} ", g.loc.t("stock:")), stock_style),
        Run::new(format!("{}/{}", fmt(g, gd.stock as f64, 0), fmt(g, max_stock as f64, 0)), stock_style),
    ];
    flow(Some(screen), &css, stock_row.x, stock_row.y + 2.0, stock_row.w, Some(10.0), Align::Center, &runs);

    // Half-size icon over the top-left corner, above the rows.
    let ic = PxRect::new(r.x - 4.0, r.y - 4.0, 24.0, 24.0);
    icon(screen, sprites, &css, def.icon, &ic, true, &BlitOpts { alpha_scale: op, ..Default::default() });

    let info = PxRect::new(r.x, r.y + 1.0, r.w, 44.0);
    let mut ihit = cx.region(format!("mktGoodInfo-{gid}"), &info, 21);
    ihit.on_click = Some(HitAction::MarketSelectGood(gid));
    ihit.tooltip = Some(TooltipSource::MarketGood(gid));
    cx.add(screen, ihit, &info);

    // `.bankViewHide`: the eye toggle.
    let eye = PxRect::new(r.x + 138.0, r.y + 1.0, 14.0, 14.0);
    let eye_file = if gd.hidden { "tinyEyeOff.png" } else { "tinyEyeOn.png" };
    let eye_op = if css.hover(state, &eye) { 1.0 } else { 0.8 };
    css::image(screen, sprites, &css, eye_file, None, &eye, &BlitOpts { alpha_scale: eye_op * op, ..Default::default() });
    let mut hhit = cx.region(format!("mktHide-{gid}"), &eye, 22);
    hhit.on_click = Some(HitAction::MarketToggleHide(gid));
    hhit.tooltip = Some(TooltipSource::Static(format!(
        "<div class=\"name\">{} {}</div><div class=\"line\"></div>Click to {} this stock.<br><small>Shift+Click to solo/toggle all other stocks.</small>",
        if gd.hidden { "Show" } else { "Hide" },
        def.symbol,
        if gd.hidden { "expand" } else { "collapse" }
    )));
    cx.add(screen, hhit, &eye);

    // Buy and sell rows.
    let labels = [g.loc.t("Buy"), g.loc.t("Sell")];
    let cap = |s: String| {
        let mut c = s.chars();
        c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
    };
    let max_txt = cap(g.loc.t("max"));
    let all_txt = cap(g.loc.t("all"));
    let qty = [("1", 1), ("10", 10), ("100", 100)];
    for (row, kind) in [Btn::Buy, Btn::Sell].into_iter().enumerate() {
        let y = r.y + 46.0 + row as f64 * 17.0;
        let sign = if kind == Btn::Buy { 1 } else { -1 };
        let mut items: Vec<(String, i32, f64)> = qty.iter().map(|&(t, n)| (t.to_string(), n * sign, btn_w(t, 0.0))).collect();
        let last = if kind == Btn::Buy { max_txt.clone() } else { all_txt.clone() };
        let lw = btn_w(&last, 28.0);
        items.push((last, 10000 * sign, lw));
        let total = 26.0 + items.iter().map(|it| it.2 + 1.0).sum::<f64>();
        let mut x = r.x + ((r.w - total) / 2.0).max(0.0);
        let label = PxRect::new(x, y, 26.0, 16.0);
        css::fill(screen, &css, &label, argb(op, 0x333333));
        css::text_in(screen, &css, &PxRect::new(label.x, y + 3.0, 26.0, 10.0), Align::Center, &labels[row], &base);
        x += 26.0;
        for (text, n, w) in items {
            let br = PxRect::new(x, y, w, 16.0);
            button(screen, &css, state, &br, &text, kind, false);
            let is_buy = n > 0;
            let lock = (is_buy && gd.last == 2) || (!is_buy && gd.last == 1);
            let disabled = lock || if is_buy { gd.stock >= max_stock } else { gd.stock == 0 };
            let mut hit = cx.region(format!("mktAct-{gid}-{n}"), &br, 22);
            if !disabled {
                hit.on_click = Some(HitAction::MarketTrade(gid, n));
            }
            hit.tooltip = Some(TooltipSource::MarketTrade(gid, n));
            cx.add(screen, hit, &br);
            x += w + 1.0;
        }
    }
}

/// Canvas line: antialiased `lineWidth` stroke with butt caps.
fn stroke(buf: &mut [u8], w: usize, h: usize, (x0, y0, x1, y1): (f64, f64, f64, f64), width: f64, rgb: u32) {
    let hw = width / 2.0;
    let (dx, dy) = (x1 - x0, y1 - y0);
    let len = dx.hypot(dy).max(1e-9);
    let (ux, uy) = (dx / len, dy / len);
    let minx = (x0.min(x1) - hw - 1.0).floor().max(0.0) as usize;
    let maxx = ((x0.max(x1) + hw + 1.0).ceil() as usize).min(w);
    let miny = (y0.min(y1) - hw - 1.0).floor().max(0.0) as usize;
    let maxy = ((y0.max(y1) + hw + 1.0).ceil() as usize).min(h);
    let c = [(rgb >> 16) as u8 as f64, (rgb >> 8) as u8 as f64, rgb as u8 as f64];
    for py in miny..maxy {
        for px in minx..maxx {
            let (qx, qy) = (px as f64 + 0.5 - x0, py as f64 + 0.5 - y0);
            let along = qx * ux + qy * uy;
            let across = (qx * uy - qy * ux).abs();
            let cov = (hw + 0.5 - across).clamp(0.0, 1.0) * (along + 0.5).clamp(0.0, 1.0) * (len - along + 0.5).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let i = (py * w + px) * 4;
            for k in 0..3 {
                buf[i + k] = (buf[i + k] as f64 * (1.0 - cov) + c[k] * cov).round() as u8;
            }
        }
    }
}

fn fill_rect(buf: &mut [u8], w: usize, h: usize, x: f64, y: f64, rw: f64, rh: f64, rgb: u32) {
    let x0 = x.round().max(0.0) as usize;
    let y0 = y.round().max(0.0) as usize;
    let x1 = ((x + rw).round().max(0.0) as usize).min(w);
    let y1 = ((y + rh).round().max(0.0) as usize).min(h);
    let c = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255];
    for py in y0..y1 {
        for px in x0..x1 {
            buf[(py * w + px) * 4..(py * w + px) * 4 + 4].copy_from_slice(&c);
        }
    }
}

/// `M.checkGraphScale` target: pixels per value unit.
fn graph_scale(g: &GameState) -> f64 {
    let max = g
        .market
        .goods
        .iter()
        .filter(|gd| gd.active && !gd.hidden)
        .flat_map(|gd| gd.vals.iter().copied())
        .fold(0.0f64, f64::max);
    (GRAPH_H / (max.max(10.0) + 10.0)).max(1.0)
}

/// `M.drawGraph(true)` into a `width`x300 canvas.
fn draw_graph(g: &GameState, width: usize, hover: Option<usize>) -> RgbaBitmap {
    let m = &g.market;
    let h = GRAPH_H as usize;
    let cols = COLS[(m.graph_cols as usize).min(1)];
    let mut buf = vec![0u8; width * h * 4];
    fill_rect(&mut buf, width, h, 0.0, 0.0, width as f64, GRAPH_H, cols[0]);
    let scale = graph_scale(g);
    let wf = width as f64;
    let span = (wf / 65.0).ceil().max(4.0);
    let rows = (wf / span).ceil() as i64;
    let mut i = 0.0;
    while i < GRAPH_H / scale {
        let c = if i as i64 % 10 != 0 { cols[1] } else { cols[2] };
        fill_rect(&mut buf, width, h, wf - span * rows as f64, GRAPH_H - (i * scale).floor(), span * rows as f64, 1.0, c);
        i += 2.0;
    }
    let ticks = m.ticks as i64;
    for ir in 0..rows {
        if (ir - ticks) % 10 != 0 {
            continue;
        }
        let c = if (ir - ticks) % 60 != 0 { cols[1] } else { cols[2] };
        fill_rect(&mut buf, width, h, wf - span * ir as f64 - 1.0, 0.0, 1.0, GRAPH_H, c);
    }
    let order = (0..m.goods.len()).filter(|&id| Some(id) != hover).chain(hover);
    for id in order {
        let gd = &m.goods[id];
        if gd.hidden || !gd.active {
            continue;
        }
        let hl = hover == Some(id);
        for ir in 0..rows as usize {
            if gd.vals.len() < 2 + ir {
                break;
            }
            let (v0, v1) = (gd.vals[ir], gd.vals[ir + 1]);
            let up = g.market_good_delta(id, ir) > 0.0;
            let c = if up { cols[4] } else { cols[3] };
            let xr = wf - span * ir as f64;
            if m.graph_lines == 0 {
                let min = v0.max(v1);
                let max = (v0 - v1).abs();
                let t = (m.ticks as f64) - ir as f64;
                let min2 = ((t * 11.0 + id as f64 * 137.0).sin()).abs() * max * 2.0;
                let max2 = min2 + ((t * 13.0 + id as f64 * 139.0).sin()).abs() * max * 2.0;
                let top = (GRAPH_H - min * scale).floor();
                let bh = (max * scale).ceil().max(3.0);
                if hl {
                    fill_rect(&mut buf, width, h, xr - span - 1.0, top - 1.0, span + 1.0, bh + 2.0, cols[5]);
                }
                fill_rect(&mut buf, width, h, xr - span, top, span - 1.0, bh, c);
                let wick = (GRAPH_H - (min + min2) * scale).floor();
                fill_rect(&mut buf, width, h, xr - span / 2.0 - 1.0, wick, 1.0, ((max + max2) * scale).ceil().max(3.0), c);
            } else {
                let seg = (
                    xr - span - 1.0,
                    (GRAPH_H - v1 * scale).floor() + 0.5,
                    xr - 1.0,
                    (GRAPH_H - v0 * scale).floor() + 0.5,
                );
                if hl {
                    stroke(&mut buf, width, h, seg, 4.0, cols[5]);
                }
                stroke(&mut buf, width, h, seg, 2.0, c);
            }
        }
    }
    RgbaBitmap { width, height: h, data: buf }
}

#[allow(clippy::too_many_arguments)]
fn graph(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    cx: &mut Ctx,
    gb: &PxRect,
    canvas_w: f64,
    hover: Option<usize>,
) {
    let css = cx.css;
    let m = &g.market;
    let cols = COLS[(m.graph_cols as usize).min(1)];
    // `M.graph` mousemove: the line under the mouse is highlighted with a tooltip.
    let on_line = css
        .mouse(state)
        .filter(|&(mx, my)| mx >= gb.x && mx < gb.x + canvas_w.floor() && my >= gb.y && my < gb.bottom())
        .and_then(|(mx, my)| line_at(g, mx - gb.x, my - gb.y, canvas_w.floor()));
    let hover = on_line.map(|(id, _)| id).or(hover);
    css::clip(screen, &css, gb);
    css::fill(screen, &css, gb, 0xff000000 | cols[0]);
    let canvas = PxRect::new(gb.x, gb.y, canvas_w.floor(), GRAPH_H);
    let (x0, y0, x1, y1) = css.dev_rect(&canvas);
    let (dw, dh) = ((x1 - x0).max(1) as usize, (y1 - y0).max(1) as usize);
    let hv = hover.map_or(-1, |h| h as i64);
    let key = format!("mgBankGraph:{}:{}:{}:{hv}:{}:{}x{dw}x{dh}", m.ticks, m.graph_lines, m.graph_cols, graph_key(g), canvas.w);
    let cw = canvas.w as usize;
    if let Some(bmp) = screen.cached_surface(&key, || Some(super::to_device(draw_graph(g, cw, hover), dw, dh))) {
        screen.blit_device(&key, &bmp, x0, y0, &BlitOpts::default());
    }

    // "DOUGH JONES INDEX" watermark.
    let st = TextStyle::new(Font::new(Family::Arial, 13.0).bold(), 0xff000000 | cols[5]).spacing(2.0).opacity(0.15);
    css::text_in(screen, &css, &PxRect::new(gb.x + 6.0, gb.bottom() - 19.0, gb.w, 13.0), Align::Left, "DOUGH JONES INDEX", &st);

    // `.bankGraphIcon`: each shown good's icon at its current value.
    let scale = graph_scale(g);
    for gd in m.goods.iter().filter(|gd| gd.active && !gd.hidden) {
        let ty = (GRAPH_H - gd.vals.first().copied().unwrap_or(gd.val) * scale).floor();
        let ic = PxRect::new(gb.right() - 24.0, gb.y + ty - 12.0, 24.0, 24.0);
        icon(screen, sprites, &css, MARKET_GOODS[gd.id].icon, &ic, true, &BlitOpts::default());
    }

    // `#bankGraphLines` / `#bankGraphCols`.
    let st = TextStyle::new(SMALL_BOLD, 0).shadows(SYMBOL_SHADOW);
    let labels = [g.loc.t("Line style"), g.loc.t("Color mode")];
    let bw = labels.iter().map(|l| css::text_width(&st, l)).fold(0.0, f64::max) + 4.0;
    let actions = [
        ("marketChartModeBtn", HitAction::MarketChartMode, "<div class=\"name\">Chart Display Mode</div><div class=\"line\"></div>Switch between Bars and Line price history chart."),
        ("marketGraphColsBtn", HitAction::MarketGraphCols, "<div class=\"name\">Color mode</div><div class=\"line\"></div>Toggle light / dark Stock Market chart background."),
    ];
    for (i, (label, (id, action, tip))) in labels.iter().zip(actions).enumerate() {
        let br = PxRect::new(gb.x + 2.0, gb.y + 2.0 + i as f64 * 14.0, bw, 14.0);
        let hover = css.hover(state, &br);
        let opacity = if hover && state.mouse.down { 0.5 } else { 1.0 };
        round_rect(screen, &css, &br, 4.0, argb(0.5 * opacity, 0));
        let color = if hover { 0xffffffff } else { argb(0.9, 0xffffff) };
        let tst = TextStyle::new(SMALL_BOLD, color).shadows(SYMBOL_SHADOW).opacity(opacity);
        let line = PxRect::new(br.x, br.y + 2.0, br.w, 10.0);
        let tw = css::text_in(screen, &css, &line, Align::Center, label, &tst);
        // `text-decoration:underline`.
        let base = line.y + css::line_metrics(&SMALL_BOLD).baseline_in(10.0);
        let ul = PxRect::new(line.x + (line.w - tw) / 2.0, base + 1.0, tw, 1.0);
        css::fill(screen, &css, &ul.offset(0.0, 1.0), argb(opacity, 0));
        css::fill(screen, &css, &ul, argb(opacity * ((color >> 24) as f64 / 255.0), 0xffffff));
        let mut hit = cx.region(id, &br, 20);
        hit.on_click = Some(action);
        hit.tooltip = Some(TooltipSource::Static(tip.to_string()));
        cx.add(screen, hit, &br);
    }
    if let Some((id, ir)) = on_line {
        let gd = &m.goods[id];
        let span = (canvas_w.floor() / 65.0).ceil().max(4.0);
        let seg = PxRect::new(gb.x + canvas_w.floor() - span * (ir as f64 + 1.0) - 2.0, gb.y, span + 4.0, GRAPH_H);
        let mut hit = cx.region(format!("mktGraphLine-{id}"), &seg, 21);
        let def = &MARKET_GOODS[id];
        hit.tooltip = Some(TooltipSource::Static(format!(
            "<div style=\"width:128px;font-size:10px;text-align:center;\" id=\"tooltipMarketLine\"><div class=\"icon\" style=\"pointer-events:none;display:inline-block;transform:scale(0.5);margin:-16px -18px -16px -14px;vertical-align:middle;background-position:{}px {}px;\"></div> <b>{}</b><br>{}<br>{}</div>",
            -(def.icon[0] as i32) * 48,
            -(def.icon[1] as i32) * 48,
            def.name.replace("%1", &g.bakery_name),
            g.loc.fmt("valued at %1", &[&format!("<b>${}</b>", fmt(g, gd.vals[ir], 2))]),
            g.loc.fmt("%1 ago", &[&fmt_time(g, (ir as f64 + 1.0) * m.seconds_per_tick * g.fps)]),
        )));
        cx.add(screen, hit, &seg);
    }
    css::unclip(screen);
}

/// The good and tick of the graph line at canvas `(x, y)`, testing the top
/// line first as `M.graph`'s mousemove does.
fn line_at(g: &GameState, x: f64, y: f64, width: f64) -> Option<(usize, usize)> {
    let m = &g.market;
    let scale = graph_scale(g);
    let span = (width / 65.0).ceil().max(4.0);
    let rows = (width / span).ceil() as usize;
    for (id, gd) in m.goods.iter().enumerate().rev() {
        if gd.hidden || !gd.active {
            continue;
        }
        for ir in 0..rows.min(gd.vals.len().saturating_sub(1)) {
            let min = gd.vals[ir].max(gd.vals[ir + 1]);
            let max = (gd.vals[ir] - gd.vals[ir + 1]).abs();
            let xr = width - span * ir as f64;
            if x >= xr - span - 2.0
                && x <= xr + 2.0
                && y >= GRAPH_H - min * scale - 6.0
                && y <= GRAPH_H - min * scale + (max * scale).max(3.0) + 6.0
            {
                return Some((id, ir));
            }
        }
    }
    None
}

/// Identifies the shown goods' latest values for the graph cache.
fn graph_key(g: &GameState) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for gd in &g.market.goods {
        (gd.active && !gd.hidden).hash(&mut h);
        gd.vals.first().map(|v| v.to_bits()).hash(&mut h);
        gd.vals.len().hash(&mut h);
    }
    h.finish()
}
