#!/usr/bin/env bash
# Prints the Rust version a CI job builds with and stops the job unless it is
# the one in rust-toolchain.toml. release.yml has to name the same version.
set -euo pipefail
cd "$(dirname "$0")/.."

want="$(sed -n 's/^channel = "\([0-9.]*\)"$/\1/p' rust-toolchain.toml)"
[ -n "$want" ] || { echo "::error::rust-toolchain.toml names no fixed version"; exit 1; }

# Clears a directory override, which would beat rust-toolchain.toml.
rustup override unset

got="$(rustc --version)"
echo "$got"
case "$got" in
  "rustc $want "*) ;;
  *) echo "::error::this job builds with '$got', rust-toolchain.toml says $want"; exit 1 ;;
esac

named="$(sed -n 's/^ *toolchain: *"\{0,1\}\([^" #]*\).*/\1/p' .github/workflows/release.yml | sort -u)"
[ "$named" = "$want" ] || {
  echo "::error::release.yml names Rust '${named//$'\n'/, }', rust-toolchain.toml says $want"
  exit 1
}
