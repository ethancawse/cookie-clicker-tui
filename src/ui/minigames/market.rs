use cookie_engine::data::{MARKET_GOODS, MARKET_OFFICES};
use cookie_engine::GameState;

use crate::tui::font::RgbaBitmap;
use crate::tui::screen::{
    lerp_color, truncate_text, BlitOpts, HitAction, HitRegion, ScreenBuffer, TooltipSource,
    ATTR_BOLD, THEME,
};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::helpers::{fmt, fmt_seconds};
use crate::ui::menu_style::{button, ButtonOpts};
use crate::ui::state::{PanelRect, UiState};

use super::{BLUE, BRASS, CORAL, MINT};

const COLS: [i32; 18] = [
    0xf4cd67, 0x56dce7, 0x95e270, 0xee868e, 0xb3a3ff, 0xf8a65c, 0x61b8ff, 0xeb85cc, 0xbbcf69,
    0x4bdbad, 0xce8fe6, 0xeed49a, 0x87bbae, 0xed6955, 0x939aff, 0xe6ef8b, 0x8bc3fb, 0xf7b9df,
];

#[allow(clippy::too_many_arguments)]
fn render_stock_chart(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    g: &GameState,
    selected_id: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    line_mode: bool,
) {
    let m = &g.market;
    let mut stocks: Vec<usize> = m
        .goods
        .iter()
        .enumerate()
        .filter(|(_, gd)| gd.active && !gd.hidden)
        .map(|(id, _)| id)
        .collect();
    stocks.sort_by_key(|&id| if id == selected_id { 1 } else { 0 });

    let minimal = screen.minimal;
    let has_px = !minimal && screen.pixels.is_some();
    // Exact `M.colBases` (`minigameMarket.js:941-944`): 0 = Light (#fff), 1 = Dark (#1f2836)
    let light_chart = m.graph_cols == 0;
    let (bg, line1_col, line2_col, low_col, high_col, highlight_col) = if minimal {
        (THEME.bg_deep, THEME.bg_panel_alt, THEME.border, CORAL, MINT, BRASS)
    } else if light_chart {
        (0xffffff, 0xeeeeee, 0xcccccc, 0xce2549, 0x79c600, 0x000000)
    } else {
        (0x1f2836, 0x273545, 0x384b61, 0x3153a3, 0xc4971a, 0xa6abad)
    };
    let cols = (w - 8).max(2) as usize;
    let plot_y = y + i32::from(!minimal || h > 2);
    let plot_h = (y + h - plot_y - i32::from(!minimal)).max(1);
    let rows = if minimal { plot_h } else { plot_h * 2 } as usize;
    let sel_sym = MARKET_GOODS.get(selected_id).map(|d| d.symbol).unwrap_or("???");
    let sel_val = m.goods.get(selected_id).map(|gd| gd.val).unwrap_or(0.0);
    if minimal {
        if stocks.is_empty() {
            screen.draw_centered(x, y, w, "All hidden", THEME.text_muted, Some(bg), 0);
        } else if plot_y > y {
            let title = format!("{sel_sym}  ${sel_val:.2}");
            let count = if w >= 22 { format!("{} stocks", stocks.len()) } else { format!("{} shown", stocks.len()) };
            screen.draw_text(x, y, &title, BRASS, Some(bg), ATTR_BOLD, w.max(0) as usize);
            let offset = title.len() as i32 + 1;
            screen.draw_right(x + offset, y, w - offset, &count, THEME.text_muted, Some(bg), 0);
        }
    } else if has_px {
        // REAL `#bankGraphBox` (`minigameMarket.js:941-989`): solid light `#ffffff` or dark `#1f2836`
        // plot area + `frameBorder.png` frame
        screen.draw_framed_box(sprites, x, y, w, h);
        if plot_h > 0 {
            let (tag, rgba) = if light_chart {
                ("mktChartBgLt", [255, 255, 255, 255])
            } else {
                ("mktChartBgDk", [31, 40, 54, 255])
            };
            screen.paint_rgba_surface(x + 6, y + 1, cols as i32, plot_h, tag, &BlitOpts::default(), |_, _, _, _| rgba);
        }
        let title = if stocks.is_empty() {
            "All hidden".to_string()
        } else {
            format!("DOUGH JONES INDEX  ·  {} stocks  ·  {sel_sym} ${sel_val:.2}", stocks.len())
        };
        screen.draw_text(x + 2, y, &title, THEME.cyan, None, ATTR_BOLD, (w - 4).max(4) as usize);
    } else {
        let title = if stocks.is_empty() {
            " All hidden ".to_string()
        } else {
            format!(" {} stocks   {sel_sym} ${sel_val:.2} ", stocks.len())
        };
        let t_trunc = truncate_text(&title, (w - 4).max(4) as usize);
        screen.draw_box(x, y, w, h, THEME.border, bg, false, Some(&t_trunc), THEME.cyan);
    }
    if stocks.is_empty() {
        return;
    }

    let mut max_v = 1.0f64;
    for &gid in &stocks {
        let gd = &m.goods[gid];
        max_v = max_v.max(gd.val);
        for &v in gd.vals.iter().take(cols) {
            max_v = max_v.max(v);
        }
    }
    let axis_bg = if has_px { None } else { Some(bg) };
    if minimal {
        screen.draw_v_line(x + 5, plot_y, plot_h, line2_col, axis_bg, '│');
        for j in 0..cols {
            if (m.ticks as i64 - j as i64).rem_euclid(10) == 0 {
                screen.draw_v_line(x + 5 + (cols - j) as i32, plot_y, plot_h, line1_col, axis_bg, '·');
            }
        }
    }
    let axis_x = x + i32::from(!minimal);
    screen.draw_text(axis_x, plot_y, &format!("${}", max_v.ceil() as i64), THEME.text_muted, axis_bg, 0, 5);
    screen.draw_text(axis_x, plot_y + plot_h - 1, "$0", THEME.text_muted, axis_bg, 0, 4);

    if let Some(ref p) = screen.pixels {
        let (cw, ch) = (p.cw, p.ch);
        let width = cols * cw;
        let height = (rows * ch) / 2;
        if width == 0 || height == 0 {
            return;
        }
        let mut data = vec![0u8; width * height * 4];
        let mut dot = |px: usize, py: usize, c: i32| {
            if px < width && py < height {
                let off = (py * width + px) * 4;
                data[off] = ((c >> 16) & 0xff) as u8;
                data[off + 1] = ((c >> 8) & 0xff) as u8;
                data[off + 2] = (c & 0xff) as u8;
                data[off + 3] = 255;
            }
        };
        let level = |v: f64| -> usize {
            (((height as f64 - 2.0) * (1.0 - v / max_v)).round()).clamp(0.0, (height - 1) as f64) as usize
        };
        // Authentic `#bankGraphBox` gridlines (`minigameMarket.js:979-989`):
        // Horizontal every $2 minor / $10 major; Vertical every 10 ticks minor / 60 ticks major.
        let step_u = if max_v > 200.0 { 10 } else { 2 };
        let mut u = 0usize;
        while (u as f64) < max_v {
            let gy = level(u as f64);
            let lc = if u % 10 == 0 { line2_col } else { line1_col };
            for gx in 0..width {
                dot(gx, gy, lc);
            }
            u += step_u;
        }
        for j in 0..cols {
            let tick_at = m.ticks as i64 - j as i64;
            if tick_at.rem_euclid(10) != 0 {
                continue;
            }
            let lc = if tick_at.rem_euclid(60) == 0 { line2_col } else { line1_col };
            let gx = width.saturating_sub(1 + j * cw);
            for gy in 0..height {
                dot(gx, gy, lc);
            }
        }
        for &gid in &stocks {
            let gd = &m.goods[gid];
            let fallback = [gd.val];
            let vals: &[f64] = if gd.vals.is_empty() { &fallback } else { &gd.vals };
            let count = cols.min(vals.len());
            let is_sel = gid == selected_id;
            let base_line_col = if light_chart {
                lerp_color(COLS[gid % COLS.len()], 0x000000, 0.35)
            } else {
                COLS[gid % COLS.len()]
            };
            for j in 0..count {
                let a = level(vals[j]);
                let b = level(vals.get(j + 1).copied().unwrap_or(vals[j]));
                let delta = g.market_good_delta(gid, j);
                let color = if line_mode {
                    base_line_col
                } else if delta > 0.0 || (delta == 0.0 && a <= b) {
                    high_col
                } else {
                    low_col
                };
                if !line_mode {
                    // Candlestick bar + wick (`minigameMarket.js:1005-1019`)
                    let y0 = a.min(b);
                    let y1 = (a.max(b) + 1).min(height - 1);
                    let diff = (vals[j] - vals.get(j + 1).copied().unwrap_or(vals[j])).abs();
                    let w1 = ((m.ticks as f64 - j as f64) * 11.0 + gid as f64 * 137.0).sin().abs() * diff * 0.8;
                    let w2 = w1 + ((m.ticks as f64 - j as f64) * 13.0 + gid as f64 * 139.0).sin().abs() * diff * 0.8;
                    let top_v = vals[j].max(vals.get(j + 1).copied().unwrap_or(vals[j]));
                    let wick_y0 = level(top_v + w1).min(y0);
                    let wick_y1 = level((top_v - diff - w2).max(0.0)).max(y1);
                    let wick_x = width.saturating_sub(1 + j * cw + cw / 2);
                    for py in wick_y0..=wick_y1 {
                        dot(wick_x, py, color);
                    }
                    if is_sel {
                        for u in 0..cw {
                            let px = width.saturating_sub(1 + j * cw + u);
                            for py in y0.saturating_sub(1)..=(y1 + 1).min(height - 1) {
                                dot(px, py, highlight_col);
                            }
                        }
                    }
                    for u in 1..cw {
                        let px = width.saturating_sub(1 + j * cw + u);
                        for py in y0..=y1 {
                            dot(px, py, color);
                        }
                    }
                } else {
                    for u in 0..cw {
                        let px = width.saturating_sub(1 + j * cw + u);
                        let start = (a as f64 + (b as f64 - a as f64) * u as f64 / cw as f64).round() as usize;
                        let end = (a as f64 + (b as f64 - a as f64) * (u + 1) as f64 / cw as f64).round() as usize;
                        let y0 = start.min(end);
                        let y1 = start.max(end);
                        if is_sel {
                            for py in y0.saturating_sub(1)..=(y1 + 2).min(height - 1) {
                                dot(px, py, highlight_col);
                            }
                        }
                        for py in y0..=(y1 + usize::from(is_sel)).min(height - 1) {
                            dot(px, py, color);
                        }
                    }
                }
            }
        }
        let bmp = RgbaBitmap { width, height, data };
        let visible = stocks.iter().fold(0u32, |mask, &id| mask | (1 << id));
        let key = format!(
            "mktChart:{}:{}:{selected_id}:{line_mode}:{visible}:{width}x{height}",
            m.ticks, m.graph_cols
        );
        screen.blit_pixel_bitmap(
            &key,
            &bmp,
            (x + 6) as f64,
            (y + 1) as f64,
            &BlitOpts {
                fallback_bg: None,
                ..Default::default()
            },
        );
        // Right-edge stock icon for selected stock (`me.graphIconL`, `minigameMarket.js:1069`)
        if cols >= 20 && plot_h >= 4 {
            if let Some(def) = MARKET_GOODS.get(selected_id) {
                if let Some(g_sp) = sprites.get_icon(def.icon, 2.0, 1.0) {
                    let row_off = (level(sel_val) / ch).min(plot_h as usize - 1) as i32;
                    screen.blit_sprite(
                        &g_sp,
                        (x + 6 + cols as i32 - 2) as f64,
                        (y + 1 + row_off) as f64,
                        &BlitOpts::default(),
                    );
                }
            }
        }
        return;
    }

    // The text chart writes directly to cells. Only half-blocks need a second raster.
    let scale = (rows - 1) as f64 / max_v;
    let mut points = if minimal { Vec::new() } else { vec![bg; cols * rows] };
    let level = |v: f64| -> usize {
        ((rows as f64 - 1.0) - (v * scale).round()).clamp(0.0, (rows - 1) as f64) as usize
    };
    for &gid in &stocks {
        let gd = &m.goods[gid];
        let fallback = [gd.val];
        let vals: &[f64] = if gd.vals.is_empty() { &fallback } else { &gd.vals };
        let count = cols.min(vals.len());
        let selected = gid == selected_id;
        let ticker = COLS[gid % COLS.len()];
        // Recede the other series without losing their ticker or direction colors.
        let (up, down) = if minimal {
            let colors = if line_mode { (ticker, ticker) } else { (high_col, low_col) };
            if selected { colors } else { (lerp_color(colors.0, bg, 0.48), lerp_color(colors.1, bg, 0.48)) }
        } else if line_mode {
            (ticker, ticker)
        } else {
            (THEME.green, THEME.red)
        };
        for j in 0..count {
            let old = vals.get(j + 1).copied().unwrap_or(vals[j]);
            let from = level(vals[j]);
            let to = level(old);
            let rising = if minimal { vals[j] >= old } else { from <= to };
            let color = if rising { up } else { down };
            let col = cols - 1 - j;
            for py in from.min(to)..=from.max(to) {
                if minimal {
                    let glyph = if !line_mode {
                        '█'
                    } else if from == to {
                        '─'
                    } else if py != from {
                        '│'
                    } else if rising {
                        '/'
                    } else {
                        '\\'
                    };
                    let attr = if selected { ATTR_BOLD } else { 0 };
                    let px = x + 6 + col as i32;
                    let py = plot_y + py as i32;
                    screen.set_cell(px, py, glyph, color, Some(bg), attr);
                    if selected && j == 0 && py == plot_y + from as i32 {
                        screen.set_cell(px + 1, py, '●', highlight_col, Some(bg), ATTR_BOLD);
                    }
                } else {
                    points[py * cols + col] = color;
                }
            }
        }
    }
    if minimal {
        return;
    }
    for row in (0..rows).step_by(2) {
        for col in 0..cols {
            let i = row * cols + col;
            let bot = points.get(i + cols).copied().unwrap_or(bg);
            screen.set_cell(x + 6 + col as i32, y + 1 + (row / 2) as i32, '▀', points[i], Some(bot), 0);
        }
    }
}

pub fn render_market(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
) {
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let m = &g.market;

    let minimal = screen.minimal;
    let has_px = !minimal && screen.pixels.is_some();
    let bg = if minimal { THEME.bg_deep } else { 0x0c151c };
    let header = if minimal { THEME.bg_panel_alt } else { 0x132433 };
    screen.fill_rect(x, y, w, h, ' ', THEME.text, Some(bg), 0);
    screen.push_clip(x, y, w, h);
    if has_px {
        // REAL `#bankBG` (`minigameMarket.js:419`): `shadedBorders.png` over `BGmarket.jpg`
        screen.draw_tiled_bg(sprites, "BGmarket.jpg", x, y, w, h, 0, 0, 0.22, Some("shadedBorders.png"));
    }

    let mut cur_y = y;

    let active_goods: Vec<usize> = m
        .goods
        .iter()
        .enumerate()
        .filter(|(_, gd)| gd.active)
        .map(|(id, _)| id)
        .collect();
    let hidden_count = active_goods.iter().filter(|&&id| m.goods[id].hidden).count();
    let line_mode = m.graph_lines != 0;
    state.market_chart_mode = if line_mode { "line".into() } else { "bars".into() };

    let tick_sec = (m.seconds_per_tick - m.tick_t / g.fps).ceil().max(0.0);
    let (positive, negative) = if minimal { (MINT, CORAL) } else { (THEME.green, THEME.red) };
    let profit_color = if m.profit >= 0.0 { positive } else { negative };
    let profit_str = format!(
        "{}${}",
        if m.profit >= 0.0 { "+" } else { "-" },
        fmt(g, m.profit.abs(), 2)
    );
    if has_px {
        screen.paint_rgba_surface(x, cur_y, w, 1, "mgHdrBar", &BlitOpts::default(), |_, _, _, _| [0, 0, 0, 150]);
    } else {
        screen.fill_rect(x, cur_y, w, 1, ' ', THEME.gold, Some(header), 0);
    }

    let edge = super::header_controls(screen, state, rect);
    let stacked = w < 36;
    let mut r_edge = if stacked { x + w - 1 } else { edge };
    let controls_y = cur_y + i32::from(stacked);
    let mode_lbl = if line_mode { "Line" } else { "Bars" };
    let mode_w = mode_lbl.len() as i32 + 2;
    r_edge -= mode_w;
    button(
        screen, state, r_edge, controls_y, mode_w, mode_lbl,
        ButtonOpts {
            id: "marketChartModeBtn".into(),
            z: 20,
            fg: Some(if minimal { BLUE } else { THEME.cyan }),
            on_click: Some(HitAction::MarketChartMode),
            tooltip: Some(TooltipSource::Static(
                "<div class=\"name\">Chart Display Mode</div><div class=\"line\"></div>Switch between Bars and Line price history chart.".to_string(),
            )),
            ..Default::default()
        },
    );
    if !minimal && r_edge - x > 22 {
        let col_lbl = if m.graph_cols == 0 { "Light" } else { "Dark" };
        let col_w = col_lbl.len() as i32 + 2;
        r_edge -= col_w + 1;
        button(
            screen, state, r_edge, controls_y, col_w, col_lbl,
            ButtonOpts {
                id: "marketGraphColsBtn".into(),
                z: 20,
                fg: Some(THEME.text),
                on_click: Some(HitAction::MarketGraphCols),
                tooltip: Some(TooltipSource::Static(
                    "<div class=\"name\">Color mode</div><div class=\"line\"></div>Toggle light / dark Stock Market chart background.".to_string(),
                )),
                ..Default::default()
            },
        );
    }
    if hidden_count > 0 {
        let sh_lbl = if w < 44 { "All".to_string() } else { format!("Show({hidden_count})") };
        let sh_w = sh_lbl.len() as i32 + 2;
        r_edge -= sh_w + 1;
        button(
            screen, state, r_edge, controls_y, sh_w, &sh_lbl,
            ButtonOpts {
                id: "marketShowAllBtn".into(),
                z: 20,
                fg: Some(if minimal { BRASS } else { THEME.amber }),
                on_click: Some(HitAction::MarketShowAll),
                tooltip: Some(TooltipSource::Static(format!(
                    "<div class=\"name\">Show All Stocks</div><div class=\"line\"></div>Unhide all {hidden_count} hidden stock rows."
                ))),
                ..Default::default()
            },
        );
    }
    let title_w = (if stacked { edge - x - 1 } else { r_edge - x - 2 }).max(1);
    if minimal {
        let detail = if !stacked && (w >= 51 || title_w >= profit_str.len() as i32 + 13) {
            format!("{profit_str}  {}", fmt_seconds(tick_sec))
        } else { profit_str };
        super::minimal_title(screen, rect, x + 1 + title_w, "Market", &detail, profit_color);
    } else {
        let title_str = if w < 51 { profit_str } else { format!("Market  {profit_str}  {}", fmt_seconds(tick_sec)) };
        screen.draw_text(x + 1, cur_y, &title_str, profit_color, if has_px { None } else { Some(header) }, ATTR_BOLD, title_w as usize);
    }
    if stacked {
        screen.draw_text(x + 1, controls_y, &fmt_seconds(tick_sec), THEME.text_muted, None, 0, (r_edge - x - 2).max(1) as usize);
    }
    cur_y = controls_y + 1;

    let mut bx = x + 1;
    let cur_office = &MARKET_OFFICES[m.office_level.min(MARKET_OFFICES.len() - 1)];
    let has_next_office = m.office_level + 1 < MARKET_OFFICES.len();
    if has_px && w >= 54 {
        if let Some(off_sp) = sprites.get_icon(cur_office.icon, 2.0, 1.0) {
            screen.blit_sprite(&off_sp, bx as f64, cur_y as f64, &BlitOpts::default());
            bx += 2;
        }
    }
    let office_label = if w < 52 {
        format!("Office {}", m.office_level + 1)
    } else if minimal {
        format!("{} ({})", cur_office.name, if has_next_office { "Up" } else { "Max" })
    } else if has_next_office {
        format!("Office: {} (Up)", cur_office.name)
    } else {
        format!("Office: {} (Max)", cur_office.name)
    };
    let office_w = if minimal {
        office_label.len() as i32 + if w < 26 { 0 } else { 2 }
    } else { (office_label.len() as i32 + 2).min(26) };
    button(
        screen,
        state,
        bx,
        cur_y,
        office_w,
        &office_label,
        ButtonOpts {
            id: "bankOfficeBtn".into(),
            z: 20,
            fg: Some(if minimal { BRASS } else if has_next_office { THEME.amber } else { THEME.gold }),
            on_click: Some(HitAction::MarketUpgradeOffice),
            tooltip: Some(TooltipSource::MarketOffice),
            ..Default::default()
        },
    );
    bx += office_w + 1;

    if has_px && w >= 54 && bx + 6 < x + w {
        if let Some(brk_sp) = sprites.get_icon([1, 33], 2.0, 1.0) {
            screen.blit_sprite(&brk_sp, bx as f64, cur_y as f64, &BlitOpts::default());
            bx += 2;
        }
    }

    let max_brokers = g.market_get_max_brokers();
    let broker_price = g.market_get_broker_price();
    let can_broker = m.brokers < max_brokers && g.cookies >= broker_price;
    let overhead_pct = 20.0 * 0.95_f64.powi(m.brokers as i32);
    let brk_label = if w < 29 {
        format!("Brk {} {:.0}%", m.brokers, overhead_pct)
    } else if w < 38 {
        format!("Brk {} {:.1}%", m.brokers, overhead_pct)
    } else {
        format!("Brk {}/{max_brokers} ({:.1}%)", m.brokers, overhead_pct)
    };
    let brk_w = if minimal { x + w - 1 - bx } else { (brk_label.len() as i32 + 2).min(x + w - 1 - bx) };
    button(
        screen, state, bx, cur_y, brk_w, &brk_label,
        ButtonOpts {
            id: "bankBrokerBtn".into(),
            z: 20,
            disabled: m.brokers >= max_brokers,
            fg: Some(if can_broker { positive } else { THEME.text_muted }),
            on_click: Some(HitAction::MarketBuyBroker),
            tooltip: Some(TooltipSource::MarketBrokers),
            ..Default::default()
        },
    );

    if m.office_level >= 2 {
        bx = x + 1;
        cur_y += 1;
        for loan_id in 1u8..=3u8 {
            let req_office = match loan_id {
                1 => 2,
                2 => 4,
                _ => 5,
            };
            if m.office_level < req_office {
                continue;
            }
            let debt = g.has_buff(&format!("Loan {loan_id} (interest)"));
            let active_buff = debt.or_else(|| g.has_buff(&format!("Loan {loan_id}")));
            let lw = ((w - 4) / 3).max(6);
            let text = if let Some(b) = active_buff {
                format!(
                    "{}{loan_id} {}",
                    if debt.is_some() { "-" } else { "+" },
                    fmt_seconds(b.time / g.fps)
                )
            } else {
                format!("Loan {loan_id}")
            };
            let tip = if let Some(b) = active_buff {
                TooltipSource::Static(format!(
                    "<div class=\"name\">{} {loan_id}</div>{}<br>{}",
                    if debt.is_some() { "Interest" } else { "Loan" },
                    b.desc,
                    fmt_seconds(b.time / g.fps)
                ))
            } else {
                TooltipSource::MarketLoan(loan_id)
            };
            button(
                screen,
                state,
                bx,
                cur_y,
                lw,
                &text,
                ButtonOpts {
                    id: format!("bankLoanBtn-{loan_id}"),
                    z: 20,
                    disabled: active_buff.is_some(),
                    fg: Some(if debt.is_some() {
                        negative
                    } else if active_buff.is_some() {
                        positive
                    } else if minimal { BLUE } else { THEME.cyan }),
                    on_click: Some(HitAction::MarketTakeLoan(loan_id)),
                    tooltip: Some(tip),
                    ..Default::default()
                },
            );
            bx += lw + 1;
        }
    }
    cur_y += 1;

    // Reserve a complete trade row, including every buy and sell quantity.
    let stride = if w < 25 { 3 } else if w < 67 { 2 } else { 1 };
    let chart_room = y + h - cur_y - stride;
    let min_chart_h = if minimal { 2 } else { 4 };
    if (minimal || h >= 10) && chart_room >= min_chart_h && !active_goods.is_empty() {
        let chart_h = ((h as f64 * 0.38).floor() as i32).clamp(min_chart_h, 12).min(chart_room);
        let chart_id = active_goods
            .iter()
            .copied()
            .find(|&id| !m.goods[id].hidden && id == state.selected_stock_id)
            .or_else(|| active_goods.iter().copied().find(|&id| !m.goods[id].hidden))
            .unwrap_or(active_goods[0]);
        render_stock_chart(screen, sprites, g, chart_id, x + 1, cur_y, w - 2, chart_h, line_mode);
        cur_y += chart_h;
    }

    let table_h = ((y + h - cur_y).max(0) / stride).max(0) as usize;
    let cur_scroll = super::list_scroll(
        screen, state, PanelRect { x, y: cur_y, w, h: table_h as i32 * stride },
        "market", "marketScroll", active_goods.len(), table_h, 2,
    );

    if active_goods.is_empty() {
        if minimal && w < 56 {
            let row = cur_y + (y + h - cur_y - 2).max(0) / 2;
            screen.draw_centered(x, row, w, "Buy farms or mines", BRASS, Some(bg), ATTR_BOLD);
            screen.draw_centered(x, row + 1, w, "to unlock stocks", THEME.text_muted, Some(bg), 0);
            screen.pop_clip();
            return;
        }
        screen.draw_centered(
            x,
            cur_y + table_h as i32 * stride / 2,
            w,
            "Buy Farm, Mine, Factory, etc. to unlock tradable stocks!",
            THEME.text_muted,
            if has_px { None } else { Some(bg) },
            0,
        );
        screen.pop_clip();
        return;
    }

    let needs_bar = active_goods.len() > table_h;
    let list_w = if needs_bar { w - 1 } else { w };
    let compact = list_w < 32;
    let actions = [
        ("+1", 1), ("+10", 10), ("+100", 100), ("Max", 10000),
        ("-1", -1), ("-10", -10), ("-100", -100), ("All", -10000),
    ];
    let per_line = if stride == 3 { 4 } else { 8 };
    let label_w = actions[..per_line].iter().map(|(l, _)| l.len() as i32).sum::<i32>();
    let gaps = per_line as i32 - 1;
    let gap = i32::from(list_w >= label_w + gaps);
    // Both trade groups share the same geometry. Fit the quantities first,
    // then a gutter, buy/sell labels and larger mouse targets as space permits.
    let groups = per_line as i32 / 4;
    let room = if stride == 1 { list_w - 35 } else { list_w };
    let spare = if minimal { (room - label_w - gap * gaps).max(0) } else { 0 };
    let end_gap = i32::from(gap == 0 && spare >= groups);
    let gutter = if groups == 2 { (spare - end_gap * groups).min(2) } else { 0 };
    let prefix = if spare - gutter >= 5 * groups { 5 } else { 0 };
    let pad = ((spare - gutter - (prefix + end_gap) * groups) / per_line as i32).min(2);
    let actions_w = label_w + gap * gaps + gutter + (prefix + end_gap) * groups + pad * per_line as i32;
    let actions_x = if stride == 1 { x + list_w - actions_w - 1 } else { x + (list_w - actions_w) / 2 };

    for i in 0..table_h {
        let idx = cur_scroll + i;
        if idx >= active_goods.len() {
            break;
        }
        let gid = active_goods[idx];
        let gd = &m.goods[gid];
        let def = &MARKET_GOODS[gid];
        let ry = cur_y + i as i32 * stride;
        let is_sel = state.selected_stock_id == gid;
        let row_bg = if minimal {
            let hover = state.mouse.y == ry && state.mouse.x >= x && state.mouse.x < x + list_w;
            if is_sel { THEME.bg_active } else if hover { THEME.bg_hover } else if idx % 2 == 0 { THEME.bg_panel } else { THEME.bg_panel_alt }
        } else if is_sel {
            0x192d3d
        } else if i % 2 == 0 {
            0x101c26
        } else {
            0x14222e
        };
        let row_tbg = if has_px { None } else { Some(row_bg) };
        if has_px {
            let (tag, rgba) = if is_sel {
                ("mktRowSel", [20, 48, 66, 175])
            } else if i % 2 == 0 {
                ("mktRowEven", [8, 18, 26, 130])
            } else {
                ("mktRowOdd", [14, 26, 36, 155])
            };
            screen.paint_rgba_surface(x, ry, list_w, stride, tag, &BlitOpts::default(), |_, _, _, _| rgba);
        } else {
            screen.fill_rect(x, ry, list_w, stride, ' ', THEME.text, Some(row_bg), 0);
        }

        let price = g.market_get_good_price(gid);
        let delta = g.market_good_delta(gid, 0);
        let max_stock = g.market_get_good_max_stock(gid);
        let d_color = if delta > 0.0 {
            positive
        } else if delta < 0.0 {
            negative
        } else {
            THEME.text_muted
        };
        let arrow = if delta > 0.0 {
            '▲'
        } else if delta < 0.0 {
            '▼'
        } else {
            '·'
        };

        let hide_x = if compact { x } else { x + 1 };
        if has_px {
            let eye_tex = if gd.hidden { "tinyEyeOff.png" } else { "tinyEyeOn.png" };
            screen.draw_stretched_tex(
                sprites,
                eye_tex,
                hide_x as f64 + 0.2,
                ry as f64 + 0.12,
                1.5,
                0.76,
                &BlitOpts::default(),
            );
            let mut hhit = HitRegion::new(format!("mktHide-{gid}"), hide_x, ry, 2, 1, 22);
            hhit.on_click = Some(HitAction::MarketToggleHide(gid));
            hhit.tooltip = Some(TooltipSource::Static(format!(
                "<div class=\"name\">{} {}</div><div class=\"line\"></div>Click to {} this stock.<br><small>Shift+Click to solo/toggle all other stocks.</small>",
                if gd.hidden { "Show" } else { "Hide" },
                def.symbol,
                if gd.hidden { "expand" } else { "collapse" }
            )));
            screen.add_hit(hhit);
        } else {
            button(
                screen,
                state,
                hide_x,
                ry,
                2,
                if minimal { if gd.hidden { "○" } else { "●" } } else if gd.hidden { "+" } else { "-" },
                ButtonOpts {
                    id: format!("mktHide-{gid}"),
                    z: 22,
                    fg: Some(if minimal {
                        if gd.hidden { THEME.text_muted } else { COLS[gid % COLS.len()] }
                    } else if gd.hidden { THEME.amber } else { THEME.text_dim }),
                    bg: Some(row_bg),
                    on_click: Some(HitAction::MarketToggleHide(gid)),
                    tooltip: Some(TooltipSource::Static(format!(
                        "<div class=\"name\">{} {}</div><div class=\"line\"></div>Click to {} this stock.<br><small>Shift+Click to solo/toggle all other stocks.</small>",
                        if gd.hidden { "Show" } else { "Hide" },
                        def.symbol,
                        if gd.hidden { "expand" } else { "collapse" }
                    ))),
                    ..Default::default()
                },
            );
        }
        let mut info_x = hide_x + if compact { 2 } else { 3 };
        if has_px && !compact {
            // REAL Stock Market good icon from `icons.png` (`minigameMarket.js:467`)
            if let Some(g_sp) = sprites.get_icon(def.icon, 2.0, 1.0) {
                screen.blit_sprite(
                    &g_sp,
                    info_x as f64,
                    ry as f64,
                    &BlitOpts {
                        alpha_scale: if gd.hidden { 0.45 } else { 1.0 },
                        ..Default::default()
                    },
                );
            }
            info_x += 3;
        }
        let sym_w = if compact { 3 } else { 4 };
        let price_w = if compact { 7 } else { 8 };
        let delta_w = if !compact && list_w >= 72 { 8 } else if compact { 6 } else { 7 };
        let info_right = if stride == 1 { actions_x - 1 } else { x + list_w - 1 };
        let price_x = if minimal && !compact {
            (info_right - 9 - price_w - delta_w).max(info_x + sym_w)
        } else { info_x + sym_w };
        let delta_x = price_x + price_w;
        let stock_x = delta_x + delta_w;
        let stock_w = (x + list_w - stock_x).min(9);
        let color = |fg| if gd.hidden { THEME.text_dim } else { fg };
        screen.draw_text(
            info_x, ry, def.symbol, color(COLS[gid % COLS.len()]), row_tbg,
            if gd.hidden { 0 } else { ATTR_BOLD }, sym_w as usize,
        );
        if minimal {
            if is_sel && !compact {
                screen.set_cell(x, ry, '▌', BRASS, row_tbg, ATTR_BOLD);
            }
            let name_w = price_x - info_x - sym_w;
            if def.name.len() as i32 <= name_w && def.name != "%1" {
                screen.draw_text(info_x + sym_w, ry, def.name, color(THEME.text_muted), row_tbg, 0, name_w as usize);
            }
        }
        let price_color = if minimal && is_sel { BRASS } else { THEME.text_bright };
        screen.draw_right(price_x, ry, price_w, &format!("${price:.2}"), color(price_color), row_tbg, 0);
        let delta_txt = if delta_w >= 8 {
            format!("{arrow}{:.2}%", delta.abs())
        } else {
            format!("{arrow}{:.1}%", delta.abs())
        };
        screen.draw_right(delta_x, ry, delta_w, &delta_txt, color(d_color), row_tbg, 0);
        let stock = if compact { gd.stock.to_string() } else { format!("{}/{max_stock}", gd.stock) };
        screen.draw_right(
            stock_x, ry, stock_w, &stock,
            color(if gd.stock == 0 { THEME.text_muted } else if minimal { BLUE } else { THEME.cyan }),
            row_tbg, if !gd.hidden && gd.stock > 0 { ATTR_BOLD } else { 0 },
        );
        let info_end = stock_x + stock_w;
        let mut ihit = HitRegion::new(format!("mktGoodInfo-{gid}"), info_x, ry, info_end - info_x, 1, 21);
        ihit.on_click = Some(HitAction::MarketSelectGood(gid));
        ihit.tooltip = Some(TooltipSource::MarketGood(gid));
        screen.add_hit(ihit);

        if gd.hidden {
            let room = x + list_w - info_end - 1;
            if room >= 8 {
                screen.draw_right(info_end, ry, room, "(hidden)", THEME.text_dim, row_tbg, 0);
            } else if stride > 1 {
                screen.draw_centered(x, ry + 1, list_w, "(hidden)", THEME.text_dim, row_tbg, 0);
            }
            continue;
        }

        let mut ax = actions_x;
        let mut action_y = ry + i32::from(stride > 1);
        for (i, &(lbl, n)) in actions.iter().enumerate() {
            if i == per_line {
                ax = actions_x;
                action_y += 1;
            }
            let bw = lbl.len() as i32 + pad;
            let is_buy = n > 0;
            if i % 4 == 3 { ax += end_gap; }
            if i % 4 == 0 {
                if i == 4 { ax += gutter; }
                if prefix > 0 {
                    let (text, fg) = if is_buy { ("Buy", MINT) } else { ("Sell", CORAL) };
                    screen.draw_text(ax, action_y, text, fg, row_tbg, 0, 4);
                    ax += prefix;
                }
            }
            let same_tick_lock = (is_buy && gd.last == 2) || (!is_buy && gd.last == 1);
            let disabled = same_tick_lock || if is_buy { gd.stock >= max_stock } else { gd.stock == 0 };
            button(
                screen,
                state,
                ax,
                action_y,
                bw,
                lbl,
                ButtonOpts {
                    id: format!("mktAct-{gid}-{n}"),
                    z: 22,
                    disabled,
                    fg: Some(if disabled {
                        THEME.text_dim
                    } else if is_buy {
                        if minimal { MINT } else { 0xa358ff }
                    } else if minimal {
                        CORAL
                    } else {
                        0x94cd50
                    }),
                    bg: Some(if minimal {
                        if i % 2 == 0 { THEME.bg_panel_alt } else { THEME.bg_panel }
                    } else if is_buy {
                        if n == 1 || n == 100 { 0x1c1433 } else { 0x140f24 }
                    } else if n == -1 || n == -100 {
                        0x162b14
                    } else {
                        0x101f0f
                    }),
                    on_click: Some(HitAction::MarketTrade(gid, n)),
                    tooltip: Some(TooltipSource::MarketTrade(gid, n)),
                    ..Default::default()
                },
            );
            ax += bw + gap;
        }
    }

    screen.pop_clip();
}
