# Developer & Design Docs

Internal architecture, design, and planning documentation for PlatynUI contributors.
User-facing documentation lives in [`../docs/`](../docs/).

**Architecture & conventions**
- [architecture.md](architecture.md) — overall system design, including the platform support matrix (§10)
- [error-handling.md](error-handling.md) — error type conventions
- [logging.md](logging.md) — logging concept: levels, log-or-return, once per episode, Python loggers, the level knob

**Platform internals**
- [platform-linux.md](platform-linux.md), [platform-linux-wayland.md](platform-linux-wayland.md), [platform-windows.md](platform-windows.md)
- [java-toolkits.md](java-toolkits.md) — Java UI toolkits (Swing/AWT, SWT, JavaFX): detection, coverage per platform, the in-JVM agent

**Input & components**
- [keyboard-input.md](keyboard-input.md), [pointer-input.md](pointer-input.md)
- [cli.md](cli.md), [inspector.md](inspector.md), [python-bindings.md](python-bindings.md), [egui-accessibility-guide.md](egui-accessibility-guide.md)

**Testing**
- [testing-strategy.md](testing-strategy.md)

**Planning & design notes** (to be migrated to OpenSpec)
- [planning.md](planning.md), [python-library-design.md](python-library-design.md), [python-migration-status.md](python-migration-status.md), [plan-waylandCompositor.md](plan-waylandCompositor.md)
- [inspector-improvements.md](inspector-improvements.md), [drm-backend-improvements.md](drm-backend-improvements.md), [eis-libei.md](eis-libei.md)
- [provider-plugins.md](provider-plugins.md) — constraints and option space for distributable providers (notes, not a decision)

> Note: `python-library-design.md`, `python-migration-status.md`,
> `plan-waylandCompositor.md`, and `eis-libei.md` are still German; they will be
> translated to English when they migrate to OpenSpec.
