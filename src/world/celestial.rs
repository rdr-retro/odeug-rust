//! Geometría pura de `CelestialRenderer`.
//!
//! Este módulo reproduce las funciones de `CelestialRenderer.java` que no
//! dependen de OpenGL: la órbita del sol/luna, la normalización de vectores de
//! JOML 1.10.7 y la construcción de los quads que se suben a la GPU.
//!
//! Las operaciones respetan la precisión de Java. `Math.toRadians`,
//! `Math.cos`, `Math.sin` y `Math.sqrt` se evalúan en `f64` y se convierten a
//! `f32` en el mismo punto que el código original. La normalización replica la
//! ruta de JOML 1.10.7 con `joml.useMathFma=false` (su valor por defecto): la
//! longitud se calcula como `x*x + (y*y + z*z)` y después
//! `1.0f / (float)sqrt(len)`.

use crate::time::TimeSystem;
use crate::world::atmosphere::AtmosphereManager;
use glam::Vec4;

use crate::joml::Mat4f;

/// Distancia a la que se dibujan el sol y la luna (`Odeug.CELESTIAL_BODY_DISTANCE`).
pub const ODEUG_CELESTIAL_BODY_DISTANCE: f32 = 140.0;
/// Tamaño del quad del sol (`Odeug.SUN_QUAD_SIZE`).
pub const ODEUG_SUN_QUAD_SIZE: f32 = 26.0;
/// Tamaño del quad de la luna (`Odeug.MOON_QUAD_SIZE`).
pub const ODEUG_MOON_QUAD_SIZE: f32 = 22.0;
/// Tamaño del quad del eclipse (`Odeug.ECLIPSE_QUAD_SIZE`).
pub const ODEUG_ECLIPSE_QUAD_SIZE: f32 = 28.0;
/// Inclinación de la órbita celeste (`Odeug.CELESTIAL_ORBIT_TILT_DEGREES`).
pub const ODEUG_CELESTIAL_ORBIT_TILT_DEGREES: f32 = 20.0;

/// Parámetros de construcción de `CelestialRenderer`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CelestialConfig {
    pub celestial_body_distance: f32,
    pub sun_quad_size: f32,
    pub moon_quad_size: f32,
    pub eclipse_quad_size: f32,
    pub orbit_tilt_degrees: f32,
}

impl Default for CelestialConfig {
    fn default() -> Self {
        Self::odeug()
    }
}

impl CelestialConfig {
    /// Configuración usada por `Odeug.java`.
    pub const fn odeug() -> Self {
        Self {
            celestial_body_distance: ODEUG_CELESTIAL_BODY_DISTANCE,
            sun_quad_size: ODEUG_SUN_QUAD_SIZE,
            moon_quad_size: ODEUG_MOON_QUAD_SIZE,
            eclipse_quad_size: ODEUG_ECLIPSE_QUAD_SIZE,
            orbit_tilt_degrees: ODEUG_CELESTIAL_ORBIT_TILT_DEGREES,
        }
    }
}

/// Estructura de un cuerpo celeste que el renderer sube a la GPU.
#[derive(Clone, Copy, Debug)]
pub struct CelestialBody {
    /// Centro del quad en coordenadas de mundo.
    pub center: [f32; 3],
    /// Tamaño del quad antes de aplicar la mitad.
    pub size: f32,
    /// Alfa ya recortado a `[0, 1]`.
    pub alpha: f32,
}

/// `CelestialRenderer.getCelestialOrbitOffset`.
///
/// El ángulo y la inclinación se convierten a radianes en `f64` y se truncan a
/// `f32`; después la trigonometría se evalúa en `f64` y el resultado vuelve a
/// `f32`. Esa mezcla es la que produce los mismos bits que Java.
pub fn orbit_offset(angle_degrees: f32, distance: f32, orbit_tilt_degrees: f32) -> [f32; 3] {
    let orbit_radians = java_to_radians(angle_degrees);
    let tilt_radians = java_to_radians(orbit_tilt_degrees);
    let horizontal = java_cos(orbit_radians) * distance;
    let vertical = java_sin(orbit_radians) * distance;
    [
        horizontal,
        vertical * java_cos(tilt_radians),
        vertical * java_sin(tilt_radians),
    ]
}

/// `CelestialRenderer` para una configuración concreta.
#[derive(Clone, Copy, Debug)]
pub struct CelestialMath {
    config: CelestialConfig,
}

impl CelestialMath {
    pub const fn new(config: CelestialConfig) -> Self {
        Self { config }
    }

    pub const fn config(&self) -> CelestialConfig {
        self.config
    }

    /// `getCelestialOrbitOffset(angleDegrees, distance)`.
    pub fn orbit_offset(&self, angle_degrees: f32, distance: f32) -> [f32; 3] {
        orbit_offset(angle_degrees, distance, self.config.orbit_tilt_degrees)
    }

    /// Dirección normalizada del sol, usada por el fondo de cielo.
    pub fn sun_direction(&self, time_system: &TimeSystem) -> [f32; 3] {
        normalize(self.orbit_offset(time_system.sun_angle(), 1.0))
    }

    /// Centro del sol relativo al ojo de la cámara.
    pub fn sun_center(&self, time_system: &TimeSystem, eye_pos: [f32; 3]) -> [f32; 3] {
        add(
            eye_pos,
            self.orbit_offset(time_system.sun_angle(), self.config.celestial_body_distance),
        )
    }

    /// Centro de la luna relativo al ojo de la cámara.
    pub fn moon_center(&self, time_system: &TimeSystem, eye_pos: [f32; 3]) -> [f32; 3] {
        add(
            eye_pos,
            self.orbit_offset(
                time_system.moon_angle(),
                self.config.celestial_body_distance,
            ),
        )
    }
}

/// `Math.max(0.22f, daylight) * (1.0f - eclipseStrength * 0.12f)` recortado.
pub fn sun_alpha(daylight: f32, eclipse_strength: f32) -> f32 {
    let daylight = clamp01(daylight);
    let eclipse_strength = clamp01(eclipse_strength);
    clamp01(java_max_f32(0.22, daylight) * (1.0 - eclipse_strength * 0.12))
}

/// `1.0f - daylight * 0.85f` recortado a `[0, 1]`.
pub fn moon_alpha(daylight: f32) -> f32 {
    clamp01(1.0 - clamp01(daylight) * 0.85)
}

/// Rejilla del fondo de cielo que usa Java (`columns = 48`, `rows = 24`).
pub const SKY_BACKDROP_COLUMNS: u32 = 48;
/// Filas del fondo de cielo que usa Java.
pub const SKY_BACKDROP_ROWS: u32 = 24;

/// Genera los vértices del fondo de cielo con la misma rejilla que
/// `Odeug.renderSkyBackdrop`.
///
/// `inverse_view_projection` debe ser la inversa de la matriz VP activa. Para
/// cada vértice de la rejilla se reconstruye un punto del mundo, se obtiene la
/// dirección desde `eye_pos` y se consulta
/// [`AtmosphereManager::sample_vanilla_sky_color`]. La geometría resultante va
/// en coordenadas de pantalla (NDC), por lo que el renderer debe usar una
/// matriz identidad o un shader que no transforme las posiciones.
///
/// Los vértices usan el formato de 12 floats de Java:
/// `x, y, z, r, g, b, a, u, v, material, sky_light, block_light`.
pub fn sky_backdrop_vertices(
    inverse_view_projection: Mat4f,
    eye_pos: [f32; 3],
    time_system: &TimeSystem,
    atmosphere: &AtmosphereManager,
    columns: u32,
    rows: u32,
) -> Vec<f32> {
    let mut vertices = Vec::with_capacity((columns * rows * 6 * 12) as usize);
    sky_backdrop_vertices_into(
        inverse_view_projection,
        eye_pos,
        time_system,
        atmosphere,
        columns,
        rows,
        &mut vertices,
    );
    vertices
}

/// Variante reutilizable que evita reservar un `Vec` nuevo en cada frame.
/// También comparte las muestras de las esquinas entre celdas adyacentes: la
/// versión anterior evaluaba cuatro veces el mismo color para cada quad.
pub fn sky_backdrop_vertices_into(
    inverse_view_projection: Mat4f,
    eye_pos: [f32; 3],
    time_system: &TimeSystem,
    atmosphere: &AtmosphereManager,
    columns: u32,
    rows: u32,
    vertices: &mut Vec<f32>,
) {
    let sun_direction = CelestialMath::new(CelestialConfig::odeug()).sun_direction(time_system);
    vertices.clear();
    vertices.reserve((columns * rows * 6 * 12) as usize);

    let sample_columns = columns + 1;
    let mut colors = Vec::with_capacity((sample_columns * (rows + 1)) as usize);
    for row in 0..=rows {
        let ndc_y = 1.0 - (row as f32 / rows.max(1) as f32) * 2.0;
        for column in 0..=columns {
            let ndc_x = -1.0 + (column as f32 / columns.max(1) as f32) * 2.0;
            colors.push(sample_sky_backdrop_color(
                inverse_view_projection,
                eye_pos,
                sun_direction,
                time_system,
                atmosphere,
                ndc_x,
                ndc_y,
            ));
        }
    }

    for row in 0..rows {
        let top_y = 1.0 - (row as f32 / rows as f32) * 2.0;
        let bottom_y = 1.0 - ((row + 1) as f32 / rows as f32) * 2.0;
        for column in 0..columns {
            let left_x = -1.0 + (column as f32 / columns as f32) * 2.0;
            let right_x = -1.0 + ((column + 1) as f32 / columns as f32) * 2.0;
            let row_stride = sample_columns as usize;
            let top_left = row as usize * row_stride + column as usize;
            let top_right = top_left + 1;
            let bottom_left = (row as usize + 1) * row_stride + column as usize;
            let bottom_right = bottom_left + 1;
            let c00 = colors[top_left];
            let c10 = colors[top_right];
            let c11 = colors[bottom_right];
            let c01 = colors[bottom_left];

            push_sky_vertex(vertices, left_x, top_y, c00);
            push_sky_vertex(vertices, right_x, top_y, c10);
            push_sky_vertex(vertices, right_x, bottom_y, c11);
            push_sky_vertex(vertices, left_x, top_y, c00);
            push_sky_vertex(vertices, right_x, bottom_y, c11);
            push_sky_vertex(vertices, left_x, bottom_y, c01);
        }
    }
}

/// `Odeug.sampleSkyBackdropColor` sin las dependencias de OpenGL.
#[allow(clippy::too_many_arguments)]
pub fn sample_sky_backdrop_color(
    inverse_view_projection: Mat4f,
    eye_pos: [f32; 3],
    sun_direction: [f32; 3],
    time_system: &TimeSystem,
    atmosphere: &AtmosphereManager,
    ndc_x: f32,
    ndc_y: f32,
) -> [f32; 3] {
    let mut clip = inverse_view_projection.transform_vec4(Vec4::new(ndc_x, ndc_y, 1.0, 1.0));
    if clip.w.abs() > 0.00001 {
        clip /= clip.w;
    }
    let world_point = [clip.x, clip.y, clip.z];
    let view_direction = normalize([
        world_point[0] - eye_pos[0],
        world_point[1] - eye_pos[1],
        world_point[2] - eye_pos[2],
    ]);
    atmosphere.sample_vanilla_sky_color(time_system, view_direction, sun_direction)
}

fn push_sky_vertex(out: &mut Vec<f32>, x: f32, y: f32, color: [f32; 3]) {
    out.extend_from_slice(&[
        x, y, 0.0, color[0], color[1], color[2], 1.0, 0.0, 0.0, 0.0, 0.0, 0.0,
    ]);
}

/// Construye los vértices de un quad celeste en el formato de 12 floats.
///
/// `camera_right` y `camera_up` deben llegar ya normalizados, igual que en
/// `CelestialRenderer.renderCelestialBodies`; el original no vuelve a
/// normalizarlos dentro de `renderCelestialQuad`. El orden de atributos es
/// posición (3), color (4), UV (2), material (1), luz celeste (1) y luz de
/// bloque (1). El material y ambas luces quedan en `0.0`, como
/// `FloatArrayBuilder.add` en Java.
pub fn quad_vertices(
    center: [f32; 3],
    camera_right: [f32; 3],
    camera_up: [f32; 3],
    size: f32,
    alpha: f32,
) -> Vec<f32> {
    let alpha = clamp01(alpha);
    if alpha <= 0.0 {
        return Vec::new();
    }

    let half_size = size * 0.5;
    let right_offset = scale(camera_right, half_size);
    let up_offset = scale(camera_up, half_size);

    let p0 = sub(sub(center, right_offset), up_offset);
    let p1 = sub(add(center, right_offset), up_offset);
    let p2 = add(add(center, right_offset), up_offset);
    let p3 = add(sub(center, right_offset), up_offset);

    let mut vertices = Vec::with_capacity(6 * 12);
    // El quad se compone de dos triángulos y el color es blanco con el alfa
    // calculado por el renderer.
    push_vertex(&mut vertices, p0, alpha, [0.0, 1.0]);
    push_vertex(&mut vertices, p1, alpha, [1.0, 1.0]);
    push_vertex(&mut vertices, p2, alpha, [1.0, 0.0]);
    push_vertex(&mut vertices, p0, alpha, [0.0, 1.0]);
    push_vertex(&mut vertices, p2, alpha, [1.0, 0.0]);
    push_vertex(&mut vertices, p3, alpha, [0.0, 0.0]);
    vertices
}

fn push_vertex(out: &mut Vec<f32>, position: [f32; 3], alpha: f32, uv: [f32; 2]) {
    out.extend_from_slice(&[
        position[0],
        position[1],
        position[2],
        1.0,
        1.0,
        1.0,
        alpha,
        uv[0],
        uv[1],
        0.0,
        0.0,
        0.0,
    ]);
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(vector: [f32; 3], scalar: f32) -> [f32; 3] {
    [vector[0] * scalar, vector[1] * scalar, vector[2] * scalar]
}

/// `Vector3f.normalize()` de JOML 1.10.7.
///
/// JOML usa `Math.fma` solo si `joml.useMathFma=true`; por defecto esa opción
/// está desactivada, así que la longitud se calcula como
/// `x*x + (y*y + z*z)` con redondeo `f32` entre operaciones. Después aplica
/// `1.0f / (float)sqrt(len)`. El resultado de un vector nulo es `NaN`, igual
/// que en Java.
pub fn normalize(vector: [f32; 3]) -> [f32; 3] {
    let length_squared = vector[0] * vector[0] + (vector[1] * vector[1] + vector[2] * vector[2]);
    let inv_length = 1.0 / ((length_squared as f64).sqrt() as f32);
    [
        vector[0] * inv_length,
        vector[1] * inv_length,
        vector[2] * inv_length,
    ]
}

/// `Math.toRadians(float)` con el `double` truncado a `float`.
fn java_to_radians(degrees: f32) -> f32 {
    (degrees as f64 / 180.0 * std::f64::consts::PI) as f32
}

/// `(float) Math.cos((double) value)`.
fn java_cos(value: f32) -> f32 {
    (value as f64).cos() as f32
}

/// `(float) Math.sin((double) value)`.
fn java_sin(value: f32) -> f32 {
    (value as f64).sin() as f32
}

fn clamp01(value: f32) -> f32 {
    java_max_f32(0.0, java_min_f32(1.0, value))
}

fn java_min_f32(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        f32::NAN
    } else if a < b {
        a
    } else {
        b
    }
}

fn java_max_f32(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        f32::NAN
    } else if a > b {
        a
    } else {
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbit_offset_uses_java_float_truncation() {
        let offset = orbit_offset(90.0, 140.0, 20.0);
        // horizontal = cos(pi/2) truncado a float * 140; la vertical se reparte
        // entre Y y Z con la inclinación de 20 grados.
        let expected_horizontal = java_cos(java_to_radians(90.0)) * 140.0;
        let expected_vertical = java_sin(java_to_radians(90.0)) * 140.0;
        assert_eq!(offset[0].to_bits(), expected_horizontal.to_bits());
        assert_eq!(
            offset[1].to_bits(),
            (expected_vertical * java_cos(java_to_radians(20.0))).to_bits()
        );
        assert_eq!(
            offset[2].to_bits(),
            (expected_vertical * java_sin(java_to_radians(20.0))).to_bits()
        );
    }

    #[test]
    fn normalizes_with_joml_default_order() {
        let normalized = normalize([0.0, 3.0, 4.0]);
        assert_eq!(normalized[0].to_bits(), 0.0f32.to_bits());
        assert_eq!(normalized[1].to_bits(), 0.6f32.to_bits());
        assert_eq!(normalized[2].to_bits(), 0.8f32.to_bits());
    }

    #[test]
    fn alpha_curves_match_java_thresholds() {
        assert_eq!(sun_alpha(1.0, 0.0).to_bits(), 1.0f32.to_bits());
        assert_eq!(sun_alpha(0.0, 0.0).to_bits(), 0.22f32.to_bits());
        // Java calcula `1.0f - 1.0f * 0.85f`, no usa el literal 0.15f.
        assert_eq!(
            moon_alpha(1.0).to_bits(),
            (1.0f32 - 1.0f32 * 0.85f32).to_bits()
        );
        assert_eq!(moon_alpha(0.0).to_bits(), 1.0f32.to_bits());
    }

    #[test]
    fn quad_has_six_vertices_and_expected_corners() {
        let vertices = quad_vertices([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 2.0, 1.0);
        assert_eq!(vertices.len(), 6 * 12);
        assert_eq!(&vertices[0..3], &[-1.0, -1.0, 0.0]);
        assert_eq!(&vertices[12..15], &[1.0, -1.0, 0.0]);
        assert_eq!(&vertices[24..27], &[1.0, 1.0, 0.0]);
    }
}
