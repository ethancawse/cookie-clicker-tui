//! Terminal launch, preview export and event loop.

#![allow(dead_code)]

mod app;
mod assets;
mod audio;
mod clipboard;
mod storage;
mod tui;
mod ui;
mod updater;

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use app::{App, AppOptions};
use tui::input::{GraphicsReport, InputEvent, InputParser, RawMessage, TerminalGuard};
use tui::screen::DisplayMode;

fn print_help() {
    println!(
        r#"Cookie Clicker TUI v{} — 100% Pure-Rust Terminal Remake of Cookie Clicker v2.053

Usage:
  cookie-clicker-tui [options]

Options:
  --game-dir <path>      Override assets directory (all {} assets are embedded by default!)
  --save <path>          Path to TUI save file (default: ~/.cookie-clicker-tui/save.txt)
  --import-save <path>   Import a real Cookie Clicker .txt or .cki save file on startup
  --import-steam         Import your Steam save.cki (read-only copy) on startup
  --fresh                Skip loading; use --save <new-path> to keep the old bakery
  --minimal              Text-only TUI layout (no sprite rendering)
  --classic              Graphical layout using TrueColor Unicode half-blocks
  --full                 High-resolution pixel graphics (Sixel/Kitty; falls back to Classic)
  --eco                  8 FPS render cap with normal 30 FPS game speed (independent of mode)
  --no-audio             Disable Cookie Clicker sound effects & C418 music
  --update               Check GitHub Releases, verify SHA-256, and update in-place
  --no-update-check      Disable background startup update check for this session
  --lang <code>          Language code (EN, FR, DE, ES, PT-BR, IT, JA, KO, ZH-CN, RU, PL, NL, CS, DA, NO)
  --render-preview <dir> Headlessly render visual PNG previews into <dir> and exit
  --preview-size <WxH>   Terminal size in cells for --render-preview (default 140x40)
  -v, --version          Print version info
  -h, --help             Show this help message

Controls:
  Mouse Left Click       Click Big Cookie, Golden/Wrath Cookies, Wrinklers, Store, Menus, Minigames
  Mouse Right Click      Quick-sell 1 building in Store · Unslot spirit in Pantheon
  Shift / Ctrl + Click   Buy/sell 100 or 10 · Vault upgrades · Multi-plant in Garden
  X / V / Z              Apply Shift / Ctrl / both to the focused or hovered control
  Mouse Wheel            Scroll panels & zoom Ascension constellation
  Space / Enter          Bake (Enter activates a focused control)
  Tab / Shift+Tab        Cycle visible minigame controls; Esc clears focus
  Left / Right           Switch panes in windows under 36 columns
  1 / 2 / 3 / 4          Toggle Garden / Stock Market / Pantheon / Grimoire (when Lv.1+)
  O / T / I / A          Options · Stats · Info · Legacy / Ascend
  F7                     Cycle available display modes (Minimal / Classic / Full)
  Ctrl+L                 Force full screen redraw
  [ / ]                  Scroll the current tooltip
  Ctrl+S / S             Save immediately (autosaves every 60s)
  ? / F1                 Controls & hotkeys guide
  Q / Ctrl+C             Save & quit"#,
        env!("CARGO_PKG_VERSION"),
        assets::EMBEDDED_ASSET_COUNT
    );
}

struct CliArgs {
    opts: AppOptions,
    preview_dir: Option<PathBuf>,
    preview_size: (usize, usize),
    run_update: bool,
    raw_args: Vec<String>,
}

fn parse_args() -> CliArgs {
    let mut opts = AppOptions::default();
    let mut preview_dir = None;
    let mut run_update = false;
    let mut preview_size = (140, 40);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_help();
                std::process::exit(0);
            }
            "-v" | "--version" => {
                println!(
                    "cookie-clicker-tui v{} (Cookie Clicker v2.053 pure-Rust engine, {} embedded assets)",
                    env!("CARGO_PKG_VERSION"),
                    assets::EMBEDDED_ASSET_COUNT
                );
                std::process::exit(0);
            }
            "--game-dir" if i + 1 < args.len() => {
                i += 1;
                opts.game_dir = Some(PathBuf::from(&args[i]));
            }
            "--save" if i + 1 < args.len() => {
                i += 1;
                opts.save_path = Some(PathBuf::from(&args[i]));
            }
            "--import-save" if i + 1 < args.len() => {
                i += 1;
                opts.import_save_file = Some(PathBuf::from(&args[i]));
            }
            "--import-steam" => opts.import_steam = true,
            "--fresh" => opts.fresh = true,
            "--minimal" => opts.display_mode = Some(DisplayMode::Minimal),
            "--classic" | "--low-res" => opts.display_mode = Some(DisplayMode::Classic),
            "--full" | "--high-res" => opts.display_mode = Some(DisplayMode::Full),
            "--eco" => opts.eco = Some(true),
            "--no-audio" => opts.no_audio = true,
            "--update" => run_update = true,
            "--no-update-check" => opts.no_update_check = true,
            "--lang" if i + 1 < args.len() => {
                i += 1;
                opts.lang = Some(args[i].to_uppercase());
            }
            "--render-preview" if i + 1 < args.len() => {
                i += 1;
                preview_dir = Some(PathBuf::from(&args[i]));
            }
            "--preview-size" if i + 1 < args.len() => {
                i += 1;
                let parsed = args[i].split_once(['x', 'X'])
                    .and_then(|(c, r)| Some((c.parse().ok()?, r.parse().ok()?)))
                    .filter(|&(c, r): &(usize, usize)| (20..=1000).contains(&c) && (10..=500).contains(&r));
                let Some(size) = parsed else {
                    eprintln!("Invalid --preview-size {}; expected e.g. 140x40", args[i]);
                    std::process::exit(2);
                };
                preview_size = size;
            }
            other => {
                eprintln!("Unknown option: {other}\nRun `cookie-clicker-tui --help` for usage.");
                std::process::exit(2);
            }
        }
        i += 1;
    }
    CliArgs { opts, preview_dir, preview_size, run_update, raw_args: args }
}

fn run_cli_update() -> Result<(), String> {
    println!(
        "Checking for updates (current: v{})...",
        updater::CURRENT_VERSION
    );
    let latest = updater::fetch_latest_version()?;
    if !updater::is_newer(&latest, updater::CURRENT_VERSION) {
        println!(
            "Cookie Clicker TUI v{} is already up to date (latest: v{latest}).",
            updater::CURRENT_VERSION
        );
        return Ok(());
    }
    println!("Found new release v{latest}! Downloading & verifying SHA-256...");
    let exe = updater::download_and_install(&latest, |stage| {
        println!("  {stage}");
    })?;
    println!(
        "Updated {} to v{latest}!",
        exe.display()
    );
    Ok(())
}

fn save_preview_png(app: &mut App, dir: &Path, name: &str) -> Result<(), String> {
    app.render_to_buffer();
    let (w, h, rgba) = app.screen.render_to_rgba();
    let out_path = dir.join(name);
    image::save_buffer(&out_path, &rgba, w as u32, h as u32, image::ColorType::Rgba8)
        .map_err(|e| format!("Failed saving {}: {e}", out_path.display()))
}

fn run_preview_mode(mut opts: AppOptions, dir: &Path, (cols, rows): (usize, usize)) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("create_dir_all failed: {e}"))?;
    opts.headless = true;
    opts.ephemeral = true;
    opts.no_audio = true;
    opts.cols = cols;
    opts.rows = rows;
    if opts.display_mode.is_none() {
        opts.display_mode = Some(DisplayMode::Full);
    }

    let mut app = App::new(opts)?;
    // Report headless pixel capabilities so Full mode renders pixels and Options shows Full available.
    app.handle_graphics_report(GraphicsReport {
        sixel: Some(true),
        kitty: None,
        width: Some(10),
        height: Some(20),
    });
    if !app.opts.import_steam && app.opts.import_save_file.is_none() {
        // Seed a rich bakery preview when no save was supplied
        app.game.earn(1e15);
        for bid in 0..8 {
            app.game.buy_building(bid, Some(25));
        }
        for bid in [2, 5, 6, 7] {
            for _ in 0..5 {
                app.game.level_up_building(bid, true);
            }
        }
        app.game.market_reset(true);
        app.game.gain_lumps(12.0);
        app.game.get_new_ticker(true);
        app.game.calculate_gains();
        app.game.refresh_store();
        app.game.rebuild_upgrades();
        // Stock availability refreshes every ten game frames, not on purchase.
        for _ in 0..10 {
            app.tick_logic();
        }
    } else {
        app.tick_logic();
    }
    // A static preview represents settled levels, not the first animation tick.
    app.game.milk_hd = app.game.milk_h;
    app.game.elder_wrath_d = app.game.elder_wrath as f64 + 1.0;
    app.game.cookies_d = app.game.cookies;
    // Don't let startup and fixture notifications obscure the previewed controls.
    app.game.notes.clear();

    // 1. Buildings + Dioramas
    app.game.on_menu.clear();
    app.state.open_minigame = None;
    save_preview_png(&mut app, dir, "buildings.png")?;

    // 2. Options
    app.game.on_menu = "prefs".into();
    save_preview_png(&mut app, dir, "options.png")?;

    // 3. Stats Overview
    app.game.on_menu = "stats".into();
    app.state.stats_tab = "overview".into();
    save_preview_png(&mut app, dir, "stats.png")?;

    // 4. Stats Awards Crate Grid
    app.state.stats_tab = "achievs".into();
    save_preview_png(&mut app, dir, "awards.png")?;

    // 5. Info / Changelog
    app.game.on_menu = "log".into();
    save_preview_png(&mut app, dir, "info.png")?;

    // 6. Garden Minigame
    app.game.on_menu.clear();
    if app.game.is_minigame_ready(2) {
        app.state.open_minigame = Some("Farm".into());
        save_preview_png(&mut app, dir, "garden.png")?;
    }

    // 7. Stock Market Minigame
    if app.game.is_minigame_ready(5) {
        app.state.open_minigame = Some("Bank".into());
        save_preview_png(&mut app, dir, "market.png")?;
    }

    // 8. Pantheon Minigame
    if app.game.is_minigame_ready(6) {
        app.state.open_minigame = Some("Temple".into());
        save_preview_png(&mut app, dir, "pantheon.png")?;
    }

    // 9. Grimoire Minigame
    if app.game.is_minigame_ready(7) {
        app.state.open_minigame = Some("Wizard tower".into());
        save_preview_png(&mut app, dir, "grimoire.png")?;
        app.handle_resize(90, 70);
        save_preview_png(&mut app, dir, "portrait.png")?;
        app.handle_resize(cols, rows);
    }

    // 10. Ascension Constellation
    app.state.open_minigame = None;
    // Like the game after its intro: forfeit the cookies for prestige and chips.
    app.game.ascend(true);
    app.game.ascend_timer = app.game.ascend_duration;
    app.game.update_ascend_intro();
    app.game.notes.clear();
    save_preview_png(&mut app, dir, "ascension.png")?;

    // 11. Overlays: tooltip, notes, prompt, selector, sleep
    app.game.on_ascend = false;
    app.render_to_buffer();
    let grandma = app.screen.hits.regions.iter().find(|r| {
        matches!(r.tooltip, Some(crate::tui::screen::TooltipSource::Building(1)))
    }).map(|r| (r.x + r.w / 2, r.y + r.h / 2));
    if let Some((x, y)) = grandma {
        app.state.mouse.x = x;
        app.state.mouse.y = y;
        save_preview_png(&mut app, dir, "ov_tip_building.png")?;
    }
    app.state.mouse.x = -1;
    app.state.mouse.y = -1;
    app.state.tooltip_rect = None;
    // Reference: a Frenzy note, "Game saved", then the Cookie-dunker achievement.
    app.game.notify("Frenzy", "Cookie production x7 for 1 minute, 17 seconds!", [10, 14], 0.0);
    app.game.notify("Game saved", "", [0, 0], 0.0);
    if let Some(id) = cookie_engine::data::ACHIEVEMENTS.iter().position(|a| a.name == "Cookie-dunker") {
        app.game.achievements[id].won = false;
        app.game.win("Cookie-dunker");
    }
    save_preview_png(&mut app, dir, "ov_notes.png")?;
    app.game.notes.clear();
    if let Some(uid) = cookie_engine::data::UPGRADES.iter().position(|u| u.name == "Milk selector") {
        app.game.choice_selector_on = uid as i32;
        app.game.choice_selector_selected = app.game.milk_type as i32;
        save_preview_png(&mut app, dir, "ov_selector_milk.png")?;
        app.game.choice_selector_on = -1;
    }
    app.game.open_prompt(
        "WipeSave",
        "<h3>Wipe save</h3><div class=\"block\">Do you REALLY want to wipe your save?<br><small>You will lose your progress, your achievements, and your prestige!</small></div>".into(),
        vec![
            cookie_engine::state::PromptOption { label: "Yes!".into(), action: "wipe".into() },
            cookie_engine::state::PromptOption { label: "No".into(), action: "close".into() },
        ],
        false,
    );
    save_preview_png(&mut app, dir, "ov_prompt_wipe.png")?;
    app.game.close_prompt();
    app.game.timedout = true;
    save_preview_png(&mut app, dir, "ov_sleep.png")?;
    app.game.timedout = false;

    println!("Rendered previews to {}", dir.display());
    Ok(())
}

// Measure simulation debt in thirtieths of a nanosecond so even fractional
// ticks survive short waits, input bursts and slow terminal writes.
const TICKS_PER_SECOND: u64 = cookie_engine::state::GAME_FPS as u64;
const UNITS_PER_TICK: u64 = 1_000_000_000;
const MAX_BACKLOG: Duration = Duration::from_secs(5);
const TICKS_PER_PASS: u64 = 4;

struct LoopClock {
    sampled: Instant,
    debt: u64,
    last_frame: Option<Instant>,
}

impl LoopClock {
    fn new(now: Instant) -> Self {
        Self { sampled: now, debt: 0, last_frame: None }
    }

    fn take_ticks(&mut self, now: Instant) -> u64 {
        // Bound recovery after e.g. a suspended terminal. Between batches
        // return to the input queue, not another expensive terminal write.
        let elapsed = now.duration_since(self.sampled).min(MAX_BACKLOG);
        self.sampled = now;
        self.debt = (self.debt + elapsed.as_nanos() as u64 * TICKS_PER_SECOND)
            .min(MAX_BACKLOG.as_nanos() as u64 * TICKS_PER_SECOND);
        let ticks = (self.debt / UNITS_PER_TICK).min(TICKS_PER_PASS);
        self.debt -= ticks * UNITS_PER_TICK;
        ticks
    }

    // Normal frames follow simulation ticks, not a separate timer that drifts
    // when the terminal is slow. Input can request a paint between ticks.
    fn frame_due(&self, now: Instant, eco: bool, dirty: bool) -> Option<Instant> {
        match self.last_frame {
            None => Some(now),
            Some(last) if eco => Some(last + Duration::from_millis(125)),
            Some(_) if dirty => Some(now),
            _ => None,
        }
    }

    fn next_tick(&self) -> Instant {
        let remaining = UNITS_PER_TICK.saturating_sub(self.debt);
        self.sampled + Duration::from_nanos(remaining.div_ceil(TICKS_PER_SECOND))
    }

    fn wait(&self, now: Instant, eco: bool, dirty: bool) -> Duration {
        let tick = self.next_tick();
        let deadline = self.frame_due(now, eco, dirty).map_or(tick, |frame| frame.min(tick));
        deadline.saturating_duration_since(now)
    }

    fn start_frame(&mut self, now: Instant, eco: bool, dirty: bool, resized: bool) -> bool {
        if !resized && (self.debt >= UNITS_PER_TICK || self.frame_due(now, eco, dirty).is_none_or(|due| now < due)) {
            return false;
        }
        self.last_frame = Some(now);
        true
    }
}

fn init_render_workers() {
    // The main thread already waits for each parallel pass. Let it process
    // rows too; on a single core this avoids handing every pass to a worker.
    rayon::ThreadPoolBuilder::new().num_threads(tui::output::render_workers()).use_current_thread()
        .build_global().expect("render workers");
}

fn main() {
    updater::cleanup_old_binary();
    let cli = parse_args();
    if cli.run_update {
        if let Err(e) = run_cli_update() {
            eprintln!("Update failed: {e}");
            std::process::exit(1);
        }
        return;
    }
    if let Some(dir) = cli.preview_dir {
        init_render_workers();
        if let Err(e) = run_preview_mode(cli.opts, &dir, cli.preview_size) {
            eprintln!("Preview render failed: {e}");
            std::process::exit(1);
        }
        return;
    }

    let (cols, rows) = TerminalGuard::terminal_size();
    let mut opts = cli.opts;
    opts.cols = cols;
    opts.rows = rows;

    let mut app = match App::new(opts) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("Failed to launch Cookie Clicker TUI:\n{e}");
            std::process::exit(1);
        }
    };

    // Restore the alternate screen before the panic hook writes diagnostics.
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let mut out = io::stdout();
        let _ = out.write_all(tui::input::EXIT_SEQ.as_bytes());
        let _ = out.flush();
        let _ = crossterm::terminal::disable_raw_mode();
        prev_hook(info);
    }));

    let (mut guard, rx, tx) = match TerminalGuard::enter() {
        Ok(pair) => pair,
        Err(e) => {
            eprintln!("Failed to initialize terminal: {e}");
            std::process::exit(1);
        }
    };

    app.start_audio();
    app.running = true;
    app.start_background_update_check(false);

    let mut parser = InputParser::new();
    let mut writer = tui::output::FrameWriter::default();
    let workers = std::sync::Once::new();
    let mut diff = Some(String::new());
    let mut input_times = Vec::new();
    let mut repaint = false;
    let mut visibility = tui::visibility::Visibility::default();
    let mut visible = true;
    let mut clock = LoopClock::new(Instant::now());
    let mut disconnected = false;
    let mut probe_size = false;

    while !app.quit_requested && !writer.failed() {
        let now = Instant::now();
        let wait = if visible && diff.is_some() {
            clock.wait(now, app.state.eco, app.dirty)
        } else {
            // Input, visibility reports and returned output buffers wake us early.
            clock.next_tick().saturating_duration_since(now)
        };
        let first = match rx.recv_timeout(wait) {
            Ok(msg) => Some(msg),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        // Preserve click ordering across resizes, but only allocate a frame for
        // the final size of a resize burst. Bound work under continuous motion.
        input_times.clear();
        for msg in first.into_iter().chain(rx.try_iter()).take(256) {
            match msg {
                RawMessage::OutputReady(spare) => diff = Some(spare),
                RawMessage::Bytes(bytes, received) => {
                    parser.feed_bytes(&bytes);
                    // Measure clicks at input arrival, not when rendering
                    // finally lets us drain the keyboard and mouse queue.
                    input_times.resize(parser.events.len(), received);
                }
                RawMessage::Resize(c, r) => {
                    if let Some(InputEvent::Resize(w, h)) = parser.events.last_mut() {
                        (*w, *h) = (c, r);
                    } else {
                        parser.events.push(InputEvent::Resize(c, r));
                    }
                }
                RawMessage::Closed => {
                    disconnected = true;
                    break;
                }
            }
        }
        parser.flush_escape_if_elapsed(Instant::now());
        for (idx, event) in parser.events.drain(..).enumerate() {
            match event {
                InputEvent::Key(k) => {
                    // A lone Escape may have been flushed by the timer.
                    if let Some(&at) = input_times.get(idx) {
                        app.handle_key_at(k, at);
                    } else {
                        app.handle_key(k);
                    }
                }
                InputEvent::Focus(focused) => {
                    app.set_focus(focused);
                    visibility.focus(focused, Instant::now());
                }
                InputEvent::Visible(shown) => visibility.report(shown),
                InputEvent::Mouse(m) => {
                    visibility.pointer_activity();
                    app.handle_mouse_at(m, input_times[idx]);
                }
                InputEvent::Paste(p) => app.handle_paste(&p),
                InputEvent::Graphics(g) => app.handle_graphics_report(g),
                InputEvent::Resize(c, r) => {
                    repaint = true;
                    probe_size |= (c, r) != (app.screen.width, app.screen.height);
                    app.handle_resize(c, r);
                }
            }
            if app.quit_requested {
                break;
            }
        }
        if app.quit_requested || disconnected {
            break;
        }

        app.check_probe_timeout(Instant::now());
        app.poll_updater();
        let ticks = clock.take_ticks(Instant::now());
        for _ in 0..ticks {
            app.tick_logic();
        }
        app.dirty |= ticks > 0;

        if !visibility.visible(Instant::now()) {
            visible = false;
            continue;
        }
        if !visible {
            visible = true;
            app.screen.force_full_redraw = true;
            repaint = true;
        }
        if let Some(frame) = &mut diff {
            if !clock.start_frame(Instant::now(), app.state.eco, app.dirty, repaint) {
                continue;
            }
            // Text-only sessions never need the graphics worker pool.
            if app.screen.pixels.is_some() {
                workers.call_once(init_render_workers);
            }
            app.render_to_buffer();
            app.screen.render_diff(frame);
            if (probe_size || !frame.is_empty()) && writer.present(&mut diff, probe_size, &tx).is_err() {
                break;
            }
            probe_size = false;
            repaint = false;
        }
    }

    // Explicit quit already saved. A closed terminal bypasses that action.
    let save_failed = !app.quit_requested && app.can_access_save() && !app.save_now();
    app.stop_audio();
    drop(writer);
    let cleanup_gfx = app.screen.release_graphics();
    if !cleanup_gfx.is_empty() {
        let mut stdout = io::stdout();
        let _ = stdout.write_all(cleanup_gfx.as_bytes());
        let _ = stdout.flush();
    }
    guard.leave();
    if let Some(exe) = app.restart_exe.take() {
        match updater::relaunch_in_place(&exe, &cli.raw_args) {
            Ok(code) => std::process::exit(code),
            Err(e) => {
                eprintln!("Updated cleanly, but could not restart automatically: {e}");
                std::process::exit(1);
            }
        }
    }
    if save_failed {
        eprintln!("Failed to save {} on terminal close", app.save_path.display());
        std::process::exit(1);
    }
}

#[cfg(test)]
mod clock_tests {
    use super::*;

    #[test]
    fn one_second_stall_recovers_all_ticks_before_rendering() {
        let start = Instant::now();
        let mut clock = LoopClock::new(start);
        assert!(clock.start_frame(start, false, true, false));
        let now = start + Duration::from_secs(1);
        let mut ticks = clock.take_ticks(now);
        while ticks < 30 {
            assert_eq!(clock.wait(now, false, false), Duration::ZERO);
            assert!(!clock.start_frame(now, false, true, false));
            let batch = clock.take_ticks(now);
            assert!(batch > 0);
            ticks += batch;
        }
        assert_eq!(ticks, 30);
        assert!(clock.start_frame(now, false, ticks > 0, false));
        assert_eq!(clock.take_ticks(now), 0);
        assert_eq!(clock.take_ticks(now + Duration::from_millis(100)), 3);
    }

    #[test]
    fn long_pause_has_bounded_catch_up() {
        let start = Instant::now();
        let mut clock = LoopClock::new(start);
        let now = start + Duration::from_secs(3600);
        let limit = MAX_BACKLOG.as_secs() * TICKS_PER_SECOND;
        let ticks: u64 = (0..limit.div_ceil(TICKS_PER_PASS)).map(|_| clock.take_ticks(now)).sum();
        assert_eq!(ticks, limit);
        assert_eq!(clock.take_ticks(now), 0);
        assert!(clock.wait(now, true, false).is_zero()); // first frame
        assert!(clock.start_frame(now, true, false, false));
        assert!(clock.wait(now, true, false) > Duration::ZERO);
    }

    #[test]
    fn eco_paces_idle_and_dirty_frames_without_spinning() {
        let start = Instant::now();
        for dirty in [false, true] {
            let mut clock = LoopClock::new(start);
            assert!(clock.start_frame(start, true, dirty, false));
            let mut ticks = 0;
            for ms in 1..125 {
                let now = start + Duration::from_millis(ms);
                ticks += clock.take_ticks(now);
                assert!(!clock.start_frame(now, true, dirty, false));
                assert!(clock.wait(now, true, dirty) > Duration::ZERO);
            }
            assert_eq!(ticks, 3);
            let due = start + Duration::from_millis(125);
            assert_eq!(clock.wait(due, true, dirty), Duration::ZERO);
            assert!(clock.start_frame(due, true, dirty, false));
            assert!(clock.start_frame(due + Duration::from_millis(1), true, dirty, true));
        }
    }

    #[test]
    fn normal_mode_paints_every_tick_without_input_or_timer_drift() {
        let start = Instant::now();
        let mut clock = LoopClock::new(start);
        let mut now = start;
        assert!(clock.start_frame(now, false, false, false));
        for frame in 1..=30 {
            // Include time spent encoding/writing and jitter in the OS wakeup.
            now += Duration::from_millis(11);
            assert!(!clock.start_frame(now, false, false, false));
            now += clock.wait(now, false, false);
            assert_eq!(now - start, Duration::from_nanos((frame * UNITS_PER_TICK).div_ceil(30)));
            now += Duration::from_millis(2);
            let ticks = clock.take_ticks(now);
            assert_eq!(ticks, 1);
            assert!(clock.start_frame(now, false, ticks > 0, false));
        }
    }

    #[test]
    fn normal_mode_input_does_not_postpone_the_next_tick() {
        let start = Instant::now();
        let mut clock = LoopClock::new(start);
        assert!(clock.start_frame(start, false, false, false));
        let click = start + Duration::from_millis(10);
        assert!(!clock.start_frame(click, false, false, false));
        assert_eq!(clock.wait(click, false, true), Duration::ZERO);
        assert!(clock.start_frame(click, false, true, false));
        let now = click + clock.wait(click, false, false);
        assert_eq!(now - start, Duration::from_nanos(33_333_334));
        let ticks = clock.take_ticks(now);
        assert_eq!(ticks, 1);
        assert!(clock.start_frame(now, false, ticks > 0, false));
    }
}
