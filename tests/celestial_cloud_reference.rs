//! Comparación bit a bit de la geometría pura de sol/luna/eclipse y nubes.
//!
//! `tests/fixtures/celestial_cloud.jsonl` se genera con
//! `tools/ref/CelestialCloudFixture.java`. El fixture invoca los métodos
//! reales de `CelestialRenderer` y, mediante reflexión, los ayudantes privados
//! de `CloudManager` sin crear su constructor OpenGL. Cada `float` se
//! serializa con `Float.floatToIntBits`.

use odeug_rust::time::{TimeConfig, TimeSystem};
use odeug_rust::world::celestial::{
    CelestialConfig, CelestialMath, moon_alpha, normalize, orbit_offset, quad_vertices, sun_alpha,
};
use odeug_rust::world::clouds::{CLOUD_DRIFT_SPEED, CloudState, cloud_screen_quad_vertices};
use serde_json::Value;

fn fixtures() -> Vec<Value> {
    include_str!("fixtures/celestial_cloud.jsonl")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("fixture JSON válido"))
        .collect()
}

fn bits(value: f32) -> i64 {
    // Java serializa `Float.floatToIntBits` como `int` con signo; Rust devuelve
    // los mismos 32 bits en un `u32`, así que se reinterpreta antes de comparar.
    value.to_bits() as i32 as i64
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

fn floats<const N: usize>(value: &Value) -> [f32; N] {
    let values = value.as_array().expect("array de floats");
    assert_eq!(values.len(), N);
    std::array::from_fn(|index| f32::from_bits(values[index].as_i64().unwrap() as u32))
}

fn config_for(series: &str) -> TimeConfig {
    if series == "eclipse" {
        TimeConfig::new(24_000, 1_000, 1_000, true, 1.0, 900, 120, 0, 0, 6_000, 500)
    } else {
        TimeConfig::defaults()
    }
}

#[test]
fn celestial_orbit_matches_java_bit_exactly() {
    let config = CelestialConfig::odeug();
    let mut checked = 0;
    for fixture in fixtures() {
        if fixture["kind"] != "orbit" {
            continue;
        }
        let angle = f32::from_bits(fixture["angleBits"].as_i64().unwrap() as u32);
        let offset = orbit_offset(
            angle,
            config.celestial_body_distance,
            config.orbit_tilt_degrees,
        );
        assert_eq!(
            expected_bits(&fixture["offset"]),
            bits_array(&offset),
            "órbita de {angle}°"
        );

        let direction = normalize(orbit_offset(angle, 1.0, config.orbit_tilt_degrees));
        assert_eq!(
            expected_bits(&fixture["direction"]),
            bits_array(&direction),
            "dirección de {angle}°"
        );
        checked += 1;
    }
    assert_eq!(checked, 14);
}

#[test]
fn celestial_alpha_matches_java_bit_exactly() {
    let mut checked = 0;
    for fixture in fixtures() {
        if fixture["kind"] != "alpha" {
            continue;
        }
        let series = fixture["series"].as_str().unwrap();
        let mut time_system = TimeSystem::with_config(42, Some(config_for(series)));
        time_system.set_time(fixture["time"].as_i64().unwrap());

        assert_eq!(
            fixture["daylightBits"].as_i64().unwrap(),
            bits(time_system.daylight_strength()),
            "daylight de {series}@{}",
            fixture["time"]
        );
        assert_eq!(
            fixture["eclipseBits"].as_i64().unwrap(),
            bits(time_system.eclipse_strength()),
            "eclipse de {series}@{}",
            fixture["time"]
        );
        assert_eq!(
            fixture["sunBits"].as_i64().unwrap(),
            bits(sun_alpha(
                time_system.daylight_strength(),
                time_system.eclipse_strength()
            )),
            "alfa del sol de {series}@{}",
            fixture["time"]
        );
        assert_eq!(
            fixture["moonBits"].as_i64().unwrap(),
            bits(moon_alpha(time_system.daylight_strength())),
            "alfa de la luna de {series}@{}",
            fixture["time"]
        );
        checked += 1;
    }
    assert_eq!(checked, 18);
}

#[test]
fn celestial_quad_matches_java_bit_exactly() {
    let mut checked = 0;
    for fixture in fixtures() {
        if fixture["kind"] != "celestialQuad" {
            continue;
        }
        let center = floats::<3>(&fixture["center"]);
        let right = floats::<3>(&fixture["right"]);
        let up = floats::<3>(&fixture["up"]);
        let size = f32::from_bits(fixture["sizeBits"].as_i64().unwrap() as u32);
        let alpha = f32::from_bits(fixture["alphaBits"].as_i64().unwrap() as u32);
        let vertices = quad_vertices(center, right, up, size, alpha);
        assert_eq!(
            expected_bits(&fixture["vertices"]),
            bits_array(&vertices),
            "quad {}",
            fixture["name"]
        );
        checked += 1;
    }
    assert_eq!(checked, 4);
}

#[test]
fn cloud_state_advances_with_time_and_rain() {
    let mut state = CloudState::new();
    assert_eq!(state.time(), 0.0);
    // Cobertura base para un cielo de cúmulos dispersos.
    assert_eq!(state.coverage(), 0.40);

    state.update(0.5, 0.0);
    let expected_time = 0.5 * CLOUD_DRIFT_SPEED;
    assert!((state.time() - expected_time).abs() <= f32::EPSILON);
    // objetivo 0.40; la cobertura ya está convergida.
    assert!((state.coverage() - 0.40).abs() <= 1e-6);

    state.update(1.0, 1.0);
    let expected_time = 1.5 * CLOUD_DRIFT_SPEED;
    assert!((state.time() - expected_time).abs() <= f32::EPSILON);
    // objetivo 1.0; coverage += (1.0 - 0.40) * 1.0 * 0.5 = 0.70
    assert!((state.coverage() - 0.70).abs() <= 1e-6);
}

#[test]
fn cloud_screen_quad_is_two_triangles() {
    let vertices = cloud_screen_quad_vertices();
    assert_eq!(vertices.len(), 36);
    // Dos triángulos comparten la diagonal (-1,-1) -> (1,1).
    assert_eq!(&vertices[0..3], &[-1.0, -1.0, 0.0]);
    assert_eq!(&vertices[18..21], &[-1.0, -1.0, 0.0]);
    assert_eq!(&vertices[12..15], &[1.0, 1.0, 0.0]);
    assert_eq!(&vertices[30..33], &[-1.0, 1.0, 0.0]);
}

#[test]
fn celestial_math_uses_time_system_angles() {
    let math = CelestialMath::new(CelestialConfig::odeug());
    let time_system = TimeSystem::new(42);
    let offset = math.orbit_offset(time_system.sun_angle(), 1.0);
    assert_eq!(
        bits_array(&offset),
        bits_array(&orbit_offset(
            time_system.sun_angle(),
            1.0,
            CelestialConfig::odeug().orbit_tilt_degrees
        ))
    );
}
