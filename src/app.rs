//! Application state, persistence, terminal layout and input dispatch.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use cookie_engine::data::{BUILDINGS, GIFT_BOX_DESIGNS, JUKEBOX_SOUNDS, UPGRADES};
use cookie_engine::format::{make_seed, random_bakery_name};
use cookie_engine::gains::how_many_cookies_reset;
use cookie_engine::prng::SeedRng;
use cookie_engine::save::{assert_safe_save_path, save_file_atomic};
use cookie_engine::state::{now_ms, PromptOption};
use cookie_engine::GameState;

use crate::assets::AppPaths;
use crate::audio::SoundEngine;
use crate::clipboard::{copy_to_clipboard, read_from_clipboard};
use crate::storage::LocalStorage;
use crate::updater::{self, UpdateEvent};
use crate::tui::input::{GraphicsReport, KeyEvent, MouseEvent, MouseKind};
use crate::tui::screen::{
    DisplayMode, FullStatus, GfxProtocol, HitAction, HitRegion, ProbeStatus, ScreenBuffer,
    WheelAction, ATTR_BOLD, THEME,
};
use crate::tui::sprites::{SpriteAtlas, YOU_GENE_LENS};
use crate::ui::ascension::render_ascension_screen;
use crate::ui::full;
use crate::ui::helpers::{fmt, MUSIC_TRACKS};
use crate::ui::left_panel::render_left_panel;
use crate::ui::middle_panel::render_middle_panel;
use crate::ui::minigames::pantheon::render_drag_ghost;
use crate::ui::minigames::render_minigame;
use crate::ui::overlays::{
    render_choice_selector, render_custom_modal, render_game_prompt, render_help_overlay,
    render_notifications, render_popups, render_sesame_panel, render_shimmers,
    render_sleep_overlay, render_tooltip, sync_prompt_input_state,
};
use crate::ui::right_panel::render_right_panel;
use crate::ui::state::{
    ClickParticle, CrumbParticle, CustomModalState, DragCandidate, Layout, PanelRect, PopupMsg,
    SliderTarget, UiState,
};

const MIN_COLS: usize = 1;
const MIN_ROWS: usize = 1;
const NARROW_TAB_THRESHOLD: i32 = 36;
pub const CAPABILITY_PROBE_TIMEOUT: Duration = Duration::from_millis(750);

#[derive(Clone, Debug, Default)]
pub struct AppOptions {
    pub game_dir: Option<PathBuf>,
    pub save_path: Option<PathBuf>,
    pub import_save_file: Option<PathBuf>,
    pub import_steam: bool,
    pub fresh: bool,
    pub display_mode: Option<DisplayMode>,
    pub eco: Option<bool>,
    pub no_audio: bool,
    pub no_update_check: bool,
    pub lang: Option<String>,
    pub headless: bool,
    pub ephemeral: bool,
    pub cols: usize,
    pub rows: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct TerminalGfx {
    pub sixel: bool,
    pub kitty: bool,
    pub cw: usize,
    pub ch: usize,
    pub probe_status: ProbeStatus,
    pub probe_started_at: Option<Instant>,
}

impl Default for TerminalGfx {
    fn default() -> Self {
        Self {
            sixel: false,
            kitty: false,
            cw: 10,
            ch: 20,
            probe_status: ProbeStatus::Pending,
            probe_started_at: None,
        }
    }
}

fn load_saved_display_mode(storage: &mut LocalStorage) -> DisplayMode {
    let saved_display = storage.get("tuiDisplay").map(|s| s.to_string());
    let saved_res = storage.get("tuiResolution").map(|s| s.to_string());
    let has_legacy_res = saved_res.is_some();

    let resolved = match saved_display.as_deref() {
        Some("minimal") => DisplayMode::Minimal,
        Some("classic") => DisplayMode::Classic,
        Some("full") => {
            if saved_res.as_deref() == Some("low") {
                DisplayMode::Classic
            } else {
                DisplayMode::Full
            }
        }
        Some(other) => DisplayMode::parse(other).unwrap_or(DisplayMode::Full),
        None => {
            if saved_res.as_deref() == Some("low") {
                DisplayMode::Classic
            } else {
                DisplayMode::Full
            }
        }
    };

    if has_legacy_res {
        storage.set("tuiDisplay", resolved.as_str());
        storage.remove("tuiResolution");
    }
    resolved
}

pub struct App {
    pub opts: AppOptions,
    pub paths: AppPaths,
    pub save_path: PathBuf,
    pub storage: LocalStorage,
    pub game: GameState,
    pub state: UiState,
    pub sprites: SpriteAtlas,
    pub screen: ScreenBuffer,
    pub sound: Option<SoundEngine>,
    pub gfx: TerminalGfx,
    pub running: bool,
    pub quit_requested: bool,
    pub restart_exe: Option<PathBuf>,
    pub dirty: bool,
    music_tick: u32,
    focused: bool,
    effects_rng: SeedRng,
    last_click_term: Option<(i32, i32)>,
    update_tx: Sender<UpdateEvent>,
    update_rx: Receiver<UpdateEvent>,
    pending_update_prompt: Option<String>,
    updating_version: Option<String>,
}

impl App {
    pub fn new(opts: AppOptions) -> Result<Self, String> {
        let paths = AppPaths::discover(opts.game_dir.as_deref());
        Self::with_paths(opts, paths)
    }

    fn with_paths(opts: AppOptions, paths: AppPaths) -> Result<Self, String> {
        let save_path = opts
            .save_path
            .clone()
            .unwrap_or_else(|| paths.default_save_path.clone());
        check_destination(&paths, &save_path)?;

        let mut storage = LocalStorage::load(&paths.storage_path, !opts.ephemeral);
        let lang_code = opts
            .lang
            .clone()
            .or_else(|| storage.get("CookieClickerLang").map(|s| s.to_string()))
            .unwrap_or_else(|| "EN".to_string());

        let mut game = GameState::new();
        if let Some(en_src) = paths.load_asset_text("loc/EN.js") {
            let _ = game.loc.load_js_source("EN", &en_src);
        }
        if lang_code != "EN" {
            let loaded = paths.load_asset_text(&format!("loc/{lang_code}.js"))
                .is_some_and(|src| game.loc.load_js_source(&lang_code, &src).is_ok());
            if !loaded && opts.lang.is_some() {
                return Err(format!("Could not load language {lang_code}. See --help for available languages."));
            }
        }
        game.calculate_gains();
        game.refresh_store();
        game.rebuild_upgrades();
        game.build_ascend_tree();
        game.get_new_ticker(true);
        game.t = 3;

        let (cols, rows) = if (opts.cols, opts.rows) == (0, 0) {
            (120, 36)
        } else {
            (opts.cols.max(1), opts.rows.max(1))
        };
        let saved_display = load_saved_display_mode(&mut storage);
        let preferred_display = opts.display_mode.unwrap_or(saved_display);
        let initial_effective = if preferred_display == DisplayMode::Minimal {
            DisplayMode::Minimal
        } else {
            DisplayMode::Classic
        };

        let mut screen = ScreenBuffer::new(cols, rows);
        screen.minimal = initial_effective == DisplayMode::Minimal;
        let sprites = SpriteAtlas::new(paths.clone());

        let gfx = TerminalGfx {
            probe_started_at: Some(Instant::now()),
            ..Default::default()
        };

        let mut state = UiState::default();
        state.preferred_display = preferred_display;
        state.effective_display = initial_effective;
        state.full_status = FullStatus::Probing;
        state.eco = opts
            .eco
            .unwrap_or_else(|| storage.get("tuiEco") == Some("on"));
        state.update_check_enabled =
            !opts.no_update_check && storage.get("tuiUpdateCheck") != Some("off");
        state.lang_code.clone_from(&game.loc.lang_id);
        state.has_steam_save = paths.steam_save_path.is_some();
        state.steam_save_display = paths
            .steam_save_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        state.save_path_display = save_path.display().to_string();

        let (update_tx, update_rx) = mpsc::channel();
        let mut app = Self {
            opts,
            paths,
            save_path,
            storage,
            game,
            state,
            sprites,
            screen,
            sound: None,
            gfx,
            running: false,
            quit_requested: false,
            restart_exe: None,
            dirty: true,
            music_tick: 0,
            focused: true,
            effects_rng: SeedRng::from_entropy(),
            last_click_term: None,
            update_tx,
            update_rx,
            pending_update_prompt: None,
            updating_version: None,
        };

        // An explicit import replaces, rather than merges with, the local profile.
        // Never enter the autosave loop after an unreadable or invalid startup save.
        let source = if let Some(path) = &app.opts.import_save_file {
            Some((path, true))
        } else if app.opts.import_steam {
            Some((app.paths.steam_save_path.as_ref().ok_or("Steam save not found")?, true))
        } else if !app.opts.fresh && !app.opts.ephemeral {
            Some((&app.save_path, false))
        } else {
            None
        };
        if let Some((path, required)) = source {
            match fs::read_to_string(path) {
                Ok(raw) => {
                    app.game.load_save(&raw, false)
                        .map_err(|e| format!("Failed to load {}: {e}", path.display()))?;
                    app.post_load_refresh();
                }
                Err(e) if !required && e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("Failed to read {}: {e}", path.display())),
            }
        }
        app.storage.set("CookieClickerLang", &app.state.lang_code);
        app.update_graphics();
        app.drain_engine_events();
        Ok(app)
    }

    pub fn start_audio(&mut self) {
        if self.opts.headless || self.opts.no_audio || self.sound.is_some() {
            return;
        }
        match SoundEngine::start(self.paths.clone()) {
            Ok(sound) => self.sound = Some(sound),
            Err(err) => self.game.notify("Audio unavailable", &err.to_string(), [15, 5], 6.0),
        }
        self.sync_music(true);
    }

    pub fn stop_audio(&mut self) {
        self.sound = None;
    }

    fn full_layout(&self) -> bool {
        self.screen.width >= MIN_COLS && self.screen.height >= MIN_ROWS
    }

    fn single_pane(&self) -> bool {
        (self.screen.width as i32) < NARROW_TAB_THRESHOLD
    }

    fn center_visible(&self) -> bool {
        !self.single_pane() || self.state.narrow_tab == 1
    }

    fn invalidate_pointer(&mut self) {
        self.screen.hits.clear();
        self.state.mouse = Default::default();
        self.state.drag_candidate = None;
        self.state.dragging_god_id = None;
        self.state.active_slider = None;
        self.state.ascend_panning = false;
        self.state.ascend_pan_ready = false;
        self.state.ascend_pending_node = None;
        self.state.tooltip_rect = None;
        self.state.shelf_rows = 1;
    }

    pub fn evaluate_full_status(&self) -> FullStatus {
        let (cw, ch) = (self.gfx.cw, self.gfx.ch);
        let (cols, rows) = (self.screen.width, self.screen.height);
        if !self.gfx.sixel && !self.gfx.kitty {
            return match self.gfx.probe_status {
                ProbeStatus::Pending => FullStatus::Probing,
                ProbeStatus::Complete => FullStatus::UnsupportedProtocol,
            };
        }
        let aspect = if ch > 0 { cw as f64 / ch as f64 } else { 0.0 };
        let valid_cell = cw > 0 && ch > 0 && cw <= 64 && ch <= 128 && (0.25..=1.0).contains(&aspect);
        if !valid_cell {
            return FullStatus::InvalidCellSize { cw, ch };
        }
        let sixel_aligned = (1..=rows.min(6)).any(|n| n * ch % 6 == 0);
        let proto = if self.gfx.sixel && sixel_aligned {
            GfxProtocol::Sixel
        } else if self.gfx.kitty {
            GfxProtocol::Kitty
        } else {
            return FullStatus::SixelBandMismatch { rows, ch };
        };
        let width_px = cols.saturating_mul(cw);
        let height_px = rows.saturating_mul(ch);
        if (width_px as u64).saturating_mul(height_px as u64) > 12_000_000 {
            return FullStatus::ViewportTooLarge { width_px, height_px };
        }
        let (vw, vh) = crate::ui::css::Css::viewport(cols, rows, cw, ch);
        let (min_w, min_h) = crate::ui::css::MIN_VIEWPORT;
        if vw < min_w || vh < min_h {
            return FullStatus::ViewportTooSmall { width_css: vw as usize, height_css: vh as usize };
        }
        FullStatus::Available(proto)
    }

    fn update_graphics(&mut self) {
        let (cw, ch) = (self.gfx.cw, self.gfx.ch);
        let (cols, rows) = (self.screen.width, self.screen.height);
        let aspect = if ch > 0 { cw as f64 / ch as f64 } else { 0.0 };
        let valid_cell = cw > 0 && ch > 0 && cw <= 64 && ch <= 128 && (0.25..=1.0).contains(&aspect);
        self.screen.text_aspect = if valid_cell { aspect } else { 0.5 };

        let full_status = self.evaluate_full_status();
        self.state.full_status = full_status;

        let old_effective = self.state.effective_display;
        let effective = match self.state.preferred_display {
            DisplayMode::Minimal => DisplayMode::Minimal,
            DisplayMode::Classic => DisplayMode::Classic,
            DisplayMode::Full => {
                if full_status.is_available() && self.full_layout() {
                    DisplayMode::Full
                } else {
                    DisplayMode::Classic
                }
            }
        };
        self.state.effective_display = effective;
        self.screen.minimal = effective == DisplayMode::Minimal;

        if effective == DisplayMode::Full {
            if let FullStatus::Available(proto) = full_status {
                self.screen.set_pixel_size(cw, ch, proto);
            }
        } else {
            self.screen.set_pixel_size(0, 0, GfxProtocol::Text);
        }
        if old_effective != effective {
            self.invalidate_pointer();
            if old_effective == DisplayMode::Minimal || effective == DisplayMode::Minimal {
                self.state.crumb_particles.clear();
                self.state.click_particles.clear();
            }
            self.screen.force_full_redraw = true;
        }

        // Shimmers live in the game's window coordinates: CSS px of the
        // viewport in Full mode (`Game.bounds`), device px otherwise.
        let (w, h) = match full::View::of(&self.screen) {
            Some(v) => (v.css.vw, v.css.vh),
            None => ((cols as f64 * cw as f64).max(320.0), (rows as f64 * ch as f64).max(240.0)),
        };
        let sx = w / self.game.window_w.max(1.0);
        let sy = h / self.game.window_h.max(1.0);
        for shimmer in &mut self.game.shimmers {
            shimmer.x *= sx;
            shimmer.y *= sy;
        }
        self.game.window_w = w;
        self.game.window_h = h;
        self.dirty = true;
    }

    pub fn handle_graphics_report(&mut self, report: GraphicsReport) {
        let old_size = (self.gfx.cw, self.gfx.ch);
        if let Some(s) = report.sixel {
            self.gfx.sixel = s;
            // DA1 (\x1b[c) is sent after KITTY_QUERY, so DA1 completion marks the
            // initial probe done while still accepting delayed capability reports later.
            self.gfx.probe_status = ProbeStatus::Complete;
        }
        if let Some(k) = report.kitty {
            self.gfx.kitty = k;
            if k {
                self.gfx.probe_status = ProbeStatus::Complete;
            }
        }
        if let Some(w) = report.width.filter(|&v| v != 0) {
            self.gfx.cw = w as usize;
        }
        if let Some(h) = report.height.filter(|&v| v != 0) {
            self.gfx.ch = h as usize;
        }
        if old_size != (self.gfx.cw, self.gfx.ch) {
            self.invalidate_pointer();
        }
        self.update_graphics();
    }

    pub fn check_probe_timeout(&mut self, now: Instant) -> bool {
        if self.gfx.probe_status != ProbeStatus::Pending {
            return false;
        }
        let Some(started) = self.gfx.probe_started_at else {
            return false;
        };
        if now.saturating_duration_since(started) >= CAPABILITY_PROBE_TIMEOUT {
            self.gfx.probe_status = ProbeStatus::Complete;
            self.update_graphics();
            return true;
        }
        false
    }

    pub fn handle_resize(&mut self, cols: usize, rows: usize) {
        let (cols, rows) = (cols.max(1), rows.max(1));
        if (cols, rows) != (self.screen.width, self.screen.height) {
            if !self.single_pane() && (cols as i32) < NARROW_TAB_THRESHOLD
                && (!self.game.on_menu.is_empty() || self.state.open_minigame.is_some())
            {
                self.state.narrow_tab = 1;
            }
            self.invalidate_pointer();
            self.screen.set_pixel_size(0, 0, GfxProtocol::Text);
            self.screen.resize(cols, rows);
            self.update_graphics();
        }
        // A coalesced shrink and restore can leave the grid size unchanged.
        self.screen.force_full_redraw = true;
        self.dirty = true;
    }

    pub fn is_display_mode_selectable(&self, mode: DisplayMode) -> bool {
        match mode {
            DisplayMode::Minimal | DisplayMode::Classic => true,
            DisplayMode::Full => !self.state.full_status.is_disabled(),
        }
    }

    pub fn active_selector_mode(&self) -> DisplayMode {
        if self.state.preferred_display == DisplayMode::Full
            && self.state.full_status == FullStatus::Probing
        {
            DisplayMode::Full
        } else {
            self.state.effective_display
        }
    }

    pub fn set_display_mode(&mut self, mode: DisplayMode) -> bool {
        if !self.is_display_mode_selectable(mode) {
            return false;
        }
        // Release large Full-mode surfaces on an explicit downgrade, not
        // during the temporary text fallback in a resize or graphics probe.
        if self.state.preferred_display == DisplayMode::Full && mode != DisplayMode::Full {
            self.screen.release_bitmap_caches();
            full::left::release_layers();
        }
        if mode == DisplayMode::Minimal && self.state.preferred_display != mode {
            self.sprites = SpriteAtlas::new(self.paths.clone());
        }
        self.state.preferred_display = mode;
        self.storage.set("tuiDisplay", mode.as_str());
        self.storage.remove("tuiResolution");
        self.screen.force_full_redraw = true;
        self.update_graphics();
        true
    }

    pub fn cycle_display_mode(&mut self) {
        let available: Vec<DisplayMode> = DisplayMode::ALL
            .into_iter()
            .filter(|&m| self.is_display_mode_selectable(m))
            .collect();
        if available.len() <= 1 {
            return;
        }
        let current = self.active_selector_mode();
        let idx = available.iter().position(|&m| m == current).unwrap_or(0);
        let next = available[(idx + 1) % available.len()];
        self.set_display_mode(next);
    }

    pub fn toggle_eco(&mut self) {
        self.state.eco = !self.state.eco;
        self.storage.set("tuiEco", if self.state.eco { "on" } else { "off" });
        self.dirty = true;
    }

    pub fn toggle_update_check(&mut self) {
        self.state.update_check_enabled = !self.state.update_check_enabled;
        self.storage.set(
            "tuiUpdateCheck",
            if self.state.update_check_enabled { "on" } else { "off" },
        );
        self.dirty = true;
    }

    pub fn start_background_update_check(&mut self, manual: bool) {
        if self.state.update_in_progress {
            return;
        }
        if manual {
            if let Some(ver) = self.state.available_update.clone() {
                self.open_update_prompt(&ver);
                return;
            }
        } else {
            if self.opts.headless || self.opts.no_update_check || !self.state.update_check_enabled {
                return;
            }
            let now = now_ms();
            if let Some(last) = self
                .storage
                .get("tuiUpdateCheckAt")
                .and_then(|s| s.parse::<f64>().ok())
            {
                if now - last < updater::CHECK_INTERVAL_MS {
                    return;
                }
            }
        }
        self.storage
            .set("tuiUpdateCheckAt", format!("{:.0}", now_ms()));
        if manual {
            self.game.notify(
                "Checking for updates...",
                &format!("Current version: v{}", updater::CURRENT_VERSION),
                [10, 0],
                3.0,
            );
        }
        let tx = self.update_tx.clone();
        let _ = std::thread::Builder::new()
            .name("cc-update-check".into())
            .spawn(move || match updater::fetch_latest_version() {
                Ok(latest) => {
                    if updater::is_newer(&latest, updater::CURRENT_VERSION) {
                        let _ = tx.send(UpdateEvent::CheckFound {
                            version: latest,
                            manual,
                        });
                    } else {
                        let _ = tx.send(UpdateEvent::CheckUpToDate { latest, manual });
                    }
                }
                Err(error) => {
                    let _ = tx.send(UpdateEvent::CheckFailed { error, manual });
                }
            });
    }

    pub fn open_update_prompt(&mut self, version: &str) {
        let body = format!(
            "<h3>Fresh batch out of the oven!</h3>\
             <div class=\"block\">\
               <b>Cookie Clicker TUI v{version}</b> is now available.<br>\
               <small>Currently running v{}.</small><br><br>\
               Download, verify SHA-256, replace this binary, and restart right back into your bakery?<br>\
               <small>Your bakery is saved automatically before restarting.</small>\
             </div>",
            updater::CURRENT_VERSION
        );
        self.game.open_prompt(
            "UpdateAvailable",
            body,
            vec![
                PromptOption {
                    label: "Update & Restart".into(),
                    action: format!("update:install:{version}"),
                },
                PromptOption {
                    label: "Later".into(),
                    action: "close".into(),
                },
                PromptOption {
                    label: format!("Skip v{version}"),
                    action: format!("update:skip:{version}"),
                },
            ],
            false,
        );
        self.dirty = true;
    }

    fn begin_self_update(&mut self, version: &str) {
        if self.state.update_in_progress {
            return;
        }
        if !self.opts.ephemeral && !self.save_now() {
            self.game.open_prompt(
                "UpdateFailed",
                "<h3>Could not save bakery</h3><div class=\"block\">Aborting update so no cookies are lost. Check write permissions on your save file and try again.</div>".into(),
                vec![PromptOption { label: "OK".into(), action: "close".into() }],
                false,
            );
            return;
        }
        self.state.update_in_progress = true;
        self.updating_version = Some(version.to_string());
        self.game.open_prompt(
            "UpdateProgress",
            format!(
                "<h3>Baking update v{version}...</h3>\
                 <div class=\"block\">\
                   Preparing download...<br><br>\
                   <small>Your bakery has already been saved safely.</small>\
                 </div>"
            ),
            vec![],
            true,
        );
        self.dirty = true;
        let tx = self.update_tx.clone();
        let ver = version.to_string();
        let _ = std::thread::Builder::new()
            .name("cc-update-install".into())
            .spawn(move || {
                let res = updater::download_and_install(&ver, |stage| {
                    let _ = tx.send(UpdateEvent::InstallProgress(stage.to_string()));
                });
                match res {
                    Ok(exe) => {
                        let _ = tx.send(UpdateEvent::InstallDone(exe));
                    }
                    Err(err) => {
                        let _ = tx.send(UpdateEvent::InstallFailed(err));
                    }
                }
            });
    }

    pub fn poll_updater(&mut self) {
        while let Ok(ev) = self.update_rx.try_recv() {
            match ev {
                UpdateEvent::CheckFound { version, manual } => {
                    self.state.available_update = Some(version.clone());
                    let skipped = !manual
                        && self.storage.get("tuiSkippedUpdate") == Some(version.as_str());
                    if !skipped {
                        self.pending_update_prompt = Some(version);
                    }
                    self.dirty = true;
                }
                UpdateEvent::CheckUpToDate { latest, manual } => {
                    if manual {
                        self.game.notify(
                            "Up to date!",
                            &format!(
                                "Cookie Clicker TUI v{} is already the latest batch (v{latest}).",
                                updater::CURRENT_VERSION
                            ),
                            [10, 0],
                            4.0,
                        );
                        self.dirty = true;
                    }
                }
                UpdateEvent::CheckFailed { error, manual } => {
                    if manual {
                        self.game.notify("Update check failed", &error, [15, 5], 5.0);
                        self.dirty = true;
                    }
                }
                UpdateEvent::InstallProgress(stage) => {
                    let ver = self.updating_version.as_deref().unwrap_or("latest");
                    self.game.open_prompt(
                        "UpdateProgress",
                        format!(
                            "<h3>Baking update v{ver}...</h3>\
                             <div class=\"block\">\
                               {stage}<br><br>\
                               <small>Your bakery has already been saved safely.</small>\
                             </div>"
                        ),
                        vec![],
                        true,
                    );
                    self.dirty = true;
                }
                UpdateEvent::InstallDone(exe) => {
                    self.state.update_in_progress = false;
                    self.restart_exe = Some(exe);
                    self.quit_requested = true;
                    self.dirty = true;
                }
                UpdateEvent::InstallFailed(err) => {
                    self.state.update_in_progress = false;
                    self.updating_version = None;
                    self.game.open_prompt(
                        "UpdateFailed",
                        format!(
                            "<h3>Update couldn't finish</h3>\
                             <div class=\"block\">\
                               {err}<br><br>\
                               <small>Your save is intact. You can also download releases at github.com/{}</small>\
                             </div>",
                            updater::REPO
                        ),
                        vec![PromptOption { label: "OK".into(), action: "close".into() }],
                        false,
                    );
                    self.dirty = true;
                }
            }
        }
        if !self.state.update_in_progress
            && !self.game.prompt_on
            && !self.game.on_ascend
            && !self.game.timedout
            && self.state.custom_modal.is_none()
        {
            if let Some(ver) = self.pending_update_prompt.take() {
                self.open_update_prompt(&ver);
            }
        }
    }

    pub fn set_focus(&mut self, focused: bool) {
        if self.focused == focused {
            return;
        }
        self.focused = focused;
        if !focused {
            // A release in another window may never arrive here.
            self.invalidate_pointer();
        }
        self.sync_music(true);
    }

    fn music_paused(&self) -> bool {
        self.state.jukebox_paused || (!self.focused && !self.game.prefs.bg_music)
    }

    pub fn sync_music(&mut self, force: bool) {
        self.music_tick = self.music_tick.wrapping_add(1);
        if !force && self.music_tick % 5 != 0 {
            return;
        }
        let paused = self.music_paused();
        let jb = &mut self.game.jukebox;
        if jb.track_auto {
            let name = if self.game.on_ascend {
                "ascend.mp3"
            } else if self.game.elder_wrath >= 2 {
                "grandmapocalypse.mp3"
            } else {
                "click.mp3"
            };
            jb.on_track = MUSIC_TRACKS.iter().position(|(file, _)| *file == name).unwrap();
        }
        let Some(sound) = &mut self.sound else { return };
        if sound.stopped() {
            self.stop_audio();
            self.game.notify("Audio unavailable", "Could not play audio on the default output device.", [15, 5], 6.0);
            return;
        }
        let volume = (self.game.volume_music / 100.0).powi(2) * 0.65;
        if sound.update_music(MUSIC_TRACKS[jb.on_track].0, volume, jb.track_looped, paused) {
            self.state.jukebox_paused = true;
        }
    }

    pub fn drain_engine_events(&mut self) {
        if self.game.popups.is_empty() && self.game.sounds.is_empty() {
            return;
        }
        let now = now_ms();
        for p in self.game.popups.drain(..) {
            self.state.popups.push(PopupMsg {
                text: p.text,
                x: p.x,
                y: p.y,
                term_x: self.last_click_term.map(|t| t.0),
                term_y: self.last_click_term.map(|t| t.1),
                created_at_ms: now,
                ttl_ms: 3800.0,
            });
            if self.state.popups.len() > 16 {
                self.state.popups.remove(0);
            }
        }
        let Some(sound) = &self.sound else {
            self.game.sounds.clear();
            return;
        };
        for s in self.game.sounds.drain(..) {
            let v_setting = if s.vol < -5.0 {
                self.game.volume_music
            } else {
                self.game.volume
            };
            let eff_vol = if s.vol < -5.0 { s.vol + 10.0 } else { s.vol };
            if v_setting > 0.0 && eff_vol > 0.0 {
                let final_vol = ((eff_vol * v_setting) / 100.0).powi(2);
                sound.play_sfx(s.url, final_vol);
            }
        }
    }

    pub fn tick_logic(&mut self) {
        if !self.game.timedout {
            self.game.logic();
            if !self.opts.ephemeral
                && self.can_access_save()
                && self.game.prefs.autosave
                && self.game.t > 0
                && self.game.t % (self.game.fps as u64 * 60) == 0
            {
                let _ = self.save_now();
            }
        }
        self.drain_engine_events();
        self.sync_music(false);
    }

    pub fn touch_activity(&mut self) {
        self.game.last_activity = now_ms();
    }

    fn post_load_refresh(&mut self) {
        self.state.click_particles.clear();
        self.state.crumb_particles.clear();
        self.state.popups.clear();
        self.state.last_cookie_click_ms = 0.0;
        self.state.minigame_focus.clear();
        self.state.minigame_hits = 0..0;
        self.state.selected_god_id = None;
        self.state.selected_stock_id = 0;
        self.state.last_opened_mg = None;
        self.state.open_minigame = self.game.buildings.iter().enumerate()
            .find(|(id, b)| b.on_minigame && self.game.is_minigame_ready(*id))
            .map(|(id, _)| BUILDINGS[id].name.to_owned());
        self.state.last_ticker.clear();
        self.state.old_ticker.clear();
        self.game.get_new_ticker(true);
        self.game.calculate_gains();
        self.game.refresh_store();
        self.game.rebuild_upgrades();
        self.game.build_ascend_tree();
        self.game.update_special_tabs();
        // Reset cached dioramas so new seed/grandmas render immediately
        self.state.diorama_key = std::array::from_fn(|_| (String::new(), 0, 0));
        self.remind_about_backup();
    }

    fn remind_about_backup(&mut self) {
        const WEEK_MS: f64 = 7.0 * 86_400_000.0;
        if !self.game.prefs.show_backup_warning {
            return;
        }
        let now = self.game.current_time_ms();
        let last = self.storage.get("lastBackupReminder").and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
        if now - last.max(self.game.full_date) >= WEEK_MS {
            self.game.notify("Back up your save!", "Use Export save or Save to file in Options to keep a separate copy.", [25, 7], 8.0);
            self.storage.set("lastBackupReminder", now.to_string());
        }
    }

    // Reincarnation resets the bakery before starting its cosmetic intro.
    pub(crate) fn can_access_save(&self) -> bool {
        !self.game.on_ascend && self.game.ascend_timer == 0
    }

    pub fn save_now(&mut self) -> bool {
        if !self.can_access_save() {
            return false;
        }
        if self.opts.ephemeral {
            return true;
        }
        let data = self.game.write_save(1);
        match save_file_atomic(
            &self.save_path,
            &data,
            self.paths.steam_save_path.as_deref(),
        ) {
            Ok(()) => true,
            Err(e) => {
                self.game.notify("Save Error", &e, [15, 5], 6.0);
                false
            }
        }
    }

    pub fn save_to_file(&mut self, path: &Path) -> Result<String, String> {
        if !self.can_access_save() {
            return Err("Reincarnate before saving.".into());
        }
        check_destination(&self.paths, path)?;
        let data = self.game.write_save(1);
        save_file_atomic(path, &data, self.paths.steam_save_path.as_deref())?;
        if path != self.save_path {
            self.storage.set("lastBackupReminder", self.game.current_time_ms().to_string());
        }
        Ok(path.display().to_string())
    }

    pub fn import_save_str(&mut self, raw: &str) -> bool {
        let trimmed = raw.trim();
        if !self.can_access_save() || trimmed.is_empty() {
            return false;
        }
        if self.game.load_save(trimmed, false).is_ok() {
            self.post_load_refresh();
            self.game.close_prompt();
            self.drain_engine_events();
            true
        } else {
            false
        }
    }

    pub fn import_save_from_file(&mut self, path: &Path) -> Result<bool, String> {
        if !self.can_access_save() {
            return Err("Reincarnate before importing.".into());
        }
        let raw = fs::read_to_string(path).map_err(|e| format!("Could not read file: {e}"))?;
        Ok(self.import_save_str(&raw))
    }

    pub fn import_steam_save(&mut self) -> bool {
        if !self.can_access_save() {
            return false;
        }
        let Some(ref sp) = self.paths.steam_save_path.clone() else {
            return false;
        };
        match fs::read_to_string(sp) {
            Ok(raw) => self.import_save_str(&raw),
            Err(_) => false,
        }
    }

    pub fn switch_language(&mut self, code: &str) -> bool {
        let Some(src) = self.paths.load_asset_text(&format!("loc/{code}.js")) else {
            return false;
        };
        if self.game.loc.load_js_source(code, &src).is_err() {
            return false;
        }
        self.state.lang_code = code.to_string();
        self.storage.set("CookieClickerLang", code);
        self.game.refresh_store();
        self.game.upgrades_to_rebuild = true;
        self.game.close_prompt();
        self.game
            .notify("Language changed", &format!("Switched to {code}"), [0, 0], 4.0);
        true
    }

    pub fn click_big_cookie(&mut self, term_x: i32, term_y: i32) {
        self.click_big_cookie_at(term_x, term_y, self.game.current_time_ms());
    }

    // Paint the first press immediately. While the press animation is
    // active, keep every click but display it on the next simulation tick.
    fn press_cookie(&mut self, x: i32, y: i32, received: f64) {
        let previous = self.state.last_cookie_click_ms;
        self.click_big_cookie_at(x, y, received);
        self.dirty |= self.state.last_cookie_click_ms - previous >= 100.0;
    }

    fn click_big_cookie_at(&mut self, term_x: i32, term_y: i32, now: f64) {
        self.touch_activity();
        self.last_click_term = Some((term_x, term_y));
        let gained = self.game.click_cookie(None, now);
        self.drain_engine_events();
        self.last_click_term = None;
        if gained > 0.0 {
            self.state.last_cookie_click_ms = now;
            if self.game.prefs.numbers {
                // REAL `main.js:4787`: centered `+Beautify(amount, 1)` floating straight up (`xd=0`)
                let jx = (self.effects_rng.next_f64() - 0.5) * 0.8;
                let jy = (self.effects_rng.next_f64() - 0.5) * 0.5 - 0.4;
                self.state.click_particles.push(ClickParticle {
                    text: format!("+{}", fmt(&self.game, gained, 1)),
                    x: Some(term_x as f64 + jx),
                    y: Some(term_y as f64 + jy),
                    vx: 0.0,
                    created_at_ms: now,
                });
                if self.state.click_particles.len() > 24 {
                    self.state.click_particles.remove(0);
                }
            }
            if self.game.prefs.particles && !self.screen.minimal {
                // REAL `main.js:4785, 5979-5988`: pop a real rotating cookie icon from `[10, 0]` + owned cookie upgrades
                let pool = crate::ui::helpers::cookie_icons(&self.game, &mut self.state.cookie_icons);
                let mut icon = pool[(self.effects_rng.next_f64() * pool.len() as f64) as usize % pool.len()].map(usize::from);
                if self.game.bakery_name.eq_ignore_ascii_case("ortiel")
                    || self.effects_rng.next_f64() < 0.0001
                {
                    icon = [17, 5];
                }
                let vx = (self.effects_rng.next_f64() * 4.0 - 2.0) * 0.65;
                let vy = -(self.effects_rng.next_f64() * 1.4 + 1.1);
                let scale = 0.75 + self.effects_rng.next_f64() * 0.5;
                let angle = self.effects_rng.next_f64() * std::f64::consts::TAU;
                self.state.crumb_particles.push(CrumbParticle {
                    x: term_x as f64,
                    y: term_y as f64,
                    vx,
                    vy,
                    ch: 'o',
                    icon,
                    scale,
                    angle,
                    created_at_ms: now,
                });
                if self.state.crumb_particles.len() > 36 {
                    let excess = self.state.crumb_particles.len() - 36;
                    self.state.crumb_particles.drain(0..excess);
                }
            }
        }
    }

    pub fn save_and_quit(&mut self) {
        if self.can_access_save() && !self.save_now() {
            self.dirty = true;
            return;
        }
        self.quit_requested = true;
    }

    /* ========================================================================
       LAYOUT & RENDER PIPELINE
       ======================================================================== */

    pub fn compute_layout(&self) -> Layout {
        if let Some(v) = full::View::of(&self.screen) {
            return v.cell_layout();
        }
        let w = (self.screen.width as i32).max(1);
        let h = (self.screen.height as i32).max(1);
        if self.single_pane() {
            // Ultra-narrow terminal: full-width single-pane view beneath a 1-row tab bar
            let pane = PanelRect { x: 0, y: 1.min(h - 1), w, h: (h - 1).max(1) };
            return Layout {
                left: pane,
                left_beam_x: -1,
                mid: pane,
                right_beam_x: -1,
                right: pane,
            };
        }
        let beam_w = if !self.screen.minimal && w >= 90 { 2 } else { 1 };
        let avail = (w - beam_w * 2).max(3);
        let (left_w, right_w) = if w < 75 {
            // Compact 3-column layout: all 3 Cookie Clicker panes remain live & resizable down to 36 cols!
            let lw = (avail * 30 / 100).clamp(10, (avail - 20).max(10));
            let rw = (avail * 35 / 100).clamp(11, (avail - lw - 10).max(1));
            (lw, rw)
        } else if self.screen.minimal {
            let lw = (w * 28 / 100).clamp(24, 38);
            let sw = (w / 3).clamp(25, 44);
            let rw = sw.min((avail - lw - 24).max(1));
            (lw, rw)
        } else {
            let (crate_w, _) = crate::ui::menu_style::crate_size(&self.screen);
            let shelf = (5 * crate_w + 1).max(25);
            let lw = (w * 3 / 10).max(24);
            let sw = ((w * 36 + 50) / 100).clamp(25, shelf);
            let rw = sw.min((avail - lw - 24).max(1));
            (lw, rw)
        };
        let mid_w = (avail - left_w - right_w).max(1);
        let right_x = left_w + beam_w + mid_w + beam_w;
        Layout {
            left: PanelRect { x: 0, y: 0, w: left_w, h },
            left_beam_x: left_w,
            mid: PanelRect { x: left_w + beam_w, y: 0, w: mid_w, h },
            right_beam_x: left_w + beam_w + mid_w,
            right: PanelRect { x: right_x, y: 0, w: (w - right_x).max(1), h },
        }
    }

    pub fn render_to_buffer(&mut self) {
        self.screen.css_filters = self.game.prefs.filters;
        self.screen.clear(THEME.bg_deep, THEME.text);
        self.state.minigame_hits = 0..0;
        if !self.full_layout() {
            self.dirty = false;
            return;
        }
        self.state.cookie_dunked = false;

        if let Some(v) = full::View::of(&self.screen) {
            full::render(&mut self.screen, &mut self.state, &self.game, &mut self.sprites, &v);
            if !self.game.on_ascend && self.game.ascend_timer == 0 {
                render_choice_selector(&mut self.screen, &mut self.state, &self.game, &mut self.sprites);
            }
        } else if self.game.on_ascend || self.game.ascend_timer > 0 {
            render_ascension_screen(&mut self.screen, &mut self.state, &self.game, &mut self.sprites);
        } else if self.single_pane() {
            // Ultra-narrow responsive single-pane mode: 1-row switcher bar + active pane full-width
            let w = self.screen.width as i32;
            let lay = self.compute_layout();
            let labels = if w >= 24 { ["Cookie", "Empire", "Store"] }
                else if w >= 18 { ["Bake", "Main", "Store"] }
                else { ["B", "M", "S"] };
            let tab_w = (w / 3).max(1);
            for (idx, lbl) in labels.iter().enumerate() {
                let tx = idx as i32 * tab_w;
                let tw = if idx == 2 { (w - tx).max(1) } else { tab_w };
                let active = self.state.narrow_tab == idx as u8;
                let bg = if active { THEME.bg_active } else { THEME.bg_panel };
                let fg = if active { THEME.gold } else { THEME.text_muted };
                self.screen.fill_rect(tx, 0, tw, 1, ' ', fg, Some(bg), 0);
                self.screen.draw_centered(tx, 0, tw, lbl, fg, Some(bg), if active { ATTR_BOLD } else { 0 });
                let mut th = HitRegion::new(format!("narrowTab-{idx}"), tx, 0, tw, 1, 80);
                th.on_click = Some(HitAction::NarrowTab(idx as u8));
                self.screen.add_hit(th);
            }
            match self.state.narrow_tab {
                1 => render_middle_panel(
                    &mut self.screen,
                    &mut self.state,
                    &self.game,
                    &mut self.sprites,
                    lay.mid,
                    render_minigame,
                ),
                2 => render_right_panel(
                    &mut self.screen,
                    &mut self.state,
                    &self.game,
                    &mut self.sprites,
                    lay.right,
                ),
                _ => render_left_panel(
                    &mut self.screen,
                    &mut self.state,
                    &self.game,
                    &mut self.sprites,
                    lay.left,
                ),
            }
            render_choice_selector(&mut self.screen, &mut self.state, &self.game, &mut self.sprites);
        } else {
            let lay = self.compute_layout();
            let beam_w = (lay.mid.x - lay.left_beam_x).max(1);
            render_left_panel(&mut self.screen, &mut self.state, &self.game, &mut self.sprites, lay.left);
            render_middle_panel(
                &mut self.screen,
                &mut self.state,
                &self.game,
                &mut self.sprites,
                lay.mid,
                render_minigame,
            );
            for x in [lay.left_beam_x, lay.right_beam_x] {
                if self.screen.minimal {
                    self.screen.draw_v_line(x, 0, lay.left.h, THEME.border_bright, Some(THEME.bg_deep), '│');
                } else {
                    self.screen.draw_real_wood_beam_v(&mut self.sprites, x, 0, beam_w, lay.left.h);
                }
            }
            render_right_panel(&mut self.screen, &mut self.state, &self.game, &mut self.sprites, lay.right);
            render_choice_selector(&mut self.screen, &mut self.state, &self.game, &mut self.sprites);
        }
        if self.state.cookie_dunked && !self.game.has_achiev("Cookie-dunker") {
            self.game.win("Cookie-dunker");
            self.drain_engine_events();
        }

        render_notifications(&mut self.screen, &self.state, &self.game, &mut self.sprites);
        if !self.game.on_ascend && self.game.ascend_timer == 0 {
            render_shimmers(&mut self.screen, &self.state, &self.game, &mut self.sprites);
            if let Some(v) = full::View::of(&self.screen) {
                full::overlays::popups::render(&mut self.screen, &self.state, &self.game, &mut self.sprites, &v);
            } else {
                render_popups(&mut self.screen, &self.state, &self.game);
            }
        }
        render_drag_ghost(&mut self.screen, &self.state, &mut self.sprites);
        render_sesame_panel(&mut self.screen, &self.state, &self.game, &mut self.sprites);

        if self.game.timedout
            || self.game.prompt_on
            || self.state.custom_modal.is_some()
            || self.state.show_help
        {
            self.state.drag_candidate = None;
            self.state.active_slider = None;
            self.state.dragging_god_id = None;
            self.screen.hits.clear();
            self.screen.dim_backdrop();
        }
        render_sleep_overlay(&mut self.screen, &self.state, &self.game, &mut self.sprites);
        render_game_prompt(&mut self.screen, &mut self.state, &mut self.game, &mut self.sprites);
        if self.state.custom_modal.is_some() {
            self.screen.hits.clear();
        }
        render_custom_modal(&mut self.screen, &self.state, &mut self.sprites);
        if self.state.show_help {
            self.screen.hits.clear();
        }
        if self.state.minigame_hits.is_empty() || self.game.prompt_on || self.state.custom_modal.is_some()
            || self.state.show_help || self.game.timedout
        {
            self.state.minigame_hits = 0..0;
            self.state.minigame_focus.clear();
        }
        render_help_overlay(&mut self.screen, &mut self.state, &mut self.sprites);
        if self.state.dragging_god_id.is_none() && !self.state.ascend_panning {
            render_tooltip(&mut self.screen, &mut self.state, &self.game, &mut self.sprites);
        }
        self.screen.end_frame();
        self.dirty = false;
    }

    /* ========================================================================
       MOUSE & KEYBOARD DISPATCH
       ======================================================================== */

    pub fn handle_mouse(&mut self, ev: MouseEvent) {
        self.handle_mouse_at(ev, self.game.current_time_ms());
    }

    pub fn handle_mouse_at(&mut self, ev: MouseEvent, received: f64) {
        if !self.full_layout() {
            return;
        }
        // The first click can be delivered in the same batch as a resize.
        if self.screen.hits.regions.is_empty() && matches!(ev.kind, MouseKind::Down | MouseKind::WheelUp | MouseKind::WheelDown) {
            self.render_to_buffer();
        }
        self.touch_activity();
        if !self.state.minigame_focus.is_empty() {
            self.state.minigame_focus.clear();
            self.dirty = true;
        }
        self.state.mouse.x = ev.x;
        self.state.mouse.y = ev.y;

        match ev.kind {
            MouseKind::WheelUp | MouseKind::WheelDown => {
                self.dirty = true;
                let dir = if ev.kind == MouseKind::WheelUp { -1 } else { 1 };
                if let Some(act) = self
                    .screen
                    .hits
                    .hit_test(ev.x, ev.y, |r| r.on_wheel.is_some())
                    .and_then(|r| r.on_wheel.clone())
                {
                    self.dispatch_wheel(act, dir, ev.x, ev.y, received);
                }
            }
            MouseKind::Down => {
                self.state.active_slider = None;
                self.game.mouse_x = (ev.x as f64 + 0.5) * self.game.window_w / self.screen.width as f64;
                self.game.mouse_y = (ev.y as f64 + 0.5) * self.game.window_h / self.screen.height as f64;
                self.state.drag_candidate = None;
                self.state.ascend_panning = false;
                self.state.ascend_pan_ready = false;
                self.state.ascend_pending_node = None;
                self.state.mouse.down = true;
                self.state.mouse.cookie_down = false;
                self.state.mouse.drag_x = ev.x;
                self.state.mouse.drag_y = ev.y;

                if ev.button == 0 {
                    let top = self
                        .screen
                        .hits
                        .hit_test(ev.x, ev.y, |r| {
                            r.on_click.is_some() || r.drag_god.is_some() || r.id == "ascendCanvasPan"
                        });
                    if matches!(top.and_then(|h| h.on_click.as_ref()), Some(HitAction::ClickBigCookie)) {
                        self.state.mouse.cookie_down = true;
                        self.press_cookie(ev.x, ev.y, received);
                        return;
                    }
                    self.dirty = true;
                    if let Some(t) = top {
                        self.state.ascend_pan_ready =
                            t.id == "ascendCanvasPan" || t.id.starts_with("heavenlyNode-");
                        if let Some(gid) = t.drag_god {
                            self.state.drag_candidate = Some(DragCandidate {
                                god_id: gid,
                                hit_id: t.id.clone(),
                                from_slot: t.id.starts_with("pantheonSlot-"),
                                x: ev.x,
                                y: ev.y,
                                active: false,
                            });
                            return;
                        }
                    }

                    let hit = top.filter(|h| h.on_click.is_some()).or_else(|| {
                        self.screen.hits.hit_test(ev.x, ev.y, |r| r.on_click.is_some())
                    });
                    if self.state.ascend_pan_ready {
                        if let Some(h) = hit {
                            if let Some(HitAction::AscendClickNode(uid)) = h.on_click {
                                self.state.ascend_pending_node = Some((h.id.clone(), uid));
                                return;
                            }
                        }
                        return;
                    }
                    if let Some(h) = hit {
                        if let Some(HitAction::SlideVolume { start_x, len, music }) = h.on_slide {
                            self.state.active_slider = Some(SliderTarget { start_x, len, music });
                        }
                        if let Some(act) = h.on_click.clone() {
                            self.dispatch_action(act, ev.x, ev.y, ev.shift, ev.ctrl);
                        }
                    }
                } else {
                    self.dirty = true;
                    if ev.button != 2 {
                        return;
                    }
                    if let Some(act) = self
                        .screen
                        .hits
                        .hit_test(ev.x, ev.y, |r| r.on_right_click.is_some())
                        .and_then(|r| r.on_right_click.clone())
                    {
                        self.dispatch_action(act, ev.x, ev.y, ev.shift, ev.ctrl);
                    }
                }
            }
            MouseKind::Drag => {
                self.dirty = true;
                if let Some(sl) = self.state.active_slider {
                    let pct = ((ev.x - sl.start_x) as f64 * 100.0 / (sl.len - 1).max(1) as f64)
                        .round()
                        .clamp(0.0, 100.0);
                    if sl.music {
                        self.game.volume_music = pct;
                        self.sync_music(true);
                    } else {
                        self.game.volume = pct;
                    }
                    return;
                }
                if let Some(ref mut dc) = self.state.drag_candidate {
                    if !dc.active && ((ev.x - dc.x).abs() >= 1 || (ev.y - dc.y).abs() >= 1) {
                        dc.active = true;
                        self.state.dragging_god_id = Some(dc.god_id);
                        self.state.selected_god_id = Some(dc.god_id);
                    }
                    if dc.active {
                        return;
                    }
                }
                if self.state.mouse.down
                    && self.state.ascend_pan_ready
                    && self.game.on_ascend
                    && self.state.ascend_view != "list"
                    && !self.game.prompt_on
                {
                    self.state.ascend_panning = true;
                    self.state.ascend_pending_node = None;
                    let dx = (ev.x - self.state.mouse.drag_x) as f64;
                    let dy = (ev.y - self.state.mouse.drag_y) as f64;
                    let z = self.state.ascend_cam.zoom.max(0.1);
                    // World units per cell: CSS px in Full mode, so the tree tracks the cursor.
                    let (ux, uy) = full::View::of(&self.screen)
                        .map_or((0.085, 0.044), |v| (v.css.zoom / v.css.cw, v.css.zoom / v.css.ch));
                    self.state.ascend_cam.x -= dx / (ux * z);
                    self.state.ascend_cam.y -= dy / (uy * z);
                    self.state.mouse.drag_x = ev.x;
                    self.state.mouse.drag_y = ev.y;
                }
            }
            MouseKind::Up => {
                // A quick release at the same spot doesn't change the pressed
                // appearance. A long hold, pointer move or other control does.
                let mouse = &mut self.state.mouse;
                self.dirty |= !mouse.cookie_down
                    || (ev.x, ev.y) != (mouse.drag_x, mouse.drag_y)
                    || received - self.state.last_cookie_click_ms >= 100.0;
                mouse.cookie_down = false;
                mouse.down = false;
                self.state.active_slider = None;
                let pending = self.state.ascend_pending_node.take();
                self.state.ascend_pan_ready = false;
                self.state.ascend_panning = false;
                if let Some((nid, uid)) = pending {
                    let same = self
                        .screen
                        .hits
                        .hit_test(ev.x, ev.y, |r| r.on_click.is_some())
                        .map(|r| r.id == nid)
                        .unwrap_or(false);
                    if same {
                        self.dispatch_action(HitAction::AscendClickNode(uid), ev.x, ev.y, ev.shift, ev.ctrl);
                        self.dirty = true;
                    }
                }
                if let Some(dc) = self.state.drag_candidate.take() {
                    if !dc.active {
                        if let Some(h) = self
                            .screen
                            .hits
                            .hit_test(ev.x, ev.y, |r| r.on_click.is_some())
                            .cloned()
                        {
                            if h.id == dc.hit_id {
                                if let Some(act) = h.on_click {
                                    self.dispatch_action(act, dc.x, dc.y, ev.shift, ev.ctrl);
                                    self.dirty = true;
                                }
                            }
                        }
                    } else {
                        let drop_slot = self
                            .screen
                            .hits
                            .hit_test(ev.x, ev.y, |r| r.drop_slot.is_some())
                            .and_then(|r| r.drop_slot);
                        if let Some(s) = drop_slot {
                            self.game.pantheon_place_god(dc.god_id, s as i32);
                            self.state.selected_god_id = None;
                            self.drain_engine_events();
                        } else if dc.from_slot {
                            self.game.pantheon_place_god(dc.god_id, -1);
                            self.state.selected_god_id = None;
                            self.drain_engine_events();
                        }
                        self.state.dragging_god_id = None;
                        self.dirty = true;
                        return;
                    }
                }
                self.state.dragging_god_id = None;
            }
            MouseKind::Move => {
                if !self.running {
                    self.dirty = true;
                }
            }
        }
    }

    fn dispatch_wheel(&mut self, act: WheelAction, dir: i32, x: i32, y: i32, received: f64) {
        match act {
            WheelAction::BigCookieTriggerFinger => {
                if self.game.ascension_mode == 2 {
                    self.click_big_cookie_at(x, y, received);
                }
            }
            WheelAction::Scroll { key, step, max } => {
                if key == "__prompt__" {
                    let cur = self.state.prompt_input.scroll as i64;
                    self.state.prompt_input.scroll = (cur + (dir * step) as i64).clamp(0, max as i64) as usize;
                } else {
                    self.state.scroll_by(&key, dir * step, max);
                }
            }
            WheelAction::Volume { music } => {
                if music {
                    self.game.volume_music = (self.game.volume_music - dir as f64 * 5.0).clamp(0.0, 100.0);
                    self.sync_music(true);
                } else {
                    self.game.volume = (self.game.volume - dir as f64 * 5.0).clamp(0.0, 100.0);
                }
            }
            WheelAction::AscendZoom => {
                let old = self.state.ascend_cam.zoom;
                let factor = if dir < 0 { 1.18 } else { 1.0 / 1.18 };
                self.state.ascend_cam.zoom = (old * factor).clamp(0.35, 2.5);
                let k = 1.0 / old - 1.0 / self.state.ascend_cam.zoom;
                if let Some(v) = full::View::of(&self.screen) {
                    // Keep the CSS px under the pointer fixed around the screen center.
                    let mx = (x as f64 + 0.5) * v.css.cw / v.css.zoom - v.css.vw / 2.0;
                    let my = (y as f64 + 0.5) * v.css.ch / v.css.zoom - v.css.vh / 2.0;
                    self.state.ascend_cam.x += mx * k;
                    self.state.ascend_cam.y += my * k;
                } else {
                    let w = self.screen.width as f64;
                    let h = (self.screen.height as f64 - 4.0).max(4.0);
                    self.state.ascend_cam.x += (x as f64 - w / 2.0) * k / 0.085;
                    self.state.ascend_cam.y += (y as f64 - 3.0 - h / 2.0) * k / 0.044;
                }
            }
        }
    }

    pub fn dispatch_action(&mut self, act: HitAction, click_x: i32, click_y: i32, shift: bool, ctrl: bool) {
        if !self.can_access_save() && matches!(
            act,
            HitAction::SaveNow | HitAction::ExportSave | HitAction::ImportSave
                | HitAction::OpenSaveFileModal | HitAction::OpenLoadFileModal
                | HitAction::ImportSteamSave | HitAction::ExportCopyClip
                | HitAction::ExportSaveFile | HitAction::ImportPasteClip
                | HitAction::ImportLoadFile | HitAction::ImportSteamFromPrompt
                | HitAction::ImportSaveSubmit
        ) {
            return;
        }
        self.last_click_term = Some((click_x, click_y));
        match act {
            HitAction::Noop => {}
            HitAction::ClickBigCookie => {
                self.click_big_cookie(click_x, click_y);
                return;
            }
            HitAction::OpenRenameBakery => self.open_name_bakery_prompt(),
            HitAction::ClickWrinkler(id) => {
                if ctrl && id < self.game.wrinklers.len() {
                    self.game.wrinklers[id].hp = 0.0;
                }
                self.game.click_wrinkler(id);
            }
            HitAction::ToggleSpecialTab(tab) => {
                if self.game.special_tab == tab {
                    self.game.special_tab.clear();
                } else {
                    self.game.special_tab = tab;
                }
            }
            HitAction::CloseSpecialTab => self.game.special_tab.clear(),
            HitAction::UpgradeSanta => {
                self.game.upgrade_santa();
            }
            HitAction::UpgradeDragon => {
                self.game.upgrade_dragon();
            }
            HitAction::SelectDragonAura(slot) => {
                self.game.selecting_dragon_aura = if slot == 0 {
                    self.game.dragon_aura
                } else {
                    self.game.dragon_aura2
                };
                self.game.open_prompt(
                    "PickDragonAura",
                    "<h3>Select Dragon Aura</h3>".into(),
                    vec![PromptOption {
                        label: "Confirm".into(),
                        action: format!("aura:{slot}"),
                    }],
                    false,
                );
            }
            HitAction::ClickSpecialPic => {
                self.game.click_special_pic();
            }
            HitAction::ShowMenu(m) => {
                if self.center_visible() && self.game.on_menu == m {
                    self.game.on_menu.clear();
                } else {
                    self.game.on_menu = m;
                    if self.single_pane() {
                        self.state.narrow_tab = 1;
                    }
                }
            }
            HitAction::OpenAscendPrompt => {
                self.open_ascend_prompt();
            }
            HitAction::ClickTicker => {
                self.game.click_ticker();
            }
            HitAction::ClickLump => {
                self.game.click_lump();
            }
            HitAction::WinElfGrandma => {
                self.game.win("Baby it's old outside");
            }
            HitAction::MuteBuilding(bid, muted) => {
                if bid < self.game.buildings.len() {
                    self.game.buildings[bid].muted = muted;
                }
            }
            HitAction::LevelUpBuilding(bid) => {
                if self.game.prefs.ask_lumps && self.game.lumps >= (self.game.buildings[bid].level + 1) as f64 {
                    let cost = self.game.buildings[bid].level + 1;
                    let bname = BUILDINGS[bid].name;
                    self.game.open_prompt(
                        "SpendLump",
                        format!("<h3>Spend sugar lumps</h3>Spend <b>{cost}</b> sugar lump{} to level up <b>{bname}</b> to Lv.{}?", if cost == 1 { "" } else { "s" }, cost),
                        vec![
                            PromptOption { label: "Yes".into(), action: format!("levelUp:{bid}") },
                            PromptOption { label: "No".into(), action: "close".into() },
                        ],
                        false,
                    );
                } else {
                    self.game.level_up_building(bid, false);
                }
            }
            HitAction::ToggleMinigame(name) => {
                self.state.minigame_focus.clear();
                self.state.minigame_hits = 0..0;
                if let Some(bid) = BUILDINGS.iter().position(|b| b.name == name) {
                    if self.state.open_minigame.as_deref() == Some(name.as_str()) {
                        self.state.open_minigame = None;
                        self.game.buildings[bid].on_minigame = false;
                    } else {
                        for b in &mut self.game.buildings {
                            b.on_minigame = false;
                        }
                        self.state.open_minigame = Some(name);
                        self.game.buildings[bid].on_minigame = true;
                    }
                }
            }
            HitAction::CloseMinigame => {
                self.state.open_minigame = None;
                self.state.minigame_focus.clear();
                self.state.minigame_hits = 0..0;
                for b in &mut self.game.buildings {
                    b.on_minigame = false;
                }
            }
            HitAction::OpenCustomizeYou => {
                self.game.open_prompt("CustomizeYou", "<h3>Customize Your Clones</h3>".into(), vec![], false);
            }
            HitAction::OptionsJump(anchor) => {
                self.state.options_jump = anchor.clone();
                if let Some(&(_, row_idx)) = self.state.options_anchors.iter().find(|(id, _)| *id == anchor) {
                    self.state.scroll_set("options", row_idx);
                }
            }
            HitAction::TogglePref(k) => {
                if crate::ui::state::unavailable_pref(&k, self.state.effective_display).is_some() {
                    return;
                }
                let p = &mut self.game.prefs;
                match k.as_str() {
                    "particles" => {
                        p.particles = !p.particles;
                        if !p.particles { self.state.crumb_particles.clear(); }
                    }
                    "numbers" => {
                        p.numbers = !p.numbers;
                        if !p.numbers { self.state.click_particles.clear(); }
                    }
                    "autosave" => p.autosave = !p.autosave,
                    "milk" => p.milk = !p.milk,
                    "fancy" => p.fancy = !p.fancy,
                    "warn" => p.warn = !p.warn,
                    "cursors" => p.cursors = !p.cursors,
                    "format" => {
                        p.format = !p.format;
                        self.game.refresh_store();
                        self.game.upgrades_to_rebuild = true;
                    }
                    "notifs" => p.notifs = !p.notifs,
                    "wobbly" => p.wobbly = !p.wobbly,
                    "monospace" => p.monospace = !p.monospace,
                    "cookiesound" => p.cookiesound = !p.cookiesound,
                    "crates" => p.crates = !p.crates,
                    "showBackupWarning" => p.show_backup_warning = !p.show_backup_warning,
                    "extraButtons" => p.extra_buttons = !p.extra_buttons,
                    "askLumps" => p.ask_lumps = !p.ask_lumps,
                    "bgMusic" => {
                        p.bg_music = !p.bg_music;
                        self.sync_music(true);
                    }
                    "notScary" => p.not_scary = !p.not_scary,
                    "filters" => p.filters = !p.filters,
                    _ => {}
                }
            }
            HitAction::SetDisplayMode(mode) => {
                self.set_display_mode(mode);
            }
            HitAction::ToggleEco => self.toggle_eco(),
            HitAction::AdjustVolume(d) => {
                self.game.volume = (self.game.volume + d as f64).clamp(0.0, 100.0);
            }
            HitAction::AdjustVolumeMusic(d) => {
                self.game.volume_music = (self.game.volume_music + d as f64).clamp(0.0, 100.0);
                self.sync_music(true);
            }
            HitAction::SlideVolume { start_x, len, music } => {
                let pct = ((click_x - start_x) as f64 * 100.0 / (len - 1).max(1) as f64)
                    .round()
                    .clamp(0.0, 100.0);
                if music {
                    self.game.volume_music = pct;
                    self.sync_music(true);
                } else {
                    self.game.volume = pct;
                }
            }
            HitAction::SaveNow => {
                if self.save_now() {
                    let p = self.save_path.display().to_string();
                    self.game.notify("Game saved", &format!("Saved to {p}"), [16, 5], 3.0);
                }
            }
            HitAction::SaveAndQuit => self.save_and_quit(),
            HitAction::ExportSave => self.open_export_save_prompt(),
            HitAction::ImportSave => self.open_import_save_prompt(),
            HitAction::OpenSaveFileModal => {
                let p = self.save_path.display().to_string();
                let cur = p.chars().count();
                self.state.custom_modal = Some(CustomModalState {
                    mode: "saveFile".into(),
                    title: "Save to File (.txt / .cki)".into(),
                    hint: String::new(),
                    value: p,
                    cursor: cur,
                    error: String::new(),
                });
            }
            HitAction::OpenLoadFileModal => {
                let p = self
                    .paths
                    .steam_save_path
                    .as_ref()
                    .unwrap_or(&self.save_path)
                    .display()
                    .to_string();
                let cur = p.chars().count();
                self.state.custom_modal = Some(CustomModalState {
                    mode: "loadFile".into(),
                    title: "Load Real Cookie Clicker Save File (.txt / .cki)".into(),
                    hint: String::new(),
                    value: p,
                    cursor: cur,
                    error: String::new(),
                });
            }
            HitAction::ImportSteamSave => {
                if self.import_steam_save() {
                    let b = self.game.bakery_name.clone();
                    self.game.notify(
                        "Steam Save Imported!",
                        &format!("Loaded {b}'s bakery (read-only copy)."),
                        [16, 5],
                        5.0,
                    );
                }
            }
            HitAction::ShowLangSelection => {
                self.game.open_prompt("ChangeLanguage", "<h3>Change Language</h3>".into(), vec![], false);
            }
            HitAction::CheckModData => {
                self.game.open_prompt("ModData", "<h3>Mod Save Data</h3>".into(), vec![], false);
            }
            HitAction::CheckForUpdates => self.start_background_update_check(true),
            HitAction::ToggleUpdateCheck => self.toggle_update_check(),
            HitAction::ToggleHelp => {
                self.state.show_help = !self.state.show_help;
            }
            HitAction::ScrollHelp(d) => {
                self.state.scroll_by("help", d, 200);
            }
            HitAction::HelpClose => {
                self.state.show_help = false;
                self.state.scroll_set("help", 0);
            }
            HitAction::TriggerHardReset => {
                self.game.open_prompt(
                    "WipeSave",
                    "<h3>Wipe save</h3>Do you REALLY want to wipe your save?<br><small>You will lose your progress, your achievements, and your prestige!</small>".into(),
                    vec![
                        PromptOption { label: "Yes!".into(), action: "wipe2".into() },
                        PromptOption { label: "No".into(), action: "close".into() },
                    ],
                    false,
                );
            }
            HitAction::OpenGiftSend => {
                self.game.open_prompt("GiftSend", "<h3>Send a gift</h3>".into(), vec![], false);
            }
            HitAction::OpenGiftRedeem => {
                self.game.open_prompt("GiftRedeem", "<h3>Redeem a gift</h3>".into(), vec![], false);
            }
            HitAction::SpawnSesameGolden => {
                self.game.spawn_shimmer("golden", "", None, false, false);
            }
            HitAction::ToggleSesamePanel => {
                self.state.show_sesame = !self.state.show_sesame;
            }
            HitAction::StatsTab(tab) => {
                self.state.stats_tab = tab;
                self.state.scroll_set("stats", 0);
                self.state.stats_selected_key = None;
                self.state.stats_selected_id = None;
            }
            HitAction::StatsFilter(is_upg, f) => {
                if is_upg {
                    self.state.stats_upg_filter = f;
                } else {
                    self.state.stats_ach_filter = f;
                }
                self.state.scroll_set("stats", 0);
                self.state.stats_selected_key = None;
                self.state.stats_selected_id = None;
            }
            HitAction::ClickTinyCookie => {
                self.game.click_tiny_cookie();
            }
            HitAction::ClickAchievCrate(aid) => {
                self.state.stats_selected_key = Some(format!("achievs:{aid}"));
                self.state.stats_selected_id = Some(aid);
                if cookie_engine::data::ACHIEVEMENTS[aid].name == "Here you go" {
                    self.game.win("Here you go");
                }
            }
            HitAction::ClickUpgradeCrate(uid) => {
                self.state.stats_selected_key = Some(format!("upgrades:{uid}"));
                self.state.stats_selected_id = Some(uid);
                if self.game.has("Neuromancy")
                    || (self.game.sesame && UPGRADES[uid].pool == cookie_engine::data::Pool::Debug)
                {
                    self.game.toggle_upgrade_cheat(uid);
                }
            }
            HitAction::InfoJump(pos) => {
                self.state.scroll_set("info", pos);
            }
            HitAction::WinOldenDays => {
                self.game.win("Olden days");
            }
            HitAction::StoreBuyAll => {
                self.game.store_buy_all();
            }
            HitAction::ToggleShelfExpand(which) => match which.as_str() {
                "switches" => self.state.switches_expanded = !self.state.switches_expanded,
                "vault" => self.state.vault_expanded = !self.state.vault_expanded,
                "upgrades" => self.state.upgrades_expanded = !self.state.upgrades_expanded,
                _ => {}
            },
            HitAction::ToggleCompactStore => {
                self.state.compact_store = !self.state.compact_store;
            }
            HitAction::StoreBulk(id) => {
                self.game.store_bulk_button(id);
            }
            HitAction::ClickUpgradeStore(uid) => {
                let u = &UPGRADES[uid];
                if shift {
                    if self.game.has("Inspired checklist") && !matches!(u.pool, cookie_engine::data::Pool::Toggle | cookie_engine::data::Pool::Tech) {
                        self.game.toggle_vault(uid);
                    }
                } else if uid == 452
                    && self.game.prefs.ask_lumps
                    && self.game.upgrade_can_buy(uid)
                    && !self.game.upgrades[uid].bought
                {
                    self.game.open_prompt(
                        "SpendLump",
                        "<h3>Spend sugar lumps</h3>Do you want to spend <b>1 sugar lump</b> to trigger <b>Sugar frenzy</b> (CpS x3 for 1 hour)?".into(),
                        vec![
                            PromptOption { label: "Yes".into(), action: "lump:sugarFrenzy".into() },
                            PromptOption { label: "No".into(), action: "close".into() },
                        ],
                        false,
                    );
                } else if self.game.buy_upgrade(uid, false) && self.game.choice_selector_on == uid as i32 {
                    self.state.scroll_set("choiceSel", 0);
                }
            }
            HitAction::BuyBuilding(bid) => {
                let saved_bulk = self.game.buy_bulk;
                if shift {
                    self.game.buy_bulk = 100;
                } else if ctrl {
                    self.game.buy_bulk = 10;
                }
                if self.game.buy_mode == 1 {
                    self.game.buy_building(bid, Some(self.game.buy_bulk));
                } else {
                    self.game.sell_building(bid, Some(self.game.buy_bulk));
                }
                self.game.buy_bulk = saved_bulk;
                self.game.refresh_store();
            }
            HitAction::SellBuilding(bid) => {
                if self.game.buildings[bid].amount > 0 {
                    let amt = if shift { 100 } else if ctrl { 10 } else { 1 };
                    self.game.sell_building(bid, Some(amt));
                    self.game.refresh_store();
                }
            }
            HitAction::ToggleMinigameExpand => {
                self.state.minigame_expanded = !self.state.minigame_expanded;
            }
            HitAction::GardenClickTile(px, py) => {
                self.game.garden_click_tile(px, py, shift);
            }
            HitAction::GardenClickSeed(pid) => {
                if shift && ctrl {
                    self.game.garden_harvest_all(Some(pid), true, false);
                } else if self.game.garden.seed_selected == pid as i32 {
                    self.game.garden.seed_selected = -1;
                } else {
                    self.game.garden.seed_selected = pid as i32;
                }
            }
            HitAction::GardenSwitchSoil(sid) => {
                self.game.garden_switch_soil(sid);
            }
            HitAction::GardenToggleFreeze => {
                self.game.garden_toggle_freeze();
            }
            HitAction::GardenHarvestAll => {
                self.game.garden_harvest_all(None, ctrl && shift, ctrl && shift);
            }
            HitAction::GardenRefillLump => {
                if self.game.prefs.ask_lumps && self.game.can_refill_lump() {
                    self.game.open_prompt(
                        "SpendLump",
                        "<h3>Spend sugar lumps</h3>Spend <b>1 sugar lump</b> to instantly finish the next Garden tick (with 3x spread &amp; mutation)?".into(),
                        vec![
                            PromptOption { label: "Yes".into(), action: "lump:garden".into() },
                            PromptOption { label: "No".into(), action: "close".into() },
                        ],
                        false,
                    );
                } else {
                    self.game.garden_refill_lump();
                }
            }
            HitAction::GardenAskConvert => {
                self.game.open_prompt(
                    "SacrificeGarden",
                    "<h3>Sacrifice garden</h3>Do you REALLY want to sacrifice your garden to the sugar hornets?<br>You will lose all your crops and seed logs (except Baker's wheat), and gain <b>10 sugar lumps</b> + permanent bonuses!".into(),
                    vec![
                        PromptOption { label: "Yes!".into(), action: "gardenConvert".into() },
                        PromptOption { label: "No".into(), action: "close".into() },
                    ],
                    false,
                );
            }
            HitAction::MarketChartMode => {
                self.game.market.graph_lines = if self.game.market.graph_lines != 0 { 0 } else { 1 };
            }
            HitAction::MarketGraphCols => {
                self.game.market.graph_cols = if self.game.market.graph_cols != 0 { 0 } else { 1 };
            }
            HitAction::MarketShowAll => {
                for gd in &mut self.game.market.goods {
                    gd.hidden = false;
                }
            }
            HitAction::MarketUpgradeOffice => {
                self.game.market_upgrade_office();
            }
            HitAction::MarketBuyBroker => {
                self.game.market_buy_broker();
            }
            HitAction::MarketTakeLoan(lid) => {
                self.game.market_take_loan(lid);
            }
            HitAction::MarketSelectGood(gid) => {
                self.state.selected_stock_id = gid;
            }
            HitAction::MarketToggleHide(gid) => {
                if shift {
                    let all_others_hidden = self
                        .game
                        .market
                        .goods
                        .iter()
                        .enumerate()
                        .filter(|(_, gd)| gd.active)
                        .all(|(id, gd)| id == gid || gd.hidden);
                    for (id, gd) in self.game.market.goods.iter_mut().enumerate() {
                        if gd.active {
                            gd.hidden = if id == gid { false } else { !all_others_hidden };
                        }
                    }
                } else if gid < self.game.market.goods.len() {
                    self.game.market.goods[gid].hidden = !self.game.market.goods[gid].hidden;
                }
            }
            HitAction::MarketTrade(gid, n) => {
                self.state.selected_stock_id = gid;
                if n > 0 {
                    self.game.market_buy_good(gid, n as u32);
                } else {
                    self.game.market_sell_good(gid, (-n) as u32);
                }
            }
            HitAction::PantheonClickGod(gid) => {
                if self.state.selected_god_id == Some(gid) {
                    self.state.selected_god_id = None;
                } else {
                    self.state.selected_god_id = Some(gid);
                }
            }
            HitAction::PantheonClickSlot(s) => {
                if let Some(sel) = self.state.selected_god_id.take() {
                    self.game.pantheon_place_god(sel, s as i32);
                } else {
                    let gid = self.game.pantheon.slot[s];
                    if gid >= 0 {
                        self.game.pantheon_place_god(gid as usize, -1);
                    }
                }
            }
            HitAction::PantheonUnslot(gid) => {
                self.game.pantheon_place_god(gid, -1);
                self.state.selected_god_id = None;
            }
            HitAction::PantheonRefillLump => {
                if self.game.prefs.ask_lumps && self.game.pantheon.swaps < 3 && self.game.can_refill_lump() {
                    self.game.open_prompt(
                        "SpendLump",
                        "<h3>Spend sugar lumps</h3>Spend <b>1 sugar lump</b> to refill all <b>3 worship swaps</b>?".into(),
                        vec![
                            PromptOption { label: "Yes".into(), action: "lump:pantheon".into() },
                            PromptOption { label: "No".into(), action: "close".into() },
                        ],
                        false,
                    );
                } else {
                    self.game.pantheon_refill_lump();
                }
            }
            HitAction::GrimoireCastSpell(sid) => {
                self.game.grimoire_cast_spell(sid, None, None, false);
            }
            HitAction::GrimoireRefillLump => {
                if self.game.prefs.ask_lumps && self.game.grimoire.magic < self.game.grimoire.magic_m && self.game.can_refill_lump() {
                    self.game.open_prompt(
                        "SpendLump",
                        "<h3>Spend sugar lumps</h3>Spend <b>1 sugar lump</b> to refill <b>+100 Magic</b>?".into(),
                        vec![
                            PromptOption { label: "Yes".into(), action: "lump:grimoire".into() },
                            PromptOption { label: "No".into(), action: "close".into() },
                        ],
                        false,
                    );
                } else {
                    self.game.grimoire_refill_lump();
                }
            }
            HitAction::AscendToggleView => {
                self.state.ascend_view = if self.state.ascend_view == "list" {
                    "map".into()
                } else {
                    "list".into()
                };
            }
            HitAction::AscendRefocus => {
                self.state.ascend_cam.x = 0.0;
                self.state.ascend_cam.y = 0.0;
                self.state.ascend_cam.zoom = 1.0;
            }
            HitAction::AscendZoom(mult) => {
                self.state.ascend_cam.zoom = (self.state.ascend_cam.zoom * mult).clamp(0.35, 2.5);
            }
            HitAction::AscendListFilter(f) => {
                self.state.ascend_list_filter = f;
                self.state.scroll_set("ascendList", 0);
            }
            HitAction::AscendPickChallenge => {
                self.game.open_prompt("PickChallengeMode", "<h3>Select Challenge Mode</h3>".into(), vec![], false);
            }
            HitAction::AscendReincarnate => {
                self.open_reincarnate_prompt();
            }
            HitAction::AscendClickNode(uid) => {
                if self.game.upgrades[uid].bought {
                    if let Some(rest) = UPGRADES[uid].name.strip_prefix("Permanent upgrade slot ") {
                        let slot = match rest {
                            "I" => Some(0),
                            "II" => Some(1),
                            "III" => Some(2),
                            "IV" => Some(3),
                            "V" => Some(4),
                            _ => None,
                        };
                        if let Some(si) = slot {
                            self.game.selecting_permanent_upgrade = self.game.permanent_upgrades[si];
                            self.game.open_prompt(
                                "PickPermaUpgrade",
                                "<h3>Permanent Upgrade Slot</h3>".into(),
                                vec![PromptOption {
                                    label: "Confirm".into(),
                                    action: format!("perma:{si}"),
                                }],
                                false,
                            );
                        }
                    }
                } else {
                    self.game.purchase_heavenly_upgrade(uid);
                }
            }
            HitAction::ClickShimmer(id) => {
                self.game.pop_shimmer(id);
            }
            HitAction::CloseNote(id) => {
                self.game.close_note(id);
            }
            HitAction::CloseAllNotes => {
                self.game.close_notes();
            }
            HitAction::ResumeSleep => {
                self.game.resume_from_timeout();
            }
            HitAction::CloseChoiceSelector => self.game.close_choice_selector(),
            HitAction::ChoicePick(uid, cid) => {
                let uname = UPGRADES.get(uid).map(|u| u.name).unwrap_or("");
                match uname {
                    "Milk selector" => self.game.milk_type = cid.max(0) as usize,
                    "Background selector" => self.game.bg_type = cid.max(0) as usize,
                    "Golden cookie sound selector" => {
                        self.game.chime_type = cid.max(0) as usize;
                        self.game.play_golden_cookie_chime();
                    }
                    _ => {}
                }
                self.game.choice_selector_on = -1;
            }
            HitAction::JukeboxTrackDelta(delta) => {
                self.game.jukebox.track_auto = false;
                self.state.jukebox_paused = false;
                let n = MUSIC_TRACKS.len() as i32;
                self.game.jukebox.on_track = (self.game.jukebox.on_track as i32 + delta).rem_euclid(n) as usize;
                self.sync_music(true);
            }
            HitAction::JukeboxTogglePause => {
                self.state.jukebox_paused = !self.state.jukebox_paused;
                self.sync_music(true);
            }
            HitAction::JukeboxToggleAuto => {
                self.game.jukebox.track_auto = !self.game.jukebox.track_auto;
                self.sync_music(true);
            }
            HitAction::JukeboxToggleLoop => {
                self.game.jukebox.track_looped = !self.game.jukebox.track_looped;
                self.sync_music(true);
            }
            HitAction::JukeboxSetSound(idx) => {
                let n = JUKEBOX_SOUNDS.len() as i32;
                let clamped = idx.rem_euclid(n) as usize;
                self.game.jukebox.on_sound = clamped;
                self.game.play_sound(&format!("snd/{}.mp3", JUKEBOX_SOUNDS[clamped]), 1.0);
            }
            HitAction::JukeboxRandomSound => {
                let pick = self.effects_rng.next_usize(JUKEBOX_SOUNDS.len());
                self.game.jukebox.on_sound = pick;
                self.game.play_sound(&format!("snd/{}.mp3", JUKEBOX_SOUNDS[pick]), 1.0);
            }
            HitAction::ClosePrompt => {
                self.game.close_prompt();
            }
            HitAction::PromptOption(idx) => {
                let opt = self
                    .game
                    .active_prompt
                    .as_ref()
                    .and_then(|p| p.options.get(idx))
                    .cloned();
                let pid = self
                    .game
                    .active_prompt
                    .as_ref()
                    .map(|p| p.id.clone())
                    .unwrap_or_default();
                if let Some(opt) = opt {
                    self.execute_prompt_option(&pid, &opt.action);
                } else {
                    self.game.close_prompt();
                }
            }
            HitAction::NameBakeryConfirm => {
                let val = self.state.prompt_input.value.clone();
                if !val.trim().is_empty() {
                    self.game.bakery_name_set(&val);
                    self.game.win("What's in a name");
                }
                self.game.close_prompt();
            }
            HitAction::NameBakeryRandom => {
                let r = random_bakery_name(&mut self.game.rng);
                self.state.prompt_input.cursor = r.chars().count();
                self.state.prompt_input.value = r;
            }
            HitAction::ExportCopyClip => self.copy_prompt_value("Save string copied to clipboard.", [16, 5]),
            HitAction::ExportSaveFile => {
                self.game.close_prompt();
                self.dispatch_action(HitAction::OpenSaveFileModal, click_x, click_y, shift, ctrl);
            }
            HitAction::ImportPasteClip => {
                let clip = read_from_clipboard();
                if !clip.is_empty() {
                    self.state.prompt_input.cursor = clip.chars().count();
                    self.state.prompt_input.value = clip;
                    self.state.prompt_input.error.clear();
                } else {
                    self.state.prompt_input.error =
                        "Clipboard empty (try pasting directly into terminal).".into();
                }
            }
            HitAction::ImportLoadFile => {
                self.game.close_prompt();
                self.dispatch_action(HitAction::OpenLoadFileModal, click_x, click_y, shift, ctrl);
            }
            HitAction::ImportSteamFromPrompt => {
                if self.import_steam_save() {
                    let b = self.game.bakery_name.clone();
                    self.game
                        .notify("Steam Save Loaded!", &format!("{b}'s bakery imported."), [16, 5], 4.0);
                }
            }
            HitAction::ImportSaveSubmit => {
                let val = self.state.prompt_input.value.clone();
                if self.import_save_str(&val) {
                    let b = self.game.bakery_name.clone();
                    self.game
                        .notify("Save Loaded!", &format!("Welcome back, {b}!"), [16, 5], 4.0);
                } else {
                    self.state.prompt_input.error = "Invalid Cookie Clicker save code!".into();
                }
            }
            HitAction::AscendConfirm => {
                self.game.close_prompt();
                self.game.ascend(true);
            }
            HitAction::GiftSendField(f) => {
                self.state.prompt_input.field = f;
                let len = if f == 1 {
                    self.state.prompt_input.message.chars().count()
                } else {
                    self.state.prompt_input.amount.chars().count()
                };
                self.state.prompt_input.cursor = len;
            }
            HitAction::GiftBoxStep(d) => {
                let n = GIFT_BOX_DESIGNS.len() as i32;
                self.state.prompt_input.box_idx = ((self.state.prompt_input.box_idx as i32 + d).rem_euclid(n)) as usize;
            }
            HitAction::GiftSendWrap => {
                let amt: u64 = self.state.prompt_input.amount.trim().parse().unwrap_or(1).clamp(1, 1000);
                let msg = self.state.prompt_input.message.clone();
                let bidx = self.state.prompt_input.box_idx;
                match self.game.wrap_gift(amt, &msg, bidx) {
                    Ok(code) => {
                        self.game.open_prompt("GiftSendReady", code, vec![], false);
                    }
                    Err(e) => {
                        self.state.prompt_input.error = e.to_string();
                    }
                }
            }
            HitAction::GiftCopyCode => self.copy_prompt_value("Gift code copied to clipboard.", [34, 6]),
            HitAction::GiftRedeemPaste => {
                let clip = read_from_clipboard();
                if !clip.is_empty() {
                    self.state.prompt_input.cursor = clip.chars().count();
                    self.state.prompt_input.value = clip;
                    self.validate_gift_redeem();
                }
            }
            HitAction::GiftRedeemSubmit => {
                let code = self.state.prompt_input.value.clone();
                match self.game.redeem_gift(&code) {
                    Ok(gift) => {
                        let msg = if gift.message.is_empty() {
                            format!("<h3>Gift Redeemed!</h3>You received <b>{}</b> cookies!", fmt(&self.game, gift.cookies as f64, 0))
                        } else {
                            format!("<h3>Gift Redeemed!</h3>You received <b>{}</b> cookies!<div class=\"line\"></div><q>{}</q>", fmt(&self.game, gift.cookies as f64, 0), gift.message)
                        };
                        self.game.open_prompt("GiftRedeemed", msg, vec![PromptOption { label: "Awesome!".into(), action: "close".into() }], false);
                    }
                    Err(e) => {
                        self.state.prompt_input.error = e.to_string();
                    }
                }
            }
            HitAction::ModDelete(mk) => {
                self.game.mod_save_data.remove(&mk);
            }
            HitAction::ModDeleteAll => {
                self.game.mod_save_data.clear();
            }
            HitAction::PermaPick(uid, _) => self.game.selecting_permanent_upgrade = uid as i32,
            HitAction::PermaClear(_) => self.game.selecting_permanent_upgrade = -1,
            HitAction::PermaConfirm(slot) => self.confirm_permanent_upgrade(slot),
            HitAction::AuraPick(id, slot) => {
                self.game.selecting_dragon_aura = id;
                let _ = slot;
            }
            HitAction::AuraConfirm(slot) => {
                let pick = self.game.selecting_dragon_aura;
                self.game.set_dragon_aura(pick, slot);
                self.game.close_prompt();
            }
            HitAction::ChallengeModePick(m) => {
                self.game.next_ascension_mode = m;
            }
            HitAction::LangPick(code) => {
                self.switch_language(&code);
            }
            HitAction::YouGeneStep(idx, delta) => {
                if idx < 7 {
                    let len = YOU_GENE_LENS[idx] as i32;
                    let cur = self.game.you_customizer.genes[idx];
                    self.game.you_customizer.genes[idx] = (cur + delta).rem_euclid(len);
                }
            }
            HitAction::YouRandomize => {
                for i in 0..7 {
                    let len = YOU_GENE_LENS[i] as f64;
                    self.game.you_customizer.genes[i] = (self.game.rng.next_f64() * len).floor() as i32;
                }
            }
            HitAction::YouExport => {
                let code = self.game.you_customizer.save();
                self.game.open_prompt(
                    "YouExport",
                    format!("<h3>Export Clone Genes</h3>Your clone gene code: <b>{code}</b>"),
                    vec![PromptOption { label: "Done".into(), action: "close".into() }],
                    false,
                );
            }
            HitAction::YouImport => {
                self.game.open_prompt(
                    "YouImport",
                    "<h3>Import Clone Genes</h3>Enter 7 comma-separated gene numbers:".into(),
                    vec![
                        PromptOption { label: "Load".into(), action: "youImport".into() },
                        PromptOption { label: "Cancel".into(), action: "close".into() },
                    ],
                    false,
                );
            }
            HitAction::YouCopyGenes => self.copy_prompt_value("Clone genes copied to clipboard.", [0, 0]),
            HitAction::CustomModalConfirm => self.execute_custom_modal(),
            HitAction::CustomModalCancel => self.state.custom_modal = None,
            HitAction::CustomModalUseSteam => {
                if let (Some(ref mut m), Some(ref sp)) = (&mut self.state.custom_modal, &self.paths.steam_save_path) {
                    let s = sp.display().to_string();
                    m.cursor = s.chars().count();
                    m.value = s;
                    m.error.clear();
                }
            }
            HitAction::NarrowTab(tab) => {
                self.state.narrow_tab = tab.min(2);
            }
            HitAction::SesameTab(t) => self.state.sesame_tab = t,
            HitAction::SesameClose => self.state.show_sesame = false,
            HitAction::SesameAction(key) => self.execute_sesame_action(&key),
        }
        self.drain_engine_events();
        self.last_click_term = None;
    }

    fn copy_prompt_value(&mut self, message: &str, icon: [u16; 2]) {
        if copy_to_clipboard(&self.state.prompt_input.value) {
            if self.game.active_prompt.as_ref().is_some_and(|prompt| prompt.id == "ExportSave") {
                self.storage.set("lastBackupReminder", self.game.current_time_ms().to_string());
            }
            self.game.notify("Copied!", message, icon, 3.0);
        } else {
            self.game.notify("Clipboard not confirmed", "Check your clipboard or copy the text manually.", icon, 5.0);
        }
    }

    fn confirm_permanent_upgrade(&mut self, slot: usize) {
        self.game.put_upgrade_in_permanent_slot(self.game.selecting_permanent_upgrade, slot);
        self.game.build_ascend_tree();
        self.game.close_prompt();
    }

    fn execute_prompt_option(&mut self, pid: &str, action: &str) {
        if action == "close" {
            self.game.close_prompt();
        } else if let Some(slot) = action.strip_prefix("perma:").and_then(|s| s.parse().ok()) {
            self.confirm_permanent_upgrade(slot);
        } else if action == "ascend" || (pid == "Ascend" && action != "cancel") {
            self.game.close_prompt();
            self.game.ascend(true);
        } else if action == "reincarnate" || (pid == "Reincarnate" && action != "cancel") {
            self.game.close_prompt();
            self.game.reincarnate(true);
            self.state.open_minigame = None;
            self.state.selected_god_id = None;
        } else if action == "wipe2" {
            self.game.open_prompt(
                "ReallyWipeSave",
                "<h3>Really wipe save?</h3>Are you 100% sure you want to permanently erase your bakery?".into(),
                vec![
                    PromptOption { label: "Yes, wipe it!".into(), action: "wipeFinal".into() },
                    PromptOption { label: "Cancel".into(), action: "close".into() },
                ],
                false,
            );
        } else if action == "wipeFinal" {
            self.game.hard_reset_execute();
            self.game.close_prompt();
            self.post_load_refresh();
        } else if action == "gardenConvert" {
            self.game.garden_convert();
            self.game.close_prompt();
        } else if action == "youImport" {
            let v = self.state.prompt_input.value.clone();
            self.game.you_customizer.load(&v);
            self.game.close_prompt();
        } else if action == "quit" {
            self.game.close_prompt();
            self.save_and_quit();
        } else if let Some(slot_s) = action.strip_prefix("aura:") {
            if let Ok(slot) = slot_s.parse::<usize>() {
                let pick = self.game.selecting_dragon_aura;
                self.game.set_dragon_aura(pick, slot);
            }
            self.game.close_prompt();
        } else if let Some(lump_kind) = action.strip_prefix("lump:") {
            match lump_kind {
                "sugarFrenzy" => {
                    self.game.buy_upgrade(452, false);
                }
                "garden" => {
                    self.game.garden_refill_lump();
                }
                "pantheon" => {
                    self.game.pantheon_refill_lump();
                }
                "grimoire" => {
                    self.game.grimoire_refill_lump();
                }
                _ => {}
            }
            self.game.close_prompt();
        } else if let Some(bid_s) = action.strip_prefix("levelUp:") {
            if let Ok(bid) = bid_s.parse::<usize>() {
                self.game.level_up_building(bid, false);
            }
            self.game.close_prompt();
        } else if let Some(ver) = action.strip_prefix("update:install:") {
            let ver = ver.to_string();
            self.begin_self_update(&ver);
        } else if let Some(ver) = action.strip_prefix("update:skip:") {
            self.storage.set("tuiSkippedUpdate", ver);
            self.game.close_prompt();
            self.game.notify(
                "Update skipped",
                &format!("Won't remind you again for v{ver}. Check anytime in Options."),
                [10, 0],
                4.0,
            );
        } else {
            self.game.close_prompt();
        }
    }

    fn execute_sesame_action(&mut self, key: &str) {
        if let Some(force) = key.strip_prefix("force:") {
            self.game.spawn_shimmer("golden", force, None, false, false);
            return;
        }
        match key {
            "gc" => { self.game.spawn_shimmer("golden", "", None, false, false); }
            "wrath" => { self.game.spawn_shimmer("golden", "", Some(true), false, false); }
            "reindeer" => { self.game.spawn_shimmer("reindeer", "", None, false, false); }
            "wrinkler" => { self.game.spawn_wrinkler(None); }
            "popWrinklers" => { self.game.pop_all_wrinklers(); }
            "ascend" => { self.game.ascend(true); }
            "x10" => {
                self.game.cookies = (self.game.cookies * 10.0).max(10.0);
                self.game.cookies_earned = (self.game.cookies_earned * 10.0).max(10.0);
            }
            "d10" => {
                self.game.cookies /= 10.0;
                self.game.cookies_earned /= 10.0;
            }
            "x1000" => {
                self.game.cookies = (self.game.cookies * 1000.0).max(1000.0);
                self.game.cookies_earned = (self.game.cookies_earned * 1000.0).max(1000.0);
            }
            "d1000" => {
                self.game.cookies /= 1000.0;
                self.game.cookies_earned /= 1000.0;
            }
            "buy100" => {
                for bid in 0..BUILDINGS.len() {
                    self.game.get_free_building(bid, 100);
                }
            }
            "sell100" => {
                for bid in 0..BUILDINGS.len() {
                    self.game.sell_building(bid, Some(100));
                }
            }
            "lumps10" => self.game.gain_lumps(10.0),
            "lumps1k" => self.game.gain_lumps(1000.0),
            "resetLevels" => {
                for b in &mut self.game.buildings {
                    b.level = 0;
                    b.on_minigame = false;
                }
                self.game.recalculate_gains = true;
            }
            "hc1k" => {
                let target = self.game.heavenly_chips.max(1.0) * 1000.0;
                self.game.cookies_reset += how_many_cookies_reset(target);
                self.game.earn_heavenly_chips(0.0, true);
                self.game.recalculate_gains = true;
            }
            "ruin" => self.game.ruin_the_fun(true),
            "allDebugs" => self.game.get_all_debugs(),
            "noUpgrades" => self.game.set_all_upgrades(false),
            "allUpgrades" => self.game.set_all_upgrades(true),
            "noAchievs" => self.game.set_all_achievs(false),
            "allAchievs" => self.game.set_all_achievs(true),
            "resetSpecials" => {
                self.game.santa_level = 0;
                self.game.dragon_level = 0;
            }
            "maxSpecials" => self.game.max_specials(),
            "resetRefills" => self.game.lump_refill = 0.0,
            "reseed" => self.game.seed = make_seed(&mut self.game.rng),
            "maxHeralds" => {
                self.game.heralds = 100.0;
                self.game.recalculate_gains = true;
            }
            "mgLv10" => {
                for bid in [2, 5, 6, 7] {
                    if self.game.buildings[bid].level < 10 {
                        self.game.buildings[bid].level = 10;
                    }
                }
                self.game.recalculate_gains = true;
            }
            "wipe" => self.game.sesame_reset(),
            _ => {}
        }
        self.game.calculate_gains();
        self.game.refresh_store();
        self.game.rebuild_upgrades();
    }

    fn execute_custom_modal(&mut self) {
        let Some(m) = self.state.custom_modal.clone() else {
            return;
        };
        let path_str = m.value.trim().to_string();
        if path_str.is_empty() {
            if let Some(ref mut cm) = self.state.custom_modal {
                cm.error = "Please enter a file path.".into();
            }
            return;
        }
        let path = PathBuf::from(&path_str);
        if m.mode == "saveFile" {
            match self.save_to_file(&path) {
                Ok(saved) => {
                    self.game.notify("Saved to File!", &saved, [16, 5], 5.0);
                    self.state.custom_modal = None;
                }
                Err(e) => {
                    if let Some(ref mut cm) = self.state.custom_modal {
                        cm.error = e;
                    }
                }
            }
        } else {
            match self.import_save_from_file(&path) {
                Ok(true) => {
                    let b = self.game.bakery_name.clone();
                    self.game
                        .notify("Loaded from File!", &format!("Loaded {b}'s bakery."), [16, 5], 5.0);
                    self.state.custom_modal = None;
                }
                Ok(false) => {
                    if let Some(ref mut cm) = self.state.custom_modal {
                        cm.error = "File is not a valid Cookie Clicker save!".into();
                    }
                }
                Err(e) => {
                    if let Some(ref mut cm) = self.state.custom_modal {
                        cm.error = e;
                    }
                }
            }
        }
    }

    fn open_name_bakery_prompt(&mut self) {
        self.game.open_prompt(
            "NameBakery",
            "<h3>Name your bakery</h3>What should your bakery's name be?".into(),
            vec![],
            false,
        );
    }

    fn open_export_save_prompt(&mut self) {
        self.game.open_prompt(
            "ExportSave",
            "<h3>Export save</h3>Copy this text and keep it somewhere safe!".into(),
            vec![PromptOption { label: "All done!".into(), action: "close".into() }],
            false,
        );
    }

    fn open_import_save_prompt(&mut self) {
        self.game.open_prompt(
            "ImportSave",
            "<h3>Import save</h3>Please paste in the code that was given to you on save export.".into(),
            vec![],
            false,
        );
    }

    fn open_ascend_prompt(&mut self) {
        let total = self.game.cookies_reset + self.game.cookies_earned;
        let new_prestige = cookie_engine::gains::how_much_prestige(total).floor().max(0.0);
        let gain = (new_prestige - self.game.prestige).max(0.0);
        let body = if gain > 0.0 {
            format!(
                "<h3>Ascend</h3>Do you REALLY want to ascend?<br>You will lose your progress and start over from scratch, keeping your achievements, sugar lumps, and heavenly upgrades.<br><br>You will gain <b>+{}</b> prestige level{} and heavenly chip{}!",
                fmt(&self.game, gain, 0),
                if gain == 1.0 { "" } else { "s" },
                if gain == 1.0 { "" } else { "s" },
            )
        } else {
            "<h3>Ascend</h3>Do you REALLY want to ascend?<br>You will lose your progress and start over from scratch.<br><br><small>You have not baked enough cookies to gain any new prestige levels yet.</small>".into()
        };
        self.game.open_prompt(
            "Ascend",
            body,
            vec![
                PromptOption { label: "Ascend!".into(), action: "ascend".into() },
                PromptOption { label: "Cancel".into(), action: "close".into() },
            ],
            false,
        );
    }

    fn open_reincarnate_prompt(&mut self) {
        self.game.open_prompt(
            "Reincarnate",
            "<h3>Reincarnate</h3>Are you ready to return to the mortal world with your newly-acquired heavenly upgrades?".into(),
            vec![
                PromptOption { label: "Yes!".into(), action: "reincarnate".into() },
                PromptOption { label: "Cancel".into(), action: "close".into() },
            ],
            false,
        );
    }

    fn validate_gift_redeem(&mut self) {
        let code = self.state.prompt_input.value.trim().to_string();
        if code.is_empty() {
            self.state.prompt_input.error.clear();
            return;
        }
        match self.game.decode_gift_code(&code) {
            Ok(_) => self.state.prompt_input.error.clear(),
            Err(e) => self.state.prompt_input.error = e.to_string(),
        }
    }

    /* ========================================================================
       TEXT INPUT & KEYBOARD HANDLING
       ======================================================================== */

    fn has_active_text_input(&self) -> bool {
        if self.state.custom_modal.is_some() {
            return true;
        }
        self.game.prompt_on && self.game.active_prompt.is_some() && self.state.prompt_input.editable
    }

    fn edit_active_text_insert(&mut self, s: &str) {
        if let Some(ref mut m) = self.state.custom_modal {
            insert_at_char(&mut m.value, &mut m.cursor, s);
            m.error.clear();
            return;
        }
        let pid = self.game.active_prompt.as_ref().map(|p| p.id.as_str()).unwrap_or("");
        if pid == "GiftSend" {
            if self.state.prompt_input.field == 1 {
                insert_at_char(&mut self.state.prompt_input.message, &mut self.state.prompt_input.cursor, s);
                self.state.prompt_input.message = self.state.prompt_input.message.chars().take(100).collect();
                self.state.prompt_input.cursor = self.state.prompt_input.cursor.min(self.state.prompt_input.message.chars().count());
            } else {
                let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
                insert_at_char(&mut self.state.prompt_input.amount, &mut self.state.prompt_input.cursor, &digits);
                self.state.prompt_input.amount = self.state.prompt_input.amount.chars().take(4).collect();
                self.state.prompt_input.cursor = self.state.prompt_input.cursor.min(self.state.prompt_input.amount.chars().count());
            }
            self.state.prompt_input.error.clear();
            return;
        }
        insert_at_char(&mut self.state.prompt_input.value, &mut self.state.prompt_input.cursor, s);
        self.state.prompt_input.error.clear();
        if pid == "GiftRedeem" {
            self.validate_gift_redeem();
        }
    }

    pub fn handle_paste(&mut self, text: &str) {
        self.touch_activity();
        let cleaned: String = text.chars().filter(|&c| c != '\r' && c != '\n').collect();
        let trimmed = cleaned.trim();
        if self.has_active_text_input() && !trimmed.is_empty() {
            self.edit_active_text_insert(trimmed);
            self.dirty = true;
        }
    }

    fn scroll_active_panel(&mut self, delta: i32) {
        if self.game.prompt_on {
            let cur = self.state.prompt_input.scroll as i64;
            self.state.prompt_input.scroll = (cur + delta as i64).max(0) as usize;
            return;
        }
        if self.game.choice_selector_on >= 0 {
            let uid = self.game.choice_selector_on as usize;
            let key = if UPGRADES.get(uid).map(|u| u.name) == Some("Jukebox") {
                "jukebox"
            } else {
                "choiceSel"
            };
            self.state.scroll_by(key, delta, 1000);
            return;
        }
        if self.game.on_ascend && self.state.ascend_view == "list" {
            self.state.scroll_by("ascendList", delta, 1000);
            return;
        }
        if !self.center_visible() {
            if self.state.narrow_tab == 2 {
                self.state.scroll_by("buildings", delta, 100);
            }
            return;
        }
        if self.state.effective_display == DisplayMode::Full && !self.game.on_menu.is_empty() {
            // Full-mode menus scroll in CSS px (40px per arrow step, as Chrome);
            // the menu clamps to its content height when drawn.
            let key = match self.game.on_menu.as_str() {
                "prefs" => "options",
                "stats" => "stats",
                _ => "info",
            };
            self.state.scroll_by(key, delta.saturating_mul(40), 4_000_000);
            return;
        }
        match self.game.on_menu.as_str() {
            "prefs" => self.state.scroll_by("options", delta, 1000),
            "stats" => self.state.scroll_by("stats", delta, 1000),
            "log" => self.state.scroll_by("info", delta, 10000),
            _ => match self.state.open_minigame.as_deref() {
                Some("Bank") => self.state.scroll_by("market", delta, 100),
                Some("Farm") => self.state.scroll_by("gardenSeeds", delta, 100),
                Some("Temple") => self.state.scroll_by("pantheon", delta, 100),
                Some("Wizard tower") => self.state.scroll_by("grimoire", delta, 100),
                _ => {
                    let lay = self.compute_layout();
                    if crate::ui::full::View::of(&self.screen).is_some() && lay.mid.contains(self.state.mouse.x, self.state.mouse.y) {
                        crate::ui::full::middle::scroll_by_keys(&mut self.state, delta);
                    } else if self.single_pane() || lay.mid.contains(self.state.mouse.x, self.state.mouse.y) {
                        self.state.scroll_by("centerBuildings", delta, 100);
                    } else if full::View::of(&self.screen).is_some() {
                        // Full mode scrolls the store in CSS px, 40px per line like
                        // Chrome; the store clamps it to its content.
                        self.state.scroll_by("buildings", delta.saturating_mul(40), 1_000_000);
                    } else {
                        self.state.scroll_by("buildings", delta, 100);
                    }
                }
            },
        }
    }

    fn toggle_minigame_by_index(&mut self, idx: usize) {
        const BIDS: [usize; 4] = [2, 5, 6, 7];
        const LABELS: [&str; 4] = ["Garden", "Stock Market", "Pantheon", "Grimoire"];
        let bid = BIDS[idx];
        if self.game.ascension_mode == 1 {
            self.game.notify("Minigame Disabled", "Minigames are disabled in Born Again challenge mode.", [16, 5], 3.0);
            return;
        }
        if !self.game.is_minigame_ready(bid) {
            let bname = BUILDINGS[bid].name;
            self.game.notify(
                &format!("{} Locked", LABELS[idx]),
                &format!("Upgrade {bname} to Level 1 with a Sugar Lump to unlock {}.", LABELS[idx]),
                [29, 14],
                3.0,
            );
            return;
        }
        let name = BUILDINGS[bid].name;
        let hidden = !self.center_visible() || !self.game.on_menu.is_empty();
        self.game.on_menu.clear();
        if self.single_pane() {
            self.state.narrow_tab = 1;
        }
        if !hidden || self.state.open_minigame.as_deref() != Some(name) {
            self.dispatch_action(HitAction::ToggleMinigame(name.into()), 0, 0, false, false);
        }
    }

    // Cycle only the controls drawn by the activity. Keep their IDs rather than
    // coordinates: scrolling and changes in the window size move the same target.
    fn cycle_minigame_focus(&mut self, backwards: bool) {
        if self.state.minigame_hits.is_empty() || self.screen.hits.regions.is_empty() {
            self.render_to_buffer();
        }
        let hits = &self.screen.hits.regions[self.state.minigame_hits.clone()];
        let current = hits.iter().position(|hit| hit.id == self.state.minigame_focus);
        let next = if backwards {
            let (before, after) = hits.split_at(current.unwrap_or(hits.len()));
            before.iter().rev().chain(after.iter().rev()).find(|hit| hit.on_click.is_some())
        } else {
            let (before, after) = hits.split_at(current.map_or(0, |i| i + 1));
            after.iter().chain(before).find(|hit| hit.on_click.is_some())
        };
        if let Some(hit) = next {
            self.state.minigame_focus.clone_from(&hit.id);
        }
        self.dirty = true;
    }

    pub fn handle_key(&mut self, ev: KeyEvent) {
        self.handle_key_at(ev, self.game.current_time_ms());
    }

    pub fn handle_key_at(&mut self, ev: KeyEvent, received: f64) {
        self.touch_activity();
        let name = ev.name.to_lowercase();

        if ev.ctrl && name == "c" {
            self.save_and_quit();
            return;
        }
        if !self.full_layout() {
            return;
        }
        if name == "f7" {
            self.cycle_display_mode();
            return;
        }
        if ev.ctrl && name == "l" {
            self.screen.force_full_redraw = true;
            self.dirty = true;
            return;
        }
        if self.game.timedout {
            if matches!(name.as_str(), "enter" | "space" | "escape") {
                self.game.resume_from_timeout();
                self.dirty = true;
            }
            return;
        }
        if self.game.ascend_timer > 0 && !self.game.on_ascend && name == "escape" {
            self.game.ascend_timer = self.game.ascend_duration;
            self.dirty = true;
            return;
        }
        if self.state.show_help {
            if matches!(name.as_str(), "escape" | "space" | "enter" | "h" | "f1") || ev.ch == "?" {
                self.state.show_help = false;
            } else {
                match name.as_str() {
                    "up" => self.state.scroll_by("help", -1, 200),
                    "down" => self.state.scroll_by("help", 1, 200),
                    "pageup" => self.state.scroll_by("help", -8, 200),
                    "pagedown" => self.state.scroll_by("help", 8, 200),
                    "home" => self.state.scroll_set("help", 0),
                    "end" => self.state.scroll_set("help", 200),
                    _ => {}
                }
            }
            self.dirty = true;
            return;
        }

        // Ensure prompt input synced before key handling
        if self.game.prompt_on {
            sync_prompt_input_state(&mut self.state, &mut self.game);
        }

        // Route typing to active text input modal
        if self.has_active_text_input() {
            self.handle_text_input_key(&ev, &name);
            self.dirty = true;
            return;
        }

        // Tooltip scrolling with `[` and `]`
        if self.state.tooltip_rect.is_some() && (ev.ch == "[" || ev.ch == "]") {
            let cur = self.state.tip_scroll as i64;
            let delta = if ev.ch == "[" { -3 } else { 3 };
            self.state.tip_scroll = (cur + delta).max(0) as usize;
            self.dirty = true;
            return;
        }

        // Non-editable Game Prompt navigation
        if self.game.prompt_on {
            let no_close = self.game.active_prompt.as_ref().map(|p| p.no_close).unwrap_or(false);
            match name.as_str() {
                "escape" => {
                    if !no_close {
                        self.game.close_prompt();
                    }
                }
                "tab" => {
                    let count = self
                        .screen
                        .hits
                        .regions
                        .iter()
                        .filter(|r| r.id.starts_with("promptBtn-"))
                        .count()
                        .max(1);
                    let cur = self.game.prompt_option_focus;
                    self.game.prompt_option_focus = if ev.shift {
                        (cur + count - 1) % count
                    } else {
                        (cur + 1) % count
                    };
                }
                "enter" | "space" => {
                    let focus = self.game.prompt_option_focus;
                    let target = format!("promptBtn-{focus}");
                    if let Some(act) = self
                        .screen
                        .hits
                        .find_by_id(&target)
                        .and_then(|r| r.on_click.clone())
                    {
                        self.dispatch_action(act, 0, 0, ev.shift, ev.ctrl);
                    } else if !no_close {
                        self.game.close_prompt();
                    }
                }
                "up" => self.scroll_active_panel(-1),
                "down" => self.scroll_active_panel(1),
                "pageup" => self.scroll_active_panel(-6),
                "pagedown" => self.scroll_active_panel(6),
                _ => {}
            }
            self.dirty = true;
            return;
        }

        // Global Escape cascade
        if name == "escape" {
            if self.state.drag_candidate.is_some() {
                self.state.drag_candidate = None;
                self.state.dragging_god_id = None;
                self.state.selected_god_id = None;
            } else if self.state.show_help {
                self.state.show_help = false;
            } else if self.state.custom_modal.is_some() {
                self.state.custom_modal = None;
            } else if self.game.choice_selector_on >= 0 {
                self.dispatch_action(HitAction::CloseChoiceSelector, 0, 0, false, false);
            } else if self.state.show_sesame {
                self.state.show_sesame = false;
            } else if !self.game.special_tab.is_empty() {
                self.game.special_tab.clear();
            } else if !self.game.on_menu.is_empty() {
                self.game.on_menu.clear();
            } else if !self.state.minigame_focus.is_empty() {
                self.state.minigame_focus.clear();
            } else if self.state.selected_god_id.is_some() {
                self.state.selected_god_id = None;
            } else if self.game.garden.seed_selected >= 0 {
                self.game.garden.seed_selected = -1;
            }
            self.dirty = true;
            return;
        }

        // Ctrl shortcuts
        if ev.ctrl && name == "s" {
            self.dispatch_action(HitAction::SaveNow, 0, 0, false, false);
            self.dirty = true;
            return;
        }
        if ev.ctrl && name == "o" {
            self.dispatch_action(HitAction::ImportSave, 0, 0, false, false);
            self.dirty = true;
            return;
        }
        if ev.ctrl && name == "e" {
            self.dispatch_action(HitAction::ExportSave, 0, 0, false, false);
            self.dirty = true;
            return;
        }

        if name == "q" {
            if self.game.prefs.warn {
                let (message, label) = if self.can_access_save() {
                    ("<h3>Save and quit?</h3>Save your bakery and close the terminal game?", "Save and quit")
                } else {
                    ("<h3>Quit without saving?</h3>Reincarnate first to save your progress.", "Quit without saving")
                };
                self.game.open_prompt(
                    "TuiQuit",
                    message.into(),
                    vec![
                        PromptOption { label: "Cancel".into(), action: "close".into() },
                        PromptOption { label: label.into(), action: "quit".into() },
                    ],
                    false,
                );
                self.game.prompt_option_focus = 0;
                self.dirty = true;
            } else {
                self.save_and_quit();
            }
            return;
        }

        if ev.ch == "?" || name == "f1" {
            self.state.show_help = !self.state.show_help;
            self.dirty = true;
            return;
        }

        if self.state.open_minigame.is_some() && self.center_visible() && self.game.on_menu.is_empty()
            && !self.game.on_ascend && self.game.ascend_timer == 0
            && self.game.choice_selector_on < 0 && !self.state.show_sesame
        {
            if name == "tab" {
                self.cycle_minigame_focus(ev.shift);
                return;
            }
            if !self.state.minigame_focus.is_empty() && matches!(name.as_str(), "enter" | "x" | "v" | "z") {
                if self.screen.hits.regions.is_empty() || self.state.minigame_hits.is_empty() {
                    self.render_to_buffer();
                }
                if let Some(hit) = self.screen.hits.find_by_id(&self.state.minigame_focus) {
                    let modifiers = match name.as_str() {
                        "enter" => Some((ev.shift, ev.ctrl)),
                        _ if matches!(hit.on_click, Some(HitAction::GardenClickTile(..) | HitAction::GardenClickSeed(_)
                            | HitAction::GardenHarvestAll | HitAction::MarketToggleHide(_))) => Some((name != "v", name != "x")),
                        _ => None,
                    };
                    if let (Some(act), Some((shift, ctrl))) = (hit.on_click.clone(), modifiers) {
                        self.dispatch_action(act, hit.x + hit.w / 2, hit.y + hit.h / 2, shift, ctrl);
                        self.dirty = true;
                    }
                }
                return;
            }
        }

        // Hover X / V / Z modifier click emulation (for Windows Terminal!)
        if !ev.ctrl && !ev.alt && matches!(name.as_str(), "x" | "v" | "z") && !self.game.on_ascend {
            let (mx, my) = (self.state.mouse.x, self.state.mouse.y);
            if let Some(hit) = self.screen.hits.hit_test(mx, my, |r| r.on_click.is_some()).cloned() {
                let allowed = hit.id.starts_with("product-")
                    || hit.id.starts_with("upgrade-")
                    || hit.id.starts_with("wrinkler-")
                    || hit.id.starts_with("gardenTile-")
                    || hit.id.starts_with("gardenSeedBtn-")
                    || hit.id == "gardenToolBtn-2"
                    || hit.id.starts_with("mktHide-");
                if allowed {
                    let shift = name != "v";
                    let ctrl = name != "x";
                    if let Some(act) = hit.on_click {
                        self.dispatch_action(act, mx, my, shift, ctrl);
                        self.dirty = true;
                    }
                }
            }
            return;
        }

        // Ascension screen navigation
        if self.game.on_ascend {
            if name == "tab" {
                self.dispatch_action(HitAction::AscendToggleView, 0, 0, false, false);
            } else if name == "a" && self.state.ascend_view == "list" {
                self.open_reincarnate_prompt();
            } else if self.state.ascend_view == "list" {
                match name.as_str() {
                    "up" => self.scroll_active_panel(-1),
                    "down" => self.scroll_active_panel(1),
                    "pageup" => self.scroll_active_panel(-8),
                    "pagedown" => self.scroll_active_panel(8),
                    "home" => self.state.scroll_set("ascendList", 0),
                    "r" => self.open_reincarnate_prompt(),
                    _ => {}
                }
            } else {
                let step = 120.0 / self.state.ascend_cam.zoom.max(0.1);
                match name.as_str() {
                    "left" | "a" => self.state.ascend_cam.x -= step,
                    "right" | "d" => self.state.ascend_cam.x += step,
                    "up" | "w" => self.state.ascend_cam.y -= step,
                    "down" | "s" => self.state.ascend_cam.y += step,
                    "r" => {
                        self.state.ascend_cam.x = 0.0;
                        self.state.ascend_cam.y = 0.0;
                        self.state.ascend_cam.zoom = 1.0;
                    }
                    _ if ev.ch == "+" || ev.ch == "=" => {
                        self.state.ascend_cam.zoom = (self.state.ascend_cam.zoom * 1.2).min(2.5);
                    }
                    _ if ev.ch == "-" => {
                        self.state.ascend_cam.zoom = (self.state.ascend_cam.zoom * 0.8).max(0.35);
                    }
                    _ => {}
                }
            }
            self.dirty = true;
            return;
        }

        // Prompts, text inputs and the ascension map handle their own arrow keys above.
        if self.single_pane() && matches!(name.as_str(), "left" | "right") {
            let step = if name == "left" { 2 } else { 1 };
            self.state.narrow_tab = (self.state.narrow_tab + step) % 3;
            self.dirty = true;
            return;
        }

        // A scroll and the next Tab can arrive in the same input batch.
        if matches!(name.as_str(), "up" | "down" | "pageup" | "pagedown" | "home" | "end") {
            self.state.minigame_hits = 0..0;
        }
        // Scroll navigation keys
        match name.as_str() {
            "up" => { self.scroll_active_panel(-1); self.dirty = true; return; }
            "down" => { self.scroll_active_panel(1); self.dirty = true; return; }
            "pageup" => { self.scroll_active_panel(-6); self.dirty = true; return; }
            "pagedown" => { self.scroll_active_panel(6); self.dirty = true; return; }
            "home" => { self.scroll_active_panel(-100_000); self.dirty = true; return; }
            "end" => { self.scroll_active_panel(100_000); self.dirty = true; return; }
            _ => {}
        }

        if name == "tab" && self.center_visible() && self.game.on_menu == "prefs" {
            let order = ["save", "audio", "view", "play"];
            let idx = order.iter().position(|&s| s == self.state.options_jump).unwrap_or(0);
            let next = if ev.shift { (idx + order.len() - 1) % order.len() } else { (idx + 1) % order.len() };
            self.dispatch_action(HitAction::OptionsJump(order[next].to_string()), 0, 0, false, false);
            self.dirty = true;
            return;
        }
        if name == "tab" && self.center_visible() && self.game.on_menu == "stats" {
            let order = ["overview", "upgrades", "achievs"];
            let idx = order.iter().position(|&s| s == self.state.stats_tab).unwrap_or(0);
            let next = if ev.shift { (idx + order.len() - 1) % order.len() } else { (idx + 1) % order.len() };
            self.dispatch_action(HitAction::StatsTab(order[next].to_string()), 0, 0, false, false);
            self.dirty = true;
            return;
        }

        // Core Gameplay Hotkeys
        match name.as_str() {
            "space" | "enter" => {
                let (x, y) = if let Some(hit) = self.screen.hits.find_by_id("bigCookie") {
                    (hit.x + hit.w / 2, hit.y + hit.h / 2)
                } else {
                    let left = self.compute_layout().left;
                    (left.w / 2, left.h * 2 / 5)
                };
                self.press_cookie(x, y, received);
                return;
            }
            "s" => self.dispatch_action(HitAction::SaveNow, 0, 0, false, false),
            "e" => self.dispatch_action(HitAction::ExportSave, 0, 0, false, false),
            "o" => self.dispatch_action(HitAction::ShowMenu("prefs".into()), 0, 0, false, false),
            "t" => self.dispatch_action(HitAction::ShowMenu("stats".into()), 0, 0, false, false),
            "i" => self.dispatch_action(HitAction::ShowMenu("log".into()), 0, 0, false, false),
            "a" => self.open_ascend_prompt(),
            "n" => self.open_name_bakery_prompt(),
            "g" => {
                if let Some(sh) = self.game.shimmers.first().cloned() {
                    let lay = self.compute_layout();
                    self.dispatch_action(
                        HitAction::ClickShimmer(sh.id),
                        self.screen.width as i32 / 2,
                        (lay.mid.h as f64 * 0.4) as i32,
                        false,
                        false,
                    );
                } else {
                    self.game.notify(
                        "No Golden Cookies",
                        "No Golden Cookie, Wrath Cookie, or Reindeer is currently on screen.",
                        [10, 14],
                        2.0,
                    );
                }
            }
            "u" => {
                if self.game.can_lumps() {
                    self.game.click_lump();
                }
            }
            "b" => {
                self.game.store_bulk_button(if self.game.buy_mode == 1 { 1 } else { 0 });
            }
            "c" => self.state.compact_store = !self.state.compact_store,
            "m" => {
                if self.game.volume > 0.0 {
                    self.state.prev_vol = self.game.volume;
                    self.game.volume = 0.0;
                } else {
                    self.game.volume = if self.state.prev_vol > 0.0 { self.state.prev_vol } else { 75.0 };
                }
            }
            "h" => self.state.show_help = !self.state.show_help,
            _ => match ev.ch.as_str() {
                "1" => self.toggle_minigame_by_index(0),
                "2" => self.toggle_minigame_by_index(1),
                "3" => self.toggle_minigame_by_index(2),
                "4" => self.toggle_minigame_by_index(3),
                _ => {}
            },
        }
        self.drain_engine_events();
        self.dirty = true;
    }

    fn handle_text_input_key(&mut self, ev: &KeyEvent, name: &str) {
        let is_custom = self.state.custom_modal.is_some();
        let pid = self.game.active_prompt.as_ref().map(|p| p.id.clone()).unwrap_or_default();

        match name {
            "escape" => {
                if is_custom {
                    self.state.custom_modal = None;
                } else {
                    self.game.close_prompt();
                }
                return;
            }
            "tab" if !is_custom && pid == "GiftSend" => {
                let next_f = if self.state.prompt_input.field == 0 { 1 } else { 0 };
                self.dispatch_action(HitAction::GiftSendField(next_f), 0, 0, false, false);
                return;
            }
            "enter" => {
                if is_custom {
                    self.execute_custom_modal();
                } else {
                    match pid.as_str() {
                        "NameBakery" => self.dispatch_action(HitAction::NameBakeryConfirm, 0, 0, false, false),
                        "ImportSave" => self.dispatch_action(HitAction::ImportSaveSubmit, 0, 0, false, false),
                        "GiftSend" => self.dispatch_action(HitAction::GiftSendWrap, 0, 0, false, false),
                        "GiftRedeem" => self.dispatch_action(HitAction::GiftRedeemSubmit, 0, 0, false, false),
                        _ => self.dispatch_action(HitAction::PromptOption(0), 0, 0, false, false),
                    }
                }
                return;
            }
            _ => {}
        }

        if ev.ctrl && name == "v" {
            let clip = read_from_clipboard();
            if !clip.is_empty() {
                let clean: String = clip.chars().filter(|&c| c != '\r' && c != '\n').collect();
                self.edit_active_text_insert(&clean);
            }
            return;
        }

        let (val_ref, cur_ref): (&mut String, &mut usize) = if let Some(ref mut m) = self.state.custom_modal {
            (&mut m.value, &mut m.cursor)
        } else if pid == "GiftSend" && self.state.prompt_input.field == 1 {
            (&mut self.state.prompt_input.message, &mut self.state.prompt_input.cursor)
        } else if pid == "GiftSend" {
            (&mut self.state.prompt_input.amount, &mut self.state.prompt_input.cursor)
        } else {
            (&mut self.state.prompt_input.value, &mut self.state.prompt_input.cursor)
        };

        let char_len = val_ref.chars().count();
        *cur_ref = (*cur_ref).min(char_len);
        match name {
            "backspace" => {
                if *cur_ref > 0 {
                    remove_char_at(val_ref, *cur_ref - 1);
                    *cur_ref -= 1;
                }
            }
            "delete" => {
                if *cur_ref < char_len {
                    remove_char_at(val_ref, *cur_ref);
                }
            }
            "left" => *cur_ref = cur_ref.saturating_sub(1),
            "right" => *cur_ref = (*cur_ref + 1).min(char_len),
            "home" => *cur_ref = 0,
            "end" => *cur_ref = char_len,
            "a" if ev.ctrl => *cur_ref = 0,
            "e" if ev.ctrl => *cur_ref = char_len,
            "u" if ev.ctrl => {
                val_ref.clear();
                *cur_ref = 0;
            }
            _ if !ev.ctrl && !ev.alt && !ev.ch.is_empty() && name != "tab" => {
                let s = ev.ch.clone();
                self.edit_active_text_insert(&s);
                return;
            }
            _ => return,
        }
        if !is_custom && pid == "GiftRedeem" {
            self.validate_gift_redeem();
        }
    }
}

fn check_destination(paths: &AppPaths, path: &Path) -> Result<(), String> {
    assert_safe_save_path(path, paths.steam_save_path.as_deref())?;
    let settings = &paths.storage_path;
    let resolve = |p: &Path| fs::canonicalize(p).or_else(|_| std::path::absolute(p));
    let same_file = match (resolve(path), resolve(settings)) {
        (Ok(a), Ok(b)) => a == b || (cfg!(windows) && a.as_os_str().eq_ignore_ascii_case(b.as_os_str())),
        _ => path == settings,
    };
    if same_file {
        return Err(format!("Cannot save a bakery over preferences: {}", path.display()));
    }
    Ok(())
}

fn insert_at_char(s: &mut String, cursor: &mut usize, ins: &str) {
    let mut chars: Vec<char> = s.chars().collect();
    let pos = (*cursor).min(chars.len());
    let ins_chars: Vec<char> = ins.chars().collect();
    let added = ins_chars.len();
    chars.splice(pos..pos, ins_chars);
    *s = chars.into_iter().collect();
    *cursor = pos + added;
}

fn remove_char_at(s: &mut String, idx: usize) {
    let mut chars: Vec<char> = s.chars().collect();
    if idx < chars.len() {
        chars.remove(idx);
        *s = chars.into_iter().collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::input::{InputEvent, InputParser};
    use crate::tui::richtext::{decode_entities, parse_rich_html, strip_html, RichLine};
    use cookie_engine::data::ACHIEVEMENTS;
    use cookie_engine::state::upgrade_id_by_name;

    fn make_fresh_app(cols: usize, rows: usize, full_pixels: bool) -> App {
        let opts = AppOptions {
            fresh: true,
            headless: true,
            ephemeral: true,
            no_audio: true,
            display_mode: Some(if full_pixels { DisplayMode::Full } else { DisplayMode::Classic }),
            cols,
            rows,
            ..Default::default()
        };
        let mut app = App::new(opts).expect("fresh App::new should succeed");
        if full_pixels {
            app.handle_graphics_report(GraphicsReport {
                sixel: Some(true),
                kitty: None,
                width: Some(10),
                height: Some(20),
            });
        }
        app
    }

    fn make_probing_app(cols: usize, rows: usize, display_mode: Option<DisplayMode>) -> App {
        App::new(AppOptions {
            fresh: true,
            headless: true,
            ephemeral: true,
            no_audio: true,
            display_mode,
            cols,
            rows,
            ..Default::default()
        })
        .expect("probing App::new should succeed")
    }

    #[test]
    fn input_parser_sgr_mouse_wheel_paste_da1_kitty_and_csiu() {
        let mut p = InputParser::new();

        // SGR mouse down, up, drag, wheel up, wheel down
        p.feed_bytes(b"\x1b[<0;15;8M\x1b[<0;15;8m\x1b[<32;20;9M\x1b[<64;10;5M\x1b[<65;10;5M");
        let evs = p.drain_events();
        assert_eq!(evs.len(), 5);
        assert_eq!(
            evs[0],
            InputEvent::Mouse(MouseEvent {
                kind: MouseKind::Down,
                button: 0,
                x: 14,
                y: 7,
                shift: false,
                alt: false,
                ctrl: false,
            })
        );
        assert!(matches!(evs[1], InputEvent::Mouse(MouseEvent { kind: MouseKind::Up, button: 0, .. })));
        assert!(matches!(evs[2], InputEvent::Mouse(MouseEvent { kind: MouseKind::Drag, x: 19, y: 8, .. })));
        assert!(matches!(evs[3], InputEvent::Mouse(MouseEvent { kind: MouseKind::WheelUp, .. })));
        assert!(matches!(evs[4], InputEvent::Mouse(MouseEvent { kind: MouseKind::WheelDown, .. })));

        // Bracketed paste
        p.feed_bytes(b"\x1b[200~hello\nworld\x1b[201~");
        let evs = p.drain_events();
        assert_eq!(evs, vec![InputEvent::Paste("hello\nworld".into())]);

        // DA1 Sixel + CSI 16t cell size + Kitty reply + Focus In/Out
        p.feed_bytes(b"\x1b[?62;4;22c\x1b[6;20;10t\x1b_Gi=31;OK\x1b\\\x1b[I\x1b[O");
        let evs = p.drain_events();
        assert_eq!(&evs[3..], &[InputEvent::Focus(true), InputEvent::Focus(false)]);
        assert_eq!(
            evs[0],
            InputEvent::Graphics(GraphicsReport {
                sixel: Some(true),
                kitty: None,
                width: None,
                height: None,
            })
        );
        assert_eq!(
            evs[1],
            InputEvent::Graphics(GraphicsReport {
                sixel: None,
                kitty: None,
                width: Some(10),
                height: Some(20),
            })
        );
        assert_eq!(
            evs[2],
            InputEvent::Graphics(GraphicsReport {
                sixel: None,
                kitty: Some(true),
                width: None,
                height: None,
            })
        );

        // CSI-u Shift+Enter & Ctrl+A, modifyOtherKeys Ctrl+S, split UTF-8 ("é")
        p.feed_bytes(b"\x1b[13;2u\x1b[97;5u\x1b[27;5;115~");
        p.feed_bytes(&[0xc3]);
        p.feed_bytes(&[0xa9]);
        let evs = p.drain_events();
        assert_eq!(evs.len(), 4);
        assert!(matches!(&evs[0], InputEvent::Key(k) if k.name == "enter" && k.shift));
        assert!(matches!(&evs[1], InputEvent::Key(k) if k.name == "a" && k.ctrl));
        assert!(matches!(&evs[2], InputEvent::Key(k) if k.name == "s" && k.ctrl));
        assert!(matches!(&evs[3], InputEvent::Key(k) if k.ch == "é"));
    }

    #[test]
    fn richtext_parse_entities_and_wrap() {
        assert_eq!(decode_entities("A &amp; B &lt;3&gt; &quot;hi&quot; &#39;ok&#39;"), "A & B <3> \"hi\" 'ok'");
        assert_eq!(strip_html("<b>Cookie</b> <i>Clicker</i> &mdash; v2.053"), "Cookie Clicker — v2.053");

        let lines = parse_rich_html(
            "<b>Pointier hats</b><div class=\"line\"></div>Wizard towers are <b>twice</b> as efficient.<q>Test quote.</q>",
            24,
        );
        assert!(lines.len() >= 4);
        assert!(lines.iter().any(|l| matches!(l, RichLine::Divider)));
    }

    /// Reproducible, headless workload. No wall-clock thresholds in CI.
    /// cargo test --release --bin cookie-clicker-tui bench_bakery -- --ignored --nocapture
    #[test]
    #[ignore = "manual rendering benchmark"]
    fn bench_bakery() {
        let workers = crate::tui::output::render_workers();
        let pool = rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap();
        pool.install(|| {
            let mut app = make_fresh_app(280, 70, true);
            app.handle_graphics_report(GraphicsReport {
                sixel: Some(true), kitty: None, width: Some(9), height: Some(20),
            });
            app.game.seed = "fixture".into();
            app.game.bakery_name = "Perf".into();
            app.game.season = "christmas".into();
            app.game.cookies_ps = 1.0e8;
            app.game.cookies = 1.0e9;
            app.game.milk_h = 0.28;
            app.game.milk_hd = 0.28;
            app.effects_rng = SeedRng::from_seed("benchmark");
            let mut out = String::new();
            for held in [false, true] {
                let mut render = Duration::ZERO;
                let mut encode = Duration::ZERO;
                let mut bytes = 0;
                let mut times = Vec::with_capacity(30);
                for i in 0..36 {
                    app.game.t = 100 + i + if held { 36 } else { 0 };
                    let now = app.game.t as f64 * 1000.0 / 30.0;
                    app.game.now_override = Some(now);
                    if held {
                        app.handle_key_at(KeyEvent {
                            name: "space".into(), ch: " ".into(), ctrl: false, shift: false, alt: false,
                        }, now);
                    }
                    let t = Instant::now();
                    app.render_to_buffer();
                    let split = Instant::now();
                    app.screen.render_diff(&mut out);
                    let end = Instant::now();
                    if i >= 6 {
                        render += split - t;
                        encode += end - split;
                        bytes += out.len();
                        times.push(end - t);
                    }
                }
                times.sort_unstable();
                println!("280x70 Sixel, {workers} workers, held={held}: render {:?}, encode {:?}, p95 {:?}, {} bytes/frame (excludes terminal I/O)",
                    render / 30, encode / 30, times[28], bytes / 30);
            }
        });
    }

    #[test]
    fn repeat_bakes_use_arrival_times_and_share_animation_frames() {
        let mut app = make_fresh_app(80, 24, false);
        app.render_to_buffer();
        let key = KeyEvent { name: "space".into(), ch: " ".into(), ctrl: false, shift: false, alt: false };
        app.handle_key_at(key.clone(), 1000.0);
        assert!(app.dirty);
        // Consume the paint request without aging synthetic input against wall time.
        app.dirty = false;
        for at in [1019.0, 1033.0, 1066.0] {
            app.handle_key_at(key.clone(), at);
            assert!(!app.dirty);
        }
        assert_eq!(app.game.cookie_clicks, 3);
        assert_eq!(app.state.click_particles.len(), 3);
        app.handle_key_at(key, 1200.0);
        assert!(app.dirty);
        assert_eq!(app.game.cookie_clicks, 4);
    }

    #[test]
    fn queued_mouse_clicks_share_frames_but_keep_their_arrival_times() {
        for full in [false, true] {
            let mut app = make_fresh_app(120, 36, full);
            app.game.now_override = Some(2000.0);
            app.render_to_buffer();
            let (x, y) = target(&app, "bigCookie");
            let down = mouse(MouseKind::Down, x, y);
            let up = mouse(MouseKind::Up, x, y);
            app.handle_mouse_at(down, 1000.0);
            assert!(app.dirty);
            app.dirty = false;
            app.handle_mouse_at(up, 1008.0);
            assert!(!app.state.mouse.down && !app.dirty);
            for t in [1019.0, 1033.0, 1066.0] {
                app.handle_mouse_at(down, t);
                app.handle_mouse_at(up, t + 4.0);
                assert!(!app.dirty);
            }
            assert_eq!(app.game.cookie_clicks, 3);
            assert_eq!(app.state.last_cookie_click_ms, 1066.0);
            app.handle_mouse_at(down, 1200.0);
            assert!(app.dirty);
            app.dirty = false;
            app.handle_mouse_at(up, 1400.0);
            assert!(app.dirty && !app.state.mouse.down);
            app.handle_mouse_at(down, 1500.0);
            app.dirty = false;
            app.handle_mouse_at(mouse(MouseKind::Up, x + 1, y), 1505.0);
            assert!(app.dirty);
            app.game.ascension_mode = 2;
            app.handle_mouse_at(mouse(MouseKind::WheelUp, x, y), 1525.0);
            assert_eq!(app.game.last_click, 1525.0);
        }
    }

    #[test]
    fn unfocused_hover_preserves_music_pause_and_production_still_autosaves() {
        let mut app = make_fresh_app(100, 30, false);
        app.game.prefs.bg_music = false;
        app.game.earn(1000.0);
        app.game.buy_building(1, Some(1));
        app.game.calculate_gains();
        app.render_to_buffer();
        let (x, y) = target(&app, "product-0");
        app.set_focus(false);
        app.handle_mouse(mouse(MouseKind::Move, x, y));
        app.render_to_buffer();
        assert!(app.state.tooltip_rect.is_some() && app.music_paused());
        let dir = std::env::temp_dir().join(format!("cookie-focus-{}-{}", std::process::id(), now_ms()));
        fs::create_dir(&dir).unwrap();
        app.opts.ephemeral = false;
        app.save_path = dir.join("save.txt");
        app.game.prefs.autosave = true;
        app.game.t = app.game.fps as u64 * 60 - 1;
        let before = app.game.cookies;
        app.tick_logic();
        let mut loaded = GameState::new();
        loaded.load_save(&fs::read_to_string(&app.save_path).unwrap(), false).unwrap();
        fs::remove_dir_all(dir).unwrap();
        assert!(app.game.cookies > before && loaded.cookies > before);
        app.set_focus(true);
        assert!(!app.music_paused());
    }

    #[test]
    fn backup_reminder_respects_opt_out_and_weekly_interval() {
        let mut app = make_fresh_app(80, 24, false);
        let week = 7.0 * 86_400_000.0;
        app.game.now_override = Some(app.game.full_date + week);
        app.game.prefs.show_backup_warning = false;
        app.remind_about_backup();
        let reminded = |a: &App| a.game.notes.iter().any(|n| n.title == "Back up your save!");
        assert!(!reminded(&app));
        app.game.prefs.show_backup_warning = true;
        app.remind_about_backup();
        assert!(reminded(&app));
        app.game.notes.clear();
        app.remind_about_backup();
        assert!(!reminded(&app));
        app.game.now_override = Some(app.game.full_date + 2.0 * week);
        app.remind_about_backup();
        assert!(reminded(&app));
    }

    #[test]
    fn options_disable_unavailable_actions_without_changing_imported_preferences() {
        for mode in [DisplayMode::Classic, DisplayMode::Minimal, DisplayMode::Full] {
            let full = mode == DisplayMode::Full;
            let mut app = make_fresh_app(150, 48, full);
            app.set_display_mode(mode);
            app.game.on_menu = "prefs".into();
            app.game.prefs.fullscreen = true;
            app.game.prefs.monospace = true;
            let disabled = if full { "fullscreen" } else { "monospace" };
            let mut found = false;
            let mut toggled = false;
            for step in 0..8 {
                app.state.scroll_set(if full { "centerArea" } else { "options" }, step * if full { 350 } else { 10 });
                app.render_to_buffer();
                if let Some(hit) = app.screen.hits.find_by_id(&format!("optToggle-{disabled}")) {
                    assert!(hit.on_click.is_none() && hit.tooltip.is_some());
                    let (x, y) = (hit.x + hit.w / 2, hit.y + hit.h / 2);
                    app.handle_mouse(mouse(MouseKind::Down, x, y));
                    app.handle_mouse(mouse(MouseKind::Up, x, y));
                    found = true;
                }
                if !toggled && app.screen.hits.find_by_id("optToggle-numbers").is_some() {
                    let before = app.game.prefs.numbers;
                    let (x, y) = target(&app, "optToggle-numbers");
                    app.handle_mouse(mouse(MouseKind::Down, x, y));
                    app.handle_mouse(mouse(MouseKind::Up, x, y));
                    assert_ne!(app.game.prefs.numbers, before, "{mode:?}");
                    toggled = true;
                }
                if found && toggled { break; }
            }
            assert!(found && toggled, "{mode:?}");
            app.dispatch_action(HitAction::TogglePref(disabled.into()), 0, 0, false, false);
            assert!(app.game.prefs.fullscreen && app.game.prefs.monospace);
        }
    }

    #[test]
    fn full_hover_filters_can_be_disabled_and_restored() {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut app = make_fresh_app(120, 36, true);
        app.game.earn(100.0);
        app.game.refresh_store();
        app.game.prefs.filters = true;
        app.render_to_buffer();
        let (x, y) = target(&app, "product-0");
        app.handle_mouse(mouse(MouseKind::Move, x, y));
        let product = |app: &mut App| {
            app.render_to_buffer();
            let hit = app.screen.hits.find_by_id("product-0").unwrap();
            let p = app.screen.pixels.as_ref().unwrap();
            let mut hash = DefaultHasher::new();
            for row in hit.y..hit.y + hit.h {
                let i = row as usize * app.screen.width + hit.x as usize;
                p.colors[i * p.size..(i + hit.w as usize) * p.size].hash(&mut hash);
            }
            hash.finish()
        };
        let on = product(&mut app);
        app.dispatch_action(HitAction::TogglePref("filters".into()), 0, 0, false, false);
        assert_ne!(product(&mut app), on);
        app.dispatch_action(HitAction::TogglePref("filters".into()), 0, 0, false, false);
        assert_eq!(product(&mut app), on);
    }

    #[test]
    fn cosmetic_options_do_not_change_event_rolls_or_leave_stale_effects() {
        let mut plain = make_fresh_app(80, 24, false);
        let mut animated = make_fresh_app(80, 24, false);
        plain.game.prefs.particles = false;
        plain.game.prefs.numbers = false;
        for app in [&mut plain, &mut animated] {
            app.game.rng = SeedRng::from_seed("presentation");
            app.game.now_override = Some(100_000.0);
            app.click_big_cookie(12, 10);
            app.click_big_cookie(12, 10);
            assert_eq!(app.game.cookie_clicks, 1);
        }
        assert!(plain.state.click_particles.is_empty() && plain.state.crumb_particles.is_empty());
        assert_eq!(animated.state.click_particles.len(), 1);
        assert!(!animated.state.crumb_particles.is_empty());
        animated.dispatch_action(HitAction::TogglePref("particles".into()), 0, 0, false, false);
        assert!(animated.state.crumb_particles.is_empty() && !animated.state.click_particles.is_empty());
        animated.dispatch_action(HitAction::TogglePref("numbers".into()), 0, 0, false, false);
        assert!(animated.state.click_particles.is_empty());
        animated.dispatch_action(HitAction::JukeboxRandomSound, 0, 0, false, false);
        let spawn = |app: &mut App| {
            app.game.spawn_shimmer("golden", "", None, false, false);
            let s = &app.game.shimmers[0];
            (s.x, s.y, s.wrath)
        };
        assert_eq!(spawn(&mut plain), spawn(&mut animated));
    }

    // Hash only visible pixels or terminal cells. Unmasked compositor storage can
    // legitimately contain pixels left over from a previous frame.
    fn left_scene(app: &mut App, rows: std::ops::Range<usize>) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let rect = app.compute_layout().left;
        let screen = &mut app.screen;
        screen.clear(THEME.bg_deep, THEME.text);
        render_left_panel(screen, &mut app.state, &app.game, &mut app.sprites, rect);
        screen.end_frame();
        let mut hash = DefaultHasher::new();
        for row in rows {
            for x in 0..rect.w as usize {
                let i = row * screen.width + x;
                if let Some(p) = screen.pixels.as_ref().filter(|p| p.mask[i] != 0) {
                    p.colors[i * p.size..(i + 1) * p.size].hash(&mut hash);
                } else {
                    (screen.codes[i], screen.fg[i], screen.bg[i]).hash(&mut hash);
                }
            }
        }
        hash.finish()
    }

    #[test]
    fn selectable_backgrounds_and_milks_reach_both_renderers() {
        use crate::ui::overlays::choice_selector_items;
        use cookie_engine::data::{ALL_BGS, ALL_MILKS};
        for high in [false, true] {
            let mut app = make_fresh_app(80, 36, high);
            app.game.prefs.fancy = false;
            app.game.prefs.wobbly = false;
            app.game.prefs.particles = false;
            app.game.achievements_owned = 600;
            for unlock in ["Fanciful dairy selection", "Distinguished wallpaper assortment"] {
                let id = upgrade_id_by_name(unlock).unwrap();
                app.game.upgrades[id].bought = true;
            }
            app.game.calculate_gains();
            app.game.milk_hd = app.game.milk_h;
            let baseline = left_scene(&mut app, 0..36);
            for (selector, count) in [("Background selector", ALL_BGS.len()), ("Milk selector", ALL_MILKS.len())] {
                let uid = upgrade_id_by_name(selector).unwrap();
                let mut frames = std::collections::HashSet::new();
                for (id, name) in choice_selector_items(&app.game, uid).into_iter().skip(1) {
                    app.dispatch_action(HitAction::ChoicePick(uid, id), 0, 0, false, false);
                    assert!(frames.insert(left_scene(&mut app, 0..36)), "duplicate {name}, high={high}");
                }
                assert_eq!(frames.len(), count - 1);
                app.dispatch_action(HitAction::ChoicePick(uid, 0), 0, 0, false, false);
                assert_eq!(left_scene(&mut app, 0..36), baseline);
                println!("high={high}: {} distinct {selector} frames", frames.len());
            }
            app.game.bg_type = 8;
            let scary = left_scene(&mut app, 0..36);
            assert_ne!(scary, baseline);
            app.dispatch_action(HitAction::TogglePref("notScary".into()), 0, 0, false, false);
            assert_eq!(left_scene(&mut app, 0..36), baseline);
            app.game.bg_type = 2;
            app.game.milk_type = 11;
            app.game.ascension_mode = 1;
            assert_eq!(left_scene(&mut app, 0..36), baseline);
        }
    }

    #[test]
    fn classic_bakery_numbers_keep_their_columns_and_particle_spaces() {
        let mut app = make_fresh_app(140, 40, false);
        app.game.prefs.format = false;
        app.game.cookies_ps = 1_270_000_000.0;
        let rows = |app: &mut App| {
            app.render_to_buffer();
            app.screen.codes.chunks(app.screen.width).map(|row| {
                row.iter().map(|&c| char::from_u32(c).unwrap_or(' ')).collect::<String>()
            }).collect::<Vec<_>>()
        };
        let mut origin = None;
        for (millions, label) in [(273872, "273.872"), (273900, "273.900"), (274000, "274.000"), (274001, "274.001")] {
            app.game.cookies = millions as f64 * 1_000_000.0;
            let lines = rows(&mut app);
            let (y, x) = lines.iter().enumerate().find_map(|(y, line)| {
                line.find(&format!("{label} billion cookies")).map(|x| (y, x))
            }).unwrap();
            assert_eq!(*origin.get_or_insert((y, x)), (y, x));
            assert!(lines[y + 1].contains("per second: 1.270 billion"));
        }

        // Rapid clicks can round to the same row with slightly different x.
        for x in [18.6, 19.4] {
            app.state.click_particles.push(ClickParticle {
                text: "+55.898 million".into(), x: Some(x), y: Some(16.0),
                vx: 0.0, created_at_ms: now_ms() + 1000.0,
            });
        }
        let lines = rows(&mut app);
        assert!(lines[16].contains("+55.898 million"), "{}", lines[16]);
        assert_eq!(lines[16].matches('+').count(), 1);
    }

    #[test]
    fn full_cookie_shower_resumes_after_toggling_graphics_and_skipping_frames() {
        let mut app = make_fresh_app(82, 67, true);
        app.game.on_menu = "prefs".into();
        app.game.season.clear();
        app.game.prefs.particles = true;
        app.game.cookies_ps = 1_000.0;
        // No individual falling sprites. Sample above the cookie and shine,
        // away from the ticker and counters, so only the shower can move.
        app.game.cookies = 0.0;
        let sample = |app: &mut App, tick| {
            app.game.t = tick;
            app.render_to_buffer();
            let p = app.screen.pixels.as_ref().unwrap();
            let start = (p.cols + 2) * p.size;
            p.colors[start..start + 12 * p.size].to_vec()
        };
        let before = sample(&mut app, 10);
        assert_ne!(before, sample(&mut app, 11));
        for pref in ["particles", "fancy", "fancy"] {
            app.dispatch_action(HitAction::TogglePref(pref.into()), 0, 0, false, false);
        }
        let off = sample(&mut app, 30);
        assert_ne!(off, before);
        assert_eq!(off, sample(&mut app, 60));
        app.dispatch_action(HitAction::TogglePref("particles".into()), 0, 0, false, false);
        let mut prev = sample(&mut app, 80);
        assert_ne!(prev, off);
        for tick in [84, 89, 95, 101, 109, 110] {
            let next = sample(&mut app, tick);
            assert_ne!(prev, next, "shower stalled at tick {tick}");
            prev = next;
        }
    }

    #[test]
    fn milk_rises_over_ticks_moves_and_disappears_when_disabled() {
        for high in [false, true] {
            let mut app = make_fresh_app(80, 36, high);
            app.game.prefs.fancy = false;
            app.game.prefs.particles = false;
            let dry = left_scene(&mut app, 26..31);
            app.game.achievements_owned = 25;
            app.tick_logic();
            assert_eq!(left_scene(&mut app, 26..31), dry);
            for _ in 0..150 { app.tick_logic(); }
            assert_ne!(left_scene(&mut app, 26..31), dry);
            let settled = left_scene(&mut app, 20..33);
            assert_eq!(left_scene(&mut app, 20..33), settled);
            app.game.t += 24;
            assert_ne!(left_scene(&mut app, 20..33), settled);
            app.dispatch_action(HitAction::TogglePref("milk".into()), 0, 0, false, false);
            assert_eq!(left_scene(&mut app, 26..31), dry);
            app.game.hard_reset_execute();
            assert_eq!(app.game.milk_hd, 0.0);
        }

        // Regression test: scrolling milk tiles must never open a 1px vertical seam
        // across odd/even ticks (previously `(-X.5).round()` vs `(+Y.5).round()` left a 1px slit).
        let mut app = make_fresh_app(100, 36, true);
        app.game.prefs.fancy = false;
        app.game.prefs.particles = false;
        app.game.achievements_owned = 100; // Plain/Chocolate milk tall enough to span several rows
        app.game.milk_progress = 4.0;
        app.game.milk_hd = 0.35;
        let sample_row = 30usize; // Deep inside the solid milk band, above bottom badges
        let left_cols = app.compute_layout().left.w as usize;
        for tick in 0..32u64 {
            app.game.t = tick;
            app.render_to_buffer();
            let (pw, _ph, rgba) = app.screen.render_to_rgba();
            let cw = app.screen.pixels.as_ref().unwrap().cw;
            let ch = app.screen.pixels.as_ref().unwrap().ch;
            let py = sample_row * ch + ch / 2;
            let max_px = (left_cols * cw).min(pw).saturating_sub(2);
            // Check horizontal continuity across the entire left-panel milk interior:
            // no single pixel column may suddenly drop to the blue wallpaper behind the milk.
            for px in 4..max_px {
                let i = (py * pw + px) * 4;
                let l = (py * pw + px - 1) * 4;
                let r = (py * pw + px + 1) * 4;
                let avg_b = (rgba[l + 2] as i32 + rgba[r + 2] as i32) / 2;
                let avg_r = (rgba[l] as i32 + rgba[r] as i32) / 2;
                let spike = (rgba[i] as i32 - avg_r).abs() + (rgba[i + 2] as i32 - avg_b).abs();
                assert!(
                    spike < 40,
                    "vertical milk seam detected at tick={tick}, px={px}: left=({},{},{}), mid=({},{},{}), right=({},{},{})",
                    rgba[l], rgba[l + 1], rgba[l + 2],
                    rgba[i], rgba[i + 1], rgba[i + 2],
                    rgba[r], rgba[r + 1], rgba[r + 2],
                );
            }
        }
    }

    #[test]
    fn faded_events_do_not_intercept_clicks_and_moving_events_follow_the_frame() {
        for mode in DisplayMode::ALL {
            let mut app = make_fresh_app(80, 24, mode == DisplayMode::Full);
            if mode == DisplayMode::Minimal {
                app.set_display_mode(DisplayMode::Minimal);
            }
            let id = app.game.spawn_shimmer("golden", "frenzy", Some(false), false, false);
            let key = format!("shimmer-{id}");
            app.game.shimmers[0].opacity = 0.01;
            app.render_to_buffer();
            assert!(app.screen.hits.find_by_id(&key).is_none());
            let event = &mut app.game.shimmers[0];
            event.life *= 0.5;
            event.opacity = 1.0;
            app.render_to_buffer();
            let hit = app.screen.hits.find_by_id(&key).unwrap();
            app.handle_mouse(mouse(MouseKind::Down, hit.x + hit.w / 2, hit.y + hit.h / 2));
            assert_eq!(app.game.golden_clicks, 1);
            assert!(app.game.has_buff("Frenzy").is_some());
            let id = app.game.spawn_shimmer("reindeer", "", None, false, false);
            let key = format!("shimmer-{id}");
            app.render_to_buffer();
            let before = app.screen.hits.find_by_id(&key).unwrap().x;
            app.game.shimmers[0].life *= 0.5;
            app.render_to_buffer();
            let hit = app.screen.hits.find_by_id(&key).unwrap();
            assert!(hit.x > before + 20);
            app.handle_mouse(mouse(MouseKind::Down, hit.x + hit.w / 2, hit.y + hit.h / 2));
            assert!(app.game.shimmers.is_empty());
        }
    }

    #[test]
    fn fresh_gameplay_clicks_particles_store_and_wizard_tower_upgrade() {
        let mut app = make_fresh_app(140, 40, true);
        app.render_to_buffer();

        // Click Big Cookie via keyboard Space + mouse click
        app.click_big_cookie(15, 18);
        assert!(app.game.cookies >= 1.0);
        assert_eq!(app.game.cookie_clicks, 1);
        assert!(!app.state.click_particles.is_empty());
        assert!(!app.state.crumb_particles.is_empty());

        // Grant cookies, buy Cursor, Grandma, Wizard tower (bid=7) with 1, Ctrl=10, Shift=100, Right-Click sell
        app.game.earn(1e12);
        app.dispatch_action(HitAction::BuyBuilding(0), 0, 0, false, false);
        assert_eq!(app.game.buildings[0].amount, 1);
        app.dispatch_action(HitAction::BuyBuilding(0), 0, 0, false, true); // Ctrl = 10
        assert_eq!(app.game.buildings[0].amount, 11);
        app.dispatch_action(HitAction::BuyBuilding(7), 0, 0, false, true); // 10 Wizard towers
        assert_eq!(app.game.buildings[7].amount, 10);
        app.dispatch_action(HitAction::SellBuilding(7), 0, 0, false, false); // Right-click sell 1
        assert_eq!(app.game.buildings[7].amount, 9);

        // Specifically verify clicking a Wizard tower upgrade ("Pointier hats") works cleanly!
        let wiz_uid = upgrade_id_by_name("Pointier hats").expect("Pointier hats upgrade exists");
        app.game.unlock("Pointier hats");
        app.game.rebuild_upgrades();
        let before_owned = app.game.upgrades_owned;
        let before_cookies = app.game.cookies;
        app.dispatch_action(HitAction::ClickUpgradeStore(wiz_uid), 0, 0, true, false);
        assert_eq!(app.game.cookies, before_cookies, "a vault gesture must not purchase an upgrade");
        assert!(!app.game.has("Pointier hats"));
        app.dispatch_action(HitAction::ClickUpgradeStore(wiz_uid), 0, 0, false, false);
        assert!(app.game.has("Pointier hats"), "Wizard tower upgrade should be purchased cleanly");
        assert_eq!(app.game.upgrades_owned, before_owned + 1);

        // Test Vaulting with Inspired checklist + Shift+Click
        let insp_uid = upgrade_id_by_name("Inspired checklist").expect("Inspired checklist exists");
        app.game.earn_upgrade(insp_uid);
        let beard_uid = upgrade_id_by_name("Beardlier beards").expect("Beardlier beards exists");
        app.game.unlock("Beardlier beards");
        app.dispatch_action(HitAction::ClickUpgradeStore(beard_uid), 0, 0, true, false);
        assert!(app.game.is_vaulted(beard_uid), "Shift+click should vault upgrade");
        app.dispatch_action(HitAction::ClickUpgradeStore(beard_uid), 0, 0, true, false);
        assert!(!app.game.is_vaulted(beard_uid), "Second Shift+click should unvault upgrade");

        // Test Choice Selector toggle upgrades (Milk selector, Jukebox)
        let juke_uid = upgrade_id_by_name("Jukebox").expect("Jukebox exists");
        app.dispatch_action(HitAction::ClickUpgradeStore(juke_uid), 0, 0, false, false);
        assert_eq!(app.game.choice_selector_on, juke_uid as i32);
        app.render_to_buffer();
        app.dispatch_action(HitAction::ClickUpgradeStore(juke_uid), 0, 0, false, false);
        assert_eq!(app.game.choice_selector_on, -1);
    }

    #[test]
    fn menus_secret_achievements_bakery_rename_and_open_sesame() {
        let mut app = make_fresh_app(140, 40, true);

        // Options menu & pref toggle & volume slider
        app.dispatch_action(HitAction::ShowMenu("prefs".into()), 0, 0, false, false);
        assert_eq!(app.game.on_menu, "prefs");
        let prev_fancy = app.game.prefs.fancy;
        app.dispatch_action(HitAction::TogglePref("fancy".into()), 0, 0, false, false);
        assert_ne!(app.game.prefs.fancy, prev_fancy);
        app.dispatch_action(HitAction::AdjustVolume(-15), 0, 0, false, false);
        app.render_to_buffer();

        // Stats tabs & secret achievement "Here you go"
        app.dispatch_action(HitAction::ShowMenu("stats".into()), 0, 0, false, false);
        app.dispatch_action(HitAction::StatsTab("achievs".into()), 0, 0, false, false);
        let hyg = ACHIEVEMENTS.iter().position(|a| a.name == "Here you go").expect("Here you go");
        app.dispatch_action(HitAction::ClickAchievCrate(hyg), 0, 0, false, false);
        assert!(app.game.has_achiev("Here you go"));
        app.render_to_buffer();

        // Info menu & secret achievement "Olden days"
        app.dispatch_action(HitAction::ShowMenu("log".into()), 0, 0, false, false);
        app.dispatch_action(HitAction::WinOldenDays, 0, 0, false, false);
        assert!(app.game.has_achiev("Olden days"));
        app.render_to_buffer();

        // Tiny cookie, Stifling the press (narrow window < 900px), & Tabloid addiction (50 clicks at normal width)
        app.dispatch_action(HitAction::ClickTinyCookie, 0, 0, false, false);
        assert!(app.game.has_achiev("Tiny cookie"));
        app.game.window_w = 800.0;
        app.dispatch_action(HitAction::ClickTicker, 0, 0, false, false);
        assert!(app.game.has_achiev("Stifling the press"));
        assert!(!app.game.has_achiev("Tabloid addiction"));
        app.game.window_w = 1200.0;
        for _ in 0..55 {
            app.dispatch_action(HitAction::ClickTicker, 0, 0, false, false);
        }
        assert!(app.game.has_achiev("Tabloid addiction"));

        // Bakery rename to "saysopensesame" activates Open Sesame dev panel
        app.open_name_bakery_prompt();
        app.render_to_buffer();
        app.state.prompt_input.value = "Ethan saysopensesame".into();
        app.dispatch_action(HitAction::NameBakeryConfirm, 0, 0, false, false);
        assert!(app.game.sesame, "Bakery name containing 'saysopensesame' should enable Open Sesame");
        app.render_to_buffer();
    }

    #[test]
    fn shimmers_wrinklers_gifts_and_sleep_mode() {
        let mut app = make_fresh_app(140, 40, true);
        app.game.earn(1e9);

        // Spawn & click Golden Cookie
        let sid = app.game.spawn_shimmer("golden", "frenzy", Some(false), false, false);
        app.render_to_buffer();
        app.dispatch_action(HitAction::ClickShimmer(sid), 50, 15, false, false);
        assert_eq!(app.game.golden_clicks, 1);
        assert!(app.game.shimmers.is_empty());

        // Spawn & pop a Wrinkler
        app.game.elder_wrath = 1;
        app.game.wrinklers[0].phase = 2;
        app.game.wrinklers[0].sucked = 5000.0;
        app.game.wrinklers[0].hp = 1.0;
        let before = app.game.cookies;
        app.dispatch_action(HitAction::ClickWrinkler(0), 20, 20, false, false);
        assert!(app.game.cookies > before);

        // Wrapping paper: wrap -> decode -> clear cooldown -> redeem
        let wrap_uid = upgrade_id_by_name("Wrapping paper").expect("Wrapping paper exists");
        app.game.earn_upgrade(wrap_uid);
        let code = app.game.wrap_gift(500, "Have some cookies!", 0).expect("wrap_gift");
        let decoded = app.game.decode_gift_code(&code).expect("decode_gift_code");
        assert_eq!(decoded.cookies, 500);
        assert_eq!(decoded.message, "Have some cookies!");
        app.game.buffs.clear();
        let redeemed = app.game.redeem_gift(&code).expect("redeem_gift");
        assert_eq!(redeemed.cookies, 500);
        assert!(app.game.has_achiev("No time like the present"));

        // Sleep mode overlay & Enter to resume
        app.game.timedout = true;
        app.render_to_buffer();
        app.handle_key(KeyEvent {
            name: "enter".into(),
            ctrl: false,
            shift: false,
            alt: false,
            ch: String::new(),
        });
        assert!(!app.game.timedout);
    }

    #[test]
    fn garden_seed_harvest_targets_only_mature_matches_in_each_layout() {
        for (cols, rows, mode) in [
            (75, 18, DisplayMode::Classic),
            (75, 18, DisplayMode::Minimal),
            (160, 40, DisplayMode::Full),
        ] {
            let mut app = make_fresh_app(cols, rows, mode == DisplayMode::Full);
            if mode == DisplayMode::Minimal {
                app.set_display_mode(mode);
            }
            app.game.get_free_building(2, 1);
            app.game.buildings[2].level = 9;
            app.game.notes.clear();
            app.state.open_minigame = Some("Farm".into());
            app.state.minigame_expanded = true;
            app.game.garden.unlocked_seeds.fill(true);
            app.game.garden.unlocked_seeds[1] = false;
            app.game.garden.unlocked_seeds[33] = false;
            app.state.scroll_set("gardenSeeds", 100);
            app.game.garden.plot[0][..4].copy_from_slice(&[[33, 75], [33, 90], [33, 74], [1, 90]]);
            app.game.garden.seed_selected = 0;
            app.render_to_buffer();
            let (x, y) = target(&app, "gardenSeedBtn-32");
            app.handle_mouse(MouseEvent { shift: true, ctrl: true, ..mouse(MouseKind::Down, x, y) });
            assert_eq!(app.game.garden.plot[0][..4], [[0, 0], [0, 0], [33, 74], [1, 90]]);
            assert_eq!(app.game.garden.seed_selected, 0);
        }
    }

    #[test]
    fn garden_ctrl_click_on_plot_only_harvests_that_tile() {
        let mut app = make_fresh_app(75, 18, false);
        app.game.buildings[2].level = 9;
        app.game.garden.plot[0][..3].fill([1, 90]);
        app.dispatch_action(HitAction::GardenClickTile(0, 0), 0, 0, false, true);
        assert_eq!(app.game.garden.plot[0][..3], [[0, 0], [1, 90], [1, 90]]);
        app.dispatch_action(HitAction::GardenClickTile(1, 0), 0, 0, true, true);
        assert_eq!(app.game.garden.plot[0][..3], [[0, 0], [0, 0], [1, 90]]);
    }

    #[test]
    fn all_four_minigames_interactive_flows() {
        let mut app = make_fresh_app(140, 40, true);
        app.game.earn(1e15);
        for bid in 0..8 {
            app.game.get_free_building(bid, 50);
            app.game.buildings[bid].level = 5;
        }
        app.game.gain_lumps(10.0);
        app.game.calculate_gains();
        for _ in 0..10 {
            app.tick_logic();
        }

        // 1. Garden: select Baker's wheat (0), plant at (1,1), switch soil, freeze, harvest all
        app.state.open_minigame = Some("Farm".into());
        app.dispatch_action(HitAction::GardenClickSeed(0), 0, 0, false, false);
        assert_eq!(app.game.garden.seed_selected, 0);
        app.dispatch_action(HitAction::GardenClickTile(1, 1), 0, 0, false, false);
        assert_eq!(app.game.garden_get_tile(1, 1)[0], 1);
        app.dispatch_action(HitAction::GardenSwitchSoil(1), 0, 0, false, false);
        app.dispatch_action(HitAction::GardenToggleFreeze, 0, 0, false, false);
        assert!(app.game.garden.freeze);
        app.render_to_buffer();
        app.dispatch_action(HitAction::GardenHarvestAll, 0, 0, true, true);

        // 2. Stock Market: toggle chart, buy stock, advance 1 market tick, sell stock, buy broker, hide/solo
        app.state.open_minigame = Some("Bank".into());
        app.dispatch_action(HitAction::MarketChartMode, 0, 0, false, false);
        app.dispatch_action(HitAction::MarketTrade(0, 5), 0, 0, false, false);
        assert_eq!(app.game.market.goods[0].stock, 5);
        // Authentic Cookie Clicker rule: cannot sell on the exact same market tick you bought (`last == 1`)
        app.dispatch_action(HitAction::MarketTrade(0, -2), 0, 0, false, false);
        assert_eq!(app.game.market.goods[0].stock, 5);
        app.game.market_tick();
        app.dispatch_action(HitAction::MarketTrade(0, -2), 0, 0, false, false);
        assert_eq!(app.game.market.goods[0].stock, 3);
        app.dispatch_action(HitAction::MarketBuyBroker, 0, 0, false, false);
        assert!(app.game.market.brokers >= 1);
        app.dispatch_action(HitAction::MarketToggleHide(0), 0, 0, true, false); // Solo CRL
        assert!(!app.game.market.goods[0].hidden);
        assert!(app.game.market.goods[1].hidden);
        app.dispatch_action(HitAction::MarketShowAll, 0, 0, false, false);
        assert!(!app.game.market.goods[1].hidden);
        app.render_to_buffer();

        // 3. Pantheon: select god 0 -> click slot 0 -> unslot
        app.state.open_minigame = Some("Temple".into());
        app.dispatch_action(HitAction::PantheonClickGod(0), 0, 0, false, false);
        app.dispatch_action(HitAction::PantheonClickSlot(0), 0, 0, false, false);
        assert_eq!(app.game.pantheon.slot[0], 0);
        app.render_to_buffer();
        app.dispatch_action(HitAction::PantheonUnslot(0), 0, 0, false, false);
        assert_eq!(app.game.pantheon.slot[0], -1);

        // 4. Grimoire: cast Conjure Baked Goods (0) and Gambler's Fever Dream (6) + tick 35 frames
        app.state.open_minigame = Some("Wizard tower".into());
        app.game.grimoire.magic = app.game.grimoire.magic_m;
        let cast_before = app.game.grimoire.spells_cast;
        app.dispatch_action(HitAction::GrimoireCastSpell(0), 0, 0, false, false);
        assert!(app.game.grimoire.spells_cast > cast_before);
        app.game.grimoire.magic = app.game.grimoire.magic_m;
        app.dispatch_action(HitAction::GrimoireCastSpell(6), 0, 0, false, false);
        for _ in 0..35 {
            app.tick_logic();
        }
        assert!(app.game.grimoire.pending_gambler_spells.is_empty(), "Gambler delayed cast should resolve within 35 ticks");
        app.render_to_buffer();
    }

    #[test]
    fn ascension_protects_last_save_until_reincarnation() {
        let mut app = make_fresh_app(140, 40, false);
        let dir = std::env::temp_dir().join(format!("cookie-ascend-{}-{}", std::process::id(), now_ms()));
        fs::create_dir(&dir).unwrap();
        app.save_path = dir.join("save.txt");
        app.opts.ephemeral = false;
        let original = app.game.write_save(1);
        fs::write(&app.save_path, &original).unwrap();
        app.game.earn(12345.0);
        for (timer, on_ascend) in [(1, false), (0, true)] {
            app.game.ascend_timer = timer;
            app.game.on_ascend = on_ascend;
            for name in ["s", "e", "o"] {
                app.handle_key(KeyEvent {
                    name: name.into(), ctrl: true, shift: false, alt: false, ch: String::new(),
                });
                assert!(!app.game.prompt_on);
            }
            for action in [HitAction::OpenSaveFileModal, HitAction::OpenLoadFileModal] {
                app.dispatch_action(action, 0, 0, false, false);
                assert!(app.state.custom_modal.is_none());
            }
            assert!(!app.save_now());
            assert!(app.save_to_file(&dir.join("export.txt")).is_err());
            assert!(!app.import_save_str(&original));
            app.save_and_quit();
            assert!(app.quit_requested);
            app.quit_requested = false;
            assert_eq!(fs::read_to_string(&app.save_path).unwrap(), original);
        }
        app.game.reincarnate(true);
        assert!(app.save_now());
        assert_ne!(fs::read_to_string(&app.save_path).unwrap(), original);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ascension_permanent_slot_changes_only_on_confirmation() {
        let mut app = make_fresh_app(140, 40, false);
        app.game.on_ascend = true;
        let node = upgrade_id_by_name("Permanent upgrade slot II").unwrap();
        let uid = upgrade_id_by_name("Reinforced index finger").unwrap();
        for id in [node, uid] {
            app.game.upgrades[id].bought = true;
            app.game.upgrades[id].unlocked = true;
        }
        let click = |app: &mut App, act| app.dispatch_action(act, 0, 0, false, false);
        click(&mut app, HitAction::AscendClickNode(node));
        click(&mut app, HitAction::PermaPick(uid, 1));
        click(&mut app, HitAction::ClosePrompt);
        assert_eq!(app.game.permanent_upgrades[1], -1);
        click(&mut app, HitAction::AscendClickNode(node));
        assert_eq!(app.game.selecting_permanent_upgrade, -1);
        click(&mut app, HitAction::PermaPick(uid, 1));
        app.render_to_buffer();
        app.handle_key(KeyEvent {
            name: "enter".into(), ctrl: false, shift: false, alt: false, ch: String::new(),
        });
        assert_eq!(app.game.permanent_upgrades[1], uid as i32);
        click(&mut app, HitAction::AscendClickNode(node));
        click(&mut app, HitAction::PermaClear(1));
        click(&mut app, HitAction::ClosePrompt);
        assert_eq!(app.game.permanent_upgrades[1], uid as i32);
        click(&mut app, HitAction::AscendClickNode(node));
        click(&mut app, HitAction::PermaClear(1));
        click(&mut app, HitAction::PermaConfirm(1));
        assert_eq!(app.game.permanent_upgrades[1], -1);
    }

    #[test]
    fn ascension_constellation_pan_zoom_and_reincarnate() {
        let mut app = make_fresh_app(140, 40, true);
        app.game.earn(1e15);
        app.game.on_ascend = true;
        app.game.build_ascend_tree();
        app.render_to_buffer();

        let prev_zoom = app.state.ascend_cam.zoom;
        app.dispatch_action(HitAction::AscendZoom(1.2), 0, 0, false, false);
        assert!(app.state.ascend_cam.zoom > prev_zoom);
        app.dispatch_action(HitAction::AscendRefocus, 0, 0, false, false);
        assert_eq!(app.state.ascend_cam.zoom, 1.0);

        app.dispatch_action(HitAction::AscendReincarnate, 0, 0, false, false);
        // Confirm reincarnate prompt (Option 0 = Yes)
        app.dispatch_action(HitAction::PromptOption(0), 0, 0, false, false);
        assert!(!app.game.on_ascend);
        app.render_to_buffer();
    }

    #[test]
    fn startup_refuses_invalid_profiles_and_preserves_import_sources() {
        let dir = std::env::temp_dir().join(format!("cookie-profile-{}-{}", std::process::id(), now_ms()));
        fs::create_dir(&dir).unwrap();
        let steam = dir.join("save.cki");
        let local = dir.join("save.txt");
        let paths = AppPaths {
            custom_assets_dir: None,
            steam_save_path: Some(steam.clone()),
            tui_data_dir: dir.clone(),
            default_save_path: local.clone(),
            storage_path: dir.join("storage.json"),
        };
        let mut opts = AppOptions { headless: true, ..Default::default() };
        let mut original = GameState::new();
        original.bakery_name = "Test bakery".into();
        original.earn(1e30);
        // Use a purchase so its building achievements are awarded before export.
        assert_eq!(original.buy_building(19, Some(5)), 5);
        original.earn_upgrade(0);
        original.win_id(0);
        original.calculate_gains();
        let exported = original.write_save(1);
        fs::write(&steam, &exported).unwrap();
        fs::write(&local, "damaged").unwrap();
        assert!(App::with_paths(opts.clone(), paths.clone()).is_err());
        opts.import_save_file = Some(dir.join("missing.txt"));
        assert!(App::with_paths(opts.clone(), paths.clone()).is_err());
        opts.import_save_file = Some(local.clone());
        assert!(App::with_paths(opts.clone(), paths.clone()).is_err());
        assert_eq!(fs::read_to_string(&local).unwrap(), "damaged");
        assert!(!paths.storage_path.exists());

        opts.import_save_file = None;
        opts.import_steam = true;
        let mut app = App::with_paths(opts.clone(), paths.clone()).unwrap();
        assert_eq!(app.game.bakery_name, original.bakery_name);
        assert_eq!(app.game.buildings[19].amount, 5);
        assert_eq!(app.game.upgrades_owned, original.upgrades_owned);
        assert_eq!(app.game.achievements_owned, original.achievements_owned);
        assert!(app.game.cookies_ps > 0.0);
        assert!(app.save_to_file(&steam).is_err());
        assert!(app.save_to_file(&paths.storage_path).is_err());
        assert!(app.save_now());
        assert_eq!(fs::read_to_string(&steam).unwrap(), exported);
        opts.import_steam = false;
        let mut resumed = App::with_paths(opts, paths).unwrap();
        assert_eq!(resumed.game.bakery_name, app.game.bakery_name);
        assert_eq!(resumed.game.upgrades_owned, app.game.upgrades_owned);
        assert_eq!(resumed.game.achievements_owned, app.game.achievements_owned);
        resumed.save_path = local.join("cannot-write-here");
        resumed.handle_key(KeyEvent {
            name: "c".into(), ctrl: true, shift: false, alt: false, ch: String::new(),
        });
        assert!(!resumed.quit_requested, "a failed save must leave the game open");
        assert!(resumed.game.notes.iter().any(|note| note.title == "Save Error"));
        fs::remove_dir_all(dir).unwrap();
    }

    fn mouse(kind: MouseKind, x: i32, y: i32) -> MouseEvent {
        MouseEvent { kind, x, y, button: 0, shift: false, alt: false, ctrl: false }
    }

    fn target(app: &App, id: &str) -> (i32, i32) {
        let hit = app.screen.hits.find_by_id(id).unwrap_or_else(|| panic!("missing {id}"));
        (hit.x + hit.w / 2, hit.y + hit.h / 2)
    }

    #[test]
    fn classic_bulk_purchase_survives_stacked_controls_and_compact_reflow() {
        let mut app = make_fresh_app(80, 24, false);
        app.game.earn(1e30);
        app.game.refresh_store();
        app.game.notes.clear();
        for (cols, rows, compact) in [(50, 18, false), (80, 24, true), (140, 40, false)] {
            app.handle_resize(cols, rows);
            app.state.compact_store = compact;
            app.render_to_buffer();
            for (id, qty) in [("storeBulk-100", 100), ("storeBulk-1", 1)] {
                let (x, y) = target(&app, id);
                app.handle_mouse(mouse(MouseKind::Down, x, y));
                app.render_to_buffer();
                let before = app.game.buildings[0].amount;
                let (x, y) = target(&app, "product-0");
                app.handle_mouse(mouse(MouseKind::Down, x, y));
                assert_eq!(app.game.buildings[0].amount, before + qty, "{id} at {cols}×{rows}");
                app.game.notes.clear();
                app.render_to_buffer();
            }
        }
    }

    #[test]
    fn minimal_keeps_hover_and_purchases_after_reflow_and_restores_full() {
        let mut app = make_fresh_app(120, 36, true);
        app.game.earn(1e15);
        app.game.refresh_store();
        for id in 0..35 { app.game.unlock_id(id); }
        app.game.rebuild_upgrades();
        app.game.notes.clear();
        app.render_to_buffer();
        let mut out = String::new();
        app.screen.render_diff(&mut out);
        app.handle_key(KeyEvent { name: "f7".into(), ch: String::new(), ctrl: false, shift: false, alt: false });
        app.handle_graphics_report(GraphicsReport { sixel: Some(true), width: Some(9), height: Some(19), ..Default::default() });
        app.state.upgrades_expanded = true;
        for (cols, rows, compact) in [(75, 18, false), (80, 24, true), (140, 40, false)] {
            app.handle_resize(cols, rows);
            app.state.compact_store = compact;
            app.render_to_buffer();
            app.screen.render_diff(&mut out);
            assert!(app.screen.pixels.is_none() && out.contains("Cursor"));
            let (x, y) = target(&app, "product-0");
            app.handle_mouse(mouse(MouseKind::Move, x, y));
            app.render_to_buffer();
            let tip = app.state.tooltip_rect.expect("building tooltip");
            assert!(!tip.contains(x, y));
            let before = app.game.buildings[0].amount;
            app.handle_mouse(MouseEvent { ctrl: true, ..mouse(MouseKind::Down, x, y) });
            assert_eq!(app.game.buildings[0].amount, before + 10);
            app.handle_mouse(MouseEvent { button: 2, ..mouse(MouseKind::Down, x, y) });
            assert_eq!(app.game.buildings[0].amount, before + 9);
            app.game.notes.clear();
        }
        let (x, y) = target(&app, "bigCookie");
        app.handle_mouse(mouse(MouseKind::Down, x, y));
        assert_eq!(app.game.cookie_clicks, 1);
        let (x, y) = target(&app, "navPrefs");
        app.handle_mouse(mouse(MouseKind::Down, x, y));
        app.render_to_buffer();
        let (x, y) = target(&app, "optionsSection-view");
        app.handle_mouse(mouse(MouseKind::Down, x, y));
        app.render_to_buffer();
        let (x, y) = target(&app, "displayMode-full");
        app.handle_mouse(mouse(MouseKind::Down, x, y));
        app.render_to_buffer();
        assert!(app.screen.pixels.is_some());
        assert_eq!(app.game.on_menu, "prefs");
        assert_eq!(app.game.cookie_clicks, 1);
        assert_eq!(app.game.buildings[0].amount, 27);
    }

    fn press(app: &mut App, name: &str, shift: bool) {
        app.handle_key(KeyEvent { name: name.into(), ch: name.into(), ctrl: false, shift, alt: false });
    }

    fn focus_control(app: &mut App, id: &str) {
        app.render_to_buffer();
        for _ in 0..app.screen.hits.regions.len() {
            press(app, "tab", false);
            if app.state.minigame_focus == id {
                app.render_to_buffer();
                return;
            }
        }
        panic!("cannot focus {id} in {:?}", app.state.effective_display);
    }

    #[test]
    fn minigame_keyboard_actions_follow_focus_across_layouts() {
        for mode in [DisplayMode::Minimal, DisplayMode::Classic, DisplayMode::Full] {
            let mut app = make_fresh_app(140, 40, mode == DisplayMode::Full);
            if mode == DisplayMode::Minimal { app.set_display_mode(mode); }
            app.game.earn(1e15);
            for bid in 0..8 {
                app.game.get_free_building(bid, 50);
                app.game.buildings[bid].level = 9;
            }
            app.game.calculate_gains();
            for _ in 0..10 { app.tick_logic(); }
            app.game.notes.clear();
            app.state.minigame_expanded = true;
            press(&mut app, "1", false);
            focus_control(&mut app, "gardenSeedBtn-0");
            press(&mut app, "tab", false);
            press(&mut app, "tab", true);
            press(&mut app, "enter", false);
            assert_eq!(app.game.garden.seed_selected, 0);
            focus_control(&mut app, "gardenTile-1-1");
            press(&mut app, "enter", false);
            assert_eq!(app.game.garden.plot[1][1][0], 1);
            app.game.garden.plot[1][1][1] = 90;
            focus_control(&mut app, "gardenSeedBtn-0");
            press(&mut app, "z", false);
            assert_eq!(app.game.garden.plot[1][1], [0, 0]);

            press(&mut app, "2", false);
            focus_control(&mut app, "mktAct-0-1");
            press(&mut app, "enter", false);
            assert_eq!(app.game.market.goods[0].stock, 1);

            press(&mut app, "3", false);
            focus_control(&mut app, "pantheonGod-0");
            press(&mut app, "enter", false);
            focus_control(&mut app, "pantheonSlot-0");
            press(&mut app, "enter", false);
            assert_eq!(app.game.pantheon.slot[0], 0);

            press(&mut app, "4", false);
            app.game.grimoire.magic = app.game.grimoire.magic_m;
            focus_control(&mut app, "grimoireSpellBtn-0");
            app.handle_resize(120, 32);
            press(&mut app, "enter", false);
            assert_eq!(app.game.grimoire.spells_cast, 1);
            assert_eq!(app.game.cookie_clicks, 0);
            press(&mut app, "escape", false);
            press(&mut app, "enter", false);
            assert_eq!(app.game.cookie_clicks, 1);
        }
    }

    #[test]
    fn small_window_can_pick_last_language_and_recover_saved_panel() {
        let mut app = make_probing_app(30, 12, Some(DisplayMode::Minimal));
        app.dispatch_action(HitAction::ShowLangSelection, 0, 0, false, false);
        app.render_to_buffer();
        for _ in 0..3 { press(&mut app, "pagedown", false); }
        app.render_to_buffer();
        let (x, y) = target(&app, "langPick-NO");
        app.handle_mouse(mouse(MouseKind::Down, x, y));
        assert_eq!(app.game.loc.lang_id, "NO");
        assert!(!app.game.prompt_on);
        app.game.earn(1e15);
        app.game.get_free_building(2, 5);
        app.game.buildings[2].level = 1;
        press(&mut app, "1", false);
        let save = app.game.write_save(1);
        press(&mut app, "1", false);
        let old_news = app.game.ticker.clone();
        assert!(app.import_save_str(&save));
        assert_ne!(app.game.ticker, old_news);
        assert_eq!(app.state.open_minigame.as_deref(), Some("Farm"));
        app.render_to_buffer();
        target(&app, "mgClose");
    }

    #[test]
    fn crowded_muted_shelf_leaves_room_for_minigame_and_scrolls_to_last_badge() {
        for full in [false, true] {
            let mut app = make_fresh_app(75, 21, full);
            if !full { app.set_display_mode(DisplayMode::Minimal); }
            for b in &mut app.game.buildings[1..] {
                b.amount = 1;
                b.muted = true;
            }
            app.game.buildings[7].level = 1;
            app.state.open_minigame = Some("Wizard tower".into());
            app.game.notes.clear();
            app.render_to_buffer();
            if full {
                // `.row.muted{display:none}` hides the row with its minigame.
                assert!(app.screen.hits.find_by_id("grimoireSpellBtn-0").is_none());
            } else {
                target(&app, "grimoireSpellBtn-0");
            }
            let (x, y) = target(&app, "mutedScroll");
            for _ in 0..8 {
                app.handle_mouse(mouse(MouseKind::WheelDown, x, y));
            }
            app.render_to_buffer();
            let (x, y) = target(&app, "muteBld-19");
            app.handle_mouse(mouse(MouseKind::Down, x, y));
            assert!(!app.game.buildings[19].muted);
        }
    }

    #[test]
    fn narrow_shortcuts_reveal_their_controls_and_scroll_only_the_visible_pane() {
        let mut app = make_probing_app(80, 24, Some(DisplayMode::Minimal));
        let key = |app: &mut App, name: &str| {
            app.handle_key(KeyEvent { name: name.into(), ch: name.into(), ctrl: false, shift: false, alt: false });
            app.render_to_buffer();
        };
        app.game.earn(1e15);
        app.game.get_free_building(5, 1);
        app.game.buildings[5].level = 1;
        app.game.notes.clear();
        key(&mut app, "o");
        app.handle_resize(20, 10);
        app.render_to_buffer();
        key(&mut app, "tab");
        key(&mut app, "tab");
        let (_, y) = target(&app, "displayMode-minimal");
        assert!(y < 10);
        key(&mut app, "right");
        target(&app, "product-0");
        key(&mut app, "down");
        assert!(app.screen.hits.find_by_id("product-0").is_none());
        target(&app, "product-1");
        key(&mut app, "right");
        target(&app, "bigCookie");
        key(&mut app, "o");
        target(&app, "displayMode-minimal");
        app.handle_resize(32, 20);
        key(&mut app, "2");
        target(&app, "marketChartModeBtn");
        key(&mut app, "left");
        target(&app, "bigCookie");
        key(&mut app, "2");
        target(&app, "marketChartModeBtn");
    }

    #[test]
    fn minimal_crowded_bakery_keeps_individual_wrinklers_and_special_tabs_clickable() {
        for (cols, rows) in [(75, 18), (80, 24)] {
            let mut app = make_fresh_app(cols, rows, false);
            app.set_display_mode(DisplayMode::Minimal);
            app.game.elder_wrath = 3;
            app.game.special_tabs = vec!["santa".into(), "dragon".into()];
            app.game.dragon_level = cookie_engine::data::DRAGON_LEVELS.len() - 1;
            app.game.gain_buff("frenzy", 77.0, 7.0, 0.0, 0.0);
            app.game.gain_buff("click frenzy", 13.0, 777.0, 0.0, 0.0);
            for wrinkler in &mut app.game.wrinklers {
                wrinkler.phase = 2;
                wrinkler.close = 1.0;
            }
            app.game.notes.clear();
            app.render_to_buffer();
            for id in 0..app.game.wrinklers.len() {
                let hit = app.screen.hits.regions.iter().find(|r| matches!(r.on_click, Some(HitAction::ClickWrinkler(i)) if i == id)).unwrap();
                app.handle_mouse(mouse(MouseKind::Down, hit.x + hit.w / 2, hit.y + hit.h / 2));
                assert_eq!(app.game.wrinklers[id].clicks, 1);
            }
            for tab in ["dragon", "santa"] {
                let hit = app.screen.hits.regions.iter().find(|r| matches!(&r.on_click, Some(HitAction::ToggleSpecialTab(t)) if t == tab)).unwrap();
                app.handle_mouse(mouse(MouseKind::Down, hit.x, hit.y));
                assert_eq!(app.game.special_tab, tab);
                app.render_to_buffer();
                let close = app.screen.hits.regions.iter().find(|r| matches!(r.on_click, Some(HitAction::CloseSpecialTab))).unwrap();
                app.handle_mouse(mouse(MouseKind::Down, close.x, close.y));
                assert!(app.game.special_tab.is_empty());
                app.render_to_buffer();
            }
        }
    }

    #[test]
    fn shrink_restore_discards_stale_hits_and_keeps_viewport_coordinates() {
        let mut out = String::new();
        let mut app = make_fresh_app(92, 70, true);
        app.game.spawn_shimmer("golden", "frenzy", Some(false), false, false);
        app.game.shimmers[0].x = 460.0;
        app.game.shimmers[0].y = 700.0;
        app.game.shimmers[0].opacity = 1.0;
        app.render_to_buffer();
        app.screen.render_diff(&mut out);
        assert!(out.contains("\x1b[2J"));
        let hit = app.screen.hits.find_by_id("bigCookie").unwrap();
        let center = (hit.x + hit.w / 2, hit.y + hit.h / 2);
        assert!(hit.w >= app.compute_layout().left.w - 2 && center.1 < 32);
        app.state.mouse.down = true;
        app.state.ascend_pending_node = Some(("node".into(), 0));
        for (cols, rows) in [(12, 6), (1, 1), (74, 40), (120, 17)] {
            app.handle_resize(cols, rows);
            assert!(app.screen.hits.regions.is_empty());
            assert!(!app.state.mouse.down && app.state.ascend_pending_node.is_none());
            app.render_to_buffer();
            assert_eq!((app.screen.width, app.screen.height), (cols, rows));
            app.screen.render_diff(&mut out);
            assert!(out.contains("\x1b[2J"));
            let before_clicks = app.game.cookie_clicks;
            let on_live_cookie = app
                .screen
                .hits
                .find_by_id("bigCookie")
                .is_some_and(|h| h.contains(center.0, center.1));
            app.handle_mouse(mouse(MouseKind::Down, center.0, center.1));
            assert_eq!(app.game.cookie_clicks, before_clicks + u64::from(on_live_cookie));
        }
        let clicks_before_restore = app.game.cookie_clicks;
        app.handle_resize(92, 70);
        app.handle_mouse(mouse(MouseKind::Down, center.0, center.1));
        assert_eq!(app.game.cookie_clicks, clicks_before_restore + 1);
        app.screen.render_diff(&mut out);
        assert!(out.contains("\x1b[2J"));
        app.handle_graphics_report(GraphicsReport { width: Some(8), height: Some(20), ..Default::default() });
        assert_eq!((app.game.window_w, app.game.window_h), (736.0, 1400.0));
        assert!((app.game.shimmers[0].x - 368.0).abs() < 0.001);
        assert!((app.game.shimmers[0].y - 700.0).abs() < 0.001);
        app.handle_mouse(mouse(MouseKind::Down, 1, 1));
        assert_eq!((app.game.mouse_x, app.game.mouse_y), (12.0, 30.0));
        app.set_display_mode(DisplayMode::Classic);
        app.render_to_buffer();
        let cookie = app.screen.hits.find_by_id("bigCookie").unwrap();
        // The enclosing rectangle includes partially covered cells. Measure
        // the actual clickable diameters through the center, not that rectangle.
        let width = (cookie.x..cookie.x + cookie.w)
            .filter(|&x| cookie.contains(x, cookie.y + cookie.h / 2)).count() as i32;
        let height = (cookie.y..cookie.y + cookie.h)
            .filter(|&y| cookie.contains(cookie.x + cookie.w / 2, y)).count() as i32;
        assert!(width >= app.compute_layout().left.w - 2);
        assert!((width * 8 - height * 20).abs() <= 10);
        assert!(!cookie.contains(cookie.x, cookie.y));
        app.set_display_mode(DisplayMode::Full);
        app.handle_graphics_report(GraphicsReport { width: Some(65), ..Default::default() });
        assert!(app.screen.pixels.is_none());
        assert!(matches!(app.state.full_status, FullStatus::InvalidCellSize { cw: 65, .. }));
        app.render_to_buffer();
        app.screen.render_diff(&mut out);
        assert!(out.contains("\x1b[2J"));
    }

    #[test]
    fn store_and_stats_crates_stay_square_and_clickable_after_reflow() {
        let mut app = make_fresh_app(90, 70, true);
        app.game.earn(1e20);
        app.game.earn_upgrade(0);
        for id in 1..35 {
            app.game.unlock_id(id);
        }
        app.game.rebuild_upgrades();
        app.game.store_bulk_button(1);
        app.game.notes.clear();
        for (cols, rows, cw, ch) in [(90, 70, 10, 20), (75, 18, 8, 20), (125, 32, 12, 18), (80, 24, 9, 18)] {
            app.handle_resize(cols, rows);
            app.handle_graphics_report(GraphicsReport { width: Some(cw), height: Some(ch), ..Default::default() });
            app.state.upgrades_expanded = true;
            app.game.on_menu = "stats".into();
            let css = full::View::of(&app.screen).expect("Full mode at every size").css;
            for tab in ["upgrades", "achievs"] {
                app.state.stats_tab = tab.into();
                app.render_to_buffer();
                // A short #centerArea may need scrolling to reach the first crates.
                for _ in 0..40 {
                    if app.screen.hits.regions.iter().any(|r| r.id.starts_with("crate-")) {
                        break;
                    }
                    let y = app.state.scroll_get("stats");
                    app.state.scroll_set("stats", y + 40);
                    app.render_to_buffer();
                }
                let hits = &app.screen.hits;
                let crates: Vec<_> = hits
                    .regions
                    .iter()
                    .filter(|r| r.id.starts_with("upgrade-store-") || r.id.starts_with("crate-"))
                    .collect();
                assert!(crates.iter().any(|r| r.id.starts_with("upgrade-store-")), "store crates at {cols}x{rows}");
                assert!(crates.iter().any(|r| r.id.starts_with("crate-")), "{tab} crates at {cols}x{rows}");
                for r in crates {
                    // `.crate` hovers through its 60px `:before` frame; `.noFrame`
                    // crates (Statistics) are the bare 48px box.
                    let px = r.px.expect("Full-mode hit keeps its CSS box");
                    let sizes: &[f64] = if r.id.starts_with("upgrade-store-") { &[60.0] } else { &[48.0, 60.0] };
                    let whole = sizes.iter().any(|&s| px[2] == s && px[3] == s);
                    // A crate cut by its scroll box keeps its width, or its height.
                    let cut = sizes.iter().any(|&s| (px[2] == s && px[3] < s) || (px[3] == s && px[2] < s));
                    assert!(whole || cut, "{} is {}x{} at {cols}x{rows}", r.id, px[2], px[3]);
                    let cells = css.cells(&crate::ui::css::PxRect::new(px[0], px[1], px[2], px[3]));
                    if !whole || (cells.x, cells.y, cells.w, cells.h) != (r.x, r.y, r.w, r.h) {
                        continue;
                    }
                    let target = hits.hit_test(r.x + r.w / 2, r.y + r.h / 2, |hit| hit.on_click.is_some()).unwrap();
                    assert_eq!(target.id, r.id, "at {cols}x{rows}");
                }
                // Expanded upgrade sections can push the store below the fold.
                if let (Some(controls), Some(product)) = (hits.find_by_id("storeBulk-All"), hits.find_by_id("product-0")) {
                    assert!(product.y >= controls.y + controls.h - 1 && product.y < rows as i32);
                }
            }
        }
    }

    #[test]
    fn resized_minigames_keep_controls_inside_the_center_pane() {
        let mut app = make_fresh_app(75, 18, false);
        for bid in 0..20 {
            app.game.get_free_building(bid, 15);
            app.game.buildings[bid].level = 10;
        }
        app.game.garden.unlocked_seeds.fill(true);
        for good in &mut app.game.market.goods {
            good.active = true;
        }
        app.game.market.office_level = 5;
        app.game.notes.clear();
        app.state.save_path_display = "測試/é/".repeat(25);
        for (cols, rows, minimal) in [
            (75, 18, false), (80, 24, false), (92, 70, false), (212, 32, false), (75, 18, false),
            (75, 18, true), (80, 24, true), (92, 70, true), (212, 32, true), (75, 18, true),
        ] {
            let target_mode = if minimal { DisplayMode::Minimal } else { DisplayMode::Classic };
            if app.state.effective_display != target_mode {
                app.set_display_mode(target_mode);
            }
            app.handle_resize(cols, rows);
            let mid = app.compute_layout().mid;
            assert!(mid.w >= 24);
            for (name, target) in [("Farm", "gardenTile-5-5"), ("Bank", "mktAct-0--10000"),
                                   ("Temple", "pantheonSlot-2"), ("Wizard tower", "grimoireSpellBtn-0")] {
                app.state.open_minigame = Some(name.into());
                app.state.scroll_set("market", 0);
                app.render_to_buffer();
                for id in ["mgClose", "mgExpand", target] {
                    let region = app.screen.hits.find_by_id(id).unwrap_or_else(|| panic!("missing {id} at {cols}x{rows}"));
                    assert!(mid.contains(region.x, region.y) && mid.contains(region.x + region.w - 1, region.y + region.h - 1));
                }
                if name == "Bank" && cols == 75 {
                    let hit = app.screen.hits.find_by_id("marketScroll").unwrap();
                    app.handle_mouse(mouse(MouseKind::WheelDown, hit.x, hit.y));
                    app.render_to_buffer();
                    assert!(app.screen.hits.find_by_id("mktAct-1--10000").is_some());
                }
                if name == "Farm" {
                    assert_eq!(app.screen.hits.regions.iter().filter(|r| r.id.starts_with("gardenTile-")).count(), 36);
                }
            }
            app.state.open_minigame = None;
            app.game.on_menu = "prefs".into();
            app.render_to_buffer();
            assert!(app.screen.hits.find_by_id("optionsScrollArea").is_some());
            app.game.on_menu.clear();
        }
    }

    #[test]
    fn responsive_layout_sixel_halfblock_and_minimal_rendering() {
        let mut out = String::new();
        for &(cols, rows) in &[(75usize, 18usize), (80, 24), (120, 36), (180, 50)] {
            for mode in DisplayMode::ALL {
                let mut app = make_fresh_app(cols, rows, mode == DisplayMode::Full);
                if mode == DisplayMode::Minimal {
                    app.set_display_mode(DisplayMode::Minimal);
                }
                app.game.earn(1e12);
                for bid in 0..8 {
                    app.game.get_free_building(bid, 15);
                }
                for bid in [2, 5, 6, 7] {
                    app.game.buildings[bid].level = 2;
                }
                app.game.calculate_gains();

                // Main, Options, Stats, Info, Help, Ascension
                for menu in ["", "prefs", "stats", "log"] {
                    app.game.on_menu = menu.into();
                    app.render_to_buffer();
                    app.screen.render_diff(&mut out);
                    assert!(!out.is_empty(), "render_diff should emit bytes for {cols}x{rows} mode={mode:?} menu={menu}");
                }
                app.game.on_menu.clear();
                app.state.show_help = true;
                app.render_to_buffer();
                app.screen.render_diff(&mut out);
                assert!(!out.is_empty());
                app.state.show_help = false;

                app.game.on_ascend = true;
                app.game.build_ascend_tree();
                app.render_to_buffer();
                app.screen.render_diff(&mut out);
                assert!(!out.is_empty());
            }
        }
    }

    #[test]
    fn resizable_tiny_windows_and_parity_regressions() {
        let mut out = String::new();
        // 1. Fully resizable terminals down to ultra-small sizes (no "Resize to 75x18" lockout!)
        for &(cols, rows) in &[(20usize, 10usize), (35, 15), (45, 18), (60, 14), (74, 17)] {
            for mode in DisplayMode::ALL {
                let mut app = make_fresh_app(cols, rows, mode == DisplayMode::Full);
                if mode == DisplayMode::Minimal {
                    app.set_display_mode(DisplayMode::Minimal);
                }
                app.game.earn(1e12);
                for bid in 0..8 {
                    app.game.get_free_building(bid, 15);
                }
                for bid in [2, 5, 6, 7] {
                    app.game.buildings[bid].level = 2;
                }
                app.game.calculate_gains();

                // Main screen, menus, all 4 minigames, ascension, and narrow pane switching never panic
                for tab in 0..3u8 {
                    app.state.narrow_tab = tab;
                    app.screen.force_full_redraw = true;
                    app.render_to_buffer();
                    app.screen.render_diff(&mut out);
                    assert!(!out.is_empty());
                }
                app.state.narrow_tab = 0;
                app.render_to_buffer();
                assert!(app.screen.hits.find_by_id("bigCookie").is_some(), "bigCookie clickable at {cols}x{rows}");

                app.state.narrow_tab = 1;
                for mg in ["garden", "market", "pantheon", "grimoire"] {
                    app.state.open_minigame = Some(mg.into());
                    app.screen.force_full_redraw = true;
                    app.render_to_buffer();
                    app.screen.render_diff(&mut out);
                    assert!(!out.is_empty());
                }
                app.state.open_minigame = None;
                for menu in ["prefs", "stats", "log"] {
                    app.game.on_menu = menu.into();
                    app.screen.force_full_redraw = true;
                    app.render_to_buffer();
                    app.screen.render_diff(&mut out);
                    assert!(!out.is_empty());
                }
                app.game.on_menu.clear();
                app.game.on_ascend = true;
                app.game.build_ascend_tree();
                app.screen.force_full_redraw = true;
                app.render_to_buffer();
                app.screen.render_diff(&mut out);
                assert!(!out.is_empty());
            }
        }

        // 2. Cookie-dunker triggers on short window with milk!
        let mut dunk_app = make_fresh_app(80, 16, true);
        dunk_app.game.achievements_owned = 400;
        dunk_app.game.calculate_gains();
        dunk_app.game.milk_hd = 0.65;
        dunk_app.render_to_buffer();
        assert!(dunk_app.game.has_achiev("Cookie-dunker"));

        // 3. Reindeer leaps all the way past the right edge before vanishing
        let mut r_app = make_fresh_app(80, 24, true);
        let rid = r_app.game.spawn_shimmer("reindeer", "", None, false, false);
        r_app.game.shimmers[0].opacity = 1.0;
        r_app.game.shimmers[0].life = 2.0; // almost done -> exiting right edge!
        r_app.render_to_buffer();
        let hit = r_app.screen.hits.find_by_id(&format!("shimmer-{rid}")).expect("reindeer still visible while exiting right edge");
        // The original translates the 167px sprite to x + boundsW*(1-life/(fps*dur)), x = -128.
        let s = &r_app.game.shimmers[0];
        let vw = 80.0 * 10.0;
        let left = -128.0 + vw * (1.0 - s.life / (r_app.game.fps * s.dur));
        let px = hit.px.expect("Full-mode hit keeps its CSS box");
        assert!(((px[0] + px[2] / 2.0) - (left + 167.0 / 2.0)).abs() < 0.01, "reindeer center {:?} vs original left {left}", px);
        assert!(hit.x + hit.w >= 80, "reindeer should reach the right edge before disappearing (x={}, w={})", hit.x, hit.w);

        // 4. Confirm quit Enter option + ask_lumps confirmation on minigames & Santa exact-cost
        let mut q_app = make_fresh_app(80, 24, true);
        q_app.game.cookies = 1.0; // exact cost for Santa level 0 -> 1 is 1^1 = 1
        assert!(q_app.game.upgrade_santa());
        q_app.game.lumps = 5.0;
        q_app.game.prefs.ask_lumps = true;
        q_app.dispatch_action(HitAction::GardenRefillLump, 0, 0, false, false);
        assert!(q_app.game.prompt_on);
        assert_eq!(q_app.game.lumps, 5.0);
        q_app.execute_prompt_option("SpendLump", "lump:garden");
        assert!(!q_app.game.prompt_on);
        assert_eq!(q_app.game.lumps, 4.0);
    }

    #[test]
    fn display_mode_probes_sixel_kitty_neither_and_delayed_timeout() {
        // 1. Before probe finishes: Probing (NOT assumed unsupported), Full not disabled!
        let mut app = make_probing_app(120, 36, None);
        assert_eq!(app.state.preferred_display, DisplayMode::Full);
        assert_eq!(app.state.full_status, FullStatus::Probing);
        assert_eq!(app.state.effective_display, DisplayMode::Classic);
        assert!(app.is_display_mode_selectable(DisplayMode::Full));

        // 2. Sixel-only terminal: DA1 reports sixel=true -> activates Full via Sixel
        app.handle_graphics_report(GraphicsReport {
            sixel: Some(true),
            kitty: None,
            width: Some(10),
            height: Some(20),
        });
        assert_eq!(app.state.full_status, FullStatus::Available(GfxProtocol::Sixel));
        assert_eq!(app.state.effective_display, DisplayMode::Full);
        assert_eq!(app.screen.protocol, GfxProtocol::Sixel);
        assert!(app.screen.pixels.is_some());

        // 3. Kitty-only terminal: Kitty reply arrives, then DA1 reports sixel=false -> stays Kitty!
        let mut kitty_app = make_probing_app(120, 36, None);
        kitty_app.handle_graphics_report(GraphicsReport {
            kitty: Some(true),
            ..Default::default()
        });
        assert_eq!(kitty_app.state.full_status, FullStatus::Available(GfxProtocol::Kitty));
        assert_eq!(kitty_app.state.effective_display, DisplayMode::Full);
        kitty_app.handle_graphics_report(GraphicsReport {
            sixel: Some(false),
            ..Default::default()
        });
        assert_eq!(kitty_app.state.full_status, FullStatus::Available(GfxProtocol::Kitty));
        assert_eq!(kitty_app.state.effective_display, DisplayMode::Full);
        assert_eq!(kitty_app.screen.protocol, GfxProtocol::Kitty);

        // 4. Delayed Kitty reply arriving AFTER DA1 (sixel=false) promotes Full seamlessly!
        let mut delayed = make_probing_app(120, 36, None);
        delayed.handle_graphics_report(GraphicsReport {
            sixel: Some(false),
            ..Default::default()
        });
        assert_eq!(delayed.state.full_status, FullStatus::UnsupportedProtocol);
        assert_eq!(delayed.state.effective_display, DisplayMode::Classic);
        assert_eq!(delayed.state.preferred_display, DisplayMode::Full);
        delayed.handle_graphics_report(GraphicsReport {
            kitty: Some(true),
            ..Default::default()
        });
        assert_eq!(delayed.state.full_status, FullStatus::Available(GfxProtocol::Kitty));
        assert_eq!(delayed.state.effective_display, DisplayMode::Full);

        // 5. Bounded timeout when terminal never replies to DA1 or Kitty
        let mut silent = make_probing_app(120, 36, None);
        let started = silent.gfx.probe_started_at.unwrap();
        assert!(!silent.check_probe_timeout(started + Duration::from_millis(200)));
        assert_eq!(silent.state.full_status, FullStatus::Probing);
        assert!(silent.check_probe_timeout(started + CAPABILITY_PROBE_TIMEOUT));
        assert_eq!(silent.state.full_status, FullStatus::UnsupportedProtocol);
        assert_eq!(silent.state.effective_display, DisplayMode::Classic);
        assert_eq!(silent.state.preferred_display, DisplayMode::Full);

        // 6. Launching in Minimal still accepts Kitty/Sixel probe replies immediately
        let mut min_start = make_probing_app(120, 36, Some(DisplayMode::Minimal));
        assert_eq!(min_start.state.effective_display, DisplayMode::Minimal);
        min_start.handle_graphics_report(GraphicsReport {
            kitty: Some(true),
            ..Default::default()
        });
        assert_eq!(min_start.state.full_status, FullStatus::Available(GfxProtocol::Kitty));
        assert_eq!(min_start.state.effective_display, DisplayMode::Minimal);
        assert!(min_start.set_display_mode(DisplayMode::Full));
        assert_eq!(min_start.state.effective_display, DisplayMode::Full);
        assert_eq!(min_start.screen.protocol, GfxProtocol::Kitty);

        // 7. --full NEVER fakes Sixel support before terminal reports it!
        let mut full_flag = make_probing_app(120, 36, Some(DisplayMode::Full));
        assert!(!full_flag.gfx.sixel);
        full_flag.handle_graphics_report(GraphicsReport {
            sixel: Some(false),
            ..Default::default()
        });
        assert_eq!(full_flag.state.full_status, FullStatus::UnsupportedProtocol);
        assert_eq!(full_flag.state.effective_display, DisplayMode::Classic);
        assert!(full_flag.screen.pixels.is_none());
    }

    #[test]
    fn display_mode_selector_f7_disabled_hover_resizing_and_menu_preservation() {
        // Unsupported terminal: Full is disabled with hover tooltip; F7 skips Full; F6 is no-op.
        let mut app = make_probing_app(120, 36, Some(DisplayMode::Full));
        app.handle_graphics_report(GraphicsReport {
            sixel: Some(false),
            ..Default::default()
        });
        app.game.earn(50_000.0);
        app.game.cookie_clicks = 17;
        app.game.on_menu = "prefs".into();
        app.state.scroll_set("options", 0);
        app.render_to_buffer();
        assert!(
            app.screen.hits.find_by_id("optionsSection-view").is_none(),
            "Classic/Full Options should match real Cookie Clicker (no fake 4-tab bar)"
        );

        // Full button exists, has NO click handler, HAS hover tooltip, and hovering shows tooltip
        let full_hit = app.screen.hits.find_by_id("displayMode-full").expect("Full button present").clone();
        assert!(full_hit.on_click.is_none(), "Disabled Full button must not be clickable");
        assert!(full_hit.tooltip.is_some(), "Disabled Full button must retain hover tooltip");
        app.handle_mouse(mouse(MouseKind::Move, full_hit.x + full_hit.w / 2, full_hit.y));
        app.render_to_buffer();
        assert!(app.state.tooltip_rect.is_some(), "Hovering disabled Full button shows tooltip");

        // Clicking disabled Full button does nothing and preserves menu & progress
        app.handle_mouse(mouse(MouseKind::Down, full_hit.x + full_hit.w / 2, full_hit.y));
        assert_eq!(app.state.effective_display, DisplayMode::Classic);
        assert_eq!(app.game.on_menu, "prefs");

        // F7 cycles Classic -> Minimal -> Classic (skipping disabled Full) without closing menu or resetting progress
        let f7 = KeyEvent { name: "f7".into(), ch: String::new(), ctrl: false, shift: false, alt: false };
        let f6 = KeyEvent { name: "f6".into(), ch: String::new(), ctrl: false, shift: false, alt: false };
        app.handle_key(f6.clone());
        assert_eq!(app.state.effective_display, DisplayMode::Classic, "F6 must no longer toggle resolution");
        app.handle_key(f7.clone());
        assert_eq!(app.state.effective_display, DisplayMode::Minimal);
        assert_eq!(app.game.on_menu, "prefs");
        assert_eq!(app.game.cookie_clicks, 17);
        app.handle_key(f7.clone());
        assert_eq!(app.state.effective_display, DisplayMode::Classic);
        assert_eq!(app.game.on_menu, "prefs");

        // Supported Sixel terminal: F7 cycles all 3 modes; temporary buffer limits restore Full after resize!
        let mut sx = make_fresh_app(120, 36, true);
        sx.game.on_menu = "prefs".into();
        sx.handle_key(f7.clone());
        assert_eq!(sx.state.effective_display, DisplayMode::Minimal);
        sx.handle_key(f7.clone());
        assert_eq!(sx.state.effective_display, DisplayMode::Classic);
        sx.handle_key(f7.clone());
        assert_eq!(sx.state.effective_display, DisplayMode::Full);
        assert_eq!(sx.game.on_menu, "prefs");

        // Temporary viewport pixel limit (>12M px) != UnsupportedProtocol, and resizing back restores Full!
        sx.handle_resize(900, 700);
        assert!(matches!(sx.state.full_status, FullStatus::ViewportTooLarge { .. }));
        assert_eq!(sx.state.effective_display, DisplayMode::Classic);
        assert_eq!(sx.state.preferred_display, DisplayMode::Full);
        sx.handle_resize(120, 36);
        assert_eq!(sx.state.full_status, FullStatus::Available(GfxProtocol::Sixel));
        assert_eq!(sx.state.effective_display, DisplayMode::Full);
        assert!(sx.screen.pixels.is_some());

        // Sixel band alignment restriction (1 row with ch=19) restores Full when resized taller
        sx.handle_graphics_report(GraphicsReport { width: Some(9), height: Some(19), ..Default::default() });
        sx.handle_resize(80, 1);
        assert!(matches!(sx.state.full_status, FullStatus::SixelBandMismatch { rows: 1, ch: 19 }));
        assert_eq!(sx.state.effective_display, DisplayMode::Classic);
        sx.handle_resize(80, 24);
        assert_eq!(sx.state.full_status, FullStatus::Available(GfxProtocol::Sixel));
        assert_eq!(sx.state.effective_display, DisplayMode::Full);

        // Narrow terminal widths keep all 3 display buttons inside the Options pane
        for &(cols, rows) in &[(20usize, 14usize), (32, 18), (48, 22), (80, 24), (140, 40)] {
            sx.handle_resize(cols, rows);
            sx.state.narrow_tab = 1;
            sx.game.on_menu = "prefs".into();
            sx.state.scroll_set("options", 0);
            sx.render_to_buffer();
            // Below the game's 300x200 minimum window Full falls back to Classic.
            let view = full::View::of(&sx.screen);
            assert_eq!(view.is_some(), cols * 9 >= 300 && rows * 19 >= 200, "at {cols}x{rows}");
            if view.is_some_and(|v| v.lay.right.x < v.lay.center.right()) {
                // Like the game, a window this narrow has #sectionRight over #centerArea.
                assert!(sx.screen.hits.find_by_id("displayMode-full").is_none(), "covered menu stays unreachable at {cols}x{rows}");
                continue;
            }
            // Full mode scrolls menus in CSS px.
            let step = if view.is_some() { 40 } else { 1 };
            for i in 1..=64 {
                if sx.screen.hits.find_by_id("displayMode-full").is_some() {
                    break;
                }
                sx.state.scroll_set("options", i * step);
                sx.render_to_buffer();
            }
            let mid = sx.compute_layout().mid;
            for id in ["displayMode-minimal", "displayMode-classic", "displayMode-full"] {
                let r = sx.screen.hits.find_by_id(id).unwrap_or_else(|| panic!("missing {id} at {cols}x{rows}"));
                assert!(
                    mid.contains(r.x, r.y) && mid.contains(r.x + r.w - 1, r.y),
                    "{id} ({:?}) outside mid ({:?}) at {cols}x{rows}",
                    (r.x, r.y, r.w),
                    mid
                );
            }
        }
    }

    #[test]
    fn display_mode_storage_migration_fallback_preservation_and_eco_independence() {
        let dir = std::env::temp_dir().join(format!(
            "cookie_display_mig_{}_{}",
            std::process::id(),
            now_ms() as u64
        ));
        let _ = fs::create_dir_all(&dir);

        // 1. Migrate legacy tuiDisplay="full" + tuiResolution="low" -> Classic, removing tuiResolution
        let path1 = dir.join("mig_classic.json");
        fs::write(&path1, "{\n  \"tuiDisplay\": \"full\",\n  \"tuiResolution\": \"low\"\n}\n").unwrap();
        let mut s1 = LocalStorage::load(&path1, true);
        assert_eq!(load_saved_display_mode(&mut s1), DisplayMode::Classic);
        assert_eq!(s1.get("tuiDisplay"), Some("classic"));
        assert_eq!(s1.get("tuiResolution"), None);

        // 2. Migrate legacy tuiDisplay="minimal" + tuiResolution="low" -> Minimal, removing tuiResolution
        let path2 = dir.join("mig_minimal.json");
        fs::write(&path2, "{\n  \"tuiDisplay\": \"minimal\",\n  \"tuiResolution\": \"low\"\n}\n").unwrap();
        let mut s2 = LocalStorage::load(&path2, true);
        assert_eq!(load_saved_display_mode(&mut s2), DisplayMode::Minimal);
        assert_eq!(s2.get("tuiDisplay"), Some("minimal"));
        assert_eq!(s2.get("tuiResolution"), None);

        // 3. Migrate legacy tuiResolution="low" (no tuiDisplay) -> Classic
        let path3 = dir.join("mig_res_only.json");
        fs::write(&path3, "{\n  \"tuiResolution\": \"low\"\n}\n").unwrap();
        let mut s3 = LocalStorage::load(&path3, true);
        assert_eq!(load_saved_display_mode(&mut s3), DisplayMode::Classic);
        assert_eq!(s3.get("tuiDisplay"), Some("classic"));
        assert_eq!(s3.get("tuiResolution"), None);

        // 4. Saved "full" launched on incompatible terminal falls back to Classic WITHOUT overwriting storage.json!
        let mut paths = AppPaths::discover(None);
        paths.storage_path = dir.join("preserve_full.json");
        paths.default_save_path = dir.join("save.txt");
        fs::write(&paths.storage_path, "{\n  \"tuiDisplay\": \"full\"\n}\n").unwrap();
        let mut app = App::with_paths(
            AppOptions {
                fresh: true,
                headless: true,
                ephemeral: false,
                no_audio: true,
                eco: Some(true), // Eco must NOT alter display_mode!
                cols: 120,
                rows: 36,
                ..Default::default()
            },
            paths.clone(),
        )
        .unwrap();
        assert!(app.state.eco, "Eco enabled via --eco");
        assert_eq!(app.state.preferred_display, DisplayMode::Full, "Eco must not change display mode");
        app.handle_graphics_report(GraphicsReport {
            sixel: Some(false),
            ..Default::default()
        });
        assert_eq!(app.state.effective_display, DisplayMode::Classic);
        assert_eq!(app.state.preferred_display, DisplayMode::Full);
        let persisted = LocalStorage::load(&paths.storage_path, true);
        assert_eq!(
            persisted.get("tuiDisplay"),
            Some("full"),
            "Fallback to Classic must NOT overwrite saved Full preference"
        );

        // 5. Toggling Eco in Options is independent of DisplayMode
        app.toggle_eco();
        assert!(!app.state.eco);
        assert_eq!(app.state.preferred_display, DisplayMode::Full);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn background_updater_prompt_skip_and_progress_flow() {
        let mut app = make_fresh_app(120, 36, true);
        // Simulate background check discovering a newer release
        app.update_tx
            .send(UpdateEvent::CheckFound {
                version: "9.9.9".into(),
                manual: false,
            })
            .unwrap();
        app.poll_updater();
        assert_eq!(app.state.available_update.as_deref(), Some("9.9.9"));
        assert!(app.game.prompt_on);
        assert_eq!(
            app.game.active_prompt.as_ref().map(|p| p.id.as_str()),
            Some("UpdateAvailable")
        );
        app.render_to_buffer();
        assert!(app.screen.hits.find_by_id("promptBtn-0").is_some());
        assert!(app.screen.hits.find_by_id("promptBtn-1").is_some());
        assert!(app.screen.hits.find_by_id("promptBtn-2").is_some());

        // Skipping records skipped version and suppresses repeat automatic prompts
        app.execute_prompt_option("UpdateAvailable", "update:skip:9.9.9");
        assert!(!app.game.prompt_on);
        assert_eq!(app.storage.get("tuiSkippedUpdate"), Some("9.9.9"));
        app.update_tx
            .send(UpdateEvent::CheckFound {
                version: "9.9.9".into(),
                manual: false,
            })
            .unwrap();
        app.poll_updater();
        assert!(!app.game.prompt_on, "Skipped version should not nag automatically");

        // Progress + completion events set restart_exe and quit_requested cleanly
        let fake_exe = PathBuf::from("cookie-clicker-tui-test");
        app.update_tx
            .send(UpdateEvent::InstallProgress("Verifying SHA-256...".into()))
            .unwrap();
        app.poll_updater();
        assert!(app.game.prompt_on);
        assert_eq!(
            app.game.active_prompt.as_ref().map(|p| p.id.as_str()),
            Some("UpdateProgress")
        );
        app.update_tx
            .send(UpdateEvent::InstallDone(fake_exe.clone()))
            .unwrap();
        app.poll_updater();
        assert_eq!(app.restart_exe, Some(fake_exe));
        assert!(app.quit_requested);
    }
}
