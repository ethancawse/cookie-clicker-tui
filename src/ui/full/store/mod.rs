//! `#sectionRight`: the store after `index.html` and `style.css` — `#storeTitle`,
//! the `.storeSection` shelves of upgrade crates (`#toggleUpgrades`,
//! `#techUpgrades`, `#vaultUpgrades`, `#upgrades`) that open on `:hover`, and
//! `#products`, all in one column scrolled with its own scrollbar.

mod paint;
mod products;

use std::cell::RefCell;

use cookie_engine::data::{Pool, UPGRADES};
use cookie_engine::GameState;

use crate::tui::screen::{BlitOpts, HitAction, HitRegion, ScreenBuffer, TooltipSource, WheelAction};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{self, Align, Css, Family, Font, PxRect, Shadow, TextStyle, SCROLLBAR_W, SHADOW_SOFT, STORE_W};
use crate::ui::full::View;
use crate::ui::state::{PanelRect, UiState};

/// `.storeSection { padding-top: 16px }`: the beam each section starts with.
const BEAM: f64 = 16.0;
/// `#storeTitle`: 28px line plus 8px padding.
const TITLE_H: f64 = 44.0;
/// `#upgrades.hasMenu`: the `#storeBuyAll` bar above the crates.
const MENU_H: f64 = 22.0;
/// `#store:after`: the gradient hanging below the store, inside the scroll.
const TAIL_H: f64 = 64.0;
/// Chrome scrolls 100px per wheel notch.
const WHEEL_STEP: i32 = 100;

/// `.storeSection:before`: the section name shown on `:hover`.
const LABEL_SHADOWS: [Shadow; 4] = [
    Shadow::new(0.0, 1.0, 1.0, 0xff360e00),
    Shadow::new(0.0, -1.0, 1.0, 0xff360e00),
    Shadow::new(1.0, 0.0, 1.0, 0xff360e00),
    Shadow::new(-1.0, 0.0, 1.0, 0xff360e00),
];
const PRE_SHADOW: [Shadow; 1] = [Shadow::new(0.0, 1.0, 0.0, 0xff000000)];
const PRE_GLOW: [Shadow; 3] = [
    Shadow::new(0.0, 1.0, 0.0, 0xff000000),
    Shadow::new(0.0, 0.0, 1.0, 0xffffffff),
    Shadow::new(0.0, 0.0, 4.0, 0xffffffff),
];

const BUY_ALL_TIP: &str = "<div class=\"name\">Buy all upgrades</div><div class=\"line\"></div>Will <b>instantly purchase</b> every upgrade you can afford, starting from the cheapest one.<br>Upgrades in the <b>vault</b> will not be auto-purchased.<br>You may place an upgrade into the vault by <b>Shift-clicking</b> on it.";

/// The upgrade sections in DOM order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shelf {
    Toggle,
    Tech,
    Vault,
    Upgrades,
}

impl Shelf {
    const ALL: [Shelf; 4] = [Shelf::Toggle, Shelf::Tech, Shelf::Vault, Shelf::Upgrades];

    /// Hit-id context, as in the cell renderer.
    fn tag(self) -> &'static str {
        match self {
            Shelf::Toggle => "toggle",
            Shelf::Tech => "tech",
            Shelf::Vault => "vault",
            Shelf::Upgrades => "store",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Shelf::Toggle => "Switches",
            Shelf::Tech => "Research",
            Shelf::Vault => "Vault",
            Shelf::Upgrades => "Upgrades",
        }
    }
    /// Crate pitch: 48px plus 6px margins, or `#vaultUpgrades .crate`'s
    /// `scale(0.5)` with `margin: -9px`.
    fn pitch(self) -> f64 {
        if self == Shelf::Vault { 30.0 } else { 60.0 }
    }
    fn cols(self) -> usize {
        (STORE_W / self.pitch()) as usize
    }
}

/// One `.storeSection` in store coordinates (0 = top of `#store`).
struct ShelfBox<'a> {
    shelf: Shelf,
    items: &'a [usize],
    top: f64,
    /// `#storeBuyAll` height above the crates.
    menu: f64,
    /// Height below the beam.
    h: f64,
}

impl ShelfBox<'_> {
    fn bottom(&self) -> f64 {
        self.top + BEAM + self.h
    }
}

struct StoreLayout<'a> {
    shelves: [Option<ShelfBox<'a>>; Shelf::ALL.len()],
    /// Top of `#products`.
    products: f64,
    /// Scrollable height, `#store:after` included.
    height: f64,
}

/// Stack the sections; `open` says which show every row (`:hover`, or kept
/// expanded by the shelf toggles of the other display modes).
fn layout(groups: &[Vec<usize>; Shelf::ALL.len()], menu: bool, open: impl Fn(Shelf) -> bool) -> StoreLayout<'_> {
    let mut y = TITLE_H;
    let shelves = Shelf::ALL.map(|shelf| {
        let items = &groups[shelf as usize];
        // `RebuildUpgrades` hides empty sections except `#upgrades`.
        if items.is_empty() && shelf != Shelf::Upgrades {
            return None;
        }
        let menu = if menu && shelf == Shelf::Upgrades { MENU_H } else { 0.0 };
        let min_h = menu + shelf.pitch();
        let h = if open(shelf) {
            (menu + items.len().div_ceil(shelf.cols()) as f64 * shelf.pitch()).max(min_h)
        } else {
            min_h
        };
        let section = ShelfBox { shelf, items, top: y, menu, h };
        y += BEAM + h;
        Some(section)
    });
    StoreLayout { shelves, products: y, height: y + products::height() + TAIL_H }
}

/// The pointer, unless a modal layer takes it.
fn pointer(state: &UiState, g: &GameState, css: &Css) -> Option<(f64, f64)> {
    if g.prompt_on || state.custom_modal.is_some() || state.show_help {
        return None;
    }
    css.mouse(state)
}

fn visible(vp: &PxRect, r: &PxRect) -> bool {
    r.bottom() > vp.y && r.y < vp.bottom() && r.right() > vp.x && r.x < vp.right()
}

/// A hit region for the part of `r` inside the store viewport.
fn hit(css: &Css, id: impl Into<String>, r: &PxRect, vp: &PxRect, z: i32) -> Option<HitRegion> {
    let v = r.intersect(vp);
    if v.is_empty() {
        return None;
    }
    let h = css.hit(id, &v, z);
    (h.w > 0 && h.h > 0).then_some(h)
}

/// `:hover`, on the same cells that take the click.
fn over(state: &UiState, live: bool, h: &HitRegion) -> bool {
    live && PanelRect { x: h.x, y: h.y, w: h.w, h: h.h }.contains(state.mouse.x, state.mouse.y)
}

/// `.storePre` / `.storePreButton` text: 14px bold small caps, dimmed until
/// selected or hovered.
fn pre_style(lit: bool) -> TextStyle<'static> {
    let style = TextStyle::new(Font::new(Family::Tahoma, 14.0).bold().small_caps(), 0xffffffff);
    if lit { style.shadows(&PRE_GLOW) } else { style.shadows(&PRE_SHADOW).opacity(0.75) }
}

/// `.storePre`: `darkNoise.jpg` with a 4px inset shadow.
fn pre_bar(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, r: &PxRect) {
    css::tiled(screen, sprites, css, "darkNoise.jpg", r, (0.0, 0.0), (true, true), &BlitOpts::default());
    paint::inset_shadow(screen, css, r, 4.0, 0xff000000, &BlitOpts::default());
}

/// `.storeSection:before`.
fn section_label(screen: &mut ScreenBuffer, css: &Css, g: &GameState, x: f64, y: f64, label: &str) {
    let style = TextStyle::new(Font::new(Family::Tahoma, 13.0).bold().small_caps(), 0xfff6dab8).shadows(&LABEL_SHADOWS);
    css::text_in(screen, css, &PxRect::new(x + 2.0, y, STORE_W, 13.0), Align::Left, &g.loc.t(label), &style);
}

// Reuse capacity only. The lists are rebuilt from live state and are bounded
// by the upgrade catalog, irrespective of how many saves or frames we render.
#[derive(Default)]
struct StoreScratch {
    groups: [Vec<usize>; Shelf::ALL.len()],
    crates: Vec<Crate>,
}

pub fn render(screen: &mut ScreenBuffer, state: &mut UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View) {
    thread_local! {
        static SCRATCH: RefCell<StoreScratch> = RefCell::new(StoreScratch::default());
    }
    SCRATCH.with_borrow_mut(|scratch| render_store(screen, state, g, sprites, v, scratch));
}

fn render_store(screen: &mut ScreenBuffer, state: &mut UiState, g: &GameState, sprites: &mut SpriteAtlas, v: &View, scratch: &mut StoreScratch) {
    let css = &v.css;
    let sec = v.lay.right;
    if sec.is_empty() {
        return;
    }
    let vp = PxRect::new(sec.x, sec.y, STORE_W.min(sec.w), sec.h);
    paint::backdrop(screen, sprites, css, g, &sec, 1.0);

    let checklist = g.has("Inspired checklist");
    let StoreScratch { groups, crates } = scratch;
    for group in groups.iter_mut() {
        group.clear();
    }
    for &uid in &g.upgrades_in_store {
        let shelf = match UPGRADES[uid].pool {
            Pool::Toggle => Shelf::Toggle,
            Pool::Tech => Shelf::Tech,
            _ if checklist && g.is_vaulted(uid) => Shelf::Vault,
            _ => Shelf::Upgrades,
        };
        groups[shelf as usize].push(uid);
    }

    // `:hover` opens a section, which moves everything below it; the section
    // hovered last frame stays open while the pointer is over its full height.
    let point = pointer(state, g, css).filter(|&(x, y)| vp.contains(x, y));
    let hovered = |lay: &StoreLayout, scroll: f64| {
        let (_, py) = point?;
        let y = py - vp.y + scroll;
        lay.shelves.iter().flatten().find(|s| y >= s.top && y < s.bottom()).map(|s| s.shelf)
    };
    let max_scroll = |lay: &StoreLayout| (lay.height - vp.h).max(0.0).floor();
    let expanded = [state.switches_expanded, false, state.vault_expanded, state.upgrades_expanded];
    let opener = |hover: Option<Shelf>| move |s: Shelf| hover == Some(s) || expanded[s as usize];
    let prev = state.store_hover.and_then(|i| Shelf::ALL.get(i as usize).copied());
    let mut lay = layout(groups, checklist, opener(prev));
    let mut scroll = (state.scroll_get("buildings") as f64).min(max_scroll(&lay));
    let open = hovered(&lay, scroll);
    if open != prev {
        lay = layout(groups, checklist, opener(open));
        scroll = scroll.min(max_scroll(&lay));
    }
    state.store_hover = open.map(|s| s as u8);
    state.scroll_set("buildings", scroll as usize);

    let mut wheel = css.hit("storeBuildingsScroll", &sec, 11);
    wheel.on_wheel = Some(WheelAction::Scroll { key: "buildings".to_string(), step: WHEEL_STEP, max: max_scroll(&lay) as usize });
    screen.add_hit(wheel);

    let live = point.is_some();
    let top = vp.y - scroll;
    css::clip(screen, css, &vp);

    // `#storeTitle`
    let title = PxRect::new(vp.x, top, STORE_W, TITLE_H);
    if visible(&vp, &title) {
        css::tiled(screen, sprites, css, "blackGradientSmallTop.png", &title, (0.0, 0.0), (true, false), &BlitOpts::default());
        let style = TextStyle::new(Font::new(Family::Merriweather, 28.0), 0xffffffff).shadows(SHADOW_SOFT);
        css::text_in(screen, css, &title.inset(8.0, 8.0, 8.0, 8.0), Align::Center, &g.loc.t("Store"), &style);
    }

    for s in lay.shelves.iter().flatten() {
        draw_shelf(screen, state, g, sprites, css, &vp, top, s, open == Some(s.shelf), live, crates);
    }

    let products_top = top + lay.products;
    let products_hover = point.is_some_and(|(_, py)| py >= products_top && py < products_top + products::height());
    products::render(screen, state, g, sprites, css, &vp, &sec, products_top, products_hover, live);

    // `#store:after`
    let tail = PxRect::new(vp.x, top + lay.height - TAIL_H, STORE_W, TAIL_H);
    if visible(&vp, &tail) {
        css::tiled(screen, sprites, css, "blackGradientSmallTop.png", &tail, (0.0, 0.0), (true, false), &BlitOpts::default());
    }
    css::unclip(screen);

    if sec.w >= STORE_W + SCROLLBAR_W {
        let track = PxRect::new(sec.right() - SCROLLBAR_W, sec.y, SCROLLBAR_W, sec.h);
        css::scrollbar(screen, css, &track, lay.height, scroll);
    }
}

/// One crate's place and state for this frame.
struct Crate {
    uid: usize,
    frame: PxRect,
    enabled: bool,
    hover: bool,
}

#[allow(clippy::too_many_arguments)]
fn draw_shelf(
    screen: &mut ScreenBuffer,
    state: &UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    css: &Css,
    vp: &PxRect,
    top: f64,
    s: &ShelfBox,
    open: bool,
    live: bool,
    crates: &mut Vec<Crate>,
) {
    let y = top + s.top;
    let section = PxRect::new(vp.x, y, STORE_W, BEAM + s.h);
    if !visible(vp, &section) {
        return;
    }
    let beam = PxRect::new(vp.x, y, STORE_W, BEAM);
    let body = PxRect::new(vp.x, y + BEAM + s.menu, STORE_W, s.h - s.menu);
    let (pitch, cols) = (s.shelf.pitch(), s.shelf.cols());
    let shown = s.items.len().min(((body.h / pitch).round() as usize) * cols);
    let vault = s.shelf == Shelf::Vault;

    crates.clear();
    for (i, &uid) in s.items[..shown].iter().enumerate() {
        let frame = PxRect::new(vp.x + pitch * (i % cols) as f64, body.y + pitch * (i / cols) as f64, pitch, pitch);
        if !visible(vp, &frame) {
            continue;
        }
        let mut hover = false;
        if let Some(mut h) = hit(css, format!("upgrade-{}-{uid}", s.shelf.tag()), &frame, vp, 17) {
            hover = over(state, live, &h);
            h.on_click = Some(HitAction::ClickUpgradeStore(uid));
            h.tooltip = Some(TooltipSource::Upgrade(uid, "store"));
            screen.add_hit(h);
        }
        // `Game.crate`: owned upgrades shown in the store (an active season,
        // Elder Pledge) use the disabled frame.
        let enabled = !g.upgrades[uid].bought && g.upgrade_can_buy(uid);
        // `.crate:hover { top: -1px }`
        let frame = if hover { frame.offset(0.0, -1.0) } else { frame };
        crates.push(Crate { uid, frame, enabled, hover });
    }
    let opacity = if vault { 0.5 } else { 1.0 };

    // `.upgradeBox { filter: drop-shadow(0 3px 2px #000) }` under the section.
    if screen.css_filters {
        paint::drop_shadow(screen, css, "beam300", &beam, 3.0, 2.0, |_, _| 1.0);
        let frames = sprites.load_image("upgradeFrame.png");
        let icons = sprites.load_image("icons.png");
        if let (Some(frames), Some(icons)) = (&frames, &icons) {
            for c in crates.iter() {
                let icon = UPGRADES[c.uid].icon;
                let sx = frame_sx(c);
                let k = 60.0 / pitch;
                let key = format!("crate:{},{}:{sx}:{pitch}:{opacity}", icon[0], icon[1]);
                paint::drop_shadow(screen, css, &key, &c.frame, 3.0, 2.0, |u, v| {
                    let (fu, fv) = (u * k, v * k);
                    let af = paint::alpha_at(frames, sx + fu, fv);
                    let inner = (6.0..54.0).contains(&fu) && (6.0..54.0).contains(&fv);
                    let (ab, ai) = if inner {
                        (0.25, paint::alpha_at(icons, icon[0] as f64 * 48.0 + fu - 6.0, icon[1] as f64 * 48.0 + fv - 6.0))
                    } else {
                        (0.0, 0.0)
                    };
                    (1.0 - (1.0 - af) * (1.0 - ab) * (1.0 - ai)) * opacity
                });
            }
        }
    }

    css::horizontal_beam(screen, sprites, css, &beam);
    css::clip(screen, css, &section);
    if s.menu > 0.0 {
        let bar = PxRect::new(vp.x, y + BEAM, STORE_W, MENU_H);
        pre_bar(screen, sprites, css, &bar);
        let mut lit = false;
        if let Some(mut h) = hit(css, "storeBuyAll", &bar, vp, 17) {
            lit = over(state, live, &h);
            h.on_click = Some(HitAction::StoreBuyAll);
            h.tooltip = Some(TooltipSource::Static(BUY_ALL_TIP.to_string()));
            screen.add_hit(h);
        }
        css::text_in(screen, css, &bar.inset(4.0, 0.0, 4.0, 0.0), Align::Center, &g.loc.t("Buy all upgrades"), &pre_style(lit));
    }
    // The hovered crate's frame rises above its neighbours (`z-index: 20`).
    for c in crates.iter().filter(|c| !c.hover).chain(crates.iter().filter(|c| c.hover)) {
        draw_crate(screen, sprites, css, g, c, opacity);
    }
    if open {
        section_label(screen, css, g, vp.x, y, s.shelf.label());
    }
    css::unclip(screen);
}

/// `timerDisplay`: the elapsed part of Elder Pledge or of the season a
/// bought season switch runs.
fn timer_display(g: &GameState, uid: usize) -> Option<f64> {
    if !g.upgrades[uid].bought {
        return None;
    }
    match uid {
        74 => Some(1.0 - g.pledge_t / g.get_pledge_duration()),
        182..=185 | 209 if !g.has("Eternal seasons") => Some(1.0 - g.season_t / g.get_season_duration()),
        _ => None,
    }
}

/// `upgradeFrame.png` column: enabled, disabled, enabled and hovered.
fn frame_sx(c: &Crate) -> f64 {
    match (c.enabled, c.hover) {
        (false, _) => 60.0,
        (true, false) => 0.0,
        (true, true) => 120.0,
    }
}

/// `.crate`: the 48px icon over `rgba(0,0,0,0.25)`, framed by
/// `upgradeFrame.png`, with the `.pieTimer` and `.selectorCorner` on top.
fn draw_crate(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, g: &GameState, c: &Crate, opacity: f64) {
    let u = &UPGRADES[c.uid];
    let k = c.frame.w / 60.0;
    let icon_box = c.frame.inset(6.0 * k, 6.0 * k, 6.0 * k, 6.0 * k);
    let opts = BlitOpts { alpha_scale: opacity, ..Default::default() };
    css::fill(screen, css, &icon_box, ((0.25 * opacity * 255.0).round() as u32) << 24);
    css::icon(screen, sprites, css, "icons.png", u.icon, &icon_box, &opts);
    css::image(screen, sprites, css, "upgradeFrame.png", Some([frame_sx(c), 0.0, 60.0, 60.0]), &c.frame, &opts);
    if let Some(t) = timer_display(g, c.uid) {
        let cell = (t * 144.0).rem_euclid(144.0).floor() as usize;
        let src = [(cell % 18) as f64 * 48.0, (cell / 18) as f64 * 48.0, 48.0, 48.0];
        let pie = BlitOpts { alpha_scale: 0.5 * opacity, ..Default::default() };
        css::image(screen, sprites, css, "pieFill.png", Some(src), &icon_box, &pie);
    }
    // `Game.crate` adds the corner to upgrades with a `choicesFunction`.
    if matches!(u.name, "Milk selector" | "Background selector" | "Golden cookie sound selector" | "Jukebox") {
        let corner = PxRect::new(c.frame.x, c.frame.bottom() - 12.0 * k, 12.0 * k, 12.0 * k);
        css::image(screen, sprites, css, "upgradeSelector.png", None, &corner, &opts);
    }
}
