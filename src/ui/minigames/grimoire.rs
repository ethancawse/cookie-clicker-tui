use cookie_engine::data::GRIMOIRE_SPELLS;
use cookie_engine::GameState;

use crate::tui::richtext::strip_html;
use crate::tui::screen::{
    BlitOpts, HitAction, HitRegion, ScreenBuffer, TooltipSource, ATTR_BOLD, THEME,
};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::helpers::fmt;
use crate::ui::menu_style::{button, caption, crate_box, crate_icon_size, crate_size, ButtonOpts};
use crate::ui::state::{PanelRect, UiState};

use super::{BLUE, BRASS, CORAL, MINT};

pub fn render_grimoire(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
) {
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let m = &g.grimoire;
    let mouse = state.mouse;

    let minimal = screen.minimal;
    let has_px = !minimal && screen.pixels.is_some();
    let bg = if minimal { THEME.bg_deep } else { 0x121024 };
    let header = if minimal { THEME.bg_panel_alt } else { 0x1f193d };
    screen.fill_rect(x, y, w, h, ' ', THEME.text, Some(bg), 0);
    screen.push_clip(x, y, w, h);
    if has_px {
        // REAL `#grimoireBG` (`minigameGrimoire.js:380`): `shadedBorders.png` over `BGgrimoire.jpg`
        screen.draw_tiled_bg(sprites, "BGgrimoire.jpg", x, y, w, h, 0, 0, 0.16, Some("shadedBorders.png"));
    }

    let mut cur_y = y;

    if has_px {
        screen.paint_rgba_surface(x, cur_y, w, 1, "mgHdrBar", &BlitOpts::default(), |_, _, _, _| [0, 0, 0, 150]);
    } else {
        screen.fill_rect(x, cur_y, w, 1, ' ', THEME.text, Some(header), 0);
    }
    let edge = super::header_controls(screen, state, rect);
    let title = if minimal {
        if w >= 38 {
            format!("Cast {}  Total {}", fmt(g, m.spells_cast as f64, 0), fmt(g, m.spells_cast_total as f64, 0))
        } else {
            String::new()
        }
    } else if w < 38 {
        "Grimoire".to_string()
    } else if has_px {
        format!(
            "Grimoire · Spells cast: {} (total: {})",
            fmt(g, m.spells_cast as f64, 0),
            fmt(g, m.spells_cast_total as f64, 0)
        )
    } else {
        format!(
            "* Grimoire · Spells cast: {} (total: {})",
            fmt(g, m.spells_cast as f64, 0),
            fmt(g, m.spells_cast_total as f64, 0)
        )
    };
    if minimal {
        super::minimal_title(screen, rect, edge, "Grimoire", &title, BRASS);
    } else {
        screen.draw_text(x + 1, cur_y, &title, THEME.purple, if has_px { None } else { Some(header) }, ATTR_BOLD, (edge - x - 1).max(1) as usize);
    }
    cur_y += 1;

    let magic_pct = if m.magic_m > 0.0 { m.magic / m.magic_m } else { 0.0 };
    let regen = m.magic_ps * g.fps;
    let current = m.magic.floor().min(m.magic_m.floor()) as i64;
    let capacity = m.magic_m.floor() as i64;
    let regen_suffix = if w >= 44 && m.magic < m.magic_m {
        format!(" (+{regen:.2}/s)")
    } else {
        String::new()
    };
    let (bar_label, refill_w, refill_label) = if minimal && w >= 44 {
        (format!("Magic {current}/{capacity}{regen_suffix}"), 14, "♦ +100 Magic")
    } else if w < 44 {
        (
            format!("{current}/{capacity} MP"),
            8,
            if has_px { "  +100" } else { "♦ +100" },
        )
    } else {
        (
            format!("Magic: {current} / {capacity}{regen_suffix}"),
            14,
            if has_px { "  +100 Magic" } else { "♦ +100 Magic" },
        )
    };
    let bar_w = (w - refill_w - 3).max(4);
    if has_px {
        // REAL `smallFramed` + `timerBars.png` (128x32) arcane magic meter bar!
        screen.paint_rgba_surface(x + 1, cur_y, bar_w, 1, "magicBarBg", &BlitOpts::default(), |i, j, ww, hh| {
            if j == 0 {
                [0xec, 0xe2, 0xb6, 255]
            } else if j + 1 == hh {
                [0x73, 0x37, 0x26, 255]
            } else if i == 0 {
                [0xdf, 0xbc, 0x9a, 255]
            } else if i + 1 == ww {
                [0x87, 0x55, 0x26, 255]
            } else {
                [16, 12, 28, 220]
            }
        });
        let fill_w = (bar_w as f64 - 0.2) * magic_pct.clamp(0.0, 1.0);
        if fill_w > 0.1 {
            // REAL `timerBars.png` (128x32 = 4x 8px bars): row 3 (`sy=24, sh=8`) is the cyan-blue Magic bar!
            screen.draw_tex_rect(
                sprites,
                "timerBars.png",
                0.0,
                24.0,
                128.0,
                8.0,
                (x + 1) as f64 + 0.1,
                cur_y as f64 + 0.12,
                fill_w,
                0.76,
                &BlitOpts::default(),
            );
        }
        caption(screen, (x + 1) as f64, cur_y as f64, bar_w as f64, &bar_label, 0xffffff, 0.88, 1.0, false);
    } else {
        let (filled, empty) = if minimal { (THEME.bg_button_active, THEME.bg_panel) } else { (0x4f38a8, 0x1d1733) };
        screen.draw_progress_bar(x + 1, cur_y, bar_w, magic_pct, filled, empty);
        screen.draw_centered(x + 1, cur_y, bar_w, &bar_label, THEME.text_bright, None, ATTR_BOLD);
        if minimal && bar_w > bar_label.len() as i32 + 2 {
            screen.set_cell(x + 1, cur_y, '▌', BLUE, None, ATTR_BOLD);
        }
    }
    let mut mhit = HitRegion::new("grimoireMagicBar", x + 1, cur_y, bar_w.max(1), 1, 20);
    mhit.tooltip = Some(TooltipSource::Static(format!(
        "<div class=\"name\">Magic meter</div><div class=\"line\"></div>Current magic: <b>{current} / {capacity}</b> (+{regen:.2}/s)<div class=\"line\"></div>Your maximum amount of magic varies depending on your amount of <b>Wizard towers</b>, and their level.<div class=\"line\"></div>Magic refills over time. The lower your magic meter, the slower it refills."
    )));
    screen.add_hit(mhit);

    let refill_x = x + 2 + bar_w;
    button(
        screen,
        state,
        refill_x,
        cur_y,
        refill_w,
        refill_label,
        ButtonOpts {
            id: "grimoireRefillBtn".into(),
            z: 20,
            fg: Some(if m.magic < m.magic_m && g.can_refill_lump() {
                THEME.lump
            } else {
                THEME.text_dim
            }),
            on_click: Some(HitAction::GrimoireRefillLump),
            tooltip: Some(TooltipSource::GrimoireRefill),
            ..Default::default()
        },
    );
    if has_px {
        screen.draw_real_price_icon(sprites, "sugarLump.png", refill_x as f64 + 0.4, cur_y as f64);
    }
    cur_y += 1;

    let list_h = (y + h - cur_y).max(0);
    let (tile_w, tile_h) = crate_size(screen);
    // REAL `minigameGrimoire.js:388-417`: compact grid of `spellBG.png` arcane cards (hover for full tooltip!)
    let grid_cols = if w >= 54 { 5 } else { 3 };
    let grid_rows = GRIMOIRE_SPELLS.len().div_ceil(grid_cols) as i32;
    if has_px && w >= 34 && list_h >= grid_rows * 4 {
        let card_h = (list_h / grid_rows - 1).clamp(3, 5);
        let card_w = ((w - 2 - (grid_cols as i32 - 1)) / grid_cols as i32).clamp(6, 12);
        let (iw, ih) = crate_icon_size(screen, card_w.min(tile_w + 2), (card_h - 1).max(2));
        let top_pad = ((list_h - grid_rows * (card_h + 1)) / 2).max(0);
        state.scroll_set("grimoire", 0);
        for row_idx in 0..grid_rows as usize {
            let start_i = row_idx * grid_cols;
            let count_in_row = (GRIMOIRE_SPELLS.len().saturating_sub(start_i)).min(grid_cols);
            let row_w = count_in_row as i32 * card_w + (count_in_row as i32 - 1).max(0);
            let row_x = x + (w - row_w) / 2;
            let sy = cur_y + top_pad + row_idx as i32 * (card_h + 1);
            if sy + card_h + 1 > y + h {
                break;
            }
            for c in 0..count_in_row {
                let spell = &GRIMOIRE_SPELLS[start_i + c];
                let id = spell.id as usize;
                let cost = g.grimoire_get_spell_cost(id);
                let can_cast = m.magic >= cost;
                let sx = row_x + c as i32 * (card_w + 1);
                let hover = mouse.x >= sx && mouse.x < sx + card_w && mouse.y >= sy && mouse.y < sy + card_h + 1;
                let col_i = (id % 4) as f64;
                let row_i = if hover && can_cast { 2.0 } else if can_cast { 1.0 } else { 0.0 };
                screen.draw_tex_rect(
                    sprites,
                    "spellBG.png",
                    col_i * 60.0,
                    row_i * 74.0,
                    60.0,
                    74.0,
                    sx as f64,
                    sy as f64,
                    card_w as f64,
                    card_h as f64,
                    &BlitOpts {
                        brightness: if hover { 1.24 } else if can_cast { 1.04 } else { 0.58 },
                        ..Default::default()
                    },
                );
                if let Some(icon) = sprites.get_icon(spell.icon, iw, ih) {
                    screen.blit_sprite(
                        &icon,
                        sx as f64 + (card_w as f64 - iw) / 2.0,
                        sy as f64 + (card_h as f64 - 1.0 - ih) / 2.0 + 0.15,
                        &BlitOpts {
                            brightness: if can_cast { 1.05 } else { 0.5 },
                            ..Default::default()
                        },
                    );
                }
                let cost_str = format!("{}", cost as i64);
                screen.paint_rgba_surface(
                    sx + 1,
                    sy + card_h - 1,
                    (card_w - 2).max(1),
                    1,
                    "grimCostPill",
                    &BlitOpts::default(),
                    |_, _, _, _| [10, 6, 18, 175],
                );
                caption(
                    screen,
                    sx as f64,
                    (sy + card_h - 1) as f64,
                    card_w as f64,
                    &cost_str,
                    if can_cast { 0x66ff99 } else { 0xff6666 },
                    0.82,
                    1.0,
                    false,
                );
                const SHORT_SPELLS: [&str; 9] = [
                    "Baked Goods",
                    "Hand of Fate",
                    "Stretch Time",
                    "Edifice",
                    "Haggler",
                    "Pixies",
                    "Gambler",
                    "Abomination",
                    "Ineptitude",
                ];
                let short_nm = SHORT_SPELLS.get(id).copied().unwrap_or(spell.name);
                caption(
                    screen,
                    sx as f64,
                    (sy + card_h) as f64,
                    card_w as f64,
                    short_nm,
                    if hover { 0xffffff } else if can_cast { 0xece2b6 } else { 0x888888 },
                    0.74,
                    1.0,
                    false,
                );
                let mut hit = HitRegion::new(format!("grimoireSpellBtn-{id}"), sx, sy, card_w, card_h + 1, 22);
                hit.on_click = Some(HitAction::GrimoireCastSpell(id));
                hit.tooltip = Some(TooltipSource::GrimoireSpell(id));
                screen.add_hit(hit);
            }
        }
        screen.pop_clip();
        return;
    }
    let compact_rows = GRIMOIRE_SPELLS.len().div_ceil(2) as i32;
    if !minimal && w < 33 && list_h >= compact_rows * (tile_h + 1) {
        // A tall, narrow spellbook has room for the full set without clipping names.
        let (iw, ih) = crate_icon_size(screen, tile_w, tile_h);
        let start = x + (w - 2 * tile_w - 1) / 2;
        state.scroll_set("grimoire", 0);
        for (i, spell) in GRIMOIRE_SPELLS.iter().enumerate() {
            let id = spell.id as usize;
            let cost = g.grimoire_get_spell_cost(id);
            let sx = if i + 1 == GRIMOIRE_SPELLS.len() && i % 2 == 0 {
                x + (w - tile_w) / 2
            } else {
                start + i as i32 % 2 * (tile_w + 1)
            };
            let sy = cur_y + i as i32 / 2 * (tile_h + 1);
            let hover = mouse.x >= sx && mouse.x < sx + tile_w && mouse.y >= sy && mouse.y <= sy + tile_h;
            let edge = if hover { THEME.text_bright } else if m.magic >= cost { THEME.gold } else { 0x776250 };
            if has_px {
                let col_i = (id % 4) as f64;
                let row_i = if m.magic >= cost { 1.0 } else { 0.0 };
                screen.draw_tex_rect(
                    sprites,
                    "spellBG.png",
                    col_i * 60.0,
                    row_i * 74.0,
                    60.0,
                    74.0,
                    sx as f64,
                    sy as f64,
                    tile_w as f64,
                    tile_h as f64,
                    &BlitOpts {
                        brightness: if hover { 1.25 } else if m.magic >= cost { 1.0 } else { 0.6 },
                        ..Default::default()
                    },
                );
            } else {
                crate_box(screen, sx, sy, tile_w, tile_h, 0x241c45, edge);
            }
            if let Some(icon) = sprites.get_icon(spell.icon, iw, ih) {
                screen.blit_sprite(&icon, sx as f64 + (tile_w as f64 - iw) / 2.0,
                    sy as f64 + (tile_h as f64 - ih) / 2.0, &BlitOpts::default());
            }
            caption(screen, sx as f64, (sy + tile_h) as f64, tile_w as f64,
                &format!("{}", cost as i64), THEME.text_bright, 0.9, 1.0, true);
            let mut hit = HitRegion::new(format!("grimoireSpellBtn-{id}"), sx, sy, tile_w, tile_h + 1, 22);
            hit.on_click = Some(HitAction::GrimoireCastSpell(id));
            hit.tooltip = Some(TooltipSource::GrimoireSpell(id));
            screen.add_hit(hit);
        }
        screen.pop_clip();
        return;
    }
    let cols = if w >= 82 { 2 } else { 1 };
    let col_w = ((w - 2) / cols).max(6);
    let total_rows = GRIMOIRE_SPELLS.len().div_ceil(cols as usize);
    let stride = (list_h / total_rows.max(1) as i32).clamp(1, if col_w < 32 { 2 } else { 4 });
    // Use a spare line for the column key, never at the cost of a spell.
    let spare = list_h - total_rows as i32 * stride;
    let list_h = if minimal && spare > 0 && col_w >= 38 {
        for col in 0..cols {
            let left = x + 1 + col * col_w;
            let right = left + col_w - 1;
            screen.draw_text(left + 2, cur_y, "Spell", THEME.text_muted, None, 0, 5);
            screen.draw_right(right - 12, cur_y, 6, "Cost", BLUE, None, 0);
            screen.draw_right(right - 6, cur_y, 6, "Risk", THEME.text_muted, None, 0);
        }
        cur_y += 1;
        list_h - 1
    } else { list_h };
    let visible = (list_h / stride).max(0) as usize;
    let cur_scroll = super::list_scroll(
        screen, state, PanelRect { x, y: cur_y, w, h: list_h },
        "grimoire", "grimoireScroll", total_rows, visible, 1,
    );
    let icon_h = stride.min(3);
    let icon_w = icon_h * 2;
    let (iw, ih) = super::icon_size(screen, icon_w, icon_h);

    for r in 0..visible {
        let row_idx = cur_scroll + r;
        if row_idx >= total_rows {
            break;
        }
        let ry = cur_y + r as i32 * stride;
        for c in 0..cols as usize {
            let idx = row_idx * cols as usize + c;
            if idx >= GRIMOIRE_SPELLS.len() {
                break;
            }
            let spell = &GRIMOIRE_SPELLS[idx];
            let sid = spell.id as usize;
            let sx = x + 1 + c as i32 * col_w;
            let sw = (col_w - 1).max(6);
            let cost = g.grimoire_get_spell_cost(sid);
            let can_cast = m.magic >= cost;
            let fail_pct = ((g.grimoire_get_fail_chance(sid) * 100.0) - 1e-9).ceil().max(0.0) as i32;
            let hover = mouse.y >= ry && mouse.y < ry + icon_h && mouse.x >= sx && mouse.x < sx + sw;
            let bg = if hover {
                THEME.bg_hover
            } else if minimal {
                if row_idx % 2 == 0 { THEME.bg_panel } else { THEME.bg_panel_alt }
            } else if can_cast {
                0x241c45
            } else {
                0x171429
            };

            let label_x = sx + if minimal { 1 + i32::from(col_w >= 22) } else { icon_w + 2 };
            let text_bg = if has_px { None } else { Some(bg) };
            if has_px {
                // REAL `spellBG.png` (60x74 arcane spell card, `minigameGrimoire.js:388`) behind spell icon
                let col_i = (sid % 4) as f64;
                let row_i = if can_cast { 1.0 } else { 0.0 };
                screen.draw_tex_rect(
                    sprites,
                    "spellBG.png",
                    col_i * 60.0,
                    row_i * 74.0,
                    60.0,
                    74.0,
                    sx as f64,
                    ry as f64,
                    (icon_w + 1) as f64,
                    icon_h as f64,
                    &BlitOpts {
                        brightness: if hover { 1.28 } else if can_cast { 1.05 } else { 0.6 },
                        ..Default::default()
                    },
                );
                let rest_x = sx + icon_w + 1;
                let rest_w = (sw - icon_w - 1).max(1);
                screen.paint_rgba_surface(
                    rest_x,
                    ry,
                    rest_w,
                    icon_h,
                    if hover { "grimRowHov" } else if can_cast { "grimRowOn" } else { "grimRowOff" },
                    &BlitOpts::default(),
                    |_, _, _, _| {
                        if hover { [46, 36, 74, 175] } else if can_cast { [18, 14, 34, 155] } else { [12, 10, 20, 155] }
                    },
                );
            } else {
                screen.fill_rect(sx, ry, sw, icon_h, ' ', THEME.text, Some(bg), 0);
            }
            if minimal {
                let (mark, color) = if hover { ('▌', BRASS) } else if can_cast { ('●', MINT) } else { ('○', THEME.text_muted) };
                screen.set_cell(sx, ry, mark, color, Some(bg), ATTR_BOLD);
            } else if let Some(sp) = sprites.get_icon(spell.icon, iw, ih) {
                screen.blit_sprite(
                    &sp,
                    (sx + 1) as f64 + (icon_w as f64 - iw) / 2.0 - if has_px { 0.5 } else { 0.0 },
                    ry as f64 + (icon_h as f64 - ih) / 2.0,
                    &BlitOpts {
                        fallback_bg: (!has_px).then_some(bg),
                        brightness: if can_cast { 1.08 } else { 0.48 },
                        ..Default::default()
                    },
                );
            }
            let right_str = if !minimal && spell.has_fail {
                format!("{}MP {fail_pct}%!", cost as i64)
            } else {
                format!("{}MP", cost as i64)
            };
            let price_below = icon_h > 1 && col_w < 32;
            let right = sx + sw - i32::from(!minimal);
            let text_w = right - label_x;
            let price_y = ry + i32::from(price_below);
            let risk_w = if !minimal || price_below { 0 }
                else if col_w >= 38 || fail_pct >= 100 { 6 }
                else if spell.has_fail { 5 } else { 0 };
            if minimal && spell.has_fail {
                let risk_fg = if fail_pct > 30 { CORAL } else { BRASS };
                if price_below {
                    let risk = format!("{fail_pct}% risk");
                    screen.draw_text(label_x, price_y, &risk, risk_fg, text_bg, 0, (text_w - 6).max(0) as usize);
                } else {
                    screen.draw_right(right - risk_w, price_y, risk_w, &format!("{fail_pct}%!"), risk_fg, text_bg, 0);
                }
            }
            let price_w = (right_str.len() as i32).min(text_w - 1);
            let name_w = if price_below { text_w } else { text_w - price_w - risk_w - 1 };
            let name = if minimal && spell.name.len() > name_w as usize {
                match spell.key {
                    "conjure baked goods" => "Conjure",
                    "hand of fate" => "Fate",
                    "stretch time" => "Stretch",
                    "spontaneous edifice" => "Edifice",
                    "haggler's charm" => "Haggler",
                    "summon crafty pixies" => "Pixies",
                    "gambler's fever dream" => "Gambler",
                    "resurrect abomination" if name_w < 9 => "Revive",
                    "resurrect abomination" => "Resurrect",
                    "diminish ineptitude" => "Diminish",
                    _ => spell.name,
                }
            } else {
                spell.name
            };
            screen.draw_text(
                label_x,
                ry,
                name,
                if can_cast { THEME.text_bright } else if minimal { THEME.text_muted } else { THEME.text_dim },
                text_bg,
                if can_cast { ATTR_BOLD } else { 0 },
                name_w.max(0) as usize,
            );
            if minimal && icon_h > 1 && !price_below {
                let limit = text_w.max(1) as usize;
                let effect = if spell.desc.len() > limit {
                    match spell.key {
                        "conjure baked goods" => "30m of CpS, up to 15% of bank",
                        "hand of fate" if limit < 48 => "Golden cookie; +15% risk each",
                        "hand of fate" => "Golden cookie; +15% risk per active golden cookie",
                        "stretch time" => "Buff time +10% (up to 5m)",
                        "spontaneous edifice" if limit < 46 => "Free eligible building",
                        "spontaneous edifice" => "Free eligible building (up to twice your bank)",
                        "haggler's charm" => "Upgrades cost 2% less for 1m",
                        "summon crafty pixies" => "Buildings cost 2% less for 1m",
                        "gambler's fever dream" => "Random spell, ½ cost, 2× risk",
                        "resurrect abomination" => "Summon a wrinkler if possible",
                        "diminish ineptitude" => "Backfire risk / 10 for 5m",
                        _ => spell.desc,
                    }
                } else { spell.desc };
                screen.draw_text(label_x, ry + 1, effect, THEME.text_muted, text_bg, 0, limit);
                if icon_h > 2 && spell.has_fail && !spell.fail_desc.is_empty() {
                    screen.set_cell(sx, ry + 2, '!', CORAL, text_bg, ATTR_BOLD);
                    let backfire = if spell.fail_desc.len() > limit {
                        match spell.key {
                            "conjure baked goods" => "15m clot; lose 15m of CpS",
                            "hand of fate" => "Summon a wrath cookie",
                            "stretch time" => "Buff time -20% (up to 10m)",
                            "haggler's charm" => "Upgrades cost 2% more for 1h",
                            "summon crafty pixies" => "Buildings cost 2% more for 1h",
                            "diminish ineptitude" => "Backfire risk × 5 for 10m",
                            _ => spell.fail_desc,
                        }
                    } else { spell.fail_desc };
                    if backfire.contains('<') {
                        screen.draw_text(label_x, ry + 2, &strip_html(backfire), CORAL, text_bg, 0, limit);
                    } else {
                        screen.draw_text(label_x, ry + 2, backfire, CORAL, text_bg, 0, limit);
                    }
                }
            } else if icon_h > 1 && !price_below {
                let info = strip_html(spell.desc).split_whitespace().collect::<Vec<_>>().join(" ");
                screen.draw_text(label_x, ry + 1, &info, THEME.text_muted, text_bg, 0, text_w.max(1) as usize);
                if icon_h > 2 && spell.has_fail && !spell.fail_desc.is_empty() {
                    let bf = strip_html(spell.fail_desc).split_whitespace().collect::<Vec<_>>().join(" ");
                    if !bf.is_empty() {
                        screen.draw_text(label_x, ry + 2, &format!("Backfire - {bf}"), THEME.amber, text_bg, 0, text_w.max(1) as usize);
                    }
                }
            }
            screen.draw_right(
                right - price_w - risk_w,
                price_y,
                price_w,
                &right_str,
                if minimal {
                    if can_cast { BLUE } else { CORAL }
                } else if can_cast {
                    if fail_pct > 30 { THEME.amber } else { THEME.cyan }
                } else {
                    THEME.red
                },
                text_bg,
                0,
            );

            let mut sbtn = HitRegion::new(format!("grimoireSpellBtn-{sid}"), sx, ry, sw, icon_h, 22);
            sbtn.on_click = Some(HitAction::GrimoireCastSpell(sid));
            sbtn.tooltip = Some(TooltipSource::GrimoireSpell(sid));
            screen.add_hit(sbtn);
        }
    }

    screen.pop_clip();
}
