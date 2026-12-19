use cookie_engine::data::PANTHEON_GODS;
use cookie_engine::state::now_ms;
use cookie_engine::GameState;

use crate::tui::screen::{
    BlitOpts, HitAction, HitRegion, ScreenBuffer, TooltipSource, ATTR_BOLD, THEME,
};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::helpers::fmt_seconds;
use crate::ui::menu_style::{button, ButtonOpts};
use crate::ui::state::{PanelRect, UiState};

use super::{BLUE, BRASS, CORAL, MINT};

const SLOT_COLORS: [i32; 3] = [0x7ceeff, 0xff6b8a, 0x6ee68a];
const GEM_COLORS: [i32; 3] = [BLUE, CORAL, MINT];
const SLOT_NAMES: [&str; 3] = ["Diamond", "Ruby", "Jade"];

pub fn swap_remaining_sec(g: &GameState, now: f64) -> f64 {
    let m = &g.pantheon;
    if m.swaps >= 3 {
        return 0.0;
    }
    const HOURS: [f64; 3] = [16.0, 4.0, 1.0];
    let hours = HOURS[(m.swaps as usize).min(2)];
    ((m.swap_t + hours * 3_600_000.0 - now) / 1000.0).ceil().max(0.0)
}

/// The dragged spirit in Classic and Minimal modes; Full mode draws it inside
/// the Pantheon panel (`#templeDrag`).
pub fn render_drag_ghost(screen: &mut ScreenBuffer, state: &UiState, sprites: &mut SpriteAtlas) {
    let Some(gid) = state.dragging_god_id else {
        return;
    };
    if crate::ui::css::Css::of(screen).is_some() {
        return;
    }
    let Some(spirit) = PANTHEON_GODS.get(gid) else {
        return;
    };
    if screen.minimal {
        let name = spirit.name.split(',').next().unwrap_or(spirit.name);
        let x = (state.mouse.x + 1).min(screen.width as i32 - name.len() as i32);
        let y = if state.mouse.y > 0 { state.mouse.y - 1 } else { 1 };
        screen.draw_text(x, y, name, BRASS, Some(THEME.bg_active), ATTR_BOLD, name.len());
        return;
    }
    let (w, h) = super::icon_size(screen, 6, 3);
    let x = (state.mouse.x as f64 - w / 2.0).clamp(0.0, (screen.width as f64 - w).max(0.0));
    let y = (state.mouse.y as f64 - h / 2.0).clamp(0.0, (screen.height as f64 - h).max(0.0));
    if let Some(sp) = sprites.get_icon(spirit.icon, w, h) {
        screen.blit_sprite(
            &sp,
            x,
            y,
            &BlitOpts {
                brightness: 1.35,
                alpha_scale: 0.9,
                ..Default::default()
            },
        );
    }
}

pub fn render_pantheon(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    rect: PanelRect,
) {
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let m = &g.pantheon;
    let mouse = state.mouse;

    let minimal = screen.minimal;
    let has_px = !minimal && screen.pixels.is_some();
    let bg = if minimal { THEME.bg_deep } else { 0x1a1410 };
    let header = if minimal { THEME.bg_panel_alt } else { 0x261d33 };
    screen.fill_rect(x, y, w, h, ' ', THEME.text, Some(bg), 0);
    screen.push_clip(x, y, w, h);
    if has_px {
        // REAL `#templeBG` (`minigamePantheon.js:230`): `shadedBorders.png` over `BGpantheon.jpg`
        screen.draw_tiled_bg(sprites, "BGpantheon.jpg", x, y, w, h, 0, 0, 0.20, Some("shadedBorders.png"));
    }

    let mut cur_y = y;

    if has_px {
        screen.paint_rgba_surface(x, cur_y, w, 1, "mgHdrBar", &BlitOpts::default(), |_, _, _, _| [0, 0, 0, 150]);
    } else {
        screen.fill_rect(x, cur_y, w, 1, ' ', THEME.text, Some(header), 0);
    }
    let edge = super::header_controls(screen, state, rect);
    let refill_w = if w < 46 { 4 } else { 10 };
    let refill_x = edge - refill_w;
    let title_w = (refill_x - x - 2).max(1) as usize;
    let mut hdr = if minimal && title_w >= 28 {
        format!("Swaps {}/3", m.swaps)
    } else if !minimal && w >= 52 {
        format!("Pantheon   {}/3", m.swaps)
    } else {
        format!("{}/3", m.swaps)
    };
    if m.swaps < 3 && title_w >= hdr.len() + 5 {
        let remaining = fmt_seconds(swap_remaining_sec(g, now_ms()));
        hdr.push_str(" +");
        if !minimal || title_w >= hdr.len() + remaining.len() {
            hdr.push_str(&remaining);
        } else {
            hdr.push_str(remaining.split_whitespace().next().unwrap_or_default());
        }
    }
    if minimal {
        super::minimal_title(screen, rect, refill_x - 1, "Pantheon", &hdr, if m.swaps == 0 { CORAL } else { BRASS });
    } else {
        screen.draw_text(x + 1, cur_y, &hdr, THEME.gold, if has_px { None } else { Some(header) }, ATTR_BOLD, title_w);
    }
    if refill_x > x + 2 {
        let mut shit = HitRegion::new("pantheonSwapsInfo", x + 1, cur_y, (refill_x - x - 2).max(1), 1, 20);
        shit.tooltip = Some(TooltipSource::Static(
            "<div style=\"padding:8px;width:320px;font-size:11px;text-align:center;\">Each time you slot a spirit, you use up one worship swap.<div class=\"line\"></div>If you have 2 swaps left, the next one will refill after 1 hour.<br>If you have 1 swap left, the next one will refill after 4 hours.<br>If you have 0 swaps left, you will get one after 16 hours.<div class=\"line\"></div>Unslotting a spirit costs no swaps.</div>".to_string()
        ));
        screen.add_hit(shit);
    }
    let refill_lbl = if w < 46 {
        "+1"
    } else if has_px {
        "  Refill"
    } else {
        "♦ Refill"
    };
    button(
        screen, state, refill_x, cur_y, refill_w, refill_lbl,
        ButtonOpts {
            id: "pantheonRefill".into(),
            z: 20,
            fg: Some(if m.swaps < 3 && g.can_refill_lump() { THEME.lump } else { THEME.text_dim }),
            on_click: Some(HitAction::PantheonRefillLump),
            tooltip: Some(TooltipSource::PantheonRefill),
            ..Default::default()
        },
    );
    if has_px && w >= 46 {
        screen.draw_real_price_icon(sprites, "sugarLump.png", refill_x as f64 + 0.5, cur_y as f64);
    }
    cur_y += 1;

    let drag_god = state.dragging_god_id.and_then(|id| PANTHEON_GODS.get(id));
    let sel_god = drag_god.or_else(|| state.selected_god_id.and_then(|id| PANTHEON_GODS.get(id)));
    if minimal || sel_god.is_some() {
        let hint = if minimal {
            if let Some(god) = sel_god {
                let name = god.name.split(',').next().unwrap_or(god.name);
                if drag_god.is_some() && w >= 50 {
                    format!("Drop {name} in a slot or outside to unslot")
                } else if drag_god.is_none() && w >= 42 {
                    format!("Click slot for {name}  ·  Esc cancel")
                } else if w >= 25 {
                    let action = if drag_god.is_some() { "Drop" } else { "Place" };
                    format!("{action} {name} in slot")
                } else {
                    format!("{name} to slot")
                }
            } else if w >= 54 {
                "Drag or click to slot  ·  Right-click to unslot".to_string()
            } else {
                "Drag or click to slot".to_string()
            }
        } else if let Some(dg) = drag_god {
            format!("Dragging: {} — release over Diamond / Ruby / Jade to slot (outside to unslot)", dg.name)
        } else if let Some(sg) = sel_god {
            format!("Selected: {} — click a socket below to place it (or Esc to cancel)", sg.name)
        } else {
            "Drag a spirit to a slot or select one and click a slot.".to_string()
        };
        screen.draw_text(
            x + 1,
            cur_y,
            &hint,
            if minimal && sel_god.is_some() { BRASS } else if sel_god.is_some() { THEME.gold } else { THEME.text_muted },
            if has_px { None } else { Some(if minimal { bg } else { 0x18131f }) },
            if sel_god.is_some() { ATTR_BOLD } else { 0 },
            (w - 2).max(4) as usize,
        );
        cur_y += 1;
    }

    let inset = i32::from(!minimal || w >= 31);
    let slot_box_w = (w - 2 * inset - 2) / 3;
    let slot_h = if minimal { 2 } else { 4 };
    for s in 0..3usize {
        let sx = x + inset + s as i32 * (slot_box_w + 1);
        let sw = if s == 2 { (x + w - inset - sx).max(6) } else { slot_box_w };
        let god_id = m.slot[s];
        let god = if god_id >= 0 { PANTHEON_GODS.get(god_id as usize) } else { None };
        let hover = mouse.x >= sx && mouse.x < sx + sw && mouse.y >= cur_y && mouse.y < cur_y + slot_h;
        let gname = god
            .map(|gd| gd.name.split(',').next().unwrap_or(gd.name))
            .unwrap_or("Empty");
        let is_dragging_this = drag_god.is_some_and(|d| d.id as i32 == god_id);
        if minimal {
            let gem = GEM_COLORS[s];
            let target = sel_god.is_some() && !is_dragging_this;
            let top = if hover { THEME.bg_active } else if target { THEME.bg_hover } else { THEME.bg_panel_alt };
            let base = if hover { THEME.bg_hover } else { THEME.bg_panel };
            let title = if sw < SLOT_NAMES[s].len() as i32 { &SLOT_NAMES[s][..3] } else { SLOT_NAMES[s] };
            let fg = if is_dragging_this { THEME.text_dim } else if god.is_none() { THEME.text_muted } else { THEME.text };
            screen.draw_h_line(sx, cur_y, sw, gem, Some(top), ' ');
            screen.draw_h_line(sx, cur_y + 1, sw, fg, Some(base), ' ');
            let badge = sw >= title.len() as i32 + 2;
            let title_x = sx + (sw - title.len() as i32) / 2 + i32::from(badge);
            if badge {
                screen.set_cell(title_x - 2, cur_y, '◆', gem, Some(top), ATTR_BOLD);
            }
            screen.draw_text(title_x, cur_y, title, if hover { BRASS } else { gem }, Some(top), ATTR_BOLD, title.len());
            let occupant = if god.is_none() && target { if drag_god.is_some() { "Drop" } else { "Place" } } else { gname };
            screen.draw_centered(sx, cur_y + 1, sw, occupant, if target && god.is_none() { BRASS } else { fg }, Some(base), 0);
        } else {
            let border_col = if hover { THEME.gold } else { SLOT_COLORS[s] };
            let sock_bg = if hover { 0x33281d } else { 0x241c15 };
            let slot_title = if sw < 12 {
                SLOT_NAMES[s][..3].to_string()
            } else if sw >= 16 && g.has_aura("Supreme Intellect") && s > 0 {
                format!("{} (→{})", SLOT_NAMES[s], &SLOT_NAMES[s - 1][..3])
            } else {
                SLOT_NAMES[s].to_string()
            };
            let slot_tbg = if has_px { None } else { Some(sock_bg) };
            if has_px {
                // REAL temple slot socket: `frameBorder.png` + `darkNoise.jpg` + `shadedBordersSoft.png`
                screen.draw_framed_box(sprites, sx, cur_y, sw, slot_h);
                if hover || sel_god.is_some() {
                    // REAL `selectTarget.png` highlight reticle when targeting a slot
                    let t_sz = (slot_h as f64 - 0.8).max(2.0);
                    let tw = t_sz * 2.0;
                    screen.draw_stretched_tex(
                        sprites,
                        "selectTarget.png",
                        sx as f64 + if sw < 14 { (sw as f64 - tw) / 2.0 } else { 0.8 },
                        cur_y as f64 + (slot_h as f64 - t_sz) / 2.0,
                        tw,
                        t_sz,
                        &BlitOpts {
                            additive: true,
                            alpha_scale: if hover { 0.85 } else { 0.45 },
                            ..Default::default()
                        },
                    );
                }
                screen.draw_text(sx + 1, cur_y, &slot_title, if hover { THEME.gold } else { SLOT_COLORS[s] }, None, ATTR_BOLD, (sw - 2).max(1) as usize);
            } else {
                screen.draw_box(sx, cur_y, sw, slot_h, border_col, sock_bg, god.is_some(), Some(&slot_title), SLOT_COLORS[s]);
            }

            let (iw, ih) = super::icon_size(screen, 4, slot_h - 2);
            let gem_sx = 1104 + if s == 1 { 24 } else { 0 };
            let gem_sy = 720 + if s == 2 { 24 } else { 0 };
            if let Some(gd) = god {
                if let Some(sp) = sprites.get_icon(gd.icon, iw, ih) {
                    let ix = sx as f64 + if sw < 14 { (sw as f64 - iw) / 2.0 } else { 1.0 };
                    screen.blit_sprite(
                        &sp,
                        ix,
                        cur_y as f64 + (slot_h as f64 - ih) / 2.0,
                        &BlitOpts {
                            brightness: if hover { 1.4 } else { 1.0 },
                            alpha_scale: if is_dragging_this { 0.4 } else { 1.0 },
                            ..Default::default()
                        },
                    );
                }
                // Always display the Diamond/Ruby/Jade gem badge (`minigamePantheon.js:383`)
                if has_px && sw >= 10 {
                    if let Some(gem_sp) = sprites.get_sprite("icons.png", gem_sx, gem_sy, 24, 24, 2.0, 1.0) {
                        screen.blit_sprite(&gem_sp, (sx + sw - 3) as f64, cur_y as f64, &BlitOpts::default());
                    }
                }
            } else if let Some(sp) = sprites.get_sprite("icons.png", gem_sx, gem_sy, 24, 24, iw, ih) {
                let ix = sx as f64 + if sw < 14 { (sw as f64 - iw) / 2.0 } else { 1.0 };
                screen.blit_sprite(
                    &sp,
                    ix,
                    cur_y as f64 + (slot_h as f64 - ih) / 2.0,
                    &BlitOpts {
                        brightness: if hover { 1.4 } else { 1.0 },
                        ..Default::default()
                    },
                );
            }
            if sw >= 14 {
                screen.draw_text(sx + 6, cur_y + 1, gname, SLOT_COLORS[s], slot_tbg, ATTR_BOLD, (sw - 7).max(1) as usize);
                let sub = if sel_god.is_some() {
                    "Place"
                } else if god.is_some() {
                    "Unslot"
                } else {
                    "Socket"
                };
                screen.draw_text(sx + 6, cur_y + 2, sub, THEME.text_muted, slot_tbg, 0, (sw - 7).max(1) as usize);
            }
        }

        let mut hit = HitRegion::new(format!("pantheonSlot-{s}"), sx, cur_y, sw, slot_h, 22);
        hit.on_click = Some(HitAction::PantheonClickSlot(s));
        if god.is_some() {
            hit.on_right_click = Some(HitAction::PantheonUnslot(god_id as usize));
            hit.drag_god = Some(god_id as usize);
        }
        hit.drop_slot = Some(s);
        hit.tooltip = Some(TooltipSource::PantheonSlot(s));
        screen.add_hit(hit);
    }
    cur_y += slot_h;

    // REAL `minigamePantheon.js:230-264`: slotted spirits sit in their sockets above,
    // not duplicated in the bottom pool! (Minimal mode retains full list for compact navigation.)
    let pool_gods: Vec<usize> = if minimal {
        Vec::new()
    } else {
        (0..PANTHEON_GODS.len()).filter(|&gid| m.god_slot[gid] < 0).collect()
    };
    let pool_len = if minimal { PANTHEON_GODS.len() } else { pool_gods.len() };
    let list_h = (y + h - cur_y).max(0);
    let cols = if w >= 66 { 3 } else if w < 38 && list_h >= 11 { 1 } else { 2 };
    let col_w = ((w - 2 * inset) / cols).max(6);
    let total_rows = pool_len.div_ceil(cols as usize).max(1);
    let stride = if col_w >= 19 {
        (list_h / total_rows as i32).clamp(1, if minimal { 2 } else { 5 })
    } else {
        1
    };
    // Distinguish sockets from the draggable pool without losing a visible row.
    let list_h = if minimal && list_h > stride * total_rows as i32 {
        cur_y += 1;
        list_h - 1
    } else { list_h };
    let visible = (list_h / stride).max(0) as usize;
    let cur_scroll = super::list_scroll(
        screen, state, PanelRect { x, y: cur_y, w, h: list_h },
        "pantheon", "pantheonScroll", total_rows, visible, 1,
    );
    let icon_h = stride.min(4);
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
            if idx >= pool_len {
                break;
            }
            let god = &PANTHEON_GODS[if minimal { idx } else { pool_gods[idx] }];
            let gid = god.id as usize;
            let gx = x + inset + c as i32 * col_w;
            let gw = (col_w - 1).max(4);
            let is_sel = state.selected_god_id == Some(gid) || (minimal && state.dragging_god_id == Some(gid));
            let slot_idx = m.god_slot[gid];
            let is_slotted = slot_idx >= 0;
            let hover = mouse.y >= ry && mouse.y < ry + icon_h && mouse.x >= gx && mouse.x < gx + gw;
            let bg = if is_sel {
                THEME.bg_active
            } else if hover {
                THEME.bg_hover
            } else if minimal {
                if row_idx % 2 == 0 { THEME.bg_panel } else { THEME.bg_panel_alt }
            } else if is_slotted {
                0x292038
            } else {
                0x1d1726
            };
            let short_name = god.name.split(',').next().unwrap_or(god.name);
            let fg = if is_sel {
                if minimal { BRASS } else { THEME.gold }
            } else if is_slotted {
                if minimal { GEM_COLORS[slot_idx as usize] } else { SLOT_COLORS[(slot_idx as usize).min(2)] }
            } else {
                THEME.text
            };

            let text_bg = if has_px { None } else { Some(bg) };
            if has_px {
                if icon_h > 1 {
                    // REAL `spellBG.png` (240x222 = 4x3 of 60x74) stone/gold tile behind each spirit icon
                    let tile_col = (gid % 4) as f64 * 60.0;
                    let tile_row = if hover {
                        148.0
                    } else if is_slotted || is_sel {
                        74.0
                    } else {
                        0.0
                    };
                    screen.draw_tex_rect(
                        sprites,
                        "spellBG.png",
                        tile_col,
                        tile_row,
                        60.0,
                        74.0,
                        gx as f64,
                        ry as f64,
                        icon_w as f64,
                        icon_h as f64,
                        &BlitOpts {
                            brightness: if hover { 1.18 } else { 1.0 },
                            ..Default::default()
                        },
                    );
                    if gw > icon_w {
                        let (tag, rgba) = if is_sel {
                            ("panLblSel", [48, 36, 18, 175])
                        } else if hover {
                            ("panLblHov", [38, 28, 48, 170])
                        } else if is_slotted {
                            ("panLblSlot", [28, 20, 44, 155])
                        } else {
                            ("panLbl", [14, 10, 18, 135])
                        };
                        screen.paint_rgba_surface(
                            gx + icon_w,
                            ry,
                            gw - icon_w,
                            icon_h,
                            tag,
                            &BlitOpts::default(),
                            |_, _, _, _| rgba,
                        );
                    }
                } else {
                    let (tag, rgba) = if is_sel {
                        ("panRowSel", [48, 36, 18, 185])
                    } else if hover {
                        ("panRowHov", [38, 28, 48, 180])
                    } else {
                        ("panRow", [16, 12, 22, 150])
                    };
                    screen.paint_rgba_surface(gx, ry, gw, 1, tag, &BlitOpts::default(), |_, _, _, _| rgba);
                }
            } else {
                screen.fill_rect(gx, ry, gw, icon_h, ' ', fg, Some(bg), 0);
            }
            if icon_h > 1 {
                let label_x = gx + if minimal { 2 } else { icon_w + 1 };
                let label_w = (gx + gw - label_x).max(1) as usize;
                let is_dragging_this = drag_god.is_some_and(|d| d.id == god.id);
                if minimal {
                    if is_sel || hover {
                        screen.draw_v_line(gx, ry, icon_h, BRASS, Some(bg), '▌');
                    } else if is_slotted {
                        screen.set_cell(gx, ry, '◆', fg, Some(bg), ATTR_BOLD);
                    }
                } else if let Some(sp) = sprites.get_icon(god.icon, iw, ih) {
                    screen.blit_sprite(
                        &sp,
                        gx as f64 + (icon_w as f64 - iw) / 2.0,
                        ry as f64 + (icon_h as f64 - ih) / 2.0,
                        &BlitOpts {
                            brightness: if hover { 1.2 } else { 1.0 },
                            alpha_scale: if is_dragging_this { 0.4 } else { 1.0 },
                            ..Default::default()
                        },
                    );
                }
                let name_y = ry + if icon_h >= 4 { 1 } else { 0 };
                screen.draw_text(label_x, name_y, short_name, fg, text_bg, ATTR_BOLD, label_w);
                let subtitle = if is_slotted {
                    SLOT_NAMES[(slot_idx as usize).min(2)]
                } else {
                    let rest = god.name.split_once(',').map(|(_, r)| r.trim()).unwrap_or("");
                    rest.strip_prefix("Spirit of ").unwrap_or(rest)
                };
                screen.draw_text(
                    label_x,
                    name_y + 1,
                    subtitle,
                    if is_slotted { fg } else { THEME.text_muted },
                    text_bg,
                    0,
                    label_w,
                );
            } else if minimal {
                let pad = (gw - short_name.len() as i32).clamp(0, 2);
                if is_slotted {
                    let letter = SLOT_NAMES[slot_idx as usize].as_bytes()[0] as char;
                    screen.set_cell(gx, ry, letter, GEM_COLORS[slot_idx as usize], text_bg, ATTR_BOLD);
                    if pad == 2 {
                        screen.set_cell(gx + 1, ry, ':', THEME.text_muted, text_bg, 0);
                    }
                } else if is_sel || hover {
                    screen.set_cell(gx, ry, '▌', BRASS, text_bg, ATTR_BOLD);
                }
                screen.draw_text(gx + pad, ry, short_name, fg, text_bg,
                    if is_slotted || is_sel { ATTR_BOLD } else { 0 }, (gw - pad) as usize);
            } else {
                let slot_tag = if is_slotted {
                    format!("[{}] ", &SLOT_NAMES[(slot_idx as usize).min(2)][..1])
                } else {
                    String::new()
                };
                screen.draw_text(
                    gx,
                    ry,
                    &format!("{slot_tag}{short_name}"),
                    fg,
                    text_bg,
                    if is_slotted || is_sel { ATTR_BOLD } else { 0 },
                    gw as usize,
                );
            }

            let mut ghit = HitRegion::new(format!("pantheonGod-{gid}"), gx, ry, gw, icon_h, 22);
            ghit.on_click = Some(HitAction::PantheonClickGod(gid));
            ghit.on_right_click = Some(HitAction::PantheonUnslot(gid));
            ghit.drag_god = Some(gid);
            ghit.tooltip = Some(TooltipSource::PantheonGod(gid));
            screen.add_hit(ghit);
        }
    }

    screen.pop_clip();
}
