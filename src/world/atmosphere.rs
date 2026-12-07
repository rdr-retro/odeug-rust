//! Colores del cielo, niebla, nubes y luz ambiente del mundo.
//!
//! Port fiel de `AtmosphereManager` y de las partes puras de `LightingManager`.
//! Todas las operaciones conservan el orden y la precisión de Java: la mezcla
//! de colores se hace en `f32`, pero `Math.pow`/`Math.sqrt` se evalúan en `f64`
//! igual que en Java y el resultado se convierte a `f32` al final.
//!
//! [`WorldAtmosphere`] es la vista compacta que consume el renderer. La API
//! [`AtmosphereManager`] reproduce uno a uno los métodos de Java para poder
//! compararse contra fixtures con igualdad bit a bit.

use crate::lighting::{MAX_GLOBAL_SKY_LIGHT, get_global_sky_light_value};
use crate::time::TimeSystem;

/// Número de buckets que usa Java para cachear la textura de luz normal.
pub const NORMAL_LIGHT_TEXTURE_BUCKETS: i32 = 96;

const DAY_ZENITH: [f32; 3] = rgb(0x74B6EA);
const DAY_MID: [f32; 3] = rgb(0x9FC0DD);
const DAY_HORIZON: [f32; 3] = rgb(0xC7D9EA);
const SUNRISE_ZENITH: [f32; 3] = rgb(0x9BB8D3);
const SUNRISE_MAUVE: [f32; 3] = rgb(0xB39AB5);
const SUNRISE_HORIZON: [f32; 3] = rgb(0xD8B1A0);
const SUNSET_ZENITH: [f32; 3] = rgb(0x8AB8D8);
const SUNSET_MAUVE: [f32; 3] = rgb(0xA58FA7);
const SUNSET_HORIZON: [f32; 3] = rgb(0xE0A870);
const NIGHT_ZENITH: [f32; 3] = rgb(0x081226);
const NIGHT_HORIZON: [f32; 3] = rgb(0x17172A);
const CLOUD_DAY: [f32; 3] = rgb(0xF0F4F8);
const CLOUD_SUNRISE: [f32; 3] = rgb(0xD6DCE6);
const CLOUD_SUNSET: [f32; 3] = rgb(0xC8D8E4);
const CLOUD_NIGHT: [f32; 3] = rgb(0x565F73);
const CLOUD_RAIN: [f32; 3] = rgb(0x808793);

/// Estado atmosférico que consume el renderer de chunks.
#[derive(Clone, Copy, Debug)]
pub struct WorldAtmosphere {
    /// Color zenital que usa el fondo del mundo.
    pub sky_color: [f32; 3],
    /// Color del cielo a media altura (banda entre cenit y horizonte).
    pub sky_mid_color: [f32; 3],
    /// Color del cielo junto al horizonte.
    pub sky_horizon_color: [f32; 3],
    /// Color de la niebla calculado entre el cielo medio y el horizonte.
    pub fog_color: [f32; 3],
    /// Color que deben usar las nubes.
    pub cloud_color: [f32; 3],
    /// Multiplicador de luz para un vértice con luz celeste máxima.
    pub sky_light_color: [f32; 3],
    /// Intensidad global de la luz del cielo en `[0, 1]`.
    pub sky_light_strength: f32,
    /// Curva legacy de luz global del cielo, de 4 a 15.
    pub legacy_global_sky_light: f32,
    /// Color de la luz emitida por bloques.
    pub block_light_color: [f32; 3],
    /// Suelo mínimo de iluminación ambiental.
    pub ambient_floor: f32,
    /// Fuerza de lluvia actual (Java todavía devuelve 0).
    pub rain_strength: f32,
}

impl WorldAtmosphere {
    /// Calcula todos los colores usando un [`TimeSystem`], incluyendo eclipses.
    pub fn from_time_system(time_system: &TimeSystem) -> Self {
        Self::from_time_system_with(&AtmosphereManager::new(), time_system)
    }

    /// Variante que reutiliza una instancia de [`AtmosphereManager`].
    ///
    /// El manager es sin estado, pero Java conserva una sola instancia durante
    /// toda la sesión. Esta ruta permite que el bucle principal haga lo mismo y
    /// que el fondo del cielo y los chunks consulten exactamente el mismo
    /// objeto, sin recrearlo por frame.
    pub fn from_time_system_with(manager: &AtmosphereManager, time_system: &TimeSystem) -> Self {
        Self {
            sky_color: manager.get_current_sky_color(time_system),
            sky_mid_color: manager.get_current_sky_mid_color(time_system),
            sky_horizon_color: manager.get_current_sky_horizon_color(time_system),
            fog_color: manager.get_current_fog_color(time_system),
            cloud_color: manager.get_current_cloud_color(time_system),
            sky_light_color: manager.get_current_sky_light_color(time_system),
            sky_light_strength: manager.get_current_sky_light_strength(time_system),
            legacy_global_sky_light: manager.get_legacy_global_sky_light_value(time_system),
            block_light_color: manager.get_current_block_light_color(),
            ambient_floor: manager.get_current_ambient_floor(),
            rain_strength: manager.get_current_rain_strength(),
        }
    }

    /// Variante de compatibilidad que sólo recibe ticks.
    ///
    /// Usa la configuración por defecto de Java pero desactiva los eclipses,
    /// porque sin un [`TimeSystem`] no hay semilla ni controlador de eclipses.
    /// Para el comportamiento completo usa [`WorldAtmosphere::from_time_system`].
    pub fn from_ticks(total_ticks: u64) -> Self {
        let mut config = crate::time::TimeConfig::defaults();
        config.eclipse_enabled = false;
        let mut time_system = TimeSystem::with_config(0, Some(config));
        time_system.set_time(total_ticks as i64);
        Self::from_time_system(&time_system)
    }
}

/// Port de `AtmosphereManager` y de los cálculos puros de `LightingManager`.
///
/// Java mantiene una instancia sin estado; en Rust el tipo también es vacío,
/// pero conserva la misma API para facilitar la comparación y el uso futuro.
#[derive(Clone, Copy, Debug, Default)]
pub struct AtmosphereManager;

impl AtmosphereManager {
    pub fn new() -> Self {
        Self
    }

    /// `AtmosphereManager.getCurrentSkyColor`.
    pub fn get_current_sky_color(&self, time_system: &TimeSystem) -> [f32; 3] {
        self.get_current_sky_zenith_color(time_system)
    }

    /// `AtmosphereManager.getCurrentSkyZenithColor`.
    pub fn get_current_sky_zenith_color(&self, time_system: &TimeSystem) -> [f32; 3] {
        let daylight = clamp01(time_system.daylight_strength());
        let sunrise = sunrise_strength(time_system);
        let sunset = sunset_strength(time_system);
        let eclipse = clamp01(time_system.eclipse_strength());
        let dawn = shaped_twilight(sunrise);
        let dusk = shaped_twilight(sunset);

        let mut sky = mix_color(NIGHT_ZENITH, DAY_ZENITH, daylight);
        sky = mix_color(sky, SUNRISE_ZENITH, dawn * (0.72 + daylight * 0.12));
        sky = mix_color(sky, SUNSET_ZENITH, dusk * (0.84 + daylight * 0.10));

        let eclipse_shade = 1.0 - eclipse * 0.58;
        apply_shade(sky, eclipse_shade, 1.0 - eclipse * 0.45)
    }

    /// `AtmosphereManager.getCurrentSkyMidColor`.
    pub fn get_current_sky_mid_color(&self, time_system: &TimeSystem) -> [f32; 3] {
        let daylight = clamp01(time_system.daylight_strength());
        let sunrise = sunrise_strength(time_system);
        let sunset = sunset_strength(time_system);
        let eclipse = clamp01(time_system.eclipse_strength());
        let dawn = shaped_twilight(sunrise);
        let dusk = shaped_twilight(sunset);

        let mut sky = mix_color(NIGHT_HORIZON, DAY_MID, daylight);
        sky = mix_color(sky, SUNRISE_MAUVE, dawn * 0.62);
        sky = mix_color(sky, SUNSET_MAUVE, dusk * 0.90);

        let eclipse_shade = 1.0 - eclipse * 0.48;
        apply_shade(sky, eclipse_shade, 1.0 - eclipse * 0.30)
    }

    /// `AtmosphereManager.getCurrentSkyHorizonColor`.
    pub fn get_current_sky_horizon_color(&self, time_system: &TimeSystem) -> [f32; 3] {
        let daylight = clamp01(time_system.daylight_strength());
        let sunrise = sunrise_strength(time_system);
        let sunset = sunset_strength(time_system);
        let eclipse = clamp01(time_system.eclipse_strength());
        let dawn = shaped_twilight(sunrise);
        let dusk = shaped_twilight(sunset);

        let mut horizon = mix_color(NIGHT_HORIZON, DAY_HORIZON, daylight);
        horizon = mix_color(horizon, SUNRISE_HORIZON, dawn * 0.72);
        horizon = mix_color(horizon, SUNSET_HORIZON, dusk * 0.98);

        let eclipse_shade = 1.0 - eclipse * 0.34;
        apply_shade(horizon, eclipse_shade, 1.0 - eclipse * 0.22)
    }

    /// `AtmosphereManager.getCurrentFogColor`.
    pub fn get_current_fog_color(&self, time_system: &TimeSystem) -> [f32; 3] {
        let mid = self.get_current_sky_mid_color(time_system);
        let horizon = self.get_current_sky_horizon_color(time_system);
        mix_color(mid, horizon, 0.55)
    }

    /// `AtmosphereManager.getCurrentRainStrength`.
    pub fn get_current_rain_strength(&self) -> f32 {
        0.0
    }

    /// `AtmosphereManager.getCurrentCloudColor`.
    pub fn get_current_cloud_color(&self, time_system: &TimeSystem) -> [f32; 3] {
        let daylight = clamp01(time_system.daylight_strength());
        let sunrise = sunrise_strength(time_system);
        let sunset = sunset_strength(time_system);
        let eclipse = clamp01(time_system.eclipse_strength());
        let rain = clamp01(self.get_current_rain_strength());
        let dawn = shaped_twilight(sunrise);
        let dusk = shaped_twilight(sunset);

        let mut cloud = mix_color(CLOUD_NIGHT, CLOUD_DAY, daylight);
        cloud = mix_color(cloud, CLOUD_SUNRISE, dawn * 0.86);
        cloud = mix_color(cloud, CLOUD_SUNSET, dusk * 0.92);
        cloud = mix_color(cloud, CLOUD_RAIN, rain);

        let eclipse_shade = 1.0 - eclipse * 0.28;
        apply_shade(cloud, eclipse_shade, 1.0 - eclipse * 0.18)
    }

    /// `AtmosphereManager.sampleVanillaSkyColor`.
    ///
    /// Las direcciones se normalizan como `Vector3f.normalize()` de JOML.
    pub fn sample_vanilla_sky_color(
        &self,
        time_system: &TimeSystem,
        view_dir: [f32; 3],
        sun_dir: [f32; 3],
    ) -> [f32; 3] {
        let safe_view_dir = normalize(view_dir);
        let safe_sun_dir = normalize(sun_dir);

        let sun_height = java_clamp(safe_sun_dir[1], -1.0, 1.0);
        let sunrise_strength = sunrise_strength(time_system);
        let sunset_strength_phase = sunset_strength(time_system);
        let vertical = java_clamp(safe_view_dir[1] * 0.5 + 0.5, 0.0, 1.0);
        let horizon = java_pow(java_clamp(1.0 - safe_view_dir[1].abs(), 0.0, 1.0), 1.5);
        let sun_facing = java_pow(java_max(dot(safe_view_dir, safe_sun_dir), 0.0), 3.0);
        let sunrise_sunset = 1.0 - smoothstep(0.0, 0.35, sun_height.abs());

        let sky_day = mix_color(rgb(0xBFD9FF), rgb(0x73B3FF), vertical);
        let mut sunset_band = mix_color(rgb(0xFF8C2E), rgb(0xD82E14), sun_facing);
        sunset_band = mix_color(
            sunset_band,
            rgb(0x5A2E59),
            java_clamp((1.0 - sun_facing) * 0.35, 0.0, 1.0),
        );

        let phase_bias = 0.92 + sunset_strength_phase * 0.48 - sunrise_strength * 0.10;
        let warm_strength = java_clamp(
            sunrise_sunset * horizon * (0.35 + sun_facing * 0.65) * phase_bias * 1.35,
            0.0,
            1.0,
        );
        let mut sky_color = mix_color(sky_day, sunset_band, warm_strength);

        let night_factor = 1.0 - smoothstep(-0.35, -0.05, sun_height);
        let sky_night = mix_color(rgb(0x0D0F1F), rgb(0x050814), vertical);
        sky_color = mix_color(sky_color, sky_night, night_factor);

        let eclipse = clamp01(time_system.eclipse_strength());
        let eclipse_shade = 1.0 - eclipse * 0.42;
        apply_shade(sky_color, eclipse_shade, 1.0 - eclipse * 0.28)
    }

    /// `LightingManager.getCurrentSkyLightColor`.
    pub fn get_current_sky_light_color(&self, time_system: &TimeSystem) -> [f32; 3] {
        let daylight = clamp01(time_system.daylight_strength());
        let twilight = clamp01(time_system.twilight_strength());
        let eclipse = clamp01(time_system.eclipse_strength());

        let mut r = lerp(0.78, 1.00, daylight);
        let mut g = lerp(0.82, 0.99, daylight);
        let mut b = lerp(0.92, 0.97, daylight);

        r = lerp(r, 1.00, twilight * 0.12);
        g = lerp(g, 0.92, twilight * 0.08);
        b = lerp(b, 0.84, twilight * 0.10);

        let eclipse_shade = 1.0 - eclipse * 0.22;
        [
            java_clamp(r * eclipse_shade, 0.0, 1.0),
            java_clamp(g * eclipse_shade, 0.0, 1.0),
            java_clamp(b * (1.0 - eclipse * 0.08), 0.0, 1.0),
        ]
    }

    /// `LightingManager.getCurrentSkyLightStrength`.
    pub fn get_current_sky_light_strength(&self, time_system: &TimeSystem) -> f32 {
        let daylight = clamp01(time_system.daylight_strength());
        let sun_factor = 0.2 + daylight * 0.8;
        let eclipse = clamp01(time_system.eclipse_strength());
        java_clamp(sun_factor * (1.0 - eclipse * 0.35), 0.0, 1.0)
    }

    /// `LightingManager.getLegacyGlobalSkyLightValue`.
    pub fn get_legacy_global_sky_light_value(&self, time_system: &TimeSystem) -> f32 {
        get_global_sky_light_value(
            clamp01(time_system.daylight_strength()),
            clamp01(time_system.eclipse_strength()),
        )
    }

    /// `LightingManager.getSafeGlobalSkyLightUniform`.
    pub fn get_safe_global_sky_light_uniform(&self, time_system: &TimeSystem) -> f32 {
        let value = self.get_legacy_global_sky_light_value(time_system);
        if !value.is_finite() {
            return MAX_GLOBAL_SKY_LIGHT;
        }
        java_clamp(value, 0.0, MAX_GLOBAL_SKY_LIGHT)
    }

    /// `LightingManager.getCurrentAmbientFloor`.
    pub fn get_current_ambient_floor(&self) -> f32 {
        0.08
    }

    /// `LightingManager.getCurrentBlockLightColor`.
    pub fn get_current_block_light_color(&self) -> [f32; 3] {
        [1.00, 0.84, 0.66]
    }

    /// `LightingManager.createNormalLightBrightnessRamp`.
    pub fn create_normal_light_brightness_ramp() -> [f32; 16] {
        let mut ramp = [0.0; 16];
        for (index, value) in ramp.iter_mut().enumerate() {
            let v = 1.0 - index as f32 / 15.0;
            *value = (1.0 - v) / (v * 3.0 + 1.0);
        }
        ramp
    }

    /// Replica la generación de la textura 16×16 de luz normal de Java.
    ///
    /// Devuelve los píxeles RGBA en el mismo orden que `LightingManager`: primero
    /// recorre la luz del cielo y después la luz de bloque. La subida a OpenGL
    /// y el cache por bucket quedan fuera de esta función pura.
    pub fn normal_light_texture_pixels(&self, time_system: &TimeSystem) -> [u8; 16 * 16 * 4] {
        let sky_darken = self.get_current_sky_light_strength(time_system);
        let eclipse = clamp01(time_system.eclipse_strength());
        let sky_darken = java_clamp(sky_darken * (1.0 - eclipse * 0.35), 0.0, 1.0);
        let ramp = Self::create_normal_light_brightness_ramp();
        let brightness_scale = 0.0 * 0.1 + 1.5;
        let mut pixels = [0_u8; 16 * 16 * 4];
        let mut offset = 0;

        for sky_index in 0..16 {
            for block_index in 0..16 {
                let darken = sky_darken * 0.95 + 0.05;
                let sky = ramp[sky_index] * darken;

                let rs = sky * (sky_darken * 0.65 + 0.35);
                let gs = sky * (sky_darken * 0.65 + 0.35);
                let bs = sky;

                let block = ramp[block_index] * brightness_scale;
                let rb = block;
                let gb = block * ((block * 0.6 + 0.4) * 0.6 + 0.4);
                let bb = block * ((block * block) * 0.6 + 0.4);

                let mut r = rs + rb;
                let mut g = gs + gb;
                let mut b = bs + bb;

                r = r * 0.96 + 0.03;
                g = g * 0.96 + 0.03;
                b = b * 0.96 + 0.03;

                r = r * 0.96 + 0.03;
                g = g * 0.96 + 0.03;
                b = b * 0.96 + 0.03;

                r = java_clamp(r, 0.0, 1.0);
                g = java_clamp(g, 0.0, 1.0);
                b = java_clamp(b, 0.0, 1.0);

                pixels[offset] = (r * 255.0) as u8;
                pixels[offset + 1] = (g * 255.0) as u8;
                pixels[offset + 2] = (b * 255.0) as u8;
                pixels[offset + 3] = 255;
                offset += 4;
            }
        }

        pixels
    }
}

fn sunrise_strength(time_system: &TimeSystem) -> f32 {
    let day_time = time_system.day_time();
    let sunrise_duration = time_system.config().sunrise_duration_ticks.max(1);
    if day_time >= sunrise_duration {
        return 0.0;
    }
    clamp01(time_system.twilight_strength())
}

fn sunset_strength(time_system: &TimeSystem) -> f32 {
    let day_time = time_system.day_time();
    let sunset_start = time_system.config().sunset_start_tick();
    let sunset_end = sunset_start + time_system.config().sunset_duration_ticks.max(1);
    if day_time < sunset_start || day_time >= sunset_end {
        return 0.0;
    }
    clamp01(time_system.twilight_strength())
}

fn shaped_twilight(twilight: f32) -> f32 {
    java_pow(clamp01(twilight), 0.72)
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
    let t = java_clamp((value - edge0) / java_max(0.0001, edge1 - edge0), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix_color(a: [f32; 3], b: [f32; 3], alpha: f32) -> [f32; 3] {
    [
        lerp(a[0], b[0], alpha),
        lerp(a[1], b[1], alpha),
        lerp(a[2], b[2], alpha),
    ]
}

fn apply_shade(color: [f32; 3], shade_rg: f32, shade_b: f32) -> [f32; 3] {
    [
        java_clamp(color[0] * shade_rg, 0.0, 1.0),
        java_clamp(color[1] * shade_rg, 0.0, 1.0),
        java_clamp(color[2] * shade_b, 0.0, 1.0),
    ]
}

const fn rgb(color: u32) -> [f32; 3] {
    [
        ((color >> 16) & 0xFF) as f32 / 255.0,
        ((color >> 8) & 0xFF) as f32 / 255.0,
        (color & 0xFF) as f32 / 255.0,
    ]
}

fn lerp(start: f32, end: f32, alpha: f32) -> f32 {
    start + (end - start) * clamp01(alpha)
}

fn clamp01(value: f32) -> f32 {
    java_clamp(value, 0.0, 1.0)
}

fn java_clamp(value: f32, min: f32, max: f32) -> f32 {
    java_max(min, java_min(max, value))
}

fn java_min(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        f32::NAN
    } else if a < b {
        a
    } else {
        b
    }
}

fn java_max(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        f32::NAN
    } else if a > b {
        a
    } else {
        b
    }
}

fn java_pow(base: f32, exponent: f32) -> f32 {
    (base as f64).powf(exponent as f64) as f32
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalize(vector: [f32; 3]) -> [f32; 3] {
    let length_squared = vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2];
    let inv_length = (1.0_f64 / (length_squared as f64).sqrt()) as f32;
    [
        vector[0] * inv_length,
        vector[1] * inv_length,
        vector[2] * inv_length,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_sky_is_warm_blue() {
        let mut time = TimeSystem::new(0);
        time.set_time(6_000);
        let manager = AtmosphereManager::new();
        let sky = manager.get_current_sky_color(&time);
        assert!(sky[2] > sky[0], "el azul debe dominar el mediodía");
    }

    #[test]
    fn normal_light_ramp_matches_java_values() {
        let ramp = AtmosphereManager::create_normal_light_brightness_ramp();
        assert_eq!(ramp[0], 0.0);
        assert!((ramp[15] - 1.0).abs() < f32::EPSILON);
    }
}
