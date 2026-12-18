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
use tui::input::{GraphicsReport, InputEvent, InputParser, MouseKind, RawMessage, TerminalGuard};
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
  --lang <code>          Language code (EN, FR, DE, ES, PT-BR, IT, JA, KO, ZH-CN, RU, PL, NL, CS, DA, SV)
  --render-preview <dir> Headlessly render visual PNG previews into <dir> and exit
  -v, --version          Print version info
  -h, --help             Show this help message

Controls:
  Mouse Left Click       Click Big Cookie, Golden/Wrath Cookies, Wrinklers, Store, Menus, Minigames
  Mouse Right Click      Quick-sell 1 building in Store · Unslot spirit in Pantheon
  Shift / Ctrl + Click   Buy/sell 100 or 10 · Vault upgrades · Multi-plant in Garden
  X / V / Z              Apply Shift / Ctrl / both to the hovered control
  Mouse Wheel            Scroll panels & zoom Ascension constellation
  Space / Enter          Click the Big Cookie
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
    run_update: bool,
    raw_args: Vec<String>,
}

fn parse_args() -> CliArgs {
    let mut opts = AppOptions::default();
    let mut preview_dir = None;
    let mut run_update = false;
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
            other => {
                eprintln!("Unknown option: {other}\nRun `cookie-clicker-tui --help` for usage.");
                std::process::exit(2);
            }
        }
        i += 1;
    }
    CliArgs { opts, preview_dir, run_update, raw_args: args }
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

fn run_preview_mode(mut opts: AppOptions, dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("create_dir_all failed: {e}"))?;
    opts.headless = true;
    opts.ephemeral = true;
    opts.no_audio = true;
    opts.cols = 140;
    opts.rows = 40;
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
    // A static preview represents the settled level, not the first animation tick.
    app.game.milk_hd = app.game.milk_h;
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
        app.handle_resize(140, 40);
    }

    // 10. Ascension Constellation
    app.state.open_minigame = None;
    app.game.on_ascend = true;
    app.game.build_ascend_tree();
    save_preview_png(&mut app, dir, "ascension.png")?;

    println!("Rendered previews to {}", dir.display());
    Ok(())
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
        if let Err(e) = run_preview_mode(cli.opts, &dir) {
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

    let (mut guard, rx) = match TerminalGuard::enter() {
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
    let mut stdout = io::stdout();

    let logic_interval = Duration::from_micros(33_333); // 30 FPS game engine

    let mut next_logic = Instant::now() + logic_interval;
    let mut next_render = Instant::now();
    let mut disconnected = false;
    let mut probe_size = false;

    while !app.quit_requested {
        let wait = if app.dirty {
            Duration::ZERO
        } else {
            next_logic.min(next_render).saturating_duration_since(Instant::now())
        };
        let first = match rx.recv_timeout(wait) {
            Ok(msg) => Some(msg),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        // Preserve click ordering across resizes, but only allocate a frame for
        // the final size of a resize burst. Bound work under continuous motion.
        for msg in first.into_iter().chain(rx.try_iter()).take(256) {
            match msg {
                RawMessage::Bytes(bytes) => parser.feed_bytes(&bytes),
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
        for event in parser.events.drain(..) {
            match event {
                InputEvent::Key(k) => app.handle_key(k),
                InputEvent::Mouse(m) => {
                    app.handle_mouse(m);
                    app.dirty |= m.kind != MouseKind::Move;
                }
                InputEvent::Paste(p) => app.handle_paste(&p),
                InputEvent::Graphics(g) => app.handle_graphics_report(g),
                InputEvent::Resize(c, r) => {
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

        let now2 = Instant::now();
        app.check_probe_timeout(now2);
        app.poll_updater();
        let mut ticks = 0;
        while now2 >= next_logic && ticks < 4 {
            app.tick_logic();
            next_logic += logic_interval;
            ticks += 1;
        }
        if now2 > next_logic + Duration::from_millis(200) {
            next_logic = now2 + logic_interval;
        }

        let render_interval = if app.state.eco {
            Duration::from_millis(125) // 8 FPS eco
        } else {
            Duration::from_millis(50) // 20 FPS smooth
        };

        if app.dirty || now2 >= next_render {
            app.render_to_buffer();
            let diff = app.screen.render_diff();
            if probe_size || !diff.is_empty() {
                let result = (|| -> io::Result<()> {
                    if probe_size {
                        stdout.write_all(b"\x1b[16t")?;
                        probe_size = false;
                    }
                    stdout.write_all(diff.as_bytes())?;
                    stdout.flush()
                })();
                if result.is_err() {
                    break;
                }
            }
            next_render = now2 + render_interval;
        }
    }

    // Explicit quit already saved. A closed terminal bypasses that action.
    let save_failed = !app.quit_requested && !app.game.on_ascend && !app.save_now();
    app.stop_audio();
    let cleanup_gfx = app.screen.release_graphics();
    if !cleanup_gfx.is_empty() {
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
