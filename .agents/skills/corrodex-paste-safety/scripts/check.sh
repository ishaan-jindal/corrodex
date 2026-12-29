#!/usr/bin/env bash
# Runs TLC on the paste-safety model of corrodex's file operations.
# Exit 0 only when every invariant holds in every checked configuration.
set -u

here=$(cd "$(dirname "$0")/.." && pwd)
model="$here/model"
version=1.7.4
sha=936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88
jar=${TLA2TOOLS:-$HOME/.cache/corrodex-tla/tla2tools-$version.jar}

if [ ! -f "$jar" ]; then
    mkdir -p "$(dirname "$jar")"
    echo "fetching TLA+ tools $version into $jar" >&2
    if ! curl -fL --retry 2 -o "$jar.tmp" \
        "https://github.com/tlaplus/tlaplus/releases/download/v$version/tla2tools.jar"; then
        rm -f "$jar.tmp"
        exit 2
    fi
    if ! echo "$sha  $jar.tmp" | sha256sum -c - >&2; then
        rm -f "$jar.tmp"
        exit 2
    fi
    mv "$jar.tmp" "$jar"
fi

command -v java >/dev/null || { echo "java (11 or later) is required" >&2; exit 2; }

status=0
for pair in PasteSafety.cfg:PasteSafety.tla AskOnly.cfg:PasteSafety.tla LinkSafety.cfg:LinkSafety.tla; do
    cfg=${pair%%:*}
    tla=${pair#*:}
    echo "== $cfg" >&2
    meta=$(mktemp -d)
    java -cp "$jar" tlc2.TLC -workers 1 -fp 0 -lncheck final -metadir "$meta" \
        -config "$model/$cfg" "$model/$tla"
    code=$?
    rm -rf "$meta"
    if [ "$code" -ne 0 ]; then
        echo "== $cfg: TLC exited $code" >&2
        status=1
    fi
done
exit "$status"
