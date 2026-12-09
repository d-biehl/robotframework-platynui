# diagnostic-logging Specification

## Purpose

What PlatynUI's diagnostics promise to the people who read them: Robot Framework users in their log and console, users of the command-line tools on stderr, and Python users through `logging`. Each level has one meaning. Warnings and errors state their consequence and do not repeat per operation. Failures are reported once. Runtime decisions say what was decided. Keyword actions can be traced. Elements are described one way. Keywords do not repeat the text they type. The level setting means the same everywhere. The listed configuration mistakes do not go unnoticed. XPath evaluation's own records stay out of release builds.

## Requirements

### Requirement: Each level has one meaning

PlatynUI SHALL place every diagnostic record it adds or changes, in its native core and in its Python code, by one meaning per level, as defined here and in the next three requirements; *A record that names a key or carries a keyboard device's error text is trace-level* takes precedence. Info means a lifecycle transition of a long-lived native resource, such as a runtime being created or shut down, or the Java agent being injected into a JVM, recorded once per transition and never per operation.

#### Scenario: Info records mark lifecycle, not operations

- **GIVEN** `native_log_level=info` and a Robot Framework run at the default log level
- **WHEN** a runtime is created and then ten pointer keywords run against the mock provider
- **THEN** the log SHALL contain the runtime's initialization record at INFO
- **AND** the ten keywords SHALL add no native info record

### Requirement: An error record means a swallowed failure that leaves results or state wrong

The error level SHALL mean that something PlatynUI had to do failed unexpectedly, and the failure was swallowed, so its results or the system's state are wrong and nothing else reports it (a provider's elements missing from every query, keys left held).

#### Scenario: A provider whose elements go missing is an error

- **GIVEN** a UI tree provider whose listing of top-level elements fails with `bus went away`
- **WHEN** the desktop's children are enumerated, which swallows that failure
- **THEN** an error record SHALL name the provider and `bus went away`, and say that the provider's elements are missing from query results
- **NOTE** Unit test `a_provider_that_keeps_failing_is_reported_once_per_episode` in `crates/runtime/src/runtime/mod.rs`.

### Requirement: A warning record means PlatynUI works with less than it was asked for

The warning level SHALL mean that PlatynUI knowingly works with less than it was asked for, because of the environment, the configuration or the target application, and says what the user loses (an application that stops answering, a pointer target outside the desktop, a setting it cannot use, a missing backend or capability).

#### Scenario: A setting that cannot be used is a warning, a block for another platform is not

- **GIVEN** a configuration that selects the mock platform
- **WHEN** the mock platform's block holds the setting `bogus`, which the mock platform does not know
- **THEN** exactly one warning SHALL name `platform.mock` and `bogus`, and say that the setting is ignored
- **AND** a block for the `windows` platform, which no backend of this runtime serves, SHALL add no warning, and a debug record SHALL name `platform.windows`
- **NOTE** Unit tests `an_unknown_setting_warns_once_and_the_build_proceeds` in `crates/platform-mock/src/factory.rs` and `a_block_of_a_platform_that_is_not_built_is_recorded_at_debug_only` in `crates/runtime/src/runtime/mod.rs`.

### Requirement: A debug record describes one operation, a trace record one item

The debug level SHALL mean what a single operation did or decided: its inputs and outcome (a keyword action line, a keyboard sequence's mode and length, a pointer click), a fallback that is normal in some sessions (such as an automatic activation that fails), a call slower than its call class's threshold, or a returned failure with its context. The trace level SHALL mean a record per element, tick, key or character, or message.

#### Scenario: A typed string is recorded at debug, its keys at trace

- **GIVEN** a Robot Framework run at `--loglevel TRACE` against the mock provider
- **WHEN** `Keyboard Type` types a string
- **THEN** with `native_log_level=debug`, no record in the keyword's log SHALL record the press or release of a single key
- **AND** with `native_log_level=trace`, the mock keyboard SHALL add one press record per key, naming the keys of the string
- **NOTE** Pytests `test_typing_logs_the_length_and_never_the_text` and `test_key_records_moved_to_trace` in `tests/PlatynUI/test_keyword_logging_rf.py`.

### Requirement: PlatynUI's Python code logs no diagnostic at info

PlatynUI's Python code SHALL NOT log a diagnostic at info, because Robot Framework shows info at its default log level; it records its lifecycle transitions at debug. A keyword's own output, such as an embedded screenshot, is not a diagnostic and keeps Robot Framework's INFO level.

#### Scenario: A diagnostic of the Python code is recorded at debug

- **GIVEN** a mouse proxy of the `PlatynUI` library for an element whose activation target carries the hint `ribbon expand chevron`
- **WHEN** the proxy clicks
- **THEN** exactly one record of the logger `platynui.core.adapter_devices` SHALL name the hint and the click
- **AND** it SHALL be at debug level
- **NOTE** Pytest `test_adapter_logs_activation_hint_on_debug` in `tests/PlatynUI/test_devices.py`. No test yet covers a lifecycle record of the Python code, or a keyword's own output at INFO.

### Requirement: Errors and warnings reach the user by default, other native records only when switched on

Errors and warnings SHALL reach the user by default: in the Robot Framework console and *Test Execution Errors*, and on the standard error of the command-line tools. Native info, debug and trace records SHALL appear only when the user switches their level on.

#### Scenario: Info records are off by default

- **GIVEN** a Robot Framework run at the default log level, without `native_log_level` and without `RUST_LOG` or `PLATYNUI_LOG_LEVEL`
- **WHEN** a runtime is created and keywords run against the mock provider
- **THEN** the log SHALL contain no native info record

### Requirement: Warnings and errors state their consequence and are reported once per episode

A condition that can recur on every operation (query, poll, node read or call) SHALL be reported at warning or error level once when it begins for a subject (a provider, an application, a process), and at debug level while it persists. It SHALL be reported at warning or error level again only after the subject has recovered, as the component that owns the report defines recovery, and failed anew. The end of an episode SHALL be recorded once, at debug level. The report SHALL name the subject.

#### Scenario: A provider that keeps failing is reported once, by name

- **GIVEN** a UI tree provider whose listing of top-level elements fails on every desktop enumeration
- **WHEN** a `Wait Until Exists` polls the tree for ten seconds
- **THEN** the log SHALL contain exactly one error naming that provider and saying that its elements are missing from query results
- **AND** once the provider lists its elements again and later fails anew, one further error SHALL be logged

#### Scenario: An application that stops answering is named once

- **GIVEN** an application whose accessibility calls time out, while some of its other calls still answer
- **WHEN** many of its element properties are read
- **THEN** the log SHALL contain one warning naming the application (its name, and its pid where known), its bus name, the call and the timeout, and debug records for the further timeouts
- **AND** after the application quits and a new instance of it times out, one further warning SHALL be logged
- **NOTE** The latch is verified with a unit test; the real AT-SPI provider in the X11 lane.

### Requirement: A warning or error states its consequence and is absent from a healthy session

A diagnostic at warning or error level that PlatynUI adds or changes SHALL state its consequence. It SHALL NOT be produced in a healthy session.

#### Scenario: A healthy run reports no PlatynUI warning

- **GIVEN** the mock lane, the X11 lane and the compositor lane on a healthy session
- **WHEN** they run
- **THEN** none of their execution errors SHALL come from PlatynUI
- **NOTE** X11 and compositor lanes: real sessions only, checked with `robotcode results log --level WARN --execution-messages` after each lane.

### Requirement: A failure returned to the caller is not reported again

When PlatynUI returns a failure (an error value in Rust, an exception in Python, a failed Robot Framework keyword), no record it adds or changes SHALL also log that failure at warning or error level; PlatynUI MAY record it at debug level with context.

Only the layer that swallows a failure, or decides what happens because of it, SHALL report it at warning or error level: a failure swallowed while enumerating the tree is reported by the enumeration, not again by the call that failed inside it.

#### Scenario: A returned connection failure appears once

- **GIVEN** an accessibility bus that does not answer the provider's connection attempt
- **WHEN** `Get Element At Point`, which returns the provider's failure to its caller, fails with the connection timeout
- **THEN** the caller SHALL see the timeout
- **AND** the log SHALL contain no PlatynUI warning or error for it
- **NOTE** Real AT-SPI provider only. A query that enumerates the desktop meanwhile reports the provider once, through the enumeration's error (*Warnings and errors state their consequence and are reported once per episode*).

#### Scenario: A failed keyboard sequence appears once

- **GIVEN** a keyboard sequence that fails, after which all pressed keys are released
- **WHEN** the keyword returns its error
- **THEN** the log SHALL contain no warning or error for that failure

### Requirement: Decisions name what was decided

When PlatynUI chooses the platform backend, the active UI tree providers or the Wayland input backend, it SHALL record which it chose and why, and at debug level the alternatives it rejected. A decision record that PlatynUI adds or changes SHALL do the same.

#### Scenario: Runtime initialization names backend and providers

- **GIVEN** native diagnostics at info level
- **WHEN** a runtime is created
- **THEN** exactly one info record SHALL name:
  - the chosen platform backend, or that none was chosen;
  - whether the backend was forced by configuration;
  - the active provider ids;
  - the desktop bounds;
  - the monitor count

### Requirement: A decision without a usable alternative is warned about

When PlatynUI makes a decision of *Decisions name what was decided* and no alternative is usable, it SHALL warn, naming the candidates it tried and what stops working as a result. In a test build of the Python extension that is used without its mock backend, the test-build warning (*A test build used without its mock backend says so once*) is the one report: the missing platform backend and the missing providers are then recorded at debug level.

#### Scenario: No platform backend can serve the session

- **GIVEN** a build that links the real platform backends, in an environment in which none of them can serve the session
- **WHEN** a runtime is created
- **THEN** a warning SHALL name the backends that were tried
- **AND** it SHALL state that pointer, keyboard, screenshot, highlight and window control are unavailable

#### Scenario: No UI tree provider is active

- **GIVEN** a build that links the real providers, and a runtime created without any active one
- **WHEN** it is created
- **THEN** a warning SHALL say that queries find only the desktop node

#### Scenario: No input backend is available on Wayland

- **GIVEN** a Wayland session in which every input backend fails to initialize
- **WHEN** the platform initializes its input
- **THEN** one warning SHALL name, for each backend tried, why it failed
- **NOTE** Real Wayland session only.

#### Scenario: A test build used for real work says so

- **GIVEN** a build of the Python extension made for tests, which links only the mock providers
- **WHEN** a runtime is created without selecting the mock backend
- **THEN** a warning SHALL say that the build links no real platform or providers, and how to get a real build

### Requirement: Fallbacks that change an action's effect are reported

PlatynUI SHALL record the following fallbacks, in which an action proceeds differently from what was asked, and every fallback record it adds or changes, as stated:

- A pointer target on no monitor, moved to the nearest point on one, SHALL be reported as a warning.
- Keys that could not be released after a keyboard error SHALL be reported as an error.
- A window that did not become the foreground window after activation SHALL be recorded at debug level.

#### Scenario: A clamped pointer target is reported

- **GIVEN** a pointer target on no monitor
- **WHEN** the pointer moves there
- **THEN** a warning SHALL give the requested and the actual coordinates

#### Scenario: Keys that stay pressed are reported

- **GIVEN** a keyboard sequence that fails, and a release of the pressed keys that fails as well
- **WHEN** the keyword returns its error
- **THEN** an error record SHALL say how many keys may remain held down

### Requirement: A failed automatic activation is recorded at debug and the action proceeds

A failed automatic activation before an action SHALL be recorded at debug level, with the element and the reason, and the action SHALL proceed.

#### Scenario: A failed automatic activation is traceable

- **GIVEN** `auto_activate` enabled, and an element whose window cannot be brought to the front
- **WHEN** a pointer or keyboard keyword acts on it
- **THEN** the keyword SHALL proceed
- **AND** the Robot Framework log at debug level SHALL name the element and the activation error

### Requirement: Keyword actions are described at debug level

Every action keyword of the Robot Framework library SHALL, on success, log one debug-level line describing what it did:

- the element it acted on, as it was before the action;
- the point or strategy it used and where that point came from: activation point, center of the bounds, an offset, absolute coordinates, or the current pointer position;
- the button, the number of clicks, or the scroll direction and ticks.

A pointer keyword without an element names the point and its source instead.

#### Scenario: A click can be traced

- **GIVEN** a Robot Framework run at `--loglevel DEBUG` against the mock provider
- **WHEN** `Pointer Click` clicks the mock's OK button
- **THEN** the keyword's log SHALL contain one debug line with `Button "OK"`, the click coordinates, their source and the mouse button

### Requirement: Keyword lines stay out of a log at the default level

Keyword lines SHALL NOT appear in a log kept at the default info level. When the debug level is off, a keyword SHALL NOT query the element for its line.

#### Scenario: The default log stays as it is

- **GIVEN** a Robot Framework run at the default log level
- **WHEN** action keywords run
- **THEN** the log SHALL contain no keyword action lines

### Requirement: A keyboard keyword's line gives the length of its input, not the text

For the input it was given, a keyboard keyword's line SHALL give only the length of the sequence, or for a `Secret` only that it is secret. A keyboard keyword that acts without an element names the focused element instead. Text a keyword types SHALL NOT appear in keyword lines.

#### Scenario: Typing is traced without its text

- **GIVEN** a Robot Framework run at `--loglevel DEBUG`
- **WHEN** `Keyboard Type` types a string
- **THEN** the keyword's debug line SHALL give the length of the string as written
- **AND** it SHALL NOT contain the string

### Requirement: Elements are described in one form

Keyword lines, error messages that PlatynUI adds or changes, and the element description available from Python SHALL describe a UI element in one form:

- the role;
- the name in double quotes, cut to at most 60 of its characters and then escaped, so that the description is always one line;
- `#` followed by the element's id, when it has one.

#### Scenario: The description of a mock button

- **WHEN** the description of the mock's OK button is asked for from Python
- **THEN** it SHALL read `Button "OK"`

#### Scenario: A name with a line break

- **GIVEN** an element whose name contains a line break
- **WHEN** it is described
- **THEN** the description SHALL be one line, with the line break escaped

#### Scenario: An element with an id

- **GIVEN** an element with role `Button`, name `OK` and id `ok`
- **WHEN** it is described
- **THEN** the description SHALL read `Button "OK" #ok`

### Requirement: Native diagnostics describe an element in the same form

Native diagnostics that PlatynUI adds or changes SHALL use the form of *Elements are described in one form* for an element field.

#### Scenario: A native warning names its window in the element form

- **GIVEN** an AT-SPI top-level window described as `Frame "Sidecar App"`, which the window manager cannot find
- **WHEN** its bounds are read
- **THEN** the one warning SHALL name the window as `Frame "Sidecar App"`, together with its bus name and object path
- **NOTE** Unit test `a_top_level_the_window_manager_cannot_find_keeps_the_toolkit_geometry_and_says_so` in `crates/provider-atspi/src/extents.rs`, with the window's description given by a stub; the provider's nodes build it with the description function that `crates/core/src/ui/describe.rs` tests.

### Requirement: Displaying an element does not query the application

Displaying an element — its Python representation, or a Robot Framework assignment that shows it — SHALL NOT query the application. The full description SHALL be produced only when it is asked for or logged.

#### Scenario: An element is shown by its runtime id

- **GIVEN** the mock's OK button, found from Python
- **WHEN** its `repr()` and `str()` are taken
- **THEN** both SHALL read `UiNode(runtime_id='mock://button/ok')`, without its role or name
- **NOTE** Pytest `test_repr_and_str_show_the_runtime_id` in `packages/native/tests/test_node_describe.py`. That a keyword builds the description only when its line is logged is checked by `test_the_element_is_not_described_at_info` in `tests/PlatynUI/test_keyword_logging.py`.

### Requirement: Error messages name no internal types and say which lookup failed

Error messages that PlatynUI adds or changes, those of element lookup and those for a missing platform backend SHALL NOT name internal types. When an element cannot be found, the error SHALL say which of two lookups failed:

- the element the keyword was given;
- the root set by `Set Root` that the lookup depends on.

#### Scenario: A vanished root is named as the cause

- **GIVEN** a root set with `Set Root` that no longer exists
- **WHEN** `Wait Until Exists` looks for an element relative to it
- **THEN** the error SHALL say that the root set by `Set Root` was not found, with the root's query and the timeout
- **AND** it SHALL NOT blame the element query the keyword was given

### Requirement: Keywords do not repeat the text they are given to type

Robot Framework already records the arguments of every keyword: as written in the test data, and at `--loglevel TRACE` also their values. The keyboard keywords SHALL therefore not repeat the text or sequence they were given, neither in their keyword lines nor in the error they raise when it cannot be typed. Their keyword line SHALL give the length of a string sequence as written, and for a `Secret` only that the input is secret.

#### Scenario: An error for a key name that cannot be typed does not repeat the text

- **GIVEN** a Robot Framework run at `--loglevel DEBUG` against the mock provider
- **WHEN** `Keyboard Type` is given `Qz7<Kq9>w`, whose key name `Kq9` the keyboard does not know
- **THEN** the keyword SHALL fail with an error that names `Kq9` and position 5
- **AND** the error SHALL NOT contain `Qz7`
- **NOTE** Pytest `test_an_unknown_key_name_says_why_without_the_text` in `tests/PlatynUI/test_keyword_logging_rf.py`. The keyword line is checked by the test behind *Typing is traced without its text*.

### Requirement: A record that names a key or carries a keyboard device's error text is trace-level

Diagnostics MAY report values read from the application, and how characters were converted into keys. A record that names a key, character, key code or keysym, or that carries a keyboard device's error text, SHALL be trace-level however often it occurs, because neither the runtime nor a device can tell whether the sequence is a `Secret`. This takes precedence over the meanings of the levels.

#### Scenario: A keyboard device's error text stays out of the records

- **GIVEN** a keyboard device that fails to press `X` with the error text `Jv5 wire cut`
- **WHEN** the keyboard engine presses `<Ctrl+Shift+X>` with it, so that `Ctrl` and `Shift` are held when the press of `X` fails
- **THEN** the debug record of releasing the two held keys SHALL NOT contain `Jv5`
- **AND** when their release fails with the same text, the error that says how many keys may remain held down SHALL NOT contain it either
- **NOTE** Unit tests `a_failure_with_keys_held_releases_them_and_records_the_count_at_debug` and `keys_that_cannot_be_released_are_an_error_with_their_count` in `crates/runtime/src/keyboard.rs`. They capture every level and find the text in no record.

### Requirement: A `Secret` shows in no keyword line, error or record up to debug level

No keyword line, error or record up to the debug level that PlatynUI produces from the `Secret` it was given SHALL contain its value or name any of its characters or key names. Values that PlatynUI later reads back from the application are not covered.

#### Scenario: A secret stays secret

- **GIVEN** Robot Framework 7.4 or later and a `Secret` value
- **WHEN** it is passed to `Keyboard Type` at `--loglevel TRACE` and `native_log_level=debug`
- **THEN** its value SHALL be typed
- **AND** it SHALL appear nowhere in `output.xml`
- **AND** no record up to the debug level SHALL name any of its characters or key names

### Requirement: An error for a character or key that cannot be typed says why

When a character or key of a sequence cannot be typed, the error SHALL say why:

- the position in the text the keyword received, after Robot Framework resolved its own escapes and variables, counted in characters from 1;
- which character or key name could not be converted into a key, and the keyboard backend's reason.

An error not tied to a character or key, such as a missing keyboard device, a failure to start or end the input, or a failure while sending, SHALL say so without a position.

#### Scenario: A character that cannot be typed says why

- **WHEN** `Keyboard Type` is given a text containing a character or key name the keyboard cannot produce
- **THEN** the error SHALL name its position, the character or key name, and the backend's reason
- **AND** it SHALL NOT repeat the rest of the text

### Requirement: A key name that cannot be typed hints at how to write a literal `<`

When a key name from a shortcut cannot be typed, the error SHALL also say that a literal `<` is written `\<` in the sequence, and, for a plain string, that this is `\\<` in Robot Framework test data.

#### Scenario: A key name that is not known hints at the escape

- **WHEN** `Keyboard Type` receives `pa<ss>wd`, whose `<ss>` is read as a shortcut
- **THEN** the error SHALL name `ss`, its position, and that a literal `<` is written `\<`, which is `\\<` in Robot Framework test data
- **AND** it SHALL NOT repeat the rest of the text

### Requirement: A sequence that does not parse is explained in the user's terms

When a sequence does not parse, the error SHALL give the position as *An error for a character or key that cannot be typed says why* counts it, and say what is wrong there in the user's terms: a `<` whose shortcut is not closed with `>`, a missing key name, or a `\` that escapes nothing, each with how to write the character literally. Grammar rule names SHALL NOT appear.

#### Scenario: A text that does not parse is not repeated

- **WHEN** `Keyboard Type` receives `Qz7<Kq9`
- **THEN** the error SHALL name position 4, say that this `<` opens a key block that is not closed with `>`, and say how to write a literal `<`
- **AND** it SHALL NOT repeat the text or name grammar rules

### Requirement: The keyboard keywords accept a `Secret`

The keyboard keywords SHALL accept Robot Framework's `Secret` values when Robot Framework 7.4 or later is installed, and SHALL work unchanged with earlier versions. A `Secret` uses the same sequence syntax as a string.

#### Scenario: Earlier Robot Framework versions

- **GIVEN** a Robot Framework without `Secret`
- **WHEN** `Keyboard Type` types a string
- **THEN** it SHALL type the string

### Requirement: An error for a `Secret` gives only the position and the kind of failure

For a `Secret`, an error SHALL give the position and the kind of failure, including the sequence syntax involved (an unclosed `<`, a `\` that escapes nothing, how to write a literal `<`). It SHALL contain no other character, no key name, no device message text and no other part of the value. A failure while sending SHALL be given as such, without the device's text.

#### Scenario: A secret that cannot be typed gives its position and the kind of failure

- **GIVEN** a `Secret` containing a key name the keyboard does not know
- **WHEN** it is passed to `Keyboard Type`
- **THEN** the error SHALL name the position and say that a key cannot be typed, with the hint on writing a literal `<`
- **AND** it SHALL NOT contain the key name or any other part of the value

### Requirement: The level setting means the same everywhere

Every PlatynUI entry point SHALL read its log level from the same sources, in this order of precedence:

1. `RUST_LOG`
2. the level given on the command line or to the library
3. `PLATYNUI_LOG_LEVEL`
4. `warn`

The entry points are the command-line tool, the Inspector and the Python extension.

Level names SHALL be case-insensitive and SHALL include:

- `off`;
- the Python spelling `warning`, meaning `warn`;
- `critical` and `fatal`, meaning `error`.

#### Scenario: The Python spelling is understood

- **GIVEN** `PLATYNUI_LOG_LEVEL=WARNING`, or `Library    PlatynUI.BareMetal    native_log_level=WARNING`
- **WHEN** it takes effect
- **THEN** warnings and errors SHALL be shown, exactly as with `warn`

### Requirement: Only RUST_LOG takes filter directives

`RUST_LOG` SHALL keep the standard filter-directive syntax, including target-only directives. It is the only source that takes directives, and the only one that makes third-party modules more verbose.

#### Scenario: A target-only RUST_LOG is accepted

- **GIVEN** `RUST_LOG=zbus`
- **WHEN** any entry point starts
- **THEN** every record from `zbus` SHALL be shown, as the directive syntax defines

### Requirement: A single level applies to PlatynUI's own modules, error and off to every module

The level given on the command line or to the library, and `PLATYNUI_LOG_LEVEL`, SHALL each be a single level. A level of `warn`, `info`, `debug` or `trace` SHALL apply to PlatynUI's own modules only, while third-party modules stay at `warn`. A level of `error` or `off` SHALL apply to every module.

#### Scenario: The command-line level opens PlatynUI's modules only

- **WHEN** the command-line tool runs with `--log-level debug`
- **THEN** debug records from PlatynUI's modules SHALL be shown
- **AND** debug records from third-party modules SHALL NOT be shown unless `RUST_LOG` enables them

#### Scenario: A single level in the environment opens PlatynUI's modules only

- **GIVEN** `PLATYNUI_LOG_LEVEL=debug`
- **WHEN** any entry point starts
- **THEN** debug records from PlatynUI's modules SHALL be shown
- **AND** debug records from third-party modules SHALL NOT be shown

#### Scenario: Error silences every module's warnings

- **WHEN** the command-line tool runs with `--log-level error`
- **THEN** no warning SHALL be shown, neither from PlatynUI's modules nor from third-party modules

### Requirement: A rejected level value is reported once and the next source applies

A rejected log-level value SHALL count as absent, so that the next source applies. It SHALL be reported as a warning naming the variable and the value, once per process. Rejected are a `RUST_LOG` that does not parse, and a `PLATYNUI_LOG_LEVEL` that is not a level, directive syntax included.

#### Scenario: A misspelled level is reported, not obeyed

- **GIVEN** `PLATYNUI_LOG_LEVEL=verbose`
- **WHEN** any entry point starts, and a library instance then requests and withdraws a level twice
- **THEN** exactly one warning SHALL name `PLATYNUI_LOG_LEVEL` and `verbose`
- **AND** warnings and errors SHALL be shown as by default

#### Scenario: Directives belong in RUST_LOG

- **GIVEN** `PLATYNUI_LOG_LEVEL=platynui_runtime=trace`
- **WHEN** any entry point starts
- **THEN** a warning SHALL say that `PLATYNUI_LOG_LEVEL` takes a single level and that directives belong in `RUST_LOG`
- **AND** warnings and errors SHALL be shown as by default

#### Scenario: A RUST_LOG that does not parse falls through

- **GIVEN** `RUST_LOG=zbus=loud` and `native_log_level=debug`
- **WHEN** PlatynUI initializes its logging
- **THEN** a warning SHALL name `RUST_LOG` and the rejected value
- **AND** debug records from PlatynUI's modules SHALL be produced, as the requested level says

### Requirement: Configuration mistakes are reported

A provider or platform setting of the wrong type SHALL NOT be dropped silently. It SHALL be reported as a warning naming the component, the key, the expected type and the found type, and the default SHALL apply. Components are named in bucket form, such as `providers.atspi` or `platform.x11`.

A component checks its settings before it builds anything, so that its warnings are logged even when the build then fails.

#### Scenario: A string where a flag was expected

- **GIVEN** `config={'providers': {'atspi': {'surface_popups': 'False'}}}`
- **WHEN** the AT-SPI provider is built
- **THEN** a warning SHALL name `providers.atspi`, `surface_popups`, the expected boolean and the found string
- **AND** the default SHALL apply

#### Scenario: A string where a flag was expected, Java

- **GIVEN** `config={'providers': {'java': {'agent': {'enabled': 'False'}}}}`
- **WHEN** a runtime is created
- **THEN** a warning SHALL name `providers.java` and `agent.enabled`
- **NOTE** Windows only.

#### Scenario: A wrong type that makes the build fail

- **GIVEN** `config={'platform': {'backend': 'x11', 'x11': {'display': 1}}}` and no reachable X server
- **WHEN** a runtime is created
- **THEN** a warning SHALL name `platform.x11` and `display`
- **AND** the construction SHALL fail as it would without the setting

### Requirement: A configuration value the Python binding cannot pass on is reported

A configuration value that the Python binding cannot pass on (a key that is not a string, or a value of an unsupported type) SHALL NOT be dropped silently. It SHALL be reported as a warning naming its dotted path and its Python type.

#### Scenario: A value the binding cannot pass on

- **GIVEN** a setting whose value is a `pathlib.Path`
- **WHEN** a runtime is created from Python
- **THEN** a warning SHALL name the setting's dotted path and the type `Path`

### Requirement: A profile value of the wrong type is rejected

A pointer or keyboard profile value of the wrong type SHALL NOT be dropped silently. It SHALL be rejected with an error naming the key and the expected type, as the profiles' other fields already are.

#### Scenario: A profile value of the wrong type

- **WHEN** `pointer_profile={'after_click_delay_ms': '100ms'}` is given
- **THEN** the call SHALL fail with an error naming `after_click_delay_ms` and the expected number

### Requirement: A profile key that no field reads is reported

A profile key that no field reads SHALL NOT be dropped silently. It SHALL be reported as a warning naming the key.

#### Scenario: A misspelled profile key

- **WHEN** `pointer_profile={'speed_factr': 2}` is given
- **THEN** a warning SHALL name `speed_factr` as an unknown key
- **AND** the call SHALL proceed

### Requirement: A capability that is not there says so once

When PlatynUI runs where a capability it would normally provide is not implemented or not installed, it SHALL say so once, at the moment it matters. It SHALL NOT behave as if the capability were present and simply find nothing.

This applies to:

- a UI tree provider that is a stub on its platform;
- watching for UI events when no active provider emits them.

Where nothing needs the capability, PlatynUI SHALL stay silent above debug level.

#### Scenario: Watching without an event source

- **GIVEN** no active provider that emits UI events
- **WHEN** `platynui-cli watch` starts
- **THEN** a warning SHALL say that no active provider emits UI events and that the command will wait without output

#### Scenario: Watching with an event source

- **GIVEN** the mock provider, which emits UI events
- **WHEN** `platynui-cli watch` starts
- **THEN** no warning SHALL be logged

#### Scenario: A test build used without its mock backend says so once

- **GIVEN** a build of the Python extension made for tests
- **WHEN** runtimes are created without selecting the mock backend
- **THEN** exactly one warning per process SHALL say so, and the construction SHALL record no other warning
- **AND** the warning SHALL have reached Python `logging` when the constructor returns, without a further PlatynUI call

#### Scenario: The macOS provider stub

- **GIVEN** macOS, where the accessibility provider is not implemented yet
- **WHEN** a runtime is created
- **THEN** one warning per process SHALL say that queries on this desktop find nothing because macOS support is not implemented yet
- **NOTE** macOS only.

### Requirement: A missing Java Access Bridge says so once a Java window needs it

The rule of *A capability that is not there says so once* SHALL apply to Java Access Bridge support, when a Swing or AWT window is found that no Java backend serves because the bridge DLL is missing.

#### Scenario: Java Access Bridge is missing only when it matters

- **GIVEN** Windows without the Java Access Bridge DLL
- **WHEN** no Swing or AWT window is open, or every such window is served by the in-JVM agent
- **THEN** no warning SHALL be logged about the bridge
- **AND** when a Swing or AWT window is found that no Java backend serves, one warning per process SHALL name the missing bridge DLL and how to provide it
- **NOTE** Windows only.

### Requirement: XPath evaluation's own diagnostics exist in debug builds only

The records that XPath evaluation writes about itself, those of the XPath engine and of the runtime's adapter that presents the UI tree to the engine, serve only the development of PlatynUI. They SHALL exist in debug builds only: a release build, such as the one the published packages contain, SHALL contain none of them, at any level.

Records that providers and the desktop's enumeration write while an evaluation reads the UI tree are not the evaluation's own; they exist in every build.

#### Scenario: A release build records only the XPath trace function

- **GIVEN** a release build, native diagnostics at trace level, and a UI tree of one window whose nodes write no records of their own
- **WHEN** `trace(count(//Window), 'windows')` is evaluated
- **THEN** the evaluation SHALL produce exactly one record: the debug record of `fn:trace()`, with the label `windows` and the value `1`
- **NOTE** Verified by a runtime unit test in a test run of a release build; the regular test run builds in debug mode. No provider or platform is involved.

### Requirement: XPath evaluation's records follow the level setting in a debug build

In a debug build, the records that XPath evaluation writes about itself SHALL be treated like every other PlatynUI record: recorded under the name of their module and shown as the level setting says (*The level setting means the same everywhere*), with no target name, filter rule or `RUST_LOG` exception of their own.

#### Scenario: A debug build keeps the evaluation's records under the level setting

- **GIVEN** a debug build, native diagnostics at trace level, and the same tree
- **WHEN** the same expression is evaluated
- **THEN** the evaluation's own records SHALL be produced at their debug and trace levels, next to the record of `fn:trace()`
- **AND** each of them SHALL come from a PlatynUI module, which the level setting reaches like any other
- **NOTE** The same unit test as *A release build records only the XPath trace function*, in the regular test run.

### Requirement: The XPath trace function is recorded in every build

The record of the XPath function `fn:trace()` is not a diagnostic of the evaluation. It is output that the user asked for in their own expression, so it SHALL be produced in every build, at debug level, with the trace's label and value.

#### Scenario: The XPath trace function reaches the Robot Framework log from a release build

- **GIVEN** a release build of the Python extension with the mock provider, `native_log_level=debug`, and Robot Framework at `--loglevel DEBUG`
- **WHEN** `Query    trace(count(//*), 'node-count')` runs
- **THEN** the keyword's log SHALL contain the record of `fn:trace()` with the label `node-count`, at DEBUG
- **NOTE** Verifiable against the mock provider: the existing test of this record, run once against a release build.

### Requirement: XPath evaluation returns its failures and logs no warning or error

XPath evaluation SHALL NOT log a warning or an error. Every failure of an evaluation SHALL be returned to its caller, which decides what it means (*A failure returned to the caller is not reported again*): a keyword fails with it, unless its query settings tell it to ignore such errors while it waits. This covers an expression that does not compile, an error raised while the expression runs, and a call of `fn:error()`.

#### Scenario: A failing expression is returned, not logged

- **GIVEN** native diagnostics at trace level, in a debug or a release build
- **WHEN** an expression is evaluated that does not compile, one that fails while it runs because a value cannot be cast, and one that calls `error()`
- **THEN** each evaluation SHALL return an XPath error to its caller
- **AND** none of them SHALL produce a warning or an error record
- **NOTE** Verified by a runtime unit test in both builds. The mock lane evaluates broken selectors on purpose, and its check for PlatynUI warnings covers the keyword's side.

### Requirement: A subject that stays slow is warned once per episode

A subject that stays slow, because it keeps exceeding its threshold, SHALL be warned about once per episode. The warning SHALL name the subject and state that queries that include it are slow. The subject's further slow calls SHALL be recorded at debug level. The component that owns the report defines when a subject stays slow and when its episode ends, and the end SHALL be recorded once, at debug level. This applies to every slow-call record that PlatynUI adds or changes.

#### Scenario: An application that stays slow is named once

- **GIVEN** an AT-SPI application whose operations keep taking longer than the threshold
- **WHEN** a `Wait Until …` keyword polls a query that includes it for ten seconds
- **THEN** the log SHALL contain exactly one warning naming the application (its name, and its pid where known) and its bus name, and saying that queries that include it are slow
- **AND** its other slow operations SHALL be recorded at debug level
- **AND** when the application quits, one debug record SHALL say that its episode ended
- **AND** when a new instance of the application stays slow, one further warning SHALL be logged
- **NOTE** Unit test of the registry, like the one behind *An application that stops answering is named once*.

### Requirement: A single slow call is recorded at debug level only

A call across a process boundary, or an operation made of such calls, that takes longer than the threshold of its kind SHALL be recorded at debug level, naming what was called, the subject it went to and how long it took. Each kind SHALL have one threshold, defined in one place and used by every place that measures that kind. A single slow call SHALL NOT be reported above debug level, because the same call is slow on a loaded machine and fast on an idle one.

#### Scenario: A single slow operation stays at debug

- **GIVEN** an AT-SPI application one of whose child lists takes longer than the threshold to read, while its other operations answer in time
- **WHEN** a query reads that child list
- **THEN** the log SHALL contain no warning
- **AND** one debug record SHALL name the application's bus name, the call and the time it took
- **NOTE** Verified with a unit test of the provider's per-application record, with the elapsed time passed in. No lane fixture is slow on purpose.

### Requirement: A subject warned about for not answering is not warned about again for being slow

A subject that is already warned about for not answering in time SHALL NOT be warned about again for being slow.

#### Scenario: An application that times out is not warned about again for being slow

- **GIVEN** an AT-SPI application that was warned about because a call to it timed out
- **WHEN** three of its operations then take longer than the threshold
- **THEN** no further warning SHALL be logged
- **AND** each of the slow operations SHALL be recorded at debug level
- **NOTE** Unit test.

### Requirement: AT-SPI counts slow operations per application instance

For the AT-SPI provider, the subject SHALL be an application instance, identified by its bus name. The measured operations are reading a node's children and resolving an application during enumeration. An application stays slow once three of its operations have exceeded the threshold, whether or not they came one after another. Its episode ends when the application instance leaves the accessibility bus, and a new instance of the application is a new subject.

#### Scenario: Slow operations of different applications are not added up

- **GIVEN** two AT-SPI applications, each with two operations that took longer than the threshold
- **WHEN** both are measured
- **THEN** no warning SHALL be logged
- **NOTE** Unit test.

### Requirement: A failed window lookup is reported by the layer that decides what it means

When a window manager cannot find the native window of an accessible element, it SHALL return the failure to its caller. It SHALL NOT report the failure at warning or error level, however often the lookup is repeated. It MAY record the failure at debug level with what it tried: the process ID it looked up and, when several windows of that process were candidates, their identifiers and the hints it compared.

#### Scenario: A window lookup that finds no window adds no warning

- **GIVEN** an X11 session, and an accessible top-level window whose process has no window that the X11 window manager can find: no client in the window manager's client list in managed mode, no top-level window of the X server in bare mode
- **WHEN** its window is looked up ten times, as polling its `@IsActive` does
- **THEN** every lookup SHALL fail with an error that names the process ID and says that no window belongs to it
- **AND** the log SHALL contain no warning or error from the lookups
- **AND** it SHALL contain one debug record per lookup, naming the process ID
- **NOTE** Unit test of the X11 lookup, with the candidate windows passed in. That no lane fixture produces such a warning is checked after each Linux lane.

#### Scenario: Several windows that match none are named at debug

- **GIVEN** an X11 process with two windows, and an accessible top-level window of that process that matches neither of them by title, size or position
- **WHEN** its window is looked up
- **THEN** the lookup SHALL fail with an error saying that none of the process's windows matches the element
- **AND** a debug record SHALL name the process ID and both candidate windows
- **AND** no warning SHALL be logged
- **NOTE** Unit test. The real case is an Avalonia popup while a modeless dialog is open (`add-avalonia-test-app`), which no lane runs yet.

### Requirement: Only the layer that decides what a failed window lookup means reports it

Only the layer that decides what a failed window lookup means SHALL report it, each in its own way:

- a top-level window's bounds fall back to the toolkit's geometry, with the one warning of *A substituted window geometry is visible in the log* (capability `wayland-compositor-detection`);
- a window action fails with the error;
- the AT-SPI provider's window-state attributes read `False` and record the failure at debug level (*An AT-SPI window-state read that falls back to False is traceable*).

#### Scenario: The bounds of a window that cannot be found are warned about once

- **GIVEN** an accessible top-level window whose native window the X11 window manager cannot find
- **WHEN** its bounds are read many times
- **THEN** every read SHALL return the toolkit's geometry
- **AND** the only warning in the log SHALL be the one substitution warning for that window
- **NOTE** Unit tests of the X11 lookup together with the provider's substitution tests. No lane fixture has such a window today.

### Requirement: An X11 window lookup error says why no window was found

On X11, in managed and in bare mode, the error of a failed window lookup SHALL say why no window was found:

- no window of the element's process was found;
- several windows belong to the process and none matches the element;
- or the element's application has no process ID to look its window up by.

The error SHALL NOT name internal types.

#### Scenario: An element whose application has no process ID says so

- **GIVEN** an accessible top-level window whose application has no process ID, because the accessibility bus daemon could not tell it
- **WHEN** the X11 window manager looks up its window
- **THEN** the lookup SHALL fail with an error saying that the element's application has no process ID to look its window up by
- **AND** the error SHALL NOT name an internal type
- **AND** no warning SHALL be logged by the lookup
- **NOTE** Unit test of the X11 lookup. On a real bus this is the case of the `sidecar-deployment` topology, whose harness does not assert on this text.

### Requirement: An AT-SPI window-state read that falls back to False is traceable

The AT-SPI provider reads `IsActive`, `IsMinimized`, `IsMaximized` and `IsTopmost` of a top-level window from the window manager. When it cannot find the window or answer for it, the attribute SHALL read `False`, as `window-state` requires. The provider SHALL record at debug level which window it was and the window manager's error. It SHALL NOT report the fallback above debug level, because windows the window manager cannot find are normal in some sessions and the value read does not change.

#### Scenario: A False from a window that cannot be found can be told apart

- **GIVEN** a top-level window that the window manager cannot find
- **WHEN** its `@IsActive` is read
- **THEN** it SHALL read `False`
- **AND** a debug record SHALL name the window and the window manager's error
- **AND** no warning SHALL be logged
- **NOTE** Unit test of the AT-SPI provider with a stub window manager. The mock provider takes no window state from a window manager.

#### Scenario: A window whose activity cannot be read

- **GIVEN** a top-level window that the window manager finds, but for which it cannot say whether it is active
- **WHEN** its `@IsActive` is read
- **THEN** it SHALL read `False`
- **AND** a debug record SHALL name the window, its window identifier and the error
- **NOTE** Unit test with a stub window manager.

#### Scenario: A window the window manager answers for adds no record

- **GIVEN** a top-level window that the window manager finds and answers for
- **WHEN** its `@IsActive`, `@IsMinimized`, `@IsMaximized` and `@IsTopmost` are read
- **THEN** no record SHALL be logged for them
- **NOTE** Unit test with a stub window manager.

### Requirement: A window manager without window management adds no window-state record

A window manager that reports window management as an unavailable capability gives the same answer on every read. The AT-SPI provider SHALL NOT record such a read.

#### Scenario: A window manager without window management adds no record

- **GIVEN** a Wayland compositor for which PlatynUI has no window management, so that the window manager reports window management as an unavailable capability
- **WHEN** a top-level window's `@IsActive` and `@IsMinimized` are read
- **THEN** both SHALL read `False`
- **AND** no record SHALL be logged for them
- **NOTE** Unit test with a stub window manager that answers with the unavailable capability. The real case is a generic Wayland compositor, which no lane runs.

### Requirement: An X11 display's window mode is recorded once, and its window manager findings are warned once

When a runtime is created on an X11 display, PlatynUI SHALL check whether an EWMH window manager runs there. The check decides the runtime's window mode: managed when a window manager answers, bare when none does.

Each record of the check's outcome SHALL be logged at its level at most once per process for each display. A later runtime on the same display SHALL record it at debug level.

#### Scenario: Each display is recorded on its own

- **GIVEN** two X11 displays, neither with an EWMH window manager
- **WHEN** a runtime is created on each
- **THEN** each display SHALL get its own info record
- **NOTE** Unit test.

### Requirement: An X11 display's window mode is recorded at info, and bare mode is not warned about

The window mode SHALL be recorded at info level, naming the display. In managed mode the record SHALL name the window manager. In bare mode it SHALL name the reason (none runs, or its `_NET_SUPPORTING_WM_CHECK` window is inconsistent) and say that windows are found and operated through the X server. Bare mode is a supported setup and SHALL NOT be warned about: the operations only a window manager provides fail with their own error when called (*A capability that is not there says so once*).

#### Scenario: A display without a window manager adds no warning

- **GIVEN** an X11 display on which no EWMH window manager runs
- **WHEN** two runtimes are created on it, one after the other
- **THEN** no warning SHALL be logged about the window manager
- **AND** one info record SHALL name the display and say that windows are found and operated through the X server
- **AND** the second runtime SHALL record the window mode at debug level
- **NOTE** Unit test of the report with the finding passed in, and the bare X11 lane, which creates one runtime per suite on one display in one process.

### Requirement: Missing window-manager hints are one warning

In managed mode, PlatynUI SHALL also check whether the window manager advertises the hints that PlatynUI's window lookup and window actions use (`_NET_CLIENT_LIST`, `_NET_ACTIVE_WINDOW` and `_NET_CLOSE_WINDOW`). Missing hints SHALL be one warning that names the display, the window manager and every missing hint, and says that the window operations that use them may have no effect.

#### Scenario: Missing hints are one warning

- **GIVEN** a window manager that advertises `_NET_CLIENT_LIST`, but neither `_NET_ACTIVE_WINDOW` nor `_NET_CLOSE_WINDOW`
- **WHEN** two runtimes are created on its display
- **THEN** exactly one warning SHALL name the window manager, the display and both missing hints
- **NOTE** Unit test.

### Requirement: Only missing window-manager hints are warned about

`_NET_WM_PID` is a property that applications set on their own windows, not a window-manager hint. A property of that kind SHALL NOT be reported as missing.

A window manager that advertises all of the hints that *Missing window-manager hints are one warning* checks SHALL produce no warning.

#### Scenario: `_NET_WM_PID` is not a window-manager hint

- **GIVEN** a window manager that advertises `_NET_CLIENT_LIST`, `_NET_ACTIVE_WINDOW` and `_NET_CLOSE_WINDOW`, but not `_NET_WM_PID`
- **WHEN** a runtime is created on its display
- **THEN** no warning SHALL be logged about the window manager
- **NOTE** Unit test.

### Requirement: A window-manager check that cannot be made is one warning

A window-manager check that cannot be made SHALL be one warning that names the display and the error, and says that PlatynUI assumes a window manager, so window operations may fail.

#### Scenario: A check that cannot be made is warned about once

- **GIVEN** an X11 display on which the window manager check fails with an error
- **WHEN** two runtimes are created on it, one after the other
- **THEN** exactly one warning SHALL be logged, naming the display and the error, and saying that a window manager is assumed
- **AND** the second runtime SHALL record the finding at debug level
- **NOTE** Unit test.
