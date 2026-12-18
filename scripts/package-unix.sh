#!/bin/sh
set -eu

fail() { printf 'Error: %s\n' "$*" >&2; exit 1; }
[ "$#" -eq 1 ] || fail "Usage: sh scripts/package-unix.sh vVERSION"
version=$1
case "$version" in v[0-9]* ) ;; *) fail "Invalid version tag." ;; esac
case "$version" in *[!a-zA-Z0-9._-]*) fail "Invalid version tag." ;; esac
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
case "$(uname -s)" in
    Linux) platform=linux ;;
    Darwin) platform=macos ;;
    *) fail "Packaging supports Linux and macOS." ;;
esac
case "$(uname -m)" in
    x86_64|amd64) arch=x86_64 ;;
    arm64|aarch64) arch=aarch64 ;;
    *) fail "Unsupported CPU architecture." ;;
esac
[ -x "$root/target/release/shellss" ] || fail "Build the release binary first."
out="$root/dist"
mkdir -p "$out"
archive="shellss-$version-$platform-$arch.tar.gz"
tar -czf "$out/$archive" -C "$root/target/release" shellss \
    -C "$root" install.sh config.example.toml LICENSE README.md
(
    cd "$out"
    if command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$archive" > "$archive.sha256"
    elif command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$archive" > "$archive.sha256"
    else
        fail "shasum or sha256sum is required."
    fi
)
printf 'Created %s\n' "$out/$archive"
