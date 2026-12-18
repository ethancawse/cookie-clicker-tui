use std::env;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            collect_files(root, &p, out);
        } else if p.is_file() {
            let rel = p
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            // Never embed JS game engine code or personal saves
            if rel.ends_with(".cki")
                || rel == "main.js"
                || rel == "base64.js"
                || rel.starts_with("minigame")
            {
                continue;
            }
            out.push((rel, p));
        }
    }
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let assets_dir = manifest_dir.join("assets");
    println!("cargo:rerun-if-changed=assets");

    let mut files = Vec::new();
    for sub in ["img", "loc", "snd", "music"] {
        let sub_dir = assets_dir.join(sub);
        if sub_dir.is_dir() {
            collect_files(&assets_dir, &sub_dir, &mut files);
        }
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let dest = out_dir.join("embedded_assets.rs");
    let mut f = File::create(&dest).expect("create embedded_assets.rs");

    writeln!(f, "pub fn get_embedded(rel: &str) -> Option<&'static [u8]> {{").unwrap();
    writeln!(f, "    match rel {{").unwrap();
    for (rel, full) in &files {
        let abs = full.to_string_lossy().replace('\\', "/");
        writeln!(f, "        {rel:?} => Some(include_bytes!({abs:?})),").unwrap();
    }
    writeln!(f, "        _ => None,").unwrap();
    writeln!(f, "    }}").unwrap();
    writeln!(f, "}}").unwrap();
    writeln!(f, "pub const EMBEDDED_ASSET_COUNT: usize = {};", files.len()).unwrap();
}
