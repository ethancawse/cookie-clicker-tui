//! `#comments`: the window background, `shadedBorders.png`, the four
//! `panelMenu3.png` buttons with the Legacy meter and `#ascendNumber`, the
//! news ticker and the bottom separator; and `#lumps` hanging below it.

use std::cell::RefCell;

use cookie_engine::GameState;

use super::paint::{self, BoxShadow, BoxStyle, FRAME_BORDER};
use super::{hit, window_background, COMMENTS_H};
use crate::tui::richtext::strip_html;
use crate::tui::screen::{BlitOpts, HitAction, ScreenBuffer, TooltipSource};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{self, line_metrics, Align, Css, Family, Font, PxRect, Shadow, TextStyle, SHADOW_SOFT};
use crate::ui::full::View;
use crate::ui::helpers::{fmt, get_pending_prestige};
use crate::ui::middle_panel::lump_frames;
use crate::ui::state::UiState;

const PANEL_W: f64 = 100.0;
const PANEL_H: f64 = 48.0;
/// `#commentsText { left:108px; right:108px; bottom:16px }`.
const TICKER_INSET: f64 = 108.0;
const TICKER_H: f64 = 96.0;

const BUTTON_SHADOW: &[Shadow] = &[Shadow::new(0.0, 1.0, 0.0, 0xff444444), Shadow::new(0.0, 0.0, 4.0, 0xff000000)];
const BUTTON_SHADOW_LIT: &[Shadow] = &[Shadow::new(0.0, 1.0, 0.0, 0xff999999), Shadow::new(0.0, 0.0, 4.0, 0xff000000)];
const SUB_FONT: Font = Font::new(Family::Merriweather, 14.0);
const PANEL_FONT: Font = Font::new(Family::Merriweather, 18.0);
/// `.subButton` (Options, Legacy) framing; `#prefsButton:hover` brightens it.
const SUB_SHADOWS: &[BoxShadow] = &[
    BoxShadow::inset(0.0, 1.0, 0.0, 0.0, 0xbffab496),
    BoxShadow::outer(0.0, 0.0, 0.0, 1.0, 0xbf000000),
    BoxShadow::inset(0.0, 2.0, 3.0, 0.0, 0x80fab496),
    BoxShadow::outer(0.0, 1.0, 0.0, 1.0, 0x40fab496),
];
const SUB_SHADOWS_LIT: &[BoxShadow] = &[
    BoxShadow::inset(0.0, 1.0, 0.0, 0.0, 0xfffab496),
    BoxShadow::outer(0.0, 0.0, 0.0, 1.0, 0xbf000000),
    BoxShadow::inset(0.0, 2.0, 3.0, 0.0, 0xbffab496),
    BoxShadow::outer(0.0, 1.0, 0.0, 1.0, 0x40fab496),
];

/// `#ascendNumber`: bold 14px Georgia with the blue/red split shadow.
const ASCEND_FONT: Font = Font::new(Family::Georgia, 14.0).bold();
const ASCEND_SHADOW: &[Shadow] = &[Shadow::new(0.0, -1.0, 1.0, 0xff0099ff), Shadow::new(0.0, 1.0, 1.0, 0xffff0044)];
const ASCEND_SHADOW_LIT: &[Shadow] = &[
    Shadow::new(0.0, -1.0, 1.0, 0xff0099ff),
    Shadow::new(0.0, 1.0, 1.0, 0xffff0044),
    Shadow::new(0.0, -1.0, 1.0, 0xff0099ff),
    Shadow::new(0.0, 1.0, 1.0, 0xffff0044),
    Shadow::new(0.0, 0.0, 4.0, 0xffffffff),
];
/// `.smallFramed.meterContainer` around `#ascendMeter`.
const METER_SHADOWS: &[BoxShadow] = &[
    BoxShadow::outer(0.0, 0.0, 1.0, 2.0, 0x80000000),
    BoxShadow::outer(0.0, 2.0, 4.0, 0.0, 0x40000000),
    BoxShadow::inset(0.0, 0.0, 2.0, 2.0, 0xff000000),
    BoxShadow::inset(0.0, 1.0, 0.0, 1.0, 0x80ffffff),
];

/// `#commentsText` text: 16px Merriweather, `line-height:1`.
const TICKER_FONT: Font = Font::new(Family::Merriweather, 16.0);
const TICKER_LINE: f64 = 16.0;
/// `.commentsText sig { font-size:70% }`.
const SIG_FONT: Font = Font::new(Family::Merriweather, 11.2);
const TICKER_HOVER_SHADOW: &[Shadow] = &[
    Shadow::new(0.0, 1.0, 1.0, 0xff000000),
    Shadow::new(0.0, 2.0, 2.0, 0xff000000),
    Shadow::new(0.0, 2.0, 8.0, 0xff000000),
    Shadow::new(0.0, 2.0, 16.0, 0xff000000),
    Shadow::new(0.0, 2.0, 20.0, 0xff000000),
];
const FORTUNE_HOVER_SHADOW: &[Shadow] = &[Shadow::new(0.0, 0.0, 4.0, 0xffade000)];

/// `#lumpsAmount`: 12px Merriweather `#6cf`.
const LUMP_FONT: Font = Font::new(Family::Merriweather, 12.0);

pub(crate) fn render(screen: &mut ScreenBuffer, state: &mut UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    let css = v.css;
    let mid = v.lay.mid;
    let comments = PxRect::new(mid.x, 0.0, mid.w, COMMENTS_H);
    window_background(screen, sprites, g, v, &comments);
    let opts = BlitOpts { keep_text: false, ..Default::default() };
    // `background:url(shadedBorders.png); background-size:100% 96px`.
    css::image(screen, sprites, &css, "shadedBorders.png", None, &PxRect::new(mid.x, 0.0, mid.w, 96.0), &opts);
    css::horizontal_beam(screen, sprites, &css, &PxRect::new(mid.x, 96.0, mid.w, 16.0));

    let ticker_box = PxRect::new(mid.x + TICKER_INSET, 0.0, (mid.w - 2.0 * TICKER_INSET).max(0.0), TICKER_H);
    let ticker_hover = !ticker_box.is_empty() && css.hover(state, &ticker_box);
    if !ticker_hover {
        ticker(screen, state, g, sprites, &css, &ticker_box, false);
    }

    let (pending, progress, _) = get_pending_prestige(g);
    let buttons = [
        Panel::Prefs(PxRect::new(mid.x, 0.0, PANEL_W, PANEL_H)),
        Panel::Stats(PxRect::new(mid.x, PANEL_H, PANEL_W, PANEL_H)),
        Panel::Log(PxRect::new(mid.right() - PANEL_W, 0.0, PANEL_W, PANEL_H)),
        Panel::Legacy(PxRect::new(mid.right() - PANEL_W, PANEL_H, PANEL_W, PANEL_H)),
    ];
    // `.panelButton:hover` raises its z-index above the other buttons.
    let hovered = buttons.iter().position(|b| css.hover(state, &b.rect()));
    for (i, b) in buttons.iter().enumerate() {
        if Some(i) != hovered {
            panel_button(screen, g, sprites, &css, b, false, pending, progress);
        }
    }
    if let Some(i) = hovered {
        panel_button(screen, g, sprites, &css, &buttons[i], true, pending, progress);
    }
    if ticker_hover {
        ticker(screen, state, g, sprites, &css, &ticker_box, true);
    }

    for b in &buttons {
        let (id, action) = match b {
            Panel::Prefs(_) => ("navPrefs", HitAction::ShowMenu("prefs".into())),
            Panel::Stats(_) => ("navStats", HitAction::ShowMenu("stats".into())),
            Panel::Log(_) => ("navLog", HitAction::ShowMenu("log".into())),
            Panel::Legacy(_) => ("navLegacy", HitAction::OpenAscendPrompt),
        };
        let mut h = hit(&css, id, &b.rect(), 18);
        h.on_click = Some(action);
        if matches!(b, Panel::Legacy(_)) {
            h.tooltip = Some(TooltipSource::Ascend);
        }
        screen.add_hit(h);
    }
    if !ticker_box.is_empty() {
        let text = News::parse(&state.last_ticker).plain();
        let mut h = hit(&css, "newsTicker", &ticker_box, 18);
        h.on_click = Some(HitAction::ClickTicker);
        h.tooltip = Some(TooltipSource::Static(if g.ticker_effect.as_ref().is_some_and(|(t, _)| t.starts_with("fortune")) {
            format!("<div class=\"name\">Fortune News!</div><div class=\"line\"></div><span class=\"green\">Click right now to claim this fortune!</span><br>{text}")
        } else {
            format!("<div class=\"name\">News Ticker</div><div class=\"line\"></div>{text}<br><small>Click to cycle news (clicked {} times).</small>", g.ticker_clicks)
        }));
        screen.add_hit(h);
    }
}

enum Panel {
    Prefs(PxRect),
    Stats(PxRect),
    Log(PxRect),
    Legacy(PxRect),
}

impl Panel {
    fn rect(&self) -> PxRect {
        match self {
            Panel::Prefs(r) | Panel::Stats(r) | Panel::Log(r) | Panel::Legacy(r) => *r,
        }
    }
}

/// One `.panelButton` (`style.css:1424-1456`).
#[allow(clippy::too_many_arguments)]
fn panel_button(
    screen: &mut ScreenBuffer,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    css: &Css,
    b: &Panel,
    hover: bool,
    pending: f64,
    progress: f64,
) {
    let r = b.rect();
    let selected = match b {
        Panel::Prefs(_) => g.on_menu == "prefs",
        Panel::Stats(_) => g.on_menu == "stats",
        Panel::Log(_) => g.on_menu == "log",
        Panel::Legacy(_) => false,
    };
    let lit = hover || selected;
    // Background positions; only Stats and Info have lit planks.
    let (sx, sy) = match b {
        Panel::Prefs(_) => (0.0, 0.0),
        Panel::Stats(_) => (0.0, if lit { 144.0 } else { 48.0 }),
        Panel::Log(_) => (100.0, if lit { 96.0 } else { 0.0 }),
        Panel::Legacy(_) => (100.0, 48.0),
    };
    let opts = BlitOpts { keep_text: false, ..Default::default() };
    css::image(screen, sprites, css, "panelMenu3.png", Some([sx, sy, PANEL_W, PANEL_H]), &r, &opts);
    let color = if lit { 0xffffffff } else { 0xff999999 };
    let shadows = if lit { BUTTON_SHADOW_LIT } else { BUTTON_SHADOW };
    // Content box: the left buttons pad 2px on the right, the right ones on the left.
    let content = match b {
        Panel::Prefs(_) | Panel::Stats(_) => PxRect::new(r.x, r.y, r.w - 2.0, r.h),
        _ => PxRect::new(r.x + 2.0, r.y, r.w - 2.0, r.h),
    };
    match b {
        Panel::Prefs(_) | Panel::Legacy(_) => {
            let label = g.loc.t(if matches!(b, Panel::Prefs(_)) { "Options" } else { "Legacy" });
            let style = TextStyle::new(SUB_FONT, color).shadows(shadows);
            let w = css::text_width(&style, &label) + 24.0;
            // `padding-top` 16 (Options) or 14 (Legacy), `top:-4px`.
            let top = r.y + if matches!(b, Panel::Prefs(_)) { 16.0 } else { 14.0 } - 4.0;
            let sub = PxRect::new(content.x + (content.w - w) / 2.0, top, w, 26.0);
            let brighter = hover && matches!(b, Panel::Prefs(_));
            let frame = BoxStyle::new(5.0, 0, if brighter { SUB_SHADOWS_LIT } else { SUB_SHADOWS });
            paint::draw_box(screen, css, &sub, if brighter { "subbtn1" } else { "subbtn0" }, &frame);
            css::text_in(screen, css, &PxRect::new(sub.x + 12.0, sub.y + 6.0, w - 24.0, 14.0), Align::Center, &label, &style);
        }
        Panel::Stats(_) | Panel::Log(_) => {
            let (label, top) = if matches!(b, Panel::Stats(_)) { ("Stats", 14.0) } else { ("Info", 16.0) };
            let style = TextStyle::new(PANEL_FONT, color).shadows(shadows);
            let line = PxRect::new(content.x, r.y + top, content.w, 18.0);
            css::text_in(screen, css, &line, Align::Center, &g.loc.t(label), &style);
        }
    }
    if let Panel::Legacy(_) = b {
        ascend_meter(screen, sprites, css, &r, g, progress);
        if pending > 0.0 {
            ascend_number(screen, sprites, css, &r, pending, hover);
        }
    }
}

/// `#ascendMeterContainer` (`right:0; bottom:4px; width:100px`) with the
/// scrolling `prestigeBar.jpg` gauge and its cap.
fn ascend_meter(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, button: &PxRect, g: &GameState, progress: f64) {
    let outer = PxRect::new(button.right() - 102.0, button.bottom() - 4.0 - 10.0, 102.0, 10.0);
    let style = BoxStyle { radii: [2.0; 4], bg: 0x80000000, border: 1.0, border_colors: FRAME_BORDER, shadows: METER_SHADOWS };
    paint::draw_box(screen, css, &outer, "ascendMeter", &style);
    let inner = PxRect::new(outer.x + 1.0, outer.y + 1.0, 100.0, 8.0);
    let progress = meter_percent(g, progress);
    let shift = (-(1.0 - progress.clamp(0.0, 1.0)) * 100.0).floor();
    let meter = PxRect::new(inner.x + shift, inner.y, 100.0, 8.0);
    css::clip(screen, css, &inner);
    let visible = meter.intersect(&inner);
    if !visible.is_empty() {
        // `background-position: (-T*0.5 - percent*100)px` relative to the meter.
        let bg_x = -(g.t as f64) * 0.5 - progress * 100.0;
        let pos = (meter.x + bg_x - visible.x).round();
        let opts = BlitOpts::default();
        css::tiled(screen, sprites, css, "prestigeBar.jpg", &visible, (pos, 0.0), (true, false), &opts);
    }
    css::image(screen, sprites, css, "prestigeBarCap.png", None, &PxRect::new(meter.right(), meter.y, 8.0, 8.0), &BlitOpts::default());
    css::unclip(screen);
}

/// `Game.ascendMeterPercent`: every 15 frames the target is updated and the
/// gauge restarts from 0 whenever a prestige level was gained; each frame it
/// eases 10% of the way toward the target (`main.js:16582-16596`).
fn meter_percent(g: &GameState, target: f64) -> f64 {
    use cookie_engine::gains::how_much_prestige;
    let total = g.cookies_reset + g.cookies_earned;
    let ahead = total + g.cookies_ps * 15.0 / g.fps.max(1.0);
    let levels_per_update = how_much_prestige(ahead).floor() - how_much_prestige(total).floor();
    if levels_per_update < 1.0 {
        return target;
    }
    let frames = (g.t % 15) as i32 + 1;
    target * (1.0 - 0.9f64.powi(frames))
}

/// `#ascendNumber`: a `.roundedPanel` 115px left of the Legacy button's
/// right edge, 22px below its top.
fn ascend_number(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, button: &PxRect, pending: f64, hover: bool) {
    let text = format!("+{}", simple_beautify(pending));
    let style = TextStyle::new(ASCEND_FONT, 0xffffffff).shadows(if hover { ASCEND_SHADOW_LIT } else { ASCEND_SHADOW });
    let w = css::text_width(&style, &text);
    let panel = PxRect::new(button.right() - 115.0 - w, button.y + 22.0, w, 38.0);
    let opts = BlitOpts { keep_text: false, ..Default::default() };
    css::tiled(screen, sprites, css, "roundedPanelBGS.png", &PxRect::new(panel.x, panel.y, w, 36.0), (0.0, 0.0), (true, false), &opts);
    css::image(screen, sprites, css, "bracketPanelLeftS.png", None, &PxRect::new(panel.x - 16.0, panel.y, 16.0, 36.0), &opts);
    css::image(screen, sprites, css, "bracketPanelRightS.png", None, &PxRect::new(panel.right(), panel.y, 18.0, 36.0), &opts);
    css::text_in(screen, css, &PxRect::new(panel.x, panel.y + 9.0, w, 14.0), Align::Left, &text, &style);
    let mut h = hit(css, "ascendNumberBadge", &PxRect::new(panel.x - 16.0, panel.y, w + 34.0, 36.0), 19);
    h.on_click = Some(HitAction::OpenAscendPrompt);
    h.tooltip = Some(TooltipSource::Ascend);
    screen.add_hit(h);
}

/// `SimpleBeautify`: the integer with thousands separators.
fn simple_beautify(v: f64) -> String {
    let digits = format!("{:.0}", v.floor().max(0.0));
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/* --------------------------------------------------------------------------
   News ticker (`Game.TickerDraw`, `.commentsText`, `riseUp`/`riseAway`)
   -------------------------------------------------------------------------- */

/// Marks a fortune in `UiState::last_ticker`/`old_ticker`.
const FORTUNE_MARK: char = '\u{1}';

enum News {
    Plain(String),
    Fortune(String),
    Quote(String, String),
}

impl News {
    fn parse(stored: &str) -> News {
        if let Some(text) = stored.strip_prefix(FORTUNE_MARK) {
            return News::Fortune(collapse(&strip_html(text)));
        }
        if let (Some(qs), Some(qe)) = (stored.find("<q>"), stored.find("</q>")) {
            let quote = collapse(&strip_html(&stored[qs + 3..qe.max(qs + 3)]));
            let sig = match (stored.find("<sig>"), stored.find("</sig>")) {
                (Some(ss), Some(se)) if se > ss => collapse(&strip_html(&stored[ss + 5..se])),
                _ => String::new(),
            };
            return News::Quote(quote, sig);
        }
        let text = collapse(&strip_html(stored));
        // `NEWS = loc("News :").replace(' ', '&nbsp;') + ' '`.
        News::Plain(match text.strip_prefix("News : ") {
            Some(rest) => format!("News\u{a0}: {rest}"),
            None => text,
        })
    }

    /// The text as one line, quotes with their signature.
    fn plain(&self) -> String {
        match self {
            News::Plain(t) | News::Fortune(t) => t.clone(),
            News::Quote(q, s) if s.is_empty() => format!("\"{q}\""),
            News::Quote(q, s) => format!("\"{q}\" — {s}"),
        }
    }
}

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Greedy wrap where the first line starts `indent` px in.
fn wrap_indented(font: &Font, text: &str, w: f64, indent: f64) -> Vec<(String, f64)> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    let mut lead = indent;
    for word in text.split(' ').filter(|s| !s.is_empty()) {
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        let cw = css::measure(font, &cand, 0.0);
        if !cur.is_empty() && lead + cw > w {
            let done = std::mem::replace(&mut cur, word.to_string());
            let dw = css::measure(font, &done, 0.0);
            lines.push((done, lead + dw));
            lead = 0.0;
        } else {
            cur = cand;
        }
    }
    let cw = css::measure(font, &cur, 0.0);
    lines.push((cur, lead + cw));
    lines
}

thread_local! {
    /// Wrapped lines of the last few tickers: `(text, width, lines)`.
    static WRAP_CACHE: RefCell<Vec<(String, f64, Vec<(String, f64)>)>> = const { RefCell::new(Vec::new()) };
}

fn wrapped(font: &Font, text: &str, w: f64, indent: f64) -> Vec<(String, f64)> {
    WRAP_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        let key = format!("{}{}{indent}{text}", font.size, font.italic as u8);
        if let Some((_, _, lines)) = c.iter().find(|(k, cw, _)| *k == key && *cw == w) {
            return lines.clone();
        }
        let lines = wrap_indented(font, text, w, indent);
        if c.len() >= 6 {
            c.remove(0);
        }
        c.push((key, w, lines.clone()));
        lines
    })
}

/// CSS `ease`: `cubic-bezier(0.25, 0.1, 0.25, 1)`.
fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    let bez = |a: f64, b: f64, s: f64| 3.0 * a * s * (1.0 - s).powi(2) + 3.0 * b * s * s * (1.0 - s) + s.powi(3);
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(0.25, 0.25, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bez(0.1, 1.0, (lo + hi) / 2.0)
}

fn ticker(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    css: &Css,
    bx: &PxRect,
    hover: bool,
) {
    let fortune = g.ticker_effect.as_ref().is_some_and(|(t, _)| t.starts_with("fortune"));
    let current = if fortune { format!("{FORTUNE_MARK}{}", g.ticker) } else { g.ticker.clone() };
    if state.last_ticker != current {
        state.old_ticker = std::mem::replace(&mut state.last_ticker, current);
        state.ticker_start_t = g.t;
    }
    // `riseUp` / `riseAway`: 1s, `ease`, 20px. The first ticker appears at once.
    let t = if state.old_ticker.is_empty() {
        1.0
    } else {
        ease(g.t.saturating_sub(state.ticker_start_t) as f64 / g.fps.max(1.0))
    };
    if hover {
        css::clip(screen, css, &PxRect::new(bx.x - TICKER_INSET, 0.0, bx.w + 2.0 * TICKER_INSET, css.vh));
    } else {
        css::clip(screen, css, bx);
    }
    if t < 1.0 {
        let old = state.old_ticker.clone();
        news(screen, sprites, css, bx, &News::parse(&old), -20.0 * t, 1.0 - t, hover);
    }
    let cur = state.last_ticker.clone();
    news(screen, sprites, css, bx, &News::parse(&cur), 20.0 * (1.0 - t), t, hover);
    css::unclip(screen);
}

/// One `.commentsText` block at vertical offset `dy` and `opacity`.
#[allow(clippy::too_many_arguments)]
fn news(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, bx: &PxRect, item: &News, dy: f64, opacity: f64, hover: bool) {
    if opacity <= 0.0 {
        return;
    }
    let top = bx.y + 16.0 + dy;
    let shadows = if hover { TICKER_HOVER_SHADOW } else { SHADOW_SOFT };
    let line_box = |i: usize| PxRect::new(bx.x, top + i as f64 * TICKER_LINE, bx.w, TICKER_LINE);
    match item {
        News::Plain(text) => {
            let style = TextStyle::new(TICKER_FONT, 0xffffffff).shadows(shadows).opacity(opacity);
            for (i, (line, _)) in wrapped(&TICKER_FONT, text, bx.w, 0.0).iter().enumerate() {
                css::text_in(screen, css, &line_box(i), Align::Center, line, &style);
            }
        }
        News::Fortune(text) => {
            let (color, sh) = if hover { (0xffd2ff00, FORTUNE_HOVER_SHADOW) } else { (0xffade000, shadows) };
            let style = TextStyle::new(TICKER_FONT, color).shadows(sh).opacity(opacity);
            let lines = wrapped(&TICKER_FONT, text, bx.w, 16.0);
            let m = line_metrics(&TICKER_FONT);
            for (i, (line, lw)) in lines.iter().enumerate() {
                let r = line_box(i);
                let x = r.x + (r.w - lw) / 2.0;
                let baseline = r.y + m.baseline_in(TICKER_LINE);
                let mut pen = x;
                if i == 0 {
                    // The 48px icon at `scale(0.5)`, `left:-4px; top:-2px`, middle-aligned.
                    let icon = PxRect::new(x + 8.0 - 12.0 - 4.0, baseline - 4.0 - 2.0 - 12.0, 24.0, 24.0);
                    let opts = BlitOpts { alpha_scale: opacity, ..Default::default() };
                    css::icon(screen, sprites, css, "icons.png", [29, 8], &icon, &opts);
                    pen += 16.0;
                }
                css::text(screen, css, pen, baseline, line, &style);
            }
        }
        News::Quote(quote, sig) => {
            let qfont = TICKER_FONT.italic();
            let style = TextStyle::new(qfont, 0xffffffff).shadows(shadows).opacity(opacity);
            let lines = wrapped(&qfont, quote, bx.w, 0.0);
            for (i, (line, _)) in lines.iter().enumerate() {
                css::text_in(screen, css, &line_box(i), Align::Center, line, &style);
            }
            if !sig.is_empty() {
                // `sig:before { content:"-"; padding-left:64px }`, centered, 70% size and opacity.
                let s = TextStyle::new(SIG_FONT, 0xffffffff).shadows(shadows).opacity(opacity * 0.7);
                let text = format!("-{sig}");
                let w = 64.0 + css::text_width(&s, &text);
                let y = top + lines.len() as f64 * TICKER_LINE;
                let r = PxRect::new(bx.x + (bx.w - w) / 2.0 + 64.0, y, w - 64.0, SIG_FONT.size);
                css::text_in(screen, css, &r, Align::Left, &text, &s);
            }
        }
    }
}

/* --------------------------------------------------------------------------
   Sugar lumps (`#lumps`, z-index 10000)
   -------------------------------------------------------------------------- */

pub(crate) fn render_lumps(screen: &mut ScreenBuffer, state: &UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    if !g.can_lumps() || g.ascension_mode == 1 {
        return;
    }
    let css = v.css;
    // `left:-8px; bottom:-12px` of `#comments`.
    let bx = PxRect::new(v.lay.mid.x - 8.0, COMMENTS_H + 12.0 - 32.0, 32.0, 32.0);
    let hover = css.hover(state, &bx);
    let frames = lump_frames(g, g.current_time_ms());
    let icon_y = bx.y + if hover { -10.0 } else { -8.0 };
    let icon = PxRect::new(bx.x - 8.0, icon_y, 48.0, 48.0);
    let src = |c: [u16; 2]| [c[0] as f64 * 48.0, c[1] as f64 * 48.0, 48.0, 48.0];
    // `filter: drop-shadow(0 3px 2px #000)` on the whole `#lumps`.
    paint::drop_shadow(screen, sprites, &css, "icons.png", src(frames.base), &icon, 3.0, 2.0, 1.0);
    css::icon(screen, sprites, &css, "icons.png", frames.base, &icon, &BlitOpts::default());
    if frames.alpha > 0.0 {
        let opts = BlitOpts { alpha_scale: frames.alpha, ..Default::default() };
        css::icon(screen, sprites, &css, "icons.png", frames.next, &icon, &opts);
    }
    let amount = fmt(g, g.lumps, 0);
    let style = TextStyle::new(LUMP_FONT, 0xff66ccff).shadows(SHADOW_SOFT);
    css::text_in(screen, &css, &PxRect::new(bx.x + 36.0, bx.y + 6.0, 200.0, 12.0), Align::Left, &amount, &style);
    let mut h = hit(&css, "sugarLump", &bx, 20);
    h.on_click = Some(HitAction::ClickLump);
    h.tooltip = Some(TooltipSource::Lump);
    screen.add_hit(h);
}
