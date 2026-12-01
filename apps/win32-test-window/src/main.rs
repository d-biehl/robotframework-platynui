//! A plain Win32 window for process-level tests and native menus.
//!
//! By default it shows one top-level window of the predefined `STATIC` class,
//! far off screen and without taking the focus, and pumps its messages, so that
//! UI Automation lists the window and its requests are answered. Its bitness
//! follows the build target: the Windows acceptance lane builds it for
//! `i686-pc-windows-msvc` as the 32-bit process of the architecture scenario.
//!
//! With `--menu` it shows an ordinary window on screen instead, with a native
//! menu bar: the menu `menu-file` with the entries `menu-file-new`,
//! `menu-file-open` and `menu-file-save`. Choosing an entry sets the label
//! below the menu bar to `last-action-<entry>` (initially `last-action-none`).
//! Windows shows an open native menu in a popup window of its own.
//!
//! It is a helper, not a fixture of the blueprint.
//!
//! ```text
//! platynui-win32-test-window [--title <text>] [--auto-close <seconds>] [--menu]
//! ```
//!
//! It exits by itself after `--auto-close` seconds (default 60), so that a
//! failed teardown leaves no process behind, and once its window is closed.

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("platynui-win32-test-window runs only on Windows");
    std::process::ExitCode::from(1)
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    match options::Options::parse(std::env::args().skip(1)) {
        Ok(options) => window::run(&options),
        Err(message) => {
            eprintln!("{message}\n{}", options::USAGE);
            std::process::ExitCode::from(2)
        }
    }
}

#[cfg(windows)]
mod options {
    use std::time::Duration;

    pub(crate) const USAGE: &str =
        "usage: platynui-win32-test-window [--title <text>] [--auto-close <seconds>] [--menu]";

    /// What the command line asks for.
    #[derive(Debug, PartialEq, Eq)]
    pub(crate) struct Options {
        pub(crate) title: String,
        pub(crate) auto_close: Duration,
        /// Show an ordinary window with a native menu bar instead of the off-screen one.
        pub(crate) menu: bool,
    }

    impl Options {
        pub(crate) fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
            let mut options = Self {
                title: "PlatynUI Win32 Test Window".to_owned(),
                auto_close: Duration::from_secs(60),
                menu: false,
            };
            while let Some(arg) = args.next() {
                match arg.as_str() {
                    "--title" => options.title = args.next().ok_or("--title needs a text")?,
                    "--auto-close" => {
                        let seconds = args.next().ok_or("--auto-close needs a number of seconds")?;
                        let seconds = seconds
                            .parse()
                            .map_err(|_| format!("--auto-close needs a number of seconds, not {seconds}"))?;
                        options.auto_close = Duration::from_secs(seconds);
                    }
                    "--menu" => options.menu = true,
                    other => return Err(format!("unknown argument {other}")),
                }
            }
            Ok(options)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::Options;
        use std::time::Duration;

        fn parse(args: &[&str]) -> Result<Options, String> {
            Options::parse(args.iter().map(|arg| (*arg).to_owned()))
        }

        #[test]
        fn the_title_and_the_lifetime_come_from_the_command_line() {
            let options = parse(&["--title", "Win32 Test Window", "--auto-close", "5"]).expect("valid");
            assert_eq!(options.title, "Win32 Test Window");
            assert_eq!(options.auto_close, Duration::from_secs(5));
        }

        #[test]
        fn without_arguments_the_window_closes_itself_after_a_minute() {
            assert_eq!(parse(&[]).expect("valid").auto_close, Duration::from_secs(60));
        }

        #[test]
        fn the_menu_window_is_asked_for_explicitly() {
            assert!(!parse(&[]).expect("valid").menu);
            assert!(parse(&["--menu"]).expect("valid").menu);
        }

        #[test]
        fn a_missing_or_malformed_value_is_refused() {
            assert!(parse(&["--title"]).is_err());
            assert!(parse(&["--auto-close", "soon"]).is_err());
            assert!(parse(&["--size", "3"]).is_err());
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "the window is created and pumped through Win32 calls")]
mod window {
    use super::options::Options;
    use std::process::ExitCode;
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateMenu, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetDlgItem, HMENU,
        IsWindow, MF_POPUP, MF_STRING, MSG, PM_REMOVE, PeekMessageW, RegisterClassW, SW_SHOW, SW_SHOWNOACTIVATE,
        SetMenu, SetWindowTextW, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WM_COMMAND, WNDCLASSW, WS_CHILD,
        WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };
    use windows::core::{HSTRING, PCWSTR, w};

    /// The entries of the menu `menu-file`, with their command ids.
    const ENTRIES: [(u16, &str); 3] = [(1, "menu-file-new"), (2, "menu-file-open"), (3, "menu-file-save")];
    /// The control id of the label that reports the chosen entry.
    const LABEL_ID: i32 = 100;

    /// Shows the window and answers its messages until the lifetime is over
    /// or the window has been closed.
    pub(crate) fn run(options: &Options) -> ExitCode {
        let created =
            if options.menu { create_menu_window(&options.title) } else { create_plain_window(&options.title) };
        let window = match created {
            Ok(window) => window,
            Err(error) => {
                eprintln!("cannot create the window: {error}");
                return ExitCode::FAILURE;
            }
        };

        let deadline = Instant::now() + options.auto_close;
        let mut message = MSG::default();
        // SAFETY: `window` is a handle this thread created; IsWindow only asks
        // whether it still names a window.
        while Instant::now() < deadline && unsafe { IsWindow(Some(window)) }.as_bool() {
            // SAFETY: pumping this thread's messages, so that UI Automation's
            // requests to the window are answered.
            while unsafe { PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                // SAFETY: `message` was just filled by PeekMessageW.
                unsafe {
                    let _ = TranslateMessage(&raw const message);
                    DispatchMessageW(&raw const message);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        ExitCode::SUCCESS
    }

    /// A top-level window of the predefined STATIC class, far off screen:
    /// visible to UI Automation, invisible to whoever works at the desktop.
    fn create_plain_window(title: &str) -> windows::core::Result<HWND> {
        let title = HSTRING::from(title);
        // SAFETY: creating a top-level window of a predefined class; `title`
        // is a null-terminated wide string that outlives the call.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                PCWSTR(title.as_ptr()),
                WS_OVERLAPPEDWINDOW,
                -20_000,
                -20_000,
                400,
                200,
                None,
                None,
                None,
                None,
            )
        }?;
        // SAFETY: showing the window created above, without activating it.
        let _ = unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
        Ok(window)
    }

    /// An ordinary window on screen with the native menu bar and the label.
    fn create_menu_window(title: &str) -> windows::core::Result<HWND> {
        let class = w!("PlatynUIWin32MenuWindow");
        // SAFETY: the module handle of this executable; registering a class
        // whose window procedure is `menu_window_proc`.
        let instance = unsafe { GetModuleHandleW(None) }?;
        let class_info = WNDCLASSW {
            lpfnWndProc: Some(menu_window_proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        // SAFETY: `class_info` names a valid window procedure and a static class name.
        if unsafe { RegisterClassW(&raw const class_info) } == 0 {
            return Err(windows::core::Error::from_thread());
        }
        let title = HSTRING::from(title);
        // SAFETY: creating a top-level window of the class registered above;
        // `title` is a null-terminated wide string that outlives the call.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class,
                PCWSTR(title.as_ptr()),
                WS_OVERLAPPEDWINDOW,
                200,
                200,
                480,
                240,
                None,
                None,
                Some(instance.into()),
                None,
            )
        }?;
        // SAFETY: building a menu bar with one popup menu and attaching it to
        // `window`; the window owns and destroys the menus.
        unsafe {
            let entries = CreatePopupMenu()?;
            for (id, name) in ENTRIES {
                AppendMenuW(entries, MF_STRING, usize::from(id), PCWSTR(HSTRING::from(name).as_ptr()))?;
            }
            let bar = CreateMenu()?;
            AppendMenuW(bar, MF_POPUP, entries.0 as usize, w!("menu-file"))?;
            SetMenu(window, Some(bar))?;
        }
        // SAFETY: a STATIC child of `window` with the label's control id.
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("last-action-none"),
                WS_CHILD | WS_VISIBLE,
                12,
                12,
                400,
                24,
                Some(window),
                Some(HMENU(LABEL_ID as isize as *mut core::ffi::c_void)),
                Some(instance.into()),
                None,
            )
        }?;
        // SAFETY: showing the window created above.
        let _ = unsafe { ShowWindow(window, SW_SHOW) };
        Ok(window)
    }

    /// Reports a chosen menu entry in the label; everything else goes to the
    /// default window procedure.
    unsafe extern "system" fn menu_window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if message == WM_COMMAND {
            let id = u16::try_from(wparam.0 & 0xFFFF).unwrap_or_default();
            if let Some((_, name)) = ENTRIES.iter().find(|(entry, _)| *entry == id) {
                // SAFETY: looking up the label child of the window this procedure serves.
                if let Ok(label) = unsafe { GetDlgItem(Some(window), LABEL_ID) } {
                    let text = HSTRING::from(format!("last-action-{name}"));
                    // SAFETY: `text` is a null-terminated wide string that outlives the call.
                    let _ = unsafe { SetWindowTextW(label, PCWSTR(text.as_ptr())) };
                }
                return LRESULT(0);
            }
        }
        // SAFETY: forwarding the message to the default window procedure.
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }
}
