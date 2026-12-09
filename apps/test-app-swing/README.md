# PlatynUI Swing test app (Java 8)

A Java Swing test/fixture application for the **Java provider** on Windows — both of
its backends, the Java Access Bridge (JAB) and the in-JVM agent
([`java/agent`](../../java/agent)) — mirroring the role of
[`apps/test-app-qt`](../test-app-qt) for the native-widget tier in
[`dev-docs/testing-strategy.md`](../../dev-docs/testing-strategy.md) §5. Swing
implements no UIA provider on Windows, so this app is only reachable through those
two backends — which is exactly what the provider needs to exercise.

It is **plain Java 8 source**, not a Cargo crate (so it is `exclude`d from the
workspace in the root `Cargo.toml`, like the Qt app), built as a **self-contained
Gradle project** with a checked-in wrapper (current Gradle) — the same
self-bootstrapping toolchain story as the Java agent (`java/agent`). Any `java` 8+ on
`PATH` is the only prerequisite: the wrapper *client* runs on it, and everything
else self-provisions — the Gradle *daemon* JVM (Temurin 21, pinned in the
committed `gradle/gradle-daemon-jvm.properties` daemon JVM criteria), the JDK 21
compile toolchain targeting Java 8 bytecode (`--release 8`, Foojay resolver),
and the Temurin 8 launch runtime. The JVM running the build is independent of
what the fixture targets: the *product* stays a legacy-faithful Java 8 app. The
first build needs **network access** (Gradle distribution + JDK downloads,
cached user-level and shared with the Java agent's build). The app depends on
nothing beyond the JDK APIs, and the sources are platform-neutral: the same app
is to serve a Linux acceptance lane through the in-JVM agent on X11 (OpenSpec
change `java-provider-linux`).

## Build & run

```sh
just build-test-app-swing      # Gradle wrapper → build/classes/java/main (+ build/java-launchers.properties)
just run-test-app-swing        # Gradle `run` task: provisioned Java 8; JAB enabled for this process only (Windows)

# Options mirror the Qt/egui apps:
just run-test-app-swing --title MySwingWindow
just run-test-app-swing --auto-close 10       # self-close for CI
just run-test-app-swing --dialogs 1           # reserved for stage 4 (accepted no-op)
just run-test-app-swing --open-modal          # reserved for stage 4 (accepted no-op)

# Equivalent without just (multi-word args work here):
./gradlew run --args='--title "My Swing Window" --auto-close 10'
```

Consumers (the live tests of `crates/provider-java` and `crates/java-agent`, the
Robot acceptance suites) keep building their
own `java -D… -cp <classes> platynui.testapp.Main` command line: the classes
directory travels via `PLATYNUI_TEST_APP_SWING_CLASSES` and the launch JVM via
`PLATYNUI_TEST_APP_SWING_JAVA` (the acceptance recipe points it at the
provisioned Java 8 from `build/java-launchers.properties`; without it the PATH
`java` is used). Running the compiled classes works identically on the Java 8
runtime and on the JDK 21 toolchain — **in the default launch**. The diagnostic
modes below are the exception: `--app-context` reaches a JDK internal, so from
JDK 9 on it needs `--add-exports java.desktop/sun.awt=ALL-UNNAMED` (carried by
`JDK_JAVA_OPTIONS`, which Java 8 ignores) and exits rather than degrading
without it, and the security-policy mode needs a JDK that still has a security
manager, which is 23 and older (JEP 486).

### Diagnostic launch modes

Four opt-in flags reproduce, on a plain JVM, conditions a Java Web Start target
imposes — so coverage of them costs no Web Start installation (archived OpenSpec change
`java-agent-web-start`). The default launch does not touch any of them, and the
two that depend on a precondition (`--app-context`, `--require-security-manager`)
**fail the launch rather than degrading**: a fixture that quietly ran in one
`AppContext`, or quietly ran unsandboxed, would satisfy every assertion that does
not depend on the condition, which is all these modes exist to provide.

| Flag | What it does |
|---|---|
| `--app-context` | Builds the UI in a second AWT `AppContext`, leaving a never-shown launcher window in the first — so an observer's threads are in neither. Needs `--add-exports java.desktop/sun.awt=ALL-UNNAMED` from JDK 9 on. |
| `--companion-window` | With `--app-context`, also *shows* the launcher's window, so both toolkit worlds hold something readable; without it the flag has no effect. |
| `--require-security-manager` | Exits unless a security manager is installed **and** this code holds all permissions — the signed-`<all-permissions/>` JNLP shape. Pair with `-Djava.security.manager -Djava.security.policy=policy/trusted-app.policy -Dplatynui.fixture.classes=<classes as a URL path>`. Needs a JDK that still has a security manager: 23 and older (JEP 486). |
| `--wedge-after <s>` / `--wedge-for <s>` | Stops this window's event queue for a while, so "one toolkit world wedged, the others still answering" is observable. |

### Accessibility enablement (Windows)

The run recipe passes

```
-Djavax.accessibility.assistive_technologies=com.sun.java.accessibility.AccessBridge
```

which activates the Java Access Bridge **for this process only** — no `jabswitch`,
no persistent machine or user configuration, nothing written to
`%USERPROFILE%\.accessibility.properties`. The flag itself loads only JDK-own code
into the JVM (the same mechanism screen readers use). PlatynUI's Java provider
additionally attaches its in-JVM agent when the agent package is installed, unless
the agent backend is switched off (`providers.java.agent.enabled`) or limited to
`-javaagent` launches (`providers.java.agent.auto_attach`); the JAB-focused suites
switch the agent off.

Manual fallback for foreign apps you don't launch yourself: `jabswitch -enable`
(per-user, persistent; ships with the JDK).

On Linux the JDK's own counterpart is the `java-atk-wrapper` (distro package, e.g.
`libatk-wrapper-java`), enabled via
`-Djavax.accessibility.assistive_technologies=org.GNOME.Accessibility.AtkWrapper`.
PlatynUI does not build on it: the planned Linux lane reaches this app through the
in-JVM agent instead (OpenSpec change `java-provider-linux`).

## Accessible names — the locator contract

JAB has **no AutomationId equivalent** and `Component#setName` is not exposed
out-of-process, so every interactive control carries an explicit, unique
`accessibleName`. These names are the locator anchors for all tests:

| Control | Accessible name |
|---|---|
| Frame | tracks the window title (default "PlatynUI Swing TestApp") |
| Content pane | `main-content` |
| Launcher window (diagnostic modes only) | `launcher-furniture`; with `--companion-window` shown as `companion-window` |
| Menu bar / File / Exit / Help / About | `main-menubar`, `menu-file`, `menu-file-exit`, `menu-help`, `menu-help-about` |
| Stage 1 panel / button / text field | `stage1-panel`, `stage1-button`, `stage1-textfield` |
| Status label (click observable) | `stage1-status-clicks-<n>` — starts at `clicks-0`; each click of `stage1-button` sets text and name suffix to `clicks-<n>` |
| Stage 2 panel | `stage2-panel` |
| Checkbox / radios | `stage2-checkbox`, `stage2-radio-a`, `stage2-radio-b` |
| Combo / slider / spinner / progress | `stage2-combo`, `stage2-slider`, `stage2-spinner`, `stage2-progress` |
| Table panel / scroll pane / table | `table-panel`, `table-scroll`, `main-table` |
| Table cells | content `r<row>c<col>` (100×6 grid, row 2 preselected, headers `col-<col>`) — **not** name-addressable through the bridge: the JDK aliases all JTable cells to the shared renderer, so cell names are volatile there; locate cells by row-major child position (`row*6 + col + 1` in XPath). The table deliberately does **not** fit its viewport — both scrollbars are present and most cells are off-view, which is what makes scrolled-out geometry testable. Through the in-JVM agent a cell's name is the text its renderer displays for that very cell, and stable; its model value is `native:TableCell.ModelValue`, and cells sit beneath row nodes. |
| Names panel / button / table | `names-panel`, `names-button`, `names-table` — the button also carries the component name `namesButton` (`setName`), the accessible description `A button with a developer name` and the visible label `Named`, so each source of a name is distinguishable |
| Names table cells | one row: `amount` holds the `Double` `1234.5` and displays `1,234.50` (fixed `#,##0.00` format, independent of the default locale); `active` holds the `Boolean` `true` and displays a check box without text |

## Growth rules

The app grows panel by panel (the table panel carries the JAB
interface-attribute work; tabs/tree may follow; dialogs/popups —
`--dialogs`/`--open-modal` are already reserved; dynamic content later). Two
rules keep selectors stable across growth:

1. **Existing accessible names never change.** New stages add names, they never
   rename or reuse existing ones.
2. New stages live in their own titled panel appended below the existing ones, so
   the tree position of existing controls stays put.
