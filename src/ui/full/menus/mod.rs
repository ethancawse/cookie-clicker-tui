//! `#menu`: Options (`prefs`), Statistics (`stats`, including achievements)
//! and Info (`log`) inside `#centerArea`, after `Game.UpdateMenu` (main.js)
//! and style.css, with the area's 17px scrollbar and wheel scrolling.
//!
//! Each page is built as a list of positioned operations in content
//! coordinates (y = 0 at the top of `#menu`), then drawn shifted by the
//! scroll offset, skipping whatever lies outside the visible area.

mod flow;
mod log;
mod paint;
mod prefs;
mod stats;

use cookie_engine::GameState;

use crate::tui::screen::{HitAction, HitRegion, ScreenBuffer, TooltipSource, WheelAction};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{self, line_metrics, measure, Align, Css, Family, Font, PxRect, SCROLLBAR_W};
use crate::ui::full::View;
use crate::ui::state::UiState;

use flow::{Inl, Laid, Sty, Vert};

/// Pixels scrolled per wheel notch, like Chrome on Windows.
const WHEEL_STEP: i32 = 100;

pub(crate) fn tahoma(size: f64) -> Font {
    Font::new(Family::Tahoma, size)
}

/// Secondary listing labels stay distinct from white values on textured panels.
pub(crate) fn sty_b(size: f64) -> Sty {
    Sty::new(tahoma(size).bold(), 0xffffffff).opacity(0.78)
}

pub(crate) fn sty_n(size: f64) -> Sty {
    Sty::new(tahoma(size), 0xffffffff)
}

/// An `a.option` button.
pub(crate) struct Btn {
    pub lines: Vec<String>,
    pub font: Font,
    pub content_w: f64,
    pub align: Align,
    /// Margins: top, right, bottom, left.
    pub margin: [f64; 4],
    pub warning: bool,
    pub off: bool,
    pub disabled: bool,
    /// `.prefButton` status light.
    pub light: Option<bool>,
    pub color: u32,
    pub id: String,
    pub action: Option<HitAction>,
    pub tooltip: Option<TooltipSource>,
    pub z: i32,
}

impl Btn {
    /// `a.option.smallFancyButton`: 130px wide, right-aligned, wrapping.
    pub fn fancy(label: &str, id: impl Into<String>, action: HitAction) -> Self {
        let font = paint::fancy(12.0);
        Btn {
            lines: css::wrap(&font, label, 130.0),
            font,
            content_w: 130.0,
            align: Align::Right,
            margin: [2.0, 4.0, 2.0, 0.0],
            warning: false,
            off: false,
            disabled: false,
            light: None,
            color: 0xcccccc,
            id: id.into(),
            action: Some(action),
            tooltip: None,
            z: 18,
        }
    }
    /// A `width: auto` option with centered text and a minimum content width.
    pub fn auto(label: &str, font: Font, min_w: f64, id: impl Into<String>, action: HitAction) -> Self {
        let w = measure(&font, label, 0.0).max(min_w);
        Btn { lines: vec![label.to_string()], font, content_w: w, align: Align::Center, ..Btn::fancy("", id, action) }
    }
    /// `Game.WritePrefButton`: `a.smallFancyButton.prefButton.option`.
    pub fn pref(text: &str, on: bool, id: impl Into<String>, action: HitAction) -> Self {
        Btn { light: Some(on), off: !on, z: 17, ..Btn::fancy(text, id, action) }
    }
    pub fn tooltip(mut self, t: Option<TooltipSource>) -> Self {
        self.tooltip = t;
        self
    }
    pub fn border_w(&self) -> f64 {
        self.content_w + 2.0 * paint::OPT_PAD.1 + 2.0
    }
    pub fn border_h(&self) -> f64 {
        self.lines.len().max(1) as f64 * self.font.size + 2.0 * paint::OPT_PAD.0 + 2.0
    }
    fn margin_h(&self) -> f64 {
        self.border_h() + self.margin[0] + self.margin[2]
    }
    /// The flow item for this button (`vertical-align: middle`).
    pub fn inl(&self, key: usize, parent: &Font) -> Inl {
        Inl::Atom { key, w: self.border_w() + self.margin[1] + self.margin[3], v: Vert::middle(self.margin_h(), parent) }
    }
}

pub(crate) enum Atom {
    Button(Btn),
    /// `Game.WriteSlider` `.sliderBox`.
    Slider { music: bool },
    /// The `Language: English` tag of the language listing.
    LangTag(String),
    /// The scaled globe icon next to it.
    Globe,
    /// `.price.plain` with its 16px icon and optional tiny-cookie hit id.
    Price { icon: &'static str, text: String, tiny: Option<String> },
    /// Challenge mode icon: `transform: scale(0.5)` with negative margins.
    Mode { icon: [u16; 2], text_w: f64, tip: String },
    /// Info's hidden madeleine.
    Olden,
}

/// A float of `.trophy` sprites.
pub(crate) struct Trophies {
    pub x: f64,
    pub y: f64,
    pub step_x: f64,
    pub cols: usize,
    pub items: Vec<Trophy>,
}

pub(crate) struct Trophy {
    pub file: &'static str,
    pub src: [f64; 4],
    pub id: String,
    pub tip: String,
}

/// A `.listing.crateBox` of upgrade or achievement crates.
pub(crate) struct Crates {
    /// Top-left of the first crate's box.
    pub x: f64,
    pub y: f64,
    pub step: f64,
    pub cols: usize,
    pub upgrade: bool,
    pub mode: &'static str,
    pub ids: Vec<usize>,
}

pub(crate) enum Op {
    Section { y: f64, title: &'static str },
    Block(PxRect),
    Title { r: PxRect, lines: Vec<String>, size: f64, color: u32, alpha: f64 },
    Flow(Laid),
    Icon { r: PxRect, icon: [u16; 2] },
    Gift { r: PxRect, can: bool, tip_send: String, tip_redeem: String },
    Trophies(Trophies),
    Crates(Crates),
    Hit { r: PxRect, id: String, tip: String },
}

#[derive(Default)]
pub(crate) struct Page {
    pub ops: Vec<Op>,
    pub atoms: Vec<Atom>,
    pub h: f64,
}

impl Page {
    pub fn atom(&mut self, a: Atom) -> usize {
        self.atoms.push(a);
        self.atoms.len() - 1
    }
    /// A `.listing` (padding 3px 16px, Tahoma 13px) at `*y`.
    pub fn listing(&mut self, y: &mut f64, x: f64, w: f64, items: &[Inl], align: Align) -> f64 {
        *y += 3.0;
        let laid = flow::layout(items, flow::Bx::new(x + 16.0, *y, w - 32.0, tahoma(13.0)).align(align));
        let h = laid.h;
        *y += h + 3.0;
        self.ops.push(Op::Flow(laid));
        h
    }
    /// `.subsection div.title` (wrapping) whose box starts at `y`; returns
    /// its height.
    pub fn title(&mut self, x: f64, y: f64, w: f64, text: &str, color: u32, small: bool) -> f64 {
        let size = if small { 16.0 } else { 22.0 };
        let lines = css::wrap(&Font::new(Family::Merriweather, size), text, w - 16.0);
        let h = lines.len().max(1) as f64 * size + 14.0;
        self.ops.push(Op::Title { r: PxRect::new(x, y, w, h), lines, size, color, alpha: if small { 0.8 } else { 1.0 } });
        h
    }
}

/// Per-frame drawing context.
pub(crate) struct Ctx {
    pub c: Css,
    /// `#centerArea` minus its scrollbar.
    pub view: PxRect,
    /// Content y → screen y.
    pub dy: f64,
}

impl Ctx {
    fn visible(&self, top: f64, bottom: f64) -> bool {
        bottom + self.dy > self.view.y && top + self.dy < self.view.bottom()
    }
}

/// Draw the open menu (`g.on_menu`) into the `#centerArea` box `area`.
pub fn render(screen: &mut ScreenBuffer, state: &mut UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View, area: PxRect) {
    let c = v.css;
    let (key, close_id) = match g.on_menu.as_str() {
        "prefs" => ("options", "closePrefsMenu"),
        "stats" => ("stats", "closeStatsMenu"),
        "log" => ("info", "closeInfoMenu"),
        _ => return,
    };
    let mw = (area.w - SCROLLBAR_W).max(0.0);
    let view = PxRect::new(area.x, area.y, mw, area.h);
    let mx = area.x;

    let log_page;
    let built;
    let page: &Page = match key {
        "options" => {
            built = prefs::build(state, g, mx, mw);
            &built
        }
        "stats" => {
            let (p, anchors) = stats::build(g, mx, mw);
            if state.stats_tab != state.stats_tab_synced {
                let y = match state.stats_tab.as_str() {
                    "upgrades" => anchors.0,
                    "achievs" => anchors.1,
                    _ => 0.0,
                };
                state.scroll_set("stats", y.round() as usize);
                state.stats_tab_synced = state.stats_tab.clone();
            }
            built = p;
            &built
        }
        _ => {
            log_page = log::page(mx, mw);
            &log_page
        }
    };
    let content_h = match key {
        "info" => log::height(page, g),
        _ => page.h,
    };
    let max_scroll = (content_h - area.h).max(0.0).round() as usize;
    let scroll = state.scroll_get(key).min(max_scroll);
    state.scroll_set(key, scroll);
    let ctx = Ctx { c, view, dy: area.y - scroll as f64 };

    // Hits clip to whole cells around the area; pixels clip exactly.
    let cell_w = c.cw / c.zoom;
    let cell_h = c.ch / c.zoom;
    let cx0 = (area.x / cell_w).floor() as i32;
    let cy0 = (area.y / cell_h).floor() as i32;
    let cx1 = (view.right() / cell_w).ceil() as i32;
    let cy1 = (area.bottom() / cell_h).ceil() as i32;
    screen.push_clip(cx0, cy0, cx1 - cx0, cy1 - cy0);
    css::clip(screen, &c, &view);

    let mut scroll_hit = c.hit(format!("{key}ScrollArea"), &area, 11);
    scroll_hit.on_wheel = Some(WheelAction::Scroll { key: key.to_string(), step: WHEEL_STEP, max: max_scroll });
    screen.add_hit(scroll_hit);

    draw_page(screen, state, g, sprites, &ctx, page);
    if key == "info" {
        log::draw_tail(screen, state, g, sprites, &ctx, page);
    }

    // `.menuClose` scrolls with the menu.
    let cw = paint::menu_close_w();
    let close = PxRect::new(view.right() - cw, ctx.dy, cw, 44.0);
    if ctx.visible(0.0, 44.0) {
        let hover = c.hover(state, &close);
        paint::menu_close(screen, &c, &close, hover);
        let mut hit = c.hit(close_id, &close, 18);
        hit.on_click = Some(HitAction::ShowMenu(String::new()));
        screen.add_hit(hit);
    }
    css::unclip(screen);
    screen.pop_clip();

    let track = PxRect::new(view.right(), area.y, SCROLLBAR_W, area.h);
    css::scrollbar(screen, &c, &track, content_h.max(area.h), scroll as f64);
}

fn draw_page(screen: &mut ScreenBuffer, state: &UiState, g: &GameState, sprites: &mut SpriteAtlas, ctx: &Ctx, page: &Page) {
    let c = ctx.c;
    let vis = (ctx.view.y, ctx.view.bottom());
    for op in &page.ops {
        match op {
            Op::Section { y, title } => {
                if ctx.visible(*y, y + 42.0) {
                    paint::section(screen, &c, &PxRect::new(ctx.view.x, y + ctx.dy, ctx.view.w, 42.0), title);
                }
            }
            Op::Block(r) => {
                if ctx.visible(r.y - 2.0, r.bottom() + 2.0) {
                    paint::block(screen, &c, &r.offset(0.0, ctx.dy));
                }
            }
            Op::Title { r, lines, size, color, alpha } => {
                if ctx.visible(r.y - 6.0, r.bottom() + 6.0) {
                    paint::subsection_title(screen, &c, &r.offset(0.0, ctx.dy), lines, *size, *color, *alpha);
                }
            }
            Op::Flow(laid) => {
                let (Some(first), Some(last)) = (laid.lines.first(), laid.lines.last()) else {
                    continue;
                };
                if !ctx.visible(first.0 - 16.0, last.1 + 16.0) {
                    continue;
                }
                flow::draw(screen, &c, laid, ctx.dy, vis, |screen, key, x, top| {
                    draw_atom(screen, state, g, sprites, ctx, &page.atoms[key], x, top);
                });
            }
            Op::Icon { r, icon } => {
                if ctx.visible(r.y, r.bottom() + 6.0) {
                    paint::shadowed(screen, sprites, &c, "icons.png", paint::icon_src(*icon), &r.offset(0.0, ctx.dy), 1.0);
                }
            }
            Op::Gift { r, can, tip_send, tip_redeem } => {
                if ctx.visible(r.y, r.bottom()) {
                    prefs::draw_gift(screen, state, sprites, ctx, &r.offset(0.0, ctx.dy), *can, tip_send, tip_redeem);
                }
            }
            Op::Trophies(t) => stats::draw_trophies(screen, state, sprites, ctx, t),
            Op::Crates(cr) => stats::draw_crates(screen, state, g, sprites, ctx, cr),
            Op::Hit { r, id, tip } => {
                let r = r.offset(0.0, ctx.dy);
                if ctx.visible(r.y - ctx.dy, r.bottom() - ctx.dy) {
                    let mut hit = c.hit(id.clone(), &r, 16);
                    hit.tooltip = Some(TooltipSource::Static(tip.clone()));
                    screen.add_hit(hit);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_atom(screen: &mut ScreenBuffer, state: &UiState, g: &GameState, sprites: &mut SpriteAtlas, ctx: &Ctx, atom: &Atom, x: f64, top: f64) {
    let c = &ctx.c;
    match atom {
        Atom::Button(b) => {
            let r = PxRect::new(x + b.margin[3], top + b.margin[0], b.border_w(), b.border_h());
            draw_button(screen, state, sprites, c, b, &r);
        }
        Atom::Slider { music } => {
            let r = PxRect::new(x, top, 218.0, 39.0);
            let hover = c.hover(state, &r);
            paint::frame(screen, sprites, c, &r, paint::FRAME, 1.0);
            let value = if *music { g.volume_music } else { g.volume }.round();
            let font = paint::fancy(13.0);
            let style = css::TextStyle::new(font, 0xffcccccc).shadows(paint::TEXT_SHADOW_1PX);
            let line = PxRect::new(r.x + 9.0, r.y + 5.0, 200.0, 13.0);
            css::text_in(screen, c, &line, Align::Left, if *music { "Volume (music)" } else { "Volume" }, &style);
            css::text_in(screen, c, &line, Align::Right, &format!("{value}%"), &style);
            let track = PxRect::new(r.x + 9.0, r.y + 22.0, 200.0, 12.0);
            paint::range(screen, c, &track, value, hover);
            // The thumb's center travels from 6px to 194px of the track.
            let (start, end) = (c.cx(track.x + 6.0).floor() as i32, c.cx(track.right() - 6.0).floor() as i32);
            let slide = HitAction::SlideVolume { start_x: start, len: end - start + 1, music: *music };
            let mut hit = c.hit(if *music { "volMusicTrack" } else { "volTrack" }, &r, 18);
            hit.on_click = Some(slide.clone());
            hit.on_slide = Some(slide);
            hit.on_wheel = Some(WheelAction::Volume { music: *music });
            screen.add_hit(hit);
        }
        Atom::LangTag(lang) => {
            let font = paint::fancy(12.0);
            let base = top + 2.0 + line_metrics(&font).baseline_in(12.0);
            let pre = "Language: ";
            let st = css::TextStyle::new(font, 0xffffffff).opacity(0.75);
            let w = css::text(screen, c, x + 8.0, base, pre, &st);
            css::text(screen, c, x + 8.0 + w, base, lang, &st.opacity(0.75 * 0.6));
        }
        Atom::Globe => {
            let r = PxRect::new(x, top - 4.0, 24.0, 24.0);
            paint::shadowed(screen, sprites, c, "icons.png", paint::icon_src([30, 29]), &r, 1.0);
        }
        Atom::Price { icon, text, tiny } => {
            css::image(screen, sprites, c, icon, None, &PxRect::new(x, top, 16.0, 16.0), &Default::default());
            let font = tahoma(13.0).bold();
            let base = top + Vert::text(&font).above;
            css::text(screen, c, x + 18.0, base, text, &css::TextStyle::new(font, 0xffffffff));
            if let Some(id) = tiny {
                let r = PxRect::new(x, top, 16.0, 16.0);
                let mut hit = c.hit(id.clone(), &r, 18);
                hit.on_click = Some(HitAction::ClickTinyCookie);
                hit.tooltip = Some(TooltipSource::Static(
                    "<div class=\"name\">Tiny Cookie</div><div class=\"line\"></div>Wait... is that a tiny clickable cookie?".to_string(),
                ));
                screen.add_hit(hit);
            }
        }
        Atom::Mode { icon, text_w, tip } => {
            let r = PxRect::new(x + 4.0, top - 12.0, 24.0, 24.0);
            paint::shadowed(screen, sprites, c, "icons.png", paint::icon_src(*icon), &r, 1.0);
            let mut hit = c.hit("challengeMode", &PxRect::new(x, top - 12.0, 24.0 + text_w, 24.0), 16);
            hit.tooltip = Some(TooltipSource::Static(tip.clone()));
            screen.add_hit(hit);
        }
        Atom::Olden => {
            let r = PxRect::new(x + 12.0, top + 12.0, 24.0, 24.0);
            paint::shadowed(screen, sprites, c, "icons.png", paint::icon_src([12, 3]), &r, 1.0);
            let mut hit = c.hit("oldenDaysEgg", &r, 18);
            hit.on_click = Some(HitAction::WinOldenDays);
            hit.tooltip = Some(TooltipSource::Static(
                "<div class=\"name\">Forgotten Madeleine</div><div class=\"line\"></div>DashNet Farms remembers.".to_string(),
            ));
            screen.add_hit(hit);
        }
    }
}

/// An `a.option` at border box `r`: hover, `.off`, `.disabled`, `.warning`.
pub(crate) fn draw_button(screen: &mut ScreenBuffer, state: &UiState, sprites: &mut SpriteAtlas, c: &Css, b: &Btn, r: &PxRect) {
    let hover = !b.disabled && c.hover(state, r);
    let (border, color) = match (b.warning, hover) {
        (true, false) => (paint::FRAME_WARNING, 0xcc0000),
        (true, true) => (paint::FRAME_WARNING_HOVER, 0xff3333),
        (false, true) => (paint::FRAME_HOVER, 0xffffff),
        (false, false) => (paint::FRAME, b.color),
    };
    let alpha = if b.off || b.disabled { 0.5 } else { 1.0 };
    paint::option_button(screen, sprites, c, r, &b.lines, b.font, b.align, border, color, alpha);
    if let Some(on) = b.light {
        paint::pref_light(screen, c, r, on, alpha);
    }
    if !b.id.is_empty() {
        let mut hit: HitRegion = c.hit(b.id.clone(), r, b.z);
        if !b.disabled {
            hit.on_click = b.action.clone();
        }
        hit.tooltip = b.tooltip.clone();
        screen.add_hit(hit);
    }
}
