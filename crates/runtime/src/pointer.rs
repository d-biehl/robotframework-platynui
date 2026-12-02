use std::f64::consts::PI;
use std::sync::Arc;
use std::time::{Duration, Instant};

use platynui_core::platform::{
    PlatformError, PointOrigin, PointerAccelerationProfile, PointerButton, PointerDevice, PointerMotionMode,
    ScrollDelta,
};
use platynui_core::types::{Point, Rect, Size};
use thiserror::Error;

#[derive(Clone, Debug, PartialEq)]
pub struct PointerSettings {
    pub double_click_time: Duration,
    pub double_click_size: Size,
    pub default_button: PointerButton,
}

impl Default for PointerSettings {
    fn default() -> Self {
        Self {
            double_click_time: Duration::from_millis(500),
            double_click_size: Size::new(4.0, 4.0),
            default_button: PointerButton::Left,
        }
    }
}

#[must_use]
#[derive(Clone, Debug, PartialEq)]
pub struct PointerProfile {
    pub mode: PointerMotionMode,
    pub steps_per_pixel: f64,
    pub max_move_duration: Duration,
    pub speed_factor: f64,
    pub acceleration_profile: PointerAccelerationProfile,
    pub overshoot_ratio: f64,
    pub overshoot_settle_steps: u32,
    pub curve_amplitude: f64,
    pub jitter_amplitude: f64,
    pub jitter_frequency: f64,
    pub after_move_delay: Duration,
    pub after_input_delay: Duration,
    pub press_release_delay: Duration,
    pub after_click_delay: Duration,
    pub before_next_click_delay: Duration,
    pub multi_click_delay: Duration,
    pub ensure_move_position: bool,
    pub ensure_move_threshold: f64,
    pub ensure_move_timeout: Duration,
    pub scroll_step: ScrollDelta,
    pub scroll_delay: Duration,
    pub move_time_per_pixel: Duration,
    /// How many motion steps at the end of a path move are paced (`0` turns the approach off).
    pub approach_steps: u32,
    /// The minimum time between the paced steps at the end of a path move (`0` turns the
    /// approach off).
    pub approach_interval: Duration,
}

impl PointerProfile {
    pub fn named_default() -> Self {
        Self {
            mode: PointerMotionMode::Linear,
            steps_per_pixel: 1.5,
            max_move_duration: Duration::from_millis(600),
            speed_factor: 1.0,
            acceleration_profile: PointerAccelerationProfile::SmoothStep,
            overshoot_ratio: 0.20,
            overshoot_settle_steps: 3,
            curve_amplitude: 40.0,
            jitter_amplitude: 8.0,
            jitter_frequency: 6.0,
            after_move_delay: Duration::from_millis(40),
            after_input_delay: Duration::from_millis(35),
            press_release_delay: Duration::from_millis(50),
            after_click_delay: Duration::from_millis(80),
            before_next_click_delay: Duration::from_millis(120),
            multi_click_delay: Duration::from_millis(500),
            ensure_move_position: true,
            ensure_move_threshold: 2.0,
            ensure_move_timeout: Duration::from_millis(250),
            scroll_step: ScrollDelta::new(0.0, -120.0),
            scroll_delay: Duration::from_millis(40),
            move_time_per_pixel: Duration::from_micros(800),
            approach_steps: 3,
            approach_interval: Duration::from_millis(20),
        }
    }

    pub fn with_mode(mut self, mode: PointerMotionMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn with_speed_factor(mut self, speed: f64) -> Self {
        self.speed_factor = speed;
        self
    }

    pub fn with_curve_amplitude(mut self, amplitude: f64) -> Self {
        self.curve_amplitude = amplitude;
        self
    }
}

impl Default for PointerProfile {
    fn default() -> Self {
        PointerProfile::named_default()
    }
}

#[must_use]
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PointerOverrides {
    pub origin: Option<PointOrigin>,
    pub motion_mode: Option<PointerMotionMode>,
    pub steps_per_pixel: Option<f64>,
    pub after_move_delay: Option<Duration>,
    pub after_input_delay: Option<Duration>,
    pub press_release_delay: Option<Duration>,
    pub after_click_delay: Option<Duration>,
    pub before_next_click_delay: Option<Duration>,
    pub multi_click_delay: Option<Duration>,
    pub overshoot_ratio: Option<f64>,
    pub overshoot_settle_steps: Option<u32>,
    pub curve_amplitude: Option<f64>,
    pub jitter_amplitude: Option<f64>,
    pub jitter_frequency: Option<f64>,
    pub ensure_move_position: Option<bool>,
    pub ensure_move_threshold: Option<f64>,
    pub ensure_move_timeout: Option<Duration>,
    pub scroll_step: Option<ScrollDelta>,
    pub scroll_delay: Option<Duration>,
    pub max_move_duration: Option<Duration>,
    pub move_time_per_pixel: Option<Duration>,
    pub speed_factor: Option<f64>,
    pub acceleration_profile: Option<PointerAccelerationProfile>,
    pub approach_steps: Option<u32>,
    pub approach_interval: Option<Duration>,
}

impl PointerOverrides {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn origin(mut self, origin: PointOrigin) -> Self {
        self.origin = Some(origin);
        self
    }

    pub fn motion_mode(mut self, mode: PointerMotionMode) -> Self {
        self.motion_mode = Some(mode);
        self
    }

    pub fn steps_per_pixel(mut self, steps: f64) -> Self {
        self.steps_per_pixel = Some(steps);
        self
    }

    pub fn after_move_delay(mut self, delay: Duration) -> Self {
        self.after_move_delay = Some(delay);
        self
    }

    pub fn after_input_delay(mut self, delay: Duration) -> Self {
        self.after_input_delay = Some(delay);
        self
    }

    pub fn press_release_delay(mut self, delay: Duration) -> Self {
        self.press_release_delay = Some(delay);
        self
    }

    pub fn after_click_delay(mut self, delay: Duration) -> Self {
        self.after_click_delay = Some(delay);
        self
    }

    pub fn before_next_click_delay(mut self, delay: Duration) -> Self {
        self.before_next_click_delay = Some(delay);
        self
    }

    pub fn multi_click_delay(mut self, delay: Duration) -> Self {
        self.multi_click_delay = Some(delay);
        self
    }

    pub fn overshoot_ratio(mut self, ratio: f64) -> Self {
        self.overshoot_ratio = Some(ratio);
        self
    }

    pub fn overshoot_settle_steps(mut self, steps: u32) -> Self {
        self.overshoot_settle_steps = Some(steps);
        self
    }

    pub fn curve_amplitude(mut self, amplitude: f64) -> Self {
        self.curve_amplitude = Some(amplitude);
        self
    }

    pub fn jitter_amplitude(mut self, amplitude: f64) -> Self {
        self.jitter_amplitude = Some(amplitude);
        self
    }

    pub fn jitter_frequency(mut self, frequency: f64) -> Self {
        self.jitter_frequency = Some(frequency);
        self
    }

    pub fn ensure_move_position(mut self, ensure: bool) -> Self {
        self.ensure_move_position = Some(ensure);
        self
    }

    pub fn ensure_move_threshold(mut self, threshold: f64) -> Self {
        self.ensure_move_threshold = Some(threshold);
        self
    }

    pub fn ensure_move_timeout(mut self, timeout: Duration) -> Self {
        self.ensure_move_timeout = Some(timeout);
        self
    }

    pub fn scroll_step(mut self, delta: ScrollDelta) -> Self {
        self.scroll_step = Some(delta);
        self
    }

    pub fn scroll_delay(mut self, delay: Duration) -> Self {
        self.scroll_delay = Some(delay);
        self
    }

    pub fn move_duration(mut self, duration: Duration) -> Self {
        self.max_move_duration = Some(duration);
        self
    }

    pub fn move_time_per_pixel(mut self, duration: Duration) -> Self {
        self.move_time_per_pixel = Some(duration);
        self
    }

    pub fn speed_factor(mut self, speed: f64) -> Self {
        self.speed_factor = Some(speed);
        self
    }

    pub fn acceleration_profile(mut self, profile: PointerAccelerationProfile) -> Self {
        self.acceleration_profile = Some(profile);
        self
    }

    pub fn approach_steps(mut self, steps: u32) -> Self {
        self.approach_steps = Some(steps);
        self
    }

    pub fn approach_interval(mut self, interval: Duration) -> Self {
        self.approach_interval = Some(interval);
        self
    }
}

#[derive(Debug, Error)]
pub enum PointerError {
    #[error("{}", crate::runtime::NO_PLATFORM_BACKEND)]
    MissingDevice,
    #[error("pointer action failed: {0}")]
    Platform(#[from] PlatformError),
    #[error("pointer could not reach target {expected:?} (actual {actual:?}, threshold {threshold})")]
    EnsureMove { expected: Point, actual: Point, threshold: f64 },
    #[error("click count must be greater than zero (got {provided})")]
    InvalidClickCount { provided: u32 },
    #[error("internal lock poisoned: another thread panicked while holding the pointer lock")]
    Poisoned,
}

pub(crate) struct PointerEngine<'a> {
    device: Arc<dyn PointerDevice>,
    desktop_bounds: Rect,
    /// The monitors' rectangles in desktop coordinates; empty when the desktop
    /// reports none, and the bounds are then the one area a target may reach.
    monitors: Vec<Rect>,
    settings: PointerSettings,
    profile: PointerProfile,
    last_click: Option<ClickStamp>,
    sleep: &'a (dyn Fn(Duration) + Send + Sync),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClickStamp {
    pub time: Instant,
    pub position: Point,
}

struct EffectiveProfile<'a> {
    profile: &'a PointerProfile,
    overrides: Option<&'a PointerOverrides>,
    settings: &'a PointerSettings,
}

impl<'a> PointerEngine<'a> {
    pub fn new(
        device: Arc<dyn PointerDevice>,
        desktop_bounds: Rect,
        settings: PointerSettings,
        profile: PointerProfile,
        sleep: &'a (dyn Fn(Duration) + Send + Sync),
    ) -> Self {
        Self { device, desktop_bounds, monitors: Vec::new(), settings, profile, last_click: None, sleep }
    }

    pub fn set_settings(&mut self, settings: PointerSettings) {
        self.settings = settings;
        self.last_click = None;
    }

    pub fn set_profile(&mut self, profile: PointerProfile) {
        self.profile = profile;
    }

    /// Set the desktop the pointer moves on: its bounds and its monitors.
    pub fn set_desktop(&mut self, bounds: Rect, monitors: Vec<Rect>) {
        self.desktop_bounds = bounds;
        self.monitors = monitors;
    }

    pub fn default_button(&self) -> PointerButton {
        self.settings.default_button
    }

    fn effective_profile<'b>(&'b self, overrides: Option<&'b PointerOverrides>) -> EffectiveProfile<'b> {
        EffectiveProfile::new(&self.profile, overrides, &self.settings)
    }

    fn resolve_origin(overrides: Option<&PointerOverrides>) -> PointOrigin {
        overrides.and_then(|o| o.origin.clone()).unwrap_or(PointOrigin::Desktop)
    }

    /// Current device position for internal path interpolation and anchoring.
    ///
    /// Backends that cannot observe the physical pointer (the generic-Wayland
    /// EIS/virtual-input path before any injected move) now report the position
    /// as [`PlatformError::CapabilityUnavailable`]; for interpolation we fall
    /// back to the desktop origin, preserving the engine's historical behavior.
    /// The public `Runtime::pointer_position` still surfaces the unavailability
    /// so point-based features (the Inspector live picker) can gate on it.
    fn interpolation_start(&self) -> Result<Point, PointerError> {
        match self.device.position() {
            Ok(point) => Ok(point),
            Err(PlatformError::CapabilityUnavailable { .. }) => Ok(Point::new(0.0, 0.0)),
            Err(err) => Err(err.into()),
        }
    }

    pub fn move_to(&mut self, point: Point, overrides: Option<&PointerOverrides>) -> Result<Point, PointerError> {
        let effective = self.effective_profile(overrides);
        let origin = Self::resolve_origin(overrides);
        let target = Self::resolve_point(point, &origin);
        let target = self.clamp_to_desktop(target);
        let start = self.interpolation_start()?;
        tracing::debug!(
            from_x = start.x(),
            from_y = start.y(),
            to_x = target.x(),
            to_y = target.y(),
            "pointer move_to"
        );
        self.perform_move(start, target, &effective)?;
        self.sleep(effective.after_move_delay());
        if effective.ensure_move_position() {
            self.ensure_position(target, &effective)?;
        }
        Ok(target)
    }

    pub fn click(
        &mut self,
        target: Option<Point>,
        button: Option<PointerButton>,
        overrides: Option<&PointerOverrides>,
    ) -> Result<(), PointerError> {
        self.multi_click(target, button, 1, overrides)
    }

    pub fn multi_click(
        &mut self,
        target: Option<Point>,
        button: Option<PointerButton>,
        clicks: u32,
        overrides: Option<&PointerOverrides>,
    ) -> Result<(), PointerError> {
        if clicks == 0 {
            return Err(PointerError::InvalidClickCount { provided: clicks });
        }

        let target_button = button.unwrap_or(self.settings.default_button);
        tracing::debug!(button = ?target_button, clicks, target = ?target, "pointer click");
        // Determine anchor: move if a target is provided, otherwise use current device position.
        let anchor =
            if let Some(point) = target { self.move_to(point, overrides)? } else { self.interpolation_start()? };
        let (press_release_delay, after_click_delay, after_input_delay, multi_click_delay, before_next_click_delay) = {
            let effective = self.effective_profile(overrides);
            (
                effective.press_release_delay(),
                effective.after_click_delay(),
                effective.after_input_delay(),
                effective.multi_click_delay(),
                effective.before_next_click_delay(),
            )
        };

        self.enforce_inter_click_delay(multi_click_delay, before_next_click_delay, after_click_delay, anchor);

        let inter_between_clicks = if clicks > 1 && !self.settings.double_click_time.is_zero() {
            self.settings.double_click_time / 2
        } else {
            Duration::ZERO
        };

        for index in 0..clicks {
            self.device.press(target_button)?;
            self.sleep(press_release_delay);
            self.device.release(target_button)?;

            let is_last = index + 1 == clicks;
            if !is_last && !inter_between_clicks.is_zero() {
                self.sleep(inter_between_clicks);
            }
        }

        self.sleep(after_click_delay);
        self.sleep(after_input_delay);

        self.last_click = Some(ClickStamp { time: Instant::now(), position: anchor });

        Ok(())
    }

    pub fn press(&mut self, button: PointerButton, overrides: Option<&PointerOverrides>) -> Result<(), PointerError> {
        let effective = self.effective_profile(overrides);
        self.device.press(button)?;
        self.sleep(effective.press_release_delay());
        self.sleep(effective.after_input_delay());
        Ok(())
    }

    pub fn release(&mut self, button: PointerButton, overrides: Option<&PointerOverrides>) -> Result<(), PointerError> {
        let effective = self.effective_profile(overrides);
        self.device.release(button)?;
        self.sleep(effective.press_release_delay());
        self.sleep(effective.after_input_delay());
        Ok(())
    }

    pub fn scroll(&mut self, delta: ScrollDelta, overrides: Option<&PointerOverrides>) -> Result<(), PointerError> {
        if delta.horizontal == 0.0 && delta.vertical == 0.0 {
            return Ok(());
        }

        tracing::debug!(horizontal = delta.horizontal, vertical = delta.vertical, "pointer scroll");
        let effective = self.effective_profile(overrides);
        let step = effective.scroll_step();
        let steps = scroll_steps(delta, step).max(1);
        let mut emitted_x = 0.0;
        let mut emitted_y = 0.0;
        for index in 1..=steps {
            // Step counts stay far below 2^52, so the conversions to f64 are exact.
            #[allow(clippy::cast_precision_loss)]
            let fraction = index as f64 / steps as f64;
            let target_x = delta.horizontal * fraction;
            let target_y = delta.vertical * fraction;
            let step_delta = ScrollDelta::new(target_x - emitted_x, target_y - emitted_y);
            emitted_x = target_x;
            emitted_y = target_y;
            self.device.scroll(step_delta)?;
            self.sleep(effective.scroll_delay());
        }
        self.sleep(effective.after_input_delay());
        Ok(())
    }

    pub fn drag(
        &mut self,
        start: Point,
        end: Point,
        button: Option<PointerButton>,
        overrides: Option<&PointerOverrides>,
    ) -> Result<(), PointerError> {
        let effective = self.effective_profile(overrides);
        let origin = Self::resolve_origin(overrides);
        let active_button = button.unwrap_or(self.settings.default_button);
        let start_target = self.clamp_to_desktop(Self::resolve_point(start, &origin));
        let end_target = self.clamp_to_desktop(Self::resolve_point(end, &origin));
        tracing::debug!(
            button = ?active_button,
            start_x = start_target.x(), start_y = start_target.y(),
            end_x = end_target.x(), end_y = end_target.y(),
            "pointer drag",
        );

        let current = self.interpolation_start()?;
        self.perform_move(current, start_target, &effective)?;
        self.sleep(effective.after_move_delay());
        if effective.ensure_move_position() {
            self.ensure_position(start_target, &effective)?;
        }

        self.device.press(active_button)?;
        self.sleep(effective.after_input_delay());

        let current = self.interpolation_start()?;
        self.perform_move(current, end_target, &effective)?;
        self.sleep(effective.after_move_delay());
        if effective.ensure_move_position() {
            self.ensure_position(end_target, &effective)?;
        }

        self.device.release(active_button)?;
        self.sleep(effective.after_input_delay());
        self.sleep(effective.after_click_delay());
        Ok(())
    }

    fn resolve_point(point: Point, origin: &PointOrigin) -> Point {
        match origin {
            PointOrigin::Desktop => point,
            PointOrigin::Bounds(rect) => Point::new(rect.x() + point.x(), rect.y() + point.y()),
            PointOrigin::Absolute(anchor) => Point::new(anchor.x() + point.x(), anchor.y() + point.y()),
        }
    }

    /// `point` moved to the nearest point on a monitor (design D1), with a warning when it moves.
    fn clamp_to_desktop(&self, point: Point) -> Point {
        let clamped = nearest_on_monitors(point, &self.monitors, self.desktop_bounds);
        if clamped != point {
            tracing::warn!(
                requested_x = point.x(),
                requested_y = point.y(),
                x = clamped.x(),
                y = clamped.y(),
                "pointer target is on no monitor; the pointer moves to the nearest point on one instead"
            );
        }
        clamped
    }

    fn perform_move(&self, start: Point, target: Point, effective: &EffectiveProfile) -> Result<(), PointerError> {
        let profile = effective.profile();
        let distance = distance(start, target);
        let total_duration = Self::desired_move_duration(distance, effective);

        if matches!(profile.mode, PointerMotionMode::Direct) {
            let start = Instant::now();
            self.device.move_to(target)?;
            if !total_duration.is_zero() {
                let elapsed = start.elapsed();
                if total_duration > elapsed {
                    self.sleep(total_duration.checked_sub(elapsed).unwrap());
                }
            }
            return Ok(());
        }

        let path = route_on_monitors(start, generate_path(start, target, &profile), &self.monitors);
        if path.is_empty() {
            return Ok(());
        }
        let acceleration = effective.acceleration_profile();

        // The paced approach (design D1–D3): the path's last distinct pixels go out at least an
        // interval apart, so a toolkit that merges motion per frame still sees the pointer move
        // over the target; the rest of the path goes first, in the duration left over.
        let paced = split_approach(&path, start, target, effective.approach_steps()).and_then(|(body_len, tail)| {
            effective.approach_timing(total_duration, tail.len()).map(|timing| (body_len, tail, timing))
        });
        let Some((body_len, tail, (body_duration, interval))) = paced else {
            return self.send_path(&path, total_duration, acceleration);
        };

        self.send_path(&path[..body_len], body_duration, acceleration)?;
        let mut last_motion = Instant::now();
        for point in tail {
            let since = last_motion.elapsed();
            if interval > since {
                self.sleep(interval.checked_sub(since).unwrap());
            }
            self.device.move_to(point)?;
            last_motion = Instant::now();
        }
        Ok(())
    }

    /// Sends `path` on the eased schedule over `duration`: all at once when it is zero, and only
    /// the wait when the path is empty.
    fn send_path(
        &self,
        path: &[Point],
        duration: Duration,
        acceleration: PointerAccelerationProfile,
    ) -> Result<(), PointerError> {
        if duration.is_zero() {
            for point in path {
                self.device.move_to(*point)?;
            }
            return Ok(());
        }
        if path.is_empty() {
            self.sleep(duration);
            return Ok(());
        }

        let steps = path.len();
        let start_time = Instant::now();
        for (index, point) in path.iter().enumerate() {
            self.device.move_to(*point)?;
            let fraction = easing_fraction(acceleration, index, steps);
            let desired = duration.mul_f64(fraction);
            let elapsed = start_time.elapsed();
            if desired > elapsed {
                self.sleep(desired.checked_sub(elapsed).unwrap());
            }
        }
        Ok(())
    }

    fn desired_move_duration(distance: f64, effective: &EffectiveProfile) -> Duration {
        if distance <= f64::EPSILON {
            return Duration::ZERO;
        }

        let per_pixel = effective.move_time_per_pixel();
        let base = if per_pixel.is_zero() {
            Duration::ZERO
        } else {
            let speed = if effective.speed_factor() > 0.0 { effective.speed_factor() } else { 1.0 };
            let adjusted_distance = distance / speed;
            Duration::from_secs_f64(per_pixel.as_secs_f64() * adjusted_distance)
        };

        let max = effective.max_move_duration();
        if max.is_zero() {
            base
        } else if base.is_zero() {
            max
        } else {
            base.min(max)
        }
    }

    fn ensure_position(&self, target: Point, effective: &EffectiveProfile) -> Result<(), PointerError> {
        let threshold = effective.ensure_move_threshold();
        if threshold <= 0.0 {
            return Ok(());
        }
        let deadline = Instant::now() + effective.ensure_move_timeout();
        loop {
            let actual = self.interpolation_start()?;
            if distance(actual, target) <= threshold {
                return Ok(());
            }
            if Instant::now() >= deadline {
                tracing::warn!(
                    expected_x = target.x(),
                    expected_y = target.y(),
                    actual_x = actual.x(),
                    actual_y = actual.y(),
                    threshold,
                    "pointer ensure_position failed — target not reached",
                );
                return Err(PointerError::EnsureMove { expected: target, actual, threshold });
            }
            self.device.move_to(target)?;
            self.sleep(Duration::from_millis(5));
        }
    }

    fn sleep(&self, duration: Duration) {
        if duration.is_zero() {
            return;
        }
        (self.sleep)(duration);
    }

    fn enforce_inter_click_delay(
        &mut self,
        multi_click_delay: Duration,
        before_next_click_delay: Duration,
        after_click_delay: Duration,
        target: Point,
    ) {
        if let Some(stamp) = self.last_click {
            if !self.is_within_double_click_bounds(stamp.position, target) {
                self.last_click = None;
                return;
            }

            let elapsed = stamp.time.elapsed();
            if !multi_click_delay.is_zero() && elapsed > multi_click_delay {
                self.last_click = None;
                return;
            }

            let target_wait = if before_next_click_delay.is_zero() {
                after_click_delay
            } else if self.settings.double_click_time.is_zero() {
                before_next_click_delay
            } else {
                before_next_click_delay.min(self.settings.double_click_time / 2)
            };

            if !target_wait.is_zero() && elapsed < target_wait {
                self.sleep(target_wait.checked_sub(elapsed).unwrap());
            }
        }
    }

    fn is_within_double_click_bounds(&self, anchor: Point, point: Point) -> bool {
        let size = self.settings.double_click_size;
        if size.is_empty() {
            return true;
        }

        let half_width = (size.width() / 2.0).max(0.0);
        let half_height = (size.height() / 2.0).max(0.0);
        let within_width = half_width <= 0.0 || (point.x() - anchor.x()).abs() <= half_width;
        let within_height = half_height <= 0.0 || (point.y() - anchor.y()).abs() <= half_height;
        within_width && within_height
    }
}

impl<'a> EffectiveProfile<'a> {
    fn new(
        profile: &'a PointerProfile,
        overrides: Option<&'a PointerOverrides>,
        settings: &'a PointerSettings,
    ) -> Self {
        Self { profile, overrides, settings }
    }

    fn profile(&self) -> PointerProfile {
        let mut profile = self.profile.clone();
        if let Some(overrides) = self.overrides {
            if let Some(mode) = overrides.motion_mode {
                profile.mode = mode;
            }
            if let Some(steps) = overrides.steps_per_pixel {
                profile.steps_per_pixel = steps;
            }
            if let Some(ratio) = overrides.overshoot_ratio {
                profile.overshoot_ratio = ratio;
            }
            if let Some(steps) = overrides.overshoot_settle_steps {
                profile.overshoot_settle_steps = steps;
            }
            if let Some(amplitude) = overrides.curve_amplitude {
                profile.curve_amplitude = amplitude;
            }
            if let Some(amplitude) = overrides.jitter_amplitude {
                profile.jitter_amplitude = amplitude;
            }
            if let Some(frequency) = overrides.jitter_frequency {
                profile.jitter_frequency = frequency;
            }
            if let Some(flag) = overrides.ensure_move_position {
                profile.ensure_move_position = flag;
            }
            if let Some(threshold) = overrides.ensure_move_threshold {
                profile.ensure_move_threshold = threshold;
            }
            if let Some(timeout) = overrides.ensure_move_timeout {
                profile.ensure_move_timeout = timeout;
            }
            if let Some(delta) = overrides.scroll_step {
                profile.scroll_step = delta;
            }
            if let Some(delay) = overrides.scroll_delay {
                profile.scroll_delay = delay;
            }
            if let Some(duration) = overrides.max_move_duration {
                profile.max_move_duration = duration;
            }
            if let Some(duration) = overrides.move_time_per_pixel {
                profile.move_time_per_pixel = duration;
            }
            if let Some(speed) = overrides.speed_factor {
                profile.speed_factor = speed;
            }
            if let Some(accel) = overrides.acceleration_profile {
                profile.acceleration_profile = accel;
            }
            if let Some(delay) = overrides.after_move_delay {
                profile.after_move_delay = delay;
            }
            if let Some(delay) = overrides.after_input_delay {
                profile.after_input_delay = delay;
            }
            if let Some(delay) = overrides.press_release_delay {
                profile.press_release_delay = delay;
            }
            if let Some(delay) = overrides.after_click_delay {
                profile.after_click_delay = delay;
            }
            if let Some(delay) = overrides.before_next_click_delay {
                profile.before_next_click_delay = delay;
            }
            if let Some(delay) = overrides.multi_click_delay {
                profile.multi_click_delay = delay;
            }
            if let Some(steps) = overrides.approach_steps {
                profile.approach_steps = steps;
            }
            if let Some(interval) = overrides.approach_interval {
                profile.approach_interval = interval;
            }
        }
        profile
    }

    fn after_move_delay(&self) -> Duration {
        self.overrides.and_then(|o| o.after_move_delay).unwrap_or(self.profile.after_move_delay)
    }

    fn after_input_delay(&self) -> Duration {
        self.overrides.and_then(|o| o.after_input_delay).unwrap_or(self.profile.after_input_delay)
    }

    fn press_release_delay(&self) -> Duration {
        self.overrides.and_then(|o| o.press_release_delay).unwrap_or(self.profile.press_release_delay)
    }

    fn after_click_delay(&self) -> Duration {
        self.overrides.and_then(|o| o.after_click_delay).unwrap_or(self.profile.after_click_delay)
    }

    fn before_next_click_delay(&self) -> Duration {
        self.overrides.and_then(|o| o.before_next_click_delay).unwrap_or(self.profile.before_next_click_delay)
    }

    fn multi_click_delay(&self) -> Duration {
        let mut delay = self.overrides.and_then(|o| o.multi_click_delay).unwrap_or(self.profile.multi_click_delay);
        if !self.settings.double_click_time.is_zero() && !delay.is_zero() {
            delay = delay.min(self.settings.double_click_time);
        }
        delay
    }

    fn ensure_move_position(&self) -> bool {
        self.overrides.and_then(|o| o.ensure_move_position).unwrap_or(self.profile.ensure_move_position)
    }

    fn ensure_move_threshold(&self) -> f64 {
        self.overrides.and_then(|o| o.ensure_move_threshold).unwrap_or(self.profile.ensure_move_threshold)
    }

    fn ensure_move_timeout(&self) -> Duration {
        self.overrides.and_then(|o| o.ensure_move_timeout).unwrap_or(self.profile.ensure_move_timeout)
    }

    fn max_move_duration(&self) -> Duration {
        self.overrides.and_then(|o| o.max_move_duration).unwrap_or(self.profile.max_move_duration)
    }

    fn move_time_per_pixel(&self) -> Duration {
        self.overrides.and_then(|o| o.move_time_per_pixel).unwrap_or(self.profile.move_time_per_pixel)
    }

    fn speed_factor(&self) -> f64 {
        self.overrides.and_then(|o| o.speed_factor).unwrap_or(self.profile.speed_factor)
    }

    fn acceleration_profile(&self) -> PointerAccelerationProfile {
        self.overrides.and_then(|o| o.acceleration_profile).unwrap_or(self.profile.acceleration_profile)
    }

    fn scroll_step(&self) -> ScrollDelta {
        self.overrides.and_then(|o| o.scroll_step).unwrap_or(self.profile.scroll_step)
    }

    fn scroll_delay(&self) -> Duration {
        self.overrides.and_then(|o| o.scroll_delay).unwrap_or(self.profile.scroll_delay)
    }

    fn approach_steps(&self) -> u32 {
        self.overrides.and_then(|o| o.approach_steps).unwrap_or(self.profile.approach_steps)
    }

    fn approach_interval(&self) -> Duration {
        self.overrides.and_then(|o| o.approach_interval).unwrap_or(self.profile.approach_interval)
    }

    /// When the paced approach of a move whose path takes `path_duration` and whose tail has
    /// `steps` points starts, and how far apart its steps are: the duration left for the path
    /// before the tail, and the interval (design D3). `None` when the approach is off — no
    /// interval, or a profile that asks for zero move time.
    fn approach_timing(&self, path_duration: Duration, steps: usize) -> Option<(Duration, Duration)> {
        let interval = self.approach_interval();
        let zero_move_time = self.move_time_per_pixel().is_zero() && self.max_move_duration().is_zero();
        if interval.is_zero() || zero_move_time || steps == 0 {
            return None;
        }
        let steps = u32::try_from(steps).unwrap_or(u32::MAX);
        let mut total = path_duration.max(interval.saturating_mul(steps));
        let cap = self.max_move_duration();
        if !cap.is_zero() {
            total = total.min(cap);
        }
        let interval = interval.min(total / steps);
        Some((total.saturating_sub(interval.saturating_mul(steps)), interval))
    }
}

/// The whole pixel a point falls on — what X11 and Windows deliver; two points on the same pixel
/// are one motion there.
fn whole_pixel(point: Point) -> (i64, i64) {
    // Screen coordinates stay far inside i64; the saturating conversion is the intended rounding.
    #[allow(clippy::cast_possible_truncation)]
    (point.x().round() as i64, point.y().round() as i64)
}

/// Splits a path into the part sent at path speed and the paced approach at its end (design D1,
/// D2): walking back from the target, up to `steps` points that each lie on another pixel than
/// the approach point after them, stopping at a point still on the start's pixel. Points that share
/// a pixel with the approach point after them are dropped. The last approach point is `target`
/// itself, so the move ends exactly there even where a path's own last point carries a rounding
/// residue. Returns how many leading points form the fast part, and the approach points in order —
/// `None` when there is nothing to approach (no steps, or the target is on the start's pixel).
fn split_approach(path: &[Point], start: Point, target: Point, steps: u32) -> Option<(usize, Vec<Point>)> {
    let steps = usize::try_from(steps).unwrap_or(usize::MAX);
    let start_pixel = whole_pixel(start);
    if steps == 0 || path.is_empty() || whole_pixel(target) == start_pixel {
        return None;
    }

    let mut tail = vec![target];
    let mut last_pixel = whole_pixel(target);
    let mut body_len = 0;
    for index in (0..path.len() - 1).rev() {
        let pixel = whole_pixel(path[index]);
        if pixel == last_pixel {
            continue;
        }
        if tail.len() == steps || pixel == start_pixel {
            body_len = index + 1;
            break;
        }
        tail.push(path[index]);
        last_pixel = pixel;
    }
    tail.reverse();
    Some((body_len, tail))
}

/// The nearest point to `point` on a pixel of `rect`. A rectangle covers its left and top edge,
/// but its right and bottom edge belong to whatever lies beyond: a 960-wide monitor at x 0 shows
/// the columns 0 to 959. So the last column and row a point can reach are one pixel inside the
/// right and bottom edge (a rectangle narrower than a pixel keeps its left or top edge).
fn nearest_in(point: Point, rect: Rect) -> Point {
    let last_x = (rect.right() - 1.0).max(rect.x());
    let last_y = (rect.bottom() - 1.0).max(rect.y());
    Point::new(point.x().clamp(rect.x(), last_x), point.y().clamp(rect.y(), last_y))
}

/// Whether `point` lies on `rect`, edges included.
fn lies_on(point: Point, rect: &Rect) -> bool {
    point.x() >= rect.x() && point.x() <= rect.right() && point.y() >= rect.y() && point.y() <= rect.bottom()
}

/// What two monitors share, edges included: an edge, a corner, or the area they overlap;
/// `None` when they do not touch.
fn shared_part(a: &Rect, b: &Rect) -> Option<Rect> {
    let left = a.x().max(b.x());
    let top = a.y().max(b.y());
    let right = a.right().min(b.right());
    let bottom = a.bottom().min(b.bottom());
    (left <= right && top <= bottom).then(|| Rect::new(left, top, right - left, bottom - top))
}

/// The nearest point to `point` on a pixel of one of `monitors` (see [`nearest_in`]), the first
/// listed on a tie (design D1); with no monitors, the nearest point on a pixel of `bounds`.
fn nearest_on_monitors(point: Point, monitors: &[Rect], bounds: Rect) -> Point {
    monitors
        .iter()
        .map(|monitor| nearest_in(point, *monitor))
        .min_by(|a, b| distance(point, *a).total_cmp(&distance(point, *b)))
        .unwrap_or_else(|| nearest_in(point, bounds))
}

/// `path`, which leads away from `start`, with every stretch through an area no monitor covers
/// replaced by a detour over the monitors (design D2). A stretch runs from the last position on a
/// monitor to the next one on a monitor; one between monitors that do not touch, or one before the
/// path first reaches a monitor, stays as it is.
fn route_on_monitors(start: Point, path: Vec<Point>, monitors: &[Rect]) -> Vec<Point> {
    let on_a_monitor = |point: Point| monitors.iter().any(|monitor| lies_on(point, monitor));
    if monitors.is_empty() || path.iter().all(|point| on_a_monitor(*point)) {
        return path;
    }
    let step = std::iter::once(start)
        .chain(path.iter().copied())
        .collect::<Vec<_>>()
        .windows(2)
        .map(|pair| distance(pair[0], pair[1]))
        .fold(0.0, f64::max);

    let mut routed = Vec::with_capacity(path.len());
    let mut stretch = Vec::new();
    let mut last_on = on_a_monitor(start).then_some(start);
    for point in path {
        if !on_a_monitor(point) {
            stretch.push(point);
            continue;
        }
        let detour = if stretch.is_empty() {
            None
        } else {
            last_on.and_then(|exit| detour(exit, &stretch, point, monitors, step))
        };
        if let Some(detour) = detour {
            routed.extend(detour);
        } else {
            routed.append(&mut stretch);
            routed.push(point);
        }
        stretch.clear();
        last_on = Some(point);
    }
    routed.append(&mut stretch);
    routed
}

/// The positions that replace `stretch`, which leaves the monitors after `exit` and reaches them
/// again at `entry`, ending with `entry`; `None` when the two monitors do not touch. Back on the
/// monitor it left, the detour is the straight line, which stays on that monitor; onto another
/// monitor it runs over the point of their shared edge nearest to the stretch. No step is longer
/// than `step`.
fn detour(exit: Point, stretch: &[Point], entry: Point, monitors: &[Rect], step: f64) -> Option<Vec<Point>> {
    let left: Vec<&Rect> = monitors.iter().filter(|monitor| lies_on(exit, monitor)).collect();
    let reached: Vec<&Rect> = monitors.iter().filter(|monitor| lies_on(entry, monitor)).collect();

    let mut corners = Vec::with_capacity(2);
    if !left.iter().any(|a| reached.iter().any(|b| std::ptr::eq(*a, *b))) {
        let shared = left.iter().find_map(|a| reached.iter().find_map(|b| shared_part(a, b)))?;
        let via = std::iter::once(exit)
            .chain(stretch.iter().copied())
            .chain(std::iter::once(entry))
            .map(|point| (point, nearest_in(point, shared)))
            .min_by(|(p, a), (q, b)| distance(*p, *a).total_cmp(&distance(*q, *b)))
            .map(|(_, nearest)| nearest)?;
        corners.push(via);
    }
    corners.push(entry);

    let mut points = Vec::new();
    let mut from = exit;
    for corner in corners {
        points.extend(steps_between(from, corner, step));
        from = corner;
    }
    if points.last() != Some(&entry) {
        points.push(entry);
    }
    Some(points)
}

/// The positions after `from` up to and including `to` on the straight line between them, none
/// farther apart than `step`; none when the two coincide.
fn steps_between(from: Point, to: Point, step: f64) -> Vec<Point> {
    let length = distance(from, to);
    if length <= f64::EPSILON {
        return Vec::new();
    }
    // A detour across a desktop has far fewer steps than 2^52; the ceiling is non-negative.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let count = if step > f64::EPSILON { (length / step).ceil().max(1.0) as usize } else { 1 };
    (1..count)
        .map(|index| {
            // Step counts stay far below 2^52, so the conversions to f64 are exact.
            #[allow(clippy::cast_precision_loss)]
            let t = index as f64 / count as f64;
            Point::new(from.x() + (to.x() - from.x()) * t, from.y() + (to.y() - from.y()) * t)
        })
        .chain(std::iter::once(to))
        .collect()
}

fn generate_path(start: Point, target: Point, profile: &PointerProfile) -> Vec<Point> {
    let distance = distance(start, target);
    if distance <= f64::EPSILON {
        return vec![target];
    }

    let steps_per_pixel = profile.steps_per_pixel.max(1.0);
    // Rounded-up, non-negative step count; the saturating float-to-int conversion is intended.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let mut steps = (distance * steps_per_pixel).ceil() as usize;
    if steps == 0 {
        steps = 1;
    }

    match profile.mode {
        PointerMotionMode::Linear | PointerMotionMode::Direct => generate_linear_path(start, target, steps),
        PointerMotionMode::Bezier => generate_bezier_path(start, target, steps, profile.curve_amplitude),
        PointerMotionMode::Overshoot => generate_overshoot_path(start, target, steps, profile),
        PointerMotionMode::Jitter => {
            generate_jitter_path(start, target, steps, profile.jitter_amplitude, profile.jitter_frequency)
        }
    }
}

fn generate_linear_path(start: Point, target: Point, steps: usize) -> Vec<Point> {
    let mut path = Vec::with_capacity(steps);
    for index in 1..=steps {
        // Step counts stay far below 2^52, so the conversions to f64 are exact.
        #[allow(clippy::cast_precision_loss)]
        let t = index as f64 / steps as f64;
        let x = start.x() + (target.x() - start.x()) * t;
        let y = start.y() + (target.y() - start.y()) * t;
        path.push(Point::new(x, y));
    }
    path
}

fn generate_bezier_path(start: Point, target: Point, steps: usize, amplitude: f64) -> Vec<Point> {
    let direction = direction_vector(start, target);
    let perpendicular = (-direction.1, direction.0);
    let mid_x = f64::midpoint(start.x(), target.x()) + perpendicular.0 * amplitude;
    let mid_y = f64::midpoint(start.y(), target.y()) + perpendicular.1 * amplitude;
    let control = Point::new(mid_x, mid_y);

    let mut path = Vec::with_capacity(steps);
    for index in 1..=steps {
        // Step counts stay far below 2^52, so the conversions to f64 are exact.
        #[allow(clippy::cast_precision_loss)]
        let t = index as f64 / steps as f64;
        let one_minus_t = 1.0 - t;
        let x = one_minus_t * one_minus_t * start.x() + 2.0 * one_minus_t * t * control.x() + t * t * target.x();
        let y = one_minus_t * one_minus_t * start.y() + 2.0 * one_minus_t * t * control.y() + t * t * target.y();
        path.push(Point::new(x, y));
    }
    path
}

fn generate_overshoot_path(start: Point, target: Point, steps: usize, profile: &PointerProfile) -> Vec<Point> {
    let distance = distance(start, target);
    let direction = direction_vector(start, target);
    let overshoot_dist = distance * profile.overshoot_ratio;
    let overshoot_point =
        Point::new(target.x() + direction.0 * overshoot_dist, target.y() + direction.1 * overshoot_dist);

    let mut path = generate_linear_path(start, overshoot_point, steps);
    let settle_steps = profile.overshoot_settle_steps.max(1) as usize;
    path.extend(generate_linear_path(overshoot_point, target, settle_steps));
    path
}

fn generate_jitter_path(start: Point, target: Point, steps: usize, amplitude: f64, frequency: f64) -> Vec<Point> {
    let direction = direction_vector(start, target);
    let perpendicular = (-direction.1, direction.0);
    // Frequency controls how many full sine-wave cycles occur along the path.
    // An envelope (sin of π·t) tapers the wobble to zero at start and end so the
    // pointer departs and arrives cleanly.
    let cycles = frequency.max(0.5);
    let mut path = Vec::with_capacity(steps);
    for index in 1..=steps {
        // Step counts stay far below 2^52, so the conversions to f64 are exact.
        #[allow(clippy::cast_precision_loss)]
        let t = index as f64 / steps as f64;
        let base_x = start.x() + (target.x() - start.x()) * t;
        let base_y = start.y() + (target.y() - start.y()) * t;
        let envelope = (t * PI).sin();
        let jitter = (t * cycles * 2.0 * PI).sin() * amplitude * envelope;
        let x = base_x + perpendicular.0 * jitter;
        let y = base_y + perpendicular.1 * jitter;
        path.push(Point::new(x, y));
    }
    path
}

fn easing_fraction(acceleration: PointerAccelerationProfile, step_index: usize, steps: usize) -> f64 {
    if steps == 0 {
        return 1.0;
    }
    // Step counts stay far below 2^52, so the conversions to f64 are exact.
    #[allow(clippy::cast_precision_loss)]
    let t = ((step_index + 1) as f64 / steps as f64).clamp(0.0, 1.0);
    match acceleration {
        PointerAccelerationProfile::Constant => t,
        PointerAccelerationProfile::EaseIn => t * t,
        PointerAccelerationProfile::EaseOut => {
            let inverse = 1.0 - t;
            1.0 - inverse * inverse
        }
        PointerAccelerationProfile::SmoothStep => t * t * (3.0 - 2.0 * t),
    }
}

fn distance(a: Point, b: Point) -> f64 {
    (b.x() - a.x()).hypot(b.y() - a.y())
}

fn direction_vector(start: Point, target: Point) -> (f64, f64) {
    let dx = target.x() - start.x();
    let dy = target.y() - start.y();
    let length = (dx * dx + dy * dy).sqrt();
    if length <= f64::EPSILON { (0.0, 0.0) } else { (dx / length, dy / length) }
}

/// One mouse-wheel notch in scroll-delta units (Win32 `WHEEL_DELTA` / Wayland `axis_value120`).
/// Used as the fallback per-step size for an axis whose `scroll_step` component is zero.
const WHEEL_NOTCH_UNITS: f64 = 120.0;

fn scroll_steps(delta: ScrollDelta, step: ScrollDelta) -> usize {
    let horizontal_steps = component_steps(delta.horizontal, step.horizontal);
    let vertical_steps = component_steps(delta.vertical, step.vertical);
    horizontal_steps.max(vertical_steps)
}

// `ceil()` of an absolute value is a non-negative step count; the saturating float-to-int
// conversion is intended.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn component_steps(value: f64, base: f64) -> usize {
    if value == 0.0 {
        0
    } else if base.abs() < f64::EPSILON {
        // No per-step size configured for this axis — `scroll_step`'s horizontal component defaults
        // to 0. Chunk by one wheel notch per step (not 1-unit micro-steps, which would emit hundreds
        // of sub-notch events that a wheel device rounds to zero and never actually scroll).
        (value / WHEEL_NOTCH_UNITS).abs().ceil() as usize
    } else {
        (value / base).abs().ceil() as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::{ClickStamp, PointerOverrides, PointerProfile, PointerSettings};
    use platynui_core::types::{Rect, Size};
    use platynui_platform_mock::{PointerLogEntry, create_mock_bundle, reset_pointer_state, take_pointer_log};
    use rstest::rstest;
    use serial_test::serial;
    use std::sync::Arc;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    #[derive(Clone, Debug, PartialEq)]
    enum Action {
        Move(Point),
        Press(PointerButton),
        Release(PointerButton),
        Scroll(ScrollDelta),
    }

    struct RecordingPointer {
        moves: AtomicUsize,
        position: Mutex<Point>,
        log: Mutex<Vec<Action>>,
    }

    impl RecordingPointer {
        fn new() -> Self {
            Self { moves: AtomicUsize::new(0), position: Mutex::new(Point::new(0.0, 0.0)), log: Mutex::new(Vec::new()) }
        }

        fn take_log(&self) -> Vec<Action> {
            let mut log = self.log.lock().unwrap();
            let entries = log.clone();
            log.clear();
            entries
        }
    }

    impl PointerDevice for RecordingPointer {
        fn position(&self) -> Result<Point, PlatformError> {
            Ok(*self.position.lock().unwrap())
        }

        fn move_to(&self, point: Point) -> Result<(), PlatformError> {
            self.moves.fetch_add(1, Ordering::SeqCst);
            *self.position.lock().unwrap() = point;
            self.log.lock().unwrap().push(Action::Move(point));
            Ok(())
        }

        fn press(&self, button: PointerButton) -> Result<(), PlatformError> {
            self.log.lock().unwrap().push(Action::Press(button));
            Ok(())
        }

        fn release(&self, button: PointerButton) -> Result<(), PlatformError> {
            self.log.lock().unwrap().push(Action::Release(button));
            Ok(())
        }

        fn scroll(&self, delta: ScrollDelta) -> Result<(), PlatformError> {
            self.log.lock().unwrap().push(Action::Scroll(delta));
            Ok(())
        }
    }

    fn noop_sleep(_: Duration) {}

    #[rstest]
    fn linear_move_generates_steps() {
        let device = Arc::new(RecordingPointer::new());
        let settings = PointerSettings::default();
        let mut profile = PointerProfile::named_default();
        profile.after_move_delay = Duration::ZERO;
        profile.ensure_move_position = false;
        profile.acceleration_profile = PointerAccelerationProfile::Constant;
        let mut engine =
            PointerEngine::new(device.clone(), Rect::new(0.0, 0.0, 100.0, 100.0), settings, profile, &noop_sleep);

        engine.move_to(Point::new(10.0, 0.0), None).unwrap();
        assert!(device.moves.load(Ordering::SeqCst) >= 1);
    }

    #[rstest]
    fn a_target_on_no_monitor_is_clamped_with_a_warning() {
        let device = Arc::new(RecordingPointer::new());
        let mut profile = PointerProfile::named_default();
        profile.after_move_delay = Duration::ZERO;
        profile.ensure_move_position = false;
        profile.acceleration_profile = PointerAccelerationProfile::Constant;
        let mut engine = PointerEngine::new(
            device,
            Rect::new(0.0, 0.0, 100.0, 100.0),
            PointerSettings::default(),
            profile,
            &noop_sleep,
        );

        let (reached, log) = crate::test_support::logged(|| engine.move_to(Point::new(150.0, -20.0), None));
        assert_eq!(reached.unwrap(), Point::new(99.0, 0.0));
        let warnings = crate::test_support::records(&log, "WARN");
        assert_eq!(warnings.len(), 1, "{log}");
        for expected in ["requested_x=150", "requested_y=-20", "x=99", "y=0", "on no monitor"] {
            assert!(warnings[0].contains(expected), "missing {expected}: {log}");
        }

        let (_, log) = crate::test_support::logged(|| engine.move_to(Point::new(50.0, 50.0), None));
        assert!(crate::test_support::records(&log, "WARN").is_empty(), "a target inside is not reported: {log}");
    }

    // ── Spec: *A pointer target lands on a monitor* and *A path move stays on
    //    the monitors* ────────────────────────────────────────────────────

    /// The mock desktop's monitors: left, centre and right, with gaps inside
    /// their bounding rectangle.
    fn mock_monitors() -> Vec<Rect> {
        vec![
            Rect::new(-2160.0, -840.0, 2160.0, 3840.0),
            Rect::new(0.0, 0.0, 3840.0, 2160.0),
            Rect::new(3840.0, 540.0, 1920.0, 1080.0),
        ]
    }

    fn union_of(monitors: &[Rect]) -> Rect {
        monitors.iter().copied().reduce(|a, b| a.union(&b)).expect("at least one monitor")
    }

    fn on_a_monitor(point: Point, monitors: &[Rect]) -> bool {
        monitors.iter().any(|m| {
            point.x() >= m.x() - 1e-9
                && point.x() <= m.right() + 1e-9
                && point.y() >= m.y() - 1e-9
                && point.y() <= m.bottom() + 1e-9
        })
    }

    fn longest_step(from: Point, path: &[Point]) -> f64 {
        std::iter::once(from)
            .chain(path.iter().copied())
            .collect::<Vec<_>>()
            .windows(2)
            .map(|w| distance(w[0], w[1]))
            .fold(0.0, f64::max)
    }

    /// The positions a linear move from `from` to `to` sends on a desktop with
    /// `monitors` (none: a desktop without gaps over their union).
    fn positions(monitors: &[Rect], bounds: Rect, from: Point, to: Point) -> Vec<Point> {
        let device = Arc::new(RecordingPointer::new());
        let mut profile = PointerProfile::named_default();
        profile.mode = PointerMotionMode::Linear;
        profile.after_move_delay = Duration::ZERO;
        profile.ensure_move_position = false;
        profile.acceleration_profile = PointerAccelerationProfile::Constant;
        let mut engine = PointerEngine::new(device.clone(), bounds, PointerSettings::default(), profile, &noop_sleep);
        engine.set_desktop(bounds, monitors.to_vec());
        engine.move_to(from, None).unwrap();
        device.take_log();
        engine.move_to(to, None).unwrap();
        device
            .take_log()
            .into_iter()
            .filter_map(|action| match action {
                Action::Move(point) => Some(point),
                _ => None,
            })
            .collect()
    }

    #[rstest]
    #[case::in_a_gap(Point::new(5000.0, 100.0), Point::new(5000.0, 540.0))]
    #[case::below_a_monitor(Point::new(5000.0, 1700.0), Point::new(5000.0, 1619.0))]
    #[case::beyond_every_monitor(Point::new(9000.0, -2000.0), Point::new(5759.0, 540.0))]
    #[case::on_a_monitor(Point::new(1000.0, 1000.0), Point::new(1000.0, 1000.0))]
    fn a_target_ends_on_the_nearest_monitor(#[case] target: Point, #[case] expected: Point) {
        let monitors = mock_monitors();
        assert_eq!(nearest_on_monitors(target, &monitors, union_of(&monitors)), expected);
    }

    #[rstest]
    fn a_tie_goes_to_the_monitor_listed_first() {
        // (99, 50) and (201, 50) are both 51 away from (150, 50).
        let monitors = [Rect::new(0.0, 0.0, 100.0, 100.0), Rect::new(201.0, 0.0, 100.0, 100.0)];
        assert_eq!(
            nearest_on_monitors(Point::new(150.0, 50.0), &monitors, union_of(&monitors)),
            Point::new(99.0, 50.0)
        );
    }

    #[rstest]
    fn without_monitors_a_target_is_clamped_to_the_bounds() {
        let bounds = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        assert_eq!(nearest_on_monitors(Point::new(2500.0, -100.0), &[], bounds), Point::new(1919.0, 0.0));
    }

    #[rstest]
    fn a_path_across_a_shared_edge_is_unchanged() {
        let monitors = mock_monitors();
        let bounds = union_of(&monitors);
        let (from, to) = (Point::new(-1000.0, 1000.0), Point::new(1000.0, 1000.0));
        assert_eq!(positions(&monitors, bounds, from, to), positions(&[], bounds, from, to));
    }

    #[rstest]
    fn a_path_around_a_gap_runs_over_the_shared_edge() {
        let monitors = mock_monitors();
        let bounds = union_of(&monitors);
        let (from, to) = (Point::new(-1000.0, 2900.0), Point::new(5000.0, 1000.0));
        let routed = positions(&monitors, bounds, from, to);
        let straight = positions(&[], bounds, from, to);
        assert!(
            routed.iter().all(|p| on_a_monitor(*p, &monitors)),
            "off the monitors: {:?}",
            routed.iter().find(|p| !on_a_monitor(**p, &monitors))
        );
        assert!(
            routed.iter().any(|p| distance(*p, Point::new(0.0, 2159.0)) < 1e-6),
            "passes (0, 2159), the last pixel of the shared edge"
        );
        assert!(
            longest_step(from, &routed) <= longest_step(from, &straight) + 1e-6,
            "no step longer than the path's own"
        );
        assert_eq!(routed.last(), Some(&to));
    }

    #[rstest]
    fn a_path_between_monitors_touching_at_a_corner_runs_over_the_corner() {
        let monitors = [Rect::new(0.0, 0.0, 1920.0, 1080.0), Rect::new(1920.0, 1080.0, 1920.0, 1080.0)];
        let bounds = union_of(&monitors);
        let (from, to) = (Point::new(1000.0, 500.0), Point::new(3000.0, 1600.0));
        let routed = positions(&monitors, bounds, from, to);
        let straight = positions(&[], bounds, from, to);
        assert!(routed.iter().all(|p| on_a_monitor(*p, &monitors)), "off the monitors");
        assert!(routed.iter().any(|p| distance(*p, Point::new(1920.0, 1080.0)) < 1e-6), "passes the corner");
        assert!(longest_step(from, &routed) <= longest_step(from, &straight) + 1e-6);
        assert_eq!(routed.last(), Some(&to));
    }

    #[rstest]
    fn a_path_between_monitors_that_do_not_touch_is_unchanged() {
        let monitors = [Rect::new(0.0, 0.0, 1920.0, 1080.0), Rect::new(2400.0, 0.0, 1920.0, 1080.0)];
        let bounds = union_of(&monitors);
        let (from, to) = (Point::new(1000.0, 500.0), Point::new(3000.0, 500.0));
        let routed = positions(&monitors, bounds, from, to);
        assert_eq!(routed, positions(&[], bounds, from, to));
        assert_eq!(routed.last(), Some(&to));
    }

    /// A device that cannot report the physical pointer position — models the
    /// generic-Wayland EIS/virtual-input backends after this change.
    struct NoPositionPointer {
        moves: AtomicUsize,
    }

    impl PointerDevice for NoPositionPointer {
        fn position(&self) -> Result<Point, PlatformError> {
            Err(PlatformError::CapabilityUnavailable { capability: "live pointer position", details: None })
        }
        fn move_to(&self, _point: Point) -> Result<(), PlatformError> {
            self.moves.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
        fn press(&self, _button: PointerButton) -> Result<(), PlatformError> {
            Ok(())
        }
        fn release(&self, _button: PointerButton) -> Result<(), PlatformError> {
            Ok(())
        }
        fn scroll(&self, _delta: ScrollDelta) -> Result<(), PlatformError> {
            Ok(())
        }
    }

    #[rstest]
    fn move_tolerates_unavailable_position() {
        // When the backend reports the position as unavailable, the engine must
        // still move (falling back to the origin for interpolation) rather than
        // erroring out — the public `pointer_position` surfaces the error, but
        // injection keeps working.
        let device = Arc::new(NoPositionPointer { moves: AtomicUsize::new(0) });
        let mut profile = PointerProfile::named_default();
        profile.after_move_delay = Duration::ZERO;
        profile.ensure_move_position = false;
        profile.acceleration_profile = PointerAccelerationProfile::Constant;
        let mut engine = PointerEngine::new(
            device.clone(),
            Rect::new(0.0, 0.0, 100.0, 100.0),
            PointerSettings::default(),
            profile,
            &noop_sleep,
        );

        engine.move_to(Point::new(10.0, 10.0), None).expect("move should tolerate unavailable position");
        assert!(device.moves.load(Ordering::SeqCst) >= 1);
    }

    #[rstest]
    fn component_steps_falls_back_to_one_notch_when_step_is_zero() {
        // `scroll_step`'s horizontal component defaults to 0. A zero step size must chunk by one
        // wheel notch (120) per step, NOT into `value`-many 1-unit micro-steps — the latter made
        // horizontal scroll emit hundreds of sub-notch events (negligible on Wayland, rounded to
        // zero wheel clicks on X11) so it never actually scrolled.
        assert_eq!(component_steps(360.0, 0.0), 3);
        assert_eq!(component_steps(-120.0, 0.0), 1);
        assert_eq!(component_steps(0.0, 0.0), 0);
        // A configured (non-zero) step size still divides normally.
        assert_eq!(component_steps(-360.0, -120.0), 3);
        // scroll_steps takes the max across axes (vertical configured, horizontal on the fallback).
        assert_eq!(scroll_steps(ScrollDelta::new(360.0, 0.0), ScrollDelta::new(0.0, -120.0)), 3);
    }

    #[rstest]
    fn horizontal_scroll_chunks_into_notches_not_micro_steps() {
        // Regression guard for the above at the engine level: a 3-notch horizontal scroll with the
        // default scroll_step (horizontal component 0) must emit 3 notch-sized events, not 360.
        let device = Arc::new(RecordingPointer::new());
        let mut engine = PointerEngine::new(
            device.clone(),
            Rect::new(0.0, 0.0, 100.0, 100.0),
            PointerSettings::default(),
            PointerProfile::named_default(),
            &noop_sleep,
        );

        engine.scroll(ScrollDelta::new(-360.0, 0.0), None).unwrap();

        let steps: Vec<ScrollDelta> = device
            .take_log()
            .into_iter()
            .filter_map(|action| if let Action::Scroll(delta) = action { Some(delta) } else { None })
            .collect();
        assert_eq!(steps.len(), 3, "expected 3 notch-sized steps, got {}", steps.len());
        let total: f64 = steps.iter().map(|delta| delta.horizontal).sum();
        assert!((total + 360.0).abs() < 1e-6, "steps must sum to the requested delta, got {total}");
        // A zero vertical request is scaled by exact fractions of zero, so it stays exactly 0.0.
        #[allow(clippy::float_cmp)]
        for delta in &steps {
            assert!((delta.horizontal.abs() - 120.0).abs() < 1e-6, "step not one notch: {}", delta.horizontal);
            assert_eq!(delta.vertical, 0.0);
        }
    }

    #[rstest]
    fn bounds_origin_translates_coordinates() {
        let device = Arc::new(RecordingPointer::new());
        let settings = PointerSettings::default();
        let profile = PointerProfile::named_default();
        let overrides = PointerOverrides::new().origin(PointOrigin::Bounds(Rect::new(100.0, 200.0, 50.0, 50.0)));
        let mut engine =
            PointerEngine::new(device.clone(), Rect::new(0.0, 0.0, 500.0, 500.0), settings, profile, &noop_sleep);

        engine.move_to(Point::new(5.0, 10.0), Some(&overrides)).unwrap();
        let log = device.take_log();
        assert!(matches!(log.last(), Some(Action::Move(pt)) if *pt == Point::new(105.0, 210.0)));
    }

    #[rstest]
    fn absolute_origin_translates_coordinates() {
        let device = Arc::new(RecordingPointer::new());
        let settings = PointerSettings::default();
        let profile = PointerProfile::named_default();
        let overrides = PointerOverrides::new().origin(PointOrigin::Absolute(Point::new(50.0, 75.0)));
        let mut engine =
            PointerEngine::new(device.clone(), Rect::new(0.0, 0.0, 500.0, 500.0), settings, profile, &noop_sleep);

        engine.move_to(Point::new(-10.0, 25.0), Some(&overrides)).unwrap();
        let log = device.take_log();
        assert!(matches!(log.last(), Some(Action::Move(pt)) if *pt == Point::new(40.0, 100.0)));
    }

    #[rstest]
    fn motion_respects_max_duration() {
        let device = Arc::new(RecordingPointer::new());
        let settings = PointerSettings::default();
        let mut profile = PointerProfile::named_default();
        profile.after_move_delay = Duration::ZERO;
        profile.ensure_move_position = false;
        // About the path schedule, not the paced approach at its end.
        profile.approach_steps = 0;
        profile.steps_per_pixel = 1.0;
        profile.mode = PointerMotionMode::Linear;
        profile.max_move_duration = Duration::from_millis(120);
        profile.move_time_per_pixel = Duration::from_millis(80);
        profile.acceleration_profile = PointerAccelerationProfile::Constant;

        let sleeps = Mutex::new(Vec::new());
        let sleep = |duration: Duration| {
            if duration > Duration::ZERO {
                sleeps.lock().unwrap().push(duration);
            }
        };

        // Mirrors `generate_path`: a rounded-up, non-negative step count.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let expected_steps =
            (distance(Point::new(0.0, 0.0), Point::new(4.0, 0.0)) * profile.steps_per_pixel).ceil() as usize;
        let max_move_duration = profile.max_move_duration;

        let mut engine =
            PointerEngine::new(device.clone(), Rect::new(-4000.0, -2000.0, 8000.0, 4000.0), settings, profile, &sleep);

        engine.move_to(Point::new(4.0, 0.0), None).unwrap();
        let recorded = sleeps.lock().unwrap().clone();
        assert_ne!(recorded, []);
        assert_eq!(device.moves.load(Ordering::SeqCst), expected_steps);

        // A step count of a few units converts to f64 exactly.
        #[allow(clippy::cast_precision_loss)]
        let expected_step = if expected_steps > 1 {
            Duration::from_secs_f64(max_move_duration.as_secs_f64() / expected_steps as f64)
        } else {
            max_move_duration
        };

        let mut previous = Duration::ZERO;
        for duration in recorded {
            let step_duration = duration.saturating_sub(previous);
            assert!((step_duration.as_secs_f64() - expected_step.as_secs_f64()).abs() < 1e-3);
            previous = duration;
        }
    }

    #[rstest]
    fn motion_scales_with_distance() {
        let device = Arc::new(RecordingPointer::new());
        let settings = PointerSettings::default();
        let mut profile = PointerProfile::named_default();
        profile.after_move_delay = Duration::ZERO;
        profile.ensure_move_position = false;
        profile.steps_per_pixel = 1.0;
        profile.mode = PointerMotionMode::Linear;
        profile.max_move_duration = Duration::ZERO;
        profile.move_time_per_pixel = Duration::from_millis(10);
        profile.acceleration_profile = PointerAccelerationProfile::Constant;

        let total_sleep = Mutex::new(Duration::ZERO);
        let sleep = |duration: Duration| {
            *total_sleep.lock().unwrap() += duration;
        };

        let mut engine =
            PointerEngine::new(device.clone(), Rect::new(-4000.0, -2000.0, 8000.0, 4000.0), settings, profile, &sleep);

        engine.move_to(Point::new(2.0, 0.0), None).unwrap();
        let short_duration = *total_sleep.lock().unwrap();
        *total_sleep.lock().unwrap() = Duration::ZERO;
        engine.move_to(Point::new(6.0, 0.0), None).unwrap();
        let long_duration = *total_sleep.lock().unwrap();

        assert!(long_duration > short_duration);
    }

    #[rstest]
    fn speed_factor_scales_duration() {
        let total_sleep = Mutex::new(Duration::ZERO);
        let sleep = |duration: Duration| {
            if duration > Duration::ZERO {
                *total_sleep.lock().unwrap() += duration;
            }
        };

        let slow_device = Arc::new(RecordingPointer::new());
        let mut slow_profile = PointerProfile::named_default();
        slow_profile.after_move_delay = Duration::ZERO;
        slow_profile.after_input_delay = Duration::ZERO;
        slow_profile.ensure_move_position = false;
        // About the path schedule, not the paced approach at its end.
        slow_profile.approach_steps = 0;
        slow_profile.mode = PointerMotionMode::Linear;
        slow_profile.steps_per_pixel = 1.0;
        slow_profile.max_move_duration = Duration::ZERO;
        slow_profile.move_time_per_pixel = Duration::from_millis(10);
        slow_profile.acceleration_profile = PointerAccelerationProfile::Constant;

        let mut slow_engine = PointerEngine::new(
            slow_device.clone(),
            Rect::new(-4000.0, -2000.0, 8000.0, 4000.0),
            PointerSettings::default(),
            slow_profile.clone(),
            &sleep,
        );

        slow_engine.move_to(Point::new(10.0, 0.0), None).unwrap();
        let slow_duration = *total_sleep.lock().unwrap();

        *total_sleep.lock().unwrap() = Duration::ZERO;

        let fast_device = Arc::new(RecordingPointer::new());
        let mut fast_profile = slow_profile;
        fast_profile.speed_factor = 2.0;

        let mut fast_engine = PointerEngine::new(
            fast_device.clone(),
            Rect::new(-4000.0, -2000.0, 8000.0, 4000.0),
            PointerSettings::default(),
            fast_profile,
            &sleep,
        );

        fast_engine.move_to(Point::new(10.0, 0.0), None).unwrap();
        let fast_duration = *total_sleep.lock().unwrap();

        assert!(fast_duration < slow_duration);
        let ratio = fast_duration.as_secs_f64() / slow_duration.as_secs_f64();
        assert!((ratio - 0.5).abs() < 0.05, "ratio {ratio}");
    }

    #[rstest]
    fn acceleration_profile_ease_in_increases_step_durations() {
        let durations = Mutex::new(Vec::new());
        let sleep = |duration: Duration| {
            if duration > Duration::ZERO {
                durations.lock().unwrap().push(duration);
            }
        };

        let device = Arc::new(RecordingPointer::new());
        let mut profile = PointerProfile::named_default();
        profile.after_move_delay = Duration::ZERO;
        profile.after_input_delay = Duration::ZERO;
        profile.ensure_move_position = false;
        // About the path schedule, not the paced approach at its end.
        profile.approach_steps = 0;
        profile.mode = PointerMotionMode::Linear;
        profile.steps_per_pixel = 1.0;
        profile.max_move_duration = Duration::from_millis(120);
        profile.move_time_per_pixel = Duration::ZERO;
        profile.acceleration_profile = PointerAccelerationProfile::EaseIn;
        let profile_clone = profile.clone();
        let mut engine = PointerEngine::new(
            device.clone(),
            Rect::new(-4000.0, -2000.0, 8000.0, 4000.0),
            PointerSettings::default(),
            profile,
            &sleep,
        );

        engine.move_to(Point::new(4.0, 0.0), None).unwrap();
        let recorded = durations.lock().unwrap().clone();
        assert_eq!(recorded.len(), 4);
        let mut previous = Duration::ZERO;
        let increments: Vec<Duration> = recorded
            .iter()
            .map(|&value| {
                let slice = value.saturating_sub(previous);
                previous = value;
                slice
            })
            .collect();
        let total: Duration = increments.iter().copied().fold(Duration::ZERO, |acc, d| acc + d);
        let total_secs = total.as_secs_f64();
        assert!(total_secs > 0.0);
        let mut previous_fraction = 0.0;
        for (index, actual) in increments.iter().enumerate() {
            let fraction = super::easing_fraction(profile_clone.acceleration_profile, index, recorded.len());
            let expected_slice = fraction - previous_fraction;
            previous_fraction = fraction;
            let actual_slice = actual.as_secs_f64() / total_secs;
            assert!(
                (actual_slice - expected_slice).abs() < 0.05,
                "index {index}, expected {expected_slice}, actual {actual_slice}"
            );
        }
    }

    #[rstest]
    fn acceleration_profile_ease_out_decreases_step_durations() {
        let durations = Mutex::new(Vec::new());
        let sleep = |duration: Duration| {
            if duration > Duration::ZERO {
                durations.lock().unwrap().push(duration);
            }
        };

        let device = Arc::new(RecordingPointer::new());
        let mut profile = PointerProfile::named_default();
        profile.after_move_delay = Duration::ZERO;
        profile.after_input_delay = Duration::ZERO;
        profile.ensure_move_position = false;
        // About the path schedule, not the paced approach at its end.
        profile.approach_steps = 0;
        profile.mode = PointerMotionMode::Linear;
        profile.steps_per_pixel = 1.0;
        profile.max_move_duration = Duration::from_millis(120);
        profile.move_time_per_pixel = Duration::ZERO;
        profile.acceleration_profile = PointerAccelerationProfile::EaseOut;
        let profile_clone = profile.clone();
        let mut engine = PointerEngine::new(
            device.clone(),
            Rect::new(-4000.0, -2000.0, 8000.0, 4000.0),
            PointerSettings::default(),
            profile,
            &sleep,
        );

        engine.move_to(Point::new(4.0, 0.0), None).unwrap();
        let recorded = durations.lock().unwrap().clone();
        assert_eq!(recorded.len(), 4);
        let mut previous = Duration::ZERO;
        let increments: Vec<Duration> = recorded
            .iter()
            .map(|&value| {
                let slice = value.saturating_sub(previous);
                previous = value;
                slice
            })
            .collect();
        let total: Duration = increments.iter().copied().fold(Duration::ZERO, |acc, d| acc + d);
        let total_secs = total.as_secs_f64();
        assert!(total_secs > 0.0);
        let mut previous_fraction = 0.0;
        for (index, actual) in increments.iter().enumerate() {
            let fraction = super::easing_fraction(profile_clone.acceleration_profile, index, recorded.len());
            let expected_slice = fraction - previous_fraction;
            previous_fraction = fraction;
            let actual_slice = actual.as_secs_f64() / total_secs;
            assert!(
                (actual_slice - expected_slice).abs() < 0.05,
                "index {index}, expected {expected_slice}, actual {actual_slice}"
            );
        }
    }

    #[rstest]
    fn click_respects_before_next_delay() {
        let sleeps = Mutex::new(Vec::new());
        let sleep = |duration: Duration| {
            if duration > Duration::ZERO {
                sleeps.lock().unwrap().push(duration);
            }
        };

        let device = Arc::new(RecordingPointer::new());
        let mut profile = PointerProfile::named_default();
        profile.after_move_delay = Duration::ZERO;
        profile.after_input_delay = Duration::ZERO;
        profile.press_release_delay = Duration::from_millis(80);
        profile.after_click_delay = Duration::ZERO;
        profile.ensure_move_position = false;
        profile.before_next_click_delay = Duration::from_millis(80);
        profile.multi_click_delay = Duration::from_millis(200);
        profile.move_time_per_pixel = Duration::ZERO;
        profile.max_move_duration = Duration::ZERO;

        let mut engine = PointerEngine::new(
            device.clone(),
            Rect::new(-4000.0, -2000.0, 8000.0, 4000.0),
            PointerSettings::default(),
            profile,
            &sleep,
        );

        engine.click(Some(Point::new(10.0, 10.0)), None, None).unwrap();

        engine.last_click = Some(ClickStamp {
            time: Instant::now().checked_sub(Duration::from_millis(20)).unwrap(),
            position: Point::new(10.0, 10.0),
        });
        sleeps.lock().unwrap().clear();
        engine.click(Some(Point::new(12.0, 10.0)), None, None).unwrap();
        let recorded = sleeps.lock().unwrap().clone();
        assert_ne!(recorded, []);
        let enforced = *recorded.last().unwrap();
        assert_duration_approx(enforced, Duration::from_millis(80));
        assert!(engine.last_click.is_some());

        engine.last_click = Some(ClickStamp {
            time: Instant::now().checked_sub(Duration::from_millis(400)).unwrap(),
            position: Point::new(12.0, 10.0),
        });
        sleeps.lock().unwrap().clear();
        engine.click(Some(Point::new(14.0, 10.0)), None, None).unwrap();
        let recorded = sleeps.lock().unwrap().clone();
        assert!(recorded.len() <= 1);
        if let Some(&duration) = recorded.first() {
            assert_duration_approx(duration, Duration::from_millis(80));
        }
    }

    #[rstest]
    fn click_skips_delay_when_target_outside_double_click_bounds() {
        let sleeps = Mutex::new(Vec::new());
        let sleep = |duration: Duration| {
            if duration > Duration::ZERO {
                sleeps.lock().unwrap().push(duration);
            }
        };

        let device = Arc::new(RecordingPointer::new());
        let settings = PointerSettings { double_click_size: Size::new(4.0, 4.0), ..PointerSettings::default() };

        let mut profile = PointerProfile::named_default();
        profile.after_move_delay = Duration::ZERO;
        profile.after_input_delay = Duration::ZERO;
        profile.press_release_delay = Duration::ZERO;
        profile.after_click_delay = Duration::ZERO;
        profile.before_next_click_delay = Duration::from_millis(80);
        profile.multi_click_delay = Duration::from_millis(200);
        profile.ensure_move_position = false;
        profile.move_time_per_pixel = Duration::ZERO;
        profile.max_move_duration = Duration::ZERO;

        let mut engine =
            PointerEngine::new(device.clone(), Rect::new(-4000.0, -2000.0, 8000.0, 4000.0), settings, profile, &sleep);

        engine.last_click = Some(ClickStamp {
            time: Instant::now().checked_sub(Duration::from_millis(20)).unwrap(),
            position: Point::new(0.0, 0.0),
        });

        engine.click(Some(Point::new(200.0, 0.0)), None, None).unwrap();

        assert!(sleeps.lock().unwrap().is_empty());
        assert!(engine.last_click.is_some());
    }

    #[rstest]
    #[serial]
    fn mock_pointer_speed_factor_scales_duration() {
        reset_pointer_state();
        let device = create_mock_bundle().pointer;

        let slow_sleeps = Mutex::new(Vec::new());
        let slow_sleep = |duration: Duration| {
            if duration > Duration::ZERO {
                slow_sleeps.lock().unwrap().push(duration);
            }
        };

        let mut base_profile = PointerProfile::named_default();
        base_profile.after_move_delay = Duration::ZERO;
        base_profile.after_input_delay = Duration::ZERO;
        base_profile.ensure_move_position = false;
        // About the path schedule, not the paced approach at its end.
        base_profile.approach_steps = 0;
        base_profile.mode = PointerMotionMode::Linear;
        base_profile.steps_per_pixel = 1.0;
        base_profile.max_move_duration = Duration::ZERO;
        base_profile.move_time_per_pixel = Duration::from_millis(10);
        base_profile.acceleration_profile = PointerAccelerationProfile::Constant;

        let mut slow_engine = PointerEngine::new(
            device.clone(),
            Rect::new(-4000.0, -2000.0, 8000.0, 4000.0),
            PointerSettings::default(),
            base_profile.clone(),
            &slow_sleep,
        );

        slow_engine.move_to(Point::new(20.0, 0.0), None).unwrap();
        let slow_total = slow_sleeps.lock().unwrap().last().copied().unwrap_or(Duration::ZERO);
        assert!(slow_total > Duration::ZERO);

        reset_pointer_state();
        let fast_sleeps = Mutex::new(Vec::new());
        let fast_sleep = |duration: Duration| {
            if duration > Duration::ZERO {
                fast_sleeps.lock().unwrap().push(duration);
            }
        };

        let mut fast_profile = base_profile;
        fast_profile.speed_factor = 2.0;

        let mut fast_engine = PointerEngine::new(
            device.clone(),
            Rect::new(-4000.0, -2000.0, 8000.0, 4000.0),
            PointerSettings::default(),
            fast_profile,
            &fast_sleep,
        );

        fast_engine.move_to(Point::new(20.0, 0.0), None).unwrap();
        let fast_total = fast_sleeps.lock().unwrap().last().copied().unwrap_or(Duration::ZERO);

        assert!(fast_total > Duration::ZERO);
        assert!(fast_total < slow_total);
        let ratio = fast_total.as_secs_f64() / slow_total.as_secs_f64();
        assert!(ratio < 0.6 && ratio > 0.3, "unexpected ratio {ratio}");
    }

    fn mock_sleep_increments(entries: &[Duration]) -> Vec<Duration> {
        let mut prev = Duration::ZERO;
        entries
            .iter()
            .map(|&value| {
                let slice = value.saturating_sub(prev);
                prev = value;
                slice
            })
            .collect()
    }

    #[rstest]
    #[serial]
    fn mock_pointer_acceleration_ease_in_trends_upwards() {
        reset_pointer_state();
        let device = create_mock_bundle().pointer;
        let sleeps = Mutex::new(Vec::new());
        let sleep = |duration: Duration| {
            if duration > Duration::ZERO {
                sleeps.lock().unwrap().push(duration);
            }
        };

        let mut profile = PointerProfile::named_default();
        profile.after_move_delay = Duration::ZERO;
        profile.after_input_delay = Duration::ZERO;
        profile.ensure_move_position = false;
        // About the path schedule, not the paced approach at its end.
        profile.approach_steps = 0;
        profile.mode = PointerMotionMode::Linear;
        profile.steps_per_pixel = 1.0;
        profile.max_move_duration = Duration::from_millis(160);
        profile.move_time_per_pixel = Duration::ZERO;
        profile.acceleration_profile = PointerAccelerationProfile::EaseIn;

        let mut engine = PointerEngine::new(
            device.clone(),
            Rect::new(-4000.0, -2000.0, 8000.0, 4000.0),
            PointerSettings::default(),
            profile,
            &sleep,
        );

        engine.move_to(Point::new(4.0, 0.0), None).unwrap();
        let increments = mock_sleep_increments(&sleeps.lock().unwrap());
        assert_eq!(increments.len(), 4);
        assert!(increments.windows(2).all(|w| w[0] <= w[1] + Duration::from_millis(2)), "{increments:?}");
    }

    #[rstest]
    #[serial]
    fn mock_pointer_acceleration_ease_out_trends_downwards() {
        reset_pointer_state();
        let device = create_mock_bundle().pointer;
        let sleeps = Mutex::new(Vec::new());
        let sleep = |duration: Duration| {
            if duration > Duration::ZERO {
                sleeps.lock().unwrap().push(duration);
            }
        };

        let mut profile = PointerProfile::named_default();
        profile.after_move_delay = Duration::ZERO;
        profile.after_input_delay = Duration::ZERO;
        profile.ensure_move_position = false;
        // About the path schedule, not the paced approach at its end.
        profile.approach_steps = 0;
        profile.mode = PointerMotionMode::Linear;
        profile.steps_per_pixel = 1.0;
        profile.max_move_duration = Duration::from_millis(160);
        profile.move_time_per_pixel = Duration::ZERO;
        profile.acceleration_profile = PointerAccelerationProfile::EaseOut;

        let mut engine = PointerEngine::new(
            device.clone(),
            Rect::new(-4000.0, -2000.0, 8000.0, 4000.0),
            PointerSettings::default(),
            profile,
            &sleep,
        );

        engine.move_to(Point::new(4.0, 0.0), None).unwrap();
        let increments = mock_sleep_increments(&sleeps.lock().unwrap());
        assert_eq!(increments.len(), 4);
        assert!(
            increments.windows(2).all(|w| w[0] >= w[1].checked_sub(Duration::from_millis(2)).unwrap()),
            "{increments:?}"
        );
    }

    #[rstest]
    #[serial]
    fn mock_pointer_click_enforces_before_next_delay() {
        reset_pointer_state();
        let device = create_mock_bundle().pointer;
        let sleeps = Mutex::new(Vec::new());
        let sleep = |duration: Duration| {
            if duration > Duration::ZERO {
                sleeps.lock().unwrap().push(duration);
            }
        };

        let mut profile = PointerProfile::named_default();
        let configured_delay = Duration::from_millis(80);
        profile.after_move_delay = Duration::ZERO;
        profile.after_input_delay = Duration::ZERO;
        profile.press_release_delay = Duration::from_millis(80);
        profile.after_click_delay = Duration::ZERO;
        profile.ensure_move_position = false;
        profile.move_time_per_pixel = Duration::ZERO;
        profile.max_move_duration = Duration::ZERO;
        profile.before_next_click_delay = configured_delay;
        profile.multi_click_delay = Duration::from_millis(200);

        let mut engine = PointerEngine::new(
            device.clone(),
            Rect::new(-10.0, -10.0, 20.0, 20.0),
            PointerSettings::default(),
            profile,
            &sleep,
        );

        let half_double = device.double_click_time().ok().flatten().map_or(Duration::ZERO, |time| time / 2);
        let target_total = if configured_delay.is_zero() {
            half_double
        } else if half_double.is_zero() {
            configured_delay
        } else {
            configured_delay.min(half_double)
        };

        engine.click(Some(Point::new(0.0, 0.0)), None, None).unwrap();
        sleeps.lock().unwrap().clear();

        engine.last_click = Some(ClickStamp {
            time: Instant::now().checked_sub(Duration::from_millis(25)).unwrap(),
            position: Point::new(0.0, 0.0),
        });
        engine.click(Some(Point::new(0.0, 0.0)), None, None).unwrap();
        let enforced = sleeps.lock().unwrap().first().copied().unwrap_or(Duration::ZERO);
        let expected_sleep = target_total.checked_sub(Duration::from_millis(25)).unwrap_or(Duration::ZERO);
        assert_duration_approx(enforced, expected_sleep);

        let log = take_pointer_log();
        let press_count = log.iter().filter(|entry| matches!(entry, PointerLogEntry::Press(_))).count();
        assert!(press_count >= 2);
    }

    #[rstest]
    fn multi_click_emits_multiple_events() {
        let device = Arc::new(RecordingPointer::new());
        let settings = PointerSettings::default();
        let mut profile = PointerProfile::named_default();
        profile.after_move_delay = Duration::ZERO;
        profile.after_input_delay = Duration::ZERO;
        profile.press_release_delay = Duration::ZERO;
        profile.after_click_delay = Duration::ZERO;
        profile.before_next_click_delay = Duration::ZERO;
        profile.ensure_move_position = false;
        profile.move_time_per_pixel = Duration::ZERO;
        profile.max_move_duration = Duration::ZERO;

        let mut engine =
            PointerEngine::new(device.clone(), Rect::new(-100.0, -100.0, 200.0, 200.0), settings, profile, &noop_sleep);

        engine.multi_click(Some(Point::new(5.0, 5.0)), Some(PointerButton::Right), 3, None).unwrap();

        let log = device.take_log();
        let presses = log.iter().filter(|action| matches!(action, Action::Press(PointerButton::Right))).count();
        let releases = log.iter().filter(|action| matches!(action, Action::Release(PointerButton::Right))).count();
        assert_eq!(presses, 3);
        assert_eq!(releases, 3);
        assert!(engine.last_click.is_some());
    }

    #[rstest]
    fn overrides_can_switch_motion_mode() {
        let device = Arc::new(RecordingPointer::new());
        let settings = PointerSettings::default();
        let mut profile = PointerProfile::named_default();
        profile.after_move_delay = Duration::ZERO;
        profile.ensure_move_position = false;
        profile.mode = PointerMotionMode::Linear;
        profile.steps_per_pixel = 5.0;

        let overrides = PointerOverrides::new().motion_mode(PointerMotionMode::Direct);

        let mut engine =
            PointerEngine::new(device.clone(), Rect::new(-100.0, -100.0, 200.0, 200.0), settings, profile, &noop_sleep);

        engine.move_to(Point::new(15.0, 0.0), Some(&overrides)).unwrap();

        assert_eq!(device.moves.load(Ordering::SeqCst), 1);
    }

    #[rstest]
    fn multi_click_rejects_zero_count() {
        let device = Arc::new(RecordingPointer::new());
        let settings = PointerSettings::default();
        let mut profile = PointerProfile::named_default();
        profile.after_move_delay = Duration::ZERO;
        profile.after_input_delay = Duration::ZERO;
        profile.press_release_delay = Duration::ZERO;
        profile.after_click_delay = Duration::ZERO;
        profile.before_next_click_delay = Duration::ZERO;
        profile.ensure_move_position = false;
        profile.move_time_per_pixel = Duration::ZERO;
        profile.max_move_duration = Duration::ZERO;

        let mut engine =
            PointerEngine::new(device.clone(), Rect::new(-50.0, -50.0, 100.0, 100.0), settings, profile, &noop_sleep);

        let error = engine.multi_click(Some(Point::new(0.0, 0.0)), None, 0, None).unwrap_err();
        match error {
            PointerError::InvalidClickCount { provided } => assert_eq!(provided, 0),
            other => panic!("unexpected error: {other}"),
        }
    }

    #[rstest]
    fn multi_click_limits_post_click_delay() {
        let device = Arc::new(RecordingPointer::new());
        let settings = PointerSettings {
            double_click_time: Duration::from_millis(250),
            double_click_size: Size::new(10.0, 10.0),
            ..PointerSettings::default()
        };

        let mut profile = PointerProfile::named_default();
        profile.after_move_delay = Duration::ZERO;
        profile.after_input_delay = Duration::ZERO;
        profile.press_release_delay = Duration::from_millis(80);
        profile.after_click_delay = Duration::from_millis(200);
        profile.before_next_click_delay = Duration::ZERO;
        profile.multi_click_delay = Duration::from_millis(300);
        profile.ensure_move_position = false;
        profile.move_time_per_pixel = Duration::ZERO;
        profile.max_move_duration = Duration::ZERO;

        let sleeps = Mutex::new(Vec::new());
        let sleep = |duration: Duration| {
            if duration > Duration::ZERO {
                sleeps.lock().unwrap().push(duration);
            }
        };

        let mut engine =
            PointerEngine::new(device.clone(), Rect::new(-10.0, -10.0, 20.0, 20.0), settings, profile, &sleep);

        engine.multi_click(Some(Point::new(0.0, 0.0)), None, 3, None).unwrap();

        let recorded = sleeps.lock().unwrap().clone();
        let inter_press = Duration::from_millis(80);
        let inter_between = Duration::from_millis(125);
        let after_click = Duration::from_millis(200);
        assert_eq!(recorded.len(), 6);
        assert_duration_approx(recorded[0], inter_press);
        assert_duration_approx(recorded[1], inter_between);
        assert_duration_approx(recorded[2], inter_press);
        assert_duration_approx(recorded[3], inter_between);
        assert_duration_approx(recorded[4], inter_press);
        assert_eq!(recorded[5], after_click);
    }

    #[rstest]
    fn single_click_emits_only_after_click_delay() {
        let device = Arc::new(RecordingPointer::new());
        let settings = PointerSettings { double_click_time: Duration::from_millis(250), ..PointerSettings::default() };

        let mut profile = PointerProfile::named_default();
        profile.after_move_delay = Duration::ZERO;
        profile.after_input_delay = Duration::ZERO;
        profile.press_release_delay = Duration::ZERO;
        profile.after_click_delay = Duration::from_millis(40);
        profile.before_next_click_delay = Duration::from_millis(80);
        profile.multi_click_delay = Duration::from_millis(200);
        profile.ensure_move_position = false;
        profile.move_time_per_pixel = Duration::ZERO;
        profile.max_move_duration = Duration::ZERO;

        let sleeps = Mutex::new(Vec::new());
        let sleep = |duration: Duration| {
            if duration > Duration::ZERO {
                sleeps.lock().unwrap().push(duration);
            }
        };

        let mut engine =
            PointerEngine::new(device.clone(), Rect::new(-10.0, -10.0, 20.0, 20.0), settings, profile, &sleep);

        engine.click(Some(Point::new(0.0, 0.0)), None, None).unwrap();

        let recorded = sleeps.lock().unwrap().clone();
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0], Duration::from_millis(40));
        assert!(engine.last_click.is_some());
    }

    fn assert_duration_approx(actual: Duration, expected: Duration) {
        let delta = (actual.as_secs_f64() - expected.as_secs_f64()).abs();
        assert!(delta <= 0.002, "expected {expected:?}, got {actual:?}");
    }

    #[rstest]
    fn drag_executes_press_and_release() {
        let device = Arc::new(RecordingPointer::new());
        let settings = PointerSettings::default();
        let mut profile = PointerProfile::named_default();
        profile.after_move_delay = Duration::ZERO;
        profile.ensure_move_position = false;
        let mut engine =
            PointerEngine::new(device.clone(), Rect::new(0.0, 0.0, 300.0, 300.0), settings, profile, &noop_sleep);

        engine.drag(Point::new(10.0, 10.0), Point::new(20.0, 20.0), Some(PointerButton::Right), None).unwrap();

        let log = device.take_log();
        assert!(log.iter().any(|action| matches!(action, Action::Press(PointerButton::Right))));
        assert!(log.iter().any(|action| matches!(action, Action::Release(PointerButton::Right))));
    }

    // -------- Paced approach (spec: pointer-motion) --------

    /// Real time since the start, plus the total the engine asked to sleep. The engine plans its
    /// schedule with `Instant`, so these tests really sleep (a few hundred ms in all): a sleep
    /// that did not advance `Instant` would make the engine sleep the same stretch again on every
    /// step. Lower bounds on gaps are therefore exact; upper bounds leave room for scheduling.
    struct ApproachClock {
        start: Instant,
        slept: Mutex<Duration>,
    }

    impl ApproachClock {
        fn now(&self) -> Duration {
            self.start.elapsed()
        }

        fn slept(&self) -> Duration {
            *self.slept.lock().unwrap()
        }
    }

    /// A pointer device that stamps every action with the [`ApproachClock`].
    struct TimedPointer {
        clock: Arc<ApproachClock>,
        position: Mutex<Point>,
        log: Mutex<Vec<(Duration, Action)>>,
    }

    impl TimedPointer {
        fn record(&self, action: Action) {
            self.log.lock().unwrap().push((self.clock.now(), action));
        }

        fn take_log(&self) -> Vec<(Duration, Action)> {
            std::mem::take(&mut *self.log.lock().unwrap())
        }

        /// The stamped moves of the log, in order.
        fn take_moves(&self) -> Vec<(Duration, Point)> {
            self.take_log()
                .into_iter()
                .filter_map(|(at, action)| match action {
                    Action::Move(point) => Some((at, point)),
                    _ => None,
                })
                .collect()
        }
    }

    impl PointerDevice for TimedPointer {
        fn position(&self) -> Result<Point, PlatformError> {
            Ok(*self.position.lock().unwrap())
        }

        fn move_to(&self, point: Point) -> Result<(), PlatformError> {
            *self.position.lock().unwrap() = point;
            self.record(Action::Move(point));
            Ok(())
        }

        fn press(&self, button: PointerButton) -> Result<(), PlatformError> {
            self.record(Action::Press(button));
            Ok(())
        }

        fn release(&self, button: PointerButton) -> Result<(), PlatformError> {
            self.record(Action::Release(button));
            Ok(())
        }

        fn scroll(&self, delta: ScrollDelta) -> Result<(), PlatformError> {
            self.record(Action::Scroll(delta));
            Ok(())
        }
    }

    /// Runs `body` with an engine on a [`TimedPointer`] that starts at `start`. The profile is
    /// the default with `adjust` applied; the wait after the move is removed so the clock shows
    /// only the move itself.
    fn with_timed_engine<R>(
        start: Point,
        adjust: impl FnOnce(&mut PointerProfile),
        body: impl FnOnce(&mut PointerEngine<'_>, &TimedPointer, &ApproachClock) -> R,
    ) -> R {
        let clock = Arc::new(ApproachClock { start: Instant::now(), slept: Mutex::new(Duration::ZERO) });
        let device =
            Arc::new(TimedPointer { clock: clock.clone(), position: Mutex::new(start), log: Mutex::new(Vec::new()) });
        let mut profile = PointerProfile::named_default();
        profile.after_move_delay = Duration::ZERO;
        adjust(&mut profile);
        let sleep_clock = clock.clone();
        let sleep = move |duration: Duration| {
            *sleep_clock.slept.lock().unwrap() += duration;
            std::thread::sleep(duration);
        };
        let mut engine = PointerEngine::new(
            device.clone(),
            Rect::new(-1000.0, -1000.0, 4000.0, 4000.0),
            PointerSettings::default(),
            profile,
            &sleep,
        );
        body(&mut engine, &device, &clock)
    }

    /// How long after `earlier` the stamp `later` came; the clock only goes forward.
    fn since(later: Duration, earlier: Duration) -> Duration {
        later.checked_sub(earlier).expect("stamps are in order")
    }

    /// The gaps between consecutive moves.
    fn gaps(moves: &[(Duration, Point)]) -> Vec<Duration> {
        moves.windows(2).map(|pair| since(pair[1].0, pair[0].0)).collect()
    }

    fn pixel(point: Point) -> (i64, i64) {
        // Test coordinates stay far inside i64.
        #[allow(clippy::cast_possible_truncation)]
        (point.x().round() as i64, point.y().round() as i64)
    }

    /// Asserts that the move ends with `steps` paced steps at least `interval` apart (the first
    /// one also spaced from the motion before it, or from `started` when it is the first motion),
    /// each at its own pixel, the last exactly on `target`.
    fn assert_paced_tail(
        moves: &[(Duration, Point)],
        started: Duration,
        target: Point,
        steps: usize,
        interval: Duration,
    ) {
        assert!(moves.len() >= steps, "expected at least {steps} moves, got {moves:?}");
        let tail = &moves[moves.len() - steps..];
        let mut previous = if moves.len() > steps { moves[moves.len() - steps - 1].0 } else { started };
        for (at, point) in tail {
            assert!(
                since(*at, previous) >= interval,
                "step to {point:?} came {:?} after the previous motion",
                since(*at, previous)
            );
            previous = *at;
        }
        let pixels: std::collections::HashSet<_> = tail.iter().map(|(_, point)| pixel(*point)).collect();
        assert_eq!(pixels.len(), steps, "approach steps share a pixel: {tail:?}");
        assert_eq!(tail.last().unwrap().1, target, "the last step is the target");
    }

    #[rstest]
    fn a_default_move_ends_with_three_paced_steps() {
        with_timed_engine(
            Point::new(0.0, 0.0),
            |_| {},
            |engine, device, clock| {
                let started = clock.now();
                engine.move_to(Point::new(50.0, 0.0), None).unwrap();
                let moves = device.take_moves();
                assert_paced_tail(&moves, started, Point::new(50.0, 0.0), 3, Duration::from_millis(20));
                // Only the last three are paced: the motion before them is still the fast path.
                assert!(gaps(&moves[..moves.len() - 3]).iter().all(|gap| *gap < Duration::from_millis(20)));
            },
        );
    }

    #[rstest]
    fn a_click_finishes_the_approach_before_the_press() {
        with_timed_engine(
            Point::new(0.0, 0.0),
            |_| {},
            |engine, device, clock| {
                let started = clock.now();
                engine.click(Some(Point::new(50.0, 0.0)), None, None).unwrap();
                let log = device.take_log();
                let press = log.iter().position(|(_, action)| matches!(action, Action::Press(_))).expect("a press");
                assert!(
                    log[press + 1..].iter().all(|(_, action)| !matches!(action, Action::Move(_))),
                    "no motion after the press"
                );
                let moves: Vec<_> = log[..press]
                    .iter()
                    .filter_map(|(at, action)| match action {
                        Action::Move(point) => Some((*at, *point)),
                        _ => None,
                    })
                    .collect();
                assert_paced_tail(&moves, started, Point::new(50.0, 0.0), 3, Duration::from_millis(20));
            },
        );
    }

    #[rstest]
    #[case::bezier(PointerMotionMode::Bezier)]
    #[case::overshoot(PointerMotionMode::Overshoot)]
    #[case::jitter(PointerMotionMode::Jitter)]
    fn every_path_mode_ends_with_the_paced_approach(#[case] mode: PointerMotionMode) {
        with_timed_engine(
            Point::new(0.0, 0.0),
            |profile| profile.mode = mode,
            |engine, device, clock| {
                let started = clock.now();
                engine.move_to(Point::new(50.0, 0.0), None).unwrap();
                assert_paced_tail(&device.take_moves(), started, Point::new(50.0, 0.0), 3, Duration::from_millis(20));
            },
        );
    }

    #[rstest]
    fn direct_mode_is_a_single_jump_without_approach() {
        with_timed_engine(
            Point::new(0.0, 0.0),
            |profile| profile.mode = PointerMotionMode::Direct,
            |engine, device, clock| {
                engine.move_to(Point::new(50.0, 0.0), None).unwrap();
                let moves = device.take_moves();
                assert_eq!(moves.len(), 1);
                assert_eq!(moves[0].1, Point::new(50.0, 0.0));
                // Direct keeps its path time (800 µs × 50 px) and gets no approach minimum.
                assert_duration_approx(clock.slept(), Duration::from_millis(40));
            },
        );
    }

    #[rstest]
    fn a_move_onto_the_current_position_waits_no_approach() {
        with_timed_engine(
            Point::new(50.0, 0.0),
            |_| {},
            |engine, device, clock| {
                engine.move_to(Point::new(50.0, 0.0), None).unwrap();
                assert!(device.take_moves().len() <= 1);
                assert_eq!(clock.slept(), Duration::ZERO);
            },
        );
    }

    #[rstest]
    fn a_click_on_the_current_position_waits_no_approach() {
        with_timed_engine(
            Point::new(50.0, 0.0),
            |_| {},
            |engine, device, clock| {
                let started = clock.now();
                engine.click(Some(Point::new(50.0, 0.0)), None, None).unwrap();
                let log = device.take_log();
                let (pressed_at, _) =
                    log.iter().find(|(_, action)| matches!(action, Action::Press(_))).expect("a press");
                assert!(
                    since(*pressed_at, started) < Duration::from_millis(5),
                    "press after {:?}",
                    since(*pressed_at, started)
                );
            },
        );
    }

    #[rstest]
    fn a_one_pixel_move_sends_one_paced_step() {
        with_timed_engine(
            Point::new(0.0, 0.0),
            |_| {},
            |engine, device, clock| {
                let started = clock.now();
                engine.move_to(Point::new(1.0, 0.0), None).unwrap();
                let moves = device.take_moves();
                assert_eq!(moves.len(), 1, "{moves:?}");
                assert_paced_tail(&moves, started, Point::new(1.0, 0.0), 1, Duration::from_millis(20));
            },
        );
    }

    #[rstest]
    #[case::no_steps(0, Duration::from_millis(20))]
    #[case::no_interval(3, Duration::ZERO)]
    fn a_zero_step_count_or_interval_turns_the_approach_off(#[case] steps: u32, #[case] interval: Duration) {
        with_timed_engine(
            Point::new(0.0, 0.0),
            |profile| {
                profile.approach_steps = steps;
                profile.approach_interval = interval;
            },
            |engine, device, clock| {
                let started = clock.now();
                engine.move_to(Point::new(50.0, 0.0), None).unwrap();
                let moves = device.take_moves();
                // The whole path at 1.5 steps per pixel, on its usual 40 ms schedule.
                assert_eq!(moves.len(), 75);
                assert!(gaps(&moves).iter().all(|gap| *gap < Duration::from_millis(10)));
                let took = since(moves.last().unwrap().0, started);
                assert!(took >= Duration::from_millis(35) && took < Duration::from_millis(55), "took {took:?}");
            },
        );
    }

    #[rstest]
    fn a_per_action_override_applies_to_that_move_only() {
        with_timed_engine(
            Point::new(0.0, 0.0),
            |_| {},
            |engine, device, clock| {
                let overrides = PointerOverrides::new().approach_steps(5).approach_interval(Duration::from_millis(30));
                let started = clock.now();
                engine.move_to(Point::new(50.0, 0.0), Some(&overrides)).unwrap();
                assert_paced_tail(&device.take_moves(), started, Point::new(50.0, 0.0), 5, Duration::from_millis(30));

                let started = clock.now();
                engine.move_to(Point::new(100.0, 0.0), None).unwrap();
                let moves = device.take_moves();
                assert_paced_tail(&moves, started, Point::new(100.0, 0.0), 3, Duration::from_millis(20));
                assert!(gaps(&moves[..moves.len() - 3]).iter().all(|gap| *gap < Duration::from_millis(20)));
            },
        );
    }

    #[rstest]
    fn a_short_move_takes_at_least_the_approach_time() {
        with_timed_engine(
            Point::new(0.0, 0.0),
            |_| {},
            |engine, device, clock| {
                let started = clock.now();
                engine.move_to(Point::new(50.0, 0.0), None).unwrap();
                let moves = device.take_moves();
                let took = since(moves.last().unwrap().0, started);
                // 40 ms of path time, raised to the 3 × 20 ms of the approach — not 40 + 60 ms.
                assert!(took >= Duration::from_millis(60), "took {took:?}");
                assert!(took < Duration::from_millis(90), "took {took:?}");
            },
        );
    }

    #[rstest]
    fn a_long_move_keeps_its_duration() {
        with_timed_engine(
            Point::new(0.0, 0.0),
            |_| {},
            |engine, device, clock| {
                let started = clock.now();
                engine.move_to(Point::new(500.0, 0.0), None).unwrap();
                let moves = device.take_moves();
                let took = since(moves.last().unwrap().0, started);
                // 800 µs × 500 px = 400 ms; the approach comes out of it, not on top (460 ms).
                assert!(took >= Duration::from_millis(395), "took {took:?}");
                assert!(took < Duration::from_millis(445), "took {took:?}");
                assert_paced_tail(&moves, started, Point::new(500.0, 0.0), 3, Duration::from_millis(20));
            },
        );
    }

    #[rstest]
    fn a_short_cap_spaces_the_steps_evenly() {
        with_timed_engine(
            Point::new(0.0, 0.0),
            |profile| profile.max_move_duration = Duration::from_millis(30),
            |engine, device, clock| {
                let started = clock.now();
                engine.move_to(Point::new(50.0, 0.0), None).unwrap();
                let moves = device.take_moves();
                let took = since(moves.last().unwrap().0, started);
                // Capped at 30 ms, approach included — not 30 + 60 ms.
                assert!(took < Duration::from_millis(55), "took {took:?}");
                assert_paced_tail(&moves, started, Point::new(50.0, 0.0), 3, Duration::from_millis(10));
            },
        );
    }

    #[rstest]
    fn zero_move_time_means_no_approach() {
        with_timed_engine(
            Point::new(0.0, 0.0),
            |profile| {
                profile.move_time_per_pixel = Duration::ZERO;
                profile.max_move_duration = Duration::ZERO;
            },
            |engine, device, clock| {
                engine.move_to(Point::new(50.0, 0.0), None).unwrap();
                assert_eq!(device.take_moves().len(), 75);
                assert_eq!(clock.slept(), Duration::ZERO);
            },
        );
    }
}
