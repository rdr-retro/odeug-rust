//! Comparación contra fixtures generados por el código Java original.
//!
//! El archivo `tests/fixtures/time.jsonl` se produce con
//! `tools/ref/TimeFixture.java` ejecutado sobre el bytecode de `../odeug`.

use odeug_rust::time::{
    CelestialCycle, EclipseController, SplittableRandom, TimeConfig, TimeStateSnapshot, TimeSystem,
    WorldTime,
};
use serde_json::Value;
use std::collections::HashMap;

fn fixtures() -> Vec<Value> {
    let raw = include_str!("fixtures/time.jsonl");
    raw.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("fixture JSON válido"))
        .collect()
}

fn cycle_config_at(index: usize) -> TimeConfig {
    match index {
        0 => TimeConfig::defaults(),
        1 => TimeConfig::new(1, 0, 0, true, 0.0, 1, 0, 0, 0, 0, 0),
        2 => TimeConfig::new(101, 10, 20, true, 0.25, 17, 3, 2, 4, 55, 7),
        3 => TimeConfig::new(24_000, 0, 0, true, 0.0, 1, 0, 0, 0, 0, 0),
        4 => TimeConfig::new(24_000, 12_000, 12_000, true, 0.0, 1, 0, 0, 0, 0, 0),
        other => panic!("configIndex de ciclo inesperado: {other}"),
    }
}

fn eclipse_config_at(index: usize) -> TimeConfig {
    match index {
        0 => TimeConfig::defaults(),
        1 => TimeConfig::new(2_400, 100, 200, true, 1.0, 400, 50, 0, 0, 1_200, 100),
        2 => TimeConfig::new(2_400, 100, 200, true, 0.5, 400, 50, 2, 5, 1_200, 100),
        3 => TimeConfig::new(2_400, 100, 200, false, 1.0, 400, 50, 0, 0, 1_200, 100),
        4 => TimeConfig::new(1, 0, 0, true, 1.0, 1, 0, 0, 0, 0, 0),
        other => panic!("configIndex de eclipse inesperado: {other}"),
    }
}

fn as_i64(value: &Value, key: &str) -> i64 {
    value[key]
        .as_i64()
        .unwrap_or_else(|| panic!("{key} no es i64"))
}

fn assert_f32_bits(expected: i64, actual: f32, context: &str) {
    assert_eq!(
        expected as i32,
        actual.to_bits() as i32,
        "{context}: bits Java={} Rust={} ({actual})",
        expected as i32,
        actual.to_bits() as i32
    );
}

fn config_from_json(value: &Value) -> TimeConfig {
    TimeConfig::new(
        as_i64(value, "ticksPerDay"),
        as_i64(value, "sunrise"),
        as_i64(value, "sunset"),
        value["eclipseEnabled"].as_bool().unwrap(),
        f64::from_bits(value["chanceBits"].as_u64().unwrap()),
        as_i64(value, "eclipseDuration"),
        as_i64(value, "eclipseFade"),
        as_i64(value, "minCooldown") as i32,
        as_i64(value, "maxCooldown") as i32,
        as_i64(value, "center"),
        as_i64(value, "halfSpan"),
    )
}

fn assert_config_eq(expected: &Value, actual: &TimeConfig, context: &str) {
    let want = config_from_json(expected);
    assert_eq!(want, *actual, "{context}");
}

#[test]
fn splittable_random_matches_java() {
    let mut checked = 0;
    for fixture in fixtures() {
        match fixture["kind"].as_str().unwrap() {
            "rng" => {
                let seed = as_i64(&fixture, "seed");
                let mut rng = SplittableRandom::new(seed);
                for (index, expected) in fixture["longs"].as_array().unwrap().iter().enumerate() {
                    assert_eq!(
                        rng.next_long(),
                        expected.as_i64().unwrap(),
                        "seed {seed} nextLong #{index}"
                    );
                }
                for (index, expected) in
                    fixture["doubleBits"].as_array().unwrap().iter().enumerate()
                {
                    let bits = rng.next_double().to_bits();
                    assert_eq!(
                        bits,
                        expected.as_u64().unwrap(),
                        "seed {seed} nextDouble #{index}"
                    );
                }
                checked += 1;
            }
            "rngRange" => {
                let seed = as_i64(&fixture, "seed");
                let values = fixture["values"].as_array().unwrap();
                let mut rng = SplittableRandom::new(seed);
                let mut cursor = 0;
                while cursor < values.len() {
                    let origin = values[cursor].as_i64().unwrap();
                    let bound = values[cursor + 1].as_i64().unwrap();
                    let expected = values[cursor + 2].as_i64().unwrap();
                    let actual = if cursor < 6 * 3 {
                        rng.next_long_origin_bound(origin, bound)
                    } else {
                        rng.next_int_origin_bound(origin as i32, bound as i32) as i64
                    };
                    assert_eq!(
                        actual, expected,
                        "seed {seed} rango ({origin},{bound}) cursor {cursor}"
                    );
                    cursor += 3;
                }
                checked += 1;
            }
            _ => {}
        }
    }
    assert!(checked > 0);
}

#[test]
fn config_normalization_and_rules_match_java() {
    let mut names = Vec::new();
    for fixture in fixtures() {
        if fixture["kind"] != "config" {
            continue;
        }
        let name = fixture["name"].as_str().unwrap();
        names.push(name.to_string());
        let expected = &fixture["config"];
        let actual = if let Some(raw) = fixture["raw"].as_object() {
            TimeConfig::new(
                raw["ticksPerDay"].as_i64().unwrap(),
                raw["sunrise"].as_i64().unwrap(),
                raw["sunset"].as_i64().unwrap(),
                raw["eclipseEnabled"].as_bool().unwrap(),
                raw["chance"].as_f64().unwrap(),
                raw["eclipseDuration"].as_i64().unwrap(),
                raw["eclipseFade"].as_i64().unwrap(),
                raw["minCooldown"].as_i64().unwrap() as i32,
                raw["maxCooldown"].as_i64().unwrap() as i32,
                raw["center"].as_i64().unwrap(),
                raw["halfSpan"].as_i64().unwrap(),
            )
        } else if let Some(rules) = fixture["inputRules"].as_object() {
            let rules: HashMap<String, String> = rules
                .iter()
                .map(|(key, value)| (key.clone(), value.as_str().unwrap().to_string()))
                .collect();
            TimeConfig::from_world_rules(&rules)
        } else {
            TimeConfig::defaults()
        };
        assert_config_eq(expected, &actual, name);

        let expected_rules = fixture["rules"].as_object().unwrap();
        let actual_rules: HashMap<String, String> = actual.to_world_rules().into_iter().collect();
        for (key, value) in expected_rules {
            assert_eq!(
                actual_rules.get(key).map(String::as_str),
                value.as_str(),
                "regla {key} de {name}"
            );
        }
    }
    assert_eq!(names.len(), 7, "fixtures de configuración: {names:?}");
}

#[test]
fn celestial_cycle_matches_java() {
    let mut checked = 0;
    for fixture in fixtures() {
        if fixture["kind"] != "cycle" {
            continue;
        }
        let config = cycle_config_at(fixture["configIndex"].as_u64().unwrap() as usize);
        let total = as_i64(&fixture, "totalTicks");
        let context = format!("configIndex {} total {total}", fixture["configIndex"]);
        assert_eq!(
            CelestialCycle::get_day_time(total, config.ticks_per_day),
            as_i64(&fixture, "dayTime"),
            "dayTime {context}"
        );
        assert_f32_bits(
            as_i64(&fixture, "progressBits"),
            CelestialCycle::get_day_progress(total, config.ticks_per_day),
            &format!("progress {context}"),
        );
        assert_f32_bits(
            as_i64(&fixture, "sunBits"),
            CelestialCycle::get_sun_angle_degrees(total, config.ticks_per_day),
            &format!("sun {context}"),
        );
        assert_f32_bits(
            as_i64(&fixture, "moonBits"),
            CelestialCycle::get_moon_angle_degrees(total, config.ticks_per_day),
            &format!("moon {context}"),
        );
        assert_f32_bits(
            as_i64(&fixture, "daylightBits"),
            CelestialCycle::get_daylight_strength(total, &config),
            &format!("daylight {context}"),
        );
        assert_f32_bits(
            as_i64(&fixture, "twilightBits"),
            CelestialCycle::get_twilight_strength(total, &config),
            &format!("twilight {context}"),
        );
        assert_eq!(
            fixture["isDay"].as_bool().unwrap(),
            CelestialCycle::is_day(total, &config),
            "isDay {context}"
        );
        assert_eq!(
            fixture["isNight"].as_bool().unwrap(),
            CelestialCycle::is_night(total, &config),
            "isNight {context}"
        );
        checked += 1;
    }
    assert!(checked > 100, "casos de ciclo: {checked}");
}

#[test]
fn eclipse_controller_matches_java() {
    let mut checked = 0;
    for fixture in fixtures() {
        match fixture["kind"].as_str().unwrap() {
            "eclipse" => {
                let config = eclipse_config_at(fixture["configIndex"].as_u64().unwrap() as usize);
                let seed = as_i64(&fixture, "seed");
                let ticks = as_i64(&fixture, "ticks");
                let mut controller = EclipseController::new(Some(config), seed);
                controller.synchronize(ticks);
                let context = format!("seed {seed} ticks {ticks}");
                assert_eq!(
                    controller.last_evaluated_day(),
                    as_i64(&fixture, "lastDay"),
                    "lastDay {context}"
                );
                assert_eq!(
                    controller.scheduled_eclipse_start_tick(),
                    as_i64(&fixture, "start"),
                    "start {context}"
                );
                assert_eq!(
                    controller.scheduled_eclipse_end_tick(),
                    as_i64(&fixture, "end"),
                    "end {context}"
                );
                assert_eq!(
                    controller.cooldown_days_remaining(),
                    as_i64(&fixture, "cooldown") as i32,
                    "cooldown {context}"
                );
                assert_eq!(
                    controller.is_eclipse_active(ticks),
                    fixture["active"].as_bool().unwrap(),
                    "active {context}"
                );
                assert_f32_bits(
                    as_i64(&fixture, "strengthBits"),
                    controller.get_eclipse_strength(ticks),
                    &format!("strength {context}"),
                );
                checked += 1;
            }
            "eclipseProbe" => {
                let config = eclipse_config_at(fixture["configIndex"].as_u64().unwrap() as usize);
                let seed = as_i64(&fixture, "seed");
                let synced = as_i64(&fixture, "syncedTicks");
                let probe = as_i64(&fixture, "probeTicks");
                let mut controller = EclipseController::new(Some(config), seed);
                controller.synchronize(synced);
                let context = format!("seed {seed} synced {synced} probe {probe}");
                assert_eq!(
                    controller.is_eclipse_active(probe),
                    fixture["active"].as_bool().unwrap(),
                    "probe active {context}"
                );
                assert_f32_bits(
                    as_i64(&fixture, "strengthBits"),
                    controller.get_eclipse_strength(probe),
                    &format!("probe strength {context}"),
                );
            }
            "eclipseRestore" => {
                let variant = fixture["variant"].as_u64().unwrap();
                let snapshot = match variant {
                    0 => {
                        let mut source = EclipseController::new(None, 99);
                        source.synchronize(24_000 * 120);
                        Some(TimeStateSnapshot::new(
                            TimeStateSnapshot::SCHEMA_VERSION,
                            24_000 * 120,
                            false,
                            source.last_evaluated_day(),
                            source.scheduled_eclipse_start_tick(),
                            source.scheduled_eclipse_end_tick(),
                            source.cooldown_days_remaining(),
                        ))
                    }
                    1 => None,
                    2 => Some(TimeStateSnapshot::new(0, 0, false, 5, 6, 7, 8)),
                    _ => Some(TimeStateSnapshot::new(1, 0, false, 5, 6, 7, 8)),
                };
                let mut controller = EclipseController::new(None, 99);
                if let Some(snapshot) = snapshot {
                    controller.restore(&snapshot);
                } else {
                    controller.restore(&TimeStateSnapshot::initial());
                }
                controller.synchronize(24_000 * 120);
                assert_eq!(
                    controller.last_evaluated_day(),
                    as_i64(&fixture, "lastDay"),
                    "restore variant {variant} lastDay"
                );
                assert_eq!(
                    controller.scheduled_eclipse_start_tick(),
                    as_i64(&fixture, "start"),
                    "restore variant {variant} start"
                );
                assert_eq!(
                    controller.scheduled_eclipse_end_tick(),
                    as_i64(&fixture, "end"),
                    "restore variant {variant} end"
                );
                assert_eq!(
                    controller.cooldown_days_remaining(),
                    as_i64(&fixture, "cooldown") as i32,
                    "restore variant {variant} cooldown"
                );
                assert_f32_bits(
                    as_i64(&fixture, "strengthBits"),
                    controller.get_eclipse_strength(24_000 * 120),
                    &format!("restore variant {variant} strength"),
                );
            }
            _ => {}
        }
    }
    assert!(checked > 500, "casos de eclipse: {checked}");
}

#[test]
fn world_time_and_time_system_match_java() {
    let mut system = TimeSystem::new(1234);
    let mut world_time = WorldTime::default();
    let mut saved_snapshot: Option<TimeStateSnapshot> = None;
    assert_eq!(world_time.time(), 0);

    for fixture in fixtures() {
        if fixture["kind"] == "system" {
            let name = fixture["name"].as_str().unwrap();
            match name {
                "initial" => {}
                "advance6000" => {
                    system.advance_ticks(6_000);
                    world_time.advance_ticks(6_000);
                }
                "tick" => {
                    system.tick();
                    world_time.tick();
                }
                "paused" => {
                    system.set_paused(true);
                    world_time.set_paused(true);
                    system.tick();
                    world_time.tick();
                    system.advance_ticks(500);
                    world_time.advance_ticks(500);
                }
                "afterAdvance" => {
                    system.set_paused(false);
                    world_time.set_paused(false);
                    system.advance_ticks(23_999);
                    world_time.advance_ticks(23_999);
                }
                "reset" => {
                    system.reset();
                    world_time.reset();
                }
                "loadSnapshot" => {
                    let snapshot = saved_snapshot.expect("snapshot guardado antes de reset");
                    system.set_time(24_000 * 50);
                    system.set_paused(true);
                    system.load_snapshot(Some(snapshot));
                    world_time.set_time(24_000 * 50);
                    world_time.set_paused(true);
                    world_time.set_time(snapshot.total_ticks);
                    world_time.set_paused(snapshot.paused);
                }
                "loadNull" => {
                    system.load_snapshot(None);
                    world_time.set_time(0);
                    world_time.set_paused(false);
                }
                "loadBadSchema" => {
                    system.load_snapshot(Some(TimeStateSnapshot::new(0, 5, true, 3, 4, 5, 6)));
                    world_time.set_time(5);
                    world_time.set_paused(true);
                }
                other => panic!("estado de sistema inesperado: {other}"),
            }

            assert_eq!(system.time(), as_i64(&fixture, "time"), "{name} time");
            assert_eq!(
                world_time.time(),
                as_i64(&fixture, "time"),
                "{name} worldTime"
            );
            assert_eq!(
                system.day_time(),
                as_i64(&fixture, "dayTime"),
                "{name} dayTime"
            );
            assert_eq!(
                system.day_index(),
                as_i64(&fixture, "dayIndex"),
                "{name} dayIndex"
            );
            assert_f32_bits(
                as_i64(&fixture, "timeOfDayBits"),
                system.time_of_day(),
                &format!("{name} timeOfDay"),
            );
            assert_f32_bits(
                as_i64(&fixture, "sunBits"),
                system.sun_angle(),
                &format!("{name} sun"),
            );
            assert_f32_bits(
                as_i64(&fixture, "moonBits"),
                system.moon_angle(),
                &format!("{name} moon"),
            );
            assert_eq!(
                system.is_day(),
                fixture["isDay"].as_bool().unwrap(),
                "{name} isDay"
            );
            assert_eq!(
                system.is_night(),
                fixture["isNight"].as_bool().unwrap(),
                "{name} isNight"
            );
            assert_f32_bits(
                as_i64(&fixture, "daylightBits"),
                system.daylight_strength(),
                &format!("{name} daylight"),
            );
            assert_f32_bits(
                as_i64(&fixture, "twilightBits"),
                system.twilight_strength(),
                &format!("{name} twilight"),
            );
            assert_eq!(
                system.is_eclipse_active(),
                fixture["eclipseActive"].as_bool().unwrap(),
                "{name} eclipseActive"
            );
            assert_f32_bits(
                as_i64(&fixture, "eclipseStrengthBits"),
                system.eclipse_strength(),
                &format!("{name} eclipseStrength"),
            );
            assert_eq!(
                system.is_paused(),
                fixture["paused"].as_bool().unwrap(),
                "{name} paused"
            );

            let snapshot = system.snapshot();
            let expected = &fixture["snapshot"];
            assert_eq!(
                snapshot.schema_version,
                as_i64(expected, "schema") as i32,
                "{name} snapshot schema"
            );
            assert_eq!(
                snapshot.total_ticks,
                as_i64(expected, "total"),
                "{name} snapshot total"
            );
            assert_eq!(
                snapshot.paused,
                expected["paused"].as_bool().unwrap(),
                "{name} snapshot paused"
            );
            assert_eq!(
                snapshot.last_evaluated_day,
                as_i64(expected, "lastDay"),
                "{name} snapshot lastDay"
            );
            assert_eq!(
                snapshot.scheduled_eclipse_start_tick,
                as_i64(expected, "start"),
                "{name} snapshot start"
            );
            assert_eq!(
                snapshot.scheduled_eclipse_end_tick,
                as_i64(expected, "end"),
                "{name} snapshot end"
            );
            assert_eq!(
                snapshot.cooldown_days_remaining,
                as_i64(expected, "cooldown") as i32,
                "{name} snapshot cooldown"
            );
        } else if fixture["kind"] == "systemSnapshot" {
            saved_snapshot = Some(TimeStateSnapshot::new(
                as_i64(&fixture, "schema") as i32,
                as_i64(&fixture, "total"),
                fixture["paused"].as_bool().unwrap(),
                as_i64(&fixture, "lastDay"),
                as_i64(&fixture, "start"),
                as_i64(&fixture, "end"),
                as_i64(&fixture, "cooldown") as i32,
            ));
        }
    }
}
