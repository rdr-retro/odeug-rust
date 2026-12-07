//! Comparación bit a bit de la cámara contra `org.joml.Matrix4f`.
//!
//! `tests/fixtures/camera.jsonl` se genera con `tools/ref/CameraFixture.java`, que
//! reproduce el orden exacto de `Odeug.renderFrame`: proyección perspectiva,
//! rotación X de pitch, rotación Y de `yaw + 90`, traslación al ojo y producto
//! `projection * view`. Cada `float` se serializa con `Float.floatToIntBits`.

use glam::{Mat4, Vec3};
use odeug_rust::camera::Camera;
use odeug_rust::world::celestial::normalize;
use serde_json::Value;

fn fixtures() -> Vec<Value> {
    include_str!("fixtures/camera.jsonl")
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
fn camera_matrices_match_joml_bit_exactly() {
    let mut checked = 0;

    for fixture in fixtures() {
        if fixture["kind"] != "camera" {
            continue;
        }
        let name = fixture["name"].as_str().unwrap();
        let yaw = f32_from_bits(&fixture["yawBits"]);
        let pitch = f32_from_bits(&fixture["pitchBits"]);
        let fov = f32_from_bits(&fixture["fovBits"]);
        let eye = f32_array(&fixture["eye"]);
        let aspect = f32_from_bits(&fixture["aspectBits"]);
        let camera = Camera::with_fov_degrees(Vec3::new(eye[0], eye[1], eye[2]), yaw, pitch, fov);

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

    assert!(checked >= 8, "casos de cámara comprobados: {checked}");
}
