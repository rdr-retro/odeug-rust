//! Port de `time.*` de Java: reloj del mundo, ciclo celeste y eclipses.
//!
//! La semántica reproduce el código Java original, incluyendo el redondeo de
//! `float`, `Math.floorDiv/floorMod` para valores negativos y la secuencia
//! exacta de `java.util.SplittableRandom` usada por `EclipseController`.

use std::collections::HashMap;

pub const DEFAULT_TICKS_PER_DAY: i64 = 24_000;
pub const DEFAULT_INITIAL_TIME_TICKS: i64 = 0;
pub const DEFAULT_SUNRISE_DURATION_TICKS: i64 = 1_000;
pub const DEFAULT_SUNSET_DURATION_TICKS: i64 = 1_000;

pub const DEFAULT_ECLIPSE_ENABLED: bool = true;
pub const DEFAULT_ECLIPSE_CHANCE_PER_ELIGIBLE_DAY: f64 = 0.035;
pub const DEFAULT_ECLIPSE_DURATION_TICKS: i64 = 900;
pub const DEFAULT_ECLIPSE_FADE_TICKS: i64 = 120;
pub const DEFAULT_ECLIPSE_MIN_COOLDOWN_DAYS: i32 = 7;
pub const DEFAULT_ECLIPSE_MAX_COOLDOWN_DAYS: i32 = 14;
pub const DEFAULT_ECLIPSE_CENTER_TICK: i64 = 6_000;
pub const DEFAULT_ECLIPSE_WINDOW_HALF_SPAN_TICKS: i64 = 500;

pub const RULE_TICKS_PER_DAY: &str = "time_ticks_per_day";
pub const RULE_SUNRISE_DURATION_TICKS: &str = "time_sunrise_duration_ticks";
pub const RULE_SUNSET_DURATION_TICKS: &str = "time_sunset_duration_ticks";
pub const RULE_ECLIPSE_ENABLED: &str = "time_eclipse_enabled";
pub const RULE_ECLIPSE_CHANCE: &str = "time_eclipse_chance";
pub const RULE_ECLIPSE_DURATION_TICKS: &str = "time_eclipse_duration_ticks";
pub const RULE_ECLIPSE_FADE_TICKS: &str = "time_eclipse_fade_ticks";
pub const RULE_ECLIPSE_MIN_COOLDOWN_DAYS: &str = "time_eclipse_min_cooldown_days";
pub const RULE_ECLIPSE_MAX_COOLDOWN_DAYS: &str = "time_eclipse_max_cooldown_days";
pub const RULE_ECLIPSE_CENTER_TICK: &str = "time_eclipse_center_tick";
pub const RULE_ECLIPSE_WINDOW_HALF_SPAN_TICKS: &str = "time_eclipse_window_half_span_ticks";

const DAY_SEED_SALT: i64 = 0x6a09e667f3bcc909;
const DAY_SEED_MULTIPLIER: i64 = 0x9e3779b97f4a7c15u64 as i64;
const GOLDEN_GAMMA: i64 = 0x9e3779b97f4a7c15u64 as i64;

#[inline]
fn clamp_i64(value: i64, min: i64, max: i64) -> i64 {
    // Java: Math.max(min, Math.min(value, max))
    value.min(max).max(min)
}

/// `Math.min(double,double)`: propaga NaN y respeta el cero negativo.
#[inline]
fn java_min_f64(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    if a == b {
        if a == 0.0 && (a.is_sign_negative() || b.is_sign_negative()) {
            return -0.0;
        }
        return a;
    }
    if a < b { a } else { b }
}

/// `Math.max(double,double)`: propaga NaN y respeta el cero positivo.
#[inline]
fn java_max_f64(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    if a == b {
        if a == 0.0 && (a.is_sign_positive() || b.is_sign_positive()) {
            return 0.0;
        }
        return a;
    }
    if a > b { a } else { b }
}

#[inline]
fn java_min_f32(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        return f32::NAN;
    }
    if a == b {
        if a == 0.0 && (a.is_sign_negative() || b.is_sign_negative()) {
            return -0.0;
        }
        return a;
    }
    if a < b { a } else { b }
}

#[inline]
fn java_max_f32(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        return f32::NAN;
    }
    if a == b {
        if a == 0.0 && (a.is_sign_positive() || b.is_sign_positive()) {
            return 0.0;
        }
        return a;
    }
    if a > b { a } else { b }
}

#[inline]
fn clamp_f64(value: f64, min: f64, max: f64) -> f64 {
    java_max_f64(min, java_min_f64(value, max))
}

#[inline]
fn clamp01(value: f32) -> f32 {
    java_max_f32(0.0, java_min_f32(1.0, value))
}

/// Java `Math.floorDiv(long, long)` para divisores positivos y negativos.
pub fn floor_div(x: i64, y: i64) -> i64 {
    let q = x.wrapping_div(y);
    let r = x.wrapping_rem(y);
    if r != 0 && ((x ^ y) < 0) {
        q.wrapping_sub(1)
    } else {
        q
    }
}

/// Java `Math.floorMod(long, long)`.
pub fn floor_mod(x: i64, y: i64) -> i64 {
    let r = x.wrapping_rem(y);
    if r != 0 && ((x ^ y) < 0) {
        r.wrapping_add(y)
    } else {
        r
    }
}

/// Equivalente exacto de `java.util.SplittableRandom`.
pub struct SplittableRandom {
    seed: i64,
    gamma: i64,
}

impl SplittableRandom {
    pub fn new(seed: i64) -> Self {
        Self {
            seed,
            gamma: GOLDEN_GAMMA,
        }
    }

    fn next_seed(&mut self) -> i64 {
        self.seed = self.seed.wrapping_add(self.gamma);
        self.seed
    }

    fn mix64(z: i64) -> i64 {
        let mut z = z;
        z = (z ^ ((z as u64 >> 30) as i64)).wrapping_mul(0xbf58_476d_1ce4_e5b9u64 as i64);
        z = (z ^ ((z as u64 >> 27) as i64)).wrapping_mul(0x94d0_49bb_1331_11ebu64 as i64);
        z ^ ((z as u64 >> 31) as i64)
    }

    fn mix32(z: i64) -> i32 {
        let mut z = z;
        z = (z ^ ((z as u64 >> 33) as i64)).wrapping_mul(0x62A9_D9ED_7997_05F5u64 as i64);
        (((z ^ ((z as u64 >> 28) as i64)).wrapping_mul(0xCB24_D0A5_C88C_35B3u64 as i64)) as u64
            >> 32) as i32
    }

    pub fn next_long(&mut self) -> i64 {
        Self::mix64(self.next_seed())
    }

    /// `nextLong(origin, bound)` tal como lo implementa el JDK.
    pub fn next_long_origin_bound(&mut self, origin: i64, bound: i64) -> i64 {
        let mut r = Self::mix64(self.next_seed());
        if origin < bound {
            let n = bound.wrapping_sub(origin);
            let m = n.wrapping_sub(1);
            if (n & m) == 0 {
                r = (r & m).wrapping_add(origin);
            } else if n > 0 {
                let mut u = (r as u64 >> 1) as i64;
                loop {
                    r = u % n;
                    if u.wrapping_add(m).wrapping_sub(r) >= 0 {
                        break;
                    }
                    u = (Self::mix64(self.next_seed()) as u64 >> 1) as i64;
                }
                r = r.wrapping_add(origin);
            } else {
                while r < origin || r >= bound {
                    r = Self::mix64(self.next_seed());
                }
            }
        }
        r
    }

    pub fn next_int_origin_bound(&mut self, origin: i32, bound: i32) -> i32 {
        let mut r = Self::mix32(self.next_seed());
        if origin < bound {
            let n = bound.wrapping_sub(origin);
            let m = n.wrapping_sub(1);
            if (n & m) == 0 {
                r = (r & m).wrapping_add(origin);
            } else if n > 0 {
                let mut u = (r as u32 >> 1) as i32;
                loop {
                    r = u % n;
                    if u.wrapping_add(m).wrapping_sub(r) >= 0 {
                        break;
                    }
                    u = (Self::mix32(self.next_seed()) as u32 >> 1) as i32;
                }
                r = r.wrapping_add(origin);
            } else {
                while r < origin || r >= bound {
                    r = Self::mix32(self.next_seed());
                }
            }
        }
        r
    }

    pub fn next_double(&mut self) -> f64 {
        ((self.next_long() as u64) >> 11) as f64 * (1.0 / 9007199254740992.0)
    }
}

/// `time.TimeConfig` normalizado en el constructor.
#[derive(Debug, Clone)]
pub struct TimeConfig {
    pub ticks_per_day: i64,
    pub sunrise_duration_ticks: i64,
    pub sunset_duration_ticks: i64,
    pub eclipse_enabled: bool,
    pub eclipse_chance_per_eligible_day: f64,
    pub eclipse_duration_ticks: i64,
    pub eclipse_fade_ticks: i64,
    pub eclipse_min_cooldown_days: i32,
    pub eclipse_max_cooldown_days: i32,
    pub eclipse_center_tick: i64,
    pub eclipse_window_half_span_ticks: i64,
}

impl Default for TimeConfig {
    fn default() -> Self {
        Self::defaults()
    }
}

// Los `record` de Java comparan doubles con `Double.compare`, por lo que
// `NaN` es igual a `NaN` y `-0.0` no es igual a `0.0`. Comparar bits reproduce
// esa semántica.
impl PartialEq for TimeConfig {
    fn eq(&self, other: &Self) -> bool {
        self.ticks_per_day == other.ticks_per_day
            && self.sunrise_duration_ticks == other.sunrise_duration_ticks
            && self.sunset_duration_ticks == other.sunset_duration_ticks
            && self.eclipse_enabled == other.eclipse_enabled
            && self.eclipse_chance_per_eligible_day.to_bits()
                == other.eclipse_chance_per_eligible_day.to_bits()
            && self.eclipse_duration_ticks == other.eclipse_duration_ticks
            && self.eclipse_fade_ticks == other.eclipse_fade_ticks
            && self.eclipse_min_cooldown_days == other.eclipse_min_cooldown_days
            && self.eclipse_max_cooldown_days == other.eclipse_max_cooldown_days
            && self.eclipse_center_tick == other.eclipse_center_tick
            && self.eclipse_window_half_span_ticks == other.eclipse_window_half_span_ticks
    }
}

impl TimeConfig {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        ticks_per_day: i64,
        sunrise_duration_ticks: i64,
        sunset_duration_ticks: i64,
        eclipse_enabled: bool,
        eclipse_chance_per_eligible_day: f64,
        eclipse_duration_ticks: i64,
        eclipse_fade_ticks: i64,
        eclipse_min_cooldown_days: i32,
        eclipse_max_cooldown_days: i32,
        eclipse_center_tick: i64,
        eclipse_window_half_span_ticks: i64,
    ) -> Self {
        let ticks_per_day = ticks_per_day.max(1);
        let sunrise_duration_ticks = clamp_i64(sunrise_duration_ticks, 0, ticks_per_day / 2);
        let sunset_duration_ticks = clamp_i64(sunset_duration_ticks, 0, ticks_per_day / 2);
        let eclipse_chance_per_eligible_day = clamp_f64(eclipse_chance_per_eligible_day, 0.0, 1.0);
        let eclipse_duration_ticks = clamp_i64(eclipse_duration_ticks, 1, ticks_per_day / 2);
        let eclipse_fade_ticks = clamp_i64(eclipse_fade_ticks, 0, eclipse_duration_ticks / 2);
        let eclipse_min_cooldown_days = eclipse_min_cooldown_days.max(0);
        let eclipse_max_cooldown_days = eclipse_max_cooldown_days.max(eclipse_min_cooldown_days);
        let eclipse_center_tick = clamp_i64(eclipse_center_tick, 0, ticks_per_day - 1);
        let eclipse_window_half_span_ticks =
            clamp_i64(eclipse_window_half_span_ticks, 0, ticks_per_day / 4);
        Self {
            ticks_per_day,
            sunrise_duration_ticks,
            sunset_duration_ticks,
            eclipse_enabled,
            eclipse_chance_per_eligible_day,
            eclipse_duration_ticks,
            eclipse_fade_ticks,
            eclipse_min_cooldown_days,
            eclipse_max_cooldown_days,
            eclipse_center_tick,
            eclipse_window_half_span_ticks,
        }
    }

    pub fn defaults() -> Self {
        Self::new(
            DEFAULT_TICKS_PER_DAY,
            DEFAULT_SUNRISE_DURATION_TICKS,
            DEFAULT_SUNSET_DURATION_TICKS,
            DEFAULT_ECLIPSE_ENABLED,
            DEFAULT_ECLIPSE_CHANCE_PER_ELIGIBLE_DAY,
            DEFAULT_ECLIPSE_DURATION_TICKS,
            DEFAULT_ECLIPSE_FADE_TICKS,
            DEFAULT_ECLIPSE_MIN_COOLDOWN_DAYS,
            DEFAULT_ECLIPSE_MAX_COOLDOWN_DAYS,
            DEFAULT_ECLIPSE_CENTER_TICK,
            DEFAULT_ECLIPSE_WINDOW_HALF_SPAN_TICKS,
        )
    }

    pub fn from_world_rules(rules: &HashMap<String, String>) -> Self {
        let defaults = Self::defaults();
        Self::new(
            parse_long_rule(rules, RULE_TICKS_PER_DAY, defaults.ticks_per_day),
            parse_long_rule(
                rules,
                RULE_SUNRISE_DURATION_TICKS,
                defaults.sunrise_duration_ticks,
            ),
            parse_long_rule(
                rules,
                RULE_SUNSET_DURATION_TICKS,
                defaults.sunset_duration_ticks,
            ),
            parse_boolean_rule(rules, RULE_ECLIPSE_ENABLED, defaults.eclipse_enabled),
            parse_double_rule(
                rules,
                RULE_ECLIPSE_CHANCE,
                defaults.eclipse_chance_per_eligible_day,
            ),
            parse_long_rule(
                rules,
                RULE_ECLIPSE_DURATION_TICKS,
                defaults.eclipse_duration_ticks,
            ),
            parse_long_rule(rules, RULE_ECLIPSE_FADE_TICKS, defaults.eclipse_fade_ticks),
            parse_int_rule(
                rules,
                RULE_ECLIPSE_MIN_COOLDOWN_DAYS,
                defaults.eclipse_min_cooldown_days,
            ),
            parse_int_rule(
                rules,
                RULE_ECLIPSE_MAX_COOLDOWN_DAYS,
                defaults.eclipse_max_cooldown_days,
            ),
            parse_long_rule(
                rules,
                RULE_ECLIPSE_CENTER_TICK,
                defaults.eclipse_center_tick,
            ),
            parse_long_rule(
                rules,
                RULE_ECLIPSE_WINDOW_HALF_SPAN_TICKS,
                defaults.eclipse_window_half_span_ticks,
            ),
        )
    }

    /// Devuelve las reglas en el mismo orden de inserción que el `LinkedHashMap`
    /// de Java. Como `HashMap` no conserva orden, se devuelve un `Vec`.
    pub fn to_world_rules(&self) -> Vec<(String, String)> {
        vec![
            (
                RULE_TICKS_PER_DAY.to_string(),
                self.ticks_per_day.to_string(),
            ),
            (
                RULE_SUNRISE_DURATION_TICKS.to_string(),
                self.sunrise_duration_ticks.to_string(),
            ),
            (
                RULE_SUNSET_DURATION_TICKS.to_string(),
                self.sunset_duration_ticks.to_string(),
            ),
            (
                RULE_ECLIPSE_ENABLED.to_string(),
                self.eclipse_enabled.to_string(),
            ),
            (
                RULE_ECLIPSE_CHANCE.to_string(),
                java_double_to_string(self.eclipse_chance_per_eligible_day),
            ),
            (
                RULE_ECLIPSE_DURATION_TICKS.to_string(),
                self.eclipse_duration_ticks.to_string(),
            ),
            (
                RULE_ECLIPSE_FADE_TICKS.to_string(),
                self.eclipse_fade_ticks.to_string(),
            ),
            (
                RULE_ECLIPSE_MIN_COOLDOWN_DAYS.to_string(),
                self.eclipse_min_cooldown_days.to_string(),
            ),
            (
                RULE_ECLIPSE_MAX_COOLDOWN_DAYS.to_string(),
                self.eclipse_max_cooldown_days.to_string(),
            ),
            (
                RULE_ECLIPSE_CENTER_TICK.to_string(),
                self.eclipse_center_tick.to_string(),
            ),
            (
                RULE_ECLIPSE_WINDOW_HALF_SPAN_TICKS.to_string(),
                self.eclipse_window_half_span_ticks.to_string(),
            ),
        ]
    }

    pub fn midday_tick(&self) -> i64 {
        self.ticks_per_day / 4
    }

    pub fn sunset_start_tick(&self) -> i64 {
        self.ticks_per_day / 2
    }
}

/// Java `Double.toString` produce al menos un decimal (`0.035`, `1.0`).
fn java_double_to_string(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 {
        format!("{value:.1}")
    } else {
        format!("{value}")
    }
}

fn parse_long_rule(rules: &HashMap<String, String>, key: &str, default_value: i64) -> i64 {
    match rules.get(key) {
        Some(raw) => {
            // Long.parseLong acepta signo y dígitos decimales sin espacios.
            raw.parse::<i64>().unwrap_or(default_value)
        }
        None => default_value,
    }
}

fn parse_int_rule(rules: &HashMap<String, String>, key: &str, default_value: i32) -> i32 {
    match rules.get(key) {
        Some(raw) => raw.parse::<i32>().unwrap_or(default_value),
        None => default_value,
    }
}

fn parse_double_rule(rules: &HashMap<String, String>, key: &str, default_value: f64) -> f64 {
    match rules.get(key) {
        Some(raw) => raw.parse::<f64>().unwrap_or(default_value),
        None => default_value,
    }
}

fn parse_boolean_rule(rules: &HashMap<String, String>, key: &str, default_value: bool) -> bool {
    match rules.get(key) {
        // Boolean.parseBoolean sólo considera "true" (sin distinguir mayúsculas).
        Some(raw) => raw.eq_ignore_ascii_case("true"),
        None => default_value,
    }
}

/// `time.WorldTime`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldTime {
    total_ticks: i64,
    paused: bool,
}

impl Default for WorldTime {
    fn default() -> Self {
        Self::new(DEFAULT_INITIAL_TIME_TICKS, false)
    }
}

impl WorldTime {
    pub fn new(total_ticks: i64, paused: bool) -> Self {
        Self {
            total_ticks: total_ticks.max(0),
            paused,
        }
    }

    pub fn tick(&mut self) {
        self.advance_ticks(1);
    }

    pub fn advance_ticks(&mut self, ticks: i64) {
        if self.paused || ticks <= 0 {
            return;
        }
        self.total_ticks = self.total_ticks.wrapping_add(ticks);
    }

    pub fn reset(&mut self) {
        self.total_ticks = DEFAULT_INITIAL_TIME_TICKS;
        self.paused = false;
    }

    pub fn time(&self) -> i64 {
        self.total_ticks
    }

    pub fn set_time(&mut self, total_ticks: i64) {
        self.total_ticks = total_ticks.max(0);
    }

    pub fn day_time(&self, ticks_per_day: i64) -> i64 {
        floor_mod(self.total_ticks, ticks_per_day.max(1))
    }

    pub fn day_index(&self, ticks_per_day: i64) -> i64 {
        floor_div(self.total_ticks, ticks_per_day.max(1))
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }
}

/// Funciones estáticas de `time.CelestialCycle`.
pub struct CelestialCycle;

impl CelestialCycle {
    pub fn get_day_time(total_ticks: i64, ticks_per_day: i64) -> i64 {
        floor_mod(total_ticks, ticks_per_day.max(1))
    }

    pub fn get_day_progress(total_ticks: i64, ticks_per_day: i64) -> f32 {
        let safe_ticks_per_day = ticks_per_day.max(1);
        Self::get_day_time(total_ticks, safe_ticks_per_day) as f32 / safe_ticks_per_day as f32
    }

    pub fn get_sun_angle_degrees(total_ticks: i64, ticks_per_day: i64) -> f32 {
        wrap_degrees(Self::get_day_progress(total_ticks, ticks_per_day) * 360.0)
    }

    pub fn get_moon_angle_degrees(total_ticks: i64, ticks_per_day: i64) -> f32 {
        wrap_degrees(Self::get_sun_angle_degrees(total_ticks, ticks_per_day) + 180.0)
    }

    pub fn is_day(total_ticks: i64, config: &TimeConfig) -> bool {
        Self::get_daylight_strength(total_ticks, config) >= 0.5
    }

    pub fn is_night(total_ticks: i64, config: &TimeConfig) -> bool {
        Self::get_daylight_strength(total_ticks, config) <= 0.1
    }

    pub fn get_daylight_strength(total_ticks: i64, config: &TimeConfig) -> f32 {
        let day_time = Self::get_day_time(total_ticks, config.ticks_per_day);
        let sunrise_end = config.sunrise_duration_ticks;
        let sunset_start = config.sunset_start_tick();
        let sunset_end = config
            .ticks_per_day
            .min(sunset_start.wrapping_add(config.sunset_duration_ticks));

        if sunrise_end > 0 && day_time < sunrise_end {
            return smoothstep(day_time as f32 / sunrise_end as f32);
        }
        if day_time < sunset_start {
            return 1.0;
        }
        if day_time < sunset_end && sunset_end > sunset_start {
            let sunset_progress =
                (day_time - sunset_start) as f32 / (sunset_end - sunset_start) as f32;
            return 1.0 - smoothstep(sunset_progress);
        }
        0.0
    }

    pub fn get_twilight_strength(total_ticks: i64, config: &TimeConfig) -> f32 {
        let day_time = Self::get_day_time(total_ticks, config.ticks_per_day);
        let sunrise_duration = config.sunrise_duration_ticks;
        let sunset_start = config.sunset_start_tick();
        let sunset_duration = config.sunset_duration_ticks;

        let mut sunrise_twilight = 0.0f32;
        if sunrise_duration > 0 && day_time < sunrise_duration {
            let progress = day_time as f32 / sunrise_duration as f32;
            sunrise_twilight = (std::f64::consts::PI * clamp01(progress) as f64).sin() as f32;
        }

        let mut sunset_twilight = 0.0f32;
        if sunset_duration > 0
            && day_time >= sunset_start
            && day_time < sunset_start.wrapping_add(sunset_duration)
        {
            let progress = (day_time - sunset_start) as f32 / sunset_duration as f32;
            sunset_twilight = (std::f64::consts::PI * clamp01(progress) as f64).sin() as f32;
        }

        clamp01(sunrise_twilight.max(sunset_twilight))
    }
}

fn smoothstep(value: f32) -> f32 {
    let t = clamp01(value);
    t * t * (3.0 - 2.0 * t)
}

fn wrap_degrees(degrees: f32) -> f32 {
    let wrapped = degrees % 360.0;
    if wrapped < 0.0 {
        wrapped + 360.0
    } else {
        wrapped
    }
}

/// `time.EclipseController`.
#[derive(Debug, Clone)]
pub struct EclipseController {
    config: TimeConfig,
    world_seed: i64,
    last_evaluated_day: i64,
    scheduled_eclipse_start_tick: i64,
    scheduled_eclipse_end_tick: i64,
    cooldown_days_remaining: i32,
}

impl EclipseController {
    pub fn new(config: Option<TimeConfig>, world_seed: i64) -> Self {
        Self {
            config: config.unwrap_or_default(),
            world_seed,
            last_evaluated_day: -1,
            scheduled_eclipse_start_tick: -1,
            scheduled_eclipse_end_tick: -1,
            cooldown_days_remaining: 0,
        }
    }

    pub fn reset(&mut self) {
        self.last_evaluated_day = -1;
        self.scheduled_eclipse_start_tick = -1;
        self.scheduled_eclipse_end_tick = -1;
        self.cooldown_days_remaining = 0;
    }

    pub fn restore(&mut self, snapshot: &TimeStateSnapshot) {
        if snapshot.schema_version != TimeStateSnapshot::SCHEMA_VERSION {
            self.reset();
            return;
        }
        self.last_evaluated_day = snapshot.last_evaluated_day;
        self.scheduled_eclipse_start_tick = snapshot.scheduled_eclipse_start_tick;
        self.scheduled_eclipse_end_tick = snapshot.scheduled_eclipse_end_tick;
        self.cooldown_days_remaining = snapshot.cooldown_days_remaining;
    }

    pub fn synchronize(&mut self, total_ticks: i64) {
        if !self.config.eclipse_enabled {
            self.reset();
            return;
        }

        let safe_total_ticks = total_ticks.max(0);
        let target_day = floor_div(safe_total_ticks, self.config.ticks_per_day);
        if target_day < self.last_evaluated_day {
            self.rebuild_state(target_day);
        } else {
            let mut day = self.last_evaluated_day.wrapping_add(1);
            while day <= target_day {
                self.evaluate_day(day);
                day = day.wrapping_add(1);
            }
        }

        if self.scheduled_eclipse_end_tick >= 0
            && safe_total_ticks >= self.scheduled_eclipse_end_tick
        {
            let eclipse_day =
                floor_div(self.scheduled_eclipse_start_tick, self.config.ticks_per_day);
            if target_day > eclipse_day {
                self.scheduled_eclipse_start_tick = -1;
                self.scheduled_eclipse_end_tick = -1;
            }
        }
    }

    pub fn is_eclipse_active(&self, total_ticks: i64) -> bool {
        if !self.config.eclipse_enabled {
            return false;
        }
        let safe_total_ticks = total_ticks.max(0);
        self.scheduled_eclipse_start_tick >= 0
            && safe_total_ticks >= self.scheduled_eclipse_start_tick
            && safe_total_ticks < self.scheduled_eclipse_end_tick
    }

    pub fn get_eclipse_strength(&self, total_ticks: i64) -> f32 {
        if !self.is_eclipse_active(total_ticks) {
            return 0.0;
        }

        let safe_total_ticks = total_ticks.max(0);
        let fade_ticks = self.config.eclipse_fade_ticks.max(0);
        if fade_ticks == 0 {
            return 1.0;
        }

        let elapsed = safe_total_ticks - self.scheduled_eclipse_start_tick;
        let remaining = self.scheduled_eclipse_end_tick - safe_total_ticks;
        let fade_in = (elapsed as f32 / fade_ticks as f32).min(1.0);
        let fade_out = (remaining as f32 / fade_ticks as f32).min(1.0);
        clamp01(fade_in.min(fade_out))
    }

    pub fn scheduled_eclipse_start_tick(&self) -> i64 {
        self.scheduled_eclipse_start_tick
    }

    pub fn scheduled_eclipse_end_tick(&self) -> i64 {
        self.scheduled_eclipse_end_tick
    }

    pub fn last_evaluated_day(&self) -> i64 {
        self.last_evaluated_day
    }

    pub fn cooldown_days_remaining(&self) -> i32 {
        self.cooldown_days_remaining
    }

    fn rebuild_state(&mut self, target_day: i64) {
        self.reset();
        let mut day = 0;
        while day <= target_day {
            self.evaluate_day(day);
            day = day.wrapping_add(1);
        }
    }

    fn evaluate_day(&mut self, day_index: i64) {
        self.last_evaluated_day = day_index;

        if self.scheduled_eclipse_end_tick >= 0 {
            let scheduled_day =
                floor_div(self.scheduled_eclipse_start_tick, self.config.ticks_per_day);
            if day_index > scheduled_day {
                self.scheduled_eclipse_start_tick = -1;
                self.scheduled_eclipse_end_tick = -1;
            }
        }

        if self.cooldown_days_remaining > 0 {
            self.cooldown_days_remaining -= 1;
            return;
        }

        let mut random = SplittableRandom::new(self.mix_day_seed(day_index));
        if random.next_double() > self.config.eclipse_chance_per_eligible_day {
            return;
        }

        let latest_start = 0i64.max(
            self.config
                .ticks_per_day
                .wrapping_sub(self.config.eclipse_duration_ticks),
        );
        let base_center_tick = clamp_i64(
            self.config.eclipse_center_tick,
            0,
            self.config.ticks_per_day.wrapping_sub(1),
        );
        let jitter = if self.config.eclipse_window_half_span_ticks <= 0 {
            0
        } else {
            random.next_long_origin_bound(
                self.config.eclipse_window_half_span_ticks.wrapping_neg(),
                self.config.eclipse_window_half_span_ticks.wrapping_add(1),
            )
        };
        let candidate_center = clamp_i64(
            base_center_tick.wrapping_add(jitter),
            0,
            self.config.ticks_per_day.wrapping_sub(1),
        );
        let start_in_day = clamp_i64(
            candidate_center.wrapping_sub(self.config.eclipse_duration_ticks / 2),
            0,
            latest_start,
        );

        self.scheduled_eclipse_start_tick = day_index
            .wrapping_mul(self.config.ticks_per_day)
            .wrapping_add(start_in_day);
        self.scheduled_eclipse_end_tick = self
            .scheduled_eclipse_start_tick
            .wrapping_add(self.config.eclipse_duration_ticks);
        self.cooldown_days_remaining = self.random_cooldown(&mut random);
    }

    fn random_cooldown(&self, random: &mut SplittableRandom) -> i32 {
        let min = self.config.eclipse_min_cooldown_days;
        let max = self.config.eclipse_max_cooldown_days;
        if max <= min {
            return min;
        }
        random.next_int_origin_bound(min, max.wrapping_add(1))
    }

    fn mix_day_seed(&self, day_index: i64) -> i64 {
        let mut value =
            self.world_seed ^ DAY_SEED_SALT ^ day_index.wrapping_mul(DAY_SEED_MULTIPLIER);
        value ^= (value as u64 >> 30) as i64;
        value = value.wrapping_mul(0xbf58_476d_1ce4_e5b9u64 as i64);
        value ^= (value as u64 >> 27) as i64;
        value = value.wrapping_mul(0x94d0_49bb_1331_11ebu64 as i64);
        value ^= (value as u64 >> 31) as i64;
        value
    }
}

/// `time.TimeStateSnapshot`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeStateSnapshot {
    pub schema_version: i32,
    pub total_ticks: i64,
    pub paused: bool,
    pub last_evaluated_day: i64,
    pub scheduled_eclipse_start_tick: i64,
    pub scheduled_eclipse_end_tick: i64,
    pub cooldown_days_remaining: i32,
}

impl TimeStateSnapshot {
    pub const SCHEMA_VERSION: i32 = 1;

    pub fn new(
        schema_version: i32,
        total_ticks: i64,
        paused: bool,
        last_evaluated_day: i64,
        scheduled_eclipse_start_tick: i64,
        scheduled_eclipse_end_tick: i64,
        cooldown_days_remaining: i32,
    ) -> Self {
        Self {
            schema_version,
            total_ticks: total_ticks.max(0),
            paused,
            last_evaluated_day: last_evaluated_day.max(-1),
            scheduled_eclipse_start_tick: scheduled_eclipse_start_tick.max(-1),
            scheduled_eclipse_end_tick: scheduled_eclipse_end_tick.max(-1),
            cooldown_days_remaining: cooldown_days_remaining.max(0),
        }
    }

    pub fn initial() -> Self {
        Self::new(
            Self::SCHEMA_VERSION,
            DEFAULT_INITIAL_TIME_TICKS,
            false,
            -1,
            -1,
            -1,
            0,
        )
    }
}

impl Default for TimeStateSnapshot {
    fn default() -> Self {
        Self::initial()
    }
}

/// `time.TimeSystem`.
#[derive(Debug, Clone)]
pub struct TimeSystem {
    config: TimeConfig,
    world_time: WorldTime,
    eclipse_controller: EclipseController,
}

impl TimeSystem {
    pub fn new(world_seed: i64) -> Self {
        Self::with_config(world_seed, None)
    }

    pub fn with_config(world_seed: i64, config: Option<TimeConfig>) -> Self {
        let config = config.unwrap_or_default();
        let world_time = WorldTime::default();
        let mut eclipse_controller = EclipseController::new(Some(config.clone()), world_seed);
        eclipse_controller.synchronize(world_time.time());
        Self {
            config,
            world_time,
            eclipse_controller,
        }
    }

    pub fn tick(&mut self) {
        if self.world_time.is_paused() {
            return;
        }
        self.world_time.tick();
        self.eclipse_controller.synchronize(self.world_time.time());
    }

    pub fn advance_ticks(&mut self, ticks: i64) {
        if ticks <= 0 {
            return;
        }
        self.world_time.advance_ticks(ticks);
        self.eclipse_controller.synchronize(self.world_time.time());
    }

    pub fn reset(&mut self) {
        self.world_time.reset();
        self.eclipse_controller.reset();
        self.eclipse_controller.synchronize(self.world_time.time());
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.world_time.set_paused(paused);
    }

    pub fn is_paused(&self) -> bool {
        self.world_time.is_paused()
    }

    pub fn set_time(&mut self, ticks: i64) {
        self.world_time.set_time(ticks);
        self.eclipse_controller.synchronize(self.world_time.time());
    }

    pub fn time(&self) -> i64 {
        self.world_time.time()
    }

    pub fn day_time(&self) -> i64 {
        self.world_time.day_time(self.config.ticks_per_day)
    }

    pub fn day_index(&self) -> i64 {
        self.world_time.day_index(self.config.ticks_per_day)
    }

    pub fn time_of_day(&self) -> f32 {
        CelestialCycle::get_day_progress(self.time(), self.config.ticks_per_day)
    }

    pub fn sun_angle(&self) -> f32 {
        CelestialCycle::get_sun_angle_degrees(self.time(), self.config.ticks_per_day)
    }

    pub fn moon_angle(&self) -> f32 {
        CelestialCycle::get_moon_angle_degrees(self.time(), self.config.ticks_per_day)
    }

    pub fn is_day(&self) -> bool {
        CelestialCycle::is_day(self.time(), &self.config)
    }

    pub fn is_night(&self) -> bool {
        CelestialCycle::is_night(self.time(), &self.config)
    }

    pub fn daylight_strength(&self) -> f32 {
        CelestialCycle::get_daylight_strength(self.time(), &self.config)
    }

    pub fn twilight_strength(&self) -> f32 {
        CelestialCycle::get_twilight_strength(self.time(), &self.config)
    }

    pub fn is_eclipse_active(&self) -> bool {
        self.eclipse_controller.is_eclipse_active(self.time())
    }

    pub fn eclipse_strength(&self) -> f32 {
        self.eclipse_controller.get_eclipse_strength(self.time())
    }

    pub fn config(&self) -> &TimeConfig {
        &self.config
    }

    pub fn snapshot(&self) -> TimeStateSnapshot {
        TimeStateSnapshot::new(
            TimeStateSnapshot::SCHEMA_VERSION,
            self.world_time.time(),
            self.world_time.is_paused(),
            self.eclipse_controller.last_evaluated_day(),
            self.eclipse_controller.scheduled_eclipse_start_tick(),
            self.eclipse_controller.scheduled_eclipse_end_tick(),
            self.eclipse_controller.cooldown_days_remaining(),
        )
    }

    pub fn load_snapshot(&mut self, snapshot: Option<TimeStateSnapshot>) {
        let effective = snapshot.unwrap_or_else(TimeStateSnapshot::initial);
        self.world_time.set_time(effective.total_ticks);
        self.world_time.set_paused(effective.paused);
        self.eclipse_controller.restore(&effective);
        self.eclipse_controller.synchronize(self.world_time.time());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_progress_wraps_negative_ticks() {
        assert_eq!(CelestialCycle::get_day_time(-1, 24_000), 23_999);
        assert_eq!(CelestialCycle::get_day_time(-24_000, 24_000), 0);
        assert!((CelestialCycle::get_day_progress(6_000, 24_000) - 0.25).abs() < 1e-6);
    }

    #[test]
    fn default_daylight_matches_java_curve() {
        let config = TimeConfig::defaults();
        assert_eq!(CelestialCycle::get_daylight_strength(6_000, &config), 1.0);
        assert_eq!(CelestialCycle::get_daylight_strength(18_000, &config), 0.0);
        assert_eq!(CelestialCycle::get_daylight_strength(0, &config), 0.0);
        assert!((CelestialCycle::get_daylight_strength(500, &config) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn eclipse_sequence_is_deterministic() {
        let mut controller = EclipseController::new(None, 42);
        controller.synchronize(0);
        let first = controller.snapshot_for_test();
        let mut again = EclipseController::new(None, 42);
        again.synchronize(0);
        assert_eq!(first, again.snapshot_for_test());
    }

    #[test]
    fn time_state_snapshot_clamps_fields() {
        let snapshot = TimeStateSnapshot::new(1, -5, true, -9, -9, -9, -3);
        assert_eq!(snapshot.total_ticks, 0);
        assert_eq!(snapshot.last_evaluated_day, -1);
        assert_eq!(snapshot.scheduled_eclipse_start_tick, -1);
        assert_eq!(snapshot.cooldown_days_remaining, 0);
    }

    impl EclipseController {
        fn snapshot_for_test(&self) -> (i64, i64, i64, i32) {
            (
                self.last_evaluated_day,
                self.scheduled_eclipse_start_tick,
                self.scheduled_eclipse_end_tick,
                self.cooldown_days_remaining,
            )
        }
    }
}
