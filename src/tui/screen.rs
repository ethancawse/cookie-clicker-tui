//! Double-buffered TrueColor terminal ScreenBuffer, Z-ordered HitMap, typed Actions,
//! and native Rust PixelLayer directly driving `cookie_terminal::Surface` and `Terminal`.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use cookie_terminal::{Blit, Frame, Graphics, Surface, Terminal};

use crate::tui::font::{FontCache, RgbaBitmap};
use crate::tui::sprites::{resample_region, rotate_region, DecodedImage, Sprite, SpriteAtlas};

pub const ATTR_BOLD: u8 = 1;
pub const ATTR_DIM: u8 = 2;
pub const ATTR_ITALIC: u8 = 4;
pub const ATTR_UNDERLINE: u8 = 8;
pub const ATTR_SERIF: u8 = 16;
pub const ATTR_SANS: u8 = 32;
pub const ATTR_SANS_REG: u8 = 64;

const MIN_PIXEL_ALPHA: f64 = 4.0;
const MIN_BLOCK_ALPHA: f64 = 0.08;

#[inline]
pub const fn rgb(r: u8, g: u8, b: u8) -> i32 {
    ((r as i32) << 16) | ((g as i32) << 8) | (b as i32)
}

pub fn lerp_color(c1: i32, c2: i32, t: f64) -> i32 {
    let k = t.clamp(0.0, 1.0);
    let r1 = ((c1 >> 16) & 0xff) as f64;
    let g1 = ((c1 >> 8) & 0xff) as f64;
    let b1 = (c1 & 0xff) as f64;
    let r2 = ((c2 >> 16) & 0xff) as f64;
    let g2 = ((c2 >> 8) & 0xff) as f64;
    let b2 = (c2 & 0xff) as f64;
    rgb(
        (r1 + (r2 - r1) * k).round() as u8,
        (g1 + (g2 - g1) * k).round() as u8,
        (b1 + (b2 - b1) * k).round() as u8,
    )
}

#[inline]
pub fn blend_packed(fg: u32, bg: u32, opacity: u32) -> u32 {
    if opacity >= 255 {
        return fg & 0xffffff;
    }
    let a = ((opacity as f64) * (256.0 / 255.0)).round() as u32;
    let inv = 256 - a;
    ((((fg & 0xff00ff) * a + (bg & 0xff00ff) * inv) >> 8) & 0xff00ff)
        | ((((fg & 0x00ff00) * a + (bg & 0x00ff00) * inv) >> 8) & 0x00ff00)
}

pub struct ThemePalette {
    pub bg_deep: i32,
    pub bg_left: i32,
    pub bg_mid: i32,
    pub bg_right: i32,
    pub bg_panel: i32,
    pub bg_panel_alt: i32,
    pub bg_hover: i32,
    pub bg_active: i32,
    pub bg_header: i32,
    pub bg_button: i32,
    pub bg_button_hover: i32,
    pub bg_button_active: i32,
    pub bg_button_disabled: i32,
    pub bg_modal: i32,
    pub bg_tooltip: i32,
    pub bg_ascend: i32,
    pub border: i32,
    pub border_bright: i32,
    pub border_gold: i32,
    pub border_wood: i32,
    pub border_beam: i32,
    pub text: i32,
    pub text_bright: i32,
    pub text_muted: i32,
    pub text_dim: i32,
    pub gold: i32,
    pub gold_dark: i32,
    pub amber: i32,
    pub green: i32,
    pub green_dark: i32,
    pub red: i32,
    pub red_dark: i32,
    pub cyan: i32,
    pub purple: i32,
    pub pink: i32,
    pub orange: i32,
    pub wrath: i32,
    pub fortune: i32,
    pub heavenly: i32,
    pub lump: i32,
}

pub const THEME: ThemePalette = ThemePalette {
    bg_deep: 0x0b1622,
    bg_left: 0x0f2438,
    bg_mid: 0x0c1724,
    bg_right: 0x131b26,
    bg_panel: 0x142233,
    bg_panel_alt: 0x192a3d,
    bg_hover: 0x233a54,
    bg_active: 0x2b4b6e,
    bg_header: 0x1a2c42,
    bg_button: 0x1c324a,
    bg_button_hover: 0x2c4d70,
    bg_button_active: 0x3b648f,
    bg_button_disabled: 0x131b24,
    bg_modal: 0x19120e,
    bg_tooltip: 0x0a121c,
    bg_ascend: 0x060916,
    border: 0x3b5570,
    border_bright: 0x6c95bd,
    border_gold: 0xd4a64a,
    border_wood: 0x6e4b2a,
    border_beam: 0x4f3823,
    text: 0xe8edf2,
    text_bright: 0xffffff,
    text_muted: 0x8fa3b8,
    text_dim: 0x56687a,
    gold: 0xffd55a,
    gold_dark: 0xb88928,
    amber: 0xf0a830,
    green: 0x5ce66c,
    green_dark: 0x215c2c,
    red: 0xff5c5c,
    red_dark: 0x5c1f1f,
    cyan: 0x5ce1ff,
    purple: 0xc78cff,
    pink: 0xff7ac6,
    orange: 0xff9944,
    wrath: 0xd93838,
    fortune: 0x59ff6e,
    heavenly: 0x73e8ff,
    lump: 0xfff0d1,
};

pub fn safe_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        let cp = ch as u32;
        if cp == 0xfe0e || cp == 0xfe0f || cp == 0x200d {
            continue;
        }
        if (0x2581..=0x2583).contains(&cp)
            || (0x2585..=0x2587).contains(&cp)
            || cp == 0x2605
            || cp == 0x2726
            || (0x1f000..=0x1faff).contains(&cp)
        {
            out.push('*');
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn is_wide_codepoint(cp: u32) -> bool {
    if cp < 0x1100 {
        return false;
    }
    (0x1100..=0x115f).contains(&cp)
        || cp == 0x2329
        || cp == 0x232a
        || (0x2e80..=0x303e).contains(&cp)
        || (0x3040..=0xa4cf).contains(&cp)
        || (0xac00..=0xd7a3).contains(&cp)
        || (0xf900..=0xfaff).contains(&cp)
        || (0xfe10..=0xfe19).contains(&cp)
        || (0xfe30..=0xfe6f).contains(&cp)
        || (0xff00..=0xff60).contains(&cp)
        || (0xffe0..=0xffe6).contains(&cp)
        || (0x1f300..=0x1f9ff).contains(&cp)
        || (0x20000..=0x2fffd).contains(&cp)
}

pub fn display_width(s: &str) -> usize {
    let mut w = 0;
    for ch in safe_text(s).chars() {
        let cp = ch as u32;
        if cp < 32 || (0x7f..0xa0).contains(&cp) {
            continue;
        }
        w += if is_wide_codepoint(cp) { 2 } else { 1 };
    }
    w
}

pub fn truncate_text(s: &str, max_w: usize) -> String {
    if max_w == 0 {
        return String::new();
    }
    let clean = safe_text(s);
    if display_width(&clean) <= max_w {
        return clean;
    }
    let mut out = String::new();
    let mut w = 0usize;
    let limit = max_w.saturating_sub(1);
    for ch in clean.chars() {
        let cw = if is_wide_codepoint(ch as u32) { 2 } else { 1 };
        if w + cw > limit {
            break;
        }
        out.push(ch);
        w += cw;
    }
    if max_w >= 2 {
        out.push('…');
    }
    out
}

pub fn wrap_text_lines(text: &str, max_w: usize, max_lines: usize) -> Vec<String> {
    if max_w == 0 || max_lines == 0 {
        return Vec::new();
    }
    let clean = safe_text(text);
    let mut out = Vec::new();
    for raw_line in clean.split('\n') {
        let mut cur = String::new();
        let mut cur_w = 0usize;
        for word in raw_line.split_whitespace() {
            let ww = display_width(word);
            if cur_w == 0 {
                if ww <= max_w {
                    cur.push_str(word);
                    cur_w = ww;
                } else {
                    // hard break long word
                    for ch in word.chars() {
                        let cw = if is_wide_codepoint(ch as u32) { 2 } else { 1 };
                        if cur_w + cw > max_w {
                            out.push(std::mem::take(&mut cur));
                            if out.len() >= max_lines {
                                return out;
                            }
                            cur_w = 0;
                        }
                        cur.push(ch);
                        cur_w += cw;
                    }
                }
            } else if cur_w + 1 + ww <= max_w {
                cur.push(' ');
                cur.push_str(word);
                cur_w += 1 + ww;
            } else {
                out.push(std::mem::take(&mut cur));
                if out.len() >= max_lines {
                    return out;
                }
                if ww <= max_w {
                    cur.push_str(word);
                    cur_w = ww;
                } else {
                    cur_w = 0;
                    for ch in word.chars() {
                        let cw = if is_wide_codepoint(ch as u32) { 2 } else { 1 };
                        if cur_w + cw > max_w {
                            out.push(std::mem::take(&mut cur));
                            if out.len() >= max_lines {
                                return out;
                            }
                            cur_w = 0;
                        }
                        cur.push(ch);
                        cur_w += cw;
                    }
                }
            }
        }
        if !cur.is_empty() || raw_line.is_empty() {
            out.push(cur);
            if out.len() >= max_lines {
                return out;
            }
        }
    }
    out
}

/* ============================================================================
   Typed HitMap Actions & Lazy Tooltip Sources
   ============================================================================ */

#[derive(Clone, Debug)]
pub enum HitAction {
    Noop,
    // Left Panel
    ClickBigCookie,
    OpenRenameBakery,
    ClickWrinkler(usize),
    ToggleSpecialTab(String),
    CloseSpecialTab,
    UpgradeSanta,
    UpgradeDragon,
    SelectDragonAura(usize),
    ClickSpecialPic,
    // Middle Panel Header & Dioramas
    ShowMenu(String),
    OpenAscendPrompt,
    ClickTicker,
    ClickLump,
    WinElfGrandma,
    MuteBuilding(usize, bool),
    LevelUpBuilding(usize),
    ToggleMinigame(String),
    CloseMinigame,
    OpenCustomizeYou,
    // Options
    OptionsJump(String),
    TogglePref(String),
    SetDisplayMode(DisplayMode),
    ToggleEco,
    AdjustVolume(i32),
    AdjustVolumeMusic(i32),
    SlideVolume { start_x: i32, len: i32, music: bool },
    SaveNow,
    SaveAndQuit,
    ExportSave,
    ImportSave,
    OpenSaveFileModal,
    OpenLoadFileModal,
    ImportSteamSave,
    ShowLangSelection,
    CheckModData,
    CheckForUpdates,
    ToggleUpdateCheck,
    ToggleHelp,
    ScrollHelp(i32),
    TriggerHardReset,
    OpenGiftSend,
    OpenGiftRedeem,
    SpawnSesameGolden,
    ToggleSesamePanel,
    // Stats & Info
    StatsTab(String),
    StatsFilter(bool, String), // (is_upg, filter)
    ClickTinyCookie,
    ClickAchievCrate(usize),
    ClickUpgradeCrate(usize),
    InfoJump(usize),
    WinOldenDays,
    // Right Panel / Store
    StoreBuyAll,
    ToggleShelfExpand(String),
    ToggleCompactStore,
    StoreBulk(i32),
    ClickUpgradeStore(usize),
    BuyBuilding(usize),
    SellBuilding(usize),
    // Minigames
    ToggleMinigameExpand,
    GardenClickTile(usize, usize),
    GardenClickSeed(usize),
    GardenSwitchSoil(usize),
    GardenToggleFreeze,
    GardenHarvestAll,
    GardenRefillLump,
    GardenAskConvert,
    MarketChartMode,
    MarketGraphCols,
    MarketShowAll,
    MarketUpgradeOffice,
    MarketBuyBroker,
    MarketTakeLoan(u8),
    MarketSelectGood(usize),
    MarketToggleHide(usize),
    MarketTrade(usize, i32),
    PantheonClickGod(usize),
    PantheonClickSlot(usize),
    PantheonUnslot(usize),
    PantheonRefillLump,
    GrimoireCastSpell(usize),
    GrimoireRefillLump,
    // Ascension
    AscendToggleView,
    AscendRefocus,
    AscendZoom(f64),
    AscendListFilter(String),
    AscendPickChallenge,
    AscendReincarnate,
    AscendClickNode(usize),
    // Responsive ultra-narrow pane switcher (`w < 36`)
    NarrowTab(u8),
    // Overlays, Shimmers, Notes, Jukebox, Choice Selector, Prompts, Sesame
    ClickShimmer(u32),
    CloseNote(u32),
    CloseAllNotes,
    ResumeSleep,
    CloseChoiceSelector,
    ChoicePick(usize, i32),
    JukeboxTrackDelta(i32),
    JukeboxTogglePause,
    JukeboxToggleAuto,
    JukeboxToggleLoop,
    JukeboxSetSound(i32),
    JukeboxRandomSound,
    PromptOption(usize),
    ClosePrompt,
    ExportCopyClip,
    ExportSaveFile,
    ImportPasteClip,
    ImportLoadFile,
    GiftSendField(u8),
    GiftBoxStep(i32),
    GiftSendWrap,
    GiftCopyCode,
    GiftRedeemPaste,
    GiftRedeemSubmit,
    ModDelete(String),
    ModDeleteAll,
    PermaPick(usize, usize),
    PermaConfirm(usize),
    PermaClear(usize),
    AuraPick(usize, usize),
    AuraConfirm(usize),
    ChallengeModePick(u8),
    LangPick(String),
    YouGeneStep(usize, i32),
    YouRandomize,
    YouExport,
    YouImport,
    YouCopyGenes,
    NameBakeryConfirm,
    NameBakeryRandom,
    ImportSaveSubmit,
    ImportSteamFromPrompt,
    AscendConfirm,
    CustomModalConfirm,
    CustomModalCancel,
    CustomModalUseSteam,
    HelpClose,
    SesameTab(String),
    SesameAction(String),
    SesameClose,
}

#[derive(Clone, Debug)]
pub enum WheelAction {
    BigCookieTriggerFinger,
    Scroll { key: String, step: i32, max: usize },
    Volume { music: bool },
    AscendZoom,
}

#[derive(Clone, Debug)]
pub enum TooltipSource {
    Static(String),
    Building(usize),
    MutedBuilding(usize),
    BuildingLevel(usize),
    Upgrade(usize, &'static str),
    Achiev(usize),
    Lump,
    Ascend,
    GardenSeed(usize),
    GardenTile(usize, usize),
    GardenSoil(usize),
    GardenTool(usize),
    GardenRefill,
    MarketGood(usize),
    MarketLoan(u8),
    MarketOffice,
    MarketBrokers,
    MarketTrade(usize, i32),
    PantheonGod(usize),
    PantheonSlot(usize),
    PantheonRefill,
    GrimoireSpell(usize),
    GrimoireRefill,
}

#[derive(Clone, Debug)]
struct Ellipse {
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
}

#[derive(Clone, Debug)]
pub struct HitRegion {
    pub id: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub z: i32,
    pub barrier: bool,
    pub on_click: Option<HitAction>,
    pub on_right_click: Option<HitAction>,
    pub on_wheel: Option<WheelAction>,
    pub on_slide: Option<HitAction>,
    pub drag_god: Option<usize>,
    pub drop_slot: Option<usize>,
    pub tooltip: Option<TooltipSource>,
    pub order: u32,
    /// Full mode: the element's exact box `[x, y, w, h]` in CSS px, before
    /// rounding to cells and clipping (tooltip anchoring uses it).
    pub px: Option<[f64; 4]>,
    ellipse: Option<Ellipse>,
}

impl HitRegion {
    pub fn new(id: impl Into<String>, x: i32, y: i32, w: i32, h: i32, z: i32) -> Self {
        Self {
            id: id.into(),
            x,
            y,
            w,
            h,
            z,
            barrier: false,
            on_click: None,
            on_right_click: None,
            on_wheel: None,
            on_slide: None,
            drag_god: None,
            drop_slot: None,
            tooltip: None,
            order: 0,
            px: None,
            ellipse: None,
        }
    }

    pub(crate) fn ellipse(id: impl Into<String>, cx: f64, cy: f64, rx: f64, ry: f64, z: i32) -> Self {
        let x = (cx - rx).floor() as i32;
        let y = (cy - ry).floor() as i32;
        let w = (cx + rx).ceil() as i32 - x;
        let h = (cy + ry).ceil() as i32 - y;
        let mut hit = Self::new(id, x, y, w, h, z);
        // Clipping the bounds must not shift or resize the original ellipse.
        hit.ellipse = Some(Ellipse { cx, cy, rx, ry });
        hit
    }

    pub(crate) fn contains(&self, x: i32, y: i32) -> bool {
        if x < self.x || x >= self.x + self.w || y < self.y || y >= self.y + self.h {
            return false;
        }
        if let Some(e) = &self.ellipse {
            let dx = (x as f64 + 0.5 - e.cx) / e.rx;
            let dy = (y as f64 + 0.5 - e.cy) / e.ry;
            return dx * dx + dy * dy <= 1.0;
        }
        true
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ClipRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

pub struct HitMap {
    pub regions: Vec<HitRegion>,
    order: u32,
}

impl Default for HitMap {
    fn default() -> Self {
        Self::new()
    }
}

impl HitMap {
    pub fn new() -> Self {
        Self {
            regions: Vec::with_capacity(256),
            order: 0,
        }
    }

    pub fn clear(&mut self) {
        self.regions.clear();
        self.order = 0;
    }

    pub fn add(&mut self, mut r: HitRegion, clip: ClipRect) {
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        let right = (clip.x + clip.w).min(r.x + r.w);
        let bottom = (clip.y + clip.h).min(r.y + r.h);
        r.x = clip.x.max(r.x);
        r.y = clip.y.max(r.y);
        r.w = right - r.x;
        r.h = bottom - r.y;
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        r.order = self.order;
        self.order += 1;
        self.regions.push(r);
    }

    pub fn hit_test<F: Fn(&HitRegion) -> bool>(&self, x: i32, y: i32, pred: F) -> Option<&HitRegion> {
        let mut best: Option<&HitRegion> = None;
        let mut floor = -1i32;
        for r in &self.regions {
            if r.contains(x, y) {
                if r.barrier && r.z > floor {
                    floor = r.z;
                }
                if !pred(r) {
                    continue;
                }
                let replace = match best {
                    None => true,
                    Some(b) => r.z > b.z || (r.z == b.z && r.order > b.order),
                };
                if replace {
                    best = Some(r);
                }
            }
        }
        best.filter(|b| b.z >= floor)
    }

    pub fn find_by_id(&self, id: &str) -> Option<&HitRegion> {
        self.regions.iter().find(|r| r.id == id)
    }
}

#[cfg(test)]
mod hit_tests {
    use super::*;

    #[test]
    fn retained_pixels_match_repainting_after_layer_changes() {
        let mut screen = ScreenBuffer::new(4, 2);
        screen.pixels = Some(PixelLayer::new(4, 2, 2, 2));
        let tile = RgbaBitmap { width: 8, height: 4, data: [80, 40, 20, 128].repeat(32) };
        let spot = RgbaBitmap { width: 2, height: 2, data: [100, 200, 150, 255].repeat(4) };
        let frame = |s: &mut ScreenBuffer, step: u32| {
            s.clear(if step < 4 { 0 } else { 0xffffff }, 0);
            s.blit_device("tile", &tile, 0, 0, &BlitOpts::default());
            if step != 3 {
                let opts = BlitOpts { alpha_scale: if step == 5 { 0.5 } else { 1.0 }, ..Default::default() };
                s.blit_device("spot", &spot, if step < 2 { 0 } else { 2 }, 0, &opts);
            }
            if step == 6 {
                s.dim_backdrop();
            }
            s.blit_device_pixels(Arc::new(vec![0xff000000 | step; 4]), 2, 2, 6, 2, &BlitOpts::default());
            s.end_frame();
        };
        for step in 0..8 {
            frame(&mut screen, step);
            let mut fresh = ScreenBuffer::new(4, 2);
            fresh.pixels = Some(PixelLayer::new(4, 2, 2, 2));
            frame(&mut fresh, step);
            assert_eq!(screen.pixels.as_ref().unwrap().colors, fresh.pixels.unwrap().colors, "frame {step}");
        }
    }

    #[test]
    fn a_retained_but_unsubmitted_scene_still_reaches_the_terminal() {
        let mut screen = ScreenBuffer::new(2, 1);
        screen.set_pixel_size(3, 6, GfxProtocol::Sixel);
        let tile = RgbaBitmap { width: 6, height: 6, data: [255, 0, 0, 255].repeat(36) };
        let paint = |s: &mut ScreenBuffer, x| {
            s.clear(0, 0);
            s.blit_device("tile", &tile, x, 0, &BlitOpts::default());
            s.end_frame();
        };
        let mut out = String::new();
        paint(&mut screen, 3);
        screen.render_diff(&mut out);
        paint(&mut screen, 0); // Hit testing after a resize, not sent.
        paint(&mut screen, 0);
        screen.render_diff(&mut out);
        assert!(out.contains("\x1b[1;1H\x1bP") && out.contains(";2;100;0;0"));
        paint(&mut screen, 0);
        screen.render_diff(&mut out);
        assert!(out.is_empty());
        screen.force_full_redraw = true;
        screen.render_diff(&mut out);
        assert!(out.contains(";2;100;0;0!6~"));
    }

    #[test]
    fn disc_samples_cell_centers_at_different_aspects() {
        for (cw, ch) in [(1.0, 2.0), (9.0, 19.0), (12.0, 12.0)] {
            let radius = 6.25 * cw;
            let hit = HitRegion::ellipse("disc", 8.5, 7.25, radius / cw, radius / ch, 1);
            for y in 0..15 {
                for x in 0..17 {
                    let dx = (x as f64 + 0.5 - 8.5) * cw;
                    let dy = (y as f64 + 0.5 - 7.25) * ch;
                    assert_eq!(hit.contains(x, y), dx.hypot(dy) <= radius, "{cw}x{ch} at {x},{y}");
                }
            }
        }
    }

    #[test]
    fn clipped_disc_passes_corner_clicks_and_scrolls_to_rectangle_below() {
        let mut hits = HitMap::new();
        let clip = ClipRect { x: 10, y: 0, w: 10, h: 10 };
        let mut rect = HitRegion::new("rect", 10, 0, 10, 10, 1);
        rect.on_click = Some(HitAction::OpenRenameBakery);
        rect.on_wheel = Some(WheelAction::Volume { music: false });
        hits.add(rect, clip);
        let mut disc = HitRegion::ellipse("disc", 10.0, 5.0, 10.0, 5.0, 2);
        disc.on_click = Some(HitAction::ClickBigCookie);
        disc.on_wheel = Some(WheelAction::BigCookieTriggerFinger);
        hits.add(disc, clip);

        assert!(hits.hit_test(9, 5, |_| true).is_none());
        for (x, y, expected) in [(10, 0, "disc"), (19, 4, "disc"), (19, 0, "rect"), (19, 9, "rect")] {
            assert_eq!(hits.hit_test(x, y, |r| r.on_click.is_some()).unwrap().id, expected);
            assert_eq!(hits.hit_test(x, y, |r| r.on_wheel.is_some()).unwrap().id, expected);
        }
    }
}

/* ============================================================================
   Native PixelLayer (directly batches into `cookie_terminal::Surface::compose`)
   ============================================================================ */

#[derive(Clone)]
pub struct BlitOpts {
    pub alpha_scale: f64,
    pub brightness: f64,
    pub tint: Option<[f64; 4]>, // [r, g, b, strength]
    pub silhouette: Option<i32>,
    pub fallback_bg: Option<i32>,
    pub flip_x: bool,
    pub keep_text: bool,
    pub additive: bool,
}

impl Default for BlitOpts {
    fn default() -> Self {
        Self {
            alpha_scale: 1.0,
            brightness: 1.0,
            tint: None,
            silhouette: None,
            fallback_bg: None,
            flip_x: false,
            keep_text: true,
            additive: false,
        }
    }
}

struct QueuedBlit {
    pixels: Arc<Vec<u32>>,
    transient: bool,
    width: usize,
    height: usize,
    x: i32,
    y: i32,
    cols: std::ops::Range<usize>,
    rows: std::ops::Range<usize>,
    clip: Option<[i32; 4]>,
    opacity: f64,
    flip: bool,
    additive: bool,
}

impl QueuedBlit {
    fn matches(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.pixels, &other.pixels)
            && self.x == other.x && self.y == other.y
            && self.width == other.width && self.height == other.height
            && self.cols == other.cols && self.rows == other.rows && self.clip == other.clip
            && self.opacity == other.opacity && self.flip == other.flip && self.additive == other.additive
    }

    fn invalidate(&self, cols: usize, prior: &mut [Option<(u32, usize)>]) {
        for y in self.rows.clone() {
            prior[y * cols + self.cols.start..y * cols + self.cols.end].fill(None);
        }
    }
}

// Retire old sizes gradually: a single large animation shouldn't evict every glyph.
struct BitmapCache<T> {
    entries: HashMap<Arc<str>, Arc<T>>,
    order: VecDeque<(Arc<str>, usize)>,
    bytes: usize,
    limit: usize,
}

impl<T> BitmapCache<T> {
    fn new(limit: usize) -> Self {
        Self { entries: HashMap::new(), order: VecDeque::new(), bytes: 0, limit }
    }

    fn get(&self, key: &str) -> Option<&Arc<T>> {
        self.entries.get(key)
    }

    fn insert(&mut self, key: &str, bitmap: &Arc<T>, bytes: usize) {
        if bytes > self.limit {
            return;
        }
        while self.bytes + bytes > self.limit || self.order.len() >= 2400 {
            let (old, size) = self.order.pop_front().unwrap();
            self.entries.remove(&old);
            self.bytes -= size;
        }
        let key: Arc<str> = key.into();
        self.order.push_back((Arc::clone(&key), bytes));
        self.entries.insert(key, Arc::clone(bitmap));
        self.bytes += bytes;
    }
}

pub struct PixelLayer {
    pub cols: usize,
    pub rows: usize,
    pub cw: usize,
    pub ch: usize,
    pub size: usize,
    pub mask: Vec<u8>,
    pub colors: Vec<u32>,
    pub first: Vec<u32>,
    queue: Vec<QueuedBlit>,
    previous: Vec<QueuedBlit>,
    pending_bg: Vec<Option<u32>>,
    prior_seed: Vec<Option<(u32, usize)>>,
    // Survives multiple composition passes between terminal submissions.
    retained: Vec<u8>,
    single_pass: bool,
    raster_cache: BitmapCache<RgbaBitmap>,
    packed_cache: BitmapCache<Vec<u32>>,
    plates: HashMap<usize, Arc<RgbaBitmap>>,
    pub fonts: FontCache,
}

impl PixelLayer {
    pub fn new(cols: usize, rows: usize, cw: usize, ch: usize) -> Self {
        let size = cw * ch;
        let len = cols * rows;
        Self {
            cols,
            rows,
            cw,
            ch,
            size,
            mask: vec![0; len],
            colors: vec![0; len * size],
            first: vec![0; len],
            queue: Vec::with_capacity(512),
            previous: Vec::new(),
            pending_bg: vec![None; len],
            prior_seed: vec![None; len],
            retained: vec![0; len],
            single_pass: false,
            raster_cache: BitmapCache::new(24 << 20),
            packed_cache: BitmapCache::new(32 << 20),
            plates: HashMap::new(),
            fonts: FontCache::new(),
        }
    }

    pub fn begin(&mut self) {
        self.queue.clear();
        self.first.fill(0);
        self.pending_bg.fill(None);
        self.single_pass = true;
    }

    // Match from the top: adding particles early in the frame need not
    // invalidate the store painted after them. Both old and new footprints
    // matter when a sprite moves. No hashes or mutable pixel identities.
    fn prepare_cells(&mut self) {
        for (a, b) in self.previous.iter().rev().zip(self.queue.iter().rev()) {
            if !a.matches(b) {
                a.invalidate(self.cols, &mut self.prior_seed);
                b.invalidate(self.cols, &mut self.prior_seed);
            }
        }
        // Only cells with the same number of draws since their first
        // visible sprite can be reused, so unmatched prefixes are excluded.
        for i in 0..self.mask.len() {
            let seed = self.pending_bg[i].take().filter(|_| self.mask[i] != 0)
                .map(|bg| (bg, self.queue.len() - self.first[i] as usize));
            if let Some((bg, _)) = seed {
                if seed == self.prior_seed[i] {
                    self.first[i] = u32::MAX;
                    continue;
                }
                self.colors[i * self.size..(i + 1) * self.size].fill(bg);
            }
            self.retained[i] = 0;
            self.prior_seed[i] = seed;
        }
    }

    // A mid-frame read/modify/write (e.g. dimming behind a dialog)
    // invalidates the single-pass history even when no draws are pending.
    pub fn flush(&mut self) {
        if self.single_pass {
            self.prepare_cells();
        }
        self.previous.clear();
        self.prior_seed.fill(None);
        self.retained.fill(0);
        self.single_pass = false;
        self.compose();
        self.queue.clear();
    }

    fn finish(&mut self) {
        if !self.single_pass {
            if !self.queue.is_empty() {
                self.flush();
            }
            return;
        }
        self.prepare_cells();
        self.single_pass = false;
        self.previous.clear();
        self.compose();
        std::mem::swap(&mut self.previous, &mut self.queue);
        // Dynamic canvas buffers must be uniquely owned again between frames.
        static EMPTY: std::sync::LazyLock<Arc<Vec<u32>>> = std::sync::LazyLock::new(Arc::default);
        for q in &mut self.previous {
            if q.transient {
                q.pixels = Arc::clone(&EMPTY);
            }
        }
    }

    fn compose(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        let draws: Vec<Blit<'_>> = self
            .queue
            .iter()
            .map(|q| Blit {
                pixels: &q.pixels,
                width: q.width,
                height: q.height,
                x: q.x,
                y: q.y,
                columns: q.cols.clone(),
                rows: q.rows.clone(),
                clip: q.clip,
                flip: q.flip,
                opacity: q.opacity,
                additive: q.additive,
            })
            .collect();
        let _ = Surface {
            columns: self.cols,
            cell_width: self.cw,
            cell_height: self.ch,
            colors: &mut self.colors,
            first: &self.first,
            mask: &self.mask,
        }
        .compose(&draws);
        self.first.fill(0);
    }

    pub fn get_or_raster(&mut self, sp: &Sprite) -> Arc<RgbaBitmap> {
        // Each layer has a single cell size for its entire lifetime.
        if let Some(bmp) = self.raster_cache.get(&sp.cache_key) {
            return Arc::clone(bmp);
        }
        let bmp = sp.raster_for(self.cw, self.ch);
        self.raster_cache.insert(&sp.cache_key, &bmp, bmp.data.len());
        bmp
    }

    fn pack_bitmap(&mut self, cache_key: &str, bmp: &RgbaBitmap, opts: &BlitOpts) -> Arc<Vec<u32>> {
        let pkey = format!(
            "{cache_key}/{:.2}/{:?}/{:?}",
            opts.brightness,
            opts.tint.map(|t| [t[0] as i32, t[1] as i32, t[2] as i32, (t[3] * 100.0) as i32]),
            opts.silhouette
        );
        if let Some(p) = self.packed_cache.get(&pkey) {
            return Arc::clone(p);
        }
        let n = bmp.width * bmp.height;
        if opts.brightness == 1.0 && opts.tint.is_none() && opts.silhouette.is_none() {
            let pixels = bmp.data.chunks_exact(4)
                .map(|p| u32::from_be_bytes([p[3], p[0], p[1], p[2]]))
                .collect();
            let arc = Arc::new(pixels);
            self.packed_cache.insert(&pkey, &arc, n * size_of::<u32>());
            return arc;
        }
        let mut pixels = vec![0u32; n];
        let mix = opts.tint.map(|t| t[3]).unwrap_or(0.0);
        let light = opts.brightness * (1.0 - mix);
        let (tr, tg, tb) = opts
            .tint
            .map(|t| (t[0] * mix, t[1] * mix, t[2] * mix))
            .unwrap_or((0.0, 0.0, 0.0));
        for i in 0..n {
            let j = i * 4;
            let a = bmp.data[j + 3] as u32;
            let rgb_v = if let Some(sil) = opts.silhouette {
                (sil as u32) & 0xffffff
            } else {
                let r = (bmp.data[j] as f64 * light + tr).clamp(0.0, 255.0) as u32;
                let g = (bmp.data[j + 1] as f64 * light + tg).clamp(0.0, 255.0) as u32;
                let b = (bmp.data[j + 2] as f64 * light + tb).clamp(0.0, 255.0) as u32;
                (r << 16) | (g << 8) | b
            };
            pixels[i] = (a << 24) | rgb_v;
        }
        let arc = Arc::new(pixels);
        self.packed_cache.insert(&pkey, &arc, n * size_of::<u32>());
        arc
    }

    pub fn measure_label(&mut self, text: &str, scale: f64, attr: u8) -> usize {
        let style = if (attr & ATTR_SERIF) != 0 {
            4
        } else if (attr & ATTR_SANS) != 0 {
            5
        } else if (attr & ATTR_SANS_REG) != 0 {
            6
        } else {
            (attr & 1) | ((attr & 4) >> 1)
        };
        let cw_s = (self.cw as f64 * scale).round().max(1.0) as usize;
        let ch_s = (self.ch as f64 * scale).round().max(1.0) as usize;
        let proportional = style >= 4;
        let space_w = self.fonts.space_advance(style, cw_s, ch_s).max(1) as usize;
        let mut total = 0usize;
        for c in text.chars() {
            if c == ' ' {
                total += space_w;
                continue;
            }
            let Some((used_style, g)) = self.fonts.glyph_with_fallback(style, cw_s, ch_s, c) else {
                return 0;
            };
            total += if proportional && used_style >= 4 {
                g.adv.max(1) as usize
            } else {
                cw_s
            };
        }
        total
    }
}

/* ============================================================================
   ScreenBuffer
   ============================================================================ */

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GfxProtocol {
    Text,
    Sixel,
    Kitty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DisplayMode {
    Minimal,
    Classic,
    Full,
}

impl DisplayMode {
    pub const ALL: [DisplayMode; 3] = [
        DisplayMode::Minimal,
        DisplayMode::Classic,
        DisplayMode::Full,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            DisplayMode::Minimal => "minimal",
            DisplayMode::Classic => "classic",
            DisplayMode::Full => "full",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "minimal" => Some(DisplayMode::Minimal),
            "classic" => Some(DisplayMode::Classic),
            "full" => Some(DisplayMode::Full),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DisplayMode::Minimal => "Minimal",
            DisplayMode::Classic => "Classic",
            DisplayMode::Full => "Full",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            DisplayMode::Minimal => "Min",
            DisplayMode::Classic => "Cls",
            DisplayMode::Full => "Full",
        }
    }

    pub fn tiny_label(self) -> &'static str {
        match self {
            DisplayMode::Minimal => "M",
            DisplayMode::Classic => "C",
            DisplayMode::Full => "F",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeStatus {
    Pending,
    Complete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FullStatus {
    /// Sixel or Kitty supported and current cell/viewport dimensions fit the pixel buffer.
    Available(GfxProtocol),
    /// Waiting on startup capability probes (within bounded timeout).
    Probing,
    /// Probes completed (or timed out) without Sixel or Kitty support.
    UnsupportedProtocol,
    /// Terminal supports Sixel/Kitty, but reported cell pixel dimensions are unusable.
    InvalidCellSize { cw: usize, ch: usize },
    /// Terminal supports Sixel (not Kitty), and rows/cell height cannot align to 6px Sixel bands.
    SixelBandMismatch { rows: usize, ch: usize },
    /// Terminal supports Sixel/Kitty, but the viewport exceeds the 12M-pixel buffer cap.
    ViewportTooLarge { width_px: usize, height_px: usize },
    /// The viewport is smaller than the game's minimum window, in CSS px.
    ViewportTooSmall { width_css: usize, height_css: usize },
}

impl FullStatus {
    pub fn is_available(self) -> bool {
        matches!(self, FullStatus::Available(_))
    }

    pub fn is_disabled(self) -> bool {
        !matches!(self, FullStatus::Available(_) | FullStatus::Probing)
    }

    pub fn protocol(self) -> Option<GfxProtocol> {
        match self {
            FullStatus::Available(p) => Some(p),
            _ => None,
        }
    }
}

pub struct ScreenBuffer {
    pub width: usize,
    pub height: usize,
    pub codes: Vec<u32>,
    pub fg: Vec<i32>,
    pub bg: Vec<i32>,
    pub attr: Vec<u8>,
    pub hits: HitMap,
    clip_stack: Vec<ClipRect>,
    /// Device-pixel clips `[x0, y0, x1, y1]` (exclusive) for Full-mode boxes.
    px_clip_stack: Vec<[i32; 4]>,
    /// True when rendering in Minimal (text-only) display mode.
    pub minimal: bool,
    pub css_filters: bool,
    pub pixels: Option<PixelLayer>,
    pub text_aspect: f64,
    pub protocol: GfxProtocol,
    encoder: Option<Terminal>,
    pending_delete: String,
    pub force_full_redraw: bool,
    surface_cache: BitmapCache<RgbaBitmap>,
    text_cache: BitmapCache<crate::tui::text::TextBitmap>,
}

impl ScreenBuffer {
    pub fn new(width: usize, height: usize) -> Self {
        let mut s = Self {
            width: 0,
            height: 0,
            codes: Vec::new(),
            fg: Vec::new(),
            bg: Vec::new(),
            attr: Vec::new(),
            hits: HitMap::new(),
            clip_stack: Vec::new(),
            px_clip_stack: Vec::new(),
            minimal: false,
            css_filters: true,
            pixels: None,
            text_aspect: 0.5,
            protocol: GfxProtocol::Text,
            encoder: None,
            pending_delete: String::new(),
            force_full_redraw: true,
            surface_cache: BitmapCache::new(64 << 20),
            text_cache: BitmapCache::new(16 << 20),
        };
        s.resize(width, height);
        s
    }

    pub fn cell_aspect(&self) -> f64 {
        self.pixels.as_ref().map_or(self.text_aspect, |p| p.cw as f64 / p.ch as f64)
    }

    pub fn set_pixel_size(&mut self, cw: usize, ch: usize, protocol: GfxProtocol) {
        let cur_cw = self.pixels.as_ref().map(|p| p.cw).unwrap_or(0);
        let cur_ch = self.pixels.as_ref().map(|p| p.ch).unwrap_or(0);
        if cur_cw == cw && cur_ch == ch && self.protocol == protocol {
            return;
        }
        self.reset_encoder();
        self.hits.clear();
        self.protocol = if cw > 0 && ch > 0 {
            protocol
        } else {
            GfxProtocol::Text
        };
        self.pixels = if cw > 0 && ch > 0 {
            Some(PixelLayer::new(self.width, self.height, cw, ch))
        } else {
            None
        };
        self.force_full_redraw = true;
    }

    pub fn resize(&mut self, width: usize, height: usize) {
        let w = width.max(1);
        let h = height.max(1);
        if w == self.width && h == self.height {
            return;
        }
        self.reset_encoder();
        self.hits.clear();
        self.clip_stack.clear();
        self.px_clip_stack.clear();
        self.width = w;
        self.height = h;
        if let Some(ref p) = self.pixels {
            let (cw, ch) = (p.cw, p.ch);
            self.pixels = Some(PixelLayer::new(w, h, cw, ch));
        }
        let len = w * h;
        self.codes = vec![' ' as u32; len];
        self.fg = vec![THEME.text; len];
        self.bg = vec![THEME.bg_deep; len];
        self.attr = vec![0; len];
        self.force_full_redraw = true;
    }

    pub fn clear(&mut self, bg: i32, fg: i32) {
        self.codes.fill(' ' as u32);
        self.fg.fill(fg);
        self.bg.fill(bg);
        self.attr.fill(0);
        if let Some(ref mut p) = self.pixels {
            p.mask.fill(0);
            p.begin();
        }
        self.hits.clear();
        self.clip_stack.clear();
        self.px_clip_stack.clear();
    }

    pub fn end_frame(&mut self) {
        if let Some(ref mut p) = self.pixels {
            p.finish();
        }
    }

    pub fn reset_encoder(&mut self) {
        if let Some(ref mut enc) = self.encoder {
            self.pending_delete.push_str(&enc.clear_images());
        }
        self.encoder = None;
    }

    pub(crate) fn release_bitmap_caches(&mut self) {
        self.surface_cache = BitmapCache::new(self.surface_cache.limit);
        self.text_cache = BitmapCache::new(self.text_cache.limit);
    }

    pub fn release_graphics(&mut self) -> String {
        self.reset_encoder();
        std::mem::take(&mut self.pending_delete)
    }

    pub fn render_diff(&mut self, out: &mut String) {
        self.end_frame();
        if self.encoder.is_none() {
            let mode = match (&self.pixels, self.protocol) {
                (Some(p), GfxProtocol::Kitty) => Graphics::Kitty {
                    cw: p.cw as u32,
                    ch: p.ch as u32,
                    base: 0x4300_0000 + (std::process::id() % 4096) * 65536,
                },
                (Some(p), _) => Graphics::Sixel {
                    cw: p.cw as u32,
                    ch: p.ch as u32,
                },
                _ => Graphics::Text,
            };
            self.encoder = Terminal::new(self.width as u32, self.height as u32, mode).ok();
        }
        let Some(ref mut enc) = self.encoder else {
            out.clear();
            std::mem::swap(out, &mut self.pending_delete);
            return;
        };
        static EMPTY_U8: &[u8] = &[];
        static EMPTY_U32: &[u32] = &[];
        let (mask, pixels, retained): (&[u8], &[u32], &[u8]) = match &self.pixels {
            Some(p) => (&p.mask, &p.colors, &p.retained),
            None => (EMPTY_U8, EMPTY_U32, EMPTY_U8),
        };
        let sent = enc.frame_with_reuse(
            Frame {
                codes: &self.codes,
                fg: &self.fg,
                bg: &self.bg,
                attrs: &self.attr,
                mask,
                pixels,
            },
            self.force_full_redraw,
            out,
            retained,
        );
        if let Some(p) = &mut self.pixels {
            if sent.is_ok() {
                p.retained.copy_from_slice(&p.mask);
            } else {
                p.retained.fill(0);
            }
        }
        self.force_full_redraw = sent.is_err();
        if !self.pending_delete.is_empty() {
            out.insert_str(0, &self.pending_delete);
            self.pending_delete.clear();
        }
    }

    /// Rasterize the entire ScreenBuffer (pixel layer + ANSI cells) to an RGBA image for visual PNG verification!
    pub fn render_to_rgba(&mut self) -> (usize, usize, Vec<u8>) {
        self.end_frame();
        let (cw, ch) = self
            .pixels
            .as_ref()
            .map(|p| (p.cw, p.ch))
            .unwrap_or((10, 20));
        let pw = self.width * cw;
        let ph = self.height * ch;
        let mut rgba = vec![0u8; pw * ph * 4];
        let mut fonts = FontCache::new();

        for row in 0..self.height {
            for col in 0..self.width {
                let idx = row * self.width + col;
                let masked = self.pixels.as_ref().map(|p| p.mask[idx] != 0).unwrap_or(false);
                if masked {
                    let p = self.pixels.as_ref().unwrap();
                    let start = idx * p.size;
                    for py in 0..ch {
                        for px in 0..cw {
                            let c = p.colors[start + py * cw + px];
                            let out_i = ((row * ch + py) * pw + (col * cw + px)) * 4;
                            rgba[out_i] = ((c >> 16) & 0xff) as u8;
                            rgba[out_i + 1] = ((c >> 8) & 0xff) as u8;
                            rgba[out_i + 2] = (c & 0xff) as u8;
                            rgba[out_i + 3] = 255;
                        }
                    }
                } else {
                    let bg_c = self.bg[idx].max(0) as u32;
                    let fg_raw = self.fg[idx].max(0) as u32;
                    let attr = self.attr[idx];
                    let fg_c = if (attr & ATTR_DIM) != 0 {
                        blend_packed(fg_raw, bg_c, 128)
                    } else {
                        fg_raw
                    };
                    let cp = self.codes[idx];
                    let ch_c = char::from_u32(cp).unwrap_or(' ');
                    for py in 0..ch {
                        for px in 0..cw {
                            let out_i = ((row * ch + py) * pw + (col * cw + px)) * 4;
                            rgba[out_i] = ((bg_c >> 16) & 0xff) as u8;
                            rgba[out_i + 1] = ((bg_c >> 8) & 0xff) as u8;
                            rgba[out_i + 2] = (bg_c & 0xff) as u8;
                            rgba[out_i + 3] = 255;
                        }
                    }
                    if cp != 0 && ch_c != ' ' {
                        if matches!(ch_c, '▀' | '▄' | '▌' | '▐' | '█' | '░' | '─' | '│' | '═' | '║') {
                            for py in 0..ch {
                                for px in 0..cw {
                                    let hit = match ch_c {
                                        '▀' => py < ch / 2,
                                        '▄' => py >= ch / 2,
                                        '▌' => px < cw / 2,
                                        '▐' => px >= cw / 2,
                                        '█' => true,
                                        '░' => (px + (py & 1) * 2) % 4 == 0,
                                        '─' => py == ch / 2,
                                        '│' => px == cw / 2,
                                        '═' => (py as isize - (ch / 2) as isize).abs() == 1,
                                        '║' => (px as isize - (cw / 2) as isize).abs() == 1,
                                        _ => false,
                                    };
                                    if hit {
                                        let out_i = ((row * ch + py) * pw + (col * cw + px)) * 4;
                                        rgba[out_i] = ((fg_c >> 16) & 0xff) as u8;
                                        rgba[out_i + 1] = ((fg_c >> 8) & 0xff) as u8;
                                        rgba[out_i + 2] = (fg_c & 0xff) as u8;
                                    }
                                }
                            }
                        } else {
                            let style = (attr & 1) | ((attr & 4) >> 1);
                            let glyph = if let Some(ref mut p) = self.pixels {
                                p.fonts.glyph(style, cw, ch, ch_c)
                            } else {
                                fonts.glyph(style, cw, ch, ch_c)
                            };
                            if let Some(g) = glyph {
                                let bmp = &g.ink;
                                for py in 0..ch.min(bmp.height.saturating_sub(2)) {
                                    for px in 0..cw.min(bmp.width.saturating_sub(2)) {
                                        let a = bmp.data[((py + 1) * bmp.width + (px + 1)) * 4 + 3] as u32;
                                        if a > 0 {
                                            let c = blend_packed(fg_c, bg_c, a);
                                            let out_i = ((row * ch + py) * pw + (col * cw + px)) * 4;
                                            rgba[out_i] = ((c >> 16) & 0xff) as u8;
                                            rgba[out_i + 1] = ((c >> 8) & 0xff) as u8;
                                            rgba[out_i + 2] = (c & 0xff) as u8;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        (pw, ph, rgba)
    }

    pub fn push_clip(&mut self, x: i32, y: i32, w: i32, h: i32) {
        let cur = self.get_clip();
        let nx = cur.x.max(x);
        let ny = cur.y.max(y);
        let nr = (cur.x + cur.w).min(x + w);
        let nb = (cur.y + cur.h).min(y + h);
        self.clip_stack.push(ClipRect {
            x: nx,
            y: ny,
            w: (nr - nx).max(0),
            h: (nb - ny).max(0),
        });
    }

    pub fn pop_clip(&mut self) {
        self.clip_stack.pop();
    }

    /// Clip subsequent pixel blits to a device-pixel rectangle (intersected
    /// with any enclosing one). Cell text and hit regions are unaffected.
    pub fn push_clip_px(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let next = match self.px_clip_stack.last() {
            Some(&[a, b, c, d]) => [x0.max(a), y0.max(b), x1.min(c).max(x0.max(a)), y1.min(d).max(y0.max(b))],
            None => [x0, y0, x1.max(x0), y1.max(y0)],
        };
        self.px_clip_stack.push(next);
    }

    pub fn pop_clip_px(&mut self) {
        self.px_clip_stack.pop();
    }

    pub fn clip_px(&self) -> Option<[i32; 4]> {
        self.px_clip_stack.last().copied()
    }

    pub fn get_clip(&self) -> ClipRect {
        self.clip_stack.last().copied().unwrap_or(ClipRect {
            x: 0,
            y: 0,
            w: self.width as i32,
            h: self.height as i32,
        })
    }

    pub fn add_hit(&mut self, r: HitRegion) {
        let clip = self.get_clip();
        self.hits.add(r, clip);
    }

    pub fn dim_backdrop(&mut self) {
        if let Some(ref mut p) = self.pixels {
            p.flush();
        }
        let dim = |c: i32| if c < 0 { c } else { ((c as u32 >> 1) & 0x7f7f7f) as i32 };
        for v in &mut self.fg {
            *v = dim(*v);
        }
        for v in &mut self.bg {
            *v = dim(*v);
        }
        if let Some(ref mut p) = self.pixels {
            let size = p.size;
            for (i, &m) in p.mask.iter().enumerate() {
                if m != 0 {
                    for px in &mut p.colors[i * size..(i + 1) * size] {
                        *px = (*px >> 1) & 0x7f7f7f;
                    }
                }
            }
        }
    }

    pub fn get_bg(&self, x: i32, y: i32) -> i32 {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return THEME.bg_deep;
        }
        let idx = y as usize * self.width + x as usize;
        if let Some(ref p) = self.pixels {
            if p.mask[idx] != 0 {
                return (p.pending_bg[idx].unwrap_or(p.colors[idx * p.size]) & 0xffffff) as i32;
            }
        }
        self.bg[idx]
    }

    pub fn set_cell(&mut self, x: i32, y: i32, ch: char, fg: i32, bg: Option<i32>, attr: u8) {
        let c = self.get_clip();
        if x < c.x || x >= c.x + c.w || y < c.y || y >= c.y + c.h {
            return;
        }
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let idx = y as usize * self.width + x as usize;
        if let Some(bg_c) = bg {
            if let Some(ref mut p) = self.pixels {
                p.mask[idx] = 0;
            }
            self.bg[idx] = bg_c;
        } else if let Some(ref p) = self.pixels {
            if p.mask[idx] != 0 && ch != ' ' {
                let s = ch.to_string();
                self.draw_overlay_text(x as f64, y as f64, &s, fg, 1, 1.0);
                return;
            }
        }
        self.codes[idx] = ch as u32;
        self.fg[idx] = fg;
        self.attr[idx] = attr;
    }

    pub fn fill_rect(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        ch: char,
        fg: i32,
        bg: Option<i32>,
        attr: u8,
    ) {
        let c = self.get_clip();
        let x0 = x.max(c.x).max(0);
        let y0 = y.max(c.y).max(0);
        let x1 = (x + w).min(c.x + c.w).min(self.width as i32);
        let y1 = (y + h).min(c.y + c.h).min(self.height as i32);
        for ry in y0..y1 {
            for rx in x0..x1 {
                self.set_cell(rx, ry, ch, fg, bg, attr);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        x: i32,
        y: i32,
        text: &str,
        fg: i32,
        bg: Option<i32>,
        attr: u8,
        max_w: usize,
    ) -> usize {
        if max_w == 0 {
            return 0;
        }
        let c = self.get_clip();
        if y < c.y || y >= c.y + c.h || y < 0 || y >= self.height as i32 {
            return 0;
        }
        let s = truncate_text(text, max_w);
        if bg.is_none() {
            if let Some(ref p) = self.pixels {
                let row_off = y as usize * self.width;
                let any_masked = (x.max(0) as usize..(x + display_width(&s) as i32).max(0).min(self.width as i32) as usize)
                    .any(|col| p.mask[row_off + col] != 0);
                if any_masked {
                    self.draw_overlay_text(x as f64, y as f64, &s, fg, max_w, 1.0);
                    return display_width(&s);
                }
            }
        }
        let mut col = x;
        let mut used = 0usize;
        for ch in s.chars() {
            let cp = ch as u32;
            if cp < 32 || (0x7f..0xa0).contains(&cp) {
                continue;
            }
            let cw = if is_wide_codepoint(cp) { 2 } else { 1 };
            if used + cw > max_w {
                break;
            }
            if col >= c.x && col < c.x + c.w && col >= 0 && col < self.width as i32 {
                let idx = y as usize * self.width + col as usize;
                if let Some(bg_c) = bg {
                    if let Some(ref mut p) = self.pixels {
                        p.mask[idx] = 0;
                    }
                    self.bg[idx] = bg_c;
                }
                self.codes[idx] = cp;
                self.fg[idx] = fg;
                self.attr[idx] = attr;
                if cw == 2 && col + 1 < c.x + c.w && (col + 1) < self.width as i32 {
                    let idx2 = idx + 1;
                    if let Some(bg_c) = bg {
                        if let Some(ref mut p) = self.pixels {
                            p.mask[idx2] = 0;
                        }
                        self.bg[idx2] = bg_c;
                    }
                    self.codes[idx2] = 0;
                    self.fg[idx2] = fg;
                    self.attr[idx2] = attr;
                }
            }
            col += cw as i32;
            used += cw;
        }
        used
    }

    pub fn draw_centered(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        text: &str,
        fg: i32,
        bg: Option<i32>,
        attr: u8,
    ) {
        if w <= 0 {
            return;
        }
        let t = truncate_text(text, w as usize);
        let tw = display_width(&t) as i32;
        let off = ((w - tw) / 2).max(0);
        self.draw_text(x + off, y, &t, fg, bg, attr, (w - off) as usize);
    }

    pub fn draw_right(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        text: &str,
        fg: i32,
        bg: Option<i32>,
        attr: u8,
    ) {
        if w <= 0 {
            return;
        }
        let t = truncate_text(text, w as usize);
        let tw = display_width(&t) as i32;
        let off = (w - tw).max(0);
        self.draw_text(x + off, y, &t, fg, bg, attr, (w - off) as usize);
    }

    pub fn draw_h_line(&mut self, x: i32, y: i32, w: i32, fg: i32, bg: Option<i32>, ch: char) {
        for i in 0..w {
            self.set_cell(x + i, y, ch, fg, bg, 0);
        }
    }

    pub fn draw_v_line(&mut self, x: i32, y: i32, h: i32, fg: i32, bg: Option<i32>, ch: char) {
        for i in 0..h {
            self.set_cell(x, y + i, ch, fg, bg, 0);
        }
    }

    pub fn draw_wood_beam_v(&mut self, x: i32, y: i32, h: i32) {
        self.draw_v_line(x, y, h, 0x92683f, Some(0x15151b), '▐');
        self.draw_v_line(x + 1, y, h, 0x563b2a, Some(0x15151b), '▌');
    }

    pub fn draw_wood_bar_h(&mut self, x: i32, y: i32, w: i32) {
        self.draw_h_line(x, y, w, 0x92683f, Some(0x19191f), '─');
    }

    pub fn draw_box(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        fg: i32,
        bg: i32,
        double: bool,
        title: Option<&str>,
        title_fg: i32,
    ) {
        if w < 2 || h < 2 {
            return;
        }
        let (tl, tr, bl, br, hz, vt) = if double {
            ('╔', '╗', '╚', '╝', '═', '║')
        } else {
            ('┌', '┐', '└', '┘', '─', '│')
        };
        self.fill_rect(x, y, w, h, ' ', THEME.text, Some(bg), 0);
        self.set_cell(x, y, tl, fg, Some(bg), 0);
        self.set_cell(x + w - 1, y, tr, fg, Some(bg), 0);
        self.set_cell(x, y + h - 1, bl, fg, Some(bg), 0);
        self.set_cell(x + w - 1, y + h - 1, br, fg, Some(bg), 0);
        self.draw_h_line(x + 1, y, w - 2, fg, Some(bg), hz);
        self.draw_h_line(x + 1, y + h - 1, w - 2, fg, Some(bg), hz);
        self.draw_v_line(x, y + 1, h - 2, fg, Some(bg), vt);
        self.draw_v_line(x + w - 1, y + 1, h - 2, fg, Some(bg), vt);
        if let Some(t) = title {
            let label = format!(" {} ", truncate_text(t, (w - 4).max(1) as usize));
            self.draw_centered(x + 1, y, w - 2, &label, title_fg, Some(bg), ATTR_BOLD);
        }
    }

    /// Draw a compact overlay button (transparent-safe over pixel dioramas/milk, matching JS `drawButton(..., { overlay: true })`).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_overlay_button(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        label: &str,
        fg: i32,
        bg: i32,
        hover: bool,
        disabled: bool,
        id: impl Into<String>,
        z: i32,
        on_click: Option<HitAction>,
        tooltip: Option<TooltipSource>,
    ) {
        if w < 1 {
            return;
        }
        let use_bg = if self.minimal {
            if disabled { THEME.bg_button_disabled } else if hover { THEME.bg_button_hover } else { THEME.bg_button }
        } else if disabled {
            0x181310
        } else if hover {
            lerp_color(bg, 0xe2ab60, 0.25)
        } else {
            bg
        };
        let use_fg = if disabled {
            if self.minimal { THEME.text_muted } else if self.pixels.is_none() { 0xaca399 } else { 0x7a6e63 }
        } else if hover {
            0xffffff
        } else {
            fg
        };
        if self.pixels.is_some() && !self.minimal {
            let alpha = if hover { 0.65 } else { 0.42 };
            self.draw_plate(x as f64, y as f64, w as usize, use_bg, alpha);
            let t = truncate_text(label, w as usize);
            let scale = 0.86;
            let (cw, ch) = {
                let p = self.pixels.as_ref().unwrap();
                (p.cw, p.ch)
            };
            let px_w = self.pixels.as_mut().unwrap().measure_label(&t, scale, ATTR_SANS);
            let avail_px = (w as usize * cw).saturating_sub(2).max(1);
            let fit_scale = if px_w > avail_px && px_w > 0 {
                (scale * avail_px as f64 / px_w as f64).max(0.65)
            } else {
                scale
            };
            let final_px = if (fit_scale - scale).abs() < 1e-6 {
                px_w
            } else {
                self.pixels.as_mut().unwrap().measure_label(&t, fit_scale, ATTR_SANS)
            };
            if final_px > 0 {
                let left = x as f64 + (w as f64 - final_px as f64 / cw as f64) * 0.5;
                let top = y as f64 + (1.0 - (ch as f64 * fit_scale).round() / ch as f64) * 0.5;
                if !self.draw_pixel_label(&t, left, top, use_fg, 1.0, fit_scale, ATTR_SANS) {
                    let tw = display_width(&t) as f64;
                    self.draw_overlay_text(x as f64 + (w as f64 - tw) / 2.0, y as f64, &t, use_fg, w as usize, 1.0);
                }
            }
        } else if self.pixels.is_some() {
            self.draw_plate(x as f64, y as f64, w as usize, use_bg, if hover { 0.9 } else { 0.72 });
            let t = truncate_text(label, w as usize);
            let tw = display_width(&t) as f64;
            self.draw_overlay_text(x as f64 + (w as f64 - tw) / 2.0, y as f64, &t, use_fg, w as usize, 1.0);
        } else {
            let attr = if self.minimal || hover { ATTR_BOLD } else { 0 };
            self.fill_rect(x, y, w, 1, ' ', use_fg, Some(use_bg), attr);
            self.draw_centered(x, y, w, label, use_fg, Some(use_bg), attr);
        }
        let mut hit = HitRegion::new(id, x, y, w, 1, z);
        if !disabled {
            hit.on_click = on_click;
        }
        hit.tooltip = tooltip;
        self.add_hit(hit);
    }

    pub fn draw_progress_bar(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        frac: f64,
        fill_col: i32,
        empty_col: i32,
    ) {
        if w <= 0 {
            return;
        }
        let filled = (frac.clamp(0.0, 1.0) * w as f64).round() as i32;
        for i in 0..w {
            self.set_cell(
                x + i,
                y,
                ' ',
                THEME.text_bright,
                Some(if i < filled { fill_col } else { empty_col }),
                0,
            );
        }
    }

    pub fn draw_scrollbar(
        &mut self,
        x: i32,
        y: i32,
        h: i32,
        scroll_offset: usize,
        total_items: usize,
        visible_items: usize,
    ) {
        if h <= 0 || total_items <= visible_items {
            return;
        }
        let thumb_h = (((visible_items as f64 / total_items as f64) * h as f64).round() as i32).max(1);
        let max_scroll = (total_items - visible_items).max(1);
        let thumb_top =
            ((scroll_offset.min(max_scroll) as f64 / max_scroll as f64) * (h - thumb_h) as f64)
                .round() as i32;
        // REAL Cookie Clicker scrollbar (`style.css:3177-3191`):
        // `#111` dark track + `#bbb` grey thumb with 2px `#111` border and 1px `#eee` inner highlight.
        if !self.minimal && self.pixels.is_some() {
            let key = format!("ccScroll/{h}/{thumb_top}/{thumb_h}");
            let ch = self.pixels.as_ref().unwrap().ch;
            let t_px0 = (thumb_top as usize) * ch;
            let t_px1 = ((thumb_top + thumb_h) as usize) * ch;
            self.paint_rgba_surface(x, y, 1, h, &key, &BlitOpts::default(), |i, j, ww, _hh| {
                let pad_x = if ww >= 6 { 2 } else { 1 };
                let in_thumb = j >= t_px0 + 2
                    && j + 2 < t_px1
                    && i >= pad_x
                    && i + pad_x < ww;
                if !in_thumb {
                    [17, 17, 17, 255] // #111 track & 2px border
                } else {
                    let is_inner_rim = i == pad_x
                        || i + pad_x + 1 == ww
                        || j == t_px0 + 2
                        || j + 3 == t_px1;
                    if is_inner_rim {
                        [238, 238, 238, 255] // #eee 1px inset highlight
                    } else {
                        [187, 187, 187, 255] // #bbb thumb body
                    }
                }
            });
            return;
        }
        let thumb_fg = if self.minimal { THEME.border } else { 0xd2a46e };
        let track_bg = if self.minimal { None } else { Some(0x0e121a) };
        for i in 0..h {
            let is_thumb = i >= thumb_top && i < thumb_top + thumb_h;
            self.set_cell(
                x,
                y + i,
                if self.minimal { if is_thumb { '█' } else { '░' } } else if is_thumb { '▌' } else { '│' },
                if is_thumb { thumb_fg } else { THEME.text_dim },
                track_bg,
                0,
            );
        }
    }

    /// Seed an ANSI text cell into the pixel buffer when the first sprite pixel lands on it.
    fn seed_cell(&mut self, cell: usize, fallback_bg: Option<i32>, keep_text: bool) -> bool {
        let cp = self.codes[cell];
        let keep = keep_text && fallback_bg.is_none();
        let w = self.width;
        if keep && (cp == 0 || (cell % w != w - 1 && self.codes[cell + 1] == 0)) {
            return false;
        }
        let bg_c = fallback_bg.unwrap_or(self.bg[cell]).max(0) as u32;
        let fg_raw = self.fg[cell].max(0) as u32;
        let attr = self.attr[cell];
        let p = self.pixels.as_mut().unwrap();
        let (cw, ch, size) = (p.cw, p.ch, p.size);
        let start = cell * size;
        p.mask[cell] = 1;
        let plain = !keep || cp == 0 || cp == ' ' as u32;
        if plain && p.single_pass {
            p.pending_bg[cell] = Some(bg_c);
            return true;
        }
        p.pending_bg[cell] = None;
        p.prior_seed[cell] = None;
        p.colors[start..start + size].fill(bg_c);
        if plain {
            return true;
        }
        let fg_c = if (attr & ATTR_DIM) != 0 {
            blend_packed(fg_raw, bg_c, 128)
        } else {
            fg_raw
        };
        let c = char::from_u32(cp).unwrap_or(' ');
        if matches!(c, '▀' | '▄' | '▌' | '▐' | '█' | '░' | '─' | '│' | '═' | '║') {
            for y in 0..ch {
                for x in 0..cw {
                    let hit = match c {
                        '▀' => y < (ch >> 1),
                        '▄' => y >= (ch >> 1),
                        '▌' => x < (cw >> 1),
                        '▐' => x >= (cw >> 1),
                        '█' => true,
                        '░' => (x + (y & 1) * 2) % 4 == 0,
                        '─' => y == (ch >> 1),
                        '│' => x == (cw >> 1),
                        '═' => (y as isize - (ch >> 1) as isize).abs() == 1,
                        '║' => (x as isize - (cw >> 1) as isize).abs() == 1,
                        _ => false,
                    };
                    if hit {
                        p.colors[start + y * cw + x] = fg_c;
                    }
                }
            }
            return true;
        }
        let style = (attr & 1) | ((attr & 4) >> 1);
        let Some(glyph) = p.fonts.glyph(style, cw, ch, c) else {
            p.mask[cell] = 0;
            return false;
        };
        let bmp = &glyph.ink;
        for y in 0..ch.min(bmp.height.saturating_sub(2)) {
            for x in 0..cw.min(bmp.width.saturating_sub(2)) {
                let alpha = bmp.data[((y + 1) * bmp.width + (x + 1)) * 4 + 3] as u32;
                if alpha > 0 {
                    p.colors[start + y * cw + x] = blend_packed(fg_c, bg_c, alpha);
                }
            }
        }
        if (attr & ATTR_UNDERLINE) != 0 && ch >= 2 {
            let u0 = start + (ch - 2) * cw;
            p.colors[u0..u0 + cw].fill(fg_c);
        }
        true
    }

    /// Blit a bitmap directly into the PixelLayer batch queue (in cell coordinates!).
    pub fn blit_pixel_bitmap(
        &mut self,
        cache_key: &str,
        bmp: &RgbaBitmap,
        dx: f64,
        dy: f64,
        opts: &BlitOpts,
    ) {
        if bmp.width == 0 || bmp.height == 0 {
            return;
        }
        self.blit_queued(bmp.width, bmp.height, dx, dy, opts, |p| (p.pack_bitmap(cache_key, bmp, opts), false));
    }

    /// Blit pixels already packed as `0xAARRGGBB` (straight alpha) at an
    /// integer device-pixel position, without caching. For layers that change
    /// every frame; `brightness`, `tint` and `silhouette` are not applied.
    pub fn blit_device_pixels(&mut self, pixels: Arc<Vec<u32>>, width: usize, height: usize, x: i32, y: i32, opts: &BlitOpts) {
        let Some((cw, ch)) = self.pixels.as_ref().map(|p| (p.cw as f64, p.ch as f64)) else {
            return;
        };
        if width == 0 || height == 0 || pixels.len() < width * height {
            return;
        }
        self.blit_queued(width, height, x as f64 / cw, y as f64 / ch, opts, |_| (pixels, true));
    }

    fn blit_queued<F>(&mut self, bw: usize, bh: usize, dx: f64, dy: f64, opts: &BlitOpts, pack: F)
    where
        F: FnOnce(&mut PixelLayer) -> (Arc<Vec<u32>>, bool),
    {
        if opts.alpha_scale <= 0.0 || self.pixels.is_none() {
            return;
        }
        let clip = self.get_clip();
        let (cw, ch) = {
            let p = self.pixels.as_ref().unwrap();
            (p.cw, p.ch)
        };
        // Round half toward +infinity (NOT symmetric `.round()`, which rounds -0.5 -> -1 and +0.5 -> +1,
        // opening a 1px vertical seam between adjacent scrolling tiles straddling x = 0).
        let ox = (dx * cw as f64 + 0.5).floor() as i32;
        let oy = (dy * ch as f64 + 0.5).floor() as i32;
        // Visible device-pixel span of the bitmap after the pixel clip.
        let px_clip = self.clip_px();
        let (mut vx0, mut vy0) = (ox, oy);
        let (mut vx1, mut vy1) = (ox + bw as i32, oy + bh as i32);
        if let Some([a, b, c, d]) = px_clip {
            vx0 = vx0.max(a);
            vy0 = vy0.max(b);
            vx1 = vx1.min(c);
            vy1 = vy1.min(d);
        }
        if vx1 <= vx0 || vy1 <= vy0 {
            return;
        }
        let x0 = clip.x.max(0).max(vx0.div_euclid(cw as i32)) as usize;
        let y0 = clip.y.max(0).max(vy0.div_euclid(ch as i32)) as usize;
        let x1 = ((clip.x + clip.w).min(self.width as i32))
            .min((vx1 + cw as i32 - 1).div_euclid(cw as i32))
            .max(0) as usize;
        let y1 = ((clip.y + clip.h).min(self.height as i32))
            .min((vy1 + ch as i32 - 1).div_euclid(ch as i32))
            .max(0) as usize;
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let (packed, transient) = pack(self.pixels.as_mut().unwrap());
        let order = self.pixels.as_ref().unwrap().queue.len() as u32;

        for y in y0..y1 {
            for x in x0..x1 {
                let cell = y * self.width + x;
                if self.pixels.as_ref().unwrap().mask[cell] != 0 {
                    continue;
                }
                let left = (x * cw) as i32 - ox;
                let top = (y * ch) as i32 - oy;
                let v0 = (-top).max(vy0 - (y * ch) as i32).max(0) as usize;
                let v1 = (ch as i32).min(bh as i32 - top).min(vy1 - (y * ch) as i32).max(0) as usize;
                let u0 = (-left).max(vx0 - (x * cw) as i32).max(0) as usize;
                let u1 = (cw as i32).min(bw as i32 - left).min(vx1 - (x * cw) as i32).max(0) as usize;
                let mut visible = false;
                'scan: for v in v0..v1 {
                    let row = (v as i32 + top) as usize * bw;
                    for u in u0..u1 {
                        let sx = (u as i32 + left) as usize;
                        let px = packed[row + if opts.flip_x { bw - 1 - sx } else { sx }];
                        if ((px >> 24) as f64) * opts.alpha_scale >= MIN_PIXEL_ALPHA {
                            visible = true;
                            break 'scan;
                        }
                    }
                }
                if visible && self.seed_cell(cell, opts.fallback_bg, opts.keep_text) {
                    self.pixels.as_mut().unwrap().first[cell] = order;
                }
            }
        }

        self.pixels.as_mut().unwrap().queue.push(QueuedBlit {
            pixels: packed,
            transient,
            width: bw,
            height: bh,
            x: ox,
            y: oy,
            cols: x0..x1,
            rows: y0..y1,
            clip: px_clip,
            opacity: opts.alpha_scale,
            flip: opts.flip_x,
            additive: opts.additive,
        });
    }

    /// Blit at an integer device-pixel position.
    pub fn blit_device(&mut self, cache_key: &str, bmp: &RgbaBitmap, x: i32, y: i32, opts: &BlitOpts) {
        let Some((cw, ch)) = self.pixels.as_ref().map(|p| (p.cw as f64, p.ch as f64)) else {
            return;
        };
        self.blit_pixel_bitmap(cache_key, bmp, x as f64 / cw, y as f64 / ch, opts);
    }

    /// Look up or build a bitmap in the frame-persistent surface cache.
    pub fn cached_surface<F>(&mut self, key: &str, build: F) -> Option<Arc<RgbaBitmap>>
    where
        F: FnOnce() -> Option<RgbaBitmap>,
    {
        if let Some(b) = self.surface_cache.get(key) {
            return Some(Arc::clone(b));
        }
        let bmp = Arc::new(build()?);
        self.surface_cache.insert(key, &bmp, bmp.data.len());
        Some(bmp)
    }

    /// Look up or rasterize a text bitmap.
    pub(crate) fn cached_text<F>(&mut self, key: &str, build: F) -> Option<Arc<crate::tui::text::TextBitmap>>
    where
        F: FnOnce() -> Option<crate::tui::text::TextBitmap>,
    {
        if let Some(b) = self.text_cache.get(key) {
            return Some(Arc::clone(b));
        }
        let tb = Arc::new(build()?);
        self.text_cache.insert(key, &tb, tb.bmp.data.len() + key.len());
        Some(tb)
    }

    pub fn min_sprite_opacity(&self) -> f64 {
        if self.pixels.is_some() { MIN_PIXEL_ALPHA / 255.0 } else { MIN_BLOCK_ALPHA }
    }

    pub fn blit_sprite(&mut self, sp: &Sprite, dx: f64, dy: f64, opts: &BlitOpts) {
        if let Some(p) = &mut self.pixels {
            let bmp = p.get_or_raster(sp);
            self.blit_pixel_bitmap(&sp.cache_key, &bmp, dx, dy, opts);
            return;
        }
        // TrueColor half-block fallback (translation-invariant half-up rounding)
        let dest_x = (dx + 0.5).floor() as i32;
        let half_y = (dy * 2.0 + 0.5).floor() as i32;
        let dest_y = half_y.div_euclid(2);
        let inset = half_y.rem_euclid(2) as usize;
        let bmp = &sp.half_block;
        let (w, h) = (bmp.width, bmp.height);
        let rows = (h + inset).div_ceil(2);
        let xform = |r: u8, g: u8, b: u8| -> (f64, f64, f64) {
            if let Some(sil) = opts.silhouette {
                return (
                    ((sil >> 16) & 0xff) as f64,
                    ((sil >> 8) & 0xff) as f64,
                    (sil & 0xff) as f64,
                );
            }
            let mut rr = r as f64 * opts.brightness;
            let mut gg = g as f64 * opts.brightness;
            let mut bb = b as f64 * opts.brightness;
            if let Some(t) = opts.tint {
                let s = t[3];
                rr = rr * (1.0 - s) + t[0] * s;
                gg = gg * (1.0 - s) + t[1] * s;
                bb = bb * (1.0 - s) + t[2] * s;
            }
            (rr.clamp(0.0, 255.0), gg.clamp(0.0, 255.0), bb.clamp(0.0, 255.0))
        };
        let blend_over = |r: f64, g: f64, b: f64, a01: f64, bg_p: i32| -> i32 {
            if a01 >= 0.995 {
                return rgb(r as u8, g as u8, b as u8);
            }
            let bg_r = ((bg_p >> 16) & 0xff) as f64;
            let bg_g = ((bg_p >> 8) & 0xff) as f64;
            let bg_b = (bg_p & 0xff) as f64;
            let inv = 1.0 - a01;
            rgb(
                (r * a01 + bg_r * inv).round() as u8,
                (g * a01 + bg_g * inv).round() as u8,
                (b * a01 + bg_b * inv).round() as u8,
            )
        };
        for row in 0..rows {
            let sy = dest_y + row as i32;
            let py_top = (row * 2).checked_sub(inset);
            let py_bot = row * 2 + 1 - inset;
            for col in 0..w {
                let sx = dest_x + col as i32;
                let src_col = if opts.flip_x { w - 1 - col } else { col };
                let (a_top, idx_top) = if let Some(py) = py_top {
                    let it = (py * w + src_col) * 4;
                    ((bmp.data[it + 3] as f64 / 255.0) * opts.alpha_scale, it)
                } else {
                    (0.0, 0)
                };
                let (a_bot, idx_bot) = if py_bot < h {
                    let ib = (py_bot * w + src_col) * 4;
                    ((bmp.data[ib + 3] as f64 / 255.0) * opts.alpha_scale, ib)
                } else {
                    (0.0, 0)
                };
                if a_top < MIN_BLOCK_ALPHA && a_bot < MIN_BLOCK_ALPHA {
                    continue;
                }
                let cur_bg = opts.fallback_bg.unwrap_or_else(|| self.get_bg(sx, sy));
                let (base_top, base_bot) = if sx >= 0
                    && sy >= 0
                    && sx < self.width as i32
                    && sy < self.height as i32
                {
                    let idx = sy as usize * self.width + sx as usize;
                    let ch = if opts.fallback_bg.is_none() {
                        char::from_u32(self.codes[idx]).unwrap_or(' ')
                    } else {
                        ' '
                    };
                    if opts.fallback_bg.is_none() && opts.keep_text {
                        if self.codes[idx] == 0
                            || ((sx as usize + 1) < self.width && self.codes[idx + 1] == 0)
                        {
                            continue;
                        }
                        if !matches!(ch, ' ' | '▀' | '▄' | '█') && a_top + a_bot < 0.85 {
                            continue;
                        }
                    }
                    (
                        if ch == '▀' || ch == '█' { self.fg[idx] } else { cur_bg },
                        if ch == '▄' || ch == '█' { self.fg[idx] } else { cur_bg },
                    )
                } else {
                    (cur_bg, cur_bg)
                };
                let c_top = if a_top >= MIN_BLOCK_ALPHA {
                    let (r, g, b) = xform(bmp.data[idx_top], bmp.data[idx_top + 1], bmp.data[idx_top + 2]);
                    blend_over(r, g, b, a_top, base_top)
                } else {
                    base_top
                };
                let c_bot = if a_bot >= MIN_BLOCK_ALPHA {
                    let (r, g, b) = xform(bmp.data[idx_bot], bmp.data[idx_bot + 1], bmp.data[idx_bot + 2]);
                    blend_over(r, g, b, a_bot, base_bot)
                } else {
                    base_bot
                };
                self.set_cell(sx, sy, '▀', c_top, Some(c_bot), 0);
            }
        }
    }

    pub fn draw_plate(&mut self, x: f64, y: f64, w: usize, color: i32, alpha_scale: f64) {
        if w == 0 {
            return;
        }
        if let Some(ref mut p) = self.pixels {
            let (cw, ch) = (p.cw, p.ch);
            let bmp = p
                .plates
                .entry(w)
                .or_insert_with(|| {
                    let width = w * cw;
                    let height = ch;
                    let mut data = vec![0u8; width * height * 4];
                    let radius = (width as f64 * 0.5).min(height as f64 * 0.25);
                    for v in 0..height {
                        for u in 0..width {
                            let dx = (radius - u.min(width - 1 - u) as f64).max(0.0);
                            let dy = (radius - v.min(height - 1 - v) as f64).max(0.0);
                            let a = ((radius + 0.5 - dx.hypot(dy)) * 255.0).clamp(0.0, 255.0) as u8;
                            data[(v * width + u) * 4 + 3] = a;
                        }
                    }
                    Arc::new(RgbaBitmap { width, height, data })
                })
                .clone();
            let opts = BlitOpts {
                silhouette: Some(color),
                alpha_scale,
                ..Default::default()
            };
            self.blit_pixel_bitmap(&format!("plate:{w}:{cw}x{ch}"), &bmp, x, y, &opts);
        } else {
            self.fill_rect(
                x.round() as i32,
                y.round() as i32,
                w as i32,
                1,
                ' ',
                THEME.text,
                Some(color),
                0,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_pixel_label(
        &mut self,
        text: &str,
        x: f64,
        y: f64,
        fg: i32,
        alpha_scale: f64,
        scale: f64,
        attr: u8,
    ) -> bool {
        self.draw_pixel_label_styled(text, x, y, fg, Some(0x000000), alpha_scale, scale, attr, 0)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_pixel_label_styled(
        &mut self,
        text: &str,
        x: f64,
        y: f64,
        fg: i32,
        shadow_fg: Option<i32>,
        alpha_scale: f64,
        scale: f64,
        attr: u8,
        track_px: i32,
    ) -> bool {
        let Some(ref mut p) = self.pixels else {
            return false;
        };
        let (cw, ch) = (p.cw, p.ch);
        let style = if (attr & ATTR_SERIF) != 0 {
            4
        } else if (attr & ATTR_SANS) != 0 {
            5
        } else if (attr & ATTR_SANS_REG) != 0 {
            6
        } else {
            (attr & 1) | ((attr & 4) >> 1)
        };
        let cw_s = (cw as f64 * scale).round().max(1.0) as usize;
        let ch_s = (ch as f64 * scale).round().max(1.0) as usize;
        let proportional = style >= 4;
        let space_w = p.fonts.space_advance(style, cw_s, ch_s);

        let mut glyphs = Vec::with_capacity(text.len());
        let mut cursor = 0i32;
        for c in text.chars() {
            if c == ' ' {
                cursor += space_w;
                continue;
            }
            let Some((used_style, g)) = p.fonts.glyph_with_fallback(style, cw_s, ch_s, c) else {
                return false;
            };
            let is_prop = proportional && used_style >= 4;
            let offset = cursor - if is_prop { g.off_x } else { 0 };
            let step = if is_prop { g.adv.max(1) } else { cw_s as i32 };
            cursor += (step + track_px).max(1);
            glyphs.push((used_style, c, offset, g));
        }

        let left = (x - 1.0 / cw as f64).floor() as i32;
        let top = (y - 1.0 / ch as f64).floor() as i32;
        let clip_w = ((x + (cursor + 4) as f64 / cw as f64).ceil() as i32 - left).max(1);
        let clip_h = ((y + (ch_s + 2) as f64 / ch as f64).ceil() as i32 - top).max(1);
        self.push_clip(left, top, clip_w, clip_h);
        if let Some(sh_col) = shadow_fg {
            if alpha_scale < 0.99 {
                // True CSS `opacity` compositing group: flatten `ink` OVER `shadow` first,
                // then composite the flattened layer once at `alpha_scale` so semi-transparent
                // ink never lets the shadow bleed through its interior (crucial for `.owned`:
                // `color: #000; text-shadow: 0px 0px 8px #fff; opacity: 0.2;`).
                let (ir, ig, ib) = (
                    ((fg >> 16) & 0xff) as f64,
                    ((fg >> 8) & 0xff) as f64,
                    (fg & 0xff) as f64,
                );
                let (sr, sg, sb) = (
                    ((sh_col >> 16) & 0xff) as f64,
                    ((sh_col >> 8) & 0xff) as f64,
                    (sh_col & 0xff) as f64,
                );
                let sh_strength = if sh_col == 0xffffff && fg == 0x000000 { 0.45 } else { 1.0 };
                let flat_opts = BlitOpts {
                    alpha_scale,
                    ..Default::default()
                };
                for &(used_style, c, offset, ref g) in &glyphs {
                    let key = format!(
                        "gf:{used_style}:{cw_s}x{ch_s}:{}:{fg:06x}:{sh_col:06x}",
                        c as u32
                    );
                    let bmp = if let Some(cached) = self.surface_cache.get(&key) {
                        Arc::clone(cached)
                    } else {
                        let w = g.ink.width;
                        let h = g.ink.height;
                        let mut data = vec![0u8; w * h * 4];
                        for px in 0..(w * h) {
                            let ia = g.ink.data[px * 4 + 3] as f64 / 255.0;
                            let sa = (g.shadow.data[px * 4 + 3] as f64 / 255.0) * sh_strength;
                            let out_a = ia + sa * (1.0 - ia);
                            if out_a > 0.001 {
                                let pr = ir * ia + sr * sa * (1.0 - ia);
                                let pg = ig * ia + sg * sa * (1.0 - ia);
                                let pb = ib * ia + sb * sa * (1.0 - ia);
                                data[px * 4] = (pr / out_a).round().clamp(0.0, 255.0) as u8;
                                data[px * 4 + 1] = (pg / out_a).round().clamp(0.0, 255.0) as u8;
                                data[px * 4 + 2] = (pb / out_a).round().clamp(0.0, 255.0) as u8;
                                data[px * 4 + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
                            }
                        }
                        let b = Arc::new(RgbaBitmap { width: w, height: h, data });
                        self.surface_cache.insert(&key, &b, w * h * 4);
                        b
                    };
                    self.blit_pixel_bitmap(
                        &key,
                        &bmp,
                        x + (offset - 1) as f64 / cw as f64,
                        y - 1.0 / ch as f64,
                        &flat_opts,
                    );
                }
                self.pop_clip();
                return true;
            }
            let opts = BlitOpts {
                silhouette: Some(sh_col),
                alpha_scale,
                ..Default::default()
            };
            for &(used_style, c, offset, ref g) in &glyphs {
                let key = format!("g:{used_style}:{cw_s}x{ch_s}:{}:false", c as u32);
                self.blit_pixel_bitmap(
                    &key,
                    &g.shadow,
                    x + (offset - 1) as f64 / cw as f64,
                    y - 1.0 / ch as f64,
                    &opts,
                );
            }
        }
        let ink_opts = BlitOpts {
            silhouette: Some(fg),
            alpha_scale,
            ..Default::default()
        };
        for &(used_style, c, offset, ref g) in &glyphs {
            let key = format!("g:{used_style}:{cw_s}x{ch_s}:{}:true", c as u32);
            self.blit_pixel_bitmap(
                &key,
                &g.ink,
                x + (offset - 1) as f64 / cw as f64,
                y - 1.0 / ch as f64,
                &ink_opts,
            );
        }
        self.pop_clip();
        true
    }

    pub fn draw_overlay_text(
        &mut self,
        x: f64,
        y: f64,
        text: &str,
        fg: i32,
        max_w: usize,
        alpha_scale: f64,
    ) {
        if alpha_scale <= 0.0 || max_w == 0 {
            return;
        }
        let s = truncate_text(text, max_w);
        if self.pixels.is_some()
            && self.draw_pixel_label(&s, x, y, fg, alpha_scale, 1.0, ATTR_BOLD)
        {
            return;
        }
        let rx = x.round() as i32;
        let ry = y.round() as i32;
        let mut col = rx;
        for ch in s.chars() {
            let cw = if is_wide_codepoint(ch as u32) { 2 } else { 1 };
            // In cell mode a space must replace any earlier glyph (a crumb,
            // half block or digit), while preserving the background color.
            if ch != ' ' || self.pixels.is_none() {
                let bg = self.get_bg(col, ry);
                let col_fg = if alpha_scale < 0.99 {
                    lerp_color(bg, fg, alpha_scale)
                } else {
                    fg
                };
                self.set_cell(col, ry, ch, col_fg, Some(bg), ATTR_BOLD);
            }
            col += cw;
        }
    }

    /// Cache the painted surface by style, geometry and cell size.
    pub fn paint_surface<F>(&mut self, x: i32, y: i32, w: i32, h: i32, key: &str, paint: F)
    where
        F: Fn(usize, usize, usize, usize) -> i32,
    {
        if w < 1 || h < 1 || self.pixels.is_none() {
            return;
        }
        let (cw, ch) = {
            let p = self.pixels.as_ref().unwrap();
            (p.cw, p.ch)
        };
        let full_key = format!("surf:{key}/{w}x{h}@{cw}x{ch}");
        let bmp = if let Some(b) = self.surface_cache.get(&full_key) {
            Arc::clone(b)
        } else {
            let pw = w as usize * cw;
            let ph = h as usize * ch;
            let mut data = vec![0u8; pw * ph * 4];
            let mut idx = 0;
            for j in 0..ph {
                for i in 0..pw {
                    let color = paint(i, j, pw, ph);
                    data[idx] = ((color >> 16) & 0xff) as u8;
                    data[idx + 1] = ((color >> 8) & 0xff) as u8;
                    data[idx + 2] = (color & 0xff) as u8;
                    data[idx + 3] = 255;
                    idx += 4;
                }
            }
            let arc = Arc::new(RgbaBitmap {
                width: pw,
                height: ph,
                data,
            });
            self.surface_cache.insert(&full_key, &arc, arc.data.len());
            arc
        };
        let opts = BlitOpts {
            keep_text: false,
            ..Default::default()
        };
        self.blit_pixel_bitmap(&full_key, &bmp, x as f64, y as f64, &opts);
    }

    /// Cache an RGBA surface (with full alpha channel) by style, geometry, and cell size.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_rgba_surface<F>(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        key: &str,
        opts: &BlitOpts,
        paint: F,
    ) where
        F: Fn(usize, usize, usize, usize) -> [u8; 4],
    {
        if w < 1 || h < 1 || self.pixels.is_none() {
            return;
        }
        let (cw, ch) = {
            let p = self.pixels.as_ref().unwrap();
            (p.cw, p.ch)
        };
        let full_key = format!("rgba:{key}/{w}x{h}@{cw}x{ch}");
        let bmp = if let Some(b) = self.surface_cache.get(&full_key) {
            Arc::clone(b)
        } else {
            let pw = w as usize * cw;
            let ph = h as usize * ch;
            let mut data = vec![0u8; pw * ph * 4];
            let mut idx = 0;
            for j in 0..ph {
                for i in 0..pw {
                    let px = paint(i, j, pw, ph);
                    data[idx] = px[0];
                    data[idx + 1] = px[1];
                    data[idx + 2] = px[2];
                    data[idx + 3] = px[3];
                    idx += 4;
                }
            }
            let arc = Arc::new(RgbaBitmap {
                width: pw,
                height: ph,
                data,
            });
            self.surface_cache.insert(&full_key, &arc, arc.data.len());
            arc
        };
        self.blit_pixel_bitmap(&full_key, &bmp, x as f64, y as f64, opts);
    }

    /// Tile an authentic Cookie Clicker texture (e.g. `darkNoise.jpg`, `BGgarden.jpg`, `starbg.jpg`)
    /// with optional pixel scroll offset, optional darkening (`0.0..=1.0`), and optional stretched
    /// shaded border overlay (`shadedBorders.png` / `shadedBordersSoft.png`).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_tiled_bg(
        &mut self,
        sprites: &mut SpriteAtlas,
        tex_name: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        ox: i32,
        oy: i32,
        darken: f64,
        shaded_border: Option<&str>,
    ) {
        if w < 1 || h < 1 || self.pixels.is_none() || self.minimal {
            return;
        }
        let Some(img) = sprites.load_image(tex_name) else {
            return;
        };
        let shade = shaded_border.and_then(|s| sprites.load_image(s));
        let (cw, ch) = {
            let p = self.pixels.as_ref().unwrap();
            (p.cw, p.ch)
        };
        let pw = w as usize * cw;
        let ph = h as usize * ch;
        let (iw, ih) = (img.width.max(1), img.height.max(1));
        let tox = ox.rem_euclid(iw as i32) as usize;
        let toy = oy.rem_euclid(ih as i32) as usize;
        let dark_i = (darken.clamp(0.0, 1.0) * 100.0).round() as i32;
        let sh_tag = shaded_border.unwrap_or("");
        let full_key = format!("tile:{tex_name}:{tox},{toy}:d{dark_i}:{sh_tag}/{pw}x{ph}");
        let bmp = if let Some(b) = self.surface_cache.get(&full_key) {
            Arc::clone(b)
        } else {
            let keep = (1.0 - darken.clamp(0.0, 1.0)) as f32;
            let mut data = vec![0u8; pw * ph * 4];
            let src = &img.data;
            for j in 0..ph {
                let sy = (j + toy) % ih;
                let srow = sy * iw;
                let drow = j * pw;
                for i in 0..pw {
                    let sx = (i + tox) % iw;
                    let si = (srow + sx) * 4;
                    let di = (drow + i) * 4;
                    let mut r = src[si] as f32 * keep;
                    let mut g = src[si + 1] as f32 * keep;
                    let mut b = src[si + 2] as f32 * keep;
                    if let Some(ref sh) = shade {
                        let bx = ((i * sh.width) / pw.max(1)).min(sh.width - 1);
                        let by = ((j * sh.height) / ph.max(1)).min(sh.height - 1);
                        let bi = (by * sh.width + bx) * 4;
                        let ba = sh.data[bi + 3] as f32 / 255.0;
                        let inv = 1.0 - ba;
                        r = sh.data[bi] as f32 * ba + r * inv;
                        g = sh.data[bi + 1] as f32 * ba + g * inv;
                        b = sh.data[bi + 2] as f32 * ba + b * inv;
                    }
                    data[di] = r.clamp(0.0, 255.0) as u8;
                    data[di + 1] = g.clamp(0.0, 255.0) as u8;
                    data[di + 2] = b.clamp(0.0, 255.0) as u8;
                    data[di + 3] = 255;
                }
            }
            let arc = Arc::new(RgbaBitmap { width: pw, height: ph, data });
            self.surface_cache.insert(&full_key, &arc, arc.data.len());
            arc
        };
        self.blit_pixel_bitmap(
            &full_key,
            &bmp,
            x as f64,
            y as f64,
            &BlitOpts {
                keep_text: false,
                ..Default::default()
            },
        );
    }

    /// Tile an alpha-transparent texture (e.g., `cookieShower1/2/3.png`, `snow2.jpg`, `heartStorm.png`)
    /// directly in-place over the pixel buffer with zero per-frame bitmap allocation and zero cache thrashing.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_tiled_overlay(
        &mut self,
        sprites: &mut SpriteAtlas,
        tex_name: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        ox: i32,
        oy: i32,
        opts: &BlitOpts,
    ) {
        if w < 1 || h < 1 || opts.alpha_scale <= 0.0 || self.pixels.is_none() || self.minimal {
            return;
        }
        let Some(img) = sprites.load_image(tex_name) else {
            return;
        };
        let clip = self.get_clip();
        let x0 = x.max(clip.x).max(0) as usize;
        let y0 = y.max(clip.y).max(0) as usize;
        let x1 = (x + w).min(clip.x + clip.w).min(self.width as i32).max(0) as usize;
        let y1 = (y + h).min(clip.y + clip.h).min(self.height as i32).max(0) as usize;
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        // Flush any queued background blits first, then composite directly in-place.
        self.pixels.as_mut().unwrap().flush();
        let cols_total = self.width;
        for cy in y0..y1 {
            for cx in x0..x1 {
                let cell = cy * cols_total + cx;
                if self.pixels.as_ref().unwrap().mask[cell] == 0 {
                    let _ = self.seed_cell(cell, opts.fallback_bg, opts.keep_text);
                }
            }
        }
        let p = self.pixels.as_mut().unwrap();
        let (cw, ch, size) = (p.cw, p.ch, p.size);
        let (iw, ih) = (img.width.max(1), img.height.max(1));
        let tox = ox.rem_euclid(iw as i32) as usize;
        let toy = oy.rem_euclid(ih as i32) as usize;
        let base_x = x.max(0) as usize;
        let base_y = y.max(0) as usize;
        let src = &img.data;
        let bright = opts.brightness.clamp(0.0, 4.0);
        let scale_a = opts.alpha_scale.clamp(0.0, 1.0);
        let additive = opts.additive;
        let a_lut: [u32; 256] = std::array::from_fn(|i| {
            let op = i as f64 * scale_a;
            if op < 4.0 {
                0
            } else {
                (op * (256.0 / 255.0)).round().min(256.0) as u32
            }
        });
        let b_lut: [u32; 256] = std::array::from_fn(|i| {
            (i as f64 * bright).round().clamp(0.0, 255.0) as u32
        });

        for cy in y0..y1 {
            let py_base = (cy - base_y) * ch;
            for cx in x0..x1 {
                let cell = cy * cols_total + cx;
                if p.mask[cell] == 0 {
                    continue;
                }
                let px_base = (cx - base_x) * cw;
                let cell_off = cell * size;
                for v in 0..ch {
                    let sy = (py_base + v + ih - toy) % ih;
                    let srow = sy * iw;
                    let drow = cell_off + v * cw;
                    for u in 0..cw {
                        let sx = (px_base + u + iw - tox) % iw;
                        let si = (srow + sx) * 4;
                        let a = a_lut[src[si + 3] as usize];
                        if a == 0 {
                            continue;
                        }
                        let sr = b_lut[src[si] as usize];
                        let sg = b_lut[src[si + 1] as usize];
                        let sb = b_lut[src[si + 2] as usize];
                        let bg = p.colors[drow + u];
                        p.colors[drow + u] = if additive {
                            let r = (((bg >> 16) & 0xff) + ((sr * a) >> 8)).min(255);
                            let g = (((bg >> 8) & 0xff) + ((sg * a) >> 8)).min(255);
                            let b = ((bg & 0xff) + ((sb * a) >> 8)).min(255);
                            (r << 16) | (g << 8) | b
                        } else {
                            let inv = 256 - a;
                            let fg = (sr << 16) | (sg << 8) | sb;
                            let rb = ((fg & 0xff00ff) * a + (bg & 0xff00ff) * inv) >> 8;
                            let g = ((fg & 0xff00) * a + (bg & 0xff00) * inv) >> 8;
                            (rb & 0xff00ff) | (g & 0xff00)
                        };
                    }
                }
            }
        }
    }

    /// Render the REAL Cookie Clicker vertical wooden separator (`panelVertical.png` +
    /// `panelGradientTop.png` + `panelGradientBottom.png`, exact `style.css:1394-1404`).
    pub fn draw_real_wood_beam_v(&mut self, sprites: &mut SpriteAtlas, x: i32, y: i32, w: i32, h: i32) {
        if w < 1 || h < 1 {
            return;
        }
        if self.minimal {
            self.draw_v_line(x, y, h, THEME.border, Some(THEME.bg_deep), '│');
            return;
        }
        if self.pixels.is_none() {
            if w >= 2 {
                self.draw_wood_beam_v(x, y, h);
            } else {
                self.draw_v_line(x, y, h, THEME.border_wood, Some(THEME.bg_deep), '║');
            }
            return;
        }
        let Some(beam) = sprites.load_image("panelVertical.png") else {
            self.draw_wood_beam_v(x, y, h);
            return;
        };
        let top_g = sprites.load_image("panelGradientTop.png");
        let bot_g = sprites.load_image("panelGradientBottom.png");
        let (cw, ch) = {
            let p = self.pixels.as_ref().unwrap();
            (p.cw, p.ch)
        };
        let pw = w as usize * cw;
        let ph = h as usize * ch;
        let full_key = format!("realBeamV/{pw}x{ph}");
        let bmp = if let Some(b) = self.surface_cache.get(&full_key) {
            Arc::clone(b)
        } else {
            let mut data = vec![0u8; pw * ph * 4];
            for j in 0..ph {
                let sy = j % beam.height.max(1);
                for i in 0..pw {
                    let sx = (i * beam.width) / pw.max(1);
                    let si = (sy * beam.width + sx.min(beam.width - 1)) * 4;
                    let mut r = beam.data[si] as f32;
                    let mut g = beam.data[si + 1] as f32;
                    let mut b = beam.data[si + 2] as f32;
                    if let Some(ref tg) = top_g {
                        if j < tg.height {
                            let tx = (i * tg.width) / pw.max(1);
                            let ti = (j * tg.width + tx.min(tg.width - 1)) * 4;
                            let a = tg.data[ti + 3] as f32 / 255.0;
                            r = tg.data[ti] as f32 * a + r * (1.0 - a);
                            g = tg.data[ti + 1] as f32 * a + g * (1.0 - a);
                            b = tg.data[ti + 2] as f32 * a + b * (1.0 - a);
                        }
                    }
                    if let Some(ref bg) = bot_g {
                        if ph >= bg.height && j >= ph - bg.height {
                            let bj = j - (ph - bg.height);
                            let bx = (i * bg.width) / pw.max(1);
                            let bi = (bj * bg.width + bx.min(bg.width - 1)) * 4;
                            let a = bg.data[bi + 3] as f32 / 255.0;
                            r = bg.data[bi] as f32 * a + r * (1.0 - a);
                            g = bg.data[bi + 1] as f32 * a + g * (1.0 - a);
                            b = bg.data[bi + 2] as f32 * a + b * (1.0 - a);
                        }
                    }
                    let di = (j * pw + i) * 4;
                    data[di] = r.clamp(0.0, 255.0) as u8;
                    data[di + 1] = g.clamp(0.0, 255.0) as u8;
                    data[di + 2] = b.clamp(0.0, 255.0) as u8;
                    data[di + 3] = 255;
                }
            }
            let arc = Arc::new(RgbaBitmap { width: pw, height: ph, data });
            self.surface_cache.insert(&full_key, &arc, arc.data.len());
            arc
        };
        self.blit_pixel_bitmap(
            &full_key,
            &bmp,
            x as f64,
            y as f64,
            &BlitOpts { keep_text: false, ..Default::default() },
        );
    }

    /// Render the REAL Cookie Clicker horizontal wooden separator (`panelHorizontal.png` +
    /// `panelGradientLeft.png` + `panelGradientRight.png`, exact `style.css:1413-1422`).
    pub fn draw_real_wood_bar_h(&mut self, sprites: &mut SpriteAtlas, x: i32, y: i32, w: i32) {
        if w < 1 {
            return;
        }
        if self.minimal {
            self.draw_h_line(x, y, w, THEME.border, Some(THEME.bg_panel), '─');
            return;
        }
        if self.pixels.is_none() {
            self.draw_wood_bar_h(x, y, w);
            return;
        }
        let Some(bar) = sprites.load_image("panelHorizontal.png") else {
            self.draw_wood_bar_h(x, y, w);
            return;
        };
        let left_g = sprites.load_image("panelGradientLeft.png");
        let right_g = sprites.load_image("panelGradientRight.png");
        let (cw, ch) = {
            let p = self.pixels.as_ref().unwrap();
            (p.cw, p.ch)
        };
        let pw = w as usize * cw;
        let ph = ch;
        let full_key = format!("realBarH/{pw}x{ph}");
        let bmp = if let Some(b) = self.surface_cache.get(&full_key) {
            Arc::clone(b)
        } else {
            let mut data = vec![0u8; pw * ph * 4];
            for j in 0..ph {
                let sy = (j * bar.height) / ph.max(1);
                for i in 0..pw {
                    let sx = i % bar.width.max(1);
                    let si = (sy.min(bar.height - 1) * bar.width + sx) * 4;
                    let mut r = bar.data[si] as f32;
                    let mut g = bar.data[si + 1] as f32;
                    let mut b = bar.data[si + 2] as f32;
                    if let Some(ref lg) = left_g {
                        if i < lg.width {
                            let ly = (j * lg.height) / ph.max(1);
                            let li = (ly.min(lg.height - 1) * lg.width + i) * 4;
                            let a = lg.data[li + 3] as f32 / 255.0;
                            r = lg.data[li] as f32 * a + r * (1.0 - a);
                            g = lg.data[li + 1] as f32 * a + g * (1.0 - a);
                            b = lg.data[li + 2] as f32 * a + b * (1.0 - a);
                        }
                    }
                    if let Some(ref rg) = right_g {
                        if pw >= rg.width && i >= pw - rg.width {
                            let ri_x = i - (pw - rg.width);
                            let ry = (j * rg.height) / ph.max(1);
                            let ri = (ry.min(rg.height - 1) * rg.width + ri_x) * 4;
                            let a = rg.data[ri + 3] as f32 / 255.0;
                            r = rg.data[ri] as f32 * a + r * (1.0 - a);
                            g = rg.data[ri + 1] as f32 * a + g * (1.0 - a);
                            b = rg.data[ri + 2] as f32 * a + b * (1.0 - a);
                        }
                    }
                    let di = (j * pw + i) * 4;
                    data[di] = r.clamp(0.0, 255.0) as u8;
                    data[di + 1] = g.clamp(0.0, 255.0) as u8;
                    data[di + 2] = b.clamp(0.0, 255.0) as u8;
                    data[di + 3] = 255;
                }
            }
            let arc = Arc::new(RgbaBitmap { width: pw, height: ph, data });
            self.surface_cache.insert(&full_key, &arc, arc.data.len());
            arc
        };
        self.blit_pixel_bitmap(
            &full_key,
            &bmp,
            x as f64,
            y as f64,
            &BlitOpts { keep_text: false, ..Default::default() },
        );
    }

    /// Render Cookie Clicker's EXACT `.framed` container (`style.css:753-858`):
    /// tiled `darkNoise.jpg` + stretched `shadedBordersSoft.png` + 9-slice `frameBorder.png` (3px border).
    pub fn draw_framed_box(&mut self, sprites: &mut SpriteAtlas, x: i32, y: i32, w: i32, h: i32) {
        if w < 2 || h < 2 {
            return;
        }
        if self.minimal || self.pixels.is_none() {
            self.draw_box(
                x,
                y,
                w,
                h,
                if self.minimal { THEME.border } else { 0xc89a5b },
                if self.minimal { THEME.bg_panel } else { 0x100d0b },
                !self.minimal,
                None,
                THEME.gold,
            );
            return;
        }
        let noise = sprites.load_image("darkNoise.jpg");
        let shade = sprites.load_image("shadedBordersSoft.png");
        let border = sprites.load_image("frameBorder.png");
        let (cw, ch) = {
            let p = self.pixels.as_ref().unwrap();
            (p.cw, p.ch)
        };
        let pw = w as usize * cw;
        let ph = h as usize * ch;
        let full_key = format!("framedBox/{pw}x{ph}");
        let bmp = if let Some(b) = self.surface_cache.get(&full_key) {
            Arc::clone(b)
        } else {
            let mut data = vec![0u8; pw * ph * 4];
            for j in 0..ph {
                for i in 0..pw {
                    // 1. Base: darkNoise.jpg tiled
                    let (mut r, mut g, mut b) = if let Some(ref n) = noise {
                        let ni = ((j % n.height) * n.width + (i % n.width)) * 4;
                        (n.data[ni] as f32, n.data[ni + 1] as f32, n.data[ni + 2] as f32)
                    } else {
                        (18.0, 14.0, 12.0)
                    };
                    // 2. shadedBordersSoft.png stretched over interior
                    if let Some(ref sh) = shade {
                        let sx = (i * sh.width) / pw.max(1);
                        let sy = (j * sh.height) / ph.max(1);
                        let si = (sy.min(sh.height - 1) * sh.width + sx.min(sh.width - 1)) * 4;
                        let a = sh.data[si + 3] as f32 / 255.0;
                        r = sh.data[si] as f32 * a + r * (1.0 - a);
                        g = sh.data[si + 1] as f32 * a + g * (1.0 - a);
                        b = sh.data[si + 2] as f32 * a + b * (1.0 - a);
                    }
                    // 3. Outer 1px drop shadow + 9-slice frameBorder.png (9x9, 3px corners & edges)
                    let mut out_a = 255u8;
                    if let Some(ref fb) = border {
                        let bw = fb.width;
                        let bh = fb.height;
                        let slice = 3usize;
                        let on_edge = i < slice || i + slice >= pw || j < slice || j + slice >= ph;
                        if on_edge && bw >= 9 && bh >= 9 {
                            let fx = if i < slice {
                                i
                            } else if i + slice >= pw {
                                bw - (pw - i)
                            } else {
                                slice + ((i - slice) % (bw - slice * 2).max(1))
                            };
                            let fy = if j < slice {
                                j
                            } else if j + slice >= ph {
                                bh - (ph - j)
                            } else {
                                slice + ((j - slice) % (bh - slice * 2).max(1))
                            };
                            let fi = (fy.min(bh - 1) * bw + fx.min(bw - 1)) * 4;
                            let fa = fb.data[fi + 3] as f32 / 255.0;
                            if fa > 0.01 {
                                r = fb.data[fi] as f32 * fa + r * (1.0 - fa);
                                g = fb.data[fi + 1] as f32 * fa + g * (1.0 - fa);
                                b = fb.data[fi + 2] as f32 * fa + b * (1.0 - fa);
                            } else {
                                // Corner pixel of frameBorder.png is transparent -> darken shadow
                                r *= 0.25;
                                g *= 0.25;
                                b *= 0.25;
                                out_a = 180;
                            }
                        } else if i == slice || i + slice + 1 == pw || j == slice || j + slice + 1 == ph {
                            // Subtle inner box-shadow (`0 0 6px 1px rgba(0,0,0,0.5) inset`)
                            r *= 0.55;
                            g *= 0.55;
                            b *= 0.55;
                        }
                    }
                    let di = (j * pw + i) * 4;
                    data[di] = r.clamp(0.0, 255.0) as u8;
                    data[di + 1] = g.clamp(0.0, 255.0) as u8;
                    data[di + 2] = b.clamp(0.0, 255.0) as u8;
                    data[di + 3] = out_a;
                }
            }
            let arc = Arc::new(RgbaBitmap { width: pw, height: ph, data });
            self.surface_cache.insert(&full_key, &arc, arc.data.len());
            arc
        };
        // Clear underlying text cells cleanly, then blit the framed box surface
        self.fill_rect(x, y, w, h, ' ', THEME.text, Some(0x0c0a09), 0);
        self.blit_pixel_bitmap(
            &full_key,
            &bmp,
            x as f64,
            y as f64,
            &BlitOpts { keep_text: false, ..Default::default() },
        );
    }

    /// Render the REAL `upgradeFrame.png` (180x120 = 3 cols x 2 rows of 60x60 frames,
    /// exact `style.css:2217-2258`) around an upgrade or achievement crate.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_upgrade_frame(
        &mut self,
        sprites: &mut SpriteAtlas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        enabled: bool,
        hover: bool,
        shadow: bool,
    ) {
        if w < 1 || h < 1 || self.minimal || self.pixels.is_none() {
            return;
        }
        let Some(img) = sprites.load_image("upgradeFrame.png") else {
            return;
        };
        let (cw, ch) = {
            let p = self.pixels.as_ref().unwrap();
            (p.cw, p.ch)
        };
        let pw = w as usize * cw;
        let ph = h as usize * ch;
        // Exact upgradeFrame.png coordinates verified from PNG & style.css:
        // col 0 (x=0): enabled gold/purple; col 1 (x=60): disabled dark; col 2 (x=120): bright hover
        let sx = if !enabled {
            60.0
        } else if hover {
            120.0
        } else {
            0.0
        };
        let sy = if shadow { 60.0 } else { 0.0 };
        let (sx_u, sy_u) = (sx as u32, sy as u32);
        let key = format!("uframe:{sx_u},{sy_u}/{pw}x{ph}");
        let bmp = if let Some(b) = self.surface_cache.get(&key) {
            Arc::clone(b)
        } else {
            let mut res = resample_region(&img, sx, sy, 60.0, 60.0, pw, ph);
            // Real `.crate` sits over `rgba(0,0,0,0.25)` dark backdrop inside the transparent hole
            for px in res.data.chunks_exact_mut(4) {
                if px[3] < 250 {
                    let a = px[3] as f32 / 255.0;
                    let inv = 1.0 - a;
                    px[0] = (px[0] as f32 * a + 10.0 * inv) as u8;
                    px[1] = (px[1] as f32 * a + 8.0 * inv) as u8;
                    px[2] = (px[2] as f32 * a + 7.0 * inv) as u8;
                    px[3] = ((a + 0.55 * inv) * 255.0).min(255.0) as u8;
                }
            }
            let arc = Arc::new(res);
            self.surface_cache.insert(&key, &arc, arc.data.len());
            arc
        };
        self.blit_pixel_bitmap(
            &key,
            &bmp,
            x as f64,
            y as f64,
            &BlitOpts { keep_text: false, ..Default::default() },
        );
    }

    /// Render a cropped plank from the REAL `panelMenu3.png` (200x192 = 2 cols x 4 rows of 100x48,
    /// exact `style.css:1424-1456`).
    /// `col`: 0 = left (Options/Stats), 1 = right (Info/Legacy).
    /// `row`: 0 = top normal, 1 = bottom normal, 2 = top hover/selected, 3 = bottom hover/selected.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_panel_menu_plank(
        &mut self,
        sprites: &mut SpriteAtlas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        col: usize,
        row: usize,
    ) {
        if w < 1 || h < 1 || self.minimal || self.pixels.is_none() {
            return;
        }
        let Some(img) = sprites.load_image("panelMenu3.png") else {
            return;
        };
        let (cw, ch) = {
            let p = self.pixels.as_ref().unwrap();
            (p.cw, p.ch)
        };
        let pw = w as usize * cw;
        let ph = h as usize * ch;
        let sx = (col.min(1) * 100) as f64;
        let sy = (row.min(3) * 48) as f64;
        let key = format!("pmenu3:{col},{row}/{pw}x{ph}");
        let bmp = if let Some(b) = self.surface_cache.get(&key) {
            Arc::clone(b)
        } else {
            let arc = Arc::new(resample_region(&img, sx, sy, 100.0, 48.0, pw, ph));
            self.surface_cache.insert(&key, &arc, arc.data.len());
            arc
        };
        self.blit_pixel_bitmap(
            &key,
            &bmp,
            x as f64,
            y as f64,
            &BlitOpts { keep_text: false, ..Default::default() },
        );
    }

    /// Stretch any real Cookie Clicker texture cleanly to `(dx, dy, dw, dh)` in cell coordinates.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_stretched_tex(
        &mut self,
        sprites: &mut SpriteAtlas,
        tex_name: &str,
        dx: f64,
        dy: f64,
        dw: f64,
        dh: f64,
        opts: &BlitOpts,
    ) {
        if dw <= 0.0 || dh <= 0.0 || self.minimal || self.pixels.is_none() {
            return;
        }
        let Some(img) = sprites.load_image(tex_name) else {
            return;
        };
        self.draw_decoded_rect(&img, tex_name, 0.0, 0.0, img.width as f64, img.height as f64, dx, dy, dw, dh, opts);
    }

    /// Render any sub-rectangle `(sx, sy, sw, sh)` of a real texture to `(dx, dy, dw, dh)` in cells.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_tex_rect(
        &mut self,
        sprites: &mut SpriteAtlas,
        tex_name: &str,
        sx: f64,
        sy: f64,
        sw: f64,
        sh: f64,
        dx: f64,
        dy: f64,
        dw: f64,
        dh: f64,
        opts: &BlitOpts,
    ) {
        if dw <= 0.0 || dh <= 0.0 || sw <= 0.0 || sh <= 0.0 || self.minimal || self.pixels.is_none() {
            return;
        }
        let Some(img) = sprites.load_image(tex_name) else {
            return;
        };
        self.draw_decoded_rect(&img, tex_name, sx, sy, sw, sh, dx, dy, dw, dh, opts);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_decoded_rect(
        &mut self,
        img: &DecodedImage,
        tag: &str,
        sx: f64,
        sy: f64,
        sw: f64,
        sh: f64,
        dx: f64,
        dy: f64,
        dw: f64,
        dh: f64,
        opts: &BlitOpts,
    ) {
        let (cw, ch) = {
            let p = self.pixels.as_ref().unwrap();
            (p.cw, p.ch)
        };
        let pw = (dw * cw as f64).round().max(1.0) as usize;
        let ph = (dh * ch as f64).round().max(1.0) as usize;
        let key = format!(
            "rect:{tag}:{:.0},{:.0},{:.0},{:.0}/{pw}x{ph}",
            sx, sy, sw, sh
        );
        let bmp = if let Some(b) = self.surface_cache.get(&key) {
            Arc::clone(b)
        } else {
            let arc = Arc::new(resample_region(img, sx, sy, sw, sh, pw, ph));
            self.surface_cache.insert(&key, &arc, arc.data.len());
            arc
        };
        self.blit_pixel_bitmap(&key, &bmp, dx, dy, opts);
    }

    /// Render a quantized rotated real texture (36 steps = 10° increments) — keeps large
    /// `shine.png`, `shineGold.png`, `shineRed.png`, `shimmeringVeil.png`, and `heavenRing1/2.jpg`
    /// bitmaps 100% cache-resident without thrashing `surface_cache`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_rotated_tex(
        &mut self,
        sprites: &mut SpriteAtlas,
        tex_name: &str,
        dx: f64,
        dy: f64,
        dw: f64,
        dh: f64,
        angle_rad: f64,
        opts: &BlitOpts,
    ) {
        if dw <= 0.0 || dh <= 0.0 || self.minimal || self.pixels.is_none() {
            return;
        }
        let Some(img) = sprites.load_image(tex_name) else {
            return;
        };
        let (cw, ch) = {
            let p = self.pixels.as_ref().unwrap();
            (p.cw, p.ch)
        };
        let pw = (dw * cw as f64).round().max(1.0) as usize;
        let ph = (dh * ch as f64).round().max(1.0) as usize;
        // `shine*.png` has 16-fold radial symmetry, so 36 steps across 360 deg (or 18 across 180)
        // stays completely smooth while using 4x less cache memory!
        let steps = if tex_name.starts_with("shine") { 36.0 } else { 48.0 };
        let step = ((angle_rad.rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU) * steps).round() as usize % (steps as usize);
        let q_angle = (step as f64 / steps) * std::f64::consts::TAU;
        let key = format!("rottex:{tex_name}:{step}/{pw}x{ph}");
        let bmp = if let Some(b) = self.surface_cache.get(&key) {
            Arc::clone(b)
        } else {
            let arc = Arc::new(rotate_region(&img, 0, 0, img.width, img.height, pw, ph, q_angle));
            self.surface_cache.insert(&key, &arc, arc.data.len());
            arc
        };
        self.blit_pixel_bitmap(&key, &bmp, dx, dy, opts);
    }

    /// Render the REAL `prestigeBar.jpg` + `prestigeBarCap.png` cyan Legacy meter (`style.css:1643-1680`).
    pub fn draw_real_prestige_bar(
        &mut self,
        sprites: &mut SpriteAtlas,
        x: f64,
        y: f64,
        w: f64,
        frac: f64,
    ) {
        if w <= 0.0 || self.minimal || self.pixels.is_none() {
            return;
        }
        let bar = sprites.load_image("prestigeBar.jpg");
        let cap = sprites.load_image("prestigeBarCap.png");
        let (cw, ch) = {
            let p = self.pixels.as_ref().unwrap();
            (p.cw, p.ch)
        };
        let pw = (w * cw as f64).round().max(4.0) as usize;
        let ph = 10usize.min(ch);
        let fill_px = ((pw.saturating_sub(4)) as f64 * frac.clamp(0.0, 1.0)).round() as usize;
        let key = format!("prestBar:{fill_px}/{pw}x{ph}");
        let bmp = if let Some(b) = self.surface_cache.get(&key) {
            Arc::clone(b)
        } else {
            let mut data = vec![0u8; pw * ph * 4];
            for j in 0..ph {
                for i in 0..pw {
                    let di = (j * pw + i) * 4;
                    let on_border = i == 0 || i + 1 == pw || j == 0 || j + 1 == ph;
                    if on_border {
                        // `.smallFramed` border: `#ece2b6 #875526 #733726 #dfbc9a`
                        let col = if j == 0 {
                            [0xec, 0xe2, 0xb6, 255]
                        } else if j + 1 == ph {
                            [0x73, 0x37, 0x26, 255]
                        } else if i == 0 {
                            [0xdf, 0xbc, 0x9a, 255]
                        } else {
                            [0x87, 0x55, 0x26, 255]
                        };
                        data[di..di + 4].copy_from_slice(&col);
                    } else {
                        let ix = i - 1;
                        let iy = j - 1;
                        let ih = (ph - 2).max(1);
                        if ix < fill_px {
                            if let Some(ref bimg) = bar {
                                let bx = ix % bimg.width.max(1);
                                let by = (iy * bimg.height) / ih;
                                let bi = (by.min(bimg.height - 1) * bimg.width + bx) * 4;
                                data[di] = bimg.data[bi];
                                data[di + 1] = bimg.data[bi + 1];
                                data[di + 2] = bimg.data[bi + 2];
                                data[di + 3] = 255;
                            } else {
                                data[di..di + 4].copy_from_slice(&[0x40, 0xc8, 0xff, 255]);
                            }
                        } else if ix < fill_px + 8 {
                            if let Some(ref cimg) = cap {
                                let cx = ((ix - fill_px) * cimg.width) / 8;
                                let cy = (iy * cimg.height) / ih;
                                let ci = (cy.min(cimg.height - 1) * cimg.width + cx.min(cimg.width - 1)) * 4;
                                let a = cimg.data[ci + 3] as f32 / 255.0;
                                data[di] = (cimg.data[ci] as f32 * a + 8.0 * (1.0 - a)) as u8;
                                data[di + 1] = (cimg.data[ci + 1] as f32 * a + 10.0 * (1.0 - a)) as u8;
                                data[di + 2] = (cimg.data[ci + 2] as f32 * a + 16.0 * (1.0 - a)) as u8;
                                data[di + 3] = 235;
                            } else {
                                data[di..di + 4].copy_from_slice(&[10, 12, 18, 220]);
                            }
                        } else {
                            // `rgba(0,0,0,0.6)` empty meter well
                            data[di..di + 4].copy_from_slice(&[6, 8, 12, 220]);
                        }
                    }
                }
            }
            let arc = Arc::new(RgbaBitmap { width: pw, height: ph, data });
            self.surface_cache.insert(&key, &arc, arc.data.len());
            arc
        };
        let top_offset = (ch.saturating_sub(ph) as f64) / ch as f64;
        self.blit_pixel_bitmap(
            &key,
            &bmp,
            x,
            y + top_offset,
            &BlitOpts::default(),
        );
    }

    /// Render the REAL `.roundedPanel` badge (`bracketPanelLeftS.png` + `roundedPanelBGS.png` +
    /// `bracketPanelRightS.png`, exact `style.css:1518-1538`) used for `#ascendNumber`!
    pub fn draw_real_rounded_panel(
        &mut self,
        sprites: &mut SpriteAtlas,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    ) {
        if w <= 0.0 || h <= 0.0 || self.minimal || self.pixels.is_none() {
            return;
        }
        let Some(mid) = sprites.load_image("roundedPanelBGS.png") else {
            return;
        };
        let left = sprites.load_image("bracketPanelLeftS.png");
        let right = sprites.load_image("bracketPanelRightS.png");
        let (cw, ch) = {
            let p = self.pixels.as_ref().unwrap();
            (p.cw, p.ch)
        };
        let pw = (w * cw as f64).round().max(12.0) as usize;
        let ph = (h * ch as f64).round().max(8.0) as usize;
        let key = format!("rpanelS/{pw}x{ph}");
        let bmp = if let Some(b) = self.surface_cache.get(&key) {
            Arc::clone(b)
        } else {
            let lw = ((16.0 * ph as f64 / 36.0).round() as usize).min(pw / 3).max(4);
            let rw = ((18.0 * ph as f64 / 36.0).round() as usize).min(pw / 3).max(4);
            let mut data = vec![0u8; pw * ph * 4];
            for j in 0..ph {
                for i in 0..pw {
                    let di = (j * pw + i) * 4;
                    if i < lw {
                        if let Some(ref l) = left {
                            let sx = (i * l.width) / lw.max(1);
                            let sy = (j * l.height) / ph.max(1);
                            let si = (sy.min(l.height - 1) * l.width + sx.min(l.width - 1)) * 4;
                            data[di..di + 4].copy_from_slice(&l.data[si..si + 4]);
                        }
                    } else if i >= pw - rw {
                        if let Some(ref r) = right {
                            let sx = ((i - (pw - rw)) * r.width) / rw.max(1);
                            let sy = (j * r.height) / ph.max(1);
                            let si = (sy.min(r.height - 1) * r.width + sx.min(r.width - 1)) * 4;
                            data[di..di + 4].copy_from_slice(&r.data[si..si + 4]);
                        }
                    } else {
                        let sx = (i - lw) % mid.width.max(1);
                        let sy = (j * mid.height) / ph.max(1);
                        let si = (sy.min(mid.height - 1) * mid.width + sx) * 4;
                        data[di..di + 4].copy_from_slice(&mid.data[si..si + 4]);
                    }
                }
            }
            let arc = Arc::new(RgbaBitmap { width: pw, height: ph, data });
            self.surface_cache.insert(&key, &arc, arc.data.len());
            arc
        };
        self.blit_pixel_bitmap(&key, &bmp, x, y, &BlitOpts::default());
    }

    /// Render the REAL 16x16 currency icon (`money.png`, `heavenlyMoney.png`, or `sugarLump.png`)!
    pub fn draw_real_price_icon(
        &mut self,
        sprites: &mut SpriteAtlas,
        tex_name: &str,
        x: f64,
        y: f64,
    ) -> bool {
        if self.minimal || self.pixels.is_none() {
            return false;
        }
        let Some(img) = sprites.load_image(tex_name) else {
            return false;
        };
        let (cw, ch) = {
            let p = self.pixels.as_ref().unwrap();
            (p.cw, p.ch)
        };
        let side = (ch as f64 * 0.78).round().max(10.0) as usize;
        let dw = side as f64 / cw as f64;
        let dh = side as f64 / ch as f64;
        let y_off = (1.0 - dh) * 0.5;
        self.draw_decoded_rect(
            &img,
            tex_name,
            0.0,
            0.0,
            img.width as f64,
            img.height as f64,
            x,
            y + y_off,
            dw,
            dh,
            &BlitOpts::default(),
        );
        true
    }

    /// Draw an antialiased pixel line (for Stock Market chart & Ascension constellation lines!).
    pub fn draw_pixel_line(
        &mut self,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        color: i32,
        glow: bool,
    ) {
        if self.pixels.is_none() {
            return;
        }
        self.pixels.as_mut().unwrap().flush();
        let clip = self.get_clip();
        let (cw, ch, size) = {
            let p = self.pixels.as_ref().unwrap();
            (p.cw, p.ch, p.size)
        };
        let min_x = clip.x.max(0) * cw as i32;
        let min_y = clip.y.max(0) * ch as i32;
        let max_x = (clip.x + clip.w).min(self.width as i32) * cw as i32;
        let max_y = (clip.y + clip.h).min(self.height as i32) * ch as i32;

        let dx = (x1 - x0) * cw as f64;
        let dy = (y1 - y0) * ch as f64;
        let sx = (x0 + 0.5) * cw as f64;
        let sy = (y0 + 0.5) * ch as f64;
        let steep = dy.abs() > dx.abs();
        let steps = dx.abs().max(dy.abs()).max(1.0) as i32;
        let span = if glow { 4 } else { 1 };
        let (cr, cg, cb) = (
            ((color >> 16) & 0xff) as f64,
            ((color >> 8) & 0xff) as f64,
            (color & 0xff) as f64,
        );

        for i in 0..=steps {
            let px = sx + i as f64 * dx / steps as f64;
            let py = sy + i as f64 * dy / steps as f64;
            for k in -span..=span {
                let u = px.round() as i32 + if steep { k } else { 0 };
                let v = py.round() as i32 + if steep { 0 } else { k };
                if u < min_x || u >= max_x || v < min_y || v >= max_y {
                    continue;
                }
                let dist = if steep {
                    (u as f64 - px).abs()
                } else {
                    (v as f64 - py).abs()
                };
                let mut weight = (1.25 - dist).clamp(0.0, 1.0);
                if glow {
                    weight = weight.max((0.42 - dist * 0.1).max(0.0));
                }
                if weight <= 0.0 {
                    continue;
                }
                let cell_x = u as usize / cw;
                let cell_y = v as usize / ch;
                let idx = cell_y * self.width + cell_x;
                if self.pixels.as_ref().unwrap().mask[idx] == 0
                    && !self.seed_cell(idx, None, true)
                {
                    continue;
                }
                let p = self.pixels.as_mut().unwrap();
                let pos = idx * size + (v as usize % ch) * cw + (u as usize % cw);
                let old = p.colors[pos];
                let inv = 1.0 - weight;
                let r = (cr * weight + ((old >> 16) & 0xff) as f64 * inv) as u32;
                let g = (cg * weight + ((old >> 8) & 0xff) as f64 * inv) as u32;
                let b = (cb * weight + (old & 0xff) as f64 * inv) as u32;
                p.colors[pos] = (r << 16) | (g << 8) | b;
            }
        }
    }
}
