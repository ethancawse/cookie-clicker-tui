//! Grimoire (`minigameGrimoire.js`): `#grimoireSpells`, the `#grimoireBar`
//! magic meter with its lump refill, and `#grimoireInfo`.

use cookie_engine::data::GRIMOIRE_SPELLS;
use cookie_engine::GameState;

use crate::tui::screen::{BlitOpts, HitAction, ScreenBuffer, TooltipSource};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{self, wrap, Align, Family, Font, PxRect, Shadow, TextStyle};
use crate::ui::helpers::fmt;
use crate::ui::state::UiState;

use super::{
    animate, argb, box_shadows, card, center_start, icon, lump_refill, per_line, transformed, BoxShadow, Ctx, BOUNCE,
    EASE,
};

const SPELL_W: f64 = 60.0;
const SPELL_H: f64 = 74.0;
/// `#grimoireContent{padding:4px 24px}` plus `#grimoireSpells{padding:8px}`.
const PAD_X: f64 = 24.0;
const INFO: Font = Font::new(Family::Tahoma, 11.0);
const INFO_SHADOW: &[Shadow] = &[Shadow::new(-1.0, 1.0, 0.0, 0xff000000)];

fn info_text(g: &GameState) -> String {
    let m = &g.grimoire;
    g.loc.fmt(
        "Spells cast: %1 (total: %2)",
        &[&fmt(g, m.spells_cast as f64, 0), &fmt(g, m.spells_cast_total as f64, 0)],
    )
}

fn spell_rows(cw: f64) -> usize {
    GRIMOIRE_SPELLS.len().div_ceil(per_line(SPELL_W, cw - 16.0))
}

/// `4 + (8 + rows*74 + 8) + 4 + 18 + 12 + info + 4`.
pub fn height(g: &GameState, w: f64) -> f64 {
    let cw = (w - 2.0 * PAD_X).max(0.0);
    let info_lines = wrap(&INFO, &info_text(g), cw).len().max(1) as f64;
    58.0 + spell_rows(cw) as f64 * SPELL_H + info_lines * 11.0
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
    let m = &g.grimoire;
    super::backdrop(screen, sprites, &css, &r, "BGgrimoire.jpg");
    let x0 = r.x + PAD_X;
    let cw = (r.w - 2.0 * PAD_X).max(0.0);

    // `#grimoireSpells`: centered lines of 60x74 cards.
    let n = per_line(SPELL_W, cw - 16.0);
    let rows = spell_rows(cw);
    let fancy = g.prefs.fancy;
    for (i, spell) in GRIMOIRE_SPELLS.iter().enumerate() {
        let (row, col) = (i / n, i % n);
        let in_row = (GRIMOIRE_SPELLS.len() - row * n).min(n);
        let sx = center_start(x0 + 8.0, cw - 16.0, in_row as f64 * SPELL_W) + col as f64 * SPELL_W;
        let base = PxRect::new(sx, r.y + 12.0 + row as f64 * SPELL_H, SPELL_W, SPELL_H);
        if !cx.visible(&base) {
            continue;
        }
        let id = spell.id as usize;
        let cost = g.grimoire_get_spell_cost(id);
        let ready = m.magic >= cost;
        let hover_ms = cx.hover_ms(state, &format!("grimoireSpellBtn-{id}"), &base);
        let hover = hover_ms.is_some();
        let active = hover && state.mouse.down;
        // `.grimoireSpell:hover{top:-1px}`, `:active{top:1px}`.
        let rect = base.offset(0.0, if active { 1.0 } else if hover { -1.0 } else { 0.0 });
        let alpha = if ready { 1.0 } else { 0.8 };
        // `:nth-child(4n+k)` columns: 1 → 60, 2 → 120, 3 → 180, 4 → 0.
        let bg_col = (i + 1) % 4;
        let bg_row = if active { 2 } else if hover { 1 } else { 0 };
        card(screen, sprites, &css, &rect, bg_col, bg_row, hover, true, alpha);

        let mut ic = PxRect::new(rect.x + 6.0, rect.y + 2.0 - if hover { 1.0 } else { 0.0 }, 48.0, 48.0);
        if let (true, true, Some(ms)) = (ready, fancy, hover_ms) {
            ic = transformed(&ic, animate(BOUNCE, ms, 800.0, true, EASE), 24.0, 48.0);
        }
        let icon_alpha = if ready { 1.0 } else { 0.8 * alpha };
        icon(screen, sprites, &css, spell.icon, &ic, true, &BlitOpts { alpha_scale: icon_alpha, ..Default::default() });

        let color = if !ready {
            0xffff3333
        } else if hover {
            0xffffffff
        } else {
            0xccffffff
        };
        let shadows = [Shadow::new(0.0, 0.0, 4.0, 0xff000000), Shadow::new(0.0, 0.0, 6.0, 0xff000000)];
        let st = TextStyle::new(Font::new(Family::Merriweather, 12.0).bold(), color).shadows(&shadows).opacity(alpha);
        let price = PxRect::new(rect.x, rect.y + 50.0, SPELL_W, 12.0);
        css::text_in(screen, &css, &price, Align::Center, &fmt(g, cost, 0), &st);

        let mut hit = cx.region(format!("grimoireSpellBtn-{id}"), &base, 22);
        hit.on_click = Some(HitAction::GrimoireCastSpell(id));
        hit.tooltip = Some(TooltipSource::GrimoireSpell(id));
        cx.add(screen, hit, &base);
    }

    // `#grimoireBar.smallFramed.meterContainer`, `width: magicM*3px`, `max-width:95%`.
    let spells_bottom = r.y + 4.0 + 16.0 + rows as f64 * SPELL_H;
    let bar_w = (m.magic_m * 3.0).min(cw * 0.95).max(0.0) + 2.0;
    let bar = PxRect::new(x0 + (cw - bar_w) / 2.0, spells_bottom + 4.0, bar_w, 18.0);
    let inner = bar.inset(1.0, 1.0, 1.0, 1.0);
    box_shadows(
        screen,
        &css,
        &bar,
        &[
            BoxShadow::new(0.0, 0.0, 1.0, 2.0, 0x80000000),
            BoxShadow::new(0.0, 2.0, 4.0, 0.0, 0x40000000),
        ],
        1.0,
    );
    css::fill(screen, &css, &bar, 0x80000000);
    frame_border(screen, &css, &bar);
    box_shadows(
        screen,
        &css,
        &inner,
        &[BoxShadow::inset(0.0, 0.0, 2.0, 2.0, 0xff000000), BoxShadow::inset(0.0, 1.0, 0.0, 1.0, 0x80ffffff)],
        1.0,
    );
    let pct = if m.magic_m > 0.0 { (m.magic / m.magic_m).clamp(0.0, 1.0) } else { 0.0 };
    let fill_w = inner.w * pct;
    if fill_w > 0.0 {
        // `.meter`: `prestigeBar.jpg` scrolled by `-Game.T*0.5px`, `transform:scale(1,2)`.
        let fill = PxRect::new(inner.x, inner.y, fill_w, 16.0);
        meter(screen, sprites, &css, &fill, (g.t as f64 * 0.5).floor());
        // `.meter:after`: the 8px `prestigeBarCap.png` right of the fill.
        let cap = PxRect::new(fill.right(), fill.y, 8.0, 16.0);
        css::image(screen, sprites, &css, "prestigeBarCap.png", None, &cap, &BlitOpts::default());
    }
    let current = m.magic.floor().min(m.magic_m.floor());
    let mut label = format!("{}/{}", fmt(g, current, 0), fmt(g, m.magic_m.floor(), 0));
    if m.magic < m.magic_m {
        label.push(' ');
        label.push_str(&g.loc.fmt("(+%1/s)", &[&fmt(g, m.magic_ps * g.fps, 2)]));
    }
    let shadows = [
        Shadow::new(-1.0, 1.0, 0.0, 0xff000000),
        Shadow::new(0.0, 0.0, 4.0, 0xff000000),
        Shadow::new(0.0, 0.0, 6.0, 0xff000000),
    ];
    let st = TextStyle::new(Font::new(Family::Merriweather, 13.0), 0xffffffff).shadows(&shadows);
    // `#grimoireBarText{margin-top:2px;transform:scale(1,0.8)}`, a 13px line.
    super::text_scaled_y(screen, &css, &PxRect::new(inner.x, inner.y + 2.0, inner.w, 13.0), &label, &st, 0.8);
    let regen = m.magic_ps * g.fps;
    let mut mhit = cx.region("grimoireMagicBar", &bar, 20);
    mhit.tooltip = Some(TooltipSource::Static(format!(
        "<div class=\"name\">Magic meter</div><div class=\"line\"></div>Current magic: <b>{} / {}</b> (+{regen:.2}/s)<div class=\"line\"></div>Your maximum amount of magic varies depending on your amount of <b>Wizard towers</b>, and their level.<div class=\"line\"></div>Magic refills over time. The lower your magic meter, the slower it refills.",
        current as i64,
        m.magic_m.floor() as i64
    )));
    cx.add(screen, mhit, &bar);

    // `#grimoireLumpRefill{left:-40px;top:-17px}` from the bar's padding box.
    let lump = PxRect::new(inner.x - 28.0, inner.y - 5.0, 24.0, 24.0);
    lump_refill(screen, sprites, cx, state, &lump);
    let mut lhit = cx.region("grimoireRefillBtn", &lump, 20);
    lhit.on_click = Some(HitAction::GrimoireRefillLump);
    lhit.tooltip = Some(TooltipSource::GrimoireRefill);
    cx.add(screen, lhit, &lump);

    // `#grimoireInfo{margin-top:12px;font-size:11px}`.
    let st = TextStyle::new(INFO, argb(0.75, 0xffffff)).shadows(INFO_SHADOW);
    css::paragraph(screen, &css, x0, bar.bottom() + 12.0, cw, Some(11.0), Align::Center, &info_text(g), &st);
}

/// `.smallFramed` 1px border: `#ece2b6 #875526 #733726 #dfbc9a`.
pub(super) fn frame_border(screen: &mut ScreenBuffer, css: &crate::ui::css::Css, r: &PxRect) {
    let b = css.zoom.round().max(1.0) as usize;
    css::paint(screen, css, r, "mgSmallFramed", &BlitOpts::default(), move |x, y, w, h| {
        if y < b {
            [0xec, 0xe2, 0xb6, 255]
        } else if y + b >= h {
            [0x73, 0x37, 0x26, 255]
        } else if x < b {
            [0xdf, 0xbc, 0x9a, 255]
        } else if x + b >= w {
            [0x87, 0x55, 0x26, 255]
        } else {
            [0; 4]
        }
    });
}

/// `.meter` fill: `prestigeBar.jpg` (128x8) repeated, offset by `-shift` px
/// and stretched to `r.h` (the `scale(1,2)` of `#grimoireBarFull`).
fn meter(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &crate::ui::css::Css, r: &PxRect, shift: f64) {
    let Some(img) = sprites.load_image("prestigeBar.jpg") else {
        return;
    };
    let phase = shift.rem_euclid(img.width as f64);
    let z = css.zoom;
    let sy = img.height as f64 / r.h;
    css::paint(screen, css, r, &format!("mgMeter:{phase}:{}", r.h), &BlitOpts::default(), move |x, y, _, _| {
        // Bilinear vertically, as Chrome filters the `scale(1,2)` layer.
        let ix = (((x as f64 + 0.5) / z + phase) as usize) % img.width;
        let fy = (((y as f64 + 0.5) / z * sy) - 0.5).clamp(0.0, (img.height - 1) as f64);
        let (y0, t) = (fy.floor() as usize, fy.fract());
        let y1 = (y0 + 1).min(img.height - 1);
        let (a, b) = ((y0 * img.width + ix) * 4, (y1 * img.width + ix) * 4);
        let mix = |k: usize| (img.data[a + k] as f64 * (1.0 - t) + img.data[b + k] as f64 * t).round() as u8;
        [mix(0), mix(1), mix(2), 255]
    });
}
