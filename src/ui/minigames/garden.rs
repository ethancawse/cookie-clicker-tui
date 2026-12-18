use cookie_engine::data::{GARDEN_PLANTS, GARDEN_SOILS};
use cookie_engine::GameState;

use crate::tui::screen::{
    display_width, lerp_color, BlitOpts, HitAction, HitRegion, ScreenBuffer, TooltipSource,
    ATTR_BOLD, THEME,
};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::helpers::{fmt, fmt_seconds};
use crate::ui::menu_style::{button, caption, hairline, label_left, ButtonOpts};
use crate::ui::state::{PanelRect, UiState};

use super::{BLUE, BRASS, CORAL, MINT};

// The narrow plot only fits a single letter beside the growth stage.
// Use the same distinct, case-sensitive tags in the seed list.
fn plant_short(key: &str, compact: bool) -> (&'static str, i32) {
    let (tag, short, color) = match key {
        "bakerWheat" => ("W", "Wht", 0xe6c86e),
        "thumbcorn" => ("C", "Crn", 0xf2d45c),
        "cronerice" => ("R", "Rce", 0xc9d48c),
        "gildmillet" => ("G", "Gld", 0xffd94a),
        "clover" => ("c", "Clv", 0x66e066),
        "goldenClover" => ("g", "GCl", 0xffe65c),
        "shimmerlily" => ("S", "Shm", 0xd9f5ff),
        "elderwort" => ("E", "Eld", 0xb8b0ff),
        "bakeberry" => ("B", "Bkb", 0xe05c72),
        "chocoroot" => ("h", "Chc", 0xa66e46),
        "whiteChocoroot" => ("H", "WCh", 0xf0e2c8),
        "whiteMildew" => ("M", "Mld", 0xd4d8de),
        "brownMold" => ("b", "BrM", 0x9e7452),
        "meddleweed" => ("m", "Mdl", 0x6f9653),
        "whiskerbloom" => ("w", "Whk", 0xffe6f2),
        "chimerose" => ("r", "Chm", 0xff85b3),
        "nursetulip" => ("N", "Nrs", 0xff7096),
        "drowsyfern" => ("F", "Drw", 0x5c9e78),
        "wardlichen" => ("L", "Wrd", 0x7cc4a3),
        "keenmoss" => ("K", "Ken", 0x6ee07b),
        "queenbeet" => ("Q", "Qbt", 0xf0a830),
        "queenbeetLump" => ("J", "JQB", 0xff4f7b),
        "duketater" => ("D", "Duk", 0xd99b52),
        "crumbspore" => ("p", "Crm", 0xc79f70),
        "doughshroom" => ("d", "Dgh", 0xe8cfa8),
        "glovemorel" => ("v", "Glv", 0xb88565),
        "cheapcap" => ("a", "Chp", 0xc2a382),
        "foolBolete" => ("f", "Fol", 0xf28549),
        "wrinklegill" => ("l", "Wrk", 0xc95b78),
        "greenRot" => ("t", "GrR", 0x59e680),
        "shriekbulb" => ("s", "Shr", 0xff4747),
        "tidygrass" => ("T", "Tdy", 0x88f279),
        "everdaisy" => ("e", "Evd", 0xfff7ad),
        "ichorpuff" => ("I", "Ich", 0xd4a6ff),
        _ => ("?", "Plt", THEME.green),
    };
    (if compact { tag } else { short }, color)
}

fn render_garden_pixel(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
) {
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let m = &g.garden;
    let farm = &g.buildings[2];
    let mouse = state.mouse;
    let now = g.current_time_ms();
    let ratio = screen.cell_aspect();

    screen.fill_rect(x, y, w, h, ' ', THEME.text, Some(0x1a140d), 0);
    screen.push_clip(x, y, w, h);

    // `#gardenBG`: `shadedBorders.png` over `BGgarden.jpg` (`minigameGarden.js:1596`)
    screen.draw_tiled_bg(sprites, "BGgarden.jpg", x, y, w, h, 0, 0, 0.16, Some("shadedBorders.png"));

    // `.gardenFrozen` inner frost glow (`minigameGarden.js:1598`)
    if m.freeze {
        screen.paint_rgba_surface(x, y, w, h, "gardenFrostGlow", &BlitOpts::default(), |i, j, ww, hh| {
            let d = i.min(ww - 1 - i).min(j).min(hh - 1 - j) as f64;
            let edge_px = (ww.min(hh) as f64 * 0.15).clamp(12.0, 48.0);
            let rim_px = (edge_px * 0.28).max(3.0);
            let t_rim = (1.0 - d / rim_px).clamp(0.0, 1.0).powi(2);
            let t_glow = (1.0 - d / edge_px).clamp(0.0, 1.0).powi(2);
            let a = (t_rim * 185.0 + t_glow * 105.0 * (1.0 - t_rim)).clamp(0.0, 220.0) as u8;
            let r = (255.0 * t_rim + 200.0 * (1.0 - t_rim)).round().clamp(0.0, 255.0) as u8;
            let b = (255.0 * t_rim + 225.0 * (1.0 - t_rim)).round().clamp(0.0, 255.0) as u8;
            [r, 255, b, a]
        });
    }

    // LEFT `.framed` `#gardenPanel` (~39%) + RIGHT `#gardenField` (~60%)
    let panel_w = ((w as f64 * 0.39).round() as i32).clamp(16, (w - 25).max(16));
    let panel_x = x;
    let panel_y = y;
    let panel_h = h;
    let field_x = panel_x + panel_w + 1;
    let field_w = (x + w - field_x).max(24);

    // Keep Expand/Split & Close cleanly tucked at top-right (`minigameGarden.js:1647` plot size fits left of them)
    let edge = super::header_controls(screen, state, rect);
    if farm.level < 9 {
        let lvl = farm.level.clamp(1, 9);
        let size_txt = if edge - field_x >= 38 {
            format!("Plot size: {lvl}/9 (Upgrades with farm level)")
        } else {
            format!("Plot size: {lvl}/9")
        };
        caption(
            screen,
            field_x as f64,
            y as f64,
            (edge - field_x).max(1) as f64,
            &size_txt,
            0xdddddd,
            0.80,
            0.75,
            false,
        );
    }

    // =========================================================================
    // LEFT `.framed` `#gardenPanel`: Tools + Seeds (`minigameGarden.js:1275-1333, 1640-1645`)
    // =========================================================================
    screen.draw_framed_box(sprites, panel_x, panel_y, panel_w, panel_h);
    screen.push_clip(panel_x, panel_y, panel_w, panel_h);
    let ix = panel_x + 1;
    let iw = (panel_w - 2).max(1);
    let top_pad = i32::from(panel_h >= 19);
    let py = panel_y + top_pad;

    caption(screen, ix as f64, py as f64 + 0.1, iw as f64, "Tools", 0xffffff, 0.95, 1.0, true);
    hairline(screen, ix, py + 1, iw);

    let unlocked_seeds: Vec<usize> = (0..GARDEN_PLANTS.len())
        .filter(|&id| m.unlocked_seeds[id])
        .collect();
    let unlocked_count = unlocked_seeds.len();
    let has_sac = unlocked_count >= GARDEN_PLANTS.len() || m.plants_unlocked_n as usize >= GARDEN_PLANTS.len();

    let tools_list = [
        (0usize, 3usize, false, HitAction::Noop, TooltipSource::GardenTool(0)),
        (2usize, 0usize, false, HitAction::GardenHarvestAll, TooltipSource::GardenTool(1)),
        (1usize, 1usize, m.freeze, HitAction::GardenToggleFreeze, TooltipSource::GardenTool(2)),
        (4usize, 2usize, false, HitAction::GardenAskConvert, TooltipSource::GardenTool(3)),
    ];
    let t_count = if has_sac { 4 } else { 3 };
    let tool_h = 2;
    let ideal_tw = ((tool_h as f64 / ratio).round() as i32).max(2);
    let tool_w = ideal_tw.min((iw / t_count).max(2));
    let tool_gap = if iw >= t_count * tool_w + (t_count - 1) { 1 } else { 0 };
    let tools_row_w = t_count * tool_w + (t_count - 1) * tool_gap;
    let tools_x = ix + (iw - tools_row_w).max(0) / 2;
    let tools_y = py + 2;
    let (tool_sp_w, tool_sp_h) = super::icon_size(screen, tool_w, tool_h);

    for (idx, (btn_id, icon_col, is_on, action, tip)) in tools_list.into_iter().take(t_count as usize).enumerate() {
        let tx = tools_x + idx as i32 * (tool_w + tool_gap);
        let hover = mouse.x >= tx && mouse.x < tx + tool_w && mouse.y >= tools_y && mouse.y < tools_y + tool_h;
        if is_on {
            let tw = tool_sp_w * 1.25;
            let th = tool_sp_h * 1.25;
            screen.draw_stretched_tex(
                sprites,
                "selectTarget.png",
                tx as f64 + (tool_w as f64 - tw) * 0.5,
                tools_y as f64 + (tool_h as f64 - th) * 0.5,
                tw,
                th,
                &BlitOpts {
                    alpha_scale: 0.95,
                    ..Default::default()
                },
            );
        }
        if let Some(sp) = sprites.get_garden_plant(35, icon_col, tool_sp_w, tool_sp_h) {
            screen.blit_sprite(
                &sp,
                tx as f64 + (tool_w as f64 - tool_sp_w) * 0.5,
                tools_y as f64 + (tool_h as f64 - tool_sp_h) * 0.5,
                &BlitOpts {
                    brightness: if hover { 1.28 } else { 1.0 },
                    ..Default::default()
                },
            );
        }
        let mut hit = HitRegion::new(format!("gardenToolBtn-{btn_id}"), tx, tools_y, tool_w, tool_h, 22);
        hit.on_click = Some(action);
        hit.tooltip = Some(tip);
        screen.add_hit(hit);
    }

    let seeds_hdr_y = tools_y + tool_h;
    let seeds_title = format!("Seeds ({}/{})", unlocked_count, GARDEN_PLANTS.len());
    caption(screen, ix as f64, seeds_hdr_y as f64 + 0.1, iw as f64, &seeds_title, 0xffffff, 0.95, 1.0, true);
    hairline(screen, ix, seeds_hdr_y + 1, iw);

    let grid_y = seeds_hdr_y + 2;
    let grid_h = (panel_y + panel_h - grid_y - top_pad).max(2);
    let seed_h = 2;
    let seed_w = ((seed_h as f64 / ratio).round() as i32).clamp(2, iw);
    let vis_rows = (grid_h / seed_h).max(1) as usize;
    let cols_full = (iw / seed_w).max(1) as usize;
    let rows_full = unlocked_seeds.len().div_ceil(cols_full);
    // Even a single wide seed must not turn the scrollbar into a harvest target.
    let usable_w = iw - i32::from(rows_full > vis_rows);
    let seed_w = seed_w.min(usable_w);
    let cols = (usable_w / seed_w).max(1) as usize;
    let total_rows = unlocked_seeds.len().div_ceil(cols);
    let cur_scroll = super::list_scroll(
        screen,
        state,
        PanelRect { x: ix, y: grid_y, w: iw, h: grid_h },
        "gardenSeeds",
        "gardenSeedScroll",
        total_rows,
        vis_rows,
        1,
    );
    let grid_row_w = cols as i32 * seed_w;
    let grid_start_x = ix + (usable_w - grid_row_w).max(0) / 2;
    let (seed_sp_w, seed_sp_h) = super::icon_size(screen, seed_w, seed_h);

    for r in 0..vis_rows {
        let row_idx = cur_scroll + r;
        if row_idx >= total_rows {
            break;
        }
        let sy = grid_y + r as i32 * seed_h;
        for c in 0..cols {
            let idx = row_idx * cols + c;
            if idx >= unlocked_seeds.len() {
                break;
            }
            let pid = unlocked_seeds[idx];
            let pl = &GARDEN_PLANTS[pid];
            let sx = grid_start_x + c as i32 * seed_w;
            let hover = mouse.x >= sx && mouse.x < sx + seed_w && mouse.y >= sy && mouse.y < sy + seed_h;
            let is_sel = m.seed_selected == pid as i32;
            let can_plant = g.garden_can_plant(pid);

            if is_sel {
                let tw = seed_sp_w * 1.25;
                let th = seed_sp_h * 1.25;
                screen.draw_stretched_tex(
                    sprites,
                    "selectTarget.png",
                    sx as f64 + (seed_w as f64 - tw) * 0.5,
                    sy as f64 + (seed_h as f64 - th) * 0.5,
                    tw,
                    th,
                    &BlitOpts {
                        alpha_scale: 0.95,
                        ..Default::default()
                    },
                );
            }
            if let Some(sp) = sprites.get_garden_plant(pl.icon as usize, 0, seed_sp_w, seed_sp_h) {
                screen.blit_sprite(
                    &sp,
                    sx as f64 + (seed_w as f64 - seed_sp_w) * 0.5,
                    sy as f64 + (seed_h as f64 - seed_sp_h) * 0.5,
                    &BlitOpts {
                        brightness: if !can_plant {
                            0.35
                        } else if hover {
                            1.30
                        } else {
                            1.0
                        },
                        alpha_scale: if !can_plant { 0.60 } else { 1.0 },
                        ..Default::default()
                    },
                );
            } else {
                let (tag, color) = plant_short(pl.key, seed_w < 3);
                screen.draw_centered(sx, sy, seed_w, tag, if is_sel { THEME.gold } else { color }, None, ATTR_BOLD);
            }
            let mut sbtn = HitRegion::new(format!("gardenSeedBtn-{pid}"), sx, sy, seed_w, seed_h, 22);
            sbtn.on_click = Some(HitAction::GardenClickSeed(pid));
            sbtn.tooltip = Some(TooltipSource::GardenSeed(pid));
            screen.add_hit(sbtn);
        }
    }
    screen.pop_clip(); // `#gardenPanel`

    // =========================================================================
    // RIGHT `#gardenField`: 6x6 `#gardenPlot` + `#gardenSoils` + `#gardenInfo`
    // =========================================================================
    let soil_h = if h >= 17 { 2 } else { 1 };
    let info_h = 2;
    let top_reserve = 1;
    let gap_after_plot = if h >= 22 { 1 } else { 0 };
    let gap_after_soils = if h >= 20 { 1 } else { 0 };
    let avail_plot_h = (h - top_reserve - soil_h - info_h - gap_after_plot - gap_after_soils).max(6);
    let max_th = (avail_plot_h / 6).clamp(1, 5);
    let max_tw = (field_w / 6).clamp(2, 10);

    let mut tile_h = 1;
    let mut tile_w = ((1.0 / ratio).round() as i32).clamp(2, max_tw);
    for cand_h in 2..=max_th {
        let cand_w = (cand_h as f64 / ratio).round() as i32;
        if cand_w <= max_tw {
            tile_h = cand_h;
            tile_w = cand_w.max(2);
        }
    }
    let plot_w = 6 * tile_w;
    let plot_h = 6 * tile_h;
    let total_field_h = plot_h + gap_after_plot + soil_h + gap_after_soils + info_h;
    let field_top = y + top_reserve + ((h - top_reserve - total_field_h).max(0) / 2);
    let plot_x = field_x + (field_w - plot_w).max(0) / 2;
    let plot_y = field_top;

    let (base_sp_w, base_sp_h) = super::icon_size(screen, tile_w, tile_h);
    let plant_sp_w = base_sp_w * 1.15;
    let plant_sp_h = base_sp_h * 1.15;

    for py_i in 0..6usize {
        let ry = plot_y + py_i as i32 * tile_h;
        for px_i in 0..6usize {
            if !g.garden_is_tile_unlocked(px_i, py_i) {
                continue;
            }
            let rx = plot_x + px_i as i32 * tile_w;
            let hover = mouse.x >= rx && mouse.x < rx + tile_w && mouse.y >= ry && mouse.y < ry + tile_h;
            let variant = ((py_i * 6 + px_i) % 4) as f64;
            screen.draw_tex_rect(
                sprites,
                "gardenPlots.png",
                variant * 40.0,
                0.0,
                40.0,
                40.0,
                rx as f64,
                ry as f64,
                tile_w as f64,
                tile_h as f64,
                &BlitOpts {
                    alpha_scale: if hover { 1.0 } else { 0.72 },
                    brightness: if hover { 1.12 } else { 1.0 },
                    tint: if m.freeze {
                        Some([145.0, 215.0, 255.0, 0.35])
                    } else {
                        None
                    },
                    ..Default::default()
                },
            );

            let tile = g.garden_get_tile(px_i as isize, py_i as isize);
            if tile[0] > 0 && ((tile[0] - 1) as usize) < GARDEN_PLANTS.len() {
                let pl = &GARDEN_PLANTS[(tile[0] - 1) as usize];
                let mature_age = g.garden_plant_mature(pl.id as usize);
                let age = tile[1] as f64;
                let stage_col = if age >= mature_age {
                    4
                } else if age >= mature_age * 0.666 {
                    3
                } else if age >= mature_age * 0.333 {
                    2
                } else {
                    1
                };
                let dying = !pl.immortal && (age + (pl.age_tick + pl.age_tick_r).ceil()) >= 100.0;
                if let Some(plant_sp) = sprites.get_garden_plant(pl.icon as usize, stage_col, plant_sp_w, plant_sp_h) {
                    screen.blit_sprite(
                        &plant_sp,
                        rx as f64 + (tile_w as f64 - plant_sp_w) * 0.5,
                        ry as f64 + (tile_h as f64 - plant_sp_h) * 0.5 - tile_h as f64 * 0.16,
                        &BlitOpts {
                            alpha_scale: if dying { 0.5 } else { 1.0 },
                            brightness: if hover { 1.16 } else { 1.0 },
                            tint: if m.freeze {
                                Some([155.0, 220.0, 255.0, 0.32])
                            } else {
                                None
                            },
                            ..Default::default()
                        },
                    );
                }
            } else if hover && m.seed_selected >= 0 {
                if let Some(sel_pl) = GARDEN_PLANTS.get(m.seed_selected as usize) {
                    if let Some(seed_sp) = sprites.get_garden_plant(sel_pl.icon as usize, 0, base_sp_w, base_sp_h) {
                        screen.blit_sprite(
                            &seed_sp,
                            rx as f64 + (tile_w as f64 - base_sp_w) * 0.5,
                            ry as f64 + (tile_h as f64 - base_sp_h) * 0.5,
                            &BlitOpts {
                                alpha_scale: 0.65,
                                brightness: if g.garden_can_plant(sel_pl.id as usize) { 1.15 } else { 0.5 },
                                ..Default::default()
                            },
                        );
                    }
                }
            }

            let mut thit = HitRegion::new(
                format!("gardenTile-{px_i}-{py_i}"),
                rx,
                ry,
                tile_w,
                tile_h,
                22,
            );
            thit.on_click = Some(HitAction::GardenClickTile(px_i, py_i));
            thit.tooltip = Some(TooltipSource::GardenTile(px_i, py_i));
            screen.add_hit(thit);
        }
    }

    // `#gardenSoils`: centered row of 5 real `gardenPlants.png` row 34 icons
    let soils_y = plot_y + plot_h + gap_after_plot;
    let soil_slot_w = ((soil_h as f64 / ratio).round() as i32).clamp(2, (field_w / 5).max(2));
    let soil_gap = if field_w >= 5 * soil_slot_w + 4 { 1 } else { 0 };
    let soils_w = 5 * soil_slot_w + 4 * soil_gap;
    let soils_x = field_x + (field_w - soils_w).max(0) / 2;
    let (soil_sp_w, soil_sp_h) = super::icon_size(screen, soil_slot_w, soil_h);

    for soil in GARDEN_SOILS {
        let unlocked = farm.amount >= soil.req;
        let is_cur = m.soil == soil.id as usize;
        let sx = soils_x + soil.id as i32 * (soil_slot_w + soil_gap);
        let hover = mouse.x >= sx && mouse.x < sx + soil_slot_w && mouse.y >= soils_y && mouse.y < soils_y + soil_h;

        if is_cur {
            let tw = soil_sp_w * 1.25;
            let th = soil_sp_h * 1.25;
            screen.draw_stretched_tex(
                sprites,
                "selectTarget.png",
                sx as f64 + (soil_slot_w as f64 - tw) * 0.5,
                soils_y as f64 + (soil_h as f64 - th) * 0.5,
                tw,
                th,
                &BlitOpts {
                    alpha_scale: 0.95,
                    ..Default::default()
                },
            );
        }
        if let Some(sp) = sprites.get_garden_plant(34, soil.icon as usize, soil_sp_w, soil_sp_h) {
            screen.blit_sprite(
                &sp,
                sx as f64 + (soil_slot_w as f64 - soil_sp_w) * 0.5,
                soils_y as f64 + (soil_h as f64 - soil_sp_h) * 0.5,
                &BlitOpts {
                    brightness: if !unlocked {
                        0.15
                    } else if hover {
                        1.25
                    } else {
                        1.0
                    },
                    ..Default::default()
                },
            );
        }
        let mut hit = HitRegion::new(format!("gardenSoilBtn-{}", soil.id), sx, soils_y, soil_slot_w, soil_h, 22);
        if unlocked {
            hit.on_click = Some(HitAction::GardenSwitchSoil(soil.id as usize));
        }
        hit.tooltip = Some(TooltipSource::GardenSoil(soil.id as usize));
        screen.add_hit(hit);
    }

    // `#gardenInfo` pill (`rgba(0,0,0,0.75)`, rounded) + clickable Sugar Lump `icons.png [29, 14]`
    let info_y = soils_y + soil_h + gap_after_soils;
    let next_tick_sec = ((m.next_step - now) / 1000.0).ceil().max(0.0);
    let soil_lock_sec = ((m.next_soil - now) / 1000.0).ceil().max(0.0);
    let line1 = if m.freeze {
        if field_w >= 38 {
            "Garden is frozen. Unfreeze to resume.".to_string()
        } else {
            "Garden is frozen.".to_string()
        }
    } else {
        format!("Next tick in {}.", fmt_seconds(next_tick_sec))
    };
    let line2 = if soil_lock_sec > 0.0 {
        format!(
            "Harvests: {} ({}) · Soil: {}",
            fmt(g, m.harvests as f64, 0),
            fmt(g, m.harvests_total as f64, 0),
            fmt_seconds(soil_lock_sec)
        )
    } else if field_w >= 38 {
        format!(
            "Mature harvested: {} (total: {})",
            fmt(g, m.harvests as f64, 0),
            fmt(g, m.harvests_total as f64, 0)
        )
    } else {
        format!(
            "Harvests: {} ({})",
            fmt(g, m.harvests as f64, 0),
            fmt(g, m.harvests_total as f64, 0)
        )
    };
    let max_chars = display_width(&line1).max(display_width(&line2)) as i32;
    let pill_w = (max_chars + 6).clamp(22, field_w).min(field_w);
    let pill_x = field_x + (field_w - pill_w).max(0) / 2;

    screen.paint_rgba_surface(pill_x, info_y, pill_w, info_h, "gardenInfoPill", &BlitOpts::default(), |i, j, ww, hh| {
        let r = (hh as f64 * 0.48).min(ww as f64 * 0.48);
        let dx = (r - i as f64).max(r - (ww - 1 - i) as f64).max(0.0);
        let dy = (r - j as f64).max(r - (hh - 1 - j) as f64).max(0.0);
        let dist = dx.hypot(dy);
        if dist <= r {
            let aa = ((r - dist + 0.5).clamp(0.0, 1.0) * 191.0).round() as u8;
            [0, 0, 0, aa]
        } else {
            [0, 0, 0, 0]
        }
    });

    let (lw, lh) = super::icon_size(screen, 4, info_h);
    let lump_hit_w = lw.ceil().max(2.0) as i32;
    let lump_hover = mouse.x >= pill_x && mouse.x < pill_x + lump_hit_w && mouse.y >= info_y && mouse.y < info_y + info_h;
    if let Some(lump_sp) = sprites.get_icon([29, 14], lw, lh) {
        screen.blit_sprite(
            &lump_sp,
            pill_x as f64 + 0.25,
            info_y as f64 + (info_h as f64 - lh) * 0.5,
            &BlitOpts {
                brightness: if lump_hover {
                    1.3
                } else if g.can_refill_lump() {
                    1.05
                } else {
                    0.55
                },
                ..Default::default()
            },
        );
    }
    let mut rhit = HitRegion::new("gardenToolBtn-3", pill_x, info_y, lump_hit_w, info_h, 24);
    rhit.on_click = Some(HitAction::GardenRefillLump);
    rhit.tooltip = Some(TooltipSource::GardenRefill);
    screen.add_hit(rhit);

    let text_x = pill_x as f64 + lw + 0.6;
    let text_w = ((pill_x + pill_w) as f64 - text_x - 0.8).max(4.0);
    label_left(
        screen,
        text_x,
        info_y as f64 + 0.05,
        text_w,
        &line1,
        if m.freeze { THEME.cyan } else { 0xd0d0d0 },
        0.86,
        1.0,
        false,
        false,
    );
    label_left(
        screen,
        text_x,
        info_y as f64 + 1.0,
        text_w,
        &line2,
        0xb8b8b8,
        0.84,
        1.0,
        false,
        false,
    );

    screen.pop_clip();
}

pub fn render_garden(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
) {
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let m = &g.garden;
    let farm = &g.buildings[2];
    let mouse = state.mouse;
    let now = g.current_time_ms();

    let minimal = screen.minimal;
    let has_px = !minimal && screen.pixels.is_some();
    if has_px && w >= 42 && h >= 16 {
        render_garden_pixel(screen, state, g, sprites, rect);
        return;
    }
    let bg = if minimal { THEME.bg_deep } else { 0x1a140d };
    let header = if minimal { THEME.bg_panel_alt } else { 0x1a301e };
    let shelf = if minimal { THEME.bg_deep } else { 0x121e14 };
    screen.fill_rect(x, y, w, h, ' ', THEME.text, Some(bg), 0);
    screen.push_clip(x, y, w, h);
    if has_px {
        // REAL `#gardenBG` (`minigameGarden.js:1596`): `shadedBorders.png` over `BGgarden.jpg`
        screen.draw_tiled_bg(sprites, "BGgarden.jpg", x, y, w, h, 0, 0, 0.20, Some("shadedBorders.png"));
    }

    let mut cur_y = y;

    let next_tick_sec = ((m.next_step - now) / 1000.0).ceil().max(0.0);
    let tick_str = if m.freeze {
        if minimal { "FROZEN" } else { "* FROZEN" }.to_string()
    } else if minimal {
        fmt_seconds(next_tick_sec)
    } else {
        format!("Tick: {}", fmt_seconds(next_tick_sec))
    };
    let plants_n = GARDEN_PLANTS.len();
    let hdr_title = if minimal {
        match w {
            ..38 => String::new(),
            ..46 => format!("Lv.{}  {tick_str}", farm.level),
            ..56 => format!("Lv.{}  {}/{plants_n}  {tick_str}", farm.level, m.plants_unlocked_n),
            _ => format!("Lv.{}  Seeds {}/{plants_n}  Tick {tick_str}", farm.level, m.plants_unlocked_n),
        }
    } else if w < 30 {
        "Garden".to_string()
    } else if w < 48 {
        format!("Garden  {tick_str}")
    } else if w < 66 {
        format!("Garden Lv.{}  {tick_str}  {}/{plants_n}", farm.level, m.plants_unlocked_n)
    } else {
        format!("♣ Garden (Lv.{}) · {tick_str} · Seeds {}/{plants_n}", farm.level, m.plants_unlocked_n)
    };
    if has_px {
        screen.paint_rgba_surface(x, cur_y, w, 1, "mgHdrBar", &BlitOpts::default(), |_, _, _, _| [0, 0, 0, 145]);
    } else {
        screen.fill_rect(x, cur_y, w, 1, ' ', THEME.green, Some(header), 0);
    }
    let edge = super::header_controls(screen, state, rect);
    if minimal {
        let info = if (30..38).contains(&w) { &tick_str } else { &hdr_title };
        super::minimal_title(screen, rect, edge, "Garden", info, if m.freeze { BLUE } else { BRASS });
    } else {
        screen.draw_text(x + 1, cur_y, &hdr_title, if m.freeze { THEME.cyan } else { THEME.green },
            if has_px { None } else { Some(header) }, ATTR_BOLD, (edge - x - 1).max(1) as usize);
    }
    cur_y += 1;

    let mut tx = x + 1;
    let tools = [
        ("Info", THEME.cyan, false, HitAction::Noop, TooltipSource::GardenTool(0)),
        (
            if m.freeze { "* Unfreeze" } else { "* Freeze" },
            if m.freeze { THEME.cyan } else { THEME.text },
            m.freeze,
            HitAction::GardenToggleFreeze,
            TooltipSource::GardenTool(2),
        ),
        ("Harvest All", THEME.gold, false, HitAction::GardenHarvestAll, TooltipSource::GardenTool(1)),
        (
            "♦ Refill",
            if g.can_refill_lump() { THEME.lump } else { THEME.text_dim },
            false,
            HitAction::GardenRefillLump,
            TooltipSource::GardenRefill,
        ),
        ("Sacrifice (+10♦)", THEME.pink, false, HitAction::GardenAskConvert, TooltipSource::GardenTool(3)),
    ];
    let tool_count = if m.plants_unlocked_n as usize >= plants_n { 5 } else { 4 };
    let freeze_label = if m.freeze { "Thaw" } else { "Freeze" };
    let short_labels = ["Info", freeze_label, if w >= 42 { "Harvest" } else { "All" }, if w >= 42 { "Lump" } else { "+1" }, if minimal { "Sac" } else { "Sac." }];
    let padding = if w < 28 { 0 } else if w < 36 { 1 } else { 2 };
    for (i, (label, fg, active, action, tip)) in tools.into_iter().take(tool_count).enumerate() {
        let lbl = if minimal && w >= 50 {
            match i {
                1 => if m.freeze { "Unfreeze" } else { "Freeze" },
                4 if w < 64 => "Sac",
                _ => label,
            }
        } else if w < 68 { short_labels[i] } else { label };
        let fg = if minimal {
            [BLUE, if active { BLUE } else { THEME.text }, BRASS, fg, CORAL][i]
        } else { fg };
        let bw = display_width(lbl) as i32 + padding;
        button(
            screen,
            state,
            tx,
            cur_y,
            bw,
            lbl,
            ButtonOpts {
                id: format!("gardenToolBtn-{i}"),
                z: 20,
                active,
                fg: Some(fg),
                on_click: Some(action),
                tooltip: Some(tip),
                ..Default::default()
            },
        );
        tx += bw + 1;
    }
    if m.seed_selected >= 0 && (m.seed_selected as usize) < GARDEN_PLANTS.len() && tx < x + w - 10 {
        let sel = &GARDEN_PLANTS[m.seed_selected as usize];
        let remaining = x + w - tx - 1;
        let status = if minimal && remaining < sel.name.len() as i32 + 34 {
            if remaining >= sel.name.len() as i32 + 5 {
                format!("{}  Esc", sel.name)
            } else {
                format!("{}  Esc", plant_short(sel.key, false).0)
            }
        } else {
            format!("Planting: {} (Click tile · Esc clear)", sel.name)
        };
        screen.draw_text(
            tx,
            cur_y,
            &status,
            if minimal { BRASS } else { THEME.gold },
            if has_px { None } else { Some(shelf) },
            ATTR_BOLD,
            (x + w - tx - 1).max(1) as usize,
        );
    }
    cur_y += 1;

    let mut sx = x + 1;
    if w >= if minimal { 31 } else { 27 } {
        screen.draw_text(sx, cur_y, "Soil:", THEME.text_muted, if has_px { None } else { Some(shelf) }, 0, 5);
        sx += 6;
    }
    let soil_lock_sec = ((m.next_soil - now) / 1000.0).ceil().max(0.0);
    let soil_w = (x + w - sx) / GARDEN_SOILS.len() as i32 - 1;
    // Leave space for the lock timer before distributing spare cells as padding.
    let soil_room = x + w - sx - if minimal && soil_lock_sec > 0.0 && w >= 41 { 10 } else { 0 };
    let full_soils = minimal && soil_room >= 40;
    let soil_pad = ((soil_room - if full_soils { 40 } else { 25 }) / 5).clamp(0, 2);
    for soil in GARDEN_SOILS {
        let unlocked = farm.amount >= soil.req;
        let is_cur = m.soil == soil.id as usize;
        let label = if full_soils || (!minimal && w >= 62) {
            soil.name
        } else {
            &soil.name[..soil_w.clamp(0, 4) as usize]
        };
        let bw = if minimal { label.len() as i32 + soil_pad } else { (label.len() as i32 + 2).min(soil_w) };
        button(
            screen,
            state,
            sx,
            cur_y,
            bw,
            label,
            ButtonOpts {
                id: format!("gardenSoilBtn-{}", soil.id),
                z: 20,
                active: is_cur,
                disabled: !unlocked,
                fg: Some(if is_cur {
                    if minimal { BRASS } else { THEME.gold }
                } else if unlocked {
                    THEME.text
                } else {
                    THEME.text_dim
                }),
                on_click: if unlocked {
                    Some(HitAction::GardenSwitchSoil(soil.id as usize))
                } else {
                    None
                },
                tooltip: Some(TooltipSource::GardenSoil(soil.id as usize)),
                ..Default::default()
            },
        );
        sx += bw + 1;
    }
    if soil_lock_sec > 0.0 && sx <= x + w - if minimal { 10 } else { 9 } {
        screen.draw_text(
            sx,
            cur_y,
            &format!("({})", fmt_seconds(soil_lock_sec)),
            if minimal { BRASS } else { THEME.amber },
            if has_px { None } else { Some(shelf) },
            0,
            (x + w - sx - 1).max(1) as usize,
        );
    }
    cur_y += 1;

    // Stack the shelf only when there is room for both the plot and a list.
    let body_h = (y + h - cur_y).max(1);
    let stacked = w < 38 && body_h >= if minimal { 12 } else { 15 };
    let plot_h = if stacked { (body_h - 8).max(6) } else { body_h };
    let max_h = (plot_h / 6).clamp(1, 3);
    let max_pitch = ((w - if stacked { 2 } else { 11 }) / 6).clamp(2, 7);
    let (tile_w, tile_h, pitch) = if minimal {
        // Reserve a readable shelf, then let the plot grow with the viewport.
        let shelf_w = if stacked { 2 } else { (w * 2 / 5).clamp(11, 36) };
        let pitch = ((w - shelf_w) / 6).clamp(max_pitch.min(4), 14);
        (pitch, 1, pitch)
    } else {
        let gap = i32::from(max_pitch >= 5);
        let ratio = screen.cell_aspect();
        let tile_w = ((max_h as f64 / ratio).round() as i32).clamp(2, max_pitch - gap);
        let tile_h = ((tile_w as f64 * ratio).round() as i32).clamp(1, max_h);
        (tile_w, tile_h, tile_w + gap)
    };
    let compact_tags = minimal && tile_w < 4;
    let (sp_w, sp_h) = super::icon_size(screen, tile_w, tile_h);
    let grid_w = 6 * pitch;
    let grid_x = if stacked { x + (w - grid_w) / 2 } else { x + 1 };
    // Divide all available rows across six beds, leaving room for the key.
    let grid_h = if minimal { (plot_h - 1).clamp(6, 24) } else { 6 * tile_h };
    let grid_bottom = cur_y + grid_h;
    for py in 0..6usize {
        let ry = cur_y + py as i32 * grid_h / 6;
        let tile_h = cur_y + (py as i32 + 1) * grid_h / 6 - ry;
        let center_y = if minimal { ry + tile_h / 2 } else { ry };
        for px in 0..6usize {
            let rx = grid_x + px as i32 * pitch;
            let unlocked = g.garden_is_tile_unlocked(px, py);
            let tile = g.garden_get_tile(px as isize, py as isize);
            let plant = if tile[0] > 0 && ((tile[0] - 1) as usize) < GARDEN_PLANTS.len() {
                Some(&GARDEN_PLANTS[(tile[0] - 1) as usize])
            } else {
                None
            };
            let age = tile[1] as f64;
            let hover = mouse.x >= rx
                && mouse.x < rx + tile_w
                && mouse.y >= ry
                && mouse.y < ry + tile_h;

            let even = (px + py) % 2 == 0;
            let mut tile_bg = if minimal {
                if !unlocked { bg } else if hover { THEME.bg_active } else if even { THEME.bg_panel } else { THEME.bg_panel_alt }
            } else if !unlocked {
                0x1c1610
            } else if hover {
                0x63472c
            } else if even {
                0x422e1d
            } else {
                0x4f3823
            };
            if m.freeze && !minimal {
                tile_bg = lerp_color(tile_bg, 0x76cdff, if unlocked { 0.46 } else { 0.19 });
            }

            if has_px {
                if unlocked {
                    // REAL `gardenPlots.png` (160x40 = 4 tilled soil variants, `minigameGarden.js:1606`)
                    let variant = ((px * 5 + py * 7) % 4) as f64;
                    screen.draw_tex_rect(
                        sprites,
                        "gardenPlots.png",
                        variant * 40.0,
                        0.0,
                        40.0,
                        40.0,
                        rx as f64,
                        ry as f64,
                        tile_w as f64,
                        tile_h as f64,
                        &BlitOpts {
                            alpha_scale: if hover { 0.98 } else { 0.78 },
                            brightness: if hover { 1.25 } else { 1.0 },
                            tint: if m.freeze {
                                Some([130.0, 210.0, 255.0, 0.42])
                            } else {
                                None
                            },
                            ..Default::default()
                        },
                    );
                } else {
                    screen.paint_rgba_surface(rx, ry, tile_w, tile_h, "gardenLocked", &BlitOpts::default(), |_, _, _, _| {
                        [0, 0, 0, 120]
                    });
                }
            } else {
                screen.fill_rect(rx, ry, tile_w, tile_h, ' ', THEME.text, Some(tile_bg), 0);
            }

            if !unlocked {
                if !has_px {
                    let (mark, fg) = if minimal { ("×", THEME.text_dim) } else { ("░", 0x2b2219) };
                    screen.draw_centered(rx, center_y, tile_w, mark, fg, Some(tile_bg), 0);
                }
            } else if let Some(pl) = plant {
                let mature_age = g.garden_plant_mature(pl.id as usize);
                let mature = age >= mature_age;
                let stage_col = if mature {
                    4
                } else if age >= mature_age * 0.666 {
                    3
                } else if age >= mature_age * 0.333 {
                    2
                } else {
                    1
                };
                if minimal {
                    let (tag, _) = plant_short(pl.key, compact_tags);
                    let (mark, fg) = if pl.weed {
                        ('!', CORAL)
                    } else if pl.immortal {
                        ('I', BLUE)
                    } else {
                        (' ', THEME.text)
                    };
                    let stage = ['1', '2', '3', '*'][stage_col - 1];
                    let stage_fg = if m.freeze { BLUE } else if mature { BRASS } else { MINT };
                    let tag_y = ry + (tile_h - 1) / 2;
                    let tag_x = rx + (tile_w - tag.len() as i32 - 1) / 2;
                    let stage_x = tag_x + tag.len() as i32;
                    screen.draw_text(tag_x, tag_y, tag, fg, Some(tile_bg), if mature { ATTR_BOLD } else { 0 }, tag.len());
                    screen.set_cell(stage_x, tag_y, stage, stage_fg, Some(tile_bg), ATTR_BOLD);
                    if tile_h > 1 {
                        let bar_w = tile_w - i32::from(tile_w >= 6) * 2;
                        let bar_x = rx + (tile_w - bar_w) / 2;
                        let filled = if mature { bar_w } else { (bar_w as f64 * age / mature_age) as i32 };
                        for i in 0..bar_w {
                            let color = if i < filled { stage_fg } else { THEME.border };
                            screen.set_cell(bar_x + i, tag_y + 1, '▄', color, Some(tile_bg), 0);
                        }
                    }
                    if mark != ' ' && stage_x + 1 < rx + tile_w {
                        screen.set_cell(stage_x + 1, tag_y, mark, fg, Some(tile_bg), ATTR_BOLD);
                    }
                } else if let Some(plant_sp) = sprites.get_garden_plant(pl.icon as usize, stage_col, sp_w, sp_h) {
                    screen.blit_sprite(
                        &plant_sp,
                        rx as f64 + (tile_w as f64 - sp_w) / 2.0,
                        ry as f64 + (tile_h as f64 - sp_h) / 2.0,
                        &BlitOpts {
                            fallback_bg: (!has_px).then_some(tile_bg),
                            brightness: if hover {
                                1.18
                            } else if mature {
                                1.0
                            } else {
                                0.78
                            },
                            tint: if m.freeze {
                                Some([145.0, 215.0, 255.0, 0.38])
                            } else {
                                None
                            },
                            ..Default::default()
                        },
                    );
                    if tile_w >= 3 {
                        let mark = if pl.weed {
                            "!"
                        } else if pl.immortal {
                            "I"
                        } else if mature {
                            "*"
                        } else {
                            "."
                        };
                        let mfg = if pl.weed {
                            THEME.red
                        } else if pl.immortal {
                            THEME.cyan
                        } else if mature {
                            THEME.gold
                        } else {
                            THEME.text_muted
                        };
                        screen.draw_overlay_text((rx + tile_w - 1) as f64, ry as f64, mark, mfg, 1, 1.0);
                    }
                } else {
                    let (short, col) = plant_short(pl.key, false);
                    screen.draw_text(
                        rx,
                        ry,
                        short,
                        if mature { col } else { THEME.text },
                        Some(tile_bg),
                        if mature { ATTR_BOLD } else { 0 },
                        tile_w as usize,
                    );
                }
            } else if has_px {
                if m.seed_selected >= 0 {
                    screen.draw_overlay_text(
                        rx as f64 + (tile_w as f64 - 1.0) * 0.5,
                        ry as f64 + (tile_h as f64 - 1.0) * 0.5,
                        "+",
                        THEME.green,
                        1,
                        if hover { 1.0 } else { 0.65 },
                    );
                }
            } else {
                screen.draw_centered(
                    rx,
                    center_y,
                    tile_w,
                    if m.seed_selected >= 0 { "+" } else { "·" },
                    if minimal {
                        if hover { BRASS } else if m.freeze { BLUE } else if m.seed_selected >= 0 { MINT } else { THEME.text_muted }
                    } else if m.seed_selected >= 0 { THEME.green } else { 0x6b4f35 },
                    Some(tile_bg),
                    0,
                );
            }

            if unlocked {
                let mut thit = HitRegion::new(
                    format!("gardenTile-{px}-{py}"),
                    rx,
                    ry,
                    tile_w,
                    tile_h,
                    22,
                );
                thit.on_click = Some(HitAction::GardenClickTile(px, py));
                thit.tooltip = Some(TooltipSource::GardenTile(px, py));
                screen.add_hit(thit);
            }
        }
    }

    if !has_px && grid_bottom < y + h {
        let legend = if minimal {
            match grid_w {
                42.. => "1-3 Growing  * Mature  ! Weed  I Immortal",
                30.. => "1-3 * Mature ! Weed I Immortal",
                24.. => "1-3 * Ripe ! Weed I Imm.",
                _ => "1-3 * Mature",
            }
        } else if grid_w >= 36 {
            ". Young * Mature ! Weed I Immortal"
        } else if grid_w >= 30 {
            ". Bud * Ripe ! Weed I Immortal"
        } else {
            ". Bud * Ripe"
        };
        screen.draw_text(grid_x, grid_bottom, legend, THEME.text_muted, None, 0, grid_w.max(1) as usize);
        if minimal {
            for (i, ch) in legend.chars().enumerate() {
                let fg = match ch {
                    '*' => BRASS,
                    '!' => CORAL,
                    'I' if legend.as_bytes().get(i + 1) == Some(&b' ') => BLUE,
                    '1' | '3' => MINT,
                    _ => continue,
                };
                screen.set_cell(grid_x + i as i32, grid_bottom, ch, fg, None, ATTR_BOLD);
            }
        }
    }

    let (seed_x, seed_y) = if stacked {
        (x + 1, grid_bottom + 1)
    } else {
        let separator = grid_x + grid_w;
        if !has_px {
            screen.draw_v_line(separator, cur_y, body_h, THEME.border, Some(shelf), '│');
        }
        (separator + 1, cur_y)
    };
    let seed_w = x + w - seed_x;
    if has_px {
        screen.paint_rgba_surface(seed_x, seed_y, seed_w, (y + h - seed_y).max(1), "gardenSeedPane", &BlitOpts::default(), |i, _, _, _| {
            if i == 0 { [255, 255, 255, 35] } else { [0, 0, 0, 125] }
        });
    }
    {
        let compact = minimal && w < 30 && seed_w < 20;
        let heading = if compact {
            tick_str.as_str()
        } else if m.seed_selected >= 0 {
            "Planting"
        } else {
            "Seeds"
        };
        let heading_fg = if !minimal { THEME.gold } else if compact { BLUE } else { BRASS };
        screen.draw_text(seed_x + i32::from(has_px), seed_y, heading, heading_fg,
            if has_px { None } else { Some(shelf) }, ATTR_BOLD, (seed_w - 1).max(1) as usize);
        if w < 30 && seed_w >= 20 {
            screen.draw_right(seed_x + 8, seed_y, seed_w - 9, &tick_str, if minimal { BLUE } else { THEME.green }, if has_px { None } else { Some(shelf) }, 0);
        } else if minimal && seed_w >= 13 {
            if let Some(seed) = GARDEN_PLANTS.get(m.seed_selected as usize) {
                let name = if seed.name.len() as i32 + 9 <= seed_w { seed.name } else { plant_short(seed.key, compact_tags).0 };
                screen.draw_right(seed_x + 9, seed_y, seed_w - 9, name, BLUE, Some(shelf), ATTR_BOLD);
            } else {
                let count = format!("{}/{plants_n}", m.plants_unlocked_n);
                screen.draw_right(seed_x + 6, seed_y, seed_w - 7, &count, BLUE, Some(shelf), 0);
            }
        }
        let list_y = seed_y + 1;
        let list_h = (y + h - list_y).max(0) as usize;
        let unlocked_seeds: Vec<usize> = (0..GARDEN_PLANTS.len())
            .filter(|&id| m.unlocked_seeds[id])
            .collect();
        let locked_count = GARDEN_PLANTS.len().saturating_sub(unlocked_seeds.len());
        let cur_scroll = super::list_scroll(
            screen, state, PanelRect { x: seed_x, y: list_y, w: seed_w, h: list_h as i32 },
            "gardenSeeds", "gardenSeedScroll", unlocked_seeds.len(), list_h, 2,
        );

        let sw = if unlocked_seeds.len() > list_h { seed_w - 1 } else { seed_w };
        for i in 0..list_h {
            let idx = cur_scroll + i;
            if idx >= unlocked_seeds.len() {
                if idx == unlocked_seeds.len() && locked_count > 0 {
                    let msg = if sw < 24 {
                        format!("{locked_count} locked")
                    } else {
                        format!("({locked_count} undiscovered seeds)")
                    };
                    screen.draw_text(seed_x + i32::from(has_px), list_y + i as i32, &msg, THEME.text_dim, if has_px { None } else { Some(shelf) }, 0, sw as usize);
                }
                break;
            }
            let pid = unlocked_seeds[idx];
            let pl = &GARDEN_PLANTS[pid];
            let ry = list_y + i as i32;
            let is_sel = m.seed_selected == pid as i32;
            let can_plant = g.garden_can_plant(pid);
            let hover = mouse.y == ry && mouse.x >= seed_x && mouse.x < seed_x + sw;
            let bg = if is_sel {
                THEME.bg_active
            } else if hover {
                THEME.bg_hover
            } else if minimal {
                if i % 2 == 0 { THEME.bg_panel } else { THEME.bg_panel_alt }
            } else if i % 2 == 0 {
                0x17261a
            } else {
                0x132116
            };
            let (short, col) = plant_short(pl.key, compact_tags);
            let attr = if is_sel { ATTR_BOLD } else { 0 };
            let text_bg = if has_px { None } else { Some(bg) };
            if has_px {
                if is_sel || hover {
                    screen.paint_rgba_surface(seed_x, ry, sw, 1, if is_sel { "seedSel" } else { "seedHov" }, &BlitOpts::default(), |_, _, _, _| {
                        if is_sel { [70, 120, 55, 130] } else { [255, 255, 255, 28] }
                    });
                }
            } else {
                screen.fill_rect(seed_x, ry, sw, 1, ' ', THEME.text, Some(bg), 0);
            }
            let cursor = if !is_sel { ' ' } else if minimal { '▌' } else { '>' };
            screen.set_cell(seed_x, ry, cursor, if minimal { BRASS } else { THEME.gold }, text_bg, attr);
            let (name_x, show_cost) = if minimal {
                let fg = if is_sel { BRASS } else if can_plant { MINT } else { THEME.text_muted };
                screen.draw_text(seed_x + 1, ry, short, fg, Some(bg), ATTR_BOLD, short.len());
                (seed_x + short.len() as i32 + 2, sw >= 24)
            } else if let Some(seed_sp) = sprites.get_garden_plant(pl.icon as usize, 0, 2.0, 1.0) {
                screen.blit_sprite(
                    &seed_sp,
                    (seed_x + 1) as f64,
                    ry as f64,
                    &BlitOpts {
                        fallback_bg: (!has_px).then_some(bg),
                        brightness: if can_plant {
                            if hover { 1.2 } else { 1.0 }
                        } else {
                            0.45
                        },
                        ..Default::default()
                    },
                );
                (seed_x + 4, sw >= 28)
            } else {
                screen.set_cell(seed_x + 1, ry, 'o', if can_plant { col } else { THEME.text_dim }, text_bg, attr);
                (seed_x + 3, sw >= 24)
            };
            let mut name_w = seed_x + sw - name_x;
            if show_cost {
                let cost = fmt(g, g.garden_get_cost(pid), 0);
                let cw = (cost.len() as i32 + 1).min(11);
                name_w -= cw + 1;
                let cost_fg = if minimal {
                    if can_plant { BRASS } else { CORAL }
                } else if can_plant { THEME.green } else { THEME.red };
                screen.draw_right(seed_x + sw - cw, ry, cw, &cost, cost_fg, text_bg, 0);
            }
            let fg = if minimal {
                if can_plant { THEME.text } else { THEME.text_muted }
            } else if can_plant {
                col
            } else {
                THEME.text_dim
            };
            // Minimal already shows a unique tag. Don't rely on a clipped name
            // alone to distinguish e.g. White mildew from White chocoroot.
            let name = if !minimal && display_width(pl.name) as i32 > name_w { short } else { pl.name };
            screen.draw_text(name_x, ry, name, fg, text_bg, attr, name_w.max(0) as usize);

            let mut sbtn = HitRegion::new(format!("gardenSeedBtn-{pid}"), seed_x, ry, sw, 1, 22);
            sbtn.on_click = Some(HitAction::GardenClickSeed(pid));
            sbtn.tooltip = Some(TooltipSource::GardenSeed(pid));
            screen.add_hit(sbtn);
        }

    }

    screen.pop_clip();
}
