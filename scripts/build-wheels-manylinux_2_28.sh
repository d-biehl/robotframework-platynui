#!/usr/bin/env bash
# build-wheels-manylinux_2_28.sh — build the manylinux_2_28 wheels of
# platynui-native, platynui-cli and platynui-inspector.
#
# These are the wheels for glibc 2.28 systems such as RHEL 8. They are built
# without the default `wayland` feature, which leaves out the Wayland backend and
# with it libxkbcommon, so they need nothing beyond the manylinux 2.28 policy;
# `--auditwheel check` fails the build if anything else creeps in.
#
# Runs INSIDE quay.io/pypa/manylinux_2_28_<arch> with the repository at the
# working directory and a cache volume at /cache. Start it through
#
#   just build-linux-wheels-manylinux_2_28 [profile]
#
# which picks the image for this machine's architecture. CI builds the same
# wheels through PyO3/maturin-action (.github/workflows/ci.yml, build-wheels-linux).
#
# Arguments: [profile]  Cargo profile, default `dist` (as CI).
# Environment: HOST_UID/HOST_GID — hand the wheels to this owner when done, so a
#              rootful engine (Docker) leaves no root-owned files in dist/. Leave
#              them unset under rootless Podman, whose root already is the user.
set -euo pipefail

profile="${1:-dist}"

# Toolchain, registry and build output live in the cache volume, apart from the
# host's target/ (whose build scripts were linked against a newer glibc).
export CARGO_HOME=/cache/cargo RUSTUP_HOME=/cache/rustup CARGO_TARGET_DIR=/cache/target
export PATH="$CARGO_HOME/bin:/opt/python/cp312-cp312/bin:$PATH"

if ! command -v cargo >/dev/null; then
  echo "Installing the Rust toolchain into the cache volume ..." >&2
  curl -sSf https://sh.rustup.rs | sh -s -- -y -q --profile minimal --default-toolchain stable --no-modify-path
fi
python -m pip install -q --root-user-action=ignore "maturin>=1.9,<2.0"
echo "Building with $(rustc --version) and $(maturin --version), profile '$profile'" >&2

for package in native cli inspector; do
  interpreter=()
  [ "$package" = native ] && interpreter=(-i python3.12)
  maturin build --profile "$profile" -m "packages/$package/Cargo.toml" -o dist \
    --no-default-features --compatibility manylinux_2_28 --auditwheel check "${interpreter[@]}"
done

if [ -n "${HOST_UID:-}" ]; then
  chown "$HOST_UID:${HOST_GID:-$HOST_UID}" dist/*-manylinux_2_28_*.whl
fi
