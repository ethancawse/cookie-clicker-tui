//! Complete UI state model for the pure-Rust Cookie Clicker TUI.

use std::collections::HashMap;

use crate::tui::richtext::RichLine;
pub use crate::tui::screen::{DisplayMode, FullStatus};

/// Imported saves retain all preference bits, including ones the active
/// renderer or terminal cannot implement. Never offer to toggle those bits.
pub(crate) fn unavailable_pref(key: &str, mode: DisplayMode) -> Option<&'static str> {
    match key {
        "fullscreen" => Some("Use your terminal's fullscreen command (Alt+Enter in Windows Terminal)."),
        "cloudSave" => Some("Saves are local. Steam Cloud is not connected to this terminal."),
        "screenreader" => Some("Browser screen reader support is unavailable. Try Minimal for a text layout."),
        "customGrandmas" => Some("The online supporter name list is unavailable."),
        "timeout" => Some("Automatic sleep and offline resume are unavailable in the terminal."),
        "monospace" | "filters" if mode != DisplayMode::Full => Some("Full mode only. The terminal controls the font and text rendering."),
        "particles" | "crates" if mode == DisplayMode::Minimal => Some("Requires Classic or Full graphics."),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PanelRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl PanelRect {
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Layout {
    pub left: PanelRect,
    pub mid: PanelRect,
    pub right: PanelRect,
    pub left_beam_x: i32,
    pub right_beam_x: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct MouseState {
    pub x: i32,
    pub y: i32,
    pub down: bool,
    pub cookie_down: bool,
    pub drag_x: i32,
    pub drag_y: i32,
}

impl Default for MouseState {
    fn default() -> Self {
        Self {
            x: -1,
            y: -1,
            down: false,
            cookie_down: false,
            drag_x: 0,
            drag_y: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct DragCandidate {
    pub god_id: usize,
    pub hit_id: String,
    pub from_slot: bool,
    pub x: i32,
    pub y: i32,
    pub active: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct SliderTarget {
    pub start_x: i32,
    pub len: i32,
    pub music: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct AscendCam {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

impl Default for AscendCam {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            zoom: 1.0,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct PromptInputState {
    pub key: String,
    pub value: String,
    pub cursor: usize,
    pub editable: bool,
    pub scroll: usize,
    pub error: String,
    pub field: u8,
    pub amount: String,
    pub message: String,
    pub box_idx: usize,
}

#[derive(Clone, Debug)]
pub struct CustomModalState {
    pub mode: String, // "saveFile" | "loadFile"
    pub title: String,
    pub hint: String,
    pub value: String,
    pub cursor: usize,
    pub error: String,
}

#[derive(Clone, Debug)]
pub struct ClickParticle {
    pub text: String,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub vx: f64,
    pub created_at_ms: f64,
}

#[derive(Clone, Debug)]
pub struct CrumbParticle {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub ch: char,
    pub icon: [usize; 2],
    pub scale: f64,
    pub angle: f64,
    pub created_at_ms: f64,
}

#[derive(Clone, Debug)]
pub struct PopupMsg {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub term_x: Option<i32>,
    pub term_y: Option<i32>,
    pub created_at_ms: f64,
    pub ttl_ms: f64,
}

#[derive(Clone, Debug)]
pub struct DioramaPic {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub pic: String,
    pub id: usize,
    pub frame: i32,
}

#[derive(Clone, Debug)]
pub enum InfoRow {
    Heading(String),
    Rich(RichLine),
}

#[derive(Clone, Debug)]
pub struct InfoCache {
    pub width: usize,
    pub lines: Vec<InfoRow>,
    pub headings: Vec<usize>,
}

pub struct UiState {
    pub mouse: MouseState,
    pub scroll: HashMap<String, usize>,
    pub open_minigame: Option<String>,
    pub last_opened_mg: Option<String>,
    /// The minigame whose `.rowSpecial` Full mode last scrolled into view,
    /// with the `#centerArea` size (CSS px) it did so at.
    pub full_opened_mg: Option<(usize, u32, u32)>,
    pub minigame_expanded: bool,
    pub upgrades_expanded: bool,
    pub switches_expanded: bool,
    pub vault_expanded: bool,
    pub compact_store: bool,
    pub shelf_rows: usize,
    /// Full mode: the `.storeSection` under the pointer last frame, which
    /// `:hover` keeps expanded (`Shelf as u8`).
    pub store_hover: Option<u8>,
    pub stats_tab: String,
    pub stats_tab_synced: String,
    pub stats_upg_filter: String,
    pub stats_ach_filter: String,
    pub stats_selected_key: Option<String>,
    pub stats_selected_id: Option<usize>,
    pub selected_stock_id: usize,
    pub market_chart_mode: String,
    pub selected_god_id: Option<usize>,
    pub dragging_god_id: Option<usize>,
    /// Full-mode minigames: the hovered control and when its hover began (ms),
    /// for one-shot CSS hover animations.
    pub mg_hover: (String, f64),
    /// Full-mode garden `.on` wobble: selected seed, soil and freeze state,
    /// each with the time (ms) it last changed.
    pub mg_on: [(i32, f64); 3],
    pub drag_candidate: Option<DragCandidate>,
    pub active_slider: Option<SliderTarget>,
    pub ascend_view: String,
    pub ascend_list_filter: String,
    pub ascend_cam: AscendCam,
    pub ascend_panning: bool,
    pub ascend_pan_ready: bool,
    pub ascend_pending_node: Option<(String, usize)>,
    pub prompt_input: PromptInputState,
    pub custom_modal: Option<CustomModalState>,
    pub show_help: bool,
    pub show_sesame: bool,
    pub sesame_tab: String,
    pub jukebox_paused: bool,
    pub prev_vol: f64,
    pub tooltip_rect: Option<PanelRect>,
    pub preferred_display: DisplayMode,
    pub effective_display: DisplayMode,
    pub full_status: FullStatus,
    pub eco: bool,
    pub update_check_enabled: bool,
    pub available_update: Option<String>,
    pub update_in_progress: bool,
    pub cookie_rest_scale: f64,
    pub cookie_pose_at_ms: f64,
    pub last_cookie_click_ms: f64,
    pub click_particles: Vec<ClickParticle>,
    pub crumb_particles: Vec<CrumbParticle>,
    pub cookie_icons: Vec<[u16; 2]>,
    pub popups: Vec<PopupMsg>,
    pub diorama_pics: [Vec<DioramaPic>; 20],
    pub diorama_key: [(String, usize, u64); 20],
    pub last_ticker: String,
    pub old_ticker: String,
    pub ticker_start_t: u64,
    pub tip_scroll: usize,
    pub tip_last_key: String,
    pub info_cache: Option<InfoCache>,
    // Hit indices last only for one frame. Preserve focus across reflow by control ID.
    pub minigame_hits: std::ops::Range<usize>,
    pub minigame_focus: String,
    pub has_steam_save: bool,
    pub steam_save_display: String,
    pub save_path_display: String,
    pub lang_code: String,
    pub options_jump: String,
    pub options_anchors: Vec<(String, usize)>,
    pub shift_held: bool,
    pub ctrl_held: bool,
    pub active_prompt_serial: u32,
    pub narrow_tab: u8,
    pub cookie_dunked: bool,
    /// Full mode's `Game.BigCookieSize` spring: size, velocity, last step.
    pub big_cookie_size: f64,
    pub big_cookie_size_d: f64,
    pub big_cookie_step_ms: f64,
}

impl Default for UiState {
    fn default() -> Self {
        let mut scroll = HashMap::new();
        for key in [
            "upgrades",
            "switches",
            "tech",
            "vault",
            "buildings",
            "centerBuildings",
            "options",
            "stats",
            "info",
            "gardenSeeds",
            "market",
            "pantheon",
            "grimoire",
            "ascendList",
            "choiceSel",
            "jukebox",
            "sesame",
            "help",
        ] {
            scroll.insert(key.to_string(), 0);
        }
        Self {
            mouse: MouseState::default(),
            scroll,
            open_minigame: None,
            last_opened_mg: None,
            full_opened_mg: None,
            minigame_expanded: false,
            upgrades_expanded: false,
            switches_expanded: false,
            vault_expanded: false,
            compact_store: false,
            shelf_rows: 1,
            store_hover: None,
            stats_tab: "overview".to_string(),
            stats_tab_synced: "overview".to_string(),
            stats_upg_filter: "owned".to_string(),
            stats_ach_filter: "all".to_string(),
            stats_selected_key: None,
            stats_selected_id: None,
            selected_stock_id: 0,
            market_chart_mode: "bars".to_string(),
            selected_god_id: None,
            dragging_god_id: None,
            mg_hover: (String::new(), 0.0),
            mg_on: [(i32::MIN, 0.0); 3],
            drag_candidate: None,
            active_slider: None,
            ascend_view: "map".to_string(),
            ascend_list_filter: "available".to_string(),
            ascend_cam: AscendCam::default(),
            ascend_panning: false,
            ascend_pan_ready: false,
            ascend_pending_node: None,
            prompt_input: PromptInputState::default(),
            custom_modal: None,
            show_help: false,
            show_sesame: false,
            sesame_tab: "general".to_string(),
            jukebox_paused: false,
            prev_vol: 75.0,
            tooltip_rect: None,
            preferred_display: DisplayMode::Full,
            effective_display: DisplayMode::Classic,
            full_status: FullStatus::Probing,
            eco: false,
            update_check_enabled: true,
            available_update: None,
            update_in_progress: false,
            cookie_rest_scale: 1.0,
            cookie_pose_at_ms: 0.0,
            last_cookie_click_ms: 0.0,
            click_particles: Vec::new(),
            crumb_particles: Vec::new(),
            cookie_icons: Vec::new(),
            popups: Vec::new(),
            diorama_pics: std::array::from_fn(|_| Vec::new()),
            diorama_key: std::array::from_fn(|_| (String::new(), 0, 0)),
            last_ticker: String::new(),
            old_ticker: String::new(),
            ticker_start_t: 0,
            tip_scroll: 0,
            tip_last_key: String::new(),
            info_cache: None,
            minigame_hits: 0..0,
            minigame_focus: String::new(),
            has_steam_save: false,
            steam_save_display: String::new(),
            save_path_display: String::new(),
            lang_code: "EN".to_string(),
            options_jump: "save".to_string(),
            options_anchors: Vec::new(),
            shift_held: false,
            ctrl_held: false,
            active_prompt_serial: 0,
            narrow_tab: 0,
            cookie_dunked: false,
            big_cookie_size: 1.0,
            big_cookie_size_d: 0.0,
            big_cookie_step_ms: 0.0,
        }
    }
}

impl UiState {
    pub fn scroll_get(&self, key: &str) -> usize {
        self.scroll.get(key).copied().unwrap_or(0)
    }

    pub fn scroll_set(&mut self, key: &str, val: usize) {
        self.scroll.insert(key.to_string(), val);
    }

    pub fn scroll_by(&mut self, key: &str, delta: i32, max: usize) {
        let cur = self.scroll_get(key) as i64;
        let next = (cur + delta as i64).clamp(0, max as i64) as usize;
        self.scroll_set(key, next);
    }

    pub fn step_cookie_spring(&mut self, hover: bool, held: bool, now_ms: f64) -> f64 {
        let target = if hover {
            if held { 0.98 } else { 1.04 }
        } else {
            1.0
        };
        let dt = if self.cookie_pose_at_ms > 0.0 {
            (now_ms - self.cookie_pose_at_ms).max(0.0).min(500.0)
        } else {
            16.0
        };
        self.cookie_pose_at_ms = now_ms;
        self.cookie_rest_scale += (target - self.cookie_rest_scale) * (1.0 - (-dt / 55.0).exp());
        let elapsed = (now_ms - self.last_cookie_click_ms).max(0.0);
        let impulse = if self.last_cookie_click_ms > 0.0 && elapsed < 420.0 {
            0.09 * (-elapsed / 90.0).exp() * (elapsed / 42.0).cos()
        } else {
            0.0
        };
        self.cookie_rest_scale - impulse
    }

    /// Advance Full mode's big cookie spring toward `target` in 30 fps logic
    /// steps, as `Game.Logic` does with `BigCookieSizeT`. Returns the size.
    pub fn step_big_cookie(&mut self, target: f64, wobbly: bool, now_ms: f64) -> f64 {
        let step = 1000.0 / 30.0;
        if self.big_cookie_step_ms <= 0.0 || now_ms - self.big_cookie_step_ms > 1000.0 {
            self.big_cookie_step_ms = now_ms - step;
        }
        while now_ms - self.big_cookie_step_ms >= step {
            self.big_cookie_step_ms += step;
            if wobbly {
                self.big_cookie_size_d += (target - self.big_cookie_size) * 0.75;
                self.big_cookie_size_d *= 0.75;
                self.big_cookie_size = (self.big_cookie_size + self.big_cookie_size_d).max(0.1);
            } else {
                self.big_cookie_size += (target - self.big_cookie_size) * 0.5;
            }
        }
        self.big_cookie_size
    }

    pub fn prune_particles(&mut self, now_ms: f64) {
        // Full mode fades "+N" numbers over the original's four seconds.
        self.click_particles.retain(|p| now_ms - p.created_at_ms < 4000.0);
        self.crumb_particles.retain(|c| now_ms - c.created_at_ms < 1000.0);
        self.popups.retain(|p| now_ms - p.created_at_ms < p.ttl_ms);
    }
}
