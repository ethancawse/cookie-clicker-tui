//! `#specialPopup`: the Santa / Krumblor `.framed.prompt` box that
//! `Game.ToggleSpecialMenu` opens above the bottom of the column.

use cookie_engine::data::{DRAGON_AURAS, DRAGON_LEVELS, SANTA_LEVELS};
use cookie_engine::GameState;

use crate::tui::richtext::strip_html;
use crate::tui::screen::{BlitOpts, HitAction, ScreenBuffer, TooltipSource};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{self, measure, wrap, Align, Css, Family, Font, PxRect, Shadow, TextStyle};
use crate::ui::helpers::fmt;
use crate::ui::left_panel::dragon_aura_tooltip;
use crate::ui::state::UiState;

use super::canvas::Frame;
use super::gfx;
use super::crate_box;

/// `border-image: url(frameBorder.png) 3 round` around `r`.
pub fn frame_border(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, r: &PxRect) {
    let Some(img) = sprites.load_image("frameBorder.png") else {
        return;
    };
    let z = css.zoom;
    let (w, h) = (r.w, r.h);
    // `round`: the 3px middle slice repeats a whole number of times.
    let tile = |len: f64| {
        let inner = (len - 6.0).max(1.0);
        inner / (inner / 3.0).round().max(1.0)
    };
    let (tw, th) = (tile(w), tile(h));
    let key = format!("lc-frame:{w}x{h}");
    css::paint(screen, css, r, &key, &BlitOpts::default(), move |x, y, _, _| {
        let (px, py) = ((x as f64 + 0.5) / z, (y as f64 + 0.5) / z);
        let axis = |p: f64, len: f64, t: f64| -> Option<f64> {
            if p < 3.0 {
                Some(p)
            } else if p >= len - 3.0 {
                Some(6.0 + p - (len - 3.0))
            } else {
                // Middle: inside the repeated slice.
                let u = ((p - 3.0) % t) / t * 3.0;
                if u.is_finite() { Some(3.0 + u) } else { None }
            }
        };
        let edge_x = px < 3.0 || px >= w - 3.0;
        let edge_y = py < 3.0 || py >= h - 3.0;
        if !edge_x && !edge_y {
            return [0; 4];
        }
        let (Some(u), Some(v)) = (axis(px, w, tw), axis(py, h, th)) else {
            return [0; 4];
        };
        let i = ((v as usize).min(8) * img.width + (u as usize).min(8)) * 4;
        [img.data[i], img.data[i + 1], img.data[i + 2], img.data[i + 3]]
    });
}

/// `.framed`: dark noise with soft shaded borders, a dark halo and the
/// frame border.
pub fn framed(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, r: &PxRect) {
    // `0px 0px 1px 2px rgba(0,0,0,0.5)`: a soft two-pixel halo.
    let halo = PxRect::new(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0);
    let z = css.zoom;
    let (w, h) = (r.w, r.h);
    css::paint(screen, css, &halo, &format!("lc-halo:{w}x{h}"), &BlitOpts::default(), move |x, y, _, _| {
        let (px, py) = ((x as f64 + 0.5) / z - 3.0, (y as f64 + 0.5) / z - 3.0);
        let dx = (-px).max(px - w).max(0.0);
        let dy = (-py).max(py - h).max(0.0);
        let d = dx.hypot(dy);
        if d <= 0.0 {
            return [0; 4];
        }
        [0, 0, 0, (127.0 * (2.5 - d).clamp(0.0, 1.0)).round() as u8]
    });
    let opaque = BlitOpts { keep_text: false, ..Default::default() };
    css::tiled(screen, sprites, css, "darkNoise.jpg", r, (3.0, 3.0), (true, true), &opaque);
    gfx::image(screen, sprites, css, "shadedBordersSoft.png", None, &r.inset(3.0, 3.0, 3.0, 3.0), &BlitOpts::default());
    frame_border(screen, sprites, css, r);
}

/// `.line`: a faint light rule between two darker ones.
fn rule(screen: &mut ScreenBuffer, css: &Css, x: f64, y: f64, w: f64) {
    let grad = |argb: u32| {
        let a = (argb >> 24) as f64;
        let c = argb & 0xffffff;
        move |x: usize, _: usize, w: usize, _: usize| {
            let u = (x as f64 + 0.5) / w as f64;
            let k = 1.0 - (u * 2.0 - 1.0).abs();
            [(c >> 16) as u8, (c >> 8) as u8, c as u8, (a * k).round() as u8]
        }
    };
    let o = BlitOpts::default();
    css::paint(screen, css, &PxRect::new(x, y, w, 1.0), "lc-rule-w", &o, grad(0x40ffffff));
    let dw = w * 0.9;
    css::paint(screen, css, &PxRect::new(x, y - 1.0, dw, 1.0), "lc-rule-b", &o, grad(0x40000000));
    css::paint(screen, css, &PxRect::new(x, y + 1.0, dw, 1.0), "lc-rule-b", &o, grad(0x40000000));
}

/// One `display:table-cell` of the option button.
struct Cell {
    lines: Vec<(String, Font, u32)>,
    min: f64,
    max: f64,
    pad: f64,
}

impl Cell {
    fn new(parts: Vec<(String, Font, u32)>, pad: f64) -> Self {
        let mut min: f64 = 0.0;
        let mut max: f64 = 0.0;
        for (s, f, _) in &parts {
            max = max.max(measure(f, s, 0.0));
            for word in s.split(' ') {
                min = min.max(measure(f, word, 0.0));
            }
        }
        Cell { lines: parts, min: min + pad * 2.0, max: max + pad * 2.0, pad }
    }
}

/// `a.option.framed.large`: blue button with a cyan inner glow.
fn large_option(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, r: &PxRect, hover: bool) {
    let (bg, glow): ([f64; 3], [f64; 3]) = if hover {
        ([0.0, 204.0, 255.0], [136.0, 238.0, 255.0])
    } else {
        ([0.0, 85.0, 136.0], [0.0, 204.0, 255.0])
    };
    let z = css.zoom;
    let (w, h) = (r.w - 6.0, r.h - 6.0);
    let inner = r.inset(3.0, 3.0, 3.0, 3.0);
    css::paint(screen, css, &inner, &format!("lc-opt:{hover}"), &BlitOpts::default(), move |x, y, _, _| {
        let (px, py) = ((x as f64 + 0.5) / z, (y as f64 + 0.5) / z);
        let d = px.min(py).min(w - px).min(h - py);
        // `0 0 12px 2px` inset glow (a 2px spread blurred with σ = 6px) and
        // `0 1px 1px 1px rgba(0,0,0,0.5)` inset.
        let g = 1.0 / (1.0 + (1.702 * (d - 2.0) / 6.0).exp());
        let dark = if py < 2.0 || px < 1.0 || w - px < 1.0 { 0.5 * (2.0 - py.min(2.0)).max(0.5) } else { 0.0 };
        let c = |k: usize| (bg[k] + (glow[k] - bg[k]) * g) * (1.0 - dark);
        [c(0).round() as u8, c(1).round() as u8, c(2).round() as u8, 255]
    });
    frame_border(screen, sprites, css, r);
}

pub fn render(screen: &mut ScreenBuffer, state: &UiState, g: &GameState, sprites: &mut SpriteAtlas, css: &Css, f: &Frame) {
    let tab = g.special_tab.as_str();
    if tab.is_empty() || !g.special_tabs.iter().any(|t| t == tab) {
        return;
    }
    let dragon = tab == "dragon";
    let level = &DRAGON_LEVELS[g.dragon_level.min(DRAGON_LEVELS.len() - 1)];
    let title = if dragon { level.name } else { SANTA_LEVELS[g.santa_level.min(SANTA_LEVELS.len() - 1)] };

    let ink = 0xffccccccu32;
    let big = Font::new(Family::Merriweather, 20.0);
    let small = Font::new(Family::Merriweather, 13.0);

    // The option button's cells, or the final stage's caption.
    let santa_cost = ((g.santa_level + 1) as f64).powi(g.santa_level as i32 + 1);
    let option: Option<(Vec<(String, Font, u32)>, String, bool, &str, HitAction)> = if dragon {
        (g.dragon_level < DRAGON_LEVELS.len() - 1).then(|| {
            let mut parts = level.action.split("<br>");
            let mut c1 = vec![(strip_html(parts.next().unwrap_or("")), big, ink)];
            c1.extend(parts.map(|p| (strip_html(p), small, ink)));
            (c1, strip_html(&g.dragon_cost_str()), g.dragon_can_upgrade(), "upgradeDragon", HitAction::UpgradeDragon)
        })
    } else {
        (g.santa_level < 14).then(|| {
            let cost = strip_html(&g.loc.plural("%1 cookie", santa_cost, &fmt(g, santa_cost, 0)));
            let c1 = vec![(strip_html(&g.loc.t("Evolve")), big, ink)];
            (c1, cost, g.cookies >= santa_cost, "upgradeSanta", HitAction::UpgradeSanta)
        })
    };
    let final_caption = (dragon && option.is_none()).then(|| strip_html(level.action));

    // Table layout of the option button (`display:table-cell`, auto widths).
    let mut cells = Vec::new();
    let mut table_w = 0.0;
    let mut row_h = 0.0;
    if let Some((c1, cost, can, ..)) = &option {
        let sacrifice = strip_html(&g.loc.t("sacrifice %1"));
        let prefix = sacrifice.split("%1").next().unwrap_or("").trim().to_string();
        let cost_ink = if *can { ink } else { 0xff777777 };
        cells.push(Cell::new(c1.clone(), 0.0));
        cells.push(Cell::new(vec![("|".to_string(), big, ink)], 12.0));
        cells.push(Cell::new(vec![(prefix, small, ink), (cost.clone(), small, cost_ink)], 0.0));
        let avail = 350.0 - 30.0;
        let (smin, smax): (f64, f64) = (cells.iter().map(|c| c.min).sum(), cells.iter().map(|c| c.max).sum());
        let widths: Vec<f64> = if smax <= avail {
            cells.iter().map(|c| c.max).collect()
        } else {
            let k = ((avail - smin) / (smax - smin).max(1e-9)).clamp(0.0, 1.0);
            cells.iter().map(|c| c.min + (c.max - c.min) * k).collect()
        };
        for (c, w) in cells.iter_mut().zip(&widths) {
            let inner = w - c.pad * 2.0;
            let mut wrapped = Vec::new();
            for (s, f, col) in &c.lines {
                for l in wrap(f, s, inner + 0.5) {
                    wrapped.push((l, *f, *col));
                }
            }
            c.lines = wrapped;
            c.max = *w;
            let h = c.lines.len() as f64 * 16.0 + if c.pad > 0.0 { 8.0 } else { 0.0 };
            row_h = f64::max(row_h, h);
        }
        table_w = widths.iter().sum();
    }

    // Box geometry: `.framed` (3px border, 4px 8px padding), 350px wide,
    // `bottom:32px`, centered on the column.
    let height = if option.is_some() {
        38.0 + row_h + 18.0 + 13.0
    } else if final_caption.is_some() {
        58.0
    } else {
        28.0
    };
    let bx = f.r.x + f.r.w / 2.0 - 185.0;
    let by = f.r.bottom() - 36.0 - height;
    let r = PxRect::new(bx, by, 372.0, height);
    let pb = r.inset(3.0, 3.0, 3.0, 3.0);
    let content = PxRect::new(bx + 11.0, by + 7.0, 350.0, height - 14.0);

    framed(screen, sprites, css, &r);
    let mut bg = css.hit("specialPopupBg", &r, 58);
    bg.on_click = Some(HitAction::Noop);
    bg.barrier = true;
    screen.add_hit(bg);

    // Portrait (`#specialPic`) with its drop shadow.
    let (pic, frame) = if dragon { ("dragon.png", level.pic as usize) } else { ("santa.png", g.santa_level) };
    let src = Some([96.0 * frame as f64, 0.0, 96.0, 96.0]);
    let pr = PxRect::new(pb.x - 16.0, pb.y - 64.0, 96.0, 96.0);
    if screen.css_filters {
        let shadow = BlitOpts { silhouette: Some(0), alpha_scale: 0.75, ..Default::default() };
        gfx::image(screen, sprites, css, pic, src, &pr.offset(0.0, 3.0), &shadow);
    }
    gfx::image(screen, sprites, css, pic, src, &pr, &BlitOpts::default());
    if dragon && g.dragon_level >= 4 && g.has("Pet the dragon") {
        let mut hit = css.hit("petDragonPortrait", &pr, 62);
        hit.on_click = Some(HitAction::ClickSpecialPic);
        hit.tooltip = Some(TooltipSource::Static(
            "<div class=\"name\">Pet Krumblor!</div><div class=\"line\"></div>Click Krumblor to pet him for a chance at rare Dragon drops!".to_string(),
        ));
        screen.add_hit(hit);
    }

    // Close button.
    let close_font = Font::new(Family::Arial, 16.0).bold();
    let xw = measure(&close_font, "x", 0.0);
    let cr = PxRect::new(pb.right() - xw - 8.0, by - 2.0, xw + 8.0, 21.0);
    let ch = css.hover(state, &cr);
    let glow = [Shadow::new(0.0, 0.0, 2.0, 0xffffffff)];
    let dark = [Shadow::new(0.0, 0.0, 2.0, 0xff000000), Shadow::new(0.0, 0.0, 1.0, 0xff000000)];
    let style = if ch { TextStyle::new(close_font, 0xffffffff).shadows(&glow) } else { TextStyle::new(close_font, ink).shadows(&dark) };
    css::text_in(screen, css, &PxRect::new(cr.x + 4.0, cr.y + 4.0, xw, 13.0), Align::Left, "x", &style);
    let mut hit = css.hit("specialPopupClose", &cr, 62);
    hit.on_click = Some(HitAction::CloseSpecialTab);
    screen.add_hit(hit);

    // Title with its feathers.
    let h3 = Font::new(Family::Georgia, 15.0).bold().small_caps();
    let h3_shadows = [
        Shadow::new(0.0, 1.0, 0.0, 0xff733726),
        Shadow::new(0.0, 2.0, 0.0, 0xff875626),
        Shadow::new(0.0, 2.0, 1.0, 0xff000000),
        Shadow::new(0.0, 2.0, 3.0, 0xff000000),
    ];
    let ts = TextStyle::new(h3, 0xffece2b6).shadows(&h3_shadows);
    let tw = css::text_width(&ts, title);
    let tx = content.x + (content.w - tw) / 2.0;
    css::text_in(screen, css, &PxRect::new(tx, content.y, tw, 13.0), Align::Left, title, &ts);
    let plain = BlitOpts::default();
    gfx::image(screen, sprites, css, "featherLeft.png", None, &PxRect::new(tx - 39.0, content.y - 4.0, 39.0, 23.0), &plain);
    gfx::image(screen, sprites, css, "featherRight.png", None, &PxRect::new(tx + tw, content.y - 4.0, 39.0, 23.0), &plain);

    // Aura crates above the box.
    if dragon && g.dragon_level >= 5 {
        let slots: &[(usize, f64)] = if g.dragon_level >= 27 { &[(0, 18.0), (1, 80.0)] } else { &[(0, 18.0)] };
        for &(slot, right) in slots {
            let aura = &DRAGON_AURAS[if slot == 0 { g.dragon_aura } else { g.dragon_aura2 }.min(DRAGON_AURAS.len() - 1)];
            let cr = PxRect::new(pb.right() - right - 48.0, pb.y - 58.0, 48.0, 48.0);
            let hover = css.hover(state, &cr);
            crate_box(screen, sprites, css, &cr, aura.pic, hover, 1.0);
            let mut hit = css.hit(if slot == 0 { "dragonAura1" } else { "dragonAura2" }, &cr, 62);
            hit.on_click = Some(HitAction::SelectDragonAura(slot));
            hit.tooltip = Some(TooltipSource::Static(dragon_aura_tooltip(aura, slot)));
            screen.add_hit(hit);
        }
    }

    if option.is_none() && final_caption.is_none() {
        return;
    }
    rule(screen, css, content.x + 17.5, by + 27.0, 315.0);
    if let Some(caption) = final_caption {
        let shadow = [Shadow::new(0.0, 1.0, 1.0, 0xff000000)];
        let st = TextStyle::new(Font::new(Family::Tahoma, 13.0), ink).shadows(&shadow);
        css::text_in(screen, css, &PxRect::new(content.x, by + 34.0, 350.0, 13.0), Align::Center, &caption, &st);
        return;
    }
    let Some((_, _, can, id, action)) = option else {
        return;
    };
    let aw = (table_w + 30.0).min(350.0);
    let ar = PxRect::new(content.x + (350.0 - aw) / 2.0, by + 38.0, aw, row_h + 18.0);
    let hover = css.hover(state, &ar);
    large_option(screen, sprites, css, &ar, hover);
    let text_shadow = [Shadow::new(0.0, 1.0, 2.0, 0xff000000)];
    let mut cx = ar.x + 15.0;
    let cy = ar.y + 9.0;
    for c in &cells {
        let ch = c.lines.len() as f64 * 16.0;
        let mut ly = cy + (row_h - ch) / 2.0;
        for (s, font, col) in &c.lines {
            let col = if hover && *col == ink { 0xffffffff } else { *col };
            let st = TextStyle::new(*font, col).shadows(&text_shadow);
            css::text_in(screen, css, &PxRect::new(cx + c.pad, ly, c.max - c.pad * 2.0, 16.0), Align::Center, s, &st);
            ly += 16.0;
        }
        cx += c.max;
    }
    let mut hit = css.hit(id, &ar, 62);
    if can {
        hit.on_click = Some(action);
    }
    screen.add_hit(hit);
}
