//! Garden (`minigameGarden.js`): the `.framed` `#gardenPanel` with tools and
//! seeds, and `#gardenField` with the plot, soils and `#gardenInfo`.

use std::hash::{Hash, Hasher};

use cookie_engine::data::{GARDEN_PLANTS, GARDEN_SOILS};
use cookie_engine::GameState;

use crate::tui::font::RgbaBitmap;
use crate::tui::screen::{BlitOpts, HitAction, ScreenBuffer, TooltipSource, WheelAction};
use crate::tui::sprites::{resample_region, DecodedImage, SpriteAtlas};
use crate::ui::css::{self, flow, wrap, Align, Css, Family, Font, PxRect, Run, Shadow, TextStyle};
use crate::ui::helpers::{fmt, fmt_time};
use crate::ui::state::UiState;

use super::{
    animate, argb, box_shadows, round_rect, sprite, transformed, BoxShadow, Ctx, BOUNCE, EASE, EASE_OUT, PUCKER, WOBBLE,
};

/// `#gardenContent{height: 6*40+16+48+48}`.
pub const HEIGHT: f64 = 352.0;
const TILE: f64 = 40.0;
const PLANTS: &str = "gardenPlants.png";
const LABEL: Font = Font::new(Family::Merriweather, 12.0);
const LABEL_SHADOW: &[Shadow] = &[Shadow::new(0.0, 1.0, 4.0, 0xff000000)];
const INFO: Font = Font::new(Family::Tahoma, 11.0);
const INFO_SHADOW: &[Shadow] = &[Shadow::new(-1.0, 1.0, 0.0, 0xff000000)];
/// `.framed` border-image width and the panel's inner height (344 - 2*3).
const FRAME: f64 = 3.0;
const PANEL_INNER_H: f64 = 338.0;
const SCROLLBAR: f64 = 17.0;

/// DOM order of `M.tools`: (hit id, `gardenPlants.png` column, action, tooltip id).
const TOOLS: [(usize, usize, fn() -> HitAction, usize); 4] = [
    (0, 3, || HitAction::Noop, 0),
    (2, 0, || HitAction::GardenHarvestAll, 1),
    (1, 1, || HitAction::GardenToggleFreeze, 2),
    (4, 2, || HitAction::GardenAskConvert, 3),
];

/// `M.onResize`: panel content width and field width.
fn widths(w: f64) -> (f64, f64) {
    let panel = (w * 0.4).max(320.0).min(w - 6.0 * TILE) - 8.0;
    let field = (w * 0.6).min(w - panel).max(6.0 * TILE) - 8.0;
    (panel.max(0.0), field)
}

/// Vertical layout of the panel's content for inner width `iw`, from its top.
struct PanelFlow {
    tools_label_h: f64,
    tools_y: f64,
    tools_per: usize,
    seeds_label_y: f64,
    seeds_label_h: f64,
    seeds_y: f64,
    seeds_per: usize,
    content_h: f64,
}

fn tool_count(g: &GameState) -> usize {
    if g.garden.unlocked_seeds.iter().all(|&u| u) { 4 } else { 3 }
}

fn panel_flow(g: &GameState, iw: f64, seeds: usize, seeds_title: &str) -> PanelFlow {
    // `.gardenPanelLabel{padding:2px;margin-top:4px;margin-bottom:-4px}` then `.line{margin:6px auto}`.
    let tools_lines = wrap(&LABEL, "Tools", iw).len().max(1) as f64;
    let tools_label_h = 4.0 + 13.0 * tools_lines;
    let tools_y = 4.0 + tools_label_h - 4.0 + 13.0;
    let tools_per = super::per_line(56.0, iw);
    let tools_h = tool_count(g).div_ceil(tools_per) as f64 * 58.0;
    let seeds_label_y = tools_y + tools_h + 4.0;
    let seeds_lines = wrap(&LABEL, seeds_title, iw).len().max(1) as f64;
    let seeds_label_h = 4.0 + if seeds_lines > 1.0 { 15.0 * seeds_lines } else { 15.0 };
    let seeds_y = seeds_label_y + seeds_label_h - 4.0 + 13.0;
    let seeds_per = super::per_line(TILE, iw);
    let content_h = seeds_y + seeds.div_ceil(seeds_per) as f64 * 42.0;
    PanelFlow { tools_label_h, tools_y, tools_per, seeds_label_y, seeds_label_h, seeds_y, seeds_per, content_h }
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
    let m = &g.garden;
    super::backdrop(screen, sprites, &css, &r, "BGgarden.jpg");
    if m.freeze {
        // `.gardenFrozen` on `#gardenContent`.
        box_shadows(
            screen,
            &css,
            &r,
            &[
                BoxShadow::inset(0.0, 0.0, 16.0, 0.0, 0xffffffff),
                BoxShadow::inset(0.0, 0.0, 48.0, 24.0, 0x80c8ffe1),
            ],
            1.0,
        );
    }
    let now = cx.now();
    for (slot, v) in [m.seed_selected, m.soil as i32, i32::from(m.freeze)].into_iter().enumerate() {
        let (old, _) = state.mg_on[slot];
        if old != v {
            // No wobble for the state found when the panel first draws.
            state.mg_on[slot] = (v, if old == i32::MIN { f64::MIN } else { now });
        }
    }
    let (panel_w, field_w) = widths(r.w);
    // Mouse over a seed, tool or soil hides the seed cursor (`M.hideCursor`).
    let mut over_button = false;
    panel(screen, state, g, sprites, cx, &r, panel_w, &mut over_button);
    let field = PxRect::new(r.right() - field_w, r.y, field_w, r.h);
    plot_field(screen, state, g, sprites, cx, &field, &mut over_button);

    // `#gardenCursor`: the selected seed follows the mouse inside `#gardenDrag`.
    if let (Some(pl), Some((mx, my))) = (usize::try_from(m.seed_selected).ok().and_then(|i| GARDEN_PLANTS.get(i)), css.mouse(state)) {
        if !over_button && r.contains(mx, my) {
            css::clip(screen, &css, &r);
            let at = PxRect::new(mx - 24.0, my - 32.0, 48.0, 48.0);
            sprite(screen, sprites, &css, PLANTS, [0.0, pl.icon as f64 * 48.0, 48.0, 48.0], &at, true, &BlitOpts::default());
            css::unclip(screen);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn panel(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    cx: &mut Ctx,
    r: &PxRect,
    panel_w: f64,
    over_button: &mut bool,
) {
    let css = cx.css;
    let m = &g.garden;
    let now = cx.now();
    let outer = PxRect::new(r.x + 4.0, r.y + 4.0, panel_w + 2.0 * FRAME, r.h - 8.0);
    let inner = outer.inset(FRAME, FRAME, FRAME, FRAME);
    box_shadows(screen, &css, &outer, &[BoxShadow::new(8.0, 0.0, 8.0, 0.0, 0x80000000)], 1.0);
    framed(screen, sprites, &css, &outer);

    let seeds: Vec<usize> = (0..GARDEN_PLANTS.len()).filter(|&i| m.unlocked_seeds[i]).collect();
    let seeds_title = format!("{} ({}/{})", g.loc.t("Seeds"), seeds.len(), GARDEN_PLANTS.len());
    let mut iw = panel_w;
    let mut pf = panel_flow(g, iw, seeds.len(), &seeds_title);
    let overflow = pf.content_h > PANEL_INNER_H;
    if overflow {
        iw = (panel_w - SCROLLBAR).max(0.0);
        pf = panel_flow(g, iw, seeds.len(), &seeds_title);
    }
    let max_scroll = (pf.content_h - PANEL_INNER_H).max(0.0) as usize;
    let scroll = state.scroll_get("gardenSeeds").min(max_scroll);
    state.scroll_set("gardenSeeds", scroll);
    let top = inner.y - scroll as f64;

    css::clip(screen, &css, &inner);
    let label_style = TextStyle::new(LABEL, 0xffffffff).shadows(LABEL_SHADOW);
    let small_style = TextStyle::new(LABEL.sized(9.6), 0xffffffff).shadows(LABEL_SHADOW);
    css::paragraph(screen, &css, inner.x + 2.0, top + 6.0, iw, Some(13.0), Align::Center, &g.loc.t("Tools"), &label_style);
    hr(screen, &css, inner.x, top + 4.0 + pf.tools_label_h + 2.0, iw);

    let tools = tool_count(g);
    let in_line = |i: usize, per: usize, n: usize, w: f64| {
        let (line, col) = (i / per, i % per);
        let count = (n - line * per).min(per);
        (line, super::center_start(inner.x, iw, count as f64 * w) + col as f64 * w)
    };
    for (i, &(hit_id, col, action, tip)) in TOOLS.iter().take(tools).enumerate() {
        let (line, x) = in_line(i, pf.tools_per, tools, 56.0);
        let b = PxRect::new(x + 8.0, top + pf.tools_y + line as f64 * 58.0 + 8.0, TILE, TILE);
        let on = (hit_id == 1 && m.freeze).then(|| now - state.mg_on[2].1);
        let id = format!("gardenToolBtn-{hit_id}");
        let hover = cx.hover_ms(state, &id, &b.intersect(&inner));
        *over_button |= hover.is_some();
        let fx = Fx { on, hover, active: hover.is_some() && state.mouse.down, brightness: 1.0 };
        seed_button(screen, sprites, &css, &b, [col as f64 * 48.0, 35.0 * 48.0], &fx);
        let mut hit = cx.region(id, &b.intersect(&inner), 22);
        hit.on_click = Some(action());
        hit.tooltip = Some(TooltipSource::GardenTool(tip));
        cx.add(screen, hit, &b);
    }

    // "Seeds <small>(n/34)</small>".
    let runs = [
        Run::new(format!("{} ", g.loc.t("Seeds")), label_style),
        Run::new(format!("({}/{})", seeds.len(), GARDEN_PLANTS.len()), small_style),
    ];
    flow(Some(screen), &css, inner.x + 2.0, top + pf.seeds_label_y + 2.0, iw, Some(15.0), Align::Center, &runs);
    hr(screen, &css, inner.x, top + pf.seeds_label_y + pf.seeds_label_h + 2.0, iw);

    for (i, &pid) in seeds.iter().enumerate() {
        let (line, x) = in_line(i, pf.seeds_per, seeds.len(), TILE);
        let b = PxRect::new(x, top + pf.seeds_y + line as f64 * 42.0, TILE, TILE);
        if !cx.visible(&b.intersect(&inner)) {
            continue;
        }
        let pl = &GARDEN_PLANTS[pid];
        let shown = b.intersect(&inner);
        let id = format!("gardenSeedBtn-{pid}");
        let hover = cx.hover_ms(state, &id, &shown);
        *over_button |= hover.is_some();
        let on = (m.seed_selected == pid as i32).then(|| now - state.mg_on[0].1);
        let fx = Fx { on, hover, active: hover.is_some() && state.mouse.down, brightness: 1.0 };
        seed_button(screen, sprites, &css, &b, [0.0, pl.icon as f64 * 48.0], &fx);
        let mut hit = cx.region(id, &shown, 22);
        hit.on_click = Some(HitAction::GardenClickSeed(pid));
        hit.tooltip = Some(TooltipSource::GardenSeed(pid));
        cx.add(screen, hit, &shown);
    }
    css::unclip(screen);

    if overflow {
        let track = PxRect::new(inner.right() - SCROLLBAR, inner.y, SCROLLBAR, PANEL_INNER_H);
        css::scrollbar(screen, &css, &track, pf.content_h, scroll as f64);
        let mut wheel = cx.region("gardenSeedScroll", &inner, 19);
        wheel.on_wheel = Some(WheelAction::Scroll { key: "gardenSeeds".into(), step: 40, max: max_scroll });
        cx.add(screen, wheel, &inner);
    }
}

/// State of a `.gardenSeed` button: ms since it became `.on`, ms since hover
/// began, `:active`, and its `filter: brightness()`.
struct Fx {
    on: Option<f64>,
    hover: Option<f64>,
    active: bool,
    brightness: f64,
}

/// `.gardenSeed`: a 40px slot with its 48px `.gardenSeedIcon` at (-4,-4)
/// (bouncing once on hover) and `selectTarget.png` wobbling in when `.on`.
fn seed_button(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, b: &PxRect, src: [f64; 2], fx: &Fx) {
    let mut ic = PxRect::new(b.x - 4.0, b.y - 4.0, 48.0, 48.0);
    match (fx.active, fx.hover) {
        // `:active` restarts as `pucker 0.2s`; the press time is unknown, so it shows at rest.
        (true, _) => {}
        (false, Some(ms)) => ic = transformed(&ic, animate(BOUNCE, ms, 800.0, false, EASE), 24.0, 48.0),
        _ => {}
    }
    let opts = BlitOpts { brightness: fx.brightness, ..Default::default() };
    sprite(screen, sprites, css, PLANTS, [src[0], src[1], 48.0, 48.0], &ic, true, &opts);
    if let Some(ms) = fx.on {
        let t = PxRect::new(b.x - 10.0, b.y - 10.0, 60.0, 60.0);
        let t = transformed(&t, animate(WOBBLE, ms, 200.0, false, EASE_OUT), 30.0, 30.0);
        css::image(screen, sprites, css, "selectTarget.png", None, &t, &opts);
    }
}

/// `.line`: a 90% wide gradient hairline, with its darker shadow line below.
fn hr(screen: &mut ScreenBuffer, css: &Css, x: f64, y: f64, w: f64) {
    let lw = w * 0.9;
    let r = PxRect::new(x + (w - lw) / 2.0, y, lw, 1.0);
    css::paint(screen, css, &r, "mgGardenLine", &BlitOpts::default(), |px, _, pw, _| {
        let t = (px as f64 + 0.5) / pw as f64;
        let a = 1.0 - (t * 2.0 - 1.0).abs();
        [255, 255, 255, (a * 0.25 * 255.0).round() as u8]
    });
}

/// `.framed`: `#000` + `darkNoise.jpg` + `shadedBordersSoft.png` and the
/// `frameBorder.png 3 round` border image.
fn framed(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, r: &PxRect) {
    let opts = BlitOpts::default();
    let inner = r.inset(FRAME, FRAME, FRAME, FRAME);
    css::fill(screen, css, r, 0xff000000);
    css::tiled(screen, sprites, css, "darkNoise.jpg", r, (FRAME, FRAME), (true, true), &opts);
    css::image(screen, sprites, css, "shadedBordersSoft.png", None, &inner, &opts);
    let Some(img) = sprites.load_image("frameBorder.png") else {
        return;
    };
    let z = css.zoom;
    let (w, h) = (r.w, r.h);
    // `round`: whole slices, stretched to fill each edge.
    let tile = |len: f64| {
        let n = (len / FRAME).round().max(1.0);
        len / n
    };
    let (tx, ty) = (tile(w - 2.0 * FRAME), tile(h - 2.0 * FRAME));
    let src_of = move |p: f64, len: f64, t: f64| -> usize {
        if p < FRAME {
            p as usize
        } else if p >= len - FRAME {
            6 + (p - (len - FRAME)) as usize
        } else {
            3 + (((p - FRAME) % t) / t * FRAME) as usize
        }
    };
    css::paint(screen, css, r, "mgFrameBorder", &opts, move |px, py, _, _| {
        let (x, y) = ((px as f64 + 0.5) / z, (py as f64 + 0.5) / z);
        if x >= FRAME && x < w - FRAME && y >= FRAME && y < h - FRAME {
            return [0; 4];
        }
        let sx = src_of(x, w, tx).min(8);
        let sy = src_of(y, h, ty).min(8);
        let i = (sy * img.width + sx) * 4;
        [img.data[i], img.data[i + 1], img.data[i + 2], img.data[i + 3]]
    });
}

/// Growth stage column and `dying` flag of a planted tile.
fn plant_state(g: &GameState, tile: [i32; 2]) -> Option<(usize, usize, bool)> {
    let pid = usize::try_from(tile[0] - 1).ok().filter(|&p| p < GARDEN_PLANTS.len())?;
    let pl = &GARDEN_PLANTS[pid];
    let mature = g.garden_plant_mature(pid);
    let age = tile[1] as f64;
    let stage = if age >= mature {
        4
    } else if age >= mature * 0.666 {
        3
    } else if age >= mature * 0.333 {
        2
    } else {
        1
    };
    let dying = !pl.immortal && age + (pl.age_tick + pl.age_tick_r).ceil() >= 100.0;
    Some((pid, stage, dying))
}

/// Draw `src` (device px) over `dst` at `(ox, oy)` with `alpha`.
fn compose(dst: &mut RgbaBitmap, src: &RgbaBitmap, ox: i32, oy: i32, alpha: f32) {
    for y in 0..src.height {
        let dy = oy + y as i32;
        if dy < 0 || dy as usize >= dst.height {
            continue;
        }
        for x in 0..src.width {
            let dx = ox + x as i32;
            if dx < 0 || dx as usize >= dst.width {
                continue;
            }
            let s = (y * src.width + x) * 4;
            let sa = src.data[s + 3] as f32 / 255.0 * alpha;
            if sa <= 0.0 {
                continue;
            }
            let d = (dy as usize * dst.width + dx as usize) * 4;
            let da = dst.data[d + 3] as f32 / 255.0;
            let oa = sa + da * (1.0 - sa);
            for k in 0..3 {
                let c = (src.data[s + k] as f32 * sa + dst.data[d + k] as f32 * da * (1.0 - sa)) / oa;
                dst.data[d + k] = c.round() as u8;
            }
            dst.data[d + 3] = (oa * 255.0).round() as u8;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn plot_field(
    screen: &mut ScreenBuffer,
    state: &mut UiState,
    g: &GameState,
    sprites: &mut SpriteAtlas,
    cx: &mut Ctx,
    field: &PxRect,
    over_button: &mut bool,
) {
    let css = cx.css;
    let m = &g.garden;
    let farm = &g.buildings[2];
    let plot = PxRect::new(field.x + ((field.w - 6.0 * TILE) / 2.0).max(0.0), field.y + 8.0, 6.0 * TILE, 6.0 * TILE);

    // Tiles and plants as one layer under `#gardenPlot.shadowFilter`. The
    // hovered tile's soil wobbles in (0.5s) and its plant puckers (0.3s).
    let fancy = g.prefs.fancy;
    let mut hovered = None;
    for i in 0..36 {
        let (x, y) = (i % 6, i / 6);
        let t = PxRect::new(plot.x + x as f64 * TILE, plot.y + y as f64 * TILE, TILE, TILE);
        if g.garden_is_tile_unlocked(x, y) {
            if let Some(ms) = cx.hover_ms(state, &format!("gardenTile-{x}-{y}"), &t) {
                hovered = Some((i, ms));
            }
        }
    }
    // Animation phase in ~30 fps steps; settled once every animation ended.
    let phase = hovered.map(|(i, ms)| (i, if ms < 500.0 { (ms / 33.0) as i64 } else { -1 }));
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (phase, fancy).hash(&mut h);
    for i in 0..36 {
        let (x, y) = (i % 6, i / 6);
        let open = g.garden_is_tile_unlocked(x, y);
        open.hash(&mut h);
        if open {
            plant_state(g, m.plot[y][x]).hash(&mut h);
        }
    }
    let layer = PxRect::new(plot.x - 4.0, plot.y - 12.0, plot.w + 8.0, plot.h + 12.0);
    let soil = sprites.load_image("gardenPlots.png");
    let plants = sprites.load_image(PLANTS);
    if let (Some(soil), Some(plants)) = (soil, plants) {
        let z = css.zoom;
        let key = format!("gardenPlot:{:x}", h.finish());
        let anim = |i: usize| hovered.filter(|h| h.0 == i).map(|h| h.1);
        super::blit_shadowed(screen, &css, &key, &layer, &BlitOpts::default(), |w, hh| {
            let mut out = RgbaBitmap { width: w, height: hh, data: vec![0; w * hh * 4] };
            // `size` CSS px of `img` at (sx, sy), scaled about (ox, oy), drawn at CSS (x, y) of the layer.
            let mut draw = |img: &DecodedImage, src: [f64; 2], size: f64, at: [f64; 2], tf: (f64, f64, f64), o: [f64; 2], a: f32| {
                let r = transformed(&PxRect::new(at[0], at[1], size, size), tf, o[0], o[1]);
                let (x0, y0) = ((r.x * z).round() as i32, (r.y * z).round() as i32);
                let (x1, y1) = ((r.right() * z).round() as i32, (r.bottom() * z).round() as i32);
                if x1 <= x0 || y1 <= y0 {
                    return;
                }
                let bmp = resample_region(img, src[0], src[1], size, size, (x1 - x0) as usize, (y1 - y0) as usize);
                compose(&mut out, &bmp, x0, y0, a);
            };
            for i in 0..36 {
                let (x, y) = (i % 6, i / 6);
                if !g.garden_is_tile_unlocked(x, y) {
                    continue;
                }
                // `.gardenTile:nth-child(4n+k):before` background offsets.
                let src_x = [0.0, 120.0, 80.0, 40.0][(i + 1) % 4];
                let (a, tf) = match anim(i) {
                    // `transition: opacity 0.2s` up to 1 and `animation: wobble 0.5s`.
                    Some(ms) => (
                        0.65 + 0.35 * super::ease_at((ms / 200.0).min(1.0), EASE),
                        if fancy { animate(WOBBLE, ms, 500.0, false, EASE) } else { (1.0, 1.0, 0.0) },
                    ),
                    None => (0.65, (1.0, 1.0, 0.0)),
                };
                let at = [4.0 + x as f64 * TILE, 12.0 + y as f64 * TILE];
                draw(&soil, [src_x, 0.0], TILE, at, tf, [20.0, 20.0], a as f32);
            }
            for i in 0..36 {
                let (x, y) = (i % 6, i / 6);
                if !g.garden_is_tile_unlocked(x, y) {
                    continue;
                }
                if let Some((pid, stage, dying)) = plant_state(g, m.plot[y][x]) {
                    let tf = match anim(i) {
                        Some(ms) if fancy => animate(PUCKER, ms, 300.0, false, EASE),
                        _ => (1.0, 1.0, 0.0),
                    };
                    let src = [stage as f64 * 48.0, GARDEN_PLANTS[pid].icon as f64 * 48.0];
                    let at = [x as f64 * TILE, y as f64 * TILE];
                    // `.gardenTileIcon{transform-origin:50% 40px}`.
                    draw(&plants, src, 48.0, at, tf, [24.0, 40.0], if dying { 0.5 } else { 1.0 });
                }
            }
            Some(out)
        });
    }
    for i in 0..36 {
        let (x, y) = (i % 6, i / 6);
        if !g.garden_is_tile_unlocked(x, y) {
            continue;
        }
        let t = PxRect::new(plot.x + x as f64 * TILE, plot.y + y as f64 * TILE, TILE, TILE);
        let mut hit = cx.region(format!("gardenTile-{x}-{y}"), &t, 22);
        hit.on_click = Some(HitAction::GardenClickTile(x, y));
        hit.tooltip = Some(TooltipSource::GardenTile(x, y));
        cx.add(screen, hit, &t);
    }

    // `#gardenPlotSize`: two `<small>` lines over the plot below farm level 9.
    if farm.level < 9 {
        let text = g.loc.fmt("Plot size: %1<br>(Upgrades with farm level)", &[&format!("{}/9", farm.level.clamp(1, 9))]);
        let st = TextStyle::new(Font::new(Family::Tahoma, 10.4), 0xffffffff).opacity(0.75);
        for (i, line) in text.split("<br>").enumerate() {
            let lr = PxRect::new(field.x, field.y + 8.0 + i as f64 * 13.0, field.w, 13.0);
            css::text_in(screen, &css, &lr, Align::Center, line, &st);
        }
    }

    // `#gardenSoils`.
    let soils_y = plot.bottom() + 8.0;
    let sx0 = super::center_start(field.x, field.w, GARDEN_SOILS.len() as f64 * TILE);
    for soil in GARDEN_SOILS {
        let b = PxRect::new(sx0 + soil.id as f64 * TILE, soils_y, TILE, TILE);
        let unlocked = farm.amount >= soil.req;
        let id = format!("gardenSoilBtn-{}", soil.id);
        let hover = cx.hover_ms(state, &id, &b);
        *over_button |= hover.is_some();
        let fx = Fx {
            on: (m.soil == soil.id as usize).then(|| cx.now() - state.mg_on[1].1),
            hover,
            active: hover.is_some() && state.mouse.down,
            // `.gardenSoil.disabled{filter:brightness(10%)}`.
            brightness: if unlocked || !screen.css_filters { 1.0 } else { 0.1 },
        };
        seed_button(screen, sprites, &css, &b, [soil.icon as f64 * 48.0, 34.0 * 48.0], &fx);
        let mut hit = cx.region(id, &b, 22);
        if unlocked {
            hit.on_click = Some(HitAction::GardenSwitchSoil(soil.id as usize));
        }
        hit.tooltip = Some(TooltipSource::GardenSoil(soil.id as usize));
        cx.add(screen, hit, &b);
    }

    // `#gardenInfo`: next tick and harvests in a dark pill with the lump refill.
    let now = g.current_time_ms();
    let line1 = if m.freeze {
        g.loc.t("Garden is frozen. Unfreeze to resume.")
    } else {
        g.loc.fmt("Next tick in %1.", &[&fmt_time(g, (m.next_step - now) / 1000.0 * 30.0 + 30.0)])
    };
    let line2 = g.loc.fmt(
        "Mature plants harvested: %1 (total: %2)",
        &[&fmt(g, m.harvests as f64, 0), &fmt(g, m.harvests_total as f64, 0)],
    );
    let st = TextStyle::new(INFO, argb(0.75, 0xffffff)).shadows(INFO_SHADOW);
    let text_w = css::text_width(&st, &line1).max(css::text_width(&st, &line2));
    let iw = (text_w + 48.0).min(field.w);
    let info = PxRect::new(field.x + (field.w - iw) / 2.0, soils_y + 42.0 + 8.0, iw, 38.0);
    round_rect(screen, &css, &info, 16.0, 0xbf000000);
    for (i, line) in [&line1, &line2].into_iter().enumerate() {
        let lr = PxRect::new(info.x + 32.0, info.y + 8.0 + i as f64 * 11.0, iw - 48.0, 11.0);
        css::text_in(screen, &css, &lr, Align::Left, line, &st);
    }
    let lump = PxRect::new(info.x + 4.0, info.y + 6.0, 24.0, 24.0);
    super::lump_refill(screen, sprites, cx, state, &lump);
    let mut hit = cx.region("gardenToolBtn-3", &lump, 24);
    hit.on_click = Some(HitAction::GardenRefillLump);
    hit.tooltip = Some(TooltipSource::GardenRefill);
    cx.add(screen, hit, &lump);
}
