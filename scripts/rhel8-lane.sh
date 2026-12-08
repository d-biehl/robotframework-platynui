#!/usr/bin/env bash
# rhel8-lane.sh — the RHEL 8 acceptance lane, run INSIDE a Rocky Linux 8.6
# container (docker.io/library/rockylinux:8.6, the Docker official image) of the
# host's architecture. Not rockylinux/rockylinux:8.6: that one lists its ARM
# image under the architecture `armv8`, which Docker does not match on arm64.
#
# It proves the manylinux_2_28 wheels (the X11-only build for glibc 2.28 systems)
# on RHEL 8.6's own packages, the way a user installs them:
#   1. RHEL 8.6's package state from Rocky's frozen 8.6 vault, signature-checked;
#   2. an X server, Mutter (RHEL 8's window manager), the AT-SPI stack, D-Bus and
#      GTK 2 with its development files;
#   3. a uv-managed Python 3.12 with PlatynUI installed from /wheels, which holds
#      the run's pure-Python wheel and both Linux variants: the installer picks;
#   4. checks that the glibc 2.28 variant was picked and imports;
#   5. `robotcode --profile real-rhel8 run` (the GTK 2 suites) — the profile's
#      wrapper brings up the X11 session, its tail builds the GTK 2 fixture;
#   6. a Markdown summary of the run in /results/summary.md.
# With PLATYNUI_RHEL8_MODE=shell, steps 5 and 6 give way to an interactive shell
# inside the same session, for debugging.
#
# Mounts:      /src (the repository, read-only), /wheels (read-only), /results
#              (writable).
# Environment: PLATYNUI_BACKEND — headless (Xvfb) or nested (Xephyr on the
#              host's DISPLAY, whose socket the caller mounts). PLATYNUI_RHEL8_MODE —
#              run (default) or shell. PLATYNUI_RHEL8_RUN_ARGS — extra `robotcode
#              run` arguments, split on whitespace. HOST_UID/HOST_GID —
#              hand /results to this owner at the end, for a rootful engine
#              (Docker); leave them unset under rootless Podman.
#
# Started by scripts/rhel8-container.sh (`just test-acceptance-rhel8`,
# `just shell-rhel8`) and by the `acceptance-rhel8` job in .github/workflows/ci.yml.
set -euo pipefail

ROCKY_VAULT="https://dl.rockylinux.org/vault/rocky/8.6"
ARCH="$(uname -m)"
PACKAGES=(
  xorg-x11-server-Xvfb xorg-x11-server-Xephyr xorg-x11-xkb-utils dbus-x11 glib2 glibc-langpack-de
  mutter gnome-settings-daemon mesa-dri-drivers
  at-spi2-core at-spi2-atk
  gtk2 gtk2-devel gcc make
)

section() { printf '\n== %s\n' "$*"; }

if [ -n "${HOST_UID:-}" ]; then
  trap 'chown -R "$HOST_UID:${HOST_GID:-$HOST_UID}" /results' EXIT
fi

section "Package repositories: Rocky Linux 8.6 vault ($ARCH)"
rm -f /etc/yum.repos.d/*.repo
for repo in BaseOS AppStream; do
  cat >>/etc/yum.repos.d/rocky-8.6-vault.repo <<EOF
[${repo,,}]
name=Rocky Linux 8.6 ${repo} (vault)
baseurl=${ROCKY_VAULT}/${repo}/${ARCH}/os/
gpgcheck=1
gpgkey=file:///etc/pki/rpm-gpg/RPM-GPG-KEY-rockyofficial

EOF
done
dnf install -y -q "${PACKAGES[@]}"

section "System under test"
cat /etc/redhat-release
echo "architecture: $ARCH"
ldd --version | sed -n 1p
rpm -q gtk2 mutter at-spi2-core at-spi2-atk

# Mutter and the session bus want a machine ID; the image's /etc/machine-id is
# empty, which `dbus-uuidgen --ensure` refuses to repair.
[ -s /etc/machine-id ] || dbus-uuidgen >/etc/machine-id
export HOME=/root LANG=C.UTF-8
# As on a desktop: startxsession.sh creates its session directories below it.
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
mkdir -p -m 0700 "$XDG_RUNTIME_DIR"

section "Install uv"
# The official uv build runs on glibc 2.28; a host's uv may not (a distribution
# package can need a newer glibc), so the lane installs its own — the latest, as
# CI's setup-uv does.
curl -LsSf https://astral.sh/uv/install.sh | env UV_INSTALL_DIR=/usr/local/bin UV_NO_MODIFY_PATH=1 sh
uv --version

section "Install PlatynUI from /wheels"
# The version under test is that of the newest manylinux_2_28 platynui-native
# wheel. Pinning it keeps a newer dev version on PyPI out of the resolution.
native_wheel="$(find /wheels -maxdepth 1 -name 'platynui_native-*-manylinux_2_28_*.whl' | sort -V | tail -1)"
if [ -z "$native_wheel" ]; then
  echo "ERROR: /wheels holds no manylinux_2_28 platynui-native wheel" >&2
  exit 1
fi
version="$(basename "$native_wheel" | cut -d- -f2)"
echo "version under test: $version"
uv venv -q -p 3.12 /opt/venv
export VIRTUAL_ENV=/opt/venv PATH="/opt/venv/bin:$PATH"
# PlatynUI's own packages come from /wheels only; this is where the installer
# chooses between the manylinux_2_34 and manylinux_2_28 variants.
uv pip install -q --no-index --find-links /wheels --no-deps \
  "platynui-native==$version" "platynui-cli==$version" "platynui-inspector==$version" \
  "robotframework-platynui==$version"
# Their dependencies, and RobotCode for the profile run, come from PyPI; the
# packages above already satisfy the exact pins.
uv pip install -q --find-links /wheels \
  "robotframework-platynui[cli,inspector]==$version" "robotcode[runner]>=2.7.0"
python --version
robotcode --version

section "Check the installation"
site="$(python -c 'import sysconfig; print(sysconfig.get_paths()["purelib"])')"
for project in platynui_native platynui_cli platynui_inspector; do
  tags="$(grep '^Tag:' "$site"/"$project"-*.dist-info/WHEEL | tr '\n' ' ')"
  echo "$project: $tags"
  case "$tags" in
    *manylinux_2_28*) ;;
    *) echo "ERROR: $project was not installed from its manylinux_2_28 wheel" >&2; exit 1 ;;
  esac
done
python - <<'EOF'
import sys

import platynui_native
import PlatynUI.BareMetal

for module in (platynui_native, PlatynUI.BareMetal):
    print(f"{module.__name__}: {module.__file__}")
    if not module.__file__.startswith(sys.prefix + "/"):
        sys.exit(f"ERROR: {module.__name__} was not imported from the virtual environment")
EOF
platynui-cli --version

if [ "${PLATYNUI_RHEL8_MODE:-run}" = shell ]; then
  section "Debug shell in the RHEL 8 lane's session"
  cat <<'EOF'
The session (Mutter, AT-SPI, gsd-xsettings) comes up next, then the shell starts in it.
  robot -d /results /src/tests/acceptance/gtk2            # the GTK 2 suites
  "$PLATYNUI_TEST_APP_GTK2_BIN" &                          # the fixture (GTK_MODULES is set)
  platynui-cli list-providers / query … / pointer …        # the CLI from the wheels
  robotcode repl                                           # Robot Framework, interactively
/src is the repository, read-only; /results is the host's results/. `exit` ends the session.
EOF
  cd /src
  exec scripts/startxsession.sh --window-manager mutter -- scripts/platynui-rhel8-session.sh bash
fi

section "Run the real-rhel8 profile"
# The files this run writes; an earlier run's must not stand in for them when
# the lane stops before Robot Framework writes its own.
rm -f /results/output.xml /results/log.html /results/report.html /results/summary.md
cd /src
# Extra `robotcode run` arguments, such as `--suite '*.Gtk2.Modal' -X`, split on
# whitespace (no glob expansion).
read -r -a run_args <<<"${PLATYNUI_RHEL8_RUN_ARGS:-}"
status=0
robotcode --profile real-rhel8 run -d /results "${run_args[@]}" || status=$?

section "Summary"
# Read with Robot Framework's own API, so the summary does not depend on the
# RobotCode version PyPI serves.
python - /results/output.xml >/results/summary.md <<'EOF' || true
import sys
from pathlib import Path

from robot.api import ExecutionResult, ResultVisitor

release = Path("/etc/redhat-release").read_text().strip()
output = Path(sys.argv[1])
if not output.exists():
    print(f"### RHEL 8.6 lane ({release})\n\nNo `output.xml`: the lane stopped before the suites ran.")
    sys.exit()


class Failed(ResultVisitor):
    def __init__(self) -> None:
        self.tests = []

    def visit_test(self, test) -> None:
        if test.status == "FAIL":
            self.tests.append(test)


result = ExecutionResult(str(output))
stats = result.statistics.total
failed = Failed()
result.visit(failed)
print(f"### RHEL 8.6 lane ({release})\n")
print(f"{stats.passed} passed, {stats.failed} failed, {stats.skipped} skipped\n")
for test in failed.tests:
    message = test.message.splitlines()[0] if test.message else ""
    print(f"- **{test.longname}**: {message}")
EOF
cat /results/summary.md
exit "$status"
