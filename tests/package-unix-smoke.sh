#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
base=$(CDPATH= cd -- "${TMPDIR:-/tmp}" && pwd -P)
tmp=$(mktemp -d "$base/shellss-package-test.XXXXXX")
cleanup() {
    case "$tmp" in
        "$base"/shellss-package-test.*) rm -rf -- "$tmp" ;;
        *) printf 'Unexpected temporary path: %s\n' "$tmp" >&2; exit 1 ;;
    esac
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
mkdir -p "$tmp/project/scripts" "$tmp/project/target/release" "$tmp/tools"
cp "$root/scripts/package-unix.sh" "$tmp/project/scripts/"
cp "$root/install.sh" "$root/config.example.toml" "$root/LICENSE" "$root/README.md" "$tmp/project/"
printf '#!/bin/sh\nexit 0\n' > "$tmp/project/target/release/shellss"
chmod +x "$tmp/project/target/release/shellss"
cat > "$tmp/tools/uname" <<'EOF'
#!/bin/sh
case "$1" in
    -s) printf '%s\n' "$FAKE_OS" ;;
    -m) printf '%s\n' "$FAKE_ARCH" ;;
    *) exit 1 ;;
esac
EOF
chmod +x "$tmp/tools/uname"
export PATH="$tmp/tools:$PATH"
export FAKE_OS=Linux FAKE_ARCH=x86_64
sh "$tmp/project/scripts/package-unix.sh" v1.2.3
export FAKE_OS=Darwin FAKE_ARCH=arm64
sh "$tmp/project/scripts/package-unix.sh" v1.2.3
for archive in shellss-v1.2.3-linux-x86_64.tar.gz shellss-v1.2.3-macos-aarch64.tar.gz; do
    [ -f "$tmp/project/dist/$archive" ]
    [ -f "$tmp/project/dist/$archive.sha256" ]
    tar -tzf "$tmp/project/dist/$archive" > "$tmp/contents"
    grep -Fx shellss "$tmp/contents" >/dev/null
    grep -Fx install.sh "$tmp/contents" >/dev/null
    (
        cd "$tmp/project/dist"
        if command -v shasum >/dev/null 2>&1; then
            shasum -a 256 -c "$archive.sha256"
        else
            sha256sum -c "$archive.sha256"
        fi
    )
done
printf 'Unix package smoke test passed.\n'
