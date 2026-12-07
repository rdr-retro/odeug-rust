//! Comparación bit a bit contra fixtures generados por el Java original.
//!
//! `tests/fixtures/atmosphere.jsonl` se produce con
//! `tools/ref/AtmosphereFixture.java` ejecutado sobre el bytecode de `../odeug`.
//! Cada float se serializa con `Float.floatToIntBits`, de modo que la prueba
//! exige la misma representación IEEE-754, no solo un color parecido.

use odeug_rust::time::{TimeConfig, TimeSystem};
use odeug_rust::world::atmosphere::AtmosphereManager;
use serde_json::Value;

fn fixtures() -> Vec<Value> {
    include_str!("fixtures/atmosphere.jsonl")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("fixture JSON válido"))
        .collect()
}

fn config_for(name: &str) -> TimeConfig {
    if name.starts_with("eclipse") {
        TimeConfig::new(24_000, 1_000, 1_000, true, 1.0, 900, 120, 0, 0, 6_000, 500)
    } else {
        TimeConfig::defaults()
    }
}

fn bits(value: f32) -> i64 {
    value.to_bits() as i64
}

fn bits_array(value: &[f32]) -> Vec<i64> {
    value.iter().map(|component| bits(*component)).collect()
}

fn expected_bits(value: &Value) -> Vec<i64> {
    value
        .as_array()
        .expect("array de bits")
        .iter()
        .map(|entry| entry.as_i64().expect("bit entero"))
        .collect()
}

fn floats(value: &Value) -> [f32; 3] {
    let values = value.as_array().expect("array de floats");
    assert_eq!(values.len(), 3);
    [
        f32::from_bits(values[0].as_i64().unwrap() as u32),
        f32::from_bits(values[1].as_i64().unwrap() as u32),
        f32::from_bits(values[2].as_i64().unwrap() as u32),
    ]
}

fn assert_color(name: &str, field: &str, expected: &Value, actual: [f32; 3]) {
    assert_eq!(
        expected_bits(expected),
        bits_array(&actual),
        "color {field} de {name}"
    );
}

#[test]
fn atmosphere_matches_java_bit_exactly() {
    let manager = AtmosphereManager::new();
    let mut checked = 0;

    for fixture in fixtures() {
        if fixture["kind"] != "atmosphere" {
            continue;
        }
        let name = fixture["name"].as_str().unwrap();
        let config = config_for(name);
        let mut time_system = TimeSystem::with_config(42, Some(config));
        time_system.set_time(fixture["time"].as_i64().unwrap());

        assert_eq!(
            fixture["daylightBits"].as_i64().unwrap(),
            bits(time_system.daylight_strength()),
            "daylight de {name}"
        );
        assert_eq!(
            fixture["twilightBits"].as_i64().unwrap(),
            bits(time_system.twilight_strength()),
            "twilight de {name}"
        );
        assert_eq!(
            fixture["eclipseBits"].as_i64().unwrap(),
            bits(time_system.eclipse_strength()),
            "eclipse de {name}"
        );
        assert_color(
            name,
            "sky",
            &fixture["sky"],
            manager.get_current_sky_color(&time_system),
        );
        assert_color(
            name,
            "zenith",
            &fixture["zenith"],
            manager.get_current_sky_zenith_color(&time_system),
        );
        assert_color(
            name,
            "mid",
            &fixture["mid"],
            manager.get_current_sky_mid_color(&time_system),
        );
        assert_color(
            name,
            "horizon",
            &fixture["horizon"],
            manager.get_current_sky_horizon_color(&time_system),
        );
        assert_color(
            name,
            "fog",
            &fixture["fog"],
            manager.get_current_fog_color(&time_system),
        );
        assert_color(
            name,
            "cloud",
            &fixture["cloud"],
            manager.get_current_cloud_color(&time_system),
        );
        assert_color(
            name,
            "skyLight",
            &fixture["skyLight"],
            manager.get_current_sky_light_color(&time_system),
        );
        assert_eq!(
            fixture["skyLightStrengthBits"].as_i64().unwrap(),
            bits(manager.get_current_sky_light_strength(&time_system)),
            "skyLightStrength de {name}"
        );
        assert_eq!(
            fixture["rainBits"].as_i64().unwrap(),
            bits(manager.get_current_rain_strength()),
            "rain de {name}"
        );
        checked += 1;
    }

    assert!(checked >= 20, "casos de atmósfera: {checked}");
}

#[test]
fn vanilla_sky_samples_match_java_bit_exactly() {
    let manager = AtmosphereManager::new();
    let mut checked = 0;

    for fixture in fixtures() {
        if fixture["kind"] != "vanilla" {
            continue;
        }
        let name = fixture["name"].as_str().unwrap();
        let mut time_system = TimeSystem::with_config(42, Some(TimeConfig::defaults()));
        time_system.set_time(fixture["time"].as_i64().unwrap());

        let view = floats(&fixture["view"]);
        let sun = floats(&fixture["sun"]);
        let color = manager.sample_vanilla_sky_color(&time_system, view, sun);
        assert_color(name, "vanilla", &fixture["color"], color);
        checked += 1;
    }

    assert_eq!(checked, 7, "casos vanilla: {checked}");
}

#[test]
fn lighting_manager_pure_values_match_java_bit_exactly() {
    let manager = AtmosphereManager::new();
    let mut checked = 0;

    for fixture in fixtures() {
        if fixture["kind"] != "lighting" {
            continue;
        }
        let time = fixture["time"].as_i64().unwrap();
        let series = fixture["series"].as_str().unwrap();
        let config = config_for(series);
        let mut time_system = TimeSystem::with_config(42, Some(config));
        time_system.set_time(time);

        assert_eq!(
            fixture["legacyBits"].as_i64().unwrap(),
            bits(manager.get_legacy_global_sky_light_value(&time_system)),
            "legacy de {time}"
        );
        assert_eq!(
            fixture["safeBits"].as_i64().unwrap(),
            bits(manager.get_safe_global_sky_light_uniform(&time_system)),
            "safe de {time}"
        );
        assert_eq!(
            fixture["ambientFloorBits"].as_i64().unwrap(),
            bits(manager.get_current_ambient_floor()),
            "ambientFloor de {time}"
        );
        assert_eq!(
            fixture["strengthBits"].as_i64().unwrap(),
            bits(manager.get_current_sky_light_strength(&time_system)),
            "strength de {time}"
        );
        checked += 1;
    }

    assert!(checked >= 20, "casos de iluminación: {checked}");
}

#[test]
fn normal_light_texture_is_deterministic_across_same_input() {
    let manager = AtmosphereManager::new();
    let mut time_system = TimeSystem::with_config(42, Some(TimeConfig::defaults()));
    time_system.set_time(12_500);
    let first = manager.normal_light_texture_pixels(&time_system);
    let second = manager.normal_light_texture_pixels(&time_system);
    assert_eq!(first, second);
    assert_eq!(first[3], 255);
}
