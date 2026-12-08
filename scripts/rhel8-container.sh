#!/usr/bin/env bash
# rhel8-container.sh — start the RHEL 8 lane's container (Rocky Linux 8.6) on this
# host, with Podman or Docker.
#
#   scripts/rhel8-container.sh run [robotcode run args…]   # the real-rhel8 suites
#   scripts/rhel8-container.sh shell                       # a shell in the lane's session
#
# `just test-acceptance-rhel8` and `just shell-rhel8` call it. Inside the container
# scripts/rhel8-lane.sh installs RHEL 8.6's packages and the manylinux_2_28 wheels
# from the wheel directory, then runs the suites or opens the shell in an X11
# session managed by Mutter. CI runs scripts/rhel8-lane.sh with `docker run`
# directly, headless and in `run` mode.
#
# The session is visible when it can be: with a local X display on this host and
# PLATYNUI_BACKEND not `headless`, the container gets that display's socket and the
# lane's session opens in a Xephyr window on it. Otherwise it runs in Xvfb, as in
# CI.
#
# Only the one socket file goes into the container, as display :99 there — never
# the host's /tmp/.X11-unix directory. Xephyr in the container picks its own
# display number by the lock files in the container's /tmp, so with the host's
# directory mounted it would take the host's number and replace (and on exit
# remove) the host display's socket file. A bind-mounted file cannot be removed.
#
# Environment:
#   PLATYNUI_BACKEND=headless  keep the session in Xvfb (the recipes set it for headless=true)
#   PLATYNUI_RHEL8_WHEELS      the wheel directory (default: dist)
set -euo pipefail

mode="${1:-}"
[ "$#" -gt 0 ] && shift
case "$mode" in
  run | shell) ;;
  *) echo "usage: $0 run [robotcode run args…] | shell" >&2; exit 2 ;;
esac
cd "$(dirname "$0")/.."

engine="$(command -v podman || command -v docker || true)"
if [ -z "$engine" ]; then
  echo "The RHEL 8 lane needs Podman or Docker on PATH." >&2
  exit 1
fi
engine_name="$(basename "$engine")"

# The version under test is that of the newest manylinux_2_28 platynui-native
# wheel; its pure-Python companion must be there in the same version.
wheels="${PLATYNUI_RHEL8_WHEELS:-dist}"
native="$(find "$wheels" -maxdepth 1 -name 'platynui_native-*-manylinux_2_28_*.whl' 2>/dev/null | sort -V | tail -1)"
if [ -z "$native" ]; then
  echo "$wheels/ holds no manylinux_2_28 platynui-native wheel; build it with \`just build-linux-wheels-manylinux_2_28\`." >&2
  exit 1
fi
version="$(basename "$native" | cut -d- -f2)"
if [ ! -f "$wheels/robotframework_platynui-$version-py3-none-any.whl" ]; then
  echo "$wheels/ holds no robotframework_platynui $version wheel to go with $(basename "$native"); build it with \`just build-platynui-wheel\`." >&2
  exit 1
fi
wheels="$(cd "$wheels" && pwd)"
mkdir -p results

# The host display's socket appears in the container as this display.
CONTAINER_DISPLAY=99

args=(--rm
  -v "$PWD:/src:ro" -v "$wheels:/wheels:ro" -v "$PWD/results:/results"
  -e PLATYNUI_RHEL8_MODE="$mode" -e PLATYNUI_RHEL8_RUN_ARGS="$*")

# Rootless Podman maps the container's root to this user; Docker's root is the
# host's, so only Docker needs results/ handed back.
if [ "$engine_name" = docker ]; then
  args+=(-e HOST_UID="$(id -u)" -e HOST_GID="$(id -g)")
fi

# A local display, ":N" or ":N.S", whose socket file exists.
display_number=""
if [[ "${DISPLAY:-}" =~ ^:([0-9]+)(\.[0-9]+)?$ ]]; then
  display_number="${BASH_REMATCH[1]}"
fi
host_socket="/tmp/.X11-unix/X$display_number"
cookie_file=""
cleanup() { [ -n "$cookie_file" ] && rm -f "$cookie_file"; return 0; }
trap cleanup EXIT

if [ "${PLATYNUI_BACKEND:-}" != headless ] && [ -n "$display_number" ] && [ -S "$host_socket" ]; then
  # The lane's startxsession.sh then nests its X server (Xephyr) in this display.
  args+=(-v "$host_socket:/tmp/.X11-unix/X$CONTAINER_DISPLAY" -e DISPLAY=":$CONTAINER_DISPLAY"
    -e PLATYNUI_BACKEND=nested)
  if [ -n "${XAUTHORITY:-}" ] && [ -f "$XAUTHORITY" ] && command -v xauth >/dev/null; then
    # A cookie belongs to a host name and a display number: hand the display's
    # cookie over for the container's number, under this host's name.
    cookie="$(xauth -f "$XAUTHORITY" list "$DISPLAY" 2>/dev/null | awk 'NR == 1 { print $3 }')"
    if [ -n "$cookie" ]; then
      cookie_file="$(mktemp)"
      # mktemp leaves it readable by this user only, which is enough: rootless
      # Podman's root is this user, and Docker's root reads any file.
      xauth -f "$cookie_file" add "$(uname -n)/unix:$CONTAINER_DISPLAY" MIT-MAGIC-COOKIE-1 "$cookie"
      args+=(-v "$cookie_file:/tmp/.Xauthority:ro" -e XAUTHORITY=/tmp/.Xauthority --hostname "$(uname -n)")
    fi
  fi
  echo "RHEL 8 lane: visible session, a Xephyr window on $DISPLAY (headless=true keeps it in Xvfb)" >&2
  if [ "$engine_name" = docker ]; then
    echo "Docker runs the container as root. If Xephyr cannot open $DISPLAY, admit root once with:" >&2
    echo "  xhost +SI:localuser:root" >&2
  fi
else
  args+=(-e PLATYNUI_BACKEND=headless)
  if [ "${PLATYNUI_BACKEND:-}" != headless ] && [ -n "${DISPLAY:-}" ]; then
    echo "RHEL 8 lane: DISPLAY=$DISPLAY is no local display with a socket in /tmp/.X11-unix; running headless (Xvfb)" >&2
  else
    echo "RHEL 8 lane: headless session (Xvfb)" >&2
  fi
fi

if [ "$mode" = shell ]; then
  # A terminal for an interactive shell; piped commands work without one.
  if [ -t 0 ]; then args+=(-it); else args+=(-i); fi
fi

# Not exec'd, so the temporary cookie file is removed afterwards.
"$engine" run "${args[@]}" docker.io/library/rockylinux:8.6 bash /src/scripts/rhel8-lane.sh
