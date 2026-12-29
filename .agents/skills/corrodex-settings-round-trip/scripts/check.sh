#!/usr/bin/env bash
# Round-trips corrodex's Settings through render/parse over generated values.
# Exit 0 when every generated value survives; 1 when one does not.
set -u

here=$(cd "$(dirname "$0")/.." && pwd)
if repo=$(git -C "$here" rev-parse --show-toplevel 2>/dev/null); then
    :
else
    repo=$(cd "$here/../../.." && pwd)
fi

command -v rustc >/dev/null || { echo "rustc is required" >&2; exit 2; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The probe includes settings.rs and history.rs as modules; their leading
# //! comments are only valid at the top of a module, so drop them.
sed '/^\/\/!/d' "$repo/src/settings.rs" > "$work/settings_body.rs"
sed '/^\/\/!/d' "$repo/src/history.rs" > "$work/history_body.rs"
cp "$here/scripts/probe.rs" "$work/main.rs"
rustc -O -A warnings "$work/main.rs" -o "$work/probe" || exit 2
"$work/probe"
