//! `#ascendOverlay` (`main.js:4036-4050`, `style.css:2994-3036`): `#ascendBox`
//! with the prestige and heavenly chip readouts, the Reincarnate button and
//! the challenge mode crate, `#ascendInfo` at the bottom, and
//! `#versionNumber`.

use cookie_engine::GameState;

use super::gfx::{css_box, drop_shadowed, BoxShadow, BoxStyle, Edge, Fill};
use crate::tui::screen::{BlitOpts, HitAction, ScreenBuffer, TooltipSource};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{self, line_metrics, text_width, Align, Css, Family, Font, PxRect, Shadow, TextStyle, SHADOW_SOFT};
use crate::ui::helpers::{fmt, ASCENSION_MODES};
use crate::ui::state::UiState;

/// `.fancyText` / `.prompt h3`: `#ece2b6` with a stacked brown and black shadow.
pub(super) const FANCY_SHADOW: &[Shadow] = &[
    Shadow::new(0.0, 1.0, 0.0, 0xff733726),
    Shadow::new(0.0, 2.0, 0.0, 0xff875626),
    Shadow::new(0.0, 2.0, 1.0, 0xff000000),
    Shadow::new(0.0, 2.0, 3.0, 0xff000000),
];
const FANCY_COLOR: u32 = 0xffece2b6;
const H3: Font = Font::new(Family::Georgia, 15.0).bold().small_caps();

/// `.framed, a.option, .sliderBox, .smallFramed` box-shadow.
const FRAMED_SHADOWS: &[BoxShadow] = &[
    BoxShadow::outer(0.0, 0.0, 1.0, 2.0, 0x80000000),
    BoxShadow::outer(0.0, 2.0, 4.0, 0.0, 0x40000000),
    BoxShadow::inset(0.0, 0.0, 2.0, 2.0, 0xff000000),
    BoxShadow::inset(0.0, 1.0, 0.0, 1.0, 0x80ffffff),
];
/// `border-color: #ece2b6 #875526 #733726 #dfbc9a`.
pub(super) const FRAMED_EDGE: Edge = Edge::Colors([0xffece2b6, 0xff875526, 0xff733726, 0xffdfbc9a]);
/// `.smallFramed`.
pub(super) const SMALL_FRAMED: BoxStyle<'static> =
    BoxStyle { radius: 8.0, border: 1.0, edge: FRAMED_EDGE, fill: Fill::Framed, shadows: FRAMED_SHADOWS };

/// `a.option.framed.large.red` and its `:hover`.
const RED_SHADOWS: &[BoxShadow] = &[
    BoxShadow::outer(0.0, 0.0, 1.0, 2.0, 0x80000000),
    BoxShadow::outer(0.0, 2.0, 4.0, 0.0, 0x40000000),
    BoxShadow::inset(0.0, 1.0, 1.0, 1.0, 0x80000000),
    BoxShadow::inset(0.0, 0.0, 12.0, 2.0, 0xffff6644),
];
const RED_HOVER_SHADOWS: &[BoxShadow] = &[
    BoxShadow::outer(0.0, 0.0, 1.0, 2.0, 0x80000000),
    BoxShadow::outer(0.0, 2.0, 4.0, 0.0, 0x40000000),
    BoxShadow::inset(0.0, 1.0, 1.0, 1.0, 0x80000000),
    BoxShadow::inset(0.0, 0.0, 12.0, 2.0, 0xffffcc77),
];

/// `#ascendBox`: 344×162 centered at the top.
pub(super) fn box_rect(css: &Css) -> PxRect {
    PxRect::new(css.vw / 2.0 - 172.0, 0.0, 344.0, 162.0)
}

/// `#ascendInfo`: 308×94 centered at the bottom.
pub(super) fn info_rect(css: &Css) -> PxRect {
    PxRect::new(css.vw / 2.0 - 154.0, css.vh - 94.0, 308.0, 94.0)
}

/// `SimpleBeautify`: JS `toString()` with a comma every three characters.
fn simple_beautify(v: f64) -> String {
    let s = if v.abs() < 1e21 {
        format!("{:.0}", v.round())
    } else {
        // JS switches to exponent notation: `1.2345e+21`.
        let e = format!("{v:e}");
        match e.split_once('e') {
            Some((m, x)) if !x.starts_with('-') => format!("{m}e+{x}"),
            _ => e,
        }
    };
    let n = s.chars().count();
    let mut out = String::with_capacity(n + n / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (n - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// One `.ascendData.smallFramed.prompt` with its two-line `h3`. With
/// `chips`, the second line is a `.price.heavenly` span.
#[allow(clippy::too_many_arguments)]
fn data_box(
    screen: &mut ScreenBuffer,
    sprites: &mut SpriteAtlas,
    css: &Css,
    r: &PxRect,
    title: &str,
    value: &str,
    chips: bool,
) {
    css_box(screen, sprites, css, r, &SMALL_FRAMED, "smallFramed");
    let style = TextStyle::new(H3, FANCY_COLOR).shadows(FANCY_SHADOW);
    let cx = r.x + r.w / 2.0;
    let top = r.y + 7.0;
    let w1 = text_width(&style, title);
    let pad = if chips { 18.0 } else { 0.0 };
    let w2 = pad + text_width(&style, value);
    // The inline-block `h3` shrinks to its widest line; feathers hang off it.
    let hw = w1.max(w2);
    let left = cx - hw / 2.0;
    let feather = BlitOpts::default();
    css::image(screen, sprites, css, "featherLeft.png", None, &PxRect::new(left - 39.0, top - 4.0, 39.0, 23.0), &feather);
    css::image(screen, sprites, css, "featherRight.png", None, &PxRect::new(left + hw, top - 4.0, 39.0, 23.0), &feather);
    let m = line_metrics(&H3);
    let b1 = top + m.baseline_in(13.0);
    let b2 = b1 + 13.0;
    css::text(screen, css, cx - w1 / 2.0, b1, title, &style);
    let x2 = cx - w2 / 2.0;
    if chips {
        // `.price:before`: 16px icon at `top: 2px` of the inline box.
        let icon = PxRect::new(x2, b2 - m.ascent + 2.0, 16.0, 16.0);
        css::image(screen, sprites, css, "heavenlyMoney.png", None, &icon, &BlitOpts::default());
    }
    css::text(screen, css, x2 + pad, b2, value, &style);
}

/// The whole overlay plus its hit regions. `info` shows `#ascendInfo`.
pub(super) fn render(screen: &mut ScreenBuffer, state: &UiState, g: &GameState, sprites: &mut SpriteAtlas, css: &Css, info: bool) {
    let bx = box_rect(css);
    let cx = bx.x + 172.0;
    // `#ascendOverlay { filter: drop-shadow(0px 0px 4px #000) }`
    let glow = (0.0, 0.0, 4.0, 0xff000000);
    drop_shadowed(screen, sprites, css, "ascendBox.png", Some([0.0, 0.0, 344.0, 162.0]), &bx, glow, &BlitOpts::default());

    let d1 = PxRect::new(cx - 110.2, 8.0, 220.4, 41.0);
    let d2 = PxRect::new(cx - 110.2, 51.0, 220.4, 41.0);
    data_box(screen, sprites, css, &d1, "Prestige level:", &simple_beautify(g.prestige), false);
    data_box(screen, sprites, css, &d2, "Heavenly chips:", &simple_beautify(g.heavenly_chips.round()), true);

    // `#ascendButton.option.framed.large.red`, its `.fancyText` label 20px.
    let label = TextStyle::new(H3.sized(20.0), FANCY_COLOR).shadows(FANCY_SHADOW);
    let lw = text_width(&label, "Reincarnate");
    let btn = PxRect::new(cx - (lw + 30.0) / 2.0, 94.0, lw + 30.0, 35.0);
    let hover = !state.ascend_panning && css.hover(state, &btn);
    let style = BoxStyle {
        radius: 2.0,
        border: 3.0,
        edge: Edge::FrameImage,
        fill: Fill::Color(if hover { 0xffff6644 } else { 0xffcc3300 }),
        shadows: if hover { RED_HOVER_SHADOWS } else { RED_SHADOWS },
    };
    css_box(screen, sprites, css, &btn, &style, if hover { "reincarnateHover" } else { "reincarnate" });
    css::text_in(screen, css, &PxRect::new(btn.x + 15.0, 103.0, lw, 16.0), Align::Left, "Reincarnate", &label);

    // `#ascendModeButton`: `right:34px; bottom:25px`, shown once prestige > 0.
    let mode = (g.next_ascension_mode as usize).min(ASCENSION_MODES.len() - 1);
    let crate_r = PxRect::new(bx.right() - 34.0 - 50.0, bx.bottom() - 25.0 - 50.0, 48.0, 48.0);
    let mode_hover = g.prestige > 0.0 && !state.ascend_panning && css.hover(state, &crate_r);
    if g.prestige > 0.0 {
        let icon: [f64; 2] = if mode == 1 { [2.0, 7.0] } else { [10.0, 0.0] };
        let src = [icon[0] * 48.0, icon[1] * 48.0, 48.0, 48.0];
        let at = crate_r.offset(0.0, if mode_hover { -1.0 } else { 0.0 });
        // `.crate { filter: drop-shadow(0px 3px 2px #000) }`
        drop_shadowed(screen, sprites, css, "icons.png", Some(src), &at, (0.0, 3.0, 2.0, 0xff000000), &BlitOpts::default());
    }

    let ir = info_rect(css);
    if info {
        drop_shadowed(screen, sprites, css, "ascendInfo.png", None, &ir, glow, &BlitOpts::default());
        let d = PxRect::new(ir.x + 154.0 - 122.5, ir.y + 22.0, 245.0, 69.0);
        css_box(screen, sprites, css, &d, &SMALL_FRAMED, "smallFramed");
        const SHADOW_1PX: &[Shadow] = &[Shadow::new(0.0, 1.0, 1.0, 0xff000000)];
        let style = TextStyle::new(Font::new(Family::Tahoma, 11.0), 0xffcccccc).shadows(SHADOW_1PX);
        let lines = ["You are ascending.", "Drag the screen around", "or use arrow keys!", "When you're ready,", "click Reincarnate."];
        for (i, line) in lines.iter().enumerate() {
            let r = PxRect::new(d.x + 7.0, d.y + 7.0 + i as f64 * 11.0, d.w - 14.0, 11.0);
            css::text_in(screen, css, &r, Align::Center, line, &style);
        }
    }

    // The overlay hides the tree under it.
    for r in [Some(bx), info.then_some(ir)].into_iter().flatten() {
        let mut hit = css.hit("ascendOverlay", &r, 53);
        hit.barrier = true;
        screen.add_hit(hit);
    }
    let prestige = fmt(g, g.prestige, 0);
    let cps_bonus = fmt(g, g.prestige * g.heavenly_power * g.get_heavenly_multiplier(), 1);
    let chips = fmt(g, g.heavenly_chips, 0);
    let mut ptip = css.hit("ascData1Tip", &d1, 54);
    ptip.tooltip = Some(TooltipSource::Static(format!(
        "(<b>{prestige}</b>)<div class=\"line\"></div>Each prestige level grants you a permanent <b>+1% CpS</b>.<br>Currently granting <b>+{cps_bonus}% CpS</b>."
    )));
    screen.add_hit(ptip);
    let mut hctip = css.hit("ascData2Tip", &d2, 54);
    hctip.tooltip = Some(TooltipSource::Static(format!(
        "(<b>{chips} heavenly chips</b>)<div class=\"line\"></div>Heavenly chips are used to buy heavenly upgrades.<br>You gain <b>1 chip</b> every time you gain a prestige level."
    )));
    screen.add_hit(hctip);
    let mut rein = css.hit("ascendReincarnate", &btn, 55);
    rein.on_click = Some(HitAction::AscendReincarnate);
    rein.tooltip = Some(TooltipSource::Static(
        "<div class=\"name\">Reincarnate</div><div class=\"line\"></div>Click this once you've bought everything you need! Return to the mortal world with all your new Heavenly Upgrades.".to_string(),
    ));
    screen.add_hit(rein);
    if g.prestige > 0.0 {
        let (mname, mdesc) = ASCENSION_MODES[mode];
        let mut ch = css.hit("ascendChallengeMode", &crate_r, 55);
        ch.on_click = Some(HitAction::AscendPickChallenge);
        ch.tooltip = Some(TooltipSource::Static(format!(
            "<div class=\"name\">Challenge Mode: {mname}</div><div class=\"line\"></div>{mdesc}<br><small>Click to switch between Standard and Born Again.</small>"
        )));
        screen.add_hit(ch);
    }
}

/// `#versionNumber`: bottom-left, 22px Merriweather at 50% opacity.
pub(super) fn version(screen: &mut ScreenBuffer, css: &Css, g: &GameState) {
    let style = TextStyle::new(Font::new(Family::Merriweather, 22.0), 0xffffffff).shadows(SHADOW_SOFT).opacity(0.5);
    let r = PxRect::new(8.0, css.vh - 30.0, css.vw, 22.0);
    css::text_in(screen, css, &r, Align::Left, &format!("v. {}", g.version), &style);
}

#[cfg(test)]
mod tests {
    use super::simple_beautify;

    #[test]
    fn simple_beautify_groups_like_js_to_string() {
        assert_eq!(simple_beautify(0.0), "0");
        assert_eq!(simple_beautify(999.0), "999");
        assert_eq!(simple_beautify(1000.0), "1,000");
        assert_eq!(simple_beautify(165_811_386.0), "165,811,386");
    }
}
