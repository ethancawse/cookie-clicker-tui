# Installation & Launch Guide

[Back to README](README.md) · [One-Step Install](#one-step-install) · [Importing Saves](#importing-saves) · [Platform Prerequisites](#platform-prerequisites-building-from-source) · [Troubleshooting](#troubleshooting)

Download a prebuilt standalone binary from **[GitHub Releases](https://github.com/ethancawse/cookie-clicker-tui/releases/latest)**, or build from source after installing the [platform prerequisites](#platform-prerequisites-building-from-source). All game assets are embedded in the executable — Steam is not required to play.

## One-Step Install

### Windows (PowerShell)

```powershell
.\install.ps1
```

### macOS / Linux

```sh
./install.sh
```

### Any OS (Direct Cargo)

```sh
cargo install --path . --locked
```

Once installed, launch in any TrueColor terminal (fully resizable to any window size):

```sh
cookie-clicker-tui
```

Display modes can be chosen per launch with `--minimal` (text-only TUI), `--classic` (graphical TrueColor half-blocks), or `--full` (Sixel/Kitty pixel graphics; automatically falls back to Classic if unsupported). These flags override your saved preference for one launch. **`F7`** or **Options → Display** switches modes live and saves your preference without closing menus or changing bakeries. Pass `--eco` for an independent 8 FPS render cap in any mode.

To update a prebuilt binary in-place from GitHub Releases (with automatic SHA-256 verification), click **Update & Restart** when prompted in-game, or run `cookie-clicker-tui --update`. Pass `--no-update-check` (or toggle **Auto-check updates** in Options) to disable background startup checks.

## Importing Saves

Your TUI save lives at `~/.cookie-clicker-tui/save.txt` (your Steam `save.cki` is **never** modified — the engine enforces a hard read-only guard on Steam save paths).

### Import your Steam save (read-only copy)

```sh
cookie-clicker-tui --import-steam
```

After the first import, just run `cookie-clicker-tui` normally to keep playing your TUI copy. (Running `--import-steam` again will re-import from Steam into your TUI save, or pass `--save <new-path>` to keep separate profiles.)

### Import an exported `.txt` or `.cki` save file

```sh
cookie-clicker-tui --import-save path/to/export.txt
```

You can also paste or load saves anytime in-game via **Options → Import save / Load from file** or **`Ctrl+O`**.

## Platform Prerequisites (Building from Source)

Install [Rust & Cargo via rustup](https://rustup.rs/) (or `winget install Rustlang.Rustup` on Windows), plus:

| Platform | Prerequisites |
| --- | --- |
| **Windows** | Visual Studio Build Tools (**Desktop development with C++**) — standard Rust MSVC toolchain |
| **macOS** | Xcode Command Line Tools (`xcode-select --install`) |
| **Debian / Ubuntu** | `sudo apt install build-essential pkg-config libasound2-dev` |
| **Fedora** | `sudo dnf install gcc pkgconf-pkg-config alsa-lib-devel` |
| **Arch Linux** | `sudo pacman -S --needed base-devel pkgconf alsa-lib` |

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| `cookie-clicker-tui` not found after install | Ensure Cargo's bin folder (`%USERPROFILE%\.cargo\bin` on Windows or `$HOME/.cargo/bin` on macOS/Linux) is in your `PATH`, then reopen your terminal. |
| Startup reports a damaged or unreadable save | Back up the file first. To open a separate profile, use `cookie-clicker-tui --save recovery.txt` with a new filename. Do not use `--fresh` alone if you want to preserve the existing profile. |
| Showing Classic half-blocks instead of Full pixels (e.g. macOS `Terminal.app`) | **Full** mode requires Sixel or Kitty graphics protocol support. On macOS, launch inside **Ghostty, Kitty, WezTerm, or iTerm2** (`Terminal.app` has no pixel graphics protocol). On Windows, use **Windows Terminal** (or WezTerm). |
| Garbled images or laggy remote SSH session | Launch with `cookie-clicker-tui --minimal --eco` for text-only at 8 FPS, or `--classic --eco` for half-blocks at 8 FPS. **`Ctrl+L`** forces a full redraw in any mode. |
| Terminal doesn't forward Shift/Ctrl + Click | Hover over the button/building/plot and press **`X`** (Shift), **`V`** (Ctrl), or **`Z`** (Shift+Ctrl). |
| No audio / running headless | Pass `--no-audio`, or adjust Sound/Music sliders in **Options** (press **`O`**). |
