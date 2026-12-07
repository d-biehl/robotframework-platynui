#!/bin/bash
set -u
# platynui-rhel8-session.sh — the tail of the RHEL 8 lane's wrapper chain.
#
# robot.toml's `real-rhel8` profile configures
#
#   wrapper = ["scripts/startxsession.sh", "--window-manager", "mutter", "--", "scripts/platynui-rhel8-session.sh"]
#
# so robotcode re-executes itself through the X11 session (managed by Mutter, as
# on an RHEL 8 desktop) and appends its own command line, which arrives here as
# "$@". This script prepares the environment and `exec`s that command in the
# foreground, with stdio passed through and its exit code propagated.
#
# It is the RHEL 8 counterpart of platynui-robot-session.sh, which serves the
# other Linux lanes, and differs from it on purpose: the lane tests the
# manylinux_2_28 wheels that scripts/rhel8-lane.sh installed in a Rocky Linux
# 8.6 container, so nothing here is built with Cargo. The only thing it builds is
# the GTK 2 fixture, a C program.
#
# There is nothing to start here by hand. Run the lane with
#
#   just test-acceptance-rhel8
#
# which starts the container and, inside it, `robotcode --profile real-rhel8 run`.
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

# Refuse a bare invocation before touching anything: without the command
# RobotCode appends there is nothing to run.
if [ "$#" -eq 0 ]; then
  echo "ERROR: nothing to run — this script is the tail of the real-rhel8 wrapper and" >&2
  echo "       is started by robotcode itself, which appends the command to run." >&2
  echo "       Run the lane with \`robotcode --profile real-rhel8 run\` inside its" >&2
  echo "       container, which \`just test-acceptance-rhel8\` sets up." >&2
  exit 2
fi

# startxsession.sh brings the AT-SPI bus up and sets AT_SPI_BUS_ADDRESS; set it
# up here only if the surrounding session has not (setup-atspi.sh is not
# idempotent).
if [ -z "${AT_SPI_BUS_ADDRESS:-}" ]; then
  # shellcheck source=scripts/setup-atspi.sh
  source "$SCRIPT_DIR/setup-atspi.sh"
else
  echo "AT-SPI already configured (AT_SPI_BUS_ADDRESS set) — skipping setup-atspi.sh" >&2
fi
"$SCRIPT_DIR/linux-a11y-enable.sh" || echo "WARNING: failed to enable the a11y IsEnabled status" >&2

# The repository is mounted read-only in the lane's container, so the fixture
# is built outside it.
GTK2_BUILD_DIR="${TMPDIR:-/tmp}/platynui-test-app-gtk2"
echo "Building the GTK 2 test app into $GTK2_BUILD_DIR ..." >&2
if ! make -s -C "$PROJECT_DIR/apps/test-app-gtk2" BUILD_DIR="$GTK2_BUILD_DIR"; then
  echo "ERROR: failed to build apps/test-app-gtk2 (it needs gcc, make and GTK 2's development files)" >&2
  exit 1
fi
export PLATYNUI_TEST_APP_GTK2_BIN="$GTK2_BUILD_DIR/platynui-test-app-gtk2"
echo "GTK 2 test app: $PLATYNUI_TEST_APP_GTK2_BIN (Robot Framework launches it)" >&2

# GTK 2 joins the accessibility bus only with these modules loaded; without
# them its applications do not appear in the tree at all.
export GTK_MODULES=gail:atk-bridge
unset NO_AT_BRIDGE

# A GNOME session on RHEL 8 runs gsd-xsettings, which publishes the desktop's
# settings to X11 toolkits; GTK 2 takes its double-click time from it (GNOME's
# 400 ms). Without it GTK 2 falls back to 250 ms, shorter than a desktop ever
# has, and misses the double-clicks pointer input sends. It ends with the X server.
if [ -x /usr/libexec/gsd-xsettings ]; then
  /usr/libexec/gsd-xsettings >/dev/null 2>&1 &
  echo "Started gsd-xsettings (PID $!), as a GNOME session does" >&2
else
  echo "WARNING: /usr/libexec/gsd-xsettings is missing (gnome-settings-daemon); GTK 2 keeps its 250 ms double-click time" >&2
fi

echo "Running: $*" >&2
exec "$@"
