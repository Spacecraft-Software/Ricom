#!/bin/sh
# SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
# SPDX-License-Identifier: MPL-2.0
# Checks that jq, Nushell and PowerShell read ricomctl's JSON, and read it the same way.
# Needs all three, and a built ricomctl, but no X server and no ricom.
set -eu
ctl=${1:-target/debug/ricomctl}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

same() { # what, expected, actual
    if [ "$2" != "$3" ]; then
        echo "$1: expected '$2', got '$3'" >&2
        exit 1
    fi
    echo "ok: $1"
}

# How many effects there are, counted without JSON.
effects=$("$ctl" effect list --fields effect --print0 | tr -cd '\0' | wc -c | tr -d ' ')
[ "$effects" -gt 0 ]

"$ctl" effect list > "$tmp/list.json"
same "jq reads a list" "$effects" "$(jq '.data | length' "$tmp/list.json")"
same "Nushell reads a list" "$effects" \
    "$(nu --no-config-file --stdin -c 'from json | get data | length' < "$tmp/list.json")"
same "PowerShell reads a list" "$effects" \
    "$(pwsh -NoProfile -Command '($input | ConvertFrom-Json).data.Count' < "$tmp/list.json")"

# An error goes to stderr, with its exit code as a number.
code=0
XDG_RUNTIME_DIR="$tmp" DISPLAY=:987 "$ctl" window list > "$tmp/out" 2> "$tmp/error.json" || code=$?
same "no ricom" 6 "$code"
same "stdout stays empty" "" "$(cat "$tmp/out")"
same "jq reads an error" 7 "$(jq '.error.exit_code + 1' "$tmp/error.json")"
same "Nushell reads an error" 7 \
    "$(nu --no-config-file --stdin -c 'from json | get error.exit_code | $in + 1' < "$tmp/error.json")"
same "PowerShell reads an error" 7 \
    "$(pwsh -NoProfile -Command '($input | ConvertFrom-Json).error.exit_code + 1' < "$tmp/error.json")"

# The two documents without an envelope.
"$ctl" describe > "$tmp/describe.json"
commands=$(jq '.commands | length' "$tmp/describe.json")
[ "$commands" -gt 0 ]
same "Nushell reads describe" "$commands" \
    "$(nu --no-config-file --stdin -c 'from json | get commands | length' < "$tmp/describe.json")"
same "PowerShell reads describe" "$commands" \
    "$(pwsh -NoProfile -Command '($input | ConvertFrom-Json).commands.Count' < "$tmp/describe.json")"

"$ctl" schema > "$tmp/schema.json"
same "jq reads schema" object "$(jq -r type "$tmp/schema.json")"
nu --no-config-file --stdin -c 'from json | ignore' < "$tmp/schema.json"
pwsh -NoProfile -Command '$null = $input | ConvertFrom-Json -ErrorAction Stop' < "$tmp/schema.json"
echo "ok: Nushell and PowerShell read schema"
