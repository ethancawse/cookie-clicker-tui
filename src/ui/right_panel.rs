//! Store shelves, purchase controls and building cards.

use cookie_engine::data::{Pool, BUILDINGS, UPGRADES};
use cookie_engine::state::GAME_FPS;
use cookie_engine::GameState;

use crate::tui::screen::{
    BlitOpts, HitAction, HitRegion, ScreenBuffer, TooltipSource, WheelAction, ATTR_BOLD, ATTR_SANS,
    ATTR_SERIF, THEME,
};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::helpers::{building_name, fmt, fmt_seconds, fmt_time, get_building_badge};
use crate::ui::minimal::{amount, heading, meter, pair, BAND, BRASS, CORAL, MINT, SKY};
use crate::ui::menu_style::{
    button, caption, crate_box_real, crate_icon_size, crate_size, divider_real, label_left,
    section, ButtonOpts, MENU,
};
use crate::ui::state::{PanelRect, UiState};

pub(crate) fn compute_bulk_price(g: &GameState, bid: usize) -> f64 {
    let obj = &g.buildings[bid];
    if g.buy_mode == 1 {
        match g.buy_bulk {
            100 => g.get_building_sum_price(bid, 100),
            10 => g.get_building_sum_price(bid, 10),
            -1 => obj.bulk_price.max(g.get_building_price(bid)),
            _ => g.get_building_price(bid),
        }
    } else {
        let n = if g.buy_bulk == -1 {
            obj.amount as i32
        } else {
            (obj.amount as i32).min(g.buy_bulk.max(0))
        };
        if n == 0 {
            0.0
        } else {
            g.get_building_reverse_sum_price(bid, n)
        }
    }
}

fn get_visible_store_buildings(g: &GameState) -> Vec<(usize, bool)> {
    let mut out = Vec::with_capacity(BUILDINGS.len());
    let mut locked_shown = 0usize;
    for (i, b) in g.buildings.iter().enumerate() {
        let def = &BUILDINGS[i];
        if b.unlocked || b.amount > 0 || g.cookies_earned >= def.base_price {
            locked_shown = 0;
            out.push((i, false));
        } else if locked_shown < 2 {
            out.push((i, true));
            locked_shown += 1;
        }
    }
    out
}

// Leave one column for the scrollbar in both shelf layouts.
fn shelf_item_size(screen: &ScreenBuffer, w: i32) -> (i32, i32) {
    if screen.minimal { ((w - 1).max(1), 1) } else { crate_size(screen) }
}

fn draw_upgrade_row(screen: &mut ScreenBuffer, g: &GameState, uid: usize, rect: PanelRect, hover: bool, vaulted: bool) {
    let PanelRect { x, y, w, .. } = rect;
    let u = &UPGRADES[uid];
    let (cost, affordable) = if uid == 452 {
        ("1 lump".into(), g.upgrade_can_buy(uid))
    } else {
        let price = g.upgrade_price(uid);
        let funds = if u.pool == Pool::Prestige { g.heavenly_chips } else { g.cookies };
        (amount(g, price, 0, (w / 3).clamp(5, 11)), funds >= price)
    };
    let ready = !g.upgrades[uid].bought && affordable;
    let bg = if hover { THEME.bg_hover } else { THEME.bg_panel };
    let (mark, ink) = if vaulted { ('◇', SKY) } else if g.upgrades[uid].bought { ('●', BRASS) }
        else if ready { ('◆', MINT) } else { ('◇', THEME.text_muted) };
    screen.fill_rect(x, y, w, 1, ' ', THEME.text, Some(bg), 0);
    let pad = i32::from(w >= 19);
    let price_x = x + (w - cost.len() as i32).max(0);
    screen.draw_right(x, y, w, &cost, if ready { MINT } else { THEME.text_muted }, None, 0);
    if price_x - x < 3 { return; }
    screen.set_cell(x + pad, y, mark, ink, None, 0);
    let mut name_x = x + pad + 2;
    let mut name = u.name;
    if u.pool == Pool::Toggle {
        if let Some((base, status)) = name.rsplit_once(" [") {
            let status = status.trim_end_matches(']');
            name_x += screen.draw_text(name_x, y, status, SKY, None, ATTR_BOLD, (price_x - name_x - 1).clamp(0, 3) as usize) as i32 + 1;
            name = base;
        }
    }
    let width = (price_x - name_x - 1).max(0);
    if let Some(elapsed) = pie_timer_frac(g, uid) {
        screen.fill_rect(name_x, y, (width as f64 * (1.0 - elapsed)) as i32, 1, ' ', BRASS, Some(BAND), 0);
    }
    screen.draw_text(name_x, y, name, if hover { THEME.text_bright } else { THEME.text }, None, 0, width as usize);
}

fn draw_product(screen: &mut ScreenBuffer, g: &GameState, rect: PanelRect, bid: usize, mystery: bool, hover: bool, price: f64) {
    let PanelRect { x, y, w, h } = rect;
    let obj = &g.buildings[bid];
    let badge = get_building_badge(bid);
    let buying = g.buy_mode == 1;
    let ready = if buying { g.cookies >= price } else { obj.amount > 0 };
    let cost_ink = if !ready { THEME.text_muted } else if buying { MINT } else { BRASS };
    let fg = if mystery { THEME.text_muted } else if hover { THEME.text_bright } else { THEME.text };
    let bg = if hover { THEME.bg_hover } else if bid % 2 == 0 { THEME.bg_panel } else { THEME.bg_deep };
    let accent = if mystery { THEME.text_dim } else { badge.color };
    let mut cost = amount(g, price, 0, (w / 3).clamp(5, 12));
    if !buying { cost.insert(0, '+'); }
    let name = if mystery { "???".to_string() } else { building_name(g, bid) };
    let qty = obj.amount.to_string();
    let pad = i32::from(w >= 16);
    let right = x + w - pad;
    let price_x = (right - cost.len() as i32).max(x);
    screen.fill_rect(x, y, w, h, ' ', fg, Some(bg), 0);
    if hover { screen.draw_v_line(x, y, h, if buying { SKY } else { CORAL }, None, '▌'); }
    if h == 1 {
        let qty_w = (qty.len() as i32).max(if w >= 18 { 3 } else { 1 });
        let name_x = x + pad + qty_w + 1;
        screen.draw_right(x + pad, y, qty_w, &qty, accent, None, ATTR_BOLD);
        screen.draw_text(name_x, y, &name, fg, None, 0, (price_x - name_x - 1).max(0) as usize);
    } else {
        let mut name_x = x + pad;
        if w >= 18 {
            screen.draw_text(name_x, y, if mystery { "·" } else { badge.glyph }, accent, None, ATTR_BOLD, 1);
            name_x += 2;
        }
        let qty_x = right - qty.len() as i32;
        screen.draw_text(name_x, y, &name, fg, None, ATTR_BOLD, (qty_x - name_x - 1).max(0) as usize);
        screen.draw_right(x, y, right - x, &qty, if obj.amount > 0 { BRASS } else { THEME.text_muted }, None, ATTR_BOLD);
        let room = price_x - name_x - 1;
        if buying && !ready && price > 0.0 {
            let rate = g.cookies_ps * (1.0 - g.cps_sucked);
            let mut bar_w = room.min(12);
            if rate > 0.0 && room >= 10 {
                let seconds = (price - g.cookies) / rate;
                if seconds < 3600.0 * 1000.0 {
                    let eta = fmt_seconds(seconds);
                    bar_w = (room - eta.len() as i32 - 1).min(12);
                    screen.draw_text(name_x + bar_w + 1, y + 1, &eta, THEME.text_muted, None, 0, eta.len());
                }
            }
            meter(screen, name_x, y + 1, bar_w, g.cookies / price, SKY);
        } else if room > 0 {
            let status = if buying { "Ready" } else if ready { "Return" } else { "None" };
            screen.draw_text(name_x, y + 1, status, if ready { cost_ink } else { THEME.text_dim }, None, 0, room as usize);
        }
    }
    screen.draw_right(x, y + h - 1, right - x, &cost, cost_ink, None, 0);
}

fn pie_timer_frac(g: &GameState, uid: usize) -> Option<f64> {
    if !g.upgrades[uid].bought {
        return None;
    }
    if uid == 74 && g.pledge_t > 0.0 {
        let dur = g.get_pledge_duration().max(1.0);
        return Some((1.0 - g.pledge_t / dur).clamp(0.0, 0.999));
    }
    if matches!(uid, 182..=185 | 209) && !g.has("Eternal seasons") && g.season_t > 0.0 {
        let dur = g.get_season_duration().max(1.0);
        return Some((1.0 - g.season_t / dur).clamp(0.0, 0.999));
    }
    None
}

fn draw_store_divider_toggle(
    screen: &mut ScreenBuffer,
    state: &UiState,
    sprites: &mut SpriteAtlas,
    x: i32,
    y: i32,
    w: i32,
    id: &str,
    label: &str,
    action: HitAction,
    tooltip: Option<TooltipSource>,
) {
    let hover = state.mouse.y == y && state.mouse.x >= x && state.mouse.x < x + w;
    divider_real(screen, sprites, x, y, w);
    let fg = if hover { 0xffffff } else { 0xf6dab8 };
    label_left(screen, (x + 1) as f64, y as f64, (w - 2).max(1) as f64, label, fg, 0.88, 1.0, false, true);
    let mut hit = HitRegion::new(id, x, y, w, 1, 16);
    hit.on_click = Some(action);
    hit.tooltip = tooltip;
    screen.add_hit(hit);
}

#[allow(clippy::too_many_arguments)]
fn render_upgrade_shelf(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    upgrades: &[usize],
    x: i32,
    y: i32,
    w: i32,
    max_rows: usize,
    ctx_tag: &str,
    scroll_key: &str,
) -> i32 {
    let (crate_w, crate_h) = shelf_item_size(screen, w);
    let icon_size = (!screen.minimal).then(|| crate_icon_size(screen, crate_w, crate_h));
    let cols = ((w - 1) / crate_w).max(1) as usize;
    let total_rows = upgrades.len().div_ceil(cols);
    let vis_rows = max_rows.min(total_rows);
    let max_scroll = total_rows.saturating_sub(vis_rows);
    let cur_scroll = state.scroll_get(scroll_key).min(max_scroll);
    state.scroll_set(scroll_key, cur_scroll);

    let shelf_h = vis_rows as i32 * crate_h;
    screen.push_clip(x, y, w, shelf_h);
    if !screen.minimal && screen.pixels.is_none() {
        screen.fill_rect(x, y, w, shelf_h, ' ', THEME.text, Some(0x101010), 0);
    }

    if max_scroll > 0 {
        let mut scroll = HitRegion::new(format!("shelfScroll-{ctx_tag}"), x, y, w, shelf_h, 13);
        scroll.on_wheel = Some(WheelAction::Scroll {
            key: scroll_key.to_string(),
            step: 1,
            max: max_scroll,
        });
        screen.add_hit(scroll);
    }

    let mouse = state.mouse;
    let has_checklist = g.has("Inspired checklist");
    for r in 0..vis_rows {
        let row_idx = cur_scroll + r;
        let ry = y + (r as i32) * crate_h;
        for c in 0..cols {
            let idx = row_idx * cols + c;
            if idx >= upgrades.len() {
                break;
            }
            let uid = upgrades[idx];
            let cx = x + (w - 1 - (cols as i32) * crate_w) / 2 + (c as i32) * crate_w;
            let hover = mouse.x >= cx && mouse.x < cx + crate_w && mouse.y >= ry && mouse.y < ry + crate_h;
            let mut uhit = HitRegion::new(format!("upgrade-{ctx_tag}-{uid}"), cx, ry, crate_w, crate_h, 17);
            uhit.on_click = Some(HitAction::ClickUpgradeStore(uid));
            uhit.tooltip = Some(TooltipSource::Upgrade(uid, "store"));
            screen.add_hit(uhit);

            let is_vault = ctx_tag == "vault" || (ctx_tag == "store" && has_checklist && g.is_vaulted(uid));
            let Some((icon_w, icon_h)) = icon_size else {
                draw_upgrade_row(screen, g, uid, PanelRect { x: cx, y: ry, w: crate_w, h: 1 }, hover, is_vault);
                continue;
            };
            let u = &UPGRADES[uid];
            // `main.js:3768`: owned display-when-owned upgrades (Elder Pledge, active Season) render disabled frame.
            let can_buy = !g.upgrades[uid].bought && g.upgrade_can_buy(uid);
            // REAL `upgradeFrame.png` 60x60 crate (`style.css:2217-2258`)
            crate_box_real(screen, sprites, cx, ry, crate_w, crate_h, can_buy && (!is_vault || hover), hover, false);

            let ix = cx as f64 + (crate_w as f64 - icon_w) / 2.0;
            let iy = ry as f64 + (crate_h as f64 - icon_h) / 2.0;
            if let Some(sp) = sprites.get_icon(u.icon, icon_w, icon_h) {
                let opts = BlitOpts {
                    brightness: if is_vault && !hover {
                        0.55
                    } else if can_buy {
                        if hover { 1.18 } else { 1.04 }
                    } else if hover {
                        0.92
                    } else {
                        0.68
                    },
                    alpha_scale: if is_vault && !hover {
                        0.50
                    } else if can_buy || hover {
                        1.0
                    } else {
                        0.80
                    },
                    ..Default::default()
                };
                screen.blit_sprite(&sp, ix, iy, &opts);
            } else {
                caption(
                    screen,
                    cx as f64,
                    ry as f64 + (crate_h - 1) as f64 / 2.0,
                    crate_w as f64,
                    "*",
                    if can_buy { THEME.gold } else { THEME.text_dim },
                    1.0,
                    if is_vault && !hover { 0.50 } else { 1.0 },
                    false,
                );
            }
            // `.pieTimer` (`main.js:16722-16730`, `style.css:2277-2289`): `pieFill.png` (18x8 x 48x48)
            if screen.pixels.is_some() {
                if let Some(frac) = pie_timer_frac(g, uid) {
                    let frame = ((frac * 144.0).floor() as usize) % 144;
                    let psx = (frame % 18) as f64 * 48.0;
                    let psy = (frame / 18) as f64 * 48.0;
                    screen.draw_tex_rect(
                        sprites,
                        "pieFill.png",
                        psx,
                        psy,
                        48.0,
                        48.0,
                        ix,
                        iy,
                        icon_w,
                        icon_h,
                        &BlitOpts {
                            alpha_scale: 0.50,
                            ..Default::default()
                        },
                    );
                }
            }
            // `.selectorCorner`: REAL `upgradeSelector.png` badge on Choice Selectors (`style.css:2260-2270`)
            if screen.pixels.is_some()
                && matches!(
                    u.name,
                    "Milk selector" | "Background selector" | "Golden cookie sound selector" | "Jukebox"
                )
            {
                let sw = (crate_w as f64 * 0.22).max(1.0);
                let sh = sw * screen.cell_aspect();
                screen.draw_stretched_tex(
                    sprites,
                    "upgradeSelector.png",
                    cx as f64,
                    (ry + crate_h) as f64 - sh,
                    sw,
                    sh,
                    &BlitOpts::default(),
                );
            }
        }
    }

    if max_scroll > 0 {
        screen.draw_scrollbar(x + w - 1, y, shelf_h, cur_scroll, total_rows, vis_rows);
    }
    screen.pop_clip();
    y + shelf_h
}

/// Render an authentic Cookie Clicker `.price` using the REAL 16x16 `money.png` cookie icon
/// (`style.css:1144-1180`) and crisp Tahoma Bold numerals.
pub fn draw_price(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    x: f64,
    y: f64,
    amount: &str,
    fg: i32,
    w: i32,
) {
    if screen.minimal {
        screen.draw_text(x as i32, y as i32, "●", BRASS, None, 0, 1);
    } else if !screen.draw_real_price_icon(sprites, "money.png", x - 0.15, y) {
        screen.draw_overlay_text(x, y, "*", THEME.gold, 1, 1.0);
    }
    let room = (w - 2).max(1) as usize;
    if let Some(p) = &mut screen.pixels {
        let mut scale = 0.88;
        let cw = p.cw;
        let max_px = room * cw;
        let mut width = p.measure_label(amount, scale, ATTR_SANS);
        if width > max_px && width > 0 {
            scale = (scale * max_px as f64 / width as f64).clamp(0.66, 0.88);
            width = p.measure_label(amount, scale, ATTR_SANS);
        }
        if width > 0 && width <= max_px
            && screen.draw_pixel_label(amount, x + 1.85, y + (1.0 - scale) / 2.0, fg, 1.0, scale, ATTR_SANS)
        {
            return;
        }
    }
    screen.draw_overlay_text(x + 2.0, y, amount, fg, room, 1.0);
}

fn draw_count(
    screen: &mut ScreenBuffer,
    x: i32,
    y: f64,
    w: i32,
    digits: &str,
    bright: bool,
    serif: bool,
) {
    let fg = if bright { 0xffedca } else { 0xd2c2a8 };
    if let Some(p) = &mut screen.pixels {
        let attr = if serif { ATTR_SERIF } else { ATTR_BOLD };
        let (cw, ch) = (p.cw, p.ch);
        for scale in [2.05, 1.75, 1.5, 1.25, 1.0] {
            let width = p.measure_label(digits, scale, attr);
            if width == 0 || width > (w - 1) as usize * cw {
                continue;
            }
            let track_px = if digits.len() > 1 { -1 } else { 0 };
            let eff_w = width.saturating_sub((digits.len().saturating_sub(1)) * (-track_px) as usize);
            let top = y + (3.0 - (ch as f64 * scale).round() / ch as f64) / 2.0;
            let left = (x + w) as f64 - 0.5 - eff_w as f64 / cw as f64;
            // REAL `.product .content .owned` (`style.css:2519-2529`, `main.js:8568`):
            // `<div class="title owned">` — Merriweather-Black `40px`, `opacity: 0.2; color: #000;
            // text-shadow: 0px 0px 8px #fff; letter-spacing: -2.5px;` flattened as a CSS opacity group.
            // On dimmed/unaffordable tiles (`.product { opacity: 0.6 }`), scale opacity accordingly.
            let (ink_col, sh_col, op) = if bright {
                (0x000000, Some(0xffffff), 0.22)
            } else {
                (0x000000, Some(0xffffff), 0.20)
            };
            if screen.draw_pixel_label_styled(digits, left, top, ink_col, sh_col, op, scale, attr, track_px) {
                return;
            }
            break;
        }
    }
    screen.draw_overlay_text(
        (x + w - digits.len() as i32 - 1) as f64,
        y,
        digits,
        fg,
        digits.len().max(1),
        1.0,
    );
}

pub fn render_right_panel(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
) {
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let mouse = state.mouse;

    let minimal = screen.minimal;
    let store_bg = if minimal { THEME.bg_deep } else { 0x0c0c0c };
    screen.fill_rect(x, y, w, h, ' ', THEME.text, Some(store_bg), 0);
    screen.push_clip(x, y, w, h);
    if !minimal && screen.pixels.is_some() {
        // Real `#sectionRight` (`style.css:680-690`): `darkNoise.jpg` darkened by `rgba(0,0,0,0.5)`
        screen.draw_tiled_bg(sprites, "darkNoise.jpg", x, y, w, h, 0, 0, 0.48, None);
    }

    let mut cur_y = y;

    let (crate_w, crate_h) = shelf_item_size(screen, w);
    let cols_per_row = ((w - 1) / crate_w).max(1) as usize;
    if minimal {
        screen.fill_rect(x, y, w, 1, ' ', BRASS, Some(BAND), 0);
        let (toggle, tw) = if w >= 20 {
            (if state.compact_store { "[C] Details" } else { "[C] Compact" }, 13)
        } else { ("[C]", 4) };
        screen.draw_text(x + 1, y, "Store", BRASS, None, ATTR_BOLD, (w - tw - 1).max(0) as usize);
        button(screen, state, x + w - tw, y, tw, toggle,
            ButtonOpts {
                id: "storeCompact".into(), z: 17, fg: Some(SKY),
                on_click: Some(HitAction::ToggleCompactStore),
                ..Default::default()
            },
        );
        cur_y += 1;
    } else if h >= 30 && screen.pixels.is_some() {
        // Real `#storeTitle` (`style.css:2080-2085`): `blackGradientSmallTop.png` + crisp white Merriweather-Black "Store"
        screen.draw_stretched_tex(
            sprites,
            "blackGradientSmallTop.png",
            x as f64,
            y as f64,
            w as f64,
            2.0,
            &BlitOpts::default(),
        );
        caption(screen, x as f64, y as f64 + 0.48, w as f64, "Store", 0xffffff, 1.62, 1.0, !g.prefs.monospace);
        cur_y += 2;
    } else {
        section(screen, x, y, w, "Store", None);
        cur_y += 1;
    }

    let has_checklist = g.has("Inspired checklist");
    let mut toggle_upgrades = Vec::new();
    let mut tech_upgrades = Vec::new();
    let mut vault_upgrades = Vec::new();
    let mut main_upgrades = Vec::new();
    for &uid in &g.upgrades_in_store {
        let u = &UPGRADES[uid];
        if u.pool == Pool::Toggle {
            toggle_upgrades.push(uid);
        } else if u.pool == Pool::Tech {
            tech_upgrades.push(uid);
        } else if has_checklist && g.is_vaulted(uid) {
            vault_upgrades.push(uid);
        } else {
            main_upgrades.push(uid);
        }
    }

    // Keep a full upgrade row, bulk controls and one building reachable. If all
    // categories won't fit, expose their items in the same scrollable shelf.
    let extra_rows = if h < 36 { 1 } else { 2 };
    let shelf_rows = |items: &[usize], open: bool| {
        if open { items.len().div_ceil(cols_per_row).min(extra_rows) as i32 * crate_h } else { 0 }
    };
    let extras = i32::from(!toggle_upgrades.is_empty()) + shelf_rows(&toggle_upgrades, state.switches_expanded)
        + i32::from(!vault_upgrades.is_empty()) + shelf_rows(&vault_upgrades, state.vault_expanded)
        + i32::from(!tech_upgrades.is_empty() || g.research_t > 0.0)
        + i32::from(!tech_upgrades.is_empty()) * crate_h;
    let separate = y + h - cur_y >= extras + crate_h + 6;
    if !separate {
        main_upgrades.extend_from_slice(&toggle_upgrades);
        main_upgrades.extend_from_slice(&tech_upgrades);
        main_upgrades.extend_from_slice(&vault_upgrades);
    }
    if separate && !toggle_upgrades.is_empty() {
        let sw_open = state.switches_expanded;
        let sw_label = format!("{} Switches ({})", if sw_open { 'v' } else { '>' }, toggle_upgrades.len());
        let sw_tip = Some(TooltipSource::Static(format!(
            "<div class=\"name\">Switches ({})</div><div class=\"line\"></div>Click to {} switches, season toggles, and Milk/Background/Chime selectors.",
            toggle_upgrades.len(),
            if sw_open { "collapse" } else { "expand" }
        )));
        if !minimal && screen.pixels.is_some() {
            draw_store_divider_toggle(
                screen,
                state,
                sprites,
                x,
                cur_y,
                w,
                "switchesToggle",
                &sw_label,
                HitAction::ToggleShelfExpand("switches".to_string()),
                sw_tip,
            );
        } else {
            button(
                screen,
                state,
                x,
                cur_y,
                w,
                &sw_label,
                ButtonOpts {
                    id: "switchesToggle".to_string(),
                    z: 16,
                    align_left: true,
                    fg: Some(THEME.cyan),
                    bg: Some(if minimal { THEME.bg_panel_alt } else { 0x1a1612 }),
                    on_click: Some(HitAction::ToggleShelfExpand("switches".to_string())),
                    tooltip: sw_tip,
                    ..Default::default()
                },
            );
        }
        cur_y += 1;
        if sw_open {
            cur_y = render_upgrade_shelf(
                screen,
                state,
                g,
                sprites,
                &toggle_upgrades,
                x,
                cur_y,
                w,
                extra_rows,
                "toggle",
                "switches",
            );
        }
    }

    if separate && (!tech_upgrades.is_empty() || g.research_t > 0.0) {
        let res_label = if g.research_t > 0.0 {
            let time = if minimal { fmt_seconds(g.research_t / GAME_FPS) } else { fmt_time(g, g.research_t) };
            format!("Research ({time})")
        } else {
            format!("Research ({})", tech_upgrades.len())
        };
        if !minimal && screen.pixels.is_some() {
            divider_real(screen, sprites, x, cur_y, w);
            label_left(screen, (x + 1) as f64, cur_y as f64, (w - 2).max(1) as f64, &res_label, 0xf6dab8, 0.88, 1.0, false, true);
        } else {
            let (fg, bg) = if minimal { (THEME.cyan, THEME.bg_panel_alt) } else { (THEME.purple, 0x1a1321) };
            screen.fill_rect(x, cur_y, w, 1, ' ', fg, Some(bg), 0);
            screen.draw_text(x + 1, cur_y, &res_label, fg, Some(bg), ATTR_BOLD, (w - 2).max(1) as usize);
        }
        cur_y += 1;
        if !tech_upgrades.is_empty() {
            cur_y = render_upgrade_shelf(
                screen,
                state,
                g,
                sprites,
                &tech_upgrades,
                x,
                cur_y,
                w,
                1,
                "tech",
                "tech",
            );
        }
    }

    if separate && !vault_upgrades.is_empty() {
        let v_open = state.vault_expanded;
        let v_label = format!("{} Vault ({})", if v_open { 'v' } else { '>' }, vault_upgrades.len());
        let v_tip = Some(TooltipSource::Static(format!(
            "<div class=\"name\">Vault ({})</div><div class=\"line\"></div>Upgrades placed in the vault (Shift-click) are not bought by <b>Buy all upgrades</b>.",
            vault_upgrades.len()
        )));
        if !minimal && screen.pixels.is_some() {
            draw_store_divider_toggle(
                screen,
                state,
                sprites,
                x,
                cur_y,
                w,
                "vaultToggle",
                &v_label,
                HitAction::ToggleShelfExpand("vault".to_string()),
                v_tip,
            );
        } else {
            button(
                screen,
                state,
                x,
                cur_y,
                w,
                &v_label,
                ButtonOpts {
                    id: "vaultToggle".to_string(),
                    z: 16,
                    align_left: true,
                    fg: Some(THEME.text_muted),
                    bg: Some(if minimal { THEME.bg_panel_alt } else { 0x1a1612 }),
                    on_click: Some(HitAction::ToggleShelfExpand("vault".to_string())),
                    tooltip: v_tip,
                    ..Default::default()
                },
            );
        }
        cur_y += 1;
        if v_open {
            cur_y = render_upgrade_shelf(
                screen,
                state,
                g,
                sprites,
                &vault_upgrades,
                x,
                cur_y,
                w,
                extra_rows,
                "vault",
                "vault",
            );
        }
    }

    // Reserve the header, controls and complete product rows even on hover.
    let reserve = if minimal { (h / 3).max(6) } else { 5 };
    let available = main_upgrades.len().div_ceil(cols_per_row)
        .min(((y + h - cur_y - 1 - reserve) / crate_h).max(1) as usize)
        .max(1);
    let collapsed = if minimal { (h as usize / 6).clamp(1, 6).min(available) } else { 1 };
    // REAL `.storeSection` header on top of `panelHorizontal.png` (`style.css:2090-2134`)
    let upg_hdr_bg = if minimal { THEME.bg_deep } else { 0x161210 };
    if minimal || screen.pixels.is_none() {
        screen.fill_rect(x, cur_y, w, 1, ' ', THEME.gold, Some(upg_hdr_bg), 0);
    } else {
        divider_real(screen, sprites, x, cur_y, w);
    }
    let mut hdr_right_x = x + w - 1;
    if main_upgrades.len() > cols_per_row * collapsed {
        let exp_label = if minimal && w < 20 {
            if state.upgrades_expanded { "-" } else { "+" }
        } else if state.upgrades_expanded { "Less" } else { "More" };
        let ew = exp_label.len() as i32 + 2;
        hdr_right_x -= ew;
        button(
            screen,
            state,
            hdr_right_x,
            cur_y,
            ew,
            exp_label,
            ButtonOpts {
                id: "upgradesExpand".to_string(),
                z: 17,
                fg: Some(0xf6dab8),
                bg: Some(if minimal { upg_hdr_bg } else { 0x1a120c }),
                on_click: Some(HitAction::ToggleShelfExpand("upgrades".to_string())),
                ..Default::default()
            },
        );
        hdr_right_x -= 1;
    }
    if has_checklist {
        let bw = if minimal && w < 24 { 4 } else { 9 };
        hdr_right_x -= bw;
        button(
            screen,
            state,
            hdr_right_x,
            cur_y,
            bw,
            if bw == 4 { "All" } else { "Buy all" },
            ButtonOpts {
                id: "storeBuyAll".to_string(),
                z: 17,
                fg: Some(0xf6dab8),
                bg: Some(if minimal { THEME.bg_panel } else { 0x1a120c }),
                on_click: Some(HitAction::StoreBuyAll),
                tooltip: Some(TooltipSource::Static(
                    "<div class=\"name\">Buy all upgrades</div><div class=\"line\"></div>Will <b>instantly purchase</b> every upgrade you can afford, starting from the cheapest one.<br>Upgrades in the <b>vault</b> will not be auto-purchased.<br>You may place an upgrade into the vault by <b>Shift-clicking</b> on it.".to_string(),
                )),
                ..Default::default()
            },
        );
    }
    let header_room = (hdr_right_x - x - 1).max(1);
    let label = if header_room >= 14 {
        format!("Upgrades ({})", main_upgrades.len())
    } else {
        format!("Upg {}", main_upgrades.len())
    };
    let gold = 0xf6dab8;
    if minimal {
        heading(screen, x + 1, cur_y, header_room, &label);
    } else if screen.pixels.is_some() {
        label_left(screen, (x + 1) as f64, cur_y as f64, header_room as f64, &label, gold, 0.88, 1.0, false, true);
    } else {
        screen.draw_overlay_text((x + 1) as f64, cur_y as f64, &label, gold, header_room as usize, 1.0);
    }
    cur_y += 1;

    if main_upgrades.is_empty() {
        if minimal {
            screen.draw_centered(x, cur_y, w, "No upgrades yet", THEME.text_muted, None, 0);
        } else {
            caption(screen, x as f64, cur_y as f64, w as f64, "No upgrades yet", MENU.muted, 1.0, 1.0, false);
        }
        cur_y += 1;
    } else {
        let inside = mouse.x >= x && mouse.x < x + w && mouse.y >= cur_y - 1
            && mouse.y < cur_y + state.shelf_rows.clamp(collapsed, available) as i32 * crate_h
            && !g.prompt_on && state.custom_modal.is_none() && !state.show_help;
        state.shelf_rows = if inside || state.upgrades_expanded { available } else { collapsed };
        let visible_rows = state.shelf_rows;
        cur_y = render_upgrade_shelf(
            screen,
            state,
            g,
            sprites,
            &main_upgrades,
            x,
            cur_y,
            w,
            visible_rows,
            "store",
            "upgrades",
        );
    }

    if minimal {
        let keys = if w >= 20 { "Ctrl ×10  Shift ×100" } else { "Bulk" };
        if w >= 34 {
            screen.draw_text(x + 1, cur_y, "Buildings", BRASS, None, ATTR_BOLD, 9);
            screen.draw_right(x, cur_y, w - 1, keys, THEME.text_muted, None, 0);
        } else {
            screen.draw_centered(x, cur_y, w, keys, THEME.text_muted, Some(store_bg), 0);
        }
    } else {
        // REAL `panelHorizontal.png` + `panelGradientLeft/Right.png` separator above Buildings
        divider_real(screen, sprites, x, cur_y, w);
    }
    cur_y += 1;

    // REAL `#storeBulk` (`style.css:2633-2681`): `darkNoise.jpg` bar with Buy/Sell stacked left
    // (`opacity: 0.5` unselected, glowing bright when selected) and 1 / 10 / 100 across right!
    let stacked = !minimal && h >= 30 && cur_y + 5 <= y + h;
    let bar_h = if stacked { 2 } else { 1 };
    let ctrl_bg = if minimal { THEME.bg_panel_alt } else { 0x161616 };
    if minimal || screen.pixels.is_none() {
        screen.fill_rect(x, cur_y, w, bar_h, ' ', THEME.text, Some(ctrl_bg), 0);
    } else {
        screen.draw_tiled_bg(sprites, "darkNoise.jpg", x, cur_y, w, bar_h, 0, 0, 0.0, None);
    }
    if !minimal && screen.pixels.is_some() {
        let mut bulk_tip = HitRegion::new("storeBulkTip", x, cur_y, w, bar_h, 16);
        bulk_tip.tooltip = Some(TooltipSource::Static(
            "You can also press <b>Ctrl</b> to bulk-buy or sell <b>10</b> of a building at a time, or <b>Shift</b> for <b>100</b>.".to_string(),
        ));
        screen.add_hit(bulk_tip);
    }
    let mode_w = if minimal { (w / 5).clamp(1, 6) } else if stacked { 6 } else { 5 };
    for (i, (label, id, fg, bg)) in [
        ("Buy", "storeBuyMode", 0x66ff66, 0x243822),
        ("Sell", "storeSellMode", 0xff6666, 0x3b1b1b),
    ].into_iter().enumerate() {
        let active = (i == 0) == (g.buy_mode == 1);
        let bx = if stacked { x + 1 } else { x + i as i32 * mode_w };
        let by = if stacked { cur_y + i as i32 } else { cur_y };
        let hot = mouse.y == by && mouse.x >= bx && mouse.x < bx + mode_w;
        if !minimal && screen.pixels.is_some() {
            // REAL `.storePre` / `.storePreButton` (`style.css:2633-2657`):
            // white `#fff` at `opacity: 1.0` when selected/hovered, `0.50` unselected (NOT green/red).
            caption(screen, bx as f64, by as f64, mode_w as f64, label, 0xffffff, 0.90, if active || hot { 1.0 } else { 0.50 }, false);
            let mut hit = HitRegion::new(id, bx, by, mode_w, 1, 17);
            hit.on_click = Some(HitAction::StoreBulk(i as i32));
            screen.add_hit(hit);
        } else {
            let mode_label = if mode_w < 4 { &label[..1] } else { label };
            let fg = if minimal { if i == 0 { MINT } else { CORAL } } else { fg };
            button(screen, state, bx, by, mode_w, mode_label, ButtonOpts {
                id: id.into(), z: 17, active,
                fg: Some(if active { fg } else { THEME.text_muted }),
                bg: Some(if active && !minimal { bg } else { ctrl_bg }),
                on_click: Some(HitAction::StoreBulk(i as i32)),
                ..Default::default()
            });
        }
    }
    let bulks = [("1", 1), ("10", 10), ("100", 100), ("All", -1)];
    let count = if g.buy_mode == -1 { 4 } else { 3 };
    let start = x + if stacked { 8 } else { mode_w * 2 };
    let room = w - (start - x);
    for (i, &(label, val)) in bulks[..count].iter().enumerate() {
        // Keep 1 / 10 / 100 fixed in slots 0..3; `All` is `visibility: hidden` when buying (`main.js:8537`).
        let slots = if minimal { count as i32 } else { 4 };
        let bx = start + room * i as i32 / slots;
        let bw = start + room * (i + 1) as i32 / slots - bx;
        let hot = mouse.y >= cur_y && mouse.y < cur_y + bar_h && mouse.x >= bx && mouse.x < bx + bw;
        let active = g.buy_bulk == val;
        if minimal {
            button(screen, state, bx, cur_y, bw, label, ButtonOpts {
                id: format!("storeBulk-{label}"), z: 17, active,
                fg: Some(if active { SKY } else { THEME.text_muted }),
                on_click: Some(HitAction::StoreBulk(i as i32 + 2)),
                ..Default::default()
            });
            continue;
        }
        let fg = 0xffffff;
        if (hot || active) && screen.pixels.is_none() {
            screen.fill_rect(bx, cur_y, bw, bar_h, ' ', fg, Some(0x262626), 0);
        }
        caption(
            screen,
            bx as f64,
            cur_y as f64 + (bar_h - 1) as f64 / 2.0,
            bw as f64,
            label,
            fg,
            0.96,
            if active || hot { 1.0 } else { 0.50 },
            false,
        );
        let mut hit = HitRegion::new(format!("storeBulk-{label}"), bx, cur_y, bw, bar_h, 17);
        hit.on_click = Some(HitAction::StoreBulk(i as i32 + 2));
        screen.add_hit(hit);
    }
    cur_y += bar_h;

    let visible_buildings = get_visible_store_buildings(g);
    let bld_area_h = (y + h - cur_y).max(0);
    let card_h = if state.compact_store || bld_area_h <= 1 {
        1
    } else if !minimal && bld_area_h >= 9 {
        3
    } else {
        2
    };
    let visible_rows = (bld_area_h / card_h).max(0) as usize;
    let max_bld_scroll = visible_buildings.len().saturating_sub(visible_rows);
    let cur_bld_scroll = state.scroll_get("buildings").min(max_bld_scroll);
    state.scroll_set("buildings", cur_bld_scroll);

    let mut scroll_hit = HitRegion::new("storeBuildingsScroll", x, cur_y, w, bld_area_h, 11);
    scroll_hit.on_wheel = Some(WheelAction::Scroll {
        key: "buildings".to_string(),
        step: 1,
        max: max_bld_scroll,
    });
    screen.add_hit(scroll_hit);

    let needs_bar = visible_buildings.len() > visible_rows;
    let list_w = if needs_bar { w - 1 } else { w };
    let pixel_mode = screen.pixels.is_some();
    let business = g.season == "fools";
    for i in 0..visible_rows {
        let idx = cur_bld_scroll + i;
        if idx >= visible_buildings.len() {
            break;
        }
        let (bid, mystery) = visible_buildings[idx];
        let obj = &g.buildings[bid];
        let def = &BUILDINGS[bid];
        let ry = cur_y + (i as i32) * card_h;
        let hover = mouse.y >= ry && mouse.y < ry + card_h && mouse.x >= x && mouse.x < x + list_w;

        let price = compute_bulk_price(g, bid);
        let mut phit = HitRegion::new(format!("product-{bid}"), x, ry, list_w, card_h, 15);
        phit.on_click = Some(HitAction::BuyBuilding(bid));
        phit.on_right_click = Some(HitAction::SellBuilding(bid));
        phit.tooltip = Some(if mystery {
            TooltipSource::Static(format!(
                "<div class=\"name\">???</div><div class=\"line\"></div>Price: <b>{}</b> cookies<br><small>Earn more cookies to reveal this building.</small>",
                fmt(g, price, 0)
            ))
        } else {
            TooltipSource::Building(bid)
        });
        screen.add_hit(phit);
        if minimal {
            draw_product(screen, g, PanelRect { x, y: ry, w: list_w, h: card_h }, bid, mystery, hover, price);
            continue;
        }
        let can_afford = if g.buy_mode == 1 {
            g.cookies >= price
        } else {
            obj.amount > 0
        };
        let disp_name = if mystery {
            "???".to_string()
        } else {
            building_name(g, bid)
        };
        let mut price_str = fmt(g, price, 0);
        if g.buy_mode != 1 {
            price_str.insert(0, '+');
        }
        let price_color = if can_afford {
            0x66ff66
        } else {
            0xff5959
        };
        let amt_str = if obj.amount > 0 {
            obj.amount.to_string()
        } else {
            String::new()
        };

        if card_h == 3 {
            let selling = g.buy_mode == -1;
            let top_bg = if hover {
                if can_afford { 0x96856e } else { 0x4f4439 }
            } else if can_afford {
                if idx % 2 == 0 { 0x7a6c59 } else { 0x706351 }
            } else if idx % 2 == 0 {
                0x332c25
            } else {
                0x2b251f
            };
            if !pixel_mode {
                screen.fill_rect(x, ry, list_w, 3, ' ', THEME.text_bright, Some(top_bg), 0);
            }

            if let Some(tile) = sprites.get_sprite(
                "storeTile.jpg",
                0,
                (3 - idx % 4) * 64,
                300,
                64,
                list_w as f64,
                3.0,
            ) {
                // REAL `.product` (`style.css:2421, 2448, 2457`): enabled=1.0, disabled=0.6, hover=1.15
                let b_val = (if hover { 1.15 } else { 1.0 }) * (if can_afford { 1.0 } else { 0.60 });
                let opts = BlitOpts {
                    brightness: if pixel_mode { b_val } else { b_val * 0.72 },
                    tint: if selling {
                        Some([210.0, 28.0, 28.0, if hover { 0.28 } else { 0.20 }])
                    } else {
                        None
                    },
                    keep_text: false,
                    ..Default::default()
                };
                screen.blit_sprite(&tile, x as f64, ry as f64, &opts);
            }

            let icon_w = (3.0 / screen.cell_aspect()).round().clamp(4.0, 8.0) as i32;
            // `main.js:8140-8160, 8795-8800`: Business Day uses `[2, me.icon]` / `[3, me.icon]`,
            // while Grandmapocalypse swaps Grandma's unlocked icon across row 2 of `buildings.png`.
            let bld_sp = if !business && !mystery && bid == 1 && g.elder_wrath > 0 {
                let gx = if g.prefs.not_scary { 3 } else { (g.elder_wrath as usize).saturating_sub(1).min(2) };
                sprites.get_sprite("buildings.png", gx * 64, 2 * 64, 64, 64, icon_w as f64, 3.0)
            } else {
                sprites.get_building_icon(def.icon, mystery, icon_w as f64, 3.0, business)
            };
            if let Some(bld_sp) = bld_sp {
                let opts = BlitOpts {
                    brightness: if mystery {
                        0.85
                    } else if can_afford {
                        if hover { 1.15 } else { 1.0 }
                    } else {
                        0.62
                    },
                    ..Default::default()
                };
                screen.blit_sprite(&bld_sp, x as f64, ry as f64, &opts);
            }

            let info_x = x + icon_w + 1;
            let room = list_w - (info_x - x);
            let count_w = if amt_str.is_empty() {
                0
            } else if pixel_mode {
                (amt_str.len() as i32 * 2 + 2).min((room - 13).max(amt_str.len() as i32 + 1))
            } else {
                amt_str.len() as i32 + 2
            };
            let name_w = (room - count_w).max(1);
            let title_y = ry as f64 + if pixel_mode { 0.22 } else { 0.0 };
            let name_fg = if mystery { 0xcebfab } else { THEME.text_bright };

            let mut drew_serif = false;
            if pixel_mode && !g.prefs.monospace {
                let p = screen.pixels.as_mut().unwrap();
                for scale in [1.43, 1.3, 1.15, 1.0, 0.88, 0.76] {
                    let width = p.measure_label(&disp_name, scale, ATTR_SERIF);
                    if width > 0 && width <= name_w as usize * p.cw {
                        drew_serif = screen.draw_pixel_label(
                            &disp_name, info_x as f64, title_y + (1.43 - scale) * 0.5,
                            name_fg, 1.0, scale, ATTR_SERIF,
                        );
                        break;
                    }
                }
            }
            if !drew_serif {
                screen.draw_overlay_text(info_x as f64, title_y, &disp_name, name_fg, name_w as usize, 1.0);
            }
            if !amt_str.is_empty() {
                draw_count(
                    screen,
                    x + list_w - count_w,
                    ry as f64,
                    count_w,
                    &amt_str,
                    can_afford,
                    !g.prefs.monospace,
                );
            }

            let bulk_tag = if g.buy_bulk == -1 {
                " (All)".to_string()
            } else if g.buy_bulk > 1 {
                format!(" ×{}", g.buy_bulk)
            } else {
                String::new()
            };
            draw_price(
                screen,
                sprites,
                info_x as f64,
                ry as f64 + if pixel_mode { 1.61 } else { 1.0 },
                &format!("{price_str}{bulk_tag}"),
                price_color,
                if pixel_mode { name_w } else { room - 1 },
            );
        } else if card_h == 2 {
            let card_bg = if hover {
                if can_afford { 0x8c7c66 } else { 0x473e34 }
            } else if can_afford {
                if idx % 2 == 0 { 0x6e6150 } else { 0x635747 }
            } else if idx % 2 == 0 {
                0x2e2822
            } else {
                0x26211c
            };
            screen.fill_rect(x, ry, list_w, 2, ' ', THEME.text_bright, Some(card_bg), 0);
            let bld_sp = if !business && !mystery && bid == 1 && g.elder_wrath > 0 {
                let gx = if g.prefs.not_scary { 3 } else { (g.elder_wrath as usize).saturating_sub(1).min(2) };
                sprites.get_sprite("buildings.png", gx * 64, 2 * 64, 64, 64, 4.0, 2.0)
            } else {
                sprites.get_building_icon(def.icon, mystery, 4.0, 2.0, business)
            };
            if let Some(bld_sp) = bld_sp {
                let opts = BlitOpts {
                    fallback_bg: Some(card_bg),
                    brightness: if can_afford { 1.0 } else { 0.6 },
                    ..Default::default()
                };
                screen.blit_sprite(&bld_sp, (x + 1) as f64, ry as f64, &opts);
            }
            let info_x = x + 6;
            let count_w = if amt_str.is_empty() { 0 } else { amt_str.len() as i32 + 1 };
            screen.draw_text(
                info_x,
                ry,
                &disp_name,
                THEME.text_bright,
                Some(card_bg),
                ATTR_BOLD,
                (list_w - 7 - count_w).max(4) as usize,
            );
            if !amt_str.is_empty() {
                screen.draw_right(info_x, ry, (list_w - 7).max(3), &amt_str, 0xf0dfb8, Some(card_bg), ATTR_BOLD);
            }
            draw_price(screen, sprites, info_x as f64, (ry + 1) as f64, &price_str, price_color, (list_w - 7).max(4));
        } else {
            let row_bg = if hover {
                0x4a3e30
            } else if can_afford {
                0x362e25
            } else {
                0x1c1814
            };
            screen.fill_rect(x, ry, list_w, 1, ' ', THEME.text, Some(row_bg), 0);
            let right_part = if amt_str.is_empty() {
                price_str.clone()
            } else {
                format!("{price_str} [{amt_str}]")
            };
            let rw = (right_part.len() as i32).min((list_w as f64 * 0.62) as i32);
            let name_w = (list_w - rw - 3).max(4);
            screen.draw_text(
                x + 1,
                ry,
                &disp_name,
                if can_afford { THEME.text_bright } else { THEME.text_muted },
                Some(row_bg),
                if can_afford { ATTR_BOLD } else { 0 },
                name_w as usize,
            );
            screen.draw_right(
                x + 1 + name_w + 1,
                ry,
                (list_w - 3 - name_w).max(4),
                &right_part,
                price_color,
                Some(row_bg),
                0,
            );
        }
    }

    if minimal && !needs_bar && w >= 22 && bld_area_h - visible_buildings.len() as i32 * card_h >= 6 {
        let fy = y + h - 5;
        heading(screen, x + 1, fy, w - 2, "Shortcuts");
        for (i, (action, key)) in [("Buy / sell", "B"), ("Sell one", "Right click"), ("Save", "Ctrl+S"), ("Help", "?")].iter().enumerate() {
            pair(screen, x + 1, fy + i as i32 + 1, w - 2, action, key, SKY);
        }
    }
    if needs_bar {
        screen.draw_scrollbar(
            x + w - 1,
            cur_y,
            bld_area_h,
            cur_bld_scroll,
            visible_buildings.len(),
            visible_rows,
        );
    }

    screen.pop_clip();
}
