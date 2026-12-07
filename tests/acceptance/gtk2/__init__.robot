*** Settings ***
Documentation       GTK 2 acceptance suites — they drive the REAL platform runtime against
...                 apps/test-app-gtk2 (a blueprint fixture, dev-docs/testing-strategy.md §5.1)
...                 through GTK 2's GAIL module and the AT-SPI bridge, on the RHEL 8 lane.
...
...                 LANE: only the ``real-rhel8`` profile selects these suites (tag ``platform:rhel8``).
...                 That lane runs in a Rocky Linux 8.6 container, installs the run's manylinux_2_28
...                 wheels, and runs an X11 session managed by Mutter (``just test-acceptance-rhel8``).
...
...                 APP ENVIRONMENT: scripts/platynui-rhel8-session.sh builds the C fixture, hands its
...                 path over via ``PLATYNUI_TEST_APP_GTK2_BIN`` and sets ``GTK_MODULES=gail:atk-bridge``,
...                 without which GTK 2 does not appear on the accessibility bus at all.
...
...                 All tests here are tagged ``acceptance`` (the test level), ``real`` (the build
...                 requirement) and ``platform:rhel8``. This top-level suite launches nothing: each
...                 child suite starts and tears down the instance it needs (pinned by ProcessId).

Test Tags           acceptance    real    platform:rhel8
