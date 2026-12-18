#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
base=$(CDPATH= cd -- "${TMPDIR:-/tmp}" && pwd -P)
tmp=$(mktemp -d "$base/shellss-install-test.XXXXXX")
cleanup() {
    case "$tmp" in
        "$base"/shellss-install-test.*) rm -rf -- "$tmp" ;;
        *) printf 'Unexpected temporary path: %s\n' "$tmp" >&2; exit 1 ;;
    esac
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

mkdir -p "$tmp/project" "$tmp/tools" "$tmp/home"
cp "$root/install.sh" "$root/config.example.toml" "$root/Cargo.toml" "$root/Cargo.lock" "$tmp/project/"
cat > "$tmp/tools/rustc" <<'EOF'
#!/bin/sh
printf 'rustc 1.85.0\n'
EOF
cat > "$tmp/tools/uname" <<'EOF'
#!/bin/sh
printf 'Linux\n'
EOF
cat > "$tmp/tools/pkg-config" <<'EOF'
#!/bin/sh
exit 0
EOF
cat > "$tmp/tools/cargo" <<'EOF'
#!/bin/sh
set -eu
while [ "$#" -gt 0 ]; do
    if [ "$1" = "--target-dir" ]; then
        mkdir -p "$2/release"
        printf '#!/bin/sh\nexit 0\n' > "$2/release/shellss"
        exit 0
    fi
    shift
done
exit 1
EOF
chmod +x "$tmp/tools/"*
export HOME="$tmp/home" SHELL=/bin/bash PATH="$tmp/tools:$PATH"
sh "$tmp/project/install.sh"
[ -x "$HOME/.local/bin/shellss" ]
[ -f "$HOME/.config/shellss/config.toml" ]
printf '\n' >> "$HOME/.config/shellss/config.toml"
config_sum=$(cksum "$HOME/.config/shellss/config.toml")
profile_sum=$(cksum "$HOME/.bashrc")
sh "$tmp/project/install.sh"
[ "$config_sum" = "$(cksum "$HOME/.config/shellss/config.toml")" ]
[ "$profile_sum" = "$(cksum "$HOME/.bashrc")" ]
cp "$tmp/project/target/release/shellss" "$tmp/project/shellss"
printf '#!/bin/sh\nexit 1\n' > "$tmp/tools/rustc"
printf '#!/bin/sh\nexit 1\n' > "$tmp/tools/cargo"
sh "$tmp/project/install.sh" --no-modify-path
[ "$config_sum" = "$(cksum "$HOME/.config/shellss/config.toml")" ]
[ "$profile_sum" = "$(cksum "$HOME/.bashrc")" ]
printf 'Idempotent installation verified.\n'
