#!/bin/sh
# Drive corrodex headlessly: a fresh fixture folder, a scripted user session,
# and tree + screenshot + disk evidence.
#
# Usage: drive.sh SCRIPT.json NAME [--at SECONDS] [extra corrodex args...]
#   SCRIPT.json  Rune script (see drive feature files for examples)
#   NAME         evidence file stem
#   --at         when to capture (default 2.0; must be after the script's last event)
#
# Env:
#   EVIDENCE  where evidence lands (default /tmp/opencode/corrodex-verify/evidence)
#   FIXTURE   the throwaway folder the app opens (default /tmp/opencode/corrodex-verify/fixture)
#
# The fixture is deleted and rebuilt before every run, so file operations start
# from the same state. It is verification scaffolding, never repo content.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../../.." && pwd)
script=$1
name=$2
shift 2
at=2.0
if [ "${1:-}" = "--at" ]; then
    at=$2
    shift 2
fi
evidence=${EVIDENCE:-/tmp/opencode/corrodex-verify/evidence}
fixture=${FIXTURE:-/tmp/opencode/corrodex-verify/fixture}
mkdir -p "$evidence"
rm -rf "$fixture"
mkdir -p "$fixture/alpha" "$fixture/beta-dir"
: >"$fixture/alpha/inner.txt"
: >"$fixture/beta.txt"
: >"$fixture/gamma.md"
: >"$fixture/.hidden.txt"
cd "$repo"
# --script/--tree/--snap also switch settings off: the user's settings.toml is never read or written.
if ! cargo run --quiet -- "$fixture" \
    --script "$script" \
    --tree "$evidence/$name.tree.json" \
    --snap "$evidence/$name.png" \
    --at "$at" --scale 1 "$@" 2>"$evidence/$name.log"; then
    echo "drive failed; log:" >&2
    cat "$evidence/$name.log" >&2
    exit 1
fi
test -s "$evidence/$name.png"
test -s "$evidence/$name.tree.json"
# What the session did to the filesystem, after the run.
find "$fixture" -mindepth 1 | sort >"$evidence/$name.fixture.txt"
echo "evidence: $evidence/$name.png $evidence/$name.tree.json $evidence/$name.log $evidence/$name.fixture.txt"
