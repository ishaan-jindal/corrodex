#!/bin/sh
# Read-only check: is this checkout worth driving headlessly?
# Writes only to the evidence folder; never touches the repo or the user's settings.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../../.." && pwd)
out=${EVIDENCE:-/tmp/opencode/corrodex-verify/evidence}
mkdir -p "$out"
cd "$repo"

echo "repo: $repo"
echo "rust: $(rustc --version 2>/dev/null || echo missing)"
echo "cargo: $(cargo --version 2>/dev/null || echo missing)"
if [ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ]; then
    echo "display: ${WAYLAND_DISPLAY:-$DISPLAY} (a real window is possible)"
else
    echo "display: none (headless still works)"
fi

# The one check that matters: the offscreen renderer needs a Vulkan driver.
# CI points VK_ICD_FILENAMES at lavapipe; a desktop uses its own driver.
if cargo run --quiet -- --snap "$out/doctor.png" --scene files --scale 1 \
    >"$out/doctor.log" 2>&1; then
    if [ -s "$out/doctor.png" ]; then
        echo "headless render: ok ($out/doctor.png)"
    else
        echo "headless render: FAILED (exit 0 but no PNG)"
        exit 1
    fi
else
    echo "headless render: FAILED"
    tail -n 20 "$out/doctor.log" >&2
    exit 1
fi
