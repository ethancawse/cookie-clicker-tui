//! Info (`Game.onMenu == "log"`): `Game.updateLog` rendered from its HTML,
//! laid out once per menu width, plus the hidden madeleine.

use std::cell::RefCell;
use std::rc::Rc;

use cookie_engine::data::UPDATE_LOG;
use cookie_engine::GameState;

use super::flow::{self, Bx, Deco, Inl, Sty};
use super::{paint, tahoma, Ctx, Op, Page};
use crate::tui::screen::{HitAction, ScreenBuffer, TooltipSource};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::PxRect;
use crate::ui::state::UiState;

/// The Steam build's (`App`) parts of `Game.updateLog` that the web log
/// lacks: (anchor, html inserted right after the anchor).
const APP_PARTS: [(&str, &str); 2] = [
    (
        "<div class=\"title\">About</div>",
        "<div class=\"listing\" style=\"font-weight:bold;font-style:italic;opacity:0.5;\">Note: links will open in your web browser.</div>",
    ),
    (
        "<div class=\"listing\">&bull; the bank minigame flow is a little more exciting</div>",
        "<div class=\"listing\">&bull; new option to disable your game activity showing up in Discord</div>\
<div class=\"listing\">&bull; launch errors now provide the option to restart without mods</div>\
</div><div class=\"subsection update small\"><div class=\"title\">18/12/2021 - work it</div>\
<div class=\"listing\">&bull; added Steam Workshop support (lets you install mods and upload your own)</div>\
<div class=\"listing\">&bull; added Korean language support</div>\
<div class=\"listing\">&bull; added back \"short numbers\" option for non-english languages (uses english terms for the time being)</div>\
<div class=\"listing\">&bull; added tooltips on achievement notifications</div>\
<div class=\"listing\">&bull; added Discord rich presence support</div>",
    ),
];

thread_local! {
    static CACHE: RefCell<Option<((u64, u64), Rc<Page>)>> = const { RefCell::new(None) };
}

/// The laid-out log for a menu at `mx` that is `mw` wide.
pub(super) fn page(mx: f64, mw: f64) -> Rc<Page> {
    let key = (mx.to_bits(), mw.to_bits());
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some((k, p)) = c.as_ref() {
            if *k == key {
                return Rc::clone(p);
            }
        }
        let p = Rc::new(build(mx, mw));
        *c = Some((key, Rc::clone(&p)));
        p
    })
}

/// Content height including the madeleine's line while it is unclaimed.
pub(super) fn height(page: &Page, g: &GameState) -> f64 {
    page.h + if g.has_achiev("Olden days") { 0.0 } else { 50.0 }
}

/// `#oldenDays`: a right-aligned 48px line holding the half-size icon.
pub(super) fn draw_tail(screen: &mut ScreenBuffer, state: &UiState, g: &GameState, sprites: &mut SpriteAtlas, ctx: &Ctx, page: &Page) {
    if g.has_achiev("Olden days") || !ctx.visible(page.h, page.h + 50.0) {
        return;
    }
    let c = &ctx.c;
    let r = PxRect::new(ctx.view.right() - 48.0 + 12.0, page.h + ctx.dy + 12.0, 24.0, 24.0);
    let hover = c.hover(state, &r);
    paint::shadowed(screen, sprites, c, "icons.png", paint::icon_src([12, 3]), &r, if hover { 1.0 } else { 0.9 });
    let mut hit = c.hit("oldenDaysEgg", &r, 18);
    hit.on_click = Some(HitAction::WinOldenDays);
    hit.tooltip = Some(TooltipSource::Static(
        "<div class=\"name\">Forgotten Madeleine</div><div class=\"line\"></div>DashNet Farms remembers.".to_string(),
    ));
    screen.add_hit(hit);
}

enum Div {
    Section,
    Subsection,
    Title,
    Listing,
    Nested,
    Other,
}

enum Tok<'a> {
    Text(&'a str),
    Open { name: &'a str, class: &'a str, style: &'a str },
    Close(&'a str),
}

fn attr<'a>(tag: &'a str, name: &str) -> &'a str {
    let pat = format!("{name}=\"");
    tag.find(&pat)
        .and_then(|i| {
            let rest = &tag[i + pat.len()..];
            rest.find('"').map(|j| &rest[..j])
        })
        .unwrap_or("")
}

fn tokens(html: &str) -> Vec<Tok<'_>> {
    let mut out = Vec::new();
    let mut rest = html;
    while !rest.is_empty() {
        match rest.find('<') {
            Some(0) => {
                let end = rest.find('>').unwrap_or(rest.len() - 1);
                let tag = &rest[1..end];
                if let Some(name) = tag.strip_prefix('/') {
                    out.push(Tok::Close(name.trim()));
                } else {
                    let name = tag.split([' ', '/']).next().unwrap_or("");
                    out.push(Tok::Open { name, class: attr(tag, "class"), style: attr(tag, "style") });
                }
                rest = &rest[end + 1..];
            }
            Some(i) => {
                out.push(Tok::Text(&rest[..i]));
                rest = &rest[i..];
            }
            None => {
                out.push(Tok::Text(rest));
                rest = "";
            }
        }
    }
    out
}

fn decode(s: &str) -> String {
    s.replace("&bull;", "•").replace("&nbsp;", "\u{a0}").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

/// Inline `style` declarations the log uses. Returns `margin-left`.
fn apply_style(sty: &mut Sty, style: &str, parent_size: f64) -> f64 {
    let mut margin = 0.0;
    for decl in style.split(';') {
        let Some((k, v)) = decl.split_once(':') else {
            continue;
        };
        let v = v.trim();
        match k.trim() {
            "font-size" => {
                if let Some(p) = v.strip_suffix('%').and_then(|p| p.parse::<f64>().ok()) {
                    sty.font.size = parent_size * p / 100.0;
                }
            }
            "margin-left" => margin = v.trim_end_matches("px").parse().unwrap_or(0.0),
            "font-weight" => sty.font.bold = v == "bold",
            "font-style" => sty.font.italic = v == "italic",
            "opacity" => sty.opacity *= v.parse::<f64>().unwrap_or(1.0),
            _ => {}
        }
    }
    margin
}

struct Builder {
    page: Page,
    mx: f64,
    mw: f64,
    y: f64,
    /// The open listing: its x inset, base style and pending inline items.
    listing: Option<(f64, Sty)>,
    items: Vec<Inl>,
    /// Inline style stack inside a listing.
    stack: Vec<Sty>,
    /// A nested block's indent inside the listing.
    nested: Option<f64>,
    subsection: (bool, bool),
}

impl Builder {
    fn flush(&mut self) {
        let Some((inset, base)) = self.listing else {
            return;
        };
        if self.items.is_empty() {
            return;
        }
        let indent = inset + self.nested.unwrap_or(0.0);
        let x = self.mx + 16.0 + indent;
        let w = self.mw - 32.0 - indent;
        let laid = flow::layout(&self.items, Bx::new(x, self.y, w, base.font));
        self.y += laid.h;
        self.page.ops.push(Op::Flow(laid));
        self.items.clear();
    }

    fn cur(&self) -> Sty {
        *self.stack.last().expect("listing style")
    }
}

fn build(mx: f64, mw: f64) -> Page {
    let mut html = UPDATE_LOG.to_string();
    for (anchor, part) in APP_PARTS {
        if !html.contains(part) {
            html = html.replacen(anchor, &format!("{anchor}{part}"), 1);
        }
    }
    let mut b = Builder {
        page: Page::default(),
        mx,
        mw,
        y: 0.0,
        listing: None,
        items: Vec::new(),
        stack: Vec::new(),
        nested: None,
        subsection: (false, false),
    };
    let mut divs: Vec<Div> = Vec::new();
    let mut title = String::new();
    let mut in_title = false;
    let mut in_section = false;
    for t in tokens(&html) {
        match t {
            Tok::Text(s) => {
                if in_title || in_section {
                    title.push_str(&decode(s));
                } else if b.listing.is_some() {
                    let sty = b.cur();
                    b.items.push(Inl::Text(decode(s), sty));
                }
            }
            Tok::Open { name: "div", class, style } => {
                if class == "section" {
                    in_section = true;
                    title.clear();
                    divs.push(Div::Section);
                } else if class.starts_with("subsection") {
                    b.subsection = (class.contains("update"), class.contains("small"));
                    b.y += 8.0;
                    divs.push(Div::Subsection);
                } else if class == "title" {
                    in_title = true;
                    title.clear();
                    divs.push(Div::Title);
                } else if class.starts_with("listing") {
                    let mut base = Sty::new(tahoma(13.0), if class.contains("warning") { 0xffcc0000 } else { 0xffffffff });
                    let inset = apply_style(&mut base, style, 14.0);
                    b.listing = Some((inset, base));
                    b.stack = vec![base];
                    b.y += 3.0;
                    divs.push(Div::Listing);
                } else if b.listing.is_some() {
                    b.flush();
                    let mut sty = b.cur();
                    let size = sty.font.size;
                    let margin = apply_style(&mut sty, style, size);
                    b.nested = Some(margin);
                    b.stack.push(sty);
                    divs.push(Div::Nested);
                } else {
                    divs.push(Div::Other);
                }
            }
            Tok::Close("div") => match divs.pop() {
                Some(Div::Section) => {
                    in_section = false;
                    b.page.ops.push(Op::Section { y: b.y + 12.0, title: "Info" });
                    b.y += 12.0 + 42.0 + 12.0;
                }
                Some(Div::Subsection) => b.y += 8.0,
                Some(Div::Title) => {
                    in_title = false;
                    let (update, small) = b.subsection;
                    let color = if update && !small { 0x6699cc } else { 0xffffff };
                    b.y += 6.0;
                    let h = b.page.title(mx, b.y, mw, title.trim(), color, small);
                    b.y += h + 8.0;
                }
                Some(Div::Listing) => {
                    b.flush();
                    b.listing = None;
                    b.stack.clear();
                    b.y += 3.0;
                }
                Some(Div::Nested) => {
                    b.flush();
                    b.nested = None;
                    b.stack.pop();
                }
                _ => {}
            },
            Tok::Open { name: "br", .. } => {
                if b.listing.is_some() {
                    b.items.push(Inl::Br);
                }
            }
            Tok::Open { name, class, style } if b.listing.is_some() => {
                let mut sty = b.cur();
                match name {
                    "b" => {
                        sty.font.bold = true;
                        sty.opacity *= 0.6;
                    }
                    "i" => sty.font.italic = true,
                    "a" => {
                        sty.color = if class == "orangeLink" { 0xfff65f4d } else { 0xffcccccc };
                        sty.deco = Deco::Underline;
                    }
                    _ => {}
                }
                let size = sty.font.size;
                apply_style(&mut sty, style, size);
                b.stack.push(sty);
            }
            Tok::Close(name) if b.listing.is_some() && matches!(name, "b" | "i" | "a" | "span") => {
                if b.stack.len() > 1 {
                    b.stack.pop();
                }
            }
            _ => {}
        }
    }
    b.page.h = b.y;
    b.page
}
