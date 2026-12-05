#!/usr/bin/env bash
# Build and stage the Linux-only browser helper, independent of Ziel's Cargo
# workspace. The pinned Servo workspace supplies the upstream Cargo.lock.
set -euo pipefail

if [[ $# -ne 2 ]]; then
    echo "usage: bash scripts/build-servo.sh <servo-checkout> <ziel-package-directory>" >&2
    exit 2
fi

repo="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
source_dir="$(realpath -m -- "$1")"
package="$(realpath -m -- "$2")"
target=x86_64-unknown-linux-gnu
servo_revision=4e136d8ef31b7c4748fbfac606ca463f3efd7537
renderer_src="$source_dir/support/ziel-servo"

if [[ ! -d "$source_dir/.git" ]]; then
    mkdir -p "$(dirname -- "$source_dir")"
    # The WPT corpus dominates a full checkout and is not part of the build.
    git clone --depth 1 --filter=blob:none --sparse --branch v0.8.0 \
        https://github.com/servo/servo.git "$source_dir"
    git -C "$source_dir" sparse-checkout set \
        components ports ffi tests/capi tests/unit resources .cargo
fi
if [[ "$(git -C "$source_dir" rev-parse HEAD)" != "$servo_revision" ]]; then
    echo "Servo checkout must be v0.8.0 at $servo_revision" >&2
    exit 1
fi

# Accept an existing build checkout if it already has the same workspace
# addition. No upstream renderer code or lockfile dependency version changes.
workspace_patch="$repo/support/servo/workspace.patch"
if ! git -C "$source_dir" apply --reverse --check "$workspace_patch" 2>/dev/null; then
    git -C "$source_dir" apply "$workspace_patch"
fi
mkdir -p "$renderer_src" "$package/libexec" "$package/licenses/servo"
cp "$repo"/support/servo/{Cargo.toml,main.rs} \
    "$repo"/src/dock/browser/{address,protocol}.rs "$renderer_src/"

# Tuning for this much larger dependency tree is independent of Ziel's LTO.
# Use the installed stable toolchain rather than Servo's rustup override,
# which also installs components used only by Servo's internal tools.
export CARGO_TARGET_DIR="$(realpath -m -- "${CARGO_TARGET_DIR:-$source_dir/target}")"
export CARGO_PROFILE_RELEASE_LTO=false
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export CARGO_PROFILE_RELEASE_STRIP=symbols
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
(
    cd "$source_dir"
    # Adding the local workspace member writes its entry into Servo's
    # upstream Cargo.lock; every third-party version remains pinned. Resolve
    # once, then build with --locked so a later index change cannot move them.
    cargo +stable metadata --format-version=1 >/dev/null
    cargo +stable build --locked --release --target "$target" --package ziel-servo
)

install -m 755 "$CARGO_TARGET_DIR/$target/release/ziel-servo" "$package/libexec/ziel-servo"
install -m 644 "$source_dir/LICENSE" "$package/licenses/servo/MPL-2.0.txt"
install -m 644 "$source_dir/resources/resource_protocol/license.html" \
    "$package/licenses/servo/third-party.html"
install -m 644 "$source_dir/Cargo.lock" "$package/licenses/servo/Cargo.lock"
# MPL source availability for the embedder additions, not just the binary.
mkdir -p "$package/licenses/servo/source"
cp "$repo"/support/servo/{Cargo.toml,main.rs,workspace.patch} \
    "$repo"/src/dock/browser/{address,protocol}.rs \
    "$package/licenses/servo/source/"
cat >"$package/licenses/servo/README.txt" <<EOF
Servo v0.8.0, revision $servo_revision:
https://github.com/servo/servo/tree/v0.8.0

The renderer adds the ziel-servo workspace member. Its sources and the exact
workspace patch are in ./source/. Build with:
  bash scripts/build-servo.sh <servo-checkout> <ziel-package-directory>
from the Ziel repository at the matching release tag.
EOF
