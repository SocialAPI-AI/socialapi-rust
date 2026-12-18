#!/usr/bin/env bash
# Regenerates src/generated from openapi.json. Needs jq and cargo; installs the generator into .tools when missing.
set -euo pipefail
cd "$(dirname "$0")/.."

GENERATOR_VERSION=0.26.0

# On Windows, `bash` can be WSL's, which finds the Windows tools only under their full name.
exe=
if ! command -v cargo >/dev/null && command -v cargo.exe >/dev/null; then exe=.exe; fi

root=".tools/openapi-to-rust-$GENERATOR_VERSION"
generator="$root/bin/openapi-to-rust$exe"
[ -x "$generator" ] || "cargo$exe" install --locked --jobs 4 --root "$root" "openapi-to-rust@=$GENERATOR_VERSION"

"jq$exe" -f scripts/spec.jq openapi.json >.tools/spec.json
# Every schema enum keeps an unknown value as Custom(String). From the release after 0.26.0: extensible_enums = true.
{
  cat scripts/openapi-to-rust.toml
  echo '[extensible_enums]'
  "jq$exe" -r '.components.schemas | to_entries[] | select(.value.enum) | "\(.key) = true"' openapi.json
} >.tools/config.toml
rm -rf src/generated
"$generator" generate --config .tools/config.toml
