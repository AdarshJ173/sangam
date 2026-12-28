#!/bin/sh
# Builds Sangam and puts the command and the skill where Claude Code and Codex look for them.
#   skill/install.sh              ~/.local/bin/sangam, ~/.claude/skills/sangam, ~/.agents/skills/sangam
#   skill/install.sh --project D  the skill goes into D/.claude/skills and D/.agents/skills instead
#   skill/install.sh --remove     takes away what this script put there
# Needs Rust (cargo) and Linux on x86-64. Uses the network for nothing.
set -e
here=$(cd "$(dirname "$0")" && pwd)
base=$HOME bin=${SANGAM_BIN:-$HOME/.local/bin}
case "$1" in
    --project) base=$(cd "$2" && pwd);;
    --remove)
        for d in "$HOME/.claude/skills/sangam" "$HOME/.agents/skills/sangam"; do
            [ -f "$d/.installed-by-sangam" ] && rm -r "$d" && echo "removed $d"
        done
        [ -f "$bin/sangam" ] && rm "$bin/sangam" && echo "removed $bin/sangam"
        store=${SANGAM_CACHE:-${XDG_CACHE_HOME:-$HOME/.cache}/sangam}
        [ -d "$store" ] && echo "what Sangam kept from files it read is still in $store ($(du -sh "$store" | cut -f1)); delete it if you like"
        exit 0;;
    "") ;;
    *) sed -n '2,6s/^# //p' "$0"; exit 2;;
esac
[ "$(uname -sm)" = "Linux x86_64" ] || { echo "Sangam makes machine code for Linux on x86-64, and this is $(uname -sm)."; exit 1; }
command -v cargo > /dev/null || { echo "cargo isn't installed: https://rustup.rs"; exit 1; }
(cd "$here/.." && cargo build --release --quiet)
mkdir -p "$bin"
cp "$here/../target/release/sangam" "$bin/sangam.new" && mv "$bin/sangam.new" "$bin/sangam"
for d in "$base/.claude/skills/sangam" "$base/.agents/skills/sangam"; do
    if [ -e "$d" ] && [ ! -f "$d/.installed-by-sangam" ]; then
        echo "$d is already there and isn't ours, so it stays as it is"; continue
    fi
    mkdir -p "$d"; cp -r "$here/sangam/." "$d/"; : > "$d/.installed-by-sangam"
    echo "skill   $d"
done
echo "command $bin/sangam"
case ":$PATH:" in *":$bin:"*) ;; *) echo "add $bin to PATH so that agents can run \`sangam\`";; esac
"$bin/sangam" -e 'fn main() { print("Sangam works") }'
