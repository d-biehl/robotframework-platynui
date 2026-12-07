//! Linux platform mediator for `PlatynUI`.
//!
//! Detects the display session type (X11 or Wayland) and registers a
//! [`PlatformFactory`](platynui_core::platform::PlatformFactory) for each. A
//! runtime selects one — by an explicit `platform.backend` in its config, or by
//! auto-detecting the session — and the chosen factory builds a per-runtime
//! [`PlatformBundle`](platynui_core::platform::PlatformBundle) from the matching
//! sub-platform crate (`platform-linux-x11` / `platform-linux-wayland`), each of
//! which exposes a `create_*_bundle` function. This crate owns only the
//! selection; it no longer registers process-global devices.
//!
//! The Wayland sub-platform sits behind the default `wayland` feature. A build
//! without it (the `manylinux_2_28` wheels for glibc 2.28 systems) registers a
//! `wayland` factory that claims the same sessions but refuses them with an
//! X11-only error, so a runtime in a Wayland session fails and says why.

#[cfg(target_os = "linux")]
mod session;

#[cfg(target_os = "linux")]
pub use session::{SessionType, session_type};

#[cfg(target_os = "linux")]
mod mediator {
    use crate::session::{SessionType, session_type};
    use platynui_core::config::RuntimeConfig;
    use platynui_core::platform::{PlatformBundle, PlatformError, PlatformFactory};
    use platynui_core::register_platform_factory;

    /// X11 platform backend (id `"x11"`), fully per-runtime.
    struct X11Factory;

    impl PlatformFactory for X11Factory {
        fn id(&self) -> &'static str {
            "x11"
        }

        fn can_serve(&self, config: &RuntimeConfig) -> bool {
            match config.platform_backend() {
                Some(backend) => backend == self.id(),
                None => matches!(session_type(), Ok(SessionType::X11)),
            }
        }

        fn create(&self, config: &RuntimeConfig) -> Result<PlatformBundle, PlatformError> {
            platynui_platform_linux_x11::create_x11_bundle(config)
        }
    }

    static X11_FACTORY: X11Factory = X11Factory;
    register_platform_factory!(&X11_FACTORY);

    /// The id of the Wayland backend, with or without the `wayland` feature.
    const WAYLAND_ID: &str = "wayland";

    /// Whether a runtime with `config` goes to the Wayland backend: it is
    /// configured explicitly, or nothing is configured and the session is a
    /// Wayland session.
    fn wants_wayland(config: &RuntimeConfig) -> bool {
        match config.platform_backend() {
            Some(backend) => backend == WAYLAND_ID,
            None => matches!(session_type(), Ok(SessionType::Wayland)),
        }
    }

    /// Wayland platform backend (id `"wayland"`). Still process-global-backed in
    /// this phase (see the change's non-goals); the factory wraps that global
    /// session init.
    #[cfg(feature = "wayland")]
    struct WaylandFactory;

    #[cfg(feature = "wayland")]
    impl PlatformFactory for WaylandFactory {
        fn id(&self) -> &'static str {
            WAYLAND_ID
        }

        fn can_serve(&self, config: &RuntimeConfig) -> bool {
            wants_wayland(config)
        }

        fn create(&self, config: &RuntimeConfig) -> Result<PlatformBundle, PlatformError> {
            // Checked first, so its warnings appear even when the build fails.
            if let Some(settings) = config.platform(self.id()) {
                for key in settings.unknown_keys(WAYLAND_KNOWN_KEYS) {
                    tracing::warn!(component = WAYLAND_COMPONENT, key = %key, "unknown setting; it is ignored");
                }
            }
            platynui_platform_linux_wayland::create_wayland_bundle(config)
        }
    }

    /// The Wayland backend's settings as diagnostics name them.
    #[cfg(feature = "wayland")]
    const WAYLAND_COMPONENT: &str = "platform.wayland";

    /// The settings the Wayland backend reads: none.
    #[cfg(feature = "wayland")]
    const WAYLAND_KNOWN_KEYS: &[&str] = &[];

    #[cfg(feature = "wayland")]
    static WAYLAND_FACTORY: WaylandFactory = WaylandFactory;
    #[cfg(feature = "wayland")]
    register_platform_factory!(&WAYLAND_FACTORY);

    /// The `wayland` backend of a build without the `wayland` feature. It
    /// claims the sessions the real backend would claim and refuses them, so a
    /// runtime in a Wayland session fails with the reason instead of running
    /// without input devices. A configured `x11` backend is not affected.
    #[cfg(not(feature = "wayland"))]
    struct WaylandUnavailableFactory;

    #[cfg(not(feature = "wayland"))]
    impl PlatformFactory for WaylandUnavailableFactory {
        fn id(&self) -> &'static str {
            WAYLAND_ID
        }

        fn can_serve(&self, config: &RuntimeConfig) -> bool {
            wants_wayland(config)
        }

        fn create(&self, _config: &RuntimeConfig) -> Result<PlatformBundle, PlatformError> {
            Err(PlatformError::UnsupportedPlatform {
                platform: "Wayland session",
                details: Some(WAYLAND_UNAVAILABLE.into()),
            })
        }
    }

    /// Why a build without the `wayland` feature refuses a Wayland session, and
    /// what to do instead.
    #[cfg(not(feature = "wayland"))]
    const WAYLAND_UNAVAILABLE: &str = "this build of PlatynUI supports X11 sessions only, because it was built \
        without Wayland support, as the manylinux_2_28 wheels for glibc 2.28 systems are; log in to an X11 \
        session, such as \"GNOME on Xorg\", or set the platform backend to \"x11\" to reach X11 applications \
        under XWayland";

    #[cfg(not(feature = "wayland"))]
    static WAYLAND_FACTORY: WaylandUnavailableFactory = WaylandUnavailableFactory;
    #[cfg(not(feature = "wayland"))]
    register_platform_factory!(&WAYLAND_FACTORY);

    /// Each factory checks its settings before it builds anything. A build
    /// that succeeds would reach the host's display server, so these tests
    /// run in a child process whose environment names no session, where every
    /// build fails after the check.
    #[cfg(test)]
    mod tests {
        use super::*;
        use platynui_core::config::ConfigMap;
        use std::process::Command;
        use std::sync::{Arc, Mutex};

        /// Set in the child process that runs a test without a display session.
        const WITHOUT_SESSION: &str = "PLATYNUI_TEST_WITHOUT_SESSION";

        /// Runs the test `name` of this module again in a child process
        /// without `DISPLAY`, `WAYLAND_DISPLAY`, `WAYLAND_SOCKET` and
        /// `XDG_RUNTIME_DIR`, and asserts that it passed there. Returns `true`
        /// in the parent, which has nothing more to do, and `false` in the
        /// child, which runs the test body.
        fn rerun_without_session(name: &str) -> bool {
            rerun_in_child(name, None)
        }

        /// Like [`rerun_without_session`], but the child's `XDG_SESSION_TYPE`
        /// names `session_type`, so session detection reports that session
        /// although no display server is reachable.
        #[cfg(not(feature = "wayland"))]
        fn rerun_in_session(name: &str, session_type: &str) -> bool {
            rerun_in_child(name, Some(session_type))
        }

        fn rerun_in_child(name: &str, session_type: Option<&str>) -> bool {
            if std::env::var_os(WITHOUT_SESSION).is_some() {
                return false;
            }
            let module = module_path!().split_once("::").map_or(module_path!(), |(_, path)| path);
            let mut command = Command::new(std::env::current_exe().expect("test binary"));
            command
                .args([&format!("{module}::{name}"), "--exact", "--nocapture", "--test-threads=1"])
                .env(WITHOUT_SESSION, "1")
                .env_remove("DISPLAY")
                .env_remove("WAYLAND_DISPLAY")
                .env_remove("WAYLAND_SOCKET")
                .env_remove("XDG_RUNTIME_DIR");
            match session_type {
                Some(session_type) => command.env("XDG_SESSION_TYPE", session_type),
                None => command.env_remove("XDG_SESSION_TYPE"),
            };
            let output = command.output().expect("run the test binary");
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{stdout}{stderr}");
            assert!(stdout.contains("1 passed"), "the child ran the test: {stdout}{stderr}");
            true
        }

        /// Runs `f` and returns its result and the warnings it logged on this thread.
        fn warnings<R>(f: impl FnOnce() -> R) -> (R, Vec<String>) {
            #[derive(Clone)]
            struct Captured(Arc<Mutex<Vec<u8>>>);
            impl std::io::Write for Captured {
                fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                    self.0.lock().expect("log buffer").extend_from_slice(buf);
                    Ok(buf.len())
                }
                fn flush(&mut self) -> std::io::Result<()> {
                    Ok(())
                }
            }

            let buffer = Arc::new(Mutex::new(Vec::new()));
            let writer = Captured(Arc::clone(&buffer));
            let subscriber = tracing_subscriber::fmt()
                .with_max_level(tracing::Level::WARN)
                .with_ansi(false)
                .without_time()
                .with_writer(move || writer.clone())
                .finish();
            let result = tracing::subscriber::with_default(subscriber, f);
            let log = String::from_utf8(buffer.lock().expect("log buffer").clone()).expect("utf-8 log");
            (result, log.lines().filter(|line| line.trim_start().starts_with("WARN")).map(str::to_owned).collect())
        }

        fn platform(id: &str, settings: ConfigMap) -> RuntimeConfig {
            RuntimeConfig::new(ConfigMap::new().with("backend", id).with(id, settings), ConfigMap::new())
        }

        #[test]
        fn x11_warns_for_a_mistyped_display_although_the_build_then_fails() {
            if rerun_without_session("x11_warns_for_a_mistyped_display_although_the_build_then_fails") {
                return;
            }
            let config = platform("x11", ConfigMap::new().with("display", 1_i64));

            let (result, warnings) = warnings(|| X11_FACTORY.create(&config));

            assert!(result.is_err(), "no X server is reachable without DISPLAY");
            assert_eq!(warnings.len(), 1, "{warnings:?}");
            for expected in ["component=\"platform.x11\"", "key=display", "expected=\"string\"", "found=\"integer\""] {
                assert!(warnings[0].contains(expected), "missing {expected}: {warnings:?}");
            }
        }

        #[test]
        fn x11_warns_once_for_an_unknown_setting() {
            if rerun_without_session("x11_warns_once_for_an_unknown_setting") {
                return;
            }
            let config = platform("x11", ConfigMap::new().with("bogus", 1_i64));

            let (result, warnings) = warnings(|| X11_FACTORY.create(&config));

            assert!(result.is_err(), "no X server is reachable without DISPLAY");
            assert_eq!(warnings.len(), 1, "{warnings:?}");
            assert!(warnings[0].contains("component=\"platform.x11\"") && warnings[0].contains("key=bogus"));
        }

        #[cfg(feature = "wayland")]
        #[test]
        fn wayland_warns_once_for_an_unknown_setting() {
            if rerun_without_session("wayland_warns_once_for_an_unknown_setting") {
                return;
            }
            let config = platform("wayland", ConfigMap::new().with("bogus", 1_i64));

            let (result, warnings) = warnings(|| WAYLAND_FACTORY.create(&config));

            assert!(result.is_err(), "no compositor is reachable without WAYLAND_DISPLAY and XDG_RUNTIME_DIR");
            assert_eq!(warnings.len(), 1, "{warnings:?}");
            assert!(warnings[0].contains("component=\"platform.wayland\"") && warnings[0].contains("key=bogus"));
        }

        /// Asserts that `result` is the refusal of a build without the
        /// `wayland` feature: unsupported, naming the X11-only build and the
        /// remedy.
        #[cfg(not(feature = "wayland"))]
        fn assert_refused_as_x11_only(result: Result<PlatformBundle, PlatformError>) {
            let Err(error) = result else { panic!("a build without Wayland support refuses a Wayland session") };
            assert!(matches!(error, PlatformError::UnsupportedPlatform { .. }), "{error:?}");
            let message = error.to_string();
            assert!(message.contains("supports X11 sessions only"), "{message}");
            assert!(message.contains("log in to an X11 session"), "{message}");
        }

        #[cfg(not(feature = "wayland"))]
        #[test]
        fn without_wayland_a_detected_wayland_session_is_refused() {
            if rerun_in_session("without_wayland_a_detected_wayland_session_is_refused", "wayland") {
                return;
            }
            let config = RuntimeConfig::default();

            assert!(WAYLAND_FACTORY.can_serve(&config), "the Wayland session goes to the wayland backend");
            assert!(!X11_FACTORY.can_serve(&config), "the X11 backend does not claim a Wayland session");
            assert_refused_as_x11_only(WAYLAND_FACTORY.create(&config));
        }

        #[cfg(not(feature = "wayland"))]
        #[test]
        fn without_wayland_a_configured_wayland_backend_is_refused() {
            let config = platform("wayland", ConfigMap::new());

            assert!(WAYLAND_FACTORY.can_serve(&config));
            assert_refused_as_x11_only(WAYLAND_FACTORY.create(&config));
        }

        #[cfg(not(feature = "wayland"))]
        #[test]
        fn without_wayland_a_configured_x11_backend_serves_a_wayland_session() {
            if rerun_in_session("without_wayland_a_configured_x11_backend_serves_a_wayland_session", "wayland") {
                return;
            }
            let config = platform("x11", ConfigMap::new());

            assert!(X11_FACTORY.can_serve(&config), "an explicit x11 backend is served, as under XWayland");
            assert!(!WAYLAND_FACTORY.can_serve(&config));
        }
    }
}

// Non-Linux targets keep a tiny marker to allow cross-platform builds.
#[cfg(not(target_os = "linux"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LinuxPlatformStub;
