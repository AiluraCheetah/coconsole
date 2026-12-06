#!/usr/bin/env bash
set -euo pipefail
scratch=$(mktemp)
trap 'rm -f "$scratch"' EXIT
cargo run --locked --quiet -- completion-probe >"$scratch"
# Source only the completion script emitted by this local fixture.
source "$scratch"

COMP_WORDS=(poc r)
COMP_CWORD=1
_poc poc r poc
[[ "${COMPREPLY[*]}" == "render r" ]]
printf 'root suggestions for r: %s\n' "${COMPREPLY[*]}"

COMP_WORDS=(poc r --f)
COMP_CWORD=2
_poc poc --f r
[[ "${COMPREPLY[*]}" == "--format --fast" ]]
printf 'alias flag suggestions for --f: %s\n' "${COMPREPLY[*]}"

COMP_WORDS=(poc render --format "")
COMP_CWORD=3
_poc poc "" --format
[[ "${COMPREPLY[*]}" == "text summary" ]]
printf 'format suggestions: %s\n' "${COMPREPLY[*]}"
