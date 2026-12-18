//! Self-contained embedded asset loader + optional `--game-dir` override + read-only Steam save discovery.

use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};

include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

#[derive(Clone, Debug)]
pub struct AppPaths {
    pub custom_assets_dir: Option<PathBuf>,
    pub steam_save_path: Option<PathBuf>,
    pub tui_data_dir: PathBuf,
    pub default_save_path: PathBuf,
    pub storage_path: PathBuf,
}

impl AppPaths {
    pub fn discover(explicit_game_dir: Option<&Path>) -> Self {
        let custom_assets_dir = explicit_game_dir.and_then(resolve_assets_dir);
        let steam_save_path = discover_steam_save_path(explicit_game_dir);
        let home = home_dir();
        let tui_data_dir = home.join(".cookie-clicker-tui");
        let default_save_path = tui_data_dir.join("save.txt");
        let storage_path = tui_data_dir.join("storage.json");
        Self {
            custom_assets_dir,
            steam_save_path,
            tui_data_dir,
            default_save_path,
            storage_path,
        }
    }

    /// Load an asset by relative path (e.g. `"img/icons.png"`, `"loc/EN.js"`, `"snd/tick.mp3"`, `"music/click.mp3"`).
    /// Prefers `--game-dir` override if set, then falls back to embedded compile-time bytes!
    pub fn load_asset(&self, rel: &str) -> Option<Cow<'static, [u8]>> {
        let clean = rel.trim_start_matches('/').replace('\\', "/");
        if let Some(ref dir) = self.custom_assets_dir {
            let p = dir.join(&clean);
            if let Ok(bytes) = fs::read(&p) {
                return Some(Cow::Owned(bytes));
            }
        }
        get_embedded(&clean).map(Cow::Borrowed)
    }

    pub fn load_asset_text(&self, rel: &str) -> Option<String> {
        let bytes = self.load_asset(rel)?;
        String::from_utf8(bytes.into_owned()).ok()
    }
}

pub fn home_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(p) = std::env::var("USERPROFILE") {
            return PathBuf::from(p);
        }
    }
    if let Ok(p) = std::env::var("HOME") {
        return PathBuf::from(p);
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn is_valid_assets_dir(dir: &Path) -> bool {
    dir.join("img").join("icons.png").is_file() && dir.join("loc").join("EN.js").is_file()
}

fn resolve_assets_dir(candidate: &Path) -> Option<PathBuf> {
    for t in [
        candidate.to_path_buf(),
        candidate.join("assets"),
        candidate.join("src"),
        candidate.join("resources").join("app").join("src"),
        candidate.join("app").join("src"),
    ] {
        if is_valid_assets_dir(&t) {
            return Some(t);
        }
    }
    None
}

fn parse_library_folders_vdf(vdf_path: &Path) -> Vec<PathBuf> {
    let mut libs = Vec::new();
    let Ok(content) = fs::read_to_string(vdf_path) else {
        return libs;
    };
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("\"path\"") {
            let rest = rest.trim();
            if let Some(inner) = rest.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                libs.push(PathBuf::from(inner.replace("\\\\", "\\")));
            }
        }
    }
    libs
}

/// Opportunistically locate a Steam Cookie Clicker `save.cki` (strictly read-only!) for `--import-steam`.
pub fn discover_steam_save_path(explicit_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(d) = explicit_dir {
        for cand in [
            d.join("save").join("save.cki"),
            d.parent().map(|p| p.join("save").join("save.cki")).unwrap_or_default(),
            d.join("resources").join("app").join("save").join("save.cki"),
        ] {
            if cand.is_file() {
                return Some(cand);
            }
        }
    }

    let mut roots: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        for drive in ["C:", "D:", "E:", "F:", "G:", "H:"] {
            for sub in [
                "Program Files (x86)\\Steam",
                "Program Files\\Steam",
                "Steam",
                "SteamLibrary",
                "PC Games\\Steam",
                "Games\\Steam",
                "Games\\SteamLibrary",
            ] {
                let p = PathBuf::from(format!("{drive}\\{sub}"));
                if p.is_dir() {
                    roots.push(p);
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let p = home_dir().join("Library/Application Support/Steam");
        if p.is_dir() {
            roots.push(p);
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let h = home_dir();
        for sub in [
            ".steam/steam",
            ".local/share/Steam",
            ".var/app/com.valvesoftware.Steam/.local/share/Steam",
        ] {
            let p = h.join(sub);
            if p.is_dir() {
                roots.push(p);
            }
        }
    }

    let mut expanded = roots.clone();
    for r in &roots {
        let vdf = r.join("steamapps").join("libraryfolders.vdf");
        for lib in parse_library_folders_vdf(&vdf) {
            if !expanded.contains(&lib) {
                expanded.push(lib);
            }
        }
    }

    for root in expanded {
        let save = root
            .join("steamapps")
            .join("common")
            .join("Cookie Clicker")
            .join("resources")
            .join("app")
            .join("save")
            .join("save.cki");
        if save.is_file() {
            return Some(save);
        }
    }
    None
}
