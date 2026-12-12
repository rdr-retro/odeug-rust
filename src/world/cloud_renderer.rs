//! Renderizador unificado de nubes con soporte para calidad alta/baja.
//!
//! Este módulo expone un [`CloudRenderer`] que puede construirse con [`CloudQuality`]
//! para seleccionar el shader y las constantes apropiadas. Mantiene la misma API
//! pública que el `CloudRenderer` original de `sky_renderer.rs`.

use std::rc::Rc;

use crate::camera::Camera;
use crate::time::TimeSystem;
use crate::world::celestial::{CelestialConfig, CelestialMath};
use crate::world::clouds::{
    CLOUD_BASE_HEIGHT, CLOUD_TOP_HEIGHT, CLOUD_EXTINCTION, CLOUD_EROSION,
    CLOUD_SHAPE_TILE, CLOUD_DETAIL_TILE, CLOUD_DETAIL_DISTORTION, CLOUD_WEATHER_TILE,
    HIGH_CLOUD_ALTITUDE, HIGH_CLOUD_TILE, MID_CLOUD_ALTITUDE, MID_CLOUD_THICKNESS,
    LOW_CLOUD_ALTITUDE, LOW_CLOUD_THICKNESS,
    STORM_CLOUD_BASE, STORM_CLOUD_TOP,
    NIGHT_AMBIENT, SKY_EXPOSURE, SUN_ILLUMINANCE,
    CloudState, FULLSCREEN_VERTEX_SHADER,
};
use crate::world::clouds_low::{
    CLOUD_BASE_HEIGHT as CLOUD_BASE_HEIGHT_LOW, CLOUD_TOP_HEIGHT as CLOUD_TOP_HEIGHT_LOW,
    CLOUD_EXTINCTION as CLOUD_EXTINCTION_LOW, CLOUD_EROSION as CLOUD_EROSION_LOW,
    CLOUD_SHAPE_TILE as CLOUD_SHAPE_TILE_LOW, CLOUD_DETAIL_TILE as CLOUD_DETAIL_TILE_LOW,
    CLOUD_DETAIL_DISTORTION as CLOUD_DETAIL_DISTORTION_LOW, CLOUD_WEATHER_TILE as CLOUD_WEATHER_TILE_LOW,
    HIGH_CLOUD_ALTITUDE as HIGH_CLOUD_ALTITUDE_LOW, HIGH_CLOUD_TILE as HIGH_CLOUD_TILE_LOW,
    MID_CLOUD_ALTITUDE as MID_CLOUD_ALTITUDE_LOW, MID_CLOUD_THICKNESS as MID_CLOUD_THICKNESS_LOW,
    LOW_CLOUD_ALTITUDE as LOW_CLOUD_ALTITUDE_LOW, LOW_CLOUD_THICKNESS as LOW_CLOUD_THICKNESS_LOW,
    STORM_CLOUD_BASE as STORM_CLOUD_BASE_LOW, STORM_CLOUD_TOP as STORM_CLOUD_TOP_LOW,
};
use crate::world::renderer::link_program;
use crate::world::sky_renderer::SkyResources;
use crate::client_settings::CloudQuality;
use glam::Vec3;

/// Renderizador de nubes parametrizable por calidad.
pub struct CloudRenderer {
    resources: Rc<SkyResources>,
    program: u32,
    inv_view_projection_uniform: i32,
    view_projection_uniform: i32,
    camera_position_uniform: i32,
    light_direction_uniform: i32,
    light_illuminance_uniform: i32,
    night_ambient_uniform: i32,
    sky_view_uniform: i32,
    shape_noise_uniform: i32,
    detail_noise_uniform: i32,
    planar_noise_uniform: i32,
    weather_map_uniform: i32,
    cloud_layer_uniform: i32,
    cloud_noise_uniform: i32,
    shape_drift_uniform: i32,
    detail_drift_uniform: i32,
    weather_uniform: i32,
    high_clouds_uniform: i32,
    high_drift_uniform: i32,
    mid_clouds_uniform: i32,
    mid_drift_uniform: i32,
    low_clouds_uniform: i32,
    low_drift_uniform: i32,
    storm_clouds_uniform: i32,
    storm_drift_uniform: i32,
    precipitation_uniform: i32,
    color_seed_uniform: i32,
    formation_phase_uniform: i32,
    exposure_uniform: i32,
    state: CloudState,
    quality: CloudQuality,
}

impl CloudRenderer {
    /// Crea el renderizador con la calidad especificada.
    pub fn new(resources: Rc<SkyResources>, quality: CloudQuality) -> Result<Self, String> {
        let fragment_source = match quality {
            CloudQuality::Low => crate::world::clouds_low::cloud_fragment_source(),
            _ => crate::world::clouds::cloud_fragment_source(),
        };
        let program = link_program(FULLSCREEN_VERTEX_SHADER, &fragment_source)?;

        Ok(Self {
            resources,
            program,
            inv_view_projection_uniform: uniform(program, "uInvViewProjection"),
            view_projection_uniform: uniform(program, "uViewProjection"),
            camera_position_uniform: uniform(program, "uCameraPos"),
            light_direction_uniform: uniform(program, "uLightDir"),
            light_illuminance_uniform: uniform(program, "uLightIlluminance"),
            night_ambient_uniform: uniform(program, "uNightAmbient"),
            sky_view_uniform: uniform(program, "uSkyView"),
            shape_noise_uniform: uniform(program, "uShapeNoise"),
            detail_noise_uniform: uniform(program, "uDetailNoise"),
            planar_noise_uniform: uniform(program, "uPlanarNoise"),
            weather_map_uniform: uniform(program, "uWeatherMap"),
            cloud_layer_uniform: uniform(program, "uCloudLayer"),
            cloud_noise_uniform: uniform(program, "uCloudNoise"),
            shape_drift_uniform: uniform(program, "uShapeDrift"),
            detail_drift_uniform: uniform(program, "uDetailDrift"),
            weather_uniform: uniform(program, "uWeather"),
            high_clouds_uniform: uniform(program, "uHighClouds"),
            high_drift_uniform: uniform(program, "uHighDrift"),
            mid_clouds_uniform: uniform(program, "uMidClouds"),
            mid_drift_uniform: uniform(program, "uMidDrift"),
            low_clouds_uniform: uniform(program, "uLowClouds"),
            low_drift_uniform: uniform(program, "uLowDrift"),
            storm_clouds_uniform: uniform(program, "uStormClouds"),
            storm_drift_uniform: uniform(program, "uStormDrift"),
            precipitation_uniform: uniform(program, "uPrecipitation"),
            color_seed_uniform: uniform(program, "uColorSeed"),
            formation_phase_uniform: uniform(program, "uFormationPhase"),
            exposure_uniform: uniform(program, "uExposure"),
            state: CloudState::new(),
            quality,
        })
    }

    /// Avanza el estado y regenera el mapa de clima.
    pub fn update(&mut self, dt: f32, rain_strength: f32) {
        self.state.update(dt, rain_strength);
        self.resources.update_weather(&self.state);
    }

    /// Actualiza el mapa de sombras de nubes.
    pub fn update_shadow_map(&mut self, light_dir: Vec3) {
        self.resources.update_cloud_shadow_map(light_dir, &self.state);
    }

    /// Devuelve la textura del mapa de sombras de nubes para usarla en el terreno.
    pub fn cloud_shadow_map(&self) -> u32 {
        self.resources.cloud_shadow_map_texture()
    }

    /// Devuelve la dirección de la luz solar para las sombras.
    pub fn light_direction(&self, time_system: &TimeSystem) -> Vec3 {
        let math = CelestialMath::new(CelestialConfig::odeug());
        Vec3::from(math.sun_direction(time_system)).normalize_or_zero()
    }

    /// Dibuja la capa de nubes sobre la escena.
    pub fn render(
        &mut self,
        camera: &Camera,
        aspect_ratio: f32,
        _cloud_color: [f32; 3],
        _rain_strength: f32,
        time_system: &TimeSystem,
    ) {
        let view_projection = camera.view_projection(aspect_ratio);
        let inv_view_projection = view_projection.inverse();
        let camera_position = camera.position();

        let daylight = clamp01(time_system.daylight_strength());
        let eclipse = clamp01(time_system.eclipse_strength());
        let math = CelestialMath::new(CelestialConfig::odeug());
        let light_direction = Vec3::from(math.sun_direction(time_system)).normalize_or_zero();
        let light_illuminance = Vec3::splat(SUN_ILLUMINANCE * daylight * (1.0 - eclipse * 0.8));
        let night_ambient = Vec3::from_array(NIGHT_AMBIENT) * (1.0 - daylight);

        let (cloud_layer, cloud_noise, weather, high_clouds, mid_clouds, low_clouds, storm_clouds) = self.shader_uniforms();

        unsafe {
            gl::UseProgram(self.program);
            gl::UniformMatrix4fv(self.inv_view_projection_uniform, 1, gl::FALSE, inv_view_projection.to_cols_array().as_ptr());
            gl::UniformMatrix4fv(self.view_projection_uniform, 1, gl::FALSE, view_projection.to_cols_array().as_ptr());
            gl::Uniform3fv(self.camera_position_uniform, 1, camera_position.to_array().as_ptr());
            gl::Uniform3fv(self.light_direction_uniform, 1, light_direction.to_array().as_ptr());
            gl::Uniform3fv(self.light_illuminance_uniform, 1, light_illuminance.to_array().as_ptr());
            gl::Uniform3fv(self.night_ambient_uniform, 1, night_ambient.to_array().as_ptr());
            gl::Uniform1i(self.sky_view_uniform, 0);
            gl::Uniform1i(self.shape_noise_uniform, 1);
            gl::Uniform1i(self.detail_noise_uniform, 2);
            gl::Uniform1i(self.planar_noise_uniform, 3);
            gl::Uniform1i(self.weather_map_uniform, 4);

            gl::Uniform4fv(self.cloud_layer_uniform, 1, cloud_layer.as_ptr());
            gl::Uniform4fv(self.cloud_noise_uniform, 1, cloud_noise.as_ptr());
            gl::Uniform4fv(self.weather_uniform, 1, weather.as_ptr());
            gl::Uniform4fv(self.high_clouds_uniform, 1, high_clouds.as_ptr());
            gl::Uniform4fv(self.mid_clouds_uniform, 1, mid_clouds.as_ptr());
            gl::Uniform4fv(self.low_clouds_uniform, 1, low_clouds.as_ptr());
            gl::Uniform4fv(self.storm_clouds_uniform, 1, storm_clouds.as_ptr());

            gl::Uniform3fv(self.shape_drift_uniform, 1, self.state.shape_drift().to_array().as_ptr());
            gl::Uniform3fv(self.detail_drift_uniform, 1, self.state.detail_drift().to_array().as_ptr());
            gl::Uniform2fv(self.high_drift_uniform, 1, self.state.high_drift().as_ptr());
            gl::Uniform2fv(self.mid_drift_uniform, 1, self.state.mid_drift().as_ptr());
            gl::Uniform2fv(self.low_drift_uniform, 1, self.state.low_drift().as_ptr());
            let storm_drift = self.state.storm_drift();
            gl::Uniform3fv(
                self.storm_drift_uniform,
                1,
                [storm_drift[0], storm_drift[1], 0.0].as_ptr(),
            );

            gl::Uniform1f(self.precipitation_uniform, self.state.precipitation());
            gl::Uniform1f(self.color_seed_uniform, self.state.color_seed());
            gl::Uniform1f(self.formation_phase_uniform, self.state.formation_phase());
            gl::Uniform1f(self.exposure_uniform, SKY_EXPOSURE);

            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, self.resources.sky_view_texture());
            gl::ActiveTexture(gl::TEXTURE1);
            gl::BindTexture(gl::TEXTURE_3D, self.resources.shape_noise_texture());
            gl::ActiveTexture(gl::TEXTURE2);
            gl::BindTexture(gl::TEXTURE_3D, self.resources.detail_noise_texture());
            gl::ActiveTexture(gl::TEXTURE3);
            gl::BindTexture(gl::TEXTURE_2D, self.resources.planar_noise_texture());
            gl::ActiveTexture(gl::TEXTURE4);
            gl::BindTexture(gl::TEXTURE_2D, self.resources.weather_map_texture());

            // Configurar estado OpenGL igual que el renderer original de nubes
            gl::Disable(gl::CULL_FACE);
            gl::Enable(gl::BLEND);
            // Shader devuelve luz con alfa premultiplicado (ONE, ONE_MINUS_SRC_ALPHA)
            gl::BlendFunc(gl::ONE, gl::ONE_MINUS_SRC_ALPHA);
            gl::Enable(gl::DEPTH_TEST);
            gl::DepthMask(gl::FALSE);

            gl::BindVertexArray(self.resources.fullscreen_vao());
            gl::DrawArrays(gl::TRIANGLES, 0, 3);

            gl::BindVertexArray(0);
            gl::BindTexture(gl::TEXTURE_3D, 0);
            gl::DepthMask(gl::TRUE);
            gl::Enable(gl::CULL_FACE);
            gl::Disable(gl::BLEND);
            gl::Disable(gl::DEPTH_TEST);
        }
    }

    fn shader_uniforms(&self) -> ([f32; 4], [f32; 4], [f32; 4], [f32; 4], [f32; 4], [f32; 4], [f32; 4]) {
        match self.quality {
            CloudQuality::Low => {
                let cloud_layer = [
                    CLOUD_BASE_HEIGHT_LOW,
                    CLOUD_TOP_HEIGHT_LOW,
                    CLOUD_EXTINCTION_LOW,
                    CLOUD_EROSION_LOW,
                ];
                let cloud_noise = [
                    CLOUD_SHAPE_TILE_LOW,
                    CLOUD_DETAIL_TILE_LOW,
                    CLOUD_DETAIL_DISTORTION_LOW,
                    0.0,
                ];
                let weather = [
                    self.state.coverage(),
                    self.state.cloud_type(),
                    CLOUD_WEATHER_TILE_LOW,
                    0.0,
                ];
                let high_clouds = [
                    HIGH_CLOUD_ALTITUDE_LOW,
                    self.state.cirrus(),
                    self.state.ripple(),
                    HIGH_CLOUD_TILE_LOW,
                ];
                let mid_clouds = [
                    MID_CLOUD_ALTITUDE_LOW,
                    self.state.mid_coverage(),
                    CLOUD_EXTINCTION_LOW * 0.8,
                    MID_CLOUD_THICKNESS_LOW,
                ];
                let low_clouds = [
                    LOW_CLOUD_ALTITUDE_LOW,
                    self.state.low_coverage(),
                    CLOUD_EXTINCTION_LOW * 1.2,
                    LOW_CLOUD_THICKNESS_LOW,
                ];
                let storm_clouds = [
                    (STORM_CLOUD_BASE_LOW + STORM_CLOUD_TOP_LOW) * 0.5,
                    self.state.storm_coverage(),
                    CLOUD_EXTINCTION_LOW * 2.0,
                    (STORM_CLOUD_TOP_LOW - STORM_CLOUD_BASE_LOW) * 0.5,
                ];
                (cloud_layer, cloud_noise, weather, high_clouds, mid_clouds, low_clouds, storm_clouds)
            }
            _ => {
                let cloud_layer = [
                    CLOUD_BASE_HEIGHT,
                    CLOUD_TOP_HEIGHT,
                    CLOUD_EXTINCTION,
                    CLOUD_EROSION,
                ];
                let cloud_noise = [
                    CLOUD_SHAPE_TILE,
                    CLOUD_DETAIL_TILE,
                    CLOUD_DETAIL_DISTORTION,
                    0.0,
                ];
                let weather = [
                    self.state.coverage(),
                    self.state.cloud_type(),
                    CLOUD_WEATHER_TILE,
                    0.0,
                ];
                let high_clouds = [
                    HIGH_CLOUD_ALTITUDE,
                    self.state.cirrus(),
                    self.state.ripple(),
                    HIGH_CLOUD_TILE,
                ];
                let mid_clouds = [
                    MID_CLOUD_ALTITUDE,
                    self.state.mid_coverage(),
                    CLOUD_EXTINCTION * 0.8,
                    MID_CLOUD_THICKNESS,
                ];
                let low_clouds = [
                    LOW_CLOUD_ALTITUDE,
                    self.state.low_coverage(),
                    CLOUD_EXTINCTION * 1.2,
                    LOW_CLOUD_THICKNESS,
                ];
                let storm_clouds = [
                    (STORM_CLOUD_BASE + STORM_CLOUD_TOP) * 0.5,
                    self.state.storm_coverage(),
                    CLOUD_EXTINCTION * 2.0,
                    (STORM_CLOUD_TOP - STORM_CLOUD_BASE) * 0.5,
                ];
                (cloud_layer, cloud_noise, weather, high_clouds, mid_clouds, low_clouds, storm_clouds)
            }
        }
    }
}

fn uniform(program: u32, name: &str) -> i32 {
    use std::ffi::CString;
    unsafe {
        let c_name = CString::new(name).unwrap();
        gl::GetUniformLocation(program, c_name.as_ptr())
    }
}

fn clamp01(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}