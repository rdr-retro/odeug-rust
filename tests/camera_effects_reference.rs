//! Comparación bit a bit de `Odeug.applyCameraEffects` contra JOML.
//!
//! `tests/fixtures/camera_effects.jsonl` se genera con
//! `tools/ref/CameraEffectsFixture.java`, que reproduce el orden exacto del
//! render en primera persona: identidad, daño, balanceo, cabeceo, pitch, yaw,
//! traslación al ojo y `projection * view`.

use glam::{Mat4, Vec3};
use odeug_rust::camera::{Camera, CameraEffects};
use odeug_rust::world::celestial::normalize;
use serde_json::Value;

fn fixtures() -> Vec<Value> {
    include_str!("fixtures/camera_effects.jsonl")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("fixture JSON válido"))
        .collect()
}

fn f32_from_bits(value: &Value) -> f32 {
    f32::from_bits(value.as_i64().unwrap() as u32)
}

fn f32_array(value: &Value) -> Vec<f32> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| f32::from_bits(entry.as_i64().unwrap() as u32))
        .collect()
}

fn bits(value: f32) -> i64 {
    value.to_bits() as i32 as i64
}

fn assert_bits(name: &str, expected: &[f32], actual: &[f32]) {
    assert_eq!(expected.len(), actual.len(), "longitud de {name}");
    for (index, (expected, actual)) in expected.iter().zip(actual).enumerate() {
        assert_eq!(
            bits(*expected),
            bits(*actual),
            "{name}[{index}]: esperado {} ({:#010x}), obtenido {} ({:#010x})",
            expected,
            expected.to_bits(),
            actual,
            actual.to_bits()
        );
    }
}

fn matrix_bits(matrix: Mat4) -> Vec<f32> {
    matrix.to_cols_array().to_vec()
}

#[test]
fn camera_effects_match_joml_bit_exactly() {
    let mut checked = 0;

    for fixture in fixtures() {
        if fixture["kind"] != "cameraEffects" {
            continue;
        }
        let name = fixture["name"].as_str().unwrap();
        let yaw = f32_from_bits(&fixture["yawBits"]);
        let pitch = f32_from_bits(&fixture["pitchBits"]);
        let fov = f32_from_bits(&fixture["fovBits"]);
        let eye = f32_array(&fixture["eye"]);
        let aspect = f32_from_bits(&fixture["aspectBits"]);
        let partial = f32_from_bits(&fixture["partialTickBits"]);
        let camera = Camera::with_fov_degrees(Vec3::new(eye[0], eye[1], eye[2]), yaw, pitch, fov)
            .with_effects(CameraEffects {
                hurt_time: f32_from_bits(&fixture["hurtTimeBits"]) - partial,
                hurt_dir: f32_from_bits(&fixture["hurtDirBits"]),
                walk_dist: f32_from_bits(&fixture["walkDistBits"]),
                bob: f32_from_bits(&fixture["bobBits"]),
                tilt: f32_from_bits(&fixture["tiltBits"]),
            });

        assert_bits(
            &format!("{name} projection"),
            &f32_array(&fixture["projection"]),
            &matrix_bits(camera.projection_matrix(aspect)),
        );
        assert_bits(
            &format!("{name} view"),
            &f32_array(&fixture["view"]),
            &matrix_bits(camera.view_matrix()),
        );
        assert_bits(
            &format!("{name} viewProjection"),
            &f32_array(&fixture["viewProjection"]),
            &matrix_bits(camera.view_projection(aspect)),
        );
        assert_bits(
            &format!("{name} inverseViewProjection"),
            &f32_array(&fixture["inverseViewProjection"]),
            &matrix_bits(camera.inverse_view_projection(aspect).to_glam()),
        );
        assert_bits(
            &format!("{name} right"),
            &f32_array(&fixture["right"]),
            &normalize(camera.right().to_array()),
        );
        assert_bits(
            &format!("{name} up"),
            &f32_array(&fixture["up"]),
            &normalize(camera.up().to_array()),
        );

        checked += 1;
    }

    assert!(checked >= 6, "casos de efectos comprobados: {checked}");
}
