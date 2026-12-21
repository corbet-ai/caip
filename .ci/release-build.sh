#!/usr/bin/env bash
# The package file of the caip library, made by the release run (`cidr release build`; the tests ran on the commit):
#   cargo package of caip, named caip-<version>.crate, left in CIDR_RELEASE_DIR.
# The version and the output directory come from the release run; promotion adds SHA256SUMS.
set -euo pipefail
: "${CIDR_RELEASE_DIR:?run by cidr release build}"
: "${CIDR_RELEASE_VERSION:?run by cidr release build}"
: "${CIDR_RELEASE_PROGRAM:?run by cidr release build}"
if [ "$CIDR_RELEASE_PROGRAM" != "caip" ]; then
  echo "CIDR_RELEASE_PROGRAM=$CIDR_RELEASE_PROGRAM names no released program" >&2
  exit 1
fi
root=$(git rev-parse --show-toplevel)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
git -C "$root" archive HEAD | tar -x -C "$work"
export CARGO_TARGET_DIR="$work/target"
# No compiler wrapper of the job's environment may touch the release's bytes.
export RUSTC_WRAPPER='' RUSTC_WORKSPACE_WRAPPER='' CARGO_BUILD_RUSTC_WRAPPER='' CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=''
export CARGO_INCREMENTAL=0
# The crate's data/ files are package inputs, not build inputs; fetch the locked dependencies first.
(cd "$work" && cargo fetch --locked)
# `cargo pkgid` prints `...#<version>` when the dir is named `caip` and `...#caip@<version>` in a temp dir.
crate_version=$(cd "$work" && cargo pkgid -p caip | sed 's/.*#//; s/.*@//')
if [ "$crate_version" != "$CIDR_RELEASE_VERSION" ]; then
  echo "Cargo.toml does not say version $CIDR_RELEASE_VERSION (says $crate_version)" >&2
  exit 1
fi
# The toolchain is part of what the checksum means: say which one made this file.
rustc -vV >&2
cd "$work"
cargo package --locked --no-verify -p caip
install -m 0644 "$CARGO_TARGET_DIR/package/caip-$CIDR_RELEASE_VERSION.crate" \
  "$CIDR_RELEASE_DIR/caip-${CIDR_RELEASE_VERSION}.crate"
