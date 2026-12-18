#!/usr/bin/env sh
set -eu

printf "\n"
printf "  Cookie Clicker TUI — Pure-Rust Standalone Installer\n"
printf "  ===================================================\n\n"

if ! command -v cargo >/dev/null 2>&1; then
    printf "Error: Rust / Cargo is not installed (or not on your PATH).\n\n"
    printf "Install Rust with:\n"
    printf "  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh\n\n"
    printf "Then reopen your terminal and re-run ./install.sh\n"
    exit 1
fi

# On Linux, rodio audio requires ALSA development headers at compile time
if [ "$(uname -s)" = "Linux" ]; then
    if command -v pkg-config >/dev/null 2>&1 && ! pkg-config --exists alsa 2>/dev/null; then
        printf "Warning: ALSA development headers were not detected (needed for native audio build).\n"
        printf "  Debian/Ubuntu: sudo apt install build-essential pkg-config libasound2-dev\n"
        printf "  Fedora:        sudo dnf install gcc pkgconf-pkg-config alsa-lib-devel\n"
        printf "  Arch:          sudo pacman -S --needed base-devel pkgconf alsa-lib\n\n"
    fi
fi

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
printf "Building & installing cookie-clicker-tui (all 399 assets embedded)...\n"
cargo install --path "$SCRIPT_DIR" --locked --force

printf "\nInstalled successfully!\n"
if command -v cookie-clicker-tui >/dev/null 2>&1; then
    printf "  %s\n" "$(cookie-clicker-tui --version)"
else
    printf "Note: Add Cargo's bin directory to your PATH to launch from anywhere:\n"
    printf "  export PATH=\"\$HOME/.cargo/bin:\$PATH\"\n"
fi

printf "\nQuick start (run from ANY terminal):\n"
printf "  cookie-clicker-tui                  # Launch and play immediately\n"
printf "  cookie-clicker-tui --import-steam   # Import a read-only copy of your Steam save\n"
printf "  cookie-clicker-tui --help           # Show all flags & controls\n\n"
