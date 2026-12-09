# Spec Delta

## MODIFIED Requirements

### Requirement: Point-based hit-testing of Java windows

The JAB provider SHALL implement `element_at_point`: for a desktop point over a Java top-level window (resolved via `WindowFromPoint` → root window → `isJavaWindow`), it SHALL return the deepest accessible node at that point using the bridge's native hit-test (`getAccessibleContextAt`), as a `control:`/`item:` node with `@Technology = "JAB"`. Because the JDK's native hit-test answers null for every point until the target JVM has observed a mouse event (`EventQueueMonitor.currentMousePosition`), the provider SHALL fall back to a bounded geometric descent over calibrated child bounds when the bridge reports no context, and SHALL resolve a point over the window but outside every child (frame area) to the window node itself. For a point not over a Java window (or over the host process's own window) it SHALL report `UnsupportedOperation` so other providers handle the point. (Real-provider-only: requires a live JVM with the bridge enabled; runs in the Windows acceptance lane against the Swing fixture app with the in-JVM agent off.)

#### Scenario: Pick a control inside a Swing window
- **WHEN** `element_at_point` is evaluated at the bounds-center of the fixture's stage-1 button
- **THEN** exactly one node is returned, it is the stage-1 button (its designated `@Name`, role `Button`), and it carries `@Technology = "JAB"`

#### Scenario: Point outside any Java window is deferred
- **WHEN** `element_at_point` is evaluated at a point over a non-Java window
- **THEN** the JAB provider does not claim the hit (it reports the operation unsupported), so another provider resolves the point

### Requirement: Bounded hit-testing against unresponsive JVMs

JAB hit-testing SHALL run on the backend's pump thread under the per-call deadline (`providers.java.jab.call_timeout_ms`), following the same rules for waiting and failing as every other JAB call (`jab-provider`). A hit-test against an unresponsive JVM SHALL return within the deadline margin as a provider error; a hit-test while the bridge is held past its deadline SHALL fail at once. In either case it MUST NOT hang the runtime or other providers.

#### Scenario: Frozen JVM does not hang the picker
- **WHEN** the fixture app's event-dispatch thread is suspended and a point over its window is hit-tested
- **THEN** the call returns (with an error or no JAB hit) within the configured deadline margin, and a concurrent UIA hit-test elsewhere completes normally

#### Scenario: A held bridge fails a hit-test at once

- **GIVEN** the bridge held past its deadline by a call about another JVM's window
- **WHEN** a point over a served JVM's window is hit-tested
- **THEN** the call returns a provider error within a quarter of the deadline
- **NOTE:** Verifiable at unit level with a controllable pump. Live only when a stuck bridge call outlasts the deadline, which the wedged fixture shows or not.

## ADDED Requirements

### Requirement: A point over a non-AWT window costs no bridge call

For a point whose root window's class does not mark it as an AWT window, that is whose class name does not start with `SunAwt`, the JAB provider SHALL report `UnsupportedOperation` without a bridge call, so other providers handle the point.

#### Scenario: A point over a non-AWT window is deferred while the bridge is held

- **GIVEN** the bridge held by a call that has run past its deadline
- **WHEN** `element_at_point` is evaluated at a point whose root window's class does not start with `SunAwt`
- **THEN** the JAB provider reports the operation unsupported at once, without a bridge call
- **NOTE:** Verifiable at unit level; the gate needs no bridge answer.

### Requirement: A point over a held Java window yields a provider error

While a window that the Java provider claimed through its JAB backend is held (`jab-provider`, *A window stays held until the bridge answers for it*), a point over that window SHALL resolve to a provider error instead of the JAB node, and never to the UIA shell, regardless of provider order.

#### Scenario: A point over a held window yields a provider error, not the UIA shell

- **GIVEN** a window the bridge served, now held because the bridge is held past its deadline, with claims honored
- **WHEN** a point inside that window is hit-tested through the runtime
- **THEN** the result is a provider error, and the UIA provider does not resolve the shell
- **NOTE:** Verifiable at unit level in two halves: the JAB gate with a scripted probe, and the Java provider's router with its stub backend passing a backend's provider error on. UI Automation's abstention for claimed windows is covered by *Claimed Java window resolves to the JAB node*.
