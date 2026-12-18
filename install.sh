#!/bin/sh
set -eu

say() { printf '%s\n' "$*"; }
fail() { printf 'Error: %s\n' "$*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || fail "Missing $1. Install it and run this script again."; }

modify_path=1
source_build=0
for arg in "$@"; do
    case "$arg" in
        --no-modify-path) modify_path=0 ;;
        --source) source_build=1 ;;
        --help) say "Usage: sh install.sh [--no-modify-path] [--source]"; exit 0 ;;
        *) fail "Unknown option: $arg" ;;
    esac
done

[ -n "${HOME:-}" ] || fail "HOME is not set."
root=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
system=$(uname -s)
case "$system" in
    Linux|Darwin) ;;
    *) fail "This installer supports Linux, macOS and WSL." ;;
esac

if [ "$source_build" -eq 0 ] && [ -f "$root/shellss" ]; then
    binary="$root/shellss"
    [ -x "$binary" ] || fail "The bundled shellss binary is not executable."
    say "Using bundled binary: $binary"
else
    [ -f "$root/Cargo.toml" ] || fail "Source files are missing. Use the bundled binary or clone the repository."
    need rustc
    need cargo
    version=$(rustc --version | awk '{print $2}')
    major=$(printf '%s' "$version" | cut -d. -f1)
    minor=$(printf '%s' "$version" | cut -d. -f2)
    case "$major:$minor" in *[!0-9:]*|:*) fail "Unrecognized Rust version: $version" ;; esac
    [ "$major" -gt 1 ] || { [ "$major" -eq 1 ] && [ "$minor" -ge 85 ]; } || fail "Rust 1.85 or newer is required."
    case "$system" in
        Linux)
            need pkg-config
            pkg-config --exists alsa || fail "ALSA headers are missing. Install libasound2-dev or alsa-lib-devel."
            ;;
        Darwin) need xcode-select; xcode-select -p >/dev/null 2>&1 || fail "Install the Xcode Command Line Tools." ;;
    esac
    if [ -f "$root/Cargo.lock" ]; then
        cargo build --release --locked --manifest-path "$root/Cargo.toml" --target-dir "$root/target"
    else
        cargo build --release --manifest-path "$root/Cargo.toml" --target-dir "$root/target"
    fi
    binary="$root/target/release/shellss"
    [ -f "$binary" ] || fail "Cargo did not produce the expected binary."
fi

for optional in ffmpeg yt-dlp deno; do
    command -v "$optional" >/dev/null 2>&1 || say "Warning: $optional is unavailable for features that require it."
done

bindir="$HOME/.local/bin"
configdir="$HOME/.config/shellss"
mkdir -p "$bindir" "$configdir"
[ ! -d "$bindir/shellss" ] || fail "The binary destination is a directory."
tmpbin=$(mktemp "$bindir/.shellss.XXXXXX")
tmpconfig=
cleanup() {
    [ -z "$tmpbin" ] || rm -f -- "$tmpbin"
    [ -z "$tmpconfig" ] || rm -f -- "$tmpconfig"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
cp "$binary" "$tmpbin"
chmod 755 "$tmpbin"
mv -f -- "$tmpbin" "$bindir/shellss"
tmpbin=

if [ ! -e "$configdir/config.toml" ]; then
    tmpconfig=$(mktemp "$configdir/.config.XXXXXX")
    cat "$root/config.example.toml" > "$tmpconfig"
    chmod 600 "$tmpconfig"
    ln "$tmpconfig" "$configdir/config.toml" || fail "Could not create the configuration without overwriting it."
fi

add_path() {
    profile=$1
    mkdir -p "$(dirname -- "$profile")"
    if ! grep -Fq '# shellss PATH' "$profile" 2>/dev/null; then
        printf '\n# shellss PATH\nexport PATH="$HOME/.local/bin:$PATH"\n' >> "$profile"
        say "PATH updated in $profile"
    fi
}

if [ "$modify_path" -eq 1 ]; then
    case "${SHELL:-/bin/sh}" in
        */fish)
            fishdir="${XDG_CONFIG_HOME:-$HOME/.config}/fish/conf.d"
            mkdir -p "$fishdir"
            if [ ! -e "$fishdir/shellss-path.fish" ]; then
                (set -C; printf 'fish_add_path -- "$HOME/.local/bin"\n' > "$fishdir/shellss-path.fish")
            fi
            say "Fish configuration at $fishdir/shellss-path.fish"
            ;;
        */zsh) add_path "${ZDOTDIR:-$HOME}/.zshenv" ;;
        */bash)
            add_path "$HOME/.bashrc"
            if [ -e "$HOME/.bash_profile" ]; then add_path "$HOME/.bash_profile"
            elif [ -e "$HOME/.bash_login" ]; then add_path "$HOME/.bash_login"
            else add_path "$HOME/.profile"; fi
            ;;
        *) add_path "$HOME/.profile" ;;
    esac
fi
say "Installed at $bindir/shellss"
case "${SHELL:-/bin/sh}" in
    */fish) say 'For this terminal: fish_add_path "$HOME/.local/bin"' ;;
    *) say "For this terminal: export PATH=\"\$HOME/.local/bin:\$PATH\"" ;;
esac
