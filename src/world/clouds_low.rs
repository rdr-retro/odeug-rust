//! Nubes volumétricas y atmósfera física inspiradas en SmartCore.
//!
//! Versión para PC de bajos recursos (`clouds_low_end.rs`).
//!
//! Copia completa de `clouds_natural.rs` con la misma API pública y los
//! mismos tests. Conserva lo que hace naturales a las nubes: bordes suaves,
//! domain warp en la forma, base con variación de 90 m y formación/disolución
//! lenta. Lo que se recorta es coste por píxel, no la forma.
//!
//! Tabla de ajustes (natural -> low-end) y qué se pierde con cada uno:
//!
//! | Ajuste | Natural | Low-end | Qué se pierde |
//! |---|---|---|
//! | MAX_VIEW_STEPS (marcha) | 80 | 40 | Menos muestras por rayo: nubes lejanas y bordes algo menos definidos |
//! | STEPS_THROUGH_LAYER | 32 | 16 | Paso mínimo el doble de grueso: menos detalle vertical dentro de la nube |
//! | STEP_GROWTH | 0.02 | 0.03 | Los pasos crecen antes con la distancia: menos detalle en nubes lejanas |
//! | MAX_CLOUD_DISTANCE | 1600 m | 1200 m | Las nubes más lejanas desaparecen antes (el fundido y la neblina lo disimulan) |
//! | LIGHT_STEPS (luz solar) | 2 | 1 | Menos auto-sombra: el interior de la nube se ve más plano, menos volumen |
//! | SCATTERING_OCTAVES | 4 | 2 | El scattering hacia el sol es más simple: menos brillo alrededor del sol |
//! | Detalle fino (2ª muestra) | sí | no | Se pierde el grano fino de cerca; forma y detalle base intactos |
//! | Wisps (pluma de borde) | sí | no | Bordes algo menos plumosos, un poco más lisos |
//! | Iridiscencia | 0.10 | 0 (off) | Sin tinte arcoíris fino cerca del sol en nubes delgadas |
//! | Silver lining | 0.08 | 0 (off) | Sin borde brillante cuando el sol está detrás de la nube |
//! | God rays | 0.06 | 0 (off) | Sin rayos crepusculares (la función ya no se llamaba en main) |
//! | Warp: octavas de perlinFbm | 2 | 1 | Deformación algo más lisa, menos orgánica; el warp sigue activo |
//! | SKY_VIEW_STEPS / TRANSMITTANCE_STEPS | 32 / 16 | 16 / 8 | La tabla de cielo puede bandear un poco más; solo se evalúa 1 vez por frame |
//! | Ruido de forma (arranque) | 5 octavas | 4 octavas | Textura de forma algo más lisa; solo cuesta al arrancar |
//! | Ruido de detalle (arranque) | 4 octavas | 3 octavas | Textura de detalle algo más lisa; solo cuesta al arrancar |
//!
//! Lo que NO se recorta: bordes suaves (SHAPE_FLOOR/CEILING, EDGE_WIDTH,
//! FRINGE, VEIL), base variable (90 m), domain warp, cirros, ni la neblina
//! de distancia. Las capas medias/bajas/tormenta siguen fuera del camino
//! visible, como en la versión natural.
//!
//! Para bajar aún más el coste, en el código que CREA las texturas (no en
//! este archivo, que solo guarda las fuentes de los shaders):
//! * Ruido de forma 3D: 128³ -> 64³ (menos VRAM y arranque más rápido).
//! * Ruido de detalle 3D: 64³ -> 32³.
//! * Mapa de clima 2D: 256² -> 128², y redibujarlo cada 2-3 frames en vez
//!   de cada frame si la cobertura evoluciona despacio.
//! * Si el PC sigue justo: renderizar el pase de nubes a media resolución
//!   y hacer upscale, o bajar MAX_CLOUD_DISTANCE a 900 m.
//!
//! Este módulo adapta el sistema de `SmartClouds` de SmartCore a OpenGL 3.3
//! Core:
//!
//! * El cielo se evalúa en una tabla panorámica pequeña (`sky view LUT`) que se
//!   dibuja una vez por frame con dispersión Rayleigh/Mie y ozono.
//! * Las nubes se marcan por ray-marching con ruido Perlin-Worley 3D generado
//!   en la GPU al arrancar, igual que `noise_shape.comp`/`noise_detail.comp`.
//! * El mapa de clima se redibuja cada frame en una textura 2D con la misma
//!   receta que `weather.comp`, de modo que la cobertura evoluciona con el
//!   viento.
//!
//! Como OpenGL 3.3 no tiene compute shaders, las texturas de ruido se generan
//! dibujando una capa de la textura 3D cada vez sobre un framebuffer temporal.
//! La resolución se reduce respecto a SmartCore (128³ y 64³) para mantener el
//! arranque rápido manteniendo el aspecto de cúmulos del original.
//! LOW-END: en el código que crea esas texturas, bajar a 64³ (forma) y 32³
//! (detalle); ver la tabla de ajustes de la cabecera.

use glam::Vec3;

/// Altura base de la capa de nubes, en metros.
pub const CLOUD_BASE_HEIGHT: f32 = 120.0;
/// Grosor vertical de la capa de nubes, en metros.
///
/// SmartCore usa 1200 m de grosor con celdas de forma de 4200 m, una proporción
/// de `0.29`. Aquí la celda mide 1800 m, así que el grosor se ajusta a 420 m
/// para conservar esa proporción. Con los 40 m anteriores las nubes se veían
/// como sábanas horizontales sin volumen.
pub const CLOUD_LAYER_THICKNESS: f32 = 420.0;
/// Altura superior de la capa de nubes, en metros.
pub const CLOUD_TOP_HEIGHT: f32 = CLOUD_BASE_HEIGHT + CLOUD_LAYER_THICKNESS;
/// Extinción por metro donde la nube está completamente densa.
pub const CLOUD_EXTINCTION: f32 = 0.012;
/// Fuerza de erosión del ruido de detalle sobre la forma.
pub const CLOUD_EROSION: f32 = 0.5;
/// Tamaño de una repetición del ruido de forma, en metros.
pub const CLOUD_SHAPE_TILE: f32 = 1400.0;
/// Tamaño de una repetición del ruido de detalle, en metros.
pub const CLOUD_DETAIL_TILE: f32 = 200.0;
/// Distorsión del ruido de detalle, en metros.
pub const CLOUD_DETAIL_DISTORTION: f32 = 40.0;
/// Tamaño de una repetición del mapa de clima, en metros.
///
/// Debe ser comparable a la distancia máxima de marcha para que la cobertura
/// cambie dentro de la vista; con 9000 m todo el cielo compartía el mismo
/// valor y las nubes formaban una banda uniforme.
pub const CLOUD_WEATHER_TILE: f32 = 4000.0;
/// Altitud de la capa de nubes altas (cirros), en metros.
pub const HIGH_CLOUD_ALTITUDE: f32 = 800.0;
/// Tamaño de una repetición del patrón de nubes altas, en metros.
pub const HIGH_CLOUD_TILE: f32 = 12000.0;

/// Altitud de nubes medias (altocúmulos/altostratos), en metros.
pub const MID_CLOUD_ALTITUDE: f32 = 280.0;
/// Tamaño de repetición para nubes medias.
pub const MID_CLOUD_TILE: f32 = 6000.0;
/// Grosor de la capa de nubes medias.
pub const MID_CLOUD_THICKNESS: f32 = 18.0;

/// Altitud de nubes bajas (estratos/estratocúmulos), en metros.
pub const LOW_CLOUD_ALTITUDE: f32 = 80.0;
/// Tamaño de repetición para nubes bajas.
pub const LOW_CLOUD_TILE: f32 = 3000.0;
/// Grosor de la capa de nubes bajas.
pub const LOW_CLOUD_THICKNESS: f32 = 12.0;

/// Altitud base de nubes de tormenta (cumulonimbus), en metros.
pub const STORM_CLOUD_BASE: f32 = 100.0;
/// Altitud superior de nubes de tormenta.
pub const STORM_CLOUD_TOP: f32 = 500.0;
/// Tamaño de repetición para nubes de tormenta.
pub const STORM_CLOUD_TILE: f32 = 2000.0;

/// Velocidad de avance histórica del estado de nubes.
///
/// Se conserva para que las pruebas de referencia sigan comparando el mismo
/// valor que el port Java original. La deriva real de las nubes usa `dt`.
pub const CLOUD_DRIFT_SPEED: f32 = 0.3;

/// Factor de variación de color para nubes de tormenta.
pub const STORM_CLOUD_DARKENING: f32 = 0.7;
/// Factor de brillo del "silver lining" en bordes iluminados.
pub const SILVER_LINING_STRENGTH: f32 = 0.0; // LOW-END: silver lining desactivado.
/// Intensidad de rayos crepusculares (god rays).
pub const GOD_RAY_INTENSITY: f32 = 0.0; // LOW-END: god rays desactivados.

/// Exposición aplicada al cielo y a las nubes antes del tone mapping.
pub const SKY_EXPOSURE: f32 = 0.6;

/// Iluminancia del sol sobre la atmósfera, en unidades lineales arbitrarias.
pub const SUN_ILLUMINANCE: f32 = 20.0;
/// Iluminancia de la luna usada para iluminar las nubes de noche.
pub const MOON_ILLUMINANCE: [f32; 3] = [0.10, 0.12, 0.18];
/// Luz ambiental mínima para que las nubes nocturnas no desaparezcan.
pub const NIGHT_AMBIENT: [f32; 3] = [0.010, 0.012, 0.020];

/// Estado de animación de las nubes y del mapa de clima.
///
/// `time` conserva la semántica de deriva del port Java (`CLOUD_DRIFT_SPEED`),
/// mientras que la cobertura base se subió para que la capa volumétrica no
/// quedase casi vacía; la lluvia la empuja hasta el overcast con el mismo
/// suavizado `dt * 0.5`.
/// Los desplazamientos adicionales siguen la receta de `WeatherSystem` de
/// SmartCore: cada campo de ruido se mueve a una velocidad ligeramente distinta
/// para que las nubes se formen y se disuelvan en vez de deslizarse rígidas.
#[derive(Clone, Copy, Debug)]
pub struct CloudState {
    time: f32,
    coverage: f32,
    target_coverage: f32,
    cloud_type: f32,
    shape_drift: Vec3,
    detail_drift: Vec3,
    coverage_drift_a: [f32; 2],
    coverage_drift_b: [f32; 2],
    high_drift: [f32; 2],
    wind_speed: f32,
    wind_direction: f32,
    cirrus: f32,
    ripple: f32,
    /// Cobertura de nubes medias (altocúmulos/altostratos).
    mid_coverage: f32,
    target_mid_coverage: f32,
    mid_drift: [f32; 2],
    /// Cobertura de nubes bajas (estratos/estratocúmulos).
    low_coverage: f32,
    target_low_coverage: f32,
    low_drift: [f32; 2],
    /// Cobertura de nubes de tormenta (cumulonimbus).
    storm_coverage: f32,
    target_storm_coverage: f32,
    storm_drift: [f32; 2],
    /// Intensidad de precipitación actual.
    precipitation: f32,
    target_precipitation: f32,
    /// Semilla para variación de color de nubes.
    color_seed: f32,
    /// Fase de animación para formación/disipación.
    formation_phase: f32,
}

impl Default for CloudState {
    fn default() -> Self {
        Self::new()
    }
}

impl CloudState {
    /// Crea el estado inicial con un cielo de cúmulos dispersos.
    ///
    /// El port Java usaba `0.4` como objetivo, pero lo hacía con una capa muy
    /// fina. Con la capa volumétrica actual `0.40` deja amplias zonas de azul
    /// entre cúmulos; la lluvia sigue empujando la cobertura hasta el overcast.
    pub fn new() -> Self {
        Self {
            time: 0.0,
            coverage: 0.40,
            target_coverage: 0.40,
            cloud_type: 0.35,
            shape_drift: Vec3::ZERO,
            detail_drift: Vec3::ZERO,
            coverage_drift_a: [0.0, 0.0],
            coverage_drift_b: [0.0, 0.0],
            high_drift: [0.0, 0.0],
            wind_speed: 9.0,
            wind_direction: 30.0_f32.to_radians(),
            cirrus: 0.25,
            ripple: 0.15,
            mid_coverage: 0.15,
            target_mid_coverage: 0.15,
            mid_drift: [0.0, 0.0],
            low_coverage: 0.1,
            target_low_coverage: 0.1,
            low_drift: [0.0, 0.0],
            storm_coverage: 0.0,
            target_storm_coverage: 0.0,
            storm_drift: [0.0, 0.0],
            precipitation: 0.0,
            target_precipitation: 0.0,
            color_seed: 0.123,
            formation_phase: 0.0,
        }
    }

    /// Avanza el estado con el delta de tiempo real y la fuerza de lluvia.
    pub fn update(&mut self, dt: f32, rain_strength: f32) {
        // Compatibilidad bit a bit con las pruebas del port Java.
        self.time += dt * CLOUD_DRIFT_SPEED;
        // Cielo roto por defecto; la lluvia cierra la capa.
        self.target_coverage = (0.40 + rain_strength * 0.60).clamp(0.0, 1.0);
        self.coverage += (self.target_coverage - self.coverage) * dt * 0.5;

        // La forma de las nubes se vuelve más alta y densa al aumentar la
        // cobertura, como en los presets de SmartCore.
        let target_type = (0.34 + self.target_coverage * 0.5).clamp(0.0, 1.0);
        self.cloud_type += (target_type - self.cloud_type) * dt * 0.5;

        // Nubes medias: más frecuentes con humedad alta, menos con viento fuerte.
        self.target_mid_coverage = (0.05 + rain_strength * 0.4 + (1.0 - self.coverage) * 0.2).clamp(0.0, 0.6);
        self.mid_coverage += (self.target_mid_coverage - self.mid_coverage) * dt * 0.3;

        // Nubes bajas: frecuentes en mañanas/noches y con precipitación.
        self.target_low_coverage = (0.02 + rain_strength * 0.5 + self.precipitation * 0.3).clamp(0.0, 0.5);
        self.low_coverage += (self.target_low_coverage - self.low_coverage) * dt * 0.4;

        // Nubes de tormenta: solo con lluvia fuerte.
        self.target_storm_coverage = (rain_strength - 0.6).max(0.0).min(1.0) * 0.8;
        self.storm_coverage += (self.target_storm_coverage - self.storm_coverage) * dt * 0.6;

        // Precipitación sigue a las nubes de tormenta con algo de retraso.
        self.target_precipitation = self.storm_coverage * 0.9;
        self.precipitation += (self.target_precipitation - self.precipitation) * dt * 0.5;

        // Viento y evolución vertical. Los valores son los de WeatherSystem.
        let wind = Vec3::new(
            self.wind_direction.cos() * self.wind_speed,
            0.0,
            self.wind_direction.sin() * self.wind_speed,
        );
        let shape_step = -wind * dt;
        self.shape_drift += Vec3::new(shape_step.x, -0.7 * dt, shape_step.z);

        let detail_step = shape_step * 1.25;
        self.detail_drift += Vec3::new(detail_step.x, -1.6 * dt, detail_step.z);

        self.coverage_drift_a[0] += shape_step.x / CLOUD_WEATHER_TILE;
        self.coverage_drift_a[1] += shape_step.z / CLOUD_WEATHER_TILE;

        let angle = self.wind_direction + 25.0_f32.to_radians();
        let wind_b = Vec3::new(angle.cos(), 0.0, angle.sin()) * (self.wind_speed * 0.7);
        self.coverage_drift_b[0] -= wind_b.x * dt / CLOUD_WEATHER_TILE;
        self.coverage_drift_b[1] -= wind_b.z * dt / CLOUD_WEATHER_TILE;

        let angle = self.wind_direction + 35.0_f32.to_radians();
        let wind_high = Vec3::new(angle.cos(), 0.0, angle.sin()) * (self.wind_speed * 1.8);
        self.high_drift[0] -= wind_high.x * dt;
        self.high_drift[1] -= wind_high.z * dt;

        // Deriva de nubes medias (viento más suave, mayor altitud).
        let angle_mid = self.wind_direction + 22.0_f32.to_radians();
        let wind_mid = Vec3::new(angle_mid.cos(), 0.0, angle_mid.sin()) * (self.wind_speed * 1.35);
        self.mid_drift[0] -= wind_mid.x * dt / MID_CLOUD_TILE;
        self.mid_drift[1] -= wind_mid.z * dt / MID_CLOUD_TILE;

        // Deriva de nubes bajas (viento más lento, cerca del suelo).
        let angle_low = self.wind_direction - 18.0_f32.to_radians();
        let wind_low = Vec3::new(angle_low.cos(), 0.0, angle_low.sin()) * (self.wind_speed * 0.42);
        self.low_drift[0] -= wind_low.x * dt / LOW_CLOUD_TILE;
        self.low_drift[1] -= wind_low.z * dt / LOW_CLOUD_TILE;

        // Deriva de nubes de tormenta (movimiento más caótico).
        let angle_storm = self.wind_direction + 45.0_f32.to_radians();
        let wind_storm = Vec3::new(angle_storm.cos(), 0.0, angle_storm.sin()) * (self.wind_speed * 0.8);
        self.storm_drift[0] -= wind_storm.x * dt / STORM_CLOUD_TILE;
        self.storm_drift[1] -= wind_storm.z * dt / STORM_CLOUD_TILE;

        // Fase de formación/disipación para animación suave.
        self.formation_phase += dt * 0.22;

        // Semilla de color evoluciona lentamente para variación diurna.
        self.color_seed += dt * 0.01;

        self.shape_drift = wrap_vec3(self.shape_drift, CLOUD_SHAPE_TILE);
        self.detail_drift = wrap_vec3(self.detail_drift, CLOUD_DETAIL_TILE);
        self.coverage_drift_a = wrap_vec2(self.coverage_drift_a, 1.0);
        self.coverage_drift_b = wrap_vec2(self.coverage_drift_b, 1.0);
        self.high_drift = wrap_vec2(self.high_drift, HIGH_CLOUD_TILE);
        self.mid_drift = wrap_vec2(self.mid_drift, 1.0);
        self.low_drift = wrap_vec2(self.low_drift, 1.0);
        self.storm_drift = wrap_vec2(self.storm_drift, 1.0);
    }

    /// Tiempo acumulado con la velocidad histórica del port Java.
    pub fn time(&self) -> f32 {
        self.time
    }

    /// Cobertura global suavizada en `[0, 1]`.
    pub fn coverage(&self) -> f32 {
        self.coverage
    }

    /// Tipo de nube suavizado: 0 = capa fina, 1 = cúmulo alto.
    pub fn cloud_type(&self) -> f32 {
        self.cloud_type
    }

    /// Desplazamiento actual del ruido de forma.
    pub fn shape_drift(&self) -> Vec3 {
        self.shape_drift
    }

    /// Desplazamiento actual del ruido de detalle.
    pub fn detail_drift(&self) -> Vec3 {
        self.detail_drift
    }

    /// Deriva del primer campo de cobertura, en unidades del mapa de clima.
    pub fn coverage_drift_a(&self) -> [f32; 2] {
        self.coverage_drift_a
    }

    /// Deriva del segundo campo de cobertura, en unidades del mapa de clima.
    pub fn coverage_drift_b(&self) -> [f32; 2] {
        self.coverage_drift_b
    }

    /// Deriva de la capa de nubes altas, en metros.
    pub fn high_drift(&self) -> [f32; 2] {
        self.high_drift
    }

    /// Cantidad de cirros.
    pub fn cirrus(&self) -> f32 {
        self.cirrus
    }

    /// Cantidad de nubes altas rizadas.
    pub fn ripple(&self) -> f32 {
        self.ripple
    }

    /// Cobertura de nubes medias (altocúmulos/altostratos).
    pub fn mid_coverage(&self) -> f32 {
        self.mid_coverage
    }

    /// Deriva de nubes medias.
    pub fn mid_drift(&self) -> [f32; 2] {
        self.mid_drift
    }

    /// Cobertura de nubes bajas (estratos/estratocúmulos).
    pub fn low_coverage(&self) -> f32 {
        self.low_coverage
    }

    /// Deriva de nubes bajas.
    pub fn low_drift(&self) -> [f32; 2] {
        self.low_drift
    }

    /// Cobertura de nubes de tormenta (cumulonimbus).
    pub fn storm_coverage(&self) -> f32 {
        self.storm_coverage
    }

    /// Deriva de nubes de tormenta.
    pub fn storm_drift(&self) -> [f32; 2] {
        self.storm_drift
    }

    /// Intensidad de precipitación actual.
    pub fn precipitation(&self) -> f32 {
        self.precipitation
    }

    /// Semilla para variación de color.
    pub fn color_seed(&self) -> f32 {
        self.color_seed
    }

    /// Fase de formación/disipación.
    pub fn formation_phase(&self) -> f32 {
        self.formation_phase
    }
}

fn wrap_scalar(value: f32, period: f32) -> f32 {
    value - period * (value / period).floor()
}

fn wrap_vec2(value: [f32; 2], period: f32) -> [f32; 2] {
    [wrap_scalar(value[0], period), wrap_scalar(value[1], period)]
}

fn wrap_vec3(value: Vec3, period: f32) -> Vec3 {
    Vec3::new(
        wrap_scalar(value.x, period),
        wrap_scalar(value.y, period),
        wrap_scalar(value.z, period),
    )
}

/// Vértices históricos de un quad de pantalla completa.
///
/// El renderer nuevo usa un triángulo completo generado con `gl_VertexID`, pero
/// se conserva esta función porque forma parte de la API pública y de las
/// pruebas de referencia del port Java.
pub fn cloud_screen_quad_vertices() -> Vec<f32> {
    vec![
        -1.0, -1.0, 0.0, 1.0, 0.0, 0.0, 1.0, -1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0,
        1.0, -1.0, -1.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0, -1.0, 1.0, 0.0, 1.0,
        0.0, 1.0,
    ]
}

/// Vertex shader común para los pases de pantalla completa.
///
/// Genera un triángulo que cubre el viewport entero y entrega las coordenadas
/// UV. La dirección del rayo se reconstruye en el fragment shader a partir de
/// `uInvViewProjection`, porque interpolar direcciones entre tres vértices no
/// es exacto en perspectiva.
pub const FULLSCREEN_VERTEX_SHADER: &str = r#"#version 330 core
out vec2 vUv;
void main() {
    vec2 p = vec2(-1.0, -1.0);
    if (gl_VertexID == 1) {
        p = vec2(3.0, -1.0);
    } else if (gl_VertexID == 2) {
        p = vec2(-1.0, 3.0);
    }
    vUv = p * 0.5 + 0.5;
    gl_Position = vec4(p, 0.0, 1.0);
}
"#;

/// Funciones GLSL compartidas por la tabla de cielo y las nubes.
///
/// Es una traducción directa de `atmosphere.glsl`, `sky_view.glsl`,
/// `common.glsl` y la curva de tono de SmartCore, adaptada a GLSL 330.
pub const ATMOSPHERE_GLSL: &str = r#"
const float PI = 3.14159265359;

float saturate(float x) {
    return clamp(x, 0.0, 1.0);
}

float remap(float value, float inMin, float inMax, float outMin, float outMax) {
    return outMin + (value - inMin) / (inMax - inMin) * (outMax - outMin);
}

vec2 raySphere(vec3 origin, vec3 direction, float radius) {
    float b = dot(origin, direction);
    float c = dot(origin, origin) - radius * radius;
    float discriminant = b * b - c;
    if (discriminant < 0.0) {
        return vec2(-1.0);
    }
    float q = -(b + (b >= 0.0 ? 1.0 : -1.0) * sqrt(discriminant));
    if (q == 0.0) {
        return vec2(0.0);
    }
    float t0 = q;
    float t1 = c / q;
    return vec2(min(t0, t1), max(t0, t1));
}

float pixelNoise(vec2 pixel) {
    vec3 p = fract(vec3(pixel.xyx) * 0.1031);
    p += dot(p, p.yzx + 33.33);
    return fract((p.x + p.y) * p.z);
}

const float PLANET_RADIUS = 6360000.0;
const float ATMOSPHERE_RADIUS = 6460000.0;

const vec3 RAYLEIGH_SCATTERING = vec3(5.802e-6, 13.558e-6, 33.1e-6);
const float RAYLEIGH_SCALE_HEIGHT = 8000.0;

const float MIE_SCATTERING = 1.4e-6;
const float MIE_ABSORPTION = 0.3e-6;
const float MIE_SCALE_HEIGHT = 1200.0;
const float MIE_ANISOTROPY = 0.8;

const vec3 OZONE_ABSORPTION = vec3(0.650e-6, 1.881e-6, 0.085e-6);
const float OZONE_CENTRE = 25000.0;
const float OZONE_HALF_WIDTH = 15000.0;

const vec3 GROUND_ALBEDO = vec3(0.20, 0.19, 0.16);

const float MULTIPLE_SCATTERING = 0.25;
const int SKY_VIEW_STEPS = 16; // LOW-END: era 32.
const int TRANSMITTANCE_STEPS = 8; // LOW-END: era 16.

struct AtmosphereSample {
    vec3 rayleigh;
    float mie;
    vec3 extinction;
};

AtmosphereSample sampleAtmosphere(float altitude) {
    float rayleighDensity = exp(-altitude / RAYLEIGH_SCALE_HEIGHT);
    float mieDensity = exp(-altitude / MIE_SCALE_HEIGHT);
    float ozoneDensity = max(0.0, 1.0 - abs(altitude - OZONE_CENTRE) / OZONE_HALF_WIDTH);

    AtmosphereSample s;
    s.rayleigh = RAYLEIGH_SCATTERING * rayleighDensity;
    s.mie = MIE_SCATTERING * mieDensity;
    s.extinction = s.rayleigh + (MIE_SCATTERING + MIE_ABSORPTION) * mieDensity + OZONE_ABSORPTION * ozoneDensity;
    return s;
}

float rayleighPhase(float mu) {
    return 3.0 / (16.0 * PI) * (1.0 + mu * mu);
}

float miePhase(float mu) {
    float g = MIE_ANISOTROPY;
    float g2 = g * g;
    return 3.0 / (8.0 * PI) * ((1.0 - g2) * (1.0 + mu * mu)) / ((2.0 + g2) * pow(1.0 + g2 - 2.0 * g * mu, 1.5));
}

vec3 atmosphereTransmittance(vec3 origin, vec3 direction) {
    if (raySphere(origin, direction, PLANET_RADIUS).x > 0.0) {
        return vec3(0.0);
    }

    float tMax = raySphere(origin, direction, ATMOSPHERE_RADIUS).y;
    if (tMax <= 0.0) {
        return vec3(1.0);
    }

    vec3 opticalDepth = vec3(0.0);
    for (int i = 0; i < TRANSMITTANCE_STEPS; i++) {
        float u0 = float(i) / float(TRANSMITTANCE_STEPS);
        float u1 = float(i + 1) / float(TRANSMITTANCE_STEPS);
        float t0 = tMax * u0 * u0;
        float t1 = tMax * u1 * u1;

        vec3 p = origin + direction * (0.5 * (t0 + t1));
        opticalDepth += sampleAtmosphere(length(p) - PLANET_RADIUS).extinction * (t1 - t0);
    }

    return exp(-opticalDepth);
}

vec3 skyRadiance(vec3 origin, vec3 direction, vec3 sunDirection, vec3 sunIlluminance) {
    vec2 ground = raySphere(origin, direction, PLANET_RADIUS);
    bool hitsGround = ground.x > 0.0;
    float tMax = hitsGround ? ground.x : raySphere(origin, direction, ATMOSPHERE_RADIUS).y;
    if (tMax <= 0.0) {
        return vec3(0.0);
    }

    float mu = dot(direction, sunDirection);
    float phaseR = rayleighPhase(mu);
    float phaseM = miePhase(mu);

    vec3 radiance = vec3(0.0);
    vec3 transmittance = vec3(1.0);

    for (int i = 0; i < SKY_VIEW_STEPS; i++) {
        float u0 = float(i) / float(SKY_VIEW_STEPS);
        float u1 = float(i + 1) / float(SKY_VIEW_STEPS);
        float t0 = tMax * u0 * u0;
        float t1 = tMax * u1 * u1;
        float stepSize = t1 - t0;

        vec3 p = origin + direction * (0.5 * (t0 + t1));
        AtmosphereSample air = sampleAtmosphere(length(p) - PLANET_RADIUS);
        vec3 sunTransmittance = atmosphereTransmittance(p, sunDirection);

        vec3 single = air.rayleigh * phaseR + air.mie * phaseM;
        vec3 multiple = (air.rayleigh + air.mie) * (MULTIPLE_SCATTERING / (4.0 * PI));
        vec3 inScattered = sunIlluminance * sunTransmittance * (single + multiple);

        vec3 stepTransmittance = exp(-air.extinction * stepSize);
        radiance += transmittance * inScattered * (1.0 - stepTransmittance) / max(air.extinction, vec3(1e-9));
        transmittance *= stepTransmittance;
    }

    if (hitsGround) {
        vec3 p = origin + direction * tMax;
        vec3 normal = normalize(p);
        vec3 sunAtGround = sunIlluminance * atmosphereTransmittance(p + normal, sunDirection);
        radiance += transmittance * GROUND_ALBEDO / PI * sunAtGround * max(dot(normal, sunDirection), 0.0);
    }

    return radiance;
}

vec3 skyViewDirection(vec2 uv) {
    float azimuth = uv.x * 2.0 * PI;
    float v = uv.y * 2.0 - 1.0;
    float elevation = sign(v) * v * v * (0.5 * PI);

    float horizontal = cos(elevation);
    return vec3(sin(azimuth) * horizontal, sin(elevation), -cos(azimuth) * horizontal);
}

vec2 skyViewUv(vec3 direction) {
    float elevation = asin(clamp(direction.y, -1.0, 1.0));
    float v = sign(elevation) * sqrt(abs(elevation) / (0.5 * PI));
    float azimuth = atan(direction.x, -direction.z);

    return vec2(fract(azimuth / (2.0 * PI)), v * 0.5 + 0.5);
}

vec3 acesFilmic(vec3 x) {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

vec3 linearToSrgb(vec3 c) {
    c = clamp(c, 0.0, 1.0);
    return mix(c * 12.92, 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, step(vec3(0.0031308), c));
}

vec3 tonemap(vec3 radiance, float exposure) {
    return linearToSrgb(acesFilmic(radiance * exposure));
}

// Funciones de ruido (portadas de noise_generation.glsl) para perlinFbm.
vec3 hash33(vec3 p) {
    const uvec3 K = uvec3(1597334673u, 3812015801u, 2798796415u);
    uvec3 q = uvec3(p) * K;
    q = (q.x ^ q.y ^ q.z) * K;
    return -1.0 + 2.0 * vec3(q) * (1.0 / float(0xffffffffu));
}

float gradientNoise(vec3 x, float frequency) {
    vec3 cell = floor(x);
    vec3 w = fract(x);
    vec3 u = w * w * w * (w * (w * 6.0 - 15.0) + 10.0);

    float n000 = dot(hash33(mod(cell + vec3(0.0, 0.0, 0.0), frequency)), w - vec3(0.0, 0.0, 0.0));
    float n100 = dot(hash33(mod(cell + vec3(1.0, 0.0, 0.0), frequency)), w - vec3(1.0, 0.0, 0.0));
    float n010 = dot(hash33(mod(cell + vec3(0.0, 1.0, 0.0), frequency)), w - vec3(0.0, 1.0, 0.0));
    float n110 = dot(hash33(mod(cell + vec3(1.0, 1.0, 0.0), frequency)), w - vec3(1.0, 1.0, 0.0));
    float n001 = dot(hash33(mod(cell + vec3(0.0, 0.0, 1.0), frequency)), w - vec3(0.0, 0.0, 1.0));
    float n101 = dot(hash33(mod(cell + vec3(1.0, 0.0, 1.0), frequency)), w - vec3(1.0, 0.0, 1.0));
    float n011 = dot(hash33(mod(cell + vec3(0.0, 1.0, 1.0), frequency)), w - vec3(0.0, 1.0, 1.0));
    float n111 = dot(hash33(mod(cell + vec3(1.0, 1.0, 1.0), frequency)), w - vec3(1.0, 1.0, 1.0));

    return mix(mix(mix(n000, n100, u.x), mix(n010, n110, u.x), u.y),
               mix(mix(n001, n101, u.x), mix(n011, n111, u.x), u.y), u.z);
}

float perlinFbm(vec3 p, float frequency, int octaves) {
    const float gain = 0.5547;
    float amplitude = 1.0;
    float sum = 0.0;
    for (int i = 0; i < octaves; i++) {
        sum += amplitude * gradientNoise(p * frequency, frequency);
        frequency *= 2.0;
        amplitude *= gain;
    }
    return sum;
}
"#;

/// Funciones de generación de ruido portadas de `noise_generation.glsl`.
const NOISE_GENERATION_GLSL: &str = r#"
float saturate(float x) {
    return clamp(x, 0.0, 1.0);
}

float remap(float value, float inMin, float inMax, float outMin, float outMax) {
    return outMin + (value - inMin) / (inMax - inMin) * (outMax - outMin);
}

vec3 hash33(vec3 p) {
    const uvec3 K = uvec3(1597334673u, 3812015801u, 2798796415u);
    uvec3 q = uvec3(p) * K;
    q = (q.x ^ q.y ^ q.z) * K;
    return -1.0 + 2.0 * vec3(q) * (1.0 / float(0xffffffffu));
}

float gradientNoise(vec3 x, float frequency) {
    vec3 cell = floor(x);
    vec3 w = fract(x);
    vec3 u = w * w * w * (w * (w * 6.0 - 15.0) + 10.0);

    float n000 = dot(hash33(mod(cell + vec3(0.0, 0.0, 0.0), frequency)), w - vec3(0.0, 0.0, 0.0));
    float n100 = dot(hash33(mod(cell + vec3(1.0, 0.0, 0.0), frequency)), w - vec3(1.0, 0.0, 0.0));
    float n010 = dot(hash33(mod(cell + vec3(0.0, 1.0, 0.0), frequency)), w - vec3(0.0, 1.0, 0.0));
    float n110 = dot(hash33(mod(cell + vec3(1.0, 1.0, 0.0), frequency)), w - vec3(1.0, 1.0, 0.0));
    float n001 = dot(hash33(mod(cell + vec3(0.0, 0.0, 1.0), frequency)), w - vec3(0.0, 0.0, 1.0));
    float n101 = dot(hash33(mod(cell + vec3(1.0, 0.0, 1.0), frequency)), w - vec3(1.0, 0.0, 1.0));
    float n011 = dot(hash33(mod(cell + vec3(0.0, 1.0, 1.0), frequency)), w - vec3(0.0, 1.0, 1.0));
    float n111 = dot(hash33(mod(cell + vec3(1.0, 1.0, 1.0), frequency)), w - vec3(1.0, 1.0, 1.0));

    return mix(mix(mix(n000, n100, u.x), mix(n010, n110, u.x), u.y),
               mix(mix(n001, n101, u.x), mix(n011, n111, u.x), u.y), u.z);
}

float worleyNoise(vec3 x, float frequency) {
    vec3 cell = floor(x);
    vec3 w = fract(x);

    float nearest = 1e4;
    for (int dz = -1; dz <= 1; dz++) {
        for (int dy = -1; dy <= 1; dy++) {
            for (int dx = -1; dx <= 1; dx++) {
                vec3 neighbour = vec3(dx, dy, dz);
                vec3 featurePoint = hash33(mod(cell + neighbour, frequency)) * 0.5 + 0.5 + neighbour;
                vec3 d = w - featurePoint;
                nearest = min(nearest, dot(d, d));
            }
        }
    }

    return 1.0 - nearest;
}

float perlinFbm(vec3 p, float frequency, int octaves) {
    const float gain = 0.5547;
    float amplitude = 1.0;
    float sum = 0.0;
    for (int i = 0; i < octaves; i++) {
        sum += amplitude * gradientNoise(p * frequency, frequency);
        frequency *= 2.0;
        amplitude *= gain;
    }
    return sum;
}

float worleyFbm(vec3 p, float frequency) {
    return clamp(worleyNoise(p * frequency, frequency) * 0.625
               + worleyNoise(p * frequency * 2.0, frequency * 2.0) * 0.25
               + worleyNoise(p * frequency * 4.0, frequency * 4.0) * 0.125, 0.0, 1.0);
}
"#;

const NOISE_SHAPE_FRAGMENT_SHADER: &str = r#"
in vec2 vUv;
uniform float uLayer;
uniform float uSize;
out vec4 FragColor;

const float BASE_FREQUENCY = 12.0;

void main() {
    vec3 uvw = vec3(gl_FragCoord.xy / uSize, uLayer);

    float perlin = 0.5 + 0.5 * perlinFbm(uvw, BASE_FREQUENCY, 4); // LOW-END: eran 5 octavas.
    perlin = abs(perlin * 2.0 - 1.0);

    float worleyLow = worleyFbm(uvw, BASE_FREQUENCY);
    float worleyMid = worleyFbm(uvw, BASE_FREQUENCY * 2.0);
    float worleyHigh = worleyFbm(uvw, BASE_FREQUENCY * 4.0);

    float perlinWorley = remap(perlin, 0.0, 1.0, worleyLow, 1.0);
    FragColor = vec4(perlinWorley, worleyLow, worleyMid, worleyHigh);
}
"#;

const NOISE_DETAIL_FRAGMENT_SHADER: &str = r#"
in vec2 vUv;
uniform float uLayer;
uniform float uSize;
out vec4 FragColor;

const float PERLIN_FREQUENCY = 3.0;
const float WORLEY_FREQUENCY = 4.0;
const float PERLIN_GAIN = 1.3;
const float WORLEY_FLOOR = 0.46;
const float WORLEY_CEILING = 0.82;
const float WISP_FREQUENCY = 6.0;
const vec3 WISP_SQUASH = vec3(1.0, 2.0, 1.0);
const float WISP_BEND = 0.06;
const float WISP_WIDTH = 0.20;

float stretchedWorley(vec3 uvw, float frequency) {
    return saturate(remap(worleyFbm(uvw, frequency), WORLEY_FLOOR, WORLEY_CEILING, 0.0, 1.0));
}

float wisps(vec3 uvw) {
    vec3 bend = vec3(perlinFbm(uvw + vec3(0.31, 0.11, 0.73), 2.0, 2),
                     perlinFbm(uvw + vec3(0.67, 0.43, 0.19), 2.0, 2),
                     perlinFbm(uvw + vec3(0.13, 0.89, 0.47), 2.0, 2));
    vec3 p = (uvw + WISP_BEND * bend) * WISP_SQUASH;

    float sheetA = perlinFbm(p, WISP_FREQUENCY, 2);
    float sheetB = perlinFbm(p + vec3(0.37, 0.71, 0.19), WISP_FREQUENCY, 2);
    return saturate(1.0 - length(vec2(sheetA, sheetB)) / WISP_WIDTH);
}

void main() {
    vec3 uvw = vec3(gl_FragCoord.xy / uSize, uLayer);
    FragColor = vec4(
        saturate(0.5 + PERLIN_GAIN * perlinFbm(uvw, PERLIN_FREQUENCY, 3)) /* LOW-END: eran 4 octavas */,
        stretchedWorley(uvw, WORLEY_FREQUENCY),
        stretchedWorley(uvw, WORLEY_FREQUENCY * 2.0),
        wisps(uvw));
}
"#;

const NOISE_PLANAR_FRAGMENT_SHADER: &str = r#"
in vec2 vUv;
uniform float uSize;
out vec4 FragColor;

float perlinSlice(vec2 uv, float slice, float frequency, int octaves) {
    return saturate(0.5 + 0.5 * perlinFbm(vec3(uv, slice), frequency, octaves));
}

void main() {
    vec2 uv = gl_FragCoord.xy / uSize;

    vec3 cellPoint = vec3(uv, 0.37);
    float cells = saturate(0.7 * worleyNoise(cellPoint * 32.0, 32.0) + 0.3 * worleyNoise(cellPoint * 64.0, 64.0));

    FragColor = vec4(
        perlinSlice(uv, 0.13, 4.0, 5),
        cells,
        perlinSlice(uv, 0.61, 16.0, 4),
        perlinSlice(uv, 0.83, 2.0, 4));
}
"#;

const WEATHER_FRAGMENT_SHADER: &str = r#"#version 330 core
in vec2 vUv;
uniform sampler2D uPlanar;
uniform float uCoverage;
uniform float uType;
uniform vec2 uCoverageDriftA;
uniform vec2 uCoverageDriftB;
uniform float uSize;
out vec4 FragColor;

const float FIELD_EDGE = 0.50;
const float FIELD_MIN_FILL = 0.35;
const float SCATTER_FILL = 0.85;
const float SCATTER_PATCH_LOW = 0.40;
const float SCATTER_PATCH_HIGH = 0.58;
const float FIELD_CONTRAST = 4.5;

float saturate(float x) {
    return clamp(x, 0.0, 1.0);
}

void main() {
    vec2 uv = gl_FragCoord.xy / uSize;

    float systems = texture(uPlanar, uv + uCoverageDriftA).r;
    float clumps = texture(uPlanar, uv * 3.0 + uCoverageDriftB + vec2(0.37, 0.11)).r;
    float patches = texture(uPlanar, (uv + uCoverageDriftA) * 8.0 + vec2(0.83, 0.47)).r;

    float blended = systems * 0.45 + clumps * 0.33 + patches * 0.22;
    float field = saturate((blended - 0.5) * FIELD_CONTRAST + 0.5);

    float amount = uCoverage;
    float coverage = smoothstep(0.0, FIELD_EDGE, field - (1.0 - amount)) * mix(FIELD_MIN_FILL, 1.0, amount);

    float scattered = amount * SCATTER_FILL * smoothstep(SCATTER_PATCH_LOW, SCATTER_PATCH_HIGH, patches);
    coverage = max(coverage, scattered);

    float regions = texture(uPlanar, uv * 2.0 + uCoverageDriftA + vec2(0.71, 0.29)).a;
    float heaps = texture(uPlanar, (uv + uCoverageDriftA) * 9.0 + vec2(0.19, 0.91)).r;
    float type = saturate(uType + (regions - 0.5) * 2.0 + (heaps - 0.5) * 2.5 + (coverage - 0.55) * 1.2);

    vec2 bend = texture(uPlanar, uv * 2.0 + uCoverageDriftA + vec2(0.13, 0.57)).rb;

    FragColor = vec4(coverage, type, bend);
}
"#;

const CLOUD_FRAGMENT_SHADER: &str = r#"
in vec2 vUv;
uniform mat4 uInvViewProjection;
uniform mat4 uViewProjection;
uniform vec3 uCameraPos;
uniform vec3 uLightDir;
uniform vec3 uLightIlluminance;
uniform vec3 uNightAmbient;
uniform sampler2D uSkyView;
uniform sampler3D uShapeNoise;
uniform sampler3D uDetailNoise;
uniform sampler2D uPlanarNoise;
uniform sampler2D uWeatherMap;
uniform vec4 uCloudLayer;
uniform vec4 uCloudNoise;
uniform vec3 uShapeDrift;
uniform vec3 uDetailDrift;
uniform vec4 uWeather;
uniform vec4 uHighClouds;
uniform vec2 uHighDrift;
uniform vec4 uMidClouds;
uniform vec2 uMidDrift;
uniform vec4 uLowClouds;
uniform vec2 uLowDrift;
uniform vec4 uStormClouds;
uniform vec3 uStormDrift;
uniform float uPrecipitation;
uniform float uColorSeed;
uniform float uFormationPhase;
uniform float uExposure;
out vec4 FragColor;

const float CLOUD_MIN_COVERAGE = 0.01;
const float SHEET_THICKNESS = 0.11;

const float SHAPE_FLOOR = 0.64;
const float SHAPE_CEILING = 0.99;
const float EDGE_WIDTH = 0.65;
const float BODY_DENSITY = 2.2;
const float CORE_START = 0.02;
const float CORE_FULL = 0.90;
const float CORE_DENSITY = 18.0;
const float FRINGE_REACH = 0.50;
const float FRINGE_DENSITY = 1.0;
const float FRINGE_SOFTNESS = 0.65;
const float VEIL_REACH = 0.25;
const float VEIL_DENSITY = 0.08;
const float OVERCAST_START = 0.80;
const float OVERCAST_RATE = 2.0;
const float BAND_EDGE = 0.2;

const vec3 DETAIL_WEIGHTS = vec3(0.5, 0.3, 0.2);
const float DETAIL_CONTRAST = 1.25;
const float FINE_DETAIL_SCALE = 4.0;
const float FINE_DETAIL_WEIGHT = 0.0; // LOW-END: detalle fino desactivado.

// Las distancias de desvanecido se escalan al tamaño del mundo del juego.
const float WISP_FADE_START = 400.0;
const float WISP_FADE_END = 1000.0;
const float FINE_DETAIL_FADE_START = 300.0;
const float FINE_DETAIL_FADE_END = 900.0;
const float DETAIL_FADE_START = 1200.0;
const float DETAIL_FADE_END = 4000.0;

const float SHAPE_BEND = 300.0;
// Amplitud (m) de la ondulación vertical de la capa de nubes. Sin ella todas
// las bases quedan a la misma cota y el horizonte dibuja una línea recta.
const float CLOUD_BASE_VARIATION = 90.0;

const float MAX_CLOUD_DISTANCE = 1200.0; // LOW-END: era 1600.
const int MAX_VIEW_STEPS = 40; // LOW-END: era 80.
const float STEPS_THROUGH_LAYER = 16.0; // LOW-END: era 32.
const float STEP_GROWTH = 0.03; // LOW-END: era 0.02.
// Desvanecido de las nubes lejanas antes del corte de distancia. Sin él, el
// borde donde la capa deja de muestrearse se ve como una línea recta sobre el
// horizonte.
const float DISTANCE_FADE_START = 0.45;
const float DISTANCE_FADE_END = 0.90;
// Neblina de distancia (perspectiva aérea). La atmósfera de la tabla del cielo
// es de escala terrestre y aquí las nubes están a pocos cientos de metros, así
// que apenas las difumina. Sin este término la capa lejana conserva todo su
// contraste y se recorta como una banda recta sobre el horizonte.
const float DISTANCE_HAZE_START = 60.0;
const float DISTANCE_HAZE_RANGE = 280.0;

const int LIGHT_STEPS = 1; // LOW-END: era 2.
const float LIGHT_FIRST_STEP = 10.0;
const float LIGHT_STEP_GROWTH = 2.0;
const float LIGHT_DETAIL_DISTANCE = 1200.0;

const int SCATTERING_OCTAVES = 2; // LOW-END: era 4.
const float OCTAVE_ENERGY = 0.6;
const float OCTAVE_PENETRATION = 0.3;
const float OCTAVE_SPREAD = 0.5;
const float FORWARD_WEIGHT = 0.48;
const float AUREOLE_SHARPNESS = 0.96;
const float AUREOLE_WEIGHT = 0.05;

const float IRIDESCENCE_INNER = 3.0;
const float IRIDESCENCE_OUTER = 24.0;
const float IRIDESCENCE_STRENGTH = 0.0; // LOW-END: iridiscencia desactivada.
const float IRIDESCENCE_BANDS_PER_DEGREE = 0.04;
const float IRIDESCENCE_BANDS_PER_DEPTH = 0.6;
const float AMBIENT_FAR_SIDE = 0.45;

// Parámetros de nubes de tormenta.
const float STORM_CORE_DENSITY = 40.0;
const float STORM_ANVIL_SPREAD = 0.4;
const float STORM_UPDRAFT_STRENGTH = 0.3;

// Parámetros de silver lining.
const float SILVER_LINING_ANGLE = 0.15;
const float SILVER_LINING_WIDTH = 0.08;
const float SILVER_LINING_STRENGTH = 0.0; // LOW-END: silver lining desactivado.

const float STORM_CLOUD_DARKENING = 0.7;

// Parámetros de god rays.
const float GOD_RAY_SAMPLES = 4.0; // LOW-END: era 16 (la función no se llama en main).
const float GOD_RAY_DECAY = 0.95;
const float GOD_RAY_EXPOSURE = 0.15;
const float GOD_RAY_INTENSITY = 0.0; // LOW-END: god rays desactivados.
const float CLOUD_EXTINCTION = 0.012;

// Capas medias/bajas finas en el camino visible: desactivadas por defecto.
// Con el grosor del mundo se veían como sábanas planas y bandas rectas en
// el horizonte. Ahora la capa media es más fina (18 m), con densidad
// atenuada x0.55, y la baja sigue fuera del camino visible por ser la más
// propensa a bandas rectas (80 m de altitud, 12 m de grosor). Poner esto
// en true solo activa la capa media fina; no tiene coste si es false.
const bool ENABLE_THIN_MID_LOW = false;

float cloudHeightFraction(float altitude, float baseHeight, float topHeight) {
    return (altitude - baseHeight) / (topHeight - baseHeight);
}

float cloudTopFraction(float type) {
    return mix(SHEET_THICKNESS, 1.0, type * type);
}

float cloudHeightProfile(float heightFraction, float type) {
    float top = cloudTopFraction(type);
    float baseRise = mix(0.45, 0.10, type) * top;
    return smoothstep(0.0, baseRise, heightFraction) * (1.0 - smoothstep(top * 0.45, top, heightFraction));
}

// Perfil específico para nubes de tormenta (cumulonimbus).
float stormHeightProfile(float heightFraction) {
    // Base ancha, torre central, yunque en la parte superior.
    float base = smoothstep(0.0, 0.15, heightFraction);
    float tower = smoothstep(0.15, 0.7, heightFraction) * (1.0 - smoothstep(0.7, 0.85, heightFraction));
    float anvil = smoothstep(0.85, 0.95, heightFraction) * (1.0 - smoothstep(0.95, 1.0, heightFraction));
    return base + tower * 1.5 + anvil * 0.5;
}

// Perfil para nubes medias (altocúmulos/altostratos).
float midHeightProfile(float heightFraction) {
    // Capa más uniforme, menos verticalidad.
    return smoothstep(0.0, 0.2, heightFraction) * (1.0 - smoothstep(0.45, 1.0, heightFraction));
}

// Perfil para nubes bajas (estratos/estratocúmulos).
float lowHeightProfile(float heightFraction) {
    // Muy plana, capa delgada.
    return smoothstep(0.0, 0.15, heightFraction) * (1.0 - smoothstep(0.4, 1.0, heightFraction));
}

struct CloudColumn {
    float coverage;
    float type;
    vec2 bend;
    // Desplazamiento vertical de la capa en esta columna. Sin él la base de
    // todas las nubes queda a la misma altitud y el horizonte se ve como una
    // línea recta perfecta.
    float baseOffset;
};

CloudColumn sampleCloudColumn(vec2 worldXZ) {
    vec4 weather = texture(uWeatherMap, worldXZ / uWeather.z);
    return CloudColumn(
        weather.r,
        weather.g,
        (weather.ba - 0.5) * SHAPE_BEND,
        (weather.a - 0.5) * 2.0 * CLOUD_BASE_VARIATION);
}

float cloudShape(vec3 position, CloudColumn column, float heightFraction, out vec3 billows, out float profile) {
    vec3 lookup = position + uShapeDrift;
    // Domain warp suave: deforma la búsqueda de forma con ruido de baja
    // frecuencia para romper la repetición del tile, y estira la nube en
    // horizontal (más ancha que alta, como un cúmulo real).
    vec2 warp = vec2(
        perlinFbm(lookup * 0.0012 + vec3(11.0, 0.0, 7.0), 1.0, 1), /* LOW-END: era 2 octavas */
        perlinFbm(lookup * 0.0012 + vec3(3.0, 0.0, 19.0), 1.0, 1)); /* LOW-END: era 2 octavas */
    lookup.xz += warp * 180.0;
    lookup.xz *= 0.85;
    lookup.y *= 1.25;
    lookup.xz += column.bend;
    vec4 shape = texture(uShapeNoise, lookup / uCloudNoise.x);
    billows = shape.gba;

    float lumps = dot(billows, vec3(0.625, 0.25, 0.125));
    float cloudiness = remap(shape.r, lumps - 1.0, 1.0, 0.0, 1.0);
    cloudiness = saturate(remap(cloudiness, SHAPE_FLOOR, SHAPE_CEILING, 0.0, 1.0));

    profile = cloudHeightProfile(heightFraction, column.type);
    return cloudiness * profile;
}

// Forma para nubes de tormenta con ascensos fuertes.
float stormShape(vec3 position, CloudColumn column, float heightFraction, out vec3 billows, out float profile) {
    vec3 lookup = position + uStormDrift * 0.5;
    lookup.xz += column.bend * 1.5; // Más distorsión en tormentas.

    vec4 shape = texture(uShapeNoise, lookup / uCloudNoise.x);
    billows = shape.gba;

    float lumps = dot(billows, vec3(0.625, 0.25, 0.125));
    float cloudiness = remap(shape.r, lumps - 1.0, 1.0, 0.0, 1.0);
    cloudiness = saturate(remap(cloudiness, SHAPE_FLOOR * 0.8, SHAPE_CEILING, 0.0, 1.0)); // Umbral más bajo.

    // Añadir ascensos (updrafts) usando ruido adicional.
    float updraft = perlinFbm(position * 0.002 + uFormationPhase * 0.1, 1.0, 3);
    cloudiness += updraft * STORM_UPDRAFT_STRENGTH * (1.0 - heightFraction); // Más fuerte en la base.

    profile = stormHeightProfile(heightFraction);
    return cloudiness * profile;
}

// Forma para nubes medias.
float midShape(vec3 position, CloudColumn column, float heightFraction, out vec3 billows, out float profile) {
    vec3 lookup = position + vec3(uMidDrift, 0.0) * 0.3;
    lookup.xz += column.bend * 0.5;

    vec4 shape = texture(uShapeNoise, lookup / uCloudNoise.x);
    billows = shape.gba;

    float lumps = dot(billows, vec3(0.625, 0.25, 0.125));
    float cloudiness = remap(shape.r, lumps - 1.0, 1.0, 0.0, 1.0);
    cloudiness = saturate(remap(cloudiness, SHAPE_FLOOR, SHAPE_CEILING, 0.0, 1.0));

    profile = midHeightProfile(heightFraction);
    return cloudiness * profile;
}

// Forma para nubes bajas.
float lowShape(vec3 position, CloudColumn column, float heightFraction, out vec3 billows, out float profile) {
    vec3 lookup = position + vec3(uLowDrift, 0.0) * 0.2;
    lookup.xz += column.bend * 0.3;

    vec4 shape = texture(uShapeNoise, lookup / uCloudNoise.x);
    billows = shape.gba;

    float lumps = dot(billows, vec3(0.625, 0.25, 0.125));
    float cloudiness = remap(shape.r, lumps - 1.0, 1.0, 0.0, 1.0);
    cloudiness = saturate(remap(cloudiness, SHAPE_FLOOR * 1.1, SHAPE_CEILING, 0.0, 1.0)); // Umbral más alto = más estratificado.

    profile = lowHeightProfile(heightFraction);
    return cloudiness * profile;
}

struct CloudDetail {
    float folding;
    float wisps;
};

CloudDetail cloudDetail(vec3 position, float heightFraction, vec3 billows, float viewDistance) {
    vec3 swirl = (billows - 0.5) * uCloudNoise.z * (1.0 - heightFraction);
    vec3 lookup = (position + uDetailDrift + swirl) / uCloudNoise.y;

    vec4 noise = texture(uDetailNoise, lookup);
    float detail = dot(noise.rgb, DETAIL_WEIGHTS);

    // LOW-END: segunda muestra de detalle fino eliminada (FINE_DETAIL_WEIGHT = 0).
    // Se pierde el grano fino de cerca; la forma y el detalle base se conservan.

    detail = saturate((detail - 0.5) * DETAIL_CONTRAST + 0.5);
    float foldingVisible = 1.0 - smoothstep(DETAIL_FADE_START, DETAIL_FADE_END, viewDistance);
    float wispsVisible = 0.0; // LOW-END: wisps desactivados; bordes algo menos plumosos.
    return CloudDetail((detail - 0.5) * foldingVisible, noise.a * wispsVisible);
}

// Detalle simplificado para nubes de tormenta (menos detalle, más volumen).
CloudDetail stormDetail(vec3 position, float heightFraction, vec3 billows, float viewDistance) {
    vec3 swirl = (billows - 0.5) * uCloudNoise.z * (1.0 - heightFraction) * 1.5;
    vec3 lookup = (position + uDetailDrift * 1.2 + swirl) / uCloudNoise.y;

    vec4 noise = texture(uDetailNoise, lookup);
    float detail = dot(noise.rgb, DETAIL_WEIGHTS);

    // Menos detalle fino, más estructura gruesa.
    detail = saturate((detail - 0.4) * DETAIL_CONTRAST * 0.7 + 0.5);
    float foldingVisible = 1.0 - smoothstep(DETAIL_FADE_START * 0.5, DETAIL_FADE_END * 0.5, viewDistance);
    return CloudDetail((detail - 0.5) * foldingVisible, 0.0); // Sin wisps en tormentas.
}

float cloudThreshold(float coverage) {
    return 1.0 - coverage - max(coverage - OVERCAST_START, 0.0) * OVERCAST_RATE;
}

float cloudDensityFromExcess(float excess, float wisps) {
    float veil = VEIL_DENSITY * smoothstep(-VEIL_REACH, 0.0, excess);

    float level = saturate(-excess / FRINGE_REACH);
    float fringe = FRINGE_DENSITY * smoothstep(level, level + FRINGE_SOFTNESS, wisps);

    float body = smoothstep(0.0, EDGE_WIDTH, excess)
               * mix(BODY_DENSITY, CORE_DENSITY, smoothstep(CORE_START, CORE_FULL, excess));

    return veil + max(fringe, body);
}

// Densidad para nubes de tormenta (más densa, núcleo fuerte).
float stormDensityFromExcess(float excess, float wisps) {
    float veil = VEIL_DENSITY * 0.5 * smoothstep(-VEIL_REACH * 2.0, 0.0, excess);

    float level = saturate(-excess / (FRINGE_REACH * 1.5));
    float fringe = FRINGE_DENSITY * 2.0 * smoothstep(level, level + FRINGE_SOFTNESS, wisps);

    float body = smoothstep(0.0, EDGE_WIDTH * 1.5, excess)
               * mix(BODY_DENSITY * 2.0, STORM_CORE_DENSITY, smoothstep(CORE_START, CORE_FULL, excess));

    // Yunque (anvil) en la parte superior.
    float anvil = smoothstep(0.85, 1.0, excess) * STORM_CORE_DENSITY * 0.3 * STORM_ANVIL_SPREAD;

    return veil + max(fringe, body) + anvil;
}

float cloudDensity(vec3 position, float viewDistance) {
    CloudColumn column = sampleCloudColumn(position.xz);
    float heightFraction = cloudHeightFraction(
        position.y,
        uCloudLayer.x + column.baseOffset,
        uCloudLayer.y + column.baseOffset);
    if (heightFraction <= 0.0 || heightFraction >= 1.0) {
        return 0.0;
    }

    if (column.coverage < CLOUD_MIN_COVERAGE) {
        return 0.0;
    }

    vec3 billows;
    float profile;
    float cloudiness = cloudShape(position, column, heightFraction, billows, profile);
    // Formación/disolución orgánica: la densidad respira lentamente con
    // la fase de formación, con variación espacial, en vez de deslizarse
    // como un bloque rígido. uFormationPhase avanza en CloudState::update.
    float form = 0.5 + 0.5 * sin(uFormationPhase * 0.45 + dot(position.xz, vec2(0.0011, 0.0007)));
    cloudiness = saturate(cloudiness * (0.90 + 0.20 * form));
    float threshold = cloudThreshold(column.coverage);

    float strength = uCloudLayer.w * profile;
    if (profile <= 0.0 || cloudiness + 0.5 * strength - threshold <= -max(FRINGE_REACH, VEIL_REACH)) {
        return 0.0;
    }

    CloudDetail detail = cloudDetail(position, heightFraction, billows, viewDistance);
    float density = cloudDensityFromExcess(cloudiness - detail.folding * strength - threshold, detail.wisps);

    return density * smoothstep(0.0, BAND_EDGE, profile);
}

float midCloudDensity(vec3 position, float viewDistance) {
    float baseHeight = uMidClouds.x - uMidClouds.w * 0.5;
    float topHeight = uMidClouds.x + uMidClouds.w * 0.5;
    float heightFraction = cloudHeightFraction(position.y, baseHeight, topHeight);
    if (heightFraction <= 0.0 || heightFraction >= 1.0) {
        return 0.0;
    }

    CloudColumn column = sampleCloudColumn(position.xz);
    float coverage = uMidClouds.y * column.coverage;
    if (coverage < CLOUD_MIN_COVERAGE) {
        return 0.0;
    }

    vec3 billows;
    float profile;
    float cloudiness = midShape(position, column, heightFraction, billows, profile);
    float threshold = 1.0 - coverage;

    if (profile <= 0.0 || cloudiness - threshold <= -FRINGE_REACH) {
        return 0.0;
    }

    CloudDetail detail = cloudDetail(position, heightFraction, billows, viewDistance);
    float density = cloudDensityFromExcess(cloudiness - detail.folding * 0.5 - threshold, detail.wisps);

    return density * smoothstep(0.0, BAND_EDGE, profile) * uMidClouds.z * 0.55; // uMidClouds.z = extinction multiplier.
}

float lowCloudDensity(vec3 position, float viewDistance) {
    float baseHeight = uLowClouds.x - uLowClouds.w * 0.5;
    float topHeight = uLowClouds.x + uLowClouds.w * 0.5;
    float heightFraction = cloudHeightFraction(position.y, baseHeight, topHeight);
    if (heightFraction <= 0.0 || heightFraction >= 1.0) {
        return 0.0;
    }

    CloudColumn column = sampleCloudColumn(position.xz);
    float coverage = uLowClouds.y * column.coverage;
    if (coverage < CLOUD_MIN_COVERAGE) {
        return 0.0;
    }

    vec3 billows;
    float profile;
    float cloudiness = lowShape(position, column, heightFraction, billows, profile);
    float threshold = 1.0 - coverage;

    if (profile <= 0.0 || cloudiness - threshold <= -FRINGE_REACH) {
        return 0.0;
    }

    CloudDetail detail = cloudDetail(position, heightFraction, billows, viewDistance);
    float density = cloudDensityFromExcess(cloudiness - detail.folding * 0.3 - threshold, detail.wisps);

    return density * smoothstep(0.0, BAND_EDGE, profile) * uLowClouds.z * 0.45;
}

float stormCloudDensity(vec3 position, float viewDistance) {
    float baseHeight = uStormClouds.x - uStormClouds.w * 0.5;
    float topHeight = uStormClouds.x + uStormClouds.w * 0.5;
    float heightFraction = cloudHeightFraction(position.y, baseHeight, topHeight);
    if (heightFraction <= 0.0 || heightFraction >= 1.0) {
        return 0.0;
    }

    CloudColumn column = sampleCloudColumn(position.xz);
    float coverage = uStormClouds.y * column.coverage;
    if (coverage < CLOUD_MIN_COVERAGE) {
        return 0.0;
    }

    vec3 billows;
    float profile;
    float cloudiness = stormShape(position, column, heightFraction, billows, profile);
    float threshold = 1.0 - coverage * 1.2; // Tormentas más opacas.

    if (profile <= 0.0 || cloudiness - threshold <= -FRINGE_REACH * 2.0) {
        return 0.0;
    }

    CloudDetail detail = stormDetail(position, heightFraction, billows, viewDistance);
    float density = stormDensityFromExcess(cloudiness - detail.folding * 0.8 - threshold, detail.wisps);

    return density * smoothstep(0.0, BAND_EDGE, profile) * uStormClouds.z;
}

struct CloudLight {
    vec3 sunDirection;
    vec3 sun;
    vec3 skyAmbient;
    vec3 groundAmbient;
};

CloudLight computeCloudLight() {
    CloudLight light;
    light.sunDirection = uLightDir;

    float layerCentre = 0.5 * (uCloudLayer.x + uCloudLayer.y);
    light.sun = uLightIlluminance
              * atmosphereTransmittance(vec3(0.0, PLANET_RADIUS + layerCentre, 0.0), light.sunDirection);

    vec3 sky = texture(uSkyView, skyViewUv(vec3(0.0, 1.0, 0.0))).rgb * 0.36;
    sky += texture(uSkyView, skyViewUv(vec3(0.866, 0.5, 0.0))).rgb * 0.16;
    sky += texture(uSkyView, skyViewUv(vec3(-0.866, 0.5, 0.0))).rgb * 0.16;
    sky += texture(uSkyView, skyViewUv(vec3(0.0, 0.5, 0.866))).rgb * 0.16;
    sky += texture(uSkyView, skyViewUv(vec3(0.0, 0.5, -0.866))).rgb * 0.16;
    light.skyAmbient = sky + uNightAmbient;

    vec3 sunAtGround = uLightIlluminance
                     * atmosphereTransmittance(vec3(0.0, PLANET_RADIUS + 1.0, 0.0), light.sunDirection)
                     * max(light.sunDirection.y, 0.0);
    float cloudShade = 1.0 - 0.6 * uWeather.x;
    light.groundAmbient = GROUND_ALBEDO / PI * (sunAtGround * cloudShade + PI * sky);

    light.groundAmbient += sky * (1.0 - exp(-uCloudLayer.x / RAYLEIGH_SCALE_HEIGHT));
    light.groundAmbient += uNightAmbient;

    return light;
}

float henyeyGreenstein(float mu, float g) {
    float g2 = g * g;
    return (1.0 - g2) / (4.0 * PI * pow(1.0 + g2 - 2.0 * g * mu, 1.5));
}

float cloudPhase(float mu, float spread) {
    float broad = mix(henyeyGreenstein(mu, -0.25 * spread), henyeyGreenstein(mu, 0.8 * spread), FORWARD_WEIGHT);
    return mix(broad, henyeyGreenstein(mu, AUREOLE_SHARPNESS * spread), AUREOLE_WEIGHT);
}

// Fase de scattering para nubes de tormenta (más forward scattering).
float stormPhase(float mu, float spread) {
    float g = 0.9 * spread; // Muy forward.
    float g2 = g * g;
    return (1.0 - g2) / (4.0 * PI * pow(1.0 + g2 - 2.0 * g * mu, 1.5));
}

vec3 iridescence(float mu, float opticalDepth) {
    // LOW-END: iridiscencia desactivada; se pierde el tinte arcoiris
    // fino cerca del sol en nubes delgadas.
    return vec3(1.0);
    float angle = degrees(acos(clamp(mu, -1.0, 1.0)));
    float nearSun = smoothstep(IRIDESCENCE_INNER, IRIDESCENCE_INNER + 5.0, angle)
                  * (1.0 - smoothstep(IRIDESCENCE_OUTER - 12.0, IRIDESCENCE_OUTER, angle));
    float thin = exp(-1.5 * opticalDepth);

    float band = angle * IRIDESCENCE_BANDS_PER_DEGREE + opticalDepth * IRIDESCENCE_BANDS_PER_DEPTH;
    vec3 spectrum = 1.0 + cos(2.0 * PI * (band + vec3(0.0, 0.33, 0.67)));

    return mix(vec3(1.0), spectrum, IRIDESCENCE_STRENGTH * nearSun * thin);
}

// Silver lining effect: brillo en bordes iluminados.
float silverLining(float mu, float density, float profile) {
    // LOW-END: silver lining desactivado; se pierde el borde brillante
    // cuando el sol esta detras de la nube.
    return 0.0;
    // Solo cuando el sol está detrás de la nube (backlit).
    if (mu > -0.1) return 0.0; // No backlit.

    float backlit = 1.0 + mu; // 0 en mu=-1 (sol frontal), 1 en mu=0 (sol lateral), >0 en backlit.
    float edge = 1.0 - smoothstep(0.0, SILVER_LINING_WIDTH, abs(profile - 0.5) * 2.0); // Borde superior/inferior.
    float densityFactor = smoothstep(0.1, 1.0, density);

    return backlit * edge * densityFactor * SILVER_LINING_STRENGTH;
}

float sunOpticalDepth(vec3 position, vec3 sunDirection, float viewDistance) {
    float density = 0.0;
    float stepSize = LIGHT_FIRST_STEP;
    float travelled = 0.0;

    for (int i = 0; i < LIGHT_STEPS; i++) {
        vec3 p = position + sunDirection * (travelled + 0.5 * stepSize);
        density += cloudDensity(p, max(viewDistance, LIGHT_DETAIL_DISTANCE)) * stepSize;
        travelled += stepSize;
        stepSize *= LIGHT_STEP_GROWTH;
    }

    return density * uCloudLayer.z;
}

// Optical depth para nubes de tormenta.
float stormSunOpticalDepth(vec3 position, vec3 sunDirection, float viewDistance) {
    float density = 0.0;
    float stepSize = LIGHT_FIRST_STEP;
    float travelled = 0.0;

    for (int i = 0; i < LIGHT_STEPS; i++) {
        vec3 p = position + sunDirection * (travelled + 0.5 * stepSize);
        density += stormCloudDensity(p, max(viewDistance, LIGHT_DETAIL_DISTANCE)) * stepSize;
        travelled += stepSize;
        stepSize *= LIGHT_STEP_GROWTH;
    }

    return density * uStormClouds.z;
}

float sunScattering(float opticalDepth, float mu) {
    float scattering = 0.0;
    float energy = 1.0;
    float penetration = 1.0;
    float spread = 1.0;
    for (int i = 0; i < SCATTERING_OCTAVES; i++) {
        scattering += energy * cloudPhase(mu, spread) * exp(-opticalDepth * penetration);
        energy *= OCTAVE_ENERGY;
        penetration *= OCTAVE_PENETRATION;
        spread *= OCTAVE_SPREAD;
    }
    return scattering;
}

// Scattering para tormenta.
float stormSunScattering(float opticalDepth, float mu) {
    float scattering = 0.0;
    float energy = 1.0;
    float penetration = 1.0;
    float spread = 1.0;
    for (int i = 0; i < SCATTERING_OCTAVES; i++) {
        scattering += energy * stormPhase(mu, spread) * exp(-opticalDepth * penetration);
        energy *= OCTAVE_ENERGY * 0.8; // Menos energía en octavas altas.
        penetration *= OCTAVE_PENETRATION * 1.2; // Más penetración.
        spread *= OCTAVE_SPREAD;
    }
    return scattering;
}

vec3 cloudAmbient(float heightFraction, CloudLight light) {
    float h = saturate(heightFraction);
    return 0.5 * (light.skyAmbient * mix(AMBIENT_FAR_SIDE, 1.0, h) + light.groundAmbient * mix(1.0, AMBIENT_FAR_SIDE, h));
}

// Color de nube basado en hora, clima y tipo.
vec3 cloudColor(vec3 baseRadiance, float heightFraction, float density, float mu, float opticalDepth, float stormFactor, float precipitation, CloudLight light) {
    vec3 color = baseRadiance;

    // Silver lining.
    float sl = silverLining(mu, density, heightFraction);
    color += light.sun * sl * vec3(1.0, 0.97, 0.92); // Tono cálido suave en silver lining.

    // Oscurecimiento por tormenta.
    if (stormFactor > 0.0) {
        vec3 stormTint = vec3(0.3, 0.28, 0.25); // Gris azulado oscuro.
        color = mix(color, color * stormTint, stormFactor * STORM_CLOUD_DARKENING);
    }

    // Tinte por precipitación.
    if (precipitation > 0.0) {
        vec3 rainTint = vec3(0.7, 0.7, 0.75); // Gris frío.
        color = mix(color, color * rainTint, precipitation * 0.5);
    }

    // Variación diurna sutil.
    float timeVariation = sin(uColorSeed * 6.28 + heightFraction * 3.14) * 0.012;
    color += vec3(timeVariation, timeVariation * 0.8, timeVariation * 0.6);

    // Iridescencia.
    color *= iridescence(mu, opticalDepth);

    return color;
}

vec3 cloudRadiance(vec3 position, float viewDistance, float mu, CloudLight light) {
    float opticalDepth = sunOpticalDepth(position, light.sunDirection, viewDistance);
    vec3 sunlight = light.sun * sunScattering(opticalDepth, mu) * iridescence(mu, opticalDepth);
    vec3 ambient = cloudAmbient(cloudHeightFraction(position.y, uCloudLayer.x, uCloudLayer.y), light);
    return sunlight + ambient;
}

vec3 stormCloudRadiance(vec3 position, float viewDistance, float mu, CloudLight light) {
    float opticalDepth = stormSunOpticalDepth(position, light.sunDirection, viewDistance);
    vec3 sunlight = light.sun * stormSunScattering(opticalDepth, mu) * iridescence(mu, opticalDepth);
    vec3 ambient = cloudAmbient(cloudHeightFraction(position.y, uStormClouds.x - uStormClouds.w * 0.5, uStormClouds.x + uStormClouds.w * 0.5), light);
    // Tormentas tienen menos luz ambiental, más oscuridad.
    return sunlight + ambient * 0.3;
}

struct CloudLayerResult {
    vec3 scattered;
    float transmittance;
    float distance;
    float firstHit;
};

CloudLayerResult emptyCloudLayer() {
    CloudLayerResult result;
    result.scattered = vec3(0.0);
    result.transmittance = 1.0;
    result.distance = 0.0;
    result.firstHit = 1e9;
    return result;
}

bool cloudLayerSegment(vec3 origin, vec3 direction, float baseHeight, float topHeight, out float tStart, out float tEnd) {
    float innerRadius = PLANET_RADIUS + baseHeight;
    float outerRadius = PLANET_RADIUS + topHeight;
    float originRadius = length(origin);

    vec2 inner = raySphere(origin, direction, innerRadius);
    vec2 outer = raySphere(origin, direction, outerRadius);

    if (originRadius < innerRadius) {
        if (direction.y <= 0.0 || raySphere(origin, direction, PLANET_RADIUS).x > 0.0) {
            return false;
        }
        tStart = inner.y;
        tEnd = outer.y;
    } else if (originRadius < outerRadius) {
        tStart = 0.0;
        tEnd = inner.x > 0.0 ? inner.x : outer.y;
    } else {
        if (outer.x <= 0.0) {
            return false;
        }
        tStart = outer.x;
        tEnd = inner.x > 0.0 ? inner.x : outer.y;
    }

    return tEnd > tStart;
}

vec3 cloudPosition(vec3 origin, vec3 direction, float t) {
    vec3 p = origin + direction * t;
    return vec3(uCameraPos.x + p.x, length(p) - PLANET_RADIUS, uCameraPos.z + p.z);
}

// March genérico para cualquier capa de nubes.
CloudLayerResult marchCloudLayer(
    vec3 origin, vec3 direction, CloudLight light, float jitter,
    float baseHeight, float topHeight, float maxDistance, float extinction,
    float coverage, float coverageThreshold,
    int layerType // 0=main, 1=mid, 2=low, 3=storm
) {
    CloudLayerResult result;
    result.scattered = vec3(0.0);
    result.transmittance = 1.0;
    result.distance = 0.0;
    result.firstHit = 1e9;

    float tStart;
    float tEnd;
    if (!cloudLayerSegment(origin, direction, baseHeight, topHeight, tStart, tEnd)) {
        return result;
    }

    tEnd = min(tEnd, maxDistance);

    float minStep = (topHeight - baseHeight) / STEPS_THROUGH_LAYER;
    float mu = dot(direction, light.sunDirection);

    float t = tStart;
    float weight = 0.0;

    for (int i = 0; i < MAX_VIEW_STEPS && t < tEnd; i++) {
        float stepSize = max(minStep, t * STEP_GROWTH);
        float tSample = t + stepSize * jitter;

        vec3 position = cloudPosition(origin, direction, tSample);
        float density = 0.0;

        // Branch según tipo de capa.
        if (layerType == 0) {
            density = cloudDensity(position, tSample);
        } else if (layerType == 1) {
            density = midCloudDensity(position, tSample);
        } else if (layerType == 2) {
            density = lowCloudDensity(position, tSample);
        } else if (layerType == 3) {
            density = stormCloudDensity(position, tSample);
        }

        // Desvanecer la nube con la distancia antes del corte de marcha para
        // que no aparezca un borde recto sobre el horizonte.
        density *= 1.0 - smoothstep(
            MAX_CLOUD_DISTANCE * DISTANCE_FADE_START,
            MAX_CLOUD_DISTANCE * DISTANCE_FADE_END,
            tSample
        );

        if (density > 0.0) {
            vec3 radiance = layerType == 3
                ? stormCloudRadiance(position, tSample, mu, light)
                : cloudRadiance(position, tSample, mu, light);

            float stepTransmittance = exp(-density * extinction * stepSize);
            float contribution = result.transmittance * (1.0 - stepTransmittance);

            result.scattered += contribution * radiance;
            result.distance += contribution * tSample;
            result.firstHit = min(result.firstHit, tSample);
            weight += contribution;

            result.transmittance *= stepTransmittance;
            if (result.transmittance < 0.005) {
                result.transmittance = 0.0;
                break;
            }
        }

        t += stepSize;
    }

    result.distance = weight > 0.0 ? result.distance / weight : tStart;

    return result;
}

struct HighCloudResult {
    vec3 scattered;
    float transmittance;
    float distance;
    float firstHit;
};

const float FIELD_FREQUENCY = 3.0;
const vec2 FIBRE_FREQUENCY = vec2(3.0, 14.0);
const float RIPPLE_FREQUENCY = 12.0;
const float CIRRUS_OPTICAL_DEPTH = 0.30;
const float RIPPLE_OPTICAL_DEPTH = 0.22;

float patchMask(float noise, float amount) {
    float threshold = mix(0.78, 0.30, amount);
    return smoothstep(threshold, threshold + 0.14, noise) * step(0.001, amount);
}

HighCloudResult shadeHighClouds(vec3 origin, vec3 direction, CloudLight light) {
    HighCloudResult result;
    result.scattered = vec3(0.0);
    result.transmittance = 1.0;
    result.distance = 0.0;
    result.firstHit = 1e9;

    float cirrusAmount = uHighClouds.y;
    float rippleAmount = uHighClouds.z;
    if (cirrusAmount + rippleAmount <= 0.0 || raySphere(origin, direction, PLANET_RADIUS).x > 0.0) {
        return result;
    }

    float shellRadius = PLANET_RADIUS + uHighClouds.x;
    if (length(origin) >= shellRadius) {
        return result;
    }

    float t = raySphere(origin, direction, shellRadius).y;
    vec3 hit = origin + direction * t;
    vec2 uv = (uCameraPos.xz + hit.xz + uHighDrift) / uHighClouds.w;

    vec4 regions = texture(uPlanarNoise, uv);
    vec4 fields = texture(uPlanarNoise, uv * FIELD_FREQUENCY + vec2(0.31, 0.67));
    vec2 warped = uv + (fields.ra - 0.5) * 0.02;

    float fibres = texture(uPlanarNoise, warped * FIBRE_FREQUENCY).b;
    float cirrus = patchMask(regions.r, cirrusAmount) * smoothstep(0.42, 0.75, fibres);

    float cells = texture(uPlanarNoise, warped * RIPPLE_FREQUENCY).g;
    float rippleField = patchMask(mix(regions.a, fields.r, 0.6), rippleAmount) * smoothstep(0.32, 0.56, fields.b);
    float ripples = rippleField * smoothstep(0.45, 0.95, cells);

    float slant = 1.0 / max(dot(direction, normalize(hit)), 0.2);
    float opticalDepth = (cirrus * CIRRUS_OPTICAL_DEPTH + ripples * RIPPLE_OPTICAL_DEPTH) * slant;

    float mu = dot(direction, light.sunDirection);
    vec3 radiance = light.sun * sunScattering(0.0, mu) + 0.5 * light.skyAmbient;

    result.transmittance = exp(-opticalDepth);
    result.scattered = radiance * (1.0 - result.transmittance);
    result.distance = t;
    result.firstHit = result.transmittance < 0.999 ? t : 1e9;
    return result;
}

// God rays: ray marching desde el sol hacia la cámara a través de nubes.
vec3 computeGodRays(vec3 origin, vec3 direction, CloudLight light, float jitter) {
    // Solo si el sol está visible y hay nubes densas.
    if (light.sunDirection.y <= 0.0) return vec3(0.0);

    vec3 godRayColor = vec3(0.0);
    vec3 sunPos = origin + light.sunDirection * 10000.0; // Posición virtual del sol.
    vec3 rayDir = normalize(origin - sunPos);
    float tMax = length(origin - sunPos);

    float stepSize = tMax / GOD_RAY_SAMPLES;
    float transmittance = 1.0;

    for (int i = 0; i < int(GOD_RAY_SAMPLES); i++) {
        float t = float(i) * stepSize + stepSize * jitter * 0.5;
        vec3 p = sunPos + rayDir * t;

        // Densidad combinada de todas las capas.
        float density = cloudDensity(p, t) + midCloudDensity(p, t) * 0.5 + stormCloudDensity(p, t) * 2.0;

        if (density > 0.0) {
            float stepTransmittance = exp(-density * CLOUD_EXTINCTION * stepSize * 0.1);
            transmittance *= stepTransmittance;

            // Scattering hacia la cámara.
            float mu = dot(-rayDir, direction);
            if (mu > 0.5) { // Solo forward scattering.
                vec3 scatter = light.sun * cloudPhase(mu, 1.0) * density * stepSize * transmittance;
                godRayColor += scatter;
            }
        }

        if (transmittance < 0.01) break;
    }

    return godRayColor * GOD_RAY_INTENSITY * GOD_RAY_EXPOSURE;
}

void main() {
    vec3 origin = vec3(0.0, PLANET_RADIUS + max(uCameraPos.y, 1.0), 0.0);
    vec4 clip = vec4(vUv * 2.0 - 1.0, 1.0, 1.0);
    vec4 world = uInvViewProjection * clip;
    world.xyz /= world.w;
    vec3 direction = normalize(world.xyz - uCameraPos);

    float jitter = pixelNoise(gl_FragCoord.xy);
    CloudLight light = computeCloudLight();

    // Capa principal de cúmulos. Las capas bajas/tormenta quedan fuera
    // del camino visible: con el grosor del mundo del juego se veían como
    // sábanas planas y producían bandas horizontales rectas. La capa media
    // fina es opcional, ver ENABLE_THIN_MID_LOW.
    // El slab del march cubre la ondulación vertical de la capa para no
    // recortar las columnas cuyo desplazamiento las saca del rango nominal.
    CloudLayerResult mainClouds = marchCloudLayer(origin, direction, light, jitter,
        uCloudLayer.x - CLOUD_BASE_VARIATION, uCloudLayer.y + CLOUD_BASE_VARIATION,
        MAX_CLOUD_DISTANCE, uCloudLayer.z, uWeather.x, 0.0, 0);

    // Capa media fina opcional (ver ENABLE_THIN_MID_LOW). Cuando está
    // desactivada es una capa vacía: no cuesta nada y no cambia la imagen.
    CloudLayerResult thinLayers = emptyCloudLayer();
    if (ENABLE_THIN_MID_LOW) {
        thinLayers = marchCloudLayer(origin, direction, light, jitter,
            uMidClouds.x - uMidClouds.w * 0.5, uMidClouds.x + uMidClouds.w * 0.5,
            MAX_CLOUD_DISTANCE, uMidClouds.z * 0.55, uWeather.x, 0.0, 1);
    }

    HighCloudResult high = shadeHighClouds(origin, direction, light);

    vec3 scattered = mainClouds.scattered + mainClouds.transmittance * thinLayers.scattered;
    float transmittance = mainClouds.transmittance * thinLayers.transmittance;
    scattered += transmittance * high.scattered;
    transmittance *= high.transmittance;

    // Perspectiva aérea: cuanto más lejos está la nube, más se funde con la luz
    // del cielo que tiene delante. Es lo que impide que la capa de nubes se vea
    // como una línea recta sobre el horizonte.
    float hazeDistance = 0.0;
    if (mainClouds.transmittance < 0.999) {
        hazeDistance = mainClouds.distance;
    } else if (high.firstHit < 1e8) {
        hazeDistance = high.distance;
    }
    float haze = 1.0 - exp(-max(hazeDistance - DISTANCE_HAZE_START, 0.0) / DISTANCE_HAZE_RANGE);
    vec3 skyColor = texture(uSkyView, skyViewUv(direction)).rgb;
    // El color ya es luz premultiplicada: se mezcla hacia `cielo * (1 - T)`,
    // que es justo lo que debe aportar una nube totalmente difuminada. La
    // transmitancia NO se toca; si se llevara a 1 el cielo se sumaría dos veces
    // y el horizonte se vería blanco.
    scattered = mix(scattered, skyColor * (1.0 - transmittance), haze);

    if (transmittance >= 0.999) {
        discard;
    }

    // Profundidad del primer impacto de nube.
    float hitDistance = min(mainClouds.firstHit, high.firstHit);
    if (hitDistance < 1e8) {
        vec3 hit = origin + direction * hitDistance;
        vec3 worldHit = vec3(uCameraPos.x + hit.x, length(hit) - PLANET_RADIUS, uCameraPos.z + hit.z);
        vec4 projected = uViewProjection * vec4(worldHit, 1.0);
        float depth = projected.z / projected.w * 0.5 + 0.5;
        // Las nubes por detrás del plano lejano deben seguir viéndose: se
        // dibujan al fondo en vez de quedar descartadas por el depth test.
        gl_FragDepth = depth < 0.999 ? depth : 0.999;
    } else {
        gl_FragDepth = 0.999;
    }

    vec3 color = tonemap(scattered, uExposure);
    FragColor = vec4(color, 1.0 - transmittance);
}
"#;

/// Fragment shader del pase que rellena la tabla panorámica del cielo.
///
/// Evalúa la dispersión física para cada dirección de la textura. La tabla
/// guarda radiancia HDR; la exposición y el tone mapping se aplican al
/// muestrearla, tanto en el fondo del cielo como en la iluminación de nubes.
const SKY_VIEW_FRAGMENT_SHADER: &str = r#"
in vec2 vUv;
uniform vec3 uSunDirection;
uniform vec3 uSunIlluminance;
uniform float uCameraAltitude;
out vec4 FragColor;

void main() {
    vec3 origin = vec3(0.0, PLANET_RADIUS + max(uCameraAltitude, 1.0), 0.0);
    vec3 direction = skyViewDirection(vUv);
    FragColor = vec4(skyRadiance(origin, direction, uSunDirection, uSunIlluminance), 1.0);
}
"#;

/// Fragment shader del fondo de cielo en pantalla completa.
///
/// Reconstruye la dirección del rayo de cada píxel y muestrea la tabla de
/// cielo. Añade una luz nocturna constante para conservar el aspecto de luna
/// llena del juego original cuando el sol ya no ilumina la atmósfera.
const SKY_BACKGROUND_FRAGMENT_SHADER: &str = r#"
in vec2 vUv;
uniform mat4 uInvViewProjection;
uniform vec3 uCameraPos;
uniform sampler2D uSkyView;
uniform vec3 uNightAmbient;
uniform float uDaylight;
uniform float uExposure;
out vec4 FragColor;

void main() {
    vec4 clip = vec4(vUv * 2.0 - 1.0, 1.0, 1.0);
    vec4 world = uInvViewProjection * clip;
    world.xyz /= world.w;
    vec3 direction = normalize(world.xyz - uCameraPos);

    vec3 radiance = texture(uSkyView, skyViewUv(direction)).rgb;
    radiance += uNightAmbient * (1.0 - uDaylight);
    FragColor = vec4(tonemap(radiance, uExposure), 1.0);
}
"#;

/// Construye una fuente de fragment shader con las funciones comunes delante.
fn fragment_with_common(body: &str) -> String {
    format!("#version 330 core\n{ATMOSPHERE_GLSL}\n{body}")
}

/// Construye una fuente de shader de generación de ruido.
fn fragment_with_noise(body: &str) -> String {
    format!("#version 330 core\n{NOISE_GENERATION_GLSL}\n{body}")
}

/// Fuente del fragment shader del mapa de clima.
pub fn weather_fragment_source() -> &'static str {
    WEATHER_FRAGMENT_SHADER
}

/// Fuente del fragment shader de las nubes volumétricas.
pub fn cloud_fragment_source() -> String {
    fragment_with_common(CLOUD_FRAGMENT_SHADER)
}

/// Fuente del fragment shader que rellena la tabla del cielo.
pub fn sky_view_fragment_source() -> String {
    fragment_with_common(SKY_VIEW_FRAGMENT_SHADER)
}

/// Fuente del fragment shader del fondo de cielo visible.
pub fn sky_background_fragment_source() -> String {
    fragment_with_common(SKY_BACKGROUND_FRAGMENT_SHADER)
}

/// Fuente del fragment shader de forma.
pub fn shape_noise_fragment_source() -> String {
    fragment_with_noise(NOISE_SHAPE_FRAGMENT_SHADER)
}

/// Fuente del fragment shader de detalle.
pub fn detail_noise_fragment_source() -> String {
    fragment_with_noise(NOISE_DETAIL_FRAGMENT_SHADER)
}

/// Fuente del fragment shader de ruido planar.
pub fn planar_noise_fragment_source() -> String {
    fragment_with_noise(NOISE_PLANAR_FRAGMENT_SHADER)
}

/// Fragment shader para generar el mapa de sombras de nubes.
///
/// Proyecta la densidad de nubes a lo largo de la dirección de la luz solar
/// para crear un mapa de sombras 2D que se usa en el terreno.
const CLOUD_SHADOW_FRAGMENT_SHADER: &str = r#"
in vec2 vUv;
uniform vec3 uLightDir;
uniform vec4 uCloudLayer;
uniform sampler3D uShapeNoise;
uniform sampler3D uDetailNoise;
uniform sampler2D uWeatherMap;
uniform vec3 uShapeDrift;
uniform vec3 uDetailDrift;
uniform vec4 uWeather;
uniform vec4 uHighClouds;
uniform vec4 uMidClouds;
uniform vec4 uLowClouds;
uniform vec4 uStormClouds;
uniform vec4 uCloudNoise;
uniform vec2 uHighDrift;
uniform vec2 uMidDrift;
uniform vec2 uLowDrift;
uniform vec3 uStormDrift;
uniform float uFormationPhase;
out vec4 FragColor;

const float CLOUD_MIN_COVERAGE = 0.01;
const float SHEET_THICKNESS = 0.11;
const float SHAPE_FLOOR = 0.64;
const float SHAPE_CEILING = 0.99;
const float EDGE_WIDTH = 0.65;
const float BODY_DENSITY = 2.2;
const float CORE_START = 0.02;
const float CORE_FULL = 0.90;
const float CORE_DENSITY = 18.0;
const float FRINGE_REACH = 0.50;
const float FRINGE_DENSITY = 1.0;
const float FRINGE_SOFTNESS = 0.65;
const float VEIL_REACH = 0.25;
const float VEIL_DENSITY = 0.08;
const float OVERCAST_START = 0.80;
const float OVERCAST_RATE = 2.0;
const float BAND_EDGE = 0.2;
const vec3 DETAIL_WEIGHTS = vec3(0.5, 0.3, 0.2);
const float DETAIL_CONTRAST = 1.25;
const float FINE_DETAIL_SCALE = 4.0;
const float FINE_DETAIL_WEIGHT = 0.0; // LOW-END: detalle fino desactivado.
const float WISP_FADE_START = 400.0;
const float WISP_FADE_END = 1000.0;
const float FINE_DETAIL_FADE_START = 300.0;
const float FINE_DETAIL_FADE_END = 900.0;
const float DETAIL_FADE_START = 1200.0;
const float DETAIL_FADE_END = 4000.0;
const float SHAPE_BEND = 300.0;
// Amplitud (m) de la ondulación vertical de la capa de nubes. Sin ella todas
// las bases quedan a la misma cota y el horizonte dibuja una línea recta.
const float CLOUD_BASE_VARIATION = 90.0;
const float MAX_CLOUD_DISTANCE = 900.0;
const int MAX_VIEW_STEPS = 40; // LOW-END: era 80.
const float STEPS_THROUGH_LAYER = 16.0; // LOW-END: era 32.
const float STEP_GROWTH = 0.03; // LOW-END: era 0.02.
const float STORM_CORE_DENSITY = 40.0;
const float STORM_ANVIL_SPREAD = 0.4;
const float STORM_UPDRAFT_STRENGTH = 0.3;

float cloudHeightFraction(float altitude, float baseHeight, float topHeight) {
    return (altitude - baseHeight) / (topHeight - baseHeight);
}

float cloudTopFraction(float type) {
    return mix(SHEET_THICKNESS, 1.0, type * type);
}

float cloudHeightProfile(float heightFraction, float type) {
    float top = cloudTopFraction(type);
    float baseRise = mix(0.45, 0.10, type) * top;
    return smoothstep(0.0, baseRise, heightFraction) * (1.0 - smoothstep(top * 0.45, top, heightFraction));
}

float stormHeightProfile(float heightFraction) {
    float base = smoothstep(0.0, 0.15, heightFraction);
    float tower = smoothstep(0.15, 0.7, heightFraction) * (1.0 - smoothstep(0.7, 0.85, heightFraction));
    float anvil = smoothstep(0.85, 0.95, heightFraction) * (1.0 - smoothstep(0.95, 1.0, heightFraction));
    return base + tower * 1.5 + anvil * 0.5;
}

float midHeightProfile(float heightFraction) {
    return smoothstep(0.0, 0.2, heightFraction) * (1.0 - smoothstep(0.45, 1.0, heightFraction));
}

float lowHeightProfile(float heightFraction) {
    return smoothstep(0.0, 0.15, heightFraction) * (1.0 - smoothstep(0.4, 1.0, heightFraction));
}

struct CloudColumn {
    float coverage;
    float type;
    vec2 bend;
    // Desplazamiento vertical de la capa en esta columna. Sin él la base de
    // todas las nubes queda a la misma altitud y el horizonte se ve como una
    // línea recta perfecta.
    float baseOffset;
};

CloudColumn sampleCloudColumn(vec2 worldXZ) {
    vec4 weather = texture(uWeatherMap, worldXZ / uWeather.z);
    return CloudColumn(
        weather.r,
        weather.g,
        (weather.ba - 0.5) * SHAPE_BEND,
        (weather.a - 0.5) * 2.0 * CLOUD_BASE_VARIATION);
}

float cloudShape(vec3 position, CloudColumn column, float heightFraction, out vec3 billows, out float profile) {
    vec3 lookup = position + uShapeDrift;
    // Domain warp suave: deforma la búsqueda de forma con ruido de baja
    // frecuencia para romper la repetición del tile, y estira la nube en
    // horizontal (más ancha que alta, como un cúmulo real).
    vec2 warp = vec2(
        perlinFbm(lookup * 0.0012 + vec3(11.0, 0.0, 7.0), 1.0, 1), /* LOW-END: era 2 octavas */
        perlinFbm(lookup * 0.0012 + vec3(3.0, 0.0, 19.0), 1.0, 1)); /* LOW-END: era 2 octavas */
    lookup.xz += warp * 180.0;
    lookup.xz *= 0.85;
    lookup.y *= 1.25;
    lookup.xz += column.bend;
    vec4 shape = texture(uShapeNoise, lookup / uCloudNoise.x);
    billows = shape.gba;
    float lumps = dot(billows, vec3(0.625, 0.25, 0.125));
    float cloudiness = remap(shape.r, lumps - 1.0, 1.0, 0.0, 1.0);
    cloudiness = saturate(remap(cloudiness, SHAPE_FLOOR, SHAPE_CEILING, 0.0, 1.0));
    profile = cloudHeightProfile(heightFraction, column.type);
    return cloudiness * profile;
}

float stormShape(vec3 position, CloudColumn column, float heightFraction, out vec3 billows, out float profile) {
    vec3 lookup = position + uStormDrift * 0.5;
    lookup.xz += column.bend * 1.5;
    vec4 shape = texture(uShapeNoise, lookup / uCloudNoise.x);
    billows = shape.gba;
    float lumps = dot(billows, vec3(0.625, 0.25, 0.125));
    float cloudiness = remap(shape.r, lumps - 1.0, 1.0, 0.0, 1.0);
    cloudiness = saturate(remap(cloudiness, SHAPE_FLOOR * 0.8, SHAPE_CEILING, 0.0, 1.0));
    float updraft = perlinFbm(position * 0.002 + uFormationPhase * 0.1, 1.0, 3);
    cloudiness += updraft * STORM_UPDRAFT_STRENGTH * (1.0 - heightFraction);
    profile = stormHeightProfile(heightFraction);
    return cloudiness * profile;
}

float midShape(vec3 position, CloudColumn column, float heightFraction, out vec3 billows, out float profile) {
    vec3 lookup = position + vec3(uMidDrift, 0.0) * 0.3;
    lookup.xz += column.bend * 0.5;
    vec4 shape = texture(uShapeNoise, lookup / uCloudNoise.x);
    billows = shape.gba;
    float lumps = dot(billows, vec3(0.625, 0.25, 0.125));
    float cloudiness = remap(shape.r, lumps - 1.0, 1.0, 0.0, 1.0);
    cloudiness = saturate(remap(cloudiness, SHAPE_FLOOR, SHAPE_CEILING, 0.0, 1.0));
    profile = midHeightProfile(heightFraction);
    return cloudiness * profile;
}

float lowShape(vec3 position, CloudColumn column, float heightFraction, out vec3 billows, out float profile) {
    vec3 lookup = position + vec3(uLowDrift, 0.0) * 0.2;
    lookup.xz += column.bend * 0.3;
    vec4 shape = texture(uShapeNoise, lookup / uCloudNoise.x);
    billows = shape.gba;
    float lumps = dot(billows, vec3(0.625, 0.25, 0.125));
    float cloudiness = remap(shape.r, lumps - 1.0, 1.0, 0.0, 1.0);
    cloudiness = saturate(remap(cloudiness, SHAPE_FLOOR * 1.1, SHAPE_CEILING, 0.0, 1.0));
    profile = lowHeightProfile(heightFraction);
    return cloudiness * profile;
}

struct CloudDetail {
    float folding;
    float wisps;
};

CloudDetail cloudDetail(vec3 position, float heightFraction, vec3 billows, float viewDistance) {
    vec3 swirl = (billows - 0.5) * uCloudNoise.z * (1.0 - heightFraction);
    vec3 lookup = (position + uDetailDrift + swirl) / uCloudNoise.y;
    vec4 noise = texture(uDetailNoise, lookup);
    float detail = dot(noise.rgb, DETAIL_WEIGHTS);
    // LOW-END: segunda muestra de detalle fino eliminada (FINE_DETAIL_WEIGHT = 0).
    // Se pierde el grano fino de cerca; la forma y el detalle base se conservan.
    detail = saturate((detail - 0.5) * DETAIL_CONTRAST + 0.5);
    float foldingVisible = 1.0 - smoothstep(DETAIL_FADE_START, DETAIL_FADE_END, viewDistance);
    float wispsVisible = 0.0; // LOW-END: wisps desactivados; bordes algo menos plumosos.
    return CloudDetail((detail - 0.5) * foldingVisible, noise.a * wispsVisible);
}

CloudDetail stormDetail(vec3 position, float heightFraction, vec3 billows, float viewDistance) {
    vec3 swirl = (billows - 0.5) * uCloudNoise.z * (1.0 - heightFraction) * 1.5;
    vec3 lookup = (position + uDetailDrift * 1.2 + swirl) / uCloudNoise.y;
    vec4 noise = texture(uDetailNoise, lookup);
    float detail = dot(noise.rgb, DETAIL_WEIGHTS);
    detail = saturate((detail - 0.4) * DETAIL_CONTRAST * 0.7 + 0.5);
    float foldingVisible = 1.0 - smoothstep(DETAIL_FADE_START * 0.5, DETAIL_FADE_END * 0.5, viewDistance);
    return CloudDetail((detail - 0.5) * foldingVisible, 0.0);
}

float cloudThreshold(float coverage) {
    return 1.0 - coverage - max(coverage - OVERCAST_START, 0.0) * OVERCAST_RATE;
}

float cloudDensityFromExcess(float excess, float wisps) {
    float veil = VEIL_DENSITY * smoothstep(-VEIL_REACH, 0.0, excess);
    float level = saturate(-excess / FRINGE_REACH);
    float fringe = FRINGE_DENSITY * smoothstep(level, level + FRINGE_SOFTNESS, wisps);
    float body = smoothstep(0.0, EDGE_WIDTH, excess)
               * mix(BODY_DENSITY, CORE_DENSITY, smoothstep(CORE_START, CORE_FULL, excess));
    return veil + max(fringe, body);
}

float stormDensityFromExcess(float excess, float wisps) {
    float veil = VEIL_DENSITY * 0.5 * smoothstep(-VEIL_REACH * 2.0, 0.0, excess);
    float level = saturate(-excess / (FRINGE_REACH * 1.5));
    float fringe = FRINGE_DENSITY * 2.0 * smoothstep(level, level + FRINGE_SOFTNESS, wisps);
    float body = smoothstep(0.0, EDGE_WIDTH * 1.5, excess)
               * mix(BODY_DENSITY * 2.0, STORM_CORE_DENSITY, smoothstep(CORE_START, CORE_FULL, excess));
    float anvil = smoothstep(0.85, 1.0, excess) * STORM_CORE_DENSITY * 0.3 * STORM_ANVIL_SPREAD;
    return veil + max(fringe, body) + anvil;
}

float cloudDensity(vec3 position) {
    CloudColumn column = sampleCloudColumn(position.xz);
    float heightFraction = cloudHeightFraction(
        position.y,
        uCloudLayer.x + column.baseOffset,
        uCloudLayer.y + column.baseOffset);
    if (heightFraction <= 0.0 || heightFraction >= 1.0) return 0.0;
    if (column.coverage < CLOUD_MIN_COVERAGE) return 0.0;
    vec3 billows;
    float profile;
    float cloudiness = cloudShape(position, column, heightFraction, billows, profile);
    float threshold = cloudThreshold(column.coverage);
    float strength = uCloudLayer.w * profile;
    if (profile <= 0.0 || cloudiness + 0.5 * strength - threshold <= -max(FRINGE_REACH, VEIL_REACH)) return 0.0;
    CloudDetail detail = cloudDetail(position, heightFraction, billows, 0.0);
    float density = cloudDensityFromExcess(cloudiness - detail.folding * strength - threshold, detail.wisps);
    return density * smoothstep(0.0, BAND_EDGE, profile);
}

float midCloudDensity(vec3 position) {
    float baseHeight = uMidClouds.x - uMidClouds.w * 0.5;
    float topHeight = uMidClouds.x + uMidClouds.w * 0.5;
    float heightFraction = cloudHeightFraction(position.y, baseHeight, topHeight);
    if (heightFraction <= 0.0 || heightFraction >= 1.0) return 0.0;
    CloudColumn column = sampleCloudColumn(position.xz);
    float coverage = uMidClouds.y * column.coverage;
    if (coverage < CLOUD_MIN_COVERAGE) return 0.0;
    vec3 billows;
    float profile;
    float cloudiness = midShape(position, column, heightFraction, billows, profile);
    float threshold = 1.0 - coverage;
    if (profile <= 0.0 || cloudiness - threshold <= -FRINGE_REACH) return 0.0;
    CloudDetail detail = cloudDetail(position, heightFraction, billows, 0.0);
    float density = cloudDensityFromExcess(cloudiness - detail.folding * 0.5 - threshold, detail.wisps);
    return density * smoothstep(0.0, BAND_EDGE, profile) * uMidClouds.z * 0.55;
}

float lowCloudDensity(vec3 position) {
    float baseHeight = uLowClouds.x - uLowClouds.w * 0.5;
    float topHeight = uLowClouds.x + uLowClouds.w * 0.5;
    float heightFraction = cloudHeightFraction(position.y, baseHeight, topHeight);
    if (heightFraction <= 0.0 || heightFraction >= 1.0) return 0.0;
    CloudColumn column = sampleCloudColumn(position.xz);
    float coverage = uLowClouds.y * column.coverage;
    if (coverage < CLOUD_MIN_COVERAGE) return 0.0;
    vec3 billows;
    float profile;
    float cloudiness = lowShape(position, column, heightFraction, billows, profile);
    float threshold = 1.0 - coverage;
    if (profile <= 0.0 || cloudiness - threshold <= -FRINGE_REACH) return 0.0;
    CloudDetail detail = cloudDetail(position, heightFraction, billows, 0.0);
    float density = cloudDensityFromExcess(cloudiness - detail.folding * 0.3 - threshold, detail.wisps);
    return density * smoothstep(0.0, BAND_EDGE, profile) * uLowClouds.z * 0.45;
}

float stormCloudDensity(vec3 position) {
    float baseHeight = uStormClouds.x - uStormClouds.w * 0.5;
    float topHeight = uStormClouds.x + uStormClouds.w * 0.5;
    float heightFraction = cloudHeightFraction(position.y, baseHeight, topHeight);
    if (heightFraction <= 0.0 || heightFraction >= 1.0) return 0.0;
    CloudColumn column = sampleCloudColumn(position.xz);
    float coverage = uStormClouds.y * column.coverage;
    if (coverage < CLOUD_MIN_COVERAGE) return 0.0;
    vec3 billows;
    float profile;
    float cloudiness = stormShape(position, column, heightFraction, billows, profile);
    float threshold = 1.0 - coverage * 1.2;
    if (profile <= 0.0 || cloudiness - threshold <= -FRINGE_REACH * 2.0) return 0.0;
    CloudDetail detail = stormDetail(position, heightFraction, billows, 0.0);
    float density = stormDensityFromExcess(cloudiness - detail.folding * 0.8 - threshold, detail.wisps);
    return density * smoothstep(0.0, BAND_EDGE, profile) * uStormClouds.z;
}

void main() {
    // Mundo XZ position from UV.
    vec2 uv = vUv;
    vec3 worldXZ = vec3(uv.x * 20000.0 - 10000.0, 0.0, uv.y * 20000.0 - 10000.0);

    // Ray march from top of atmosphere down along light direction.
    float t = 0.0;
    float maxT = 10000.0;
    float stepSize = 50.0;
    float totalDensity = 0.0;
    vec3 pos = vec3(worldXZ.x, uCloudLayer.y + 1000.0, worldXZ.z);

    while (t < maxT) {
        pos += uLightDir * stepSize;
        t += stepSize;

        // Solo la capa principal: las capas media/baja/tormenta no se
        // dibujan en el camino visible, así que tampoco deben proyectar
        // sombra.
        float density = cloudDensity(pos);

        if (density > 0.0) {
            totalDensity += density * stepSize;
        }

        if (pos.y < 0.0) break;
    }

    // Shadow factor: 1.0 = no shadow, 0.0 = full shadow.
    float shadow = exp(-totalDensity * 0.5);
    FragColor = vec4(shadow, 0.0, 0.0, 1.0);
}
"#;

/// Fuente del fragment shader para el mapa de sombras de nubes.
pub fn cloud_shadow_fragment_source() -> String {
    fragment_with_noise(CLOUD_SHADOW_FRAGMENT_SHADER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_state_updates_coverage() {
        let mut state = CloudState::new();
        state.update(1.0, 1.0);
        assert!(state.coverage() > 0.5);
    }

    #[test]
    fn screen_quad_has_correct_vertices() {
        let vertices = cloud_screen_quad_vertices();
        assert_eq!(vertices.len(), 6 * 6); // 6 vértices, 6 floats cada uno
    }

    #[test]
    fn shader_sources_start_with_version() {
        assert!(cloud_fragment_source().starts_with("#version 330 core"));
        assert!(shape_noise_fragment_source().starts_with("#version 330 core"));
        assert!(detail_noise_fragment_source().starts_with("#version 330 core"));
        assert!(planar_noise_fragment_source().starts_with("#version 330 core"));
        assert!(sky_view_fragment_source().starts_with("#version 330 core"));
        assert!(sky_background_fragment_source().starts_with("#version 330 core"));
        assert!(weather_fragment_source().starts_with("#version 330 core"));
    }
}
