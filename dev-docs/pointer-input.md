# Pointer Input

<!-- This is a living document. For version history see CHANGELOG.md and git log. -->

PlatynUI provides a rich pointer (mouse) automation API — consistent across CLI, Python, and Robot Framework. It supports moving, clicking, double-clicking, scrolling, dragging, and pressing/releasing buttons with configurable motion paths, timing, and acceleration.

## 1. Overview

Every pointer action follows the same pattern:

1. **Move** the pointer to a target (element or coordinates).
2. **Act** — click, press, release, scroll, or drag.
3. **Wait** — small configurable pauses let the application process the input.

PlatynUI automatically resolves element positions via the UI tree: it prefers `@ActivationPoint` when available, otherwise uses the center of `@Bounds`.

## 2. Actions

### Move

Moves the pointer from its current position to the target using the active motion path.

```bash
platynui-cli pointer move "//control:Button[@Name='OK']"
platynui-cli pointer move --point 400,300
```

### Click

Single-clicks at the target. Moves to the target first unless `--no-move` is specified.

```bash
platynui-cli pointer click "//control:Button[@Name='OK']"
platynui-cli pointer click --point 400,300
platynui-cli pointer click --button right "//control:ListItem[@Name='File']"
```

### Multi-Click

Performs multiple rapid clicks (e.g. double-click, triple-click). PlatynUI automatically spaces clicks within the system's double-click time window.

```bash
platynui-cli pointer multi-click "//control:Text[@Name='word']"
platynui-cli pointer multi-click --count 3 "//control:Text[@Name='paragraph']"
```

### Press / Release

Presses or releases a button independently — useful for drag gestures or hold-and-click scenarios.

```bash
platynui-cli pointer press "//control:Slider"
platynui-cli pointer release --button left
```

### Scroll

Scrolls by a delta value at the current position or at a target element.

```bash
platynui-cli pointer scroll 0,-360               # scroll down 3 notches
platynui-cli pointer scroll 0,120 --expr "//control:List"
```

The delta is specified as `horizontal,vertical`. One notch on a typical scroll wheel is ±120 units.
The sign fixes the direction: **down and right are negative** — `0,-360` scrolls down three notches,
`-120,0` scrolls right one notch. This matches `scroll_step`'s `(0, -120)` default. The higher-level
surfaces (the `Pointer Scroll` keyword's `UP`/`DOWN`/`LEFT`/`RIGHT`) own this sign so callers never write
signed deltas.

#### Direction across platforms

That single convention (down/right negative) is translated to each platform's native scroll API by its
provider. The mapping is **not** uniform — horizontal in particular differs — so the contract is worth
stating: a provider must make `DOWN`/`RIGHT` *visibly* scroll down/right, translating the sign as needed.

| Platform | Vertical (`down = −v`) | Horizontal (`right = −h`) |
| --- | --- | --- |
| X11 (`platform-linux-x11`) | `−v` → wheel button 5 (down), `+v` → button 4 (up) — native match | `−h` → button 7 (right), `+h` → button 6 (left) — native match |
| PlatynUI Wayland compositor (`apps/wayland-compositor`, control socket) | negated to Wayland's positive-is-down axis | negated to Wayland's positive-is-right axis |
| Windows (`platform-windows`) | `MOUSEEVENTF_WHEEL` is up-positive — native match | `MOUSEEVENTF_HWHEEL` is **right-positive** (opposite), so horizontal is negated |

So X11 needs no sign translation (its button map already matches), the PlatynUI compositor negates both
axes (and injects a discrete wheel `v120` event, not a touchpad/finger axis), and Windows negates only the
horizontal axis.

#### Chunking into notches

A scroll delta is emitted as a sequence of steps sized by `scroll_step` (one notch = 120 units by default).
An axis whose `scroll_step` component is zero — horizontal, by default — falls back to **one notch per
step**, never one-unit micro-steps: hundreds of sub-notch events are negligible on Wayland and round to
zero wheel clicks on X11, which would silently break horizontal scrolling.

### Drag

Drags from one point to another while holding a button.

```bash
platynui-cli pointer drag --from 100,200 --to 300,400
platynui-cli pointer drag --from 100,200 --to 300,400 --button left
```

### Position

Prints the current pointer location.

```bash
platynui-cli pointer position
```

## 3. Buttons

| Name | Aliases | Description |
|------|---------|-------------|
| `left` | `primary` | Default button |
| `right` | `secondary` | Context menu |
| `middle` | `wheel` | Middle/wheel button |
| *numeric code* | — | Platform-specific extra buttons (e.g. `4`, `5`) |

## 4. Motion Modes

The motion mode controls how the pointer path is generated between start and target.

| Mode | Description |
|------|-------------|
| `Direct` | Teleports to the target in a single OS call — no intermediate steps and no paced approach (§6). The calculated duration is still waited. |
| `Linear` | Moves in a straight line from start to target. This is the **default**. |
| `Bezier` | Follows a curved path (quadratic Bézier). The curve bulges perpendicular to the direct path; `curve_amplitude` controls how far. |
| `Overshoot` | Moves past the target, then settles back. `overshoot_ratio` controls how far past (fraction of total distance); `overshoot_settle_steps` controls the number of correction steps. |
| `Jitter` | Adds a sinusoidal wobble perpendicular to the path. `jitter_amplitude` controls the wobble height; `jitter_frequency` controls how many oscillation cycles occur along the path. A sine-envelope tapers the wobble to zero at start and end. |

Every mode except `Direct` ends its path with the **paced approach** described in §6: the last few steps before the target arrive spaced out in time, so the application sees the pointer move over the target before a click.

### Desktops with several monitors

A desktop made of several monitors is rarely a full rectangle. Monitors of different sizes, or monitors placed with an offset, leave areas that are inside the desktop's bounding rectangle but on no monitor. The pointer has nothing to show there, and the systems treat a pointer in such an area differently: some let it float, some pull it back to the monitor it came from. PlatynUI does not rely on either. It applies its own rule, the same on every platform: the pointer stays on the monitors.

The examples below use a 1920×1080 monitor at (0, 0) and a 1280×720 monitor at (1920, 300) to its right. The two share the edge x = 1920 from y = 300 to y = 1020. The strip above the second monitor, from (1920, 0) to (3200, 300), is part of the bounding rectangle but on no monitor.

**Where a target ends up.** A target on a monitor is used as it is. A target on no monitor moves to the nearest pixel of a monitor. A move to (2400, 100) ends at (2400, 300), on the top row of the second monitor, because that is closer than any point on the first monitor.

"Pixel of a monitor" matters at the right and bottom edges. A monitor covers its left and top edge, but its right and bottom edge already belong to whatever lies beyond: the second monitor starts at y = 300 and is 720 high, so it shows the rows 300 to 1019, and the row 1020 is part of the area below it. A move to (2400, 1100) therefore ends at (2400, 1019), the monitor's last row, and not at (2400, 1020), which would leave the pointer in the gap on platforms that let it sit there. In the same way, a target beyond every monitor, (5000, −500), ends at (3199, 300), the second monitor's top-right pixel, and not at the corner of the bounding rectangle.

When two monitors are equally near, the one the platform lists first wins. The same rule applies to a drag's start and end.

A moved target is reported as a warning that gives the requested and the actual coordinates (`requested_x`, `requested_y`, `x`, `y`), because the click lands somewhere the caller did not ask for (see [logging.md](logging.md)). A desktop without monitor information keeps targets on the pixels of the desktop's bounds instead, by the same rule.

**How a path gets from one monitor to another.** The monitors are taken as one connected area, the way a mouse sees them. Wherever the path between start and target runs on monitors, it stays exactly as the motion mode drew it. Where it would cut through an area no monitor covers, between two monitors that touch, that stretch is replaced by a detour over the edge the two monitors share:

- A linear move from (1000, 100) to (2500, 400) would cross x = 1920 at about y = 284, above the second monitor. Instead, the pointer goes from where it leaves the first monitor to (1920, 300), the point of the shared edge nearest to that stretch, and from there onto the second monitor and on to the target.
- Monitors that touch only at a corner are connected through that corner: the detour runs over the corner point.
- A path that leaves a monitor and comes back to it, such as an overshoot past a target on the monitor's edge, takes the straight line between the two points instead, which stays on that monitor.

A detour is sent in steps no longer than the path's own, so the motion keeps its pace, and the paced approach at the end of the path is unchanged. A detour is not reported: the target is the one the caller asked for, and only the way there differs.

**Monitors that do not touch.** Some systems let monitors be placed with space between them. PlatynUI does not route between such monitors: the stretch between them is sent as the motion mode drew it, and only the target is kept on a monitor. How the pointer is shown while it crosses the space between them is the platform's business.

**Layout changes during a run.** Each pointer action reads the monitors from the platform when it starts (see [architecture.md](architecture.md#53-desktop-document-node)). A monitor that is added, removed or moved during a run counts from the next action on.

## 5. Acceleration Profiles

The acceleration profile determines how motion steps are distributed over time. It changes *when* the pointer pauses between steps — not the path shape.

| Profile | Description |
|---------|-------------|
| `Constant` | Even spacing — each step takes the same time. |
| `EaseIn` | Starts slow, accelerates towards the target. Step durations grow quadratically. |
| `EaseOut` | Starts fast, decelerates near the target. Step durations shrink. |
| `SmoothStep` | Slow start, fast middle, slow end (Hermite interpolation). This is the **default**. |

## 6. How Move Duration Is Calculated

The duration of the path itself comes from two independent mechanisms; whichever produces the *smaller* value wins. The paced approach at the end of the path can then raise a short move to a minimum duration (see [Paced approach](#paced-approach-at-the-end-of-a-move) below).

### Distance-based duration

```
base_duration = move_time_per_pixel × (distance / speed_factor)
```

- `move_time_per_pixel` — time per pixel of travel (default: 800 µs).
- `speed_factor` — multiplier on the effective distance.
  - `1.0` = normal speed (default).
  - `2.0` = pointer arrives in half the time (twice as fast).
  - `0.5` = pointer takes twice as long (half as fast).
  - Values ≤ 0 are treated as `1.0`.

### Maximum duration cap

```
final_duration = min(base_duration, max_move_duration)
```

- `max_move_duration` — hard upper bound (default: 600 ms).

**Important:** If `max_move_duration` is set too low, reducing `speed_factor` below 1.0 won't make the pointer visibly slower — the cap will kick in. To see a slower pointer, either increase `max_move_duration` or set it to `0` (no cap).

If *both* `move_time_per_pixel` and `max_move_duration` are zero, the path is traversed as fast as the OS allows (no intentional delays between steps, and no paced approach).

### Paced approach at the end of a move

PlatynUI moves the pointer far faster than a person does: at the defaults, a 50 px move sends about 75 path points within 40 ms. Many toolkits read their input once per frame and merge all pointer motion that arrived in the meantime into a single event. Such a toolkit sees the whole move as one or two motion events. Most of the time that does not matter, but some widgets decide what a click means from how the pointer moved before it. GTK 3 menus are the confirmed case. A release that comes less than 500 ms after the press that opened the menu counts as the end of that press, and the menu stays open without activating anything. The only exception is when the menu has first seen at least three motion events over its items. A test that opens a menu and clicks an item straight away hits exactly this: the item is highlighted, and nothing happens.

The paced approach prevents that. The last `approach_steps` points of the path go out at least `approach_interval` apart, the first of them also spaced from the motion before it. Each lies on a different whole pixel, because two points on the same pixel are a single motion on X11 and Windows. The last one is exactly the target. The rest of the path goes out first, at path speed. A toolkit that reads its input once per frame therefore still sees separate motion over the target before the click.

The approach is part of the move's duration, not added on top of it:

```
path_duration  = the duration from the two mechanisms above
approach_time  = approach_steps × approach_interval
final_duration = max(path_duration, approach_time), then capped by max_move_duration (0 = no cap)
```

Within `final_duration`, the approach takes its steps and the path before it gets what is left. If the cap leaves less than `approach_time`, the steps move closer together, evenly. Some examples with the defaults (3 steps, 20 ms apart):

- **A 50 px move** has 40 ms of path time and 60 ms of approach time, so it takes 60 ms: the path goes out at once, then the last three steps follow 20 ms apart.
- **A 500 px move** has 400 ms of path time, so it keeps its 400 ms. The approach takes the last 60 ms of it.
- **With `max_move_duration` set to 30 ms**, the 50 px move is capped at 30 ms, and its three steps come 10 ms apart.

The approach is skipped when there is nothing to approach or the profile asks for no pacing:

- the `Direct` motion mode, which stays a single jump;
- a move that ends on the pixel it starts from (for example a click where the pointer already is);
- `approach_steps` or `approach_interval` set to 0;
- zero move time (`move_time_per_pixel` and `max_move_duration` both 0).

A move shorter than `approach_steps` pixels paces only as many steps as it has distinct pixels to visit. A 1 px move, for instance, sends one step after the interval.

### Path resolution

Regardless of timing, the number of intermediate points on the path is:

```
steps = ceil(distance × steps_per_pixel)
```

- `steps_per_pixel` — points per pixel of travel (default: 1.5). Higher values yield smoother motion but more OS calls.

## 7. Timing Parameters

PlatynUI inserts small pauses at key moments so applications can process pointer events reliably.

### Profile Timing (long-lived defaults)

| Parameter | Default | Description |
|-----------|---------|-------------|
| `move_time_per_pixel` | 800 µs | Time per pixel of travel. Determines the base move duration together with `speed_factor`. |
| `max_move_duration` | 600 ms | Hard upper bound on move duration. `0` = no limit. |
| `speed_factor` | 1.0 | Divides the effective distance: `>1` = faster, `<1` = slower, `≤0` treated as `1.0`. |
| `steps_per_pixel` | 1.5 | Number of intermediate path points per pixel. |
| `approach_steps` | 3 | How many steps at the end of a path move are paced (§6). `0` turns the approach off. |
| `approach_interval` | 20 ms | Minimum time between the paced steps (§6). `0` turns the approach off. |
| `after_move_delay` | 40 ms | Pause after the pointer finishes moving. |
| `after_input_delay` | 35 ms | Pause after any pointer input action (click, scroll, etc.). |
| `press_release_delay` | 50 ms | How long a button is held down during a click. |
| `after_click_delay` | 80 ms | Pause after completing a click. |
| `before_next_click_delay` | 120 ms | Minimum pause before a subsequent click on the same target. |
| `multi_click_delay` | 500 ms | Maximum time between clicks to consider them part of the same group (e.g. double-click). |
| `ensure_move_position` | `true` | Verify the pointer actually arrived at the target after moving. |
| `ensure_move_threshold` | 2.0 px | Acceptable deviation when verifying position. |
| `ensure_move_timeout` | 250 ms | How long to retry reaching the target before failing. |

> **Units of `move_time_per_pixel`.** This value is a `Duration` internally (default 800 µs). The unit you supply depends on the layer:
> - **Python** — the parameter is named `move_time_per_pixel_us` and takes **microseconds** (the default `800` means 800 µs).
> - **CLI** — the `--move-time-per-pixel` flag takes **milliseconds** (parsed by `parse_millis`).
>
> All other timing parameters above are likewise expressed in microseconds (`*_us`) or milliseconds (`*_ms`) in the Python API exactly as their suffix indicates, while every CLI delay flag takes milliseconds. For the approach that means `approach_interval_ms` in Python and `--approach-interval <ms>` on the CLI; `approach_steps` is a plain count everywhere (`--approach-steps <n>` on the CLI). As with every other duration, a negative interval counts as 0, while a step count that is negative or not a whole number is rejected with an error that names `approach_steps`.

### Motion Shape Parameters

| Parameter | Default | Used by | Description |
|-----------|---------|---------|-------------|
| `curve_amplitude` | 40.0 | Bezier | How far the curve bulges from the straight-line path (pixels). |
| `overshoot_ratio` | 0.20 | Overshoot | Fraction of total distance to overshoot past the target. |
| `overshoot_settle_steps` | 3 | Overshoot | Number of correction steps to settle back on target. |
| `jitter_amplitude` | 8.0 | Jitter | Sinusoidal wobble amplitude perpendicular to the path (pixels). |
| `jitter_frequency` | 6.0 | Jitter | Number of full sine-wave cycles along the path. Higher values produce faster wobble. |

### Scroll Parameters

| Parameter | Default | Description |
|-----------|---------|-------------|
| `scroll_step` | `(0, -120)` | Delta per step. One notch on a typical mouse wheel = 120 units. |
| `scroll_delay` | 40 ms | Pause between scroll steps. |

### Pointer Settings (system-level)

| Parameter | Default | Description |
|-----------|---------|-------------|
| `double_click_time` | 500 ms | Maximum interval between two clicks for them to count as a double-click. |
| `double_click_size` | 4×4 px | Maximum pointer drift between clicks for them to count as a double-click. |
| `default_button` | Left | Button used when none is specified. |

## 8. Adjusting Behaviour

### Globally (Profile)

Change the pointer profile to affect all subsequent actions:

```python
from platynui_native import Runtime

rt = Runtime()

# Switch to a slower, curved motion
rt.set_pointer_profile({
    "motion": "bezier",
    "speed_factor": 0.5,
    "max_move_duration_ms": 2000,
    "curve_amplitude": 60.0,
})

# Switch to instant teleport with no delays
rt.set_pointer_profile({
    "motion": "direct",
    "move_time_per_pixel_us": 0,
    "max_move_duration_ms": 0,
    "after_move_delay_ms": 0,
    "after_input_delay_ms": 0,
    "after_click_delay_ms": 0,
})
```

You can also construct a `PointerProfile` object:

```python
from platynui_native import PointerProfile

profile = PointerProfile(
    motion="linear",
    speed_factor=2.0,
    after_click_delay_ms=20,
)
rt.set_pointer_profile(profile)
```

### Per Action (Overrides)

Override individual parameters for a single call without changing the global profile:

```python
from platynui_native import PointerOverrides

# Click with fast motion for this call only
rt.pointer_click(
    point,
    overrides=PointerOverrides(speed_factor=3.0, motion="direct"),
)

# Or use a dictionary
rt.pointer_move_to(point, overrides={"speed_factor": 0.3, "max_move_duration_ms": 3000})
```

### System Settings

```python
# Adjust double-click timing
rt.set_pointer_settings({"double_click_time_ms": 400})
```

## 9. Usage

### CLI

```bash
# Move to an element
platynui-cli pointer move "//control:Button[@Name='Sign in']"

# Click at coordinates
platynui-cli pointer click --point 500,300

# Double-click on an element
platynui-cli pointer multi-click "//control:ListItem[@Name='Document']"

# Right-click
platynui-cli pointer click --button right "//control:ListItem[@Name='File']"

# Scroll down
platynui-cli pointer scroll 0,-360

# Drag from one point to another
platynui-cli pointer drag --from 100,200 --to 400,500

# Override motion and speed
platynui-cli pointer move --point 800,400 --motion bezier --speed-factor 0.5

# Check current position
platynui-cli pointer position
```

#### CLI Override Flags

All pointer subcommands accept these optional flags:

| Flag | Description |
|------|-------------|
| `--motion <mode>` | Motion mode: `direct`, `linear`, `bezier`, `overshoot`, `jitter` |
| `--speed-factor <f64>` | Speed multiplier |
| `--acceleration <profile>` | Acceleration: `constant`, `ease-in`, `ease-out`, `smooth-step` |
| `--move-duration <ms>` | Maximum move duration in milliseconds |
| `--move-time-per-pixel <ms>` | Time per pixel in **milliseconds** (note: the Python parameter `move_time_per_pixel_us` is in microseconds) |
| `--approach-steps <n>` | Paced steps at the end of a path move (§6); `0` turns the approach off |
| `--approach-interval <ms>` | Minimum time between the paced steps (§6); `0` turns the approach off |
| `--after-move <ms>` | Pause after move |
| `--after-input <ms>` | Pause after input action |
| `--press-release <ms>` | Button hold time |
| `--after-click <ms>` | Pause after click |
| `--before-next <ms>` | Pause before next click |
| `--multi-click <ms>` | Multi-click grouping window |
| `--scroll-step <h,v>` | Delta per scroll step |
| `--scroll-delay <ms>` | Pause between scroll steps |
| `--ensure-threshold <px>` | Position verification threshold |
| `--ensure-timeout <ms>` | Position verification timeout |
| `--origin <kind>` | Coordinate origin: `desktop`, `bounds`, `absolute` |
| `--no-activate` | Skip bringing the target window to the foreground |

### Python

```python
from platynui_native import Runtime, PointerProfile, PointerOverrides
from platynui_native.runtime import Point

rt = Runtime()

# Move to a point
rt.pointer_move_to(Point(500, 300))

# Click on an element found via XPath
button = rt.evaluate_single("//control:Button[@Name='OK']")
if button:
    rt.pointer_click(button.attribute("ActivationPoint"))

# Double-click
rt.pointer_multi_click(Point(200, 100), clicks=2)

# Scroll
rt.pointer_scroll((0, -360))

# Drag
rt.pointer_drag(Point(100, 200), Point(400, 500))

# Press and release independently
rt.pointer_press(Point(100, 100))
rt.pointer_release(Point(400, 400))

# Read current position
pos = rt.pointer_position()
print(f"Pointer at {pos.x}, {pos.y}")

# Change global profile
rt.set_pointer_profile({"speed_factor": 0.5, "motion": "bezier"})

# Override per call
rt.pointer_click(
    Point(300, 200),
    overrides={"speed_factor": 3.0, "after_click_delay_ms": 10},
)
```

### Robot Framework

```robotframework
*** Settings ***
Library    PlatynUI.BareMetal

*** Test Cases ***
Click A Button
    Pointer Click    //control:Button[@Name="OK"]

Click At Coordinates
    Pointer Click    x=${500}    y=${300}

Click Relative To Element
    Pointer Click    //control:Canvas    x=${10}    y=${20}

Double Click
    Pointer Multi Click    //control:ListItem[@Name="Document"]

Right Click
    Pointer Click    //control:ListItem[@Name="File"]    button=right

Move To Element
    Pointer Move To    //control:Button[@Name="Submit"]

Press And Release
    Pointer Press    //control:Slider    x=${0}    y=${5}
    Pointer Release    //control:Slider    x=${100}    y=${5}

Scroll Down A List
    Pointer Scroll    //control:List[@Name="Inbox"]    direction=DOWN    ticks=${3}

Scroll At The Pointer
    Pointer Scroll    ${None}    direction=UP

Get Position
    ${pos}=    Get Pointer Position
    Log    Pointer at ${pos.x}, ${pos.y}
```

The first argument (`descriptor`) targets an element via XPath. PlatynUI resolves its screen coordinates automatically. Pass coordinates directly via `x`/`y` instead, or combine both (coordinates become offsets relative to the element's bounds).

`Pointer Scroll` turns the mouse wheel by a number of `ticks` (notches) in a `direction` — `UP`, `DOWN`, `LEFT` or `RIGHT` — so you never write a signed delta. With a target it moves over the element first; pass `${None}` (and no `x`/`y`) to scroll at the current pointer position.

### Configuring the Library at Import

```robotframework
*** Settings ***
Library    PlatynUI.BareMetal
...    pointer_profile=${{{"speed_factor": 0.5, "motion": "bezier"}}}
...    pointer_settings=${{{"double_click_time_ms": 400}}}
```

## 10. Understanding the Click Timeline

A single click goes through these phases:

```
[move along the path] → [paced approach onto the target] → after_move_delay
                      → [press button] → press_release_delay → [release button]
                      → after_click_delay → after_input_delay
```

The paced approach (§6) is part of the move: its last steps over the target come before `after_move_delay` and the press. `Direct` moves and clicks where the pointer already is have no approach.

For multi-click (e.g. double-click):

```
[move to target] → after_move_delay
                 → [press] → press_release_delay → [release]
                 → inter_click_pause (double_click_time / 2)
                 → [press] → press_release_delay → [release]
                 → after_click_delay → after_input_delay
```

When two separate `pointer_click` calls happen in quick succession on the same position, PlatynUI automatically enforces `before_next_click_delay` to avoid accidentally triggering a double-click — unless the `multi_click_delay` window has expired or the pointer has moved outside `double_click_size`.

## 11. Reference: Speed Profiles

The table below shows example configurations for different use cases:

### Test automation (fast, default)

| Parameter | Value |
|-----------|-------|
| `motion` | Linear |
| `speed_factor` | 1.0 |
| `move_time_per_pixel` | 800 µs |
| `max_move_duration` | 600 ms |
| `approach_steps` | 3 |
| `approach_interval` | 20 ms |
| `after_move_delay` | 40 ms |
| `press_release_delay` | 50 ms |
| `after_click_delay` | 80 ms |

### Instant (no animation)

`Direct` has no paced approach, so this profile stays instant. Clicking a GTK 3 menu item straight after opening the menu can then be swallowed (§6).

| Parameter | Value |
|-----------|-------|
| `motion` | Direct |
| `move_time_per_pixel` | 0 |
| `max_move_duration` | 0 |
| `after_move_delay` | 0 |
| `after_input_delay` | 0 |
| `press_release_delay` | 10 ms |
| `after_click_delay` | 10 ms |

### Human-like (slow, curved)

| Parameter | Value |
|-----------|-------|
| `motion` | Bezier |
| `speed_factor` | 0.3 |
| `acceleration_profile` | SmoothStep |
| `max_move_duration` | 2000 ms |
| `move_time_per_pixel` | 2000 µs |
| `curve_amplitude` | 60.0 |
| `after_move_delay` | 80 ms |
| `press_release_delay` | 100 ms |
| `after_click_delay` | 150 ms |

### Demonstration / recording (very slow)

| Parameter | Value |
|-----------|-------|
| `motion` | Bezier |
| `speed_factor` | 0.15 |
| `acceleration_profile` | SmoothStep |
| `max_move_duration` | 5000 ms |
| `move_time_per_pixel` | 4000 µs |
| `curve_amplitude` | 80.0 |
| `after_move_delay` | 200 ms |
| `press_release_delay` | 200 ms |
| `after_click_delay` | 300 ms |
