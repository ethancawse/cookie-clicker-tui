//! Zero-dependency background update checker, SHA-256 verified release installer,
//! and seamless in-place relauncher for Cookie Clicker TUI.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const REPO: &str = "ethancawse/cookie-clicker-tui";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const CHECK_INTERVAL_MS: f64 = 6.0 * 3600.0 * 1000.0;

#[derive(Clone, Debug)]
pub enum UpdateEvent {
    CheckFound { version: String, manual: bool },
    CheckUpToDate { latest: String, manual: bool },
    CheckFailed { error: String, manual: bool },
    InstallProgress(String),
    InstallDone(PathBuf),
    InstallFailed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlatformAsset {
    pub filename: &'static str,
    pub is_tar_gz: bool,
}

pub fn current_platform_asset() -> Option<PlatformAsset> {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        Some(PlatformAsset {
            filename: "cookie-clicker-tui-windows-x86_64.exe",
            is_tar_gz: false,
        })
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        Some(PlatformAsset {
            filename: "cookie-clicker-tui-macos-arm64.tar.gz",
            is_tar_gz: true,
        })
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        Some(PlatformAsset {
            filename: "cookie-clicker-tui-macos-x86_64.tar.gz",
            is_tar_gz: true,
        })
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        Some(PlatformAsset {
            filename: "cookie-clicker-tui-linux-x86_64.tar.gz",
            is_tar_gz: true,
        })
    }
    #[cfg(not(any(
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "x86_64"),
    )))]
    {
        None
    }
}

pub fn parse_semver(s: &str) -> Option<(u32, u32, u32)> {
    let trimmed = s.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    let patch = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

pub fn parse_tag_from_redirect_url(url: &str) -> Option<String> {
    let (_, after) = url.trim().split_once("/releases/tag/")?;
    let raw = after.split(['/', '?', '#']).next()?.trim();
    let clean = raw.trim_start_matches(['v', 'V']);
    parse_semver(clean)?;
    Some(clean.to_string())
}

pub fn lookup_sha256sum(sums_text: &str, filename: &str) -> Option<String> {
    for line in sums_text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if name == filename
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn curl_cmd() -> Command {
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut c = Command::new("curl.exe");
        c.creation_flags(CREATE_NO_WINDOW);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = Command::new("curl");

    cmd.stdin(Stdio::null());
    cmd
}

/// Checks GitHub's `/releases/latest` redirect header without consuming GitHub API rate limits.
pub fn fetch_latest_version() -> Result<String, String> {
    let url = format!("https://github.com/{REPO}/releases/latest");
    let null_dev = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let out = curl_cmd()
        .args([
            "-fsSIL",
            "--proto",
            "=https",
            "--tlsv1.2",
            "--connect-timeout",
            "3",
            "--max-time",
            "6",
            "-o",
            null_dev,
            "-w",
            "%{url_effective}",
            &url,
        ])
        .output()
        .map_err(|e| format!("Could not launch curl: {e}"))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            format!("Update check failed (curl exit {})", out.status)
        } else {
            err
        });
    }
    let effective = String::from_utf8_lossy(&out.stdout);
    parse_tag_from_redirect_url(&effective)
        .ok_or_else(|| format!("No release tag found at {}", effective.trim()))
}

fn download_url_to_file(url: &str, dest: &Path, max_time_secs: &str) -> Result<(), String> {
    let out = curl_cmd()
        .args([
            "-fsSL",
            "--proto",
            "=https",
            "--tlsv1.2",
            "--connect-timeout",
            "10",
            "--max-time",
            max_time_secs,
            "-o",
        ])
        .arg(dest)
        .arg(url)
        .output()
        .map_err(|e| format!("Could not launch curl: {e}"))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            format!("Download failed for {url} ({})", out.status)
        } else {
            err
        });
    }
    Ok(())
}

struct TempDirGuard(PathBuf);
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn validate_executable_header(path: &Path) -> Result<(), String> {
    let meta = fs::metadata(path).map_err(|e| format!("Cannot read downloaded binary: {e}"))?;
    if meta.len() < 100_000 {
        return Err(format!("Downloaded binary looks truncated ({} bytes)", meta.len()));
    }
    let mut f = File::open(path).map_err(|e| format!("Cannot open downloaded binary: {e}"))?;
    let mut magic = [0u8; 4];
    f.read_exact(&mut magic)
        .map_err(|e| format!("Cannot inspect downloaded binary header: {e}"))?;

    #[cfg(target_os = "windows")]
    let valid = &magic[0..2] == b"MZ";
    #[cfg(target_os = "linux")]
    let valid = &magic == b"\x7fELF";
    #[cfg(target_os = "macos")]
    let valid = matches!(
        magic,
        [0xcf, 0xfa, 0xed, 0xfe]
            | [0xfe, 0xed, 0xfa, 0xcf]
            | [0xca, 0xfe, 0xba, 0xbe]
            | [0xbe, 0xba, 0xfe, 0xca]
    );
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    let valid = true;

    if !valid {
        return Err("Downloaded file does not have a valid executable header".to_string());
    }
    Ok(())
}

fn backup_exe_path(exe: &Path) -> PathBuf {
    let mut s = exe.as_os_str().to_os_string();
    s.push(".old");
    PathBuf::from(s)
}

fn staged_exe_path(exe: &Path) -> PathBuf {
    let mut s = exe.as_os_str().to_os_string();
    s.push(".new");
    PathBuf::from(s)
}

/// Removes a `.old` binary left over from a prior Windows self-update.
pub fn cleanup_old_binary() {
    if let Ok(exe) = std::env::current_exe() {
        let old = backup_exe_path(&exe);
        if old.exists() {
            let _ = fs::remove_file(&old);
        }
    }
}

pub fn replace_binary(new_bin: &Path, target_exe: &Path) -> Result<(), String> {
    let staged = staged_exe_path(target_exe);
    let _ = fs::remove_file(&staged);
    fs::copy(new_bin, &staged).map_err(|e| {
        format!(
            "Cannot write to {} ({e}). If installed in a protected folder, update manually from GitHub Releases.",
            target_exe.parent().unwrap_or(target_exe).display()
        )
    })?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Err(e) = fs::set_permissions(&staged, fs::Permissions::from_mode(0o755)) {
            let _ = fs::remove_file(&staged);
            return Err(format!("Failed to mark updated binary executable: {e}"));
        }
        if let Err(e) = fs::rename(&staged, target_exe) {
            let _ = fs::remove_file(&staged);
            return Err(format!("Failed to replace {}: {e}", target_exe.display()));
        }
    }

    #[cfg(windows)]
    {
        let backup = backup_exe_path(target_exe);
        let _ = fs::remove_file(&backup);
        if let Err(e) = fs::rename(target_exe, &backup) {
            let _ = fs::remove_file(&staged);
            return Err(format!(
                "Could not move running executable aside ({e}). Try closing other instances and retrying."
            ));
        }
        if let Err(e) = fs::rename(&staged, target_exe) {
            let _ = fs::rename(&backup, target_exe);
            let _ = fs::remove_file(&staged);
            return Err(format!("Could not install updated executable ({e}); rolled back."));
        }
    }

    Ok(())
}

/// Downloads `v{version}` from GitHub Releases, verifies its SHA-256 against `SHA256SUMS.txt`,
/// extracts if needed, and atomically replaces the current executable.
pub fn download_and_install(
    version: &str,
    on_stage: impl Fn(&str),
) -> Result<PathBuf, String> {
    let clean_ver = version.trim().trim_start_matches(['v', 'V']);
    if parse_semver(clean_ver).is_none() {
        return Err(format!("Invalid version string: {version}"));
    }
    let asset = current_platform_asset().ok_or_else(|| {
        format!(
            "No prebuilt binary for this OS/architecture. Update via `cargo install` or https://github.com/{REPO}/releases/tag/v{clean_ver}"
        )
    })?;
    let current_exe = std::env::current_exe()
        .map_err(|e| format!("Cannot locate running executable: {e}"))?;

    // Fail fast if we cannot write into the executable's directory before downloading.
    let probe_path = staged_exe_path(&current_exe);
    if let Err(e) = File::create(&probe_path) {
        return Err(format!(
            "No write access to {} ({e}). Update manually or re-run with permissions.",
            current_exe.parent().unwrap_or(&current_exe).display()
        ));
    }
    let _ = fs::remove_file(&probe_path);

    let tmp_dir = std::env::temp_dir().join(format!(
        "cookie-clicker-tui-update-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&tmp_dir)
        .map_err(|e| format!("Failed creating temp update directory: {e}"))?;
    let _guard = TempDirGuard(tmp_dir.clone());

    let base_url = format!("https://github.com/{REPO}/releases/download/v{clean_ver}");

    on_stage(&format!("Fetching SHA256SUMS.txt for v{clean_ver}..."));
    let sums_path = tmp_dir.join("SHA256SUMS.txt");
    download_url_to_file(&format!("{base_url}/SHA256SUMS.txt"), &sums_path, "20")?;
    let sums_text = fs::read_to_string(&sums_path)
        .map_err(|e| format!("Failed reading SHA256SUMS.txt: {e}"))?;
    let expected_hash = lookup_sha256sum(&sums_text, asset.filename).ok_or_else(|| {
        format!(
            "Release v{clean_ver} checksums do not list {} yet (CI may still be building).",
            asset.filename
        )
    })?;

    on_stage(&format!("Downloading {}...", asset.filename));
    let asset_path = tmp_dir.join(asset.filename);
    download_url_to_file(&format!("{base_url}/{}", asset.filename), &asset_path, "120")?;

    on_stage("Verifying SHA-256 checksum...");
    let actual_hash = sha256_file(&asset_path)
        .map_err(|e| format!("Failed hashing downloaded release: {e}"))?;
    if actual_hash != expected_hash {
        return Err(format!(
            "SHA-256 checksum mismatch! Expected {expected_hash}, got {actual_hash}."
        ));
    }

    let extracted_bin = if asset.is_tar_gz {
        on_stage(&format!("Extracting v{clean_ver}..."));
        let stage_dir = tmp_dir.join("extract");
        fs::create_dir_all(&stage_dir)
            .map_err(|e| format!("Failed creating extraction dir: {e}"))?;
        let out = Command::new("tar")
            .args(["-xzf"])
            .arg(&asset_path)
            .arg("-C")
            .arg(&stage_dir)
            .arg("cookie-clicker-tui")
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("Could not launch tar to extract update: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(format!("tar extraction failed: {err}"));
        }
        stage_dir.join("cookie-clicker-tui")
    } else {
        asset_path
    };

    validate_executable_header(&extracted_bin)?;

    on_stage(&format!("Installing v{clean_ver}..."));
    replace_binary(&extracted_bin, &current_exe)?;
    Ok(current_exe)
}

/// Preserves persistent session flags when restarting into the updated binary,
/// while stripping one-shot startup actions (`--import-*`, `--fresh`, `--update`).
pub fn sanitize_relaunch_args(raw_args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < raw_args.len() {
        match raw_args[i].as_str() {
            "--import-steam" | "--fresh" | "--update" => {
                i += 1;
            }
            "--import-save" | "--render-preview" => {
                i += 2;
            }
            arg => {
                out.push(arg.to_string());
                i += 1;
            }
        }
    }
    out
}

/// Relaunches the newly installed binary inside the exact same terminal session.
pub fn relaunch_in_place(exe: &Path, raw_args: &[String]) -> Result<i32, String> {
    let args = sanitize_relaunch_args(raw_args);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = Command::new(exe).args(&args).exec();
        Err(format!("Failed to exec {}: {err}", exe.display()))
    }
    #[cfg(windows)]
    {
        let status = Command::new(exe)
            .args(&args)
            .status()
            .map_err(|e| format!("Failed to relaunch {}: {e}", exe.display()))?;
        Ok(status.code().unwrap_or(0))
    }
}

/* ============================================================================
   Pure-Rust Streaming SHA-256 (FIPS 180-4, zero external dependencies)
   ============================================================================ */

struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    fn new() -> Self {
        Self {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c,
                0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(h: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(Self::K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                Self::compress(&mut self.h, &block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            Self::compress(&mut self.h, &block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize_hex(mut self) -> String {
        let bit_len = self.total_len.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            for b in &mut self.buf[self.buf_len..64] {
                *b = 0;
            }
            let block = self.buf;
            Self::compress(&mut self.h, &block);
            self.buf_len = 0;
        }
        for b in &mut self.buf[self.buf_len..56] {
            *b = 0;
        }
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        Self::compress(&mut self.h, &block);

        let mut out = String::with_capacity(64);
        for word in self.h {
            use std::fmt::Write;
            let _ = write!(&mut out, "{word:08x}");
        }
        out
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize_hex()
}

pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut chunk = [0u8; 65_536];
    loop {
        let n = file.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        hasher.update(&chunk[..n]);
    }
    Ok(hasher.finalize_hex())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_fips_180_4_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn semver_redirect_and_checksum_parsing() {
        assert_eq!(parse_semver("v1.0.2"), Some((1, 0, 2)));
        assert_eq!(parse_semver("1.12.0"), Some((1, 12, 0)));
        assert!(is_newer("1.0.2", "1.0.1"));
        assert!(is_newer("v1.1.0", "1.0.9"));
        assert!(!is_newer("1.0.2", "1.0.2"));
        assert!(!is_newer("1.0.1", "1.0.2"));

        assert_eq!(
            parse_tag_from_redirect_url("https://github.com/ethancawse/cookie-clicker-tui/releases/tag/v1.0.2\n"),
            Some("1.0.2".to_string())
        );
        assert_eq!(
            parse_tag_from_redirect_url("https://github.com/ethancawse/cookie-clicker-tui/releases"),
            None
        );

        let sums = "\
            0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  cookie-clicker-tui-windows-x86_64.exe\n\
            fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210 *cookie-clicker-tui-macos-arm64.tar.gz\n";
        assert_eq!(
            lookup_sha256sum(sums, "cookie-clicker-tui-windows-x86_64.exe").as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(
            lookup_sha256sum(sums, "cookie-clicker-tui-macos-arm64.tar.gz").as_deref(),
            Some("fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210")
        );
        assert_eq!(lookup_sha256sum(sums, "missing.tar.gz"), None);
    }

    #[test]
    fn sanitize_relaunch_args_strips_one_shot_flags() {
        let raw: Vec<String> = [
            "--import-steam",
            "--save",
            "my.txt",
            "--import-save",
            "old.cki",
            "--fresh",
            "--eco",
            "--classic",
            "--update",
            "--no-audio",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        assert_eq!(
            sanitize_relaunch_args(&raw),
            vec!["--save", "my.txt", "--eco", "--classic", "--no-audio"]
        );
    }

    #[test]
    fn replace_binary_swaps_target_atomically() {
        let dir = std::env::temp_dir().join(format!("cc_updater_swap_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("cookie-clicker-tui.bin");
        let new_bin = dir.join("downloaded.bin");
        fs::write(&target, b"old-binary-content").unwrap();
        fs::write(&new_bin, b"new-binary-content").unwrap();

        replace_binary(&new_bin, &target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new-binary-content");
        let _ = fs::remove_dir_all(&dir);
    }
}
