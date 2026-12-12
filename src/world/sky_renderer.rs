//! Pases GPU del cielo: atmósfera física, sol/luna/eclipse y nubes volumétricas.
//!
//! Este módulo adapta el renderizador de `SmartClouds` de SmartCore a OpenGL
//! 3.3 Core. El orden de dibujo replica el juego original:
//!
//! 1. [`SkyRenderer`] rellena una tabla panorámica del cielo con dispersión
//!    Rayleigh/Mie/ozono y la muestrea en pantalla completa.
//! 2. [`CelestialRenderer`] dibuja sol, luna y eclipse con blending alfa.
//! 3. El terreno se dibuja con su profundidad habitual.
//! 4. [`CloudRenderer`] marcha las nubes volumétricas y escribe `gl_FragDepth`
//!    para que el terreno cercano las oculte.
//!
//! Las texturas de ruido 3D (`shape` 96³ y `detail` 64³), el ruido planar y el
//! mapa de clima se generan al arrancar con pases de pantalla completa sobre un
//! framebuffer temporal, porque OpenGL 3.3 no ofrece compute shaders. Todos los
//! recursos comparten un [`SkyResources`] mediante `Rc` para que la tabla del
//! cielo y la iluminación de las nubes usen exactamente las mismas texturas.
//!
//! Las texturas y los buffers se liberan en [`Drop`], por lo que estos tipos
//! deben destruirse antes que el contexto OpenGL del [`Engine`].
//!
//! [`Engine`]: crate::engine::Engine

use std::ffi::CString;
use std::rc::Rc;

use crate::camera::Camera;
use crate::time::TimeSystem;
use crate::world::celestial::{
    CelestialConfig, CelestialMath, moon_alpha, quad_vertices, sun_alpha,
};
use crate::world::clouds::{
    CLOUD_BASE_HEIGHT, CLOUD_DETAIL_DISTORTION, CLOUD_DETAIL_TILE, CLOUD_EROSION,
    CLOUD_EXTINCTION, CLOUD_SHAPE_TILE, CLOUD_TOP_HEIGHT, CLOUD_WEATHER_TILE, CloudState,
    FULLSCREEN_VERTEX_SHADER,
    HIGH_CLOUD_ALTITUDE, HIGH_CLOUD_TILE, MID_CLOUD_ALTITUDE, MID_CLOUD_THICKNESS,
    LOW_CLOUD_ALTITUDE, LOW_CLOUD_THICKNESS,
    STORM_CLOUD_BASE, STORM_CLOUD_TOP,
    NIGHT_AMBIENT, SKY_EXPOSURE, SUN_ILLUMINANCE,
    cloud_fragment_source, cloud_shadow_fragment_source, detail_noise_fragment_source, planar_noise_fragment_source,
    shape_noise_fragment_source, sky_background_fragment_source, sky_view_fragment_source,
    weather_fragment_source,
};
use crate::world::renderer::link_program;
use crate::world::texture::Texture2D;
use glam::Vec3;

/// Resolución horizontal de la tabla panorámica del cielo.
const SKY_VIEW_WIDTH: i32 = 256;
/// Resolución vertical de la tabla panorámica del cielo.
const SKY_VIEW_HEIGHT: i32 = 144;
/// Resolución de la textura 3D de forma.
const SHAPE_NOISE_SIZE: i32 = 96;
/// Resolución de la textura 3D de detalle.
const DETAIL_NOISE_SIZE: i32 = 64;
/// Resolución de la textura 2D de ruido planar.
const PLANAR_NOISE_SIZE: i32 = 256;
/// Resolución del mapa de clima y de las nubes altas.
const WEATHER_MAP_SIZE: i32 = 256;
/// Resolución del mapa de sombras de nubes.
const CLOUD_SHADOW_MAP_SIZE: i32 = 512;

/// Recursos GPU compartidos por el cielo y las nubes.
///
/// Contiene las texturas de ruido generadas una vez, el mapa de clima que se
/// actualiza cada frame, la tabla del cielo HDR, el mapa de sombras de nubes
/// y los programas auxiliares que rellenan esas texturas. Se comparte con `Rc`
/// porque tanto [`SkyRenderer`] como [`CloudRenderer`] necesitan las mismas
/// texturas y el mismo estado de clima.
pub struct SkyResources {
    fullscreen_vao: u32,
    framebuffer: u32,
    shape_noise: u32,
    detail_noise: u32,
    planar_noise: u32,
    weather_map: u32,
    sky_view: u32,
    cloud_shadow_map: u32,
    weather_program: u32,
    weather_planar_uniform: i32,
    weather_coverage_uniform: i32,
    weather_type_uniform: i32,
    weather_drift_a_uniform: i32,
    weather_drift_b_uniform: i32,
    weather_size_uniform: i32,
    sky_view_program: u32,
    sky_view_sun_direction_uniform: i32,
    sky_view_sun_illuminance_uniform: i32,
    sky_view_altitude_uniform: i32,
    cloud_shadow_program: u32,
    cloud_shadow_light_dir_uniform: i32,
    cloud_shadow_cloud_layer_uniform: i32,
    cloud_shadow_shape_noise_uniform: i32,
    cloud_shadow_detail_noise_uniform: i32,
    cloud_shadow_shape_drift_uniform: i32,
    cloud_shadow_detail_drift_uniform: i32,
    cloud_shadow_weather_uniform: i32,
    cloud_shadow_high_clouds_uniform: i32,
    cloud_shadow_mid_clouds_uniform: i32,
    cloud_shadow_low_clouds_uniform: i32,
    cloud_shadow_storm_clouds_uniform: i32,
    cloud_shadow_cloud_noise_uniform: i32,
    cloud_shadow_formation_phase_uniform: i32,
    cloud_shadow_high_drift_uniform: i32,
    cloud_shadow_mid_drift_uniform: i32,
    cloud_shadow_low_drift_uniform: i32,
    cloud_shadow_storm_drift_uniform: i32,
    cloud_shadow_weather_map_uniform: i32,
}

impl SkyResources {
    /// Genera todas las texturas y compila los programas auxiliares.
    ///
    /// Debe llamarse con el contexto OpenGL activo. Los programas de generación
    /// de ruido se liberan al terminar porque solo se usan durante el arranque.
    pub fn new() -> Result<Self, String> {
        let weather_program = link_program(FULLSCREEN_VERTEX_SHADER, weather_fragment_source())?;
        let sky_view_program = link_program(FULLSCREEN_VERTEX_SHADER, &sky_view_fragment_source())?;
        let cloud_shadow_program = link_program(FULLSCREEN_VERTEX_SHADER, &cloud_shadow_fragment_source())?;

        let mut resources = Self {
            fullscreen_vao: 0,
            framebuffer: 0,
            shape_noise: 0,
            detail_noise: 0,
            planar_noise: 0,
            weather_map: 0,
            sky_view: 0,
            cloud_shadow_map: 0,
            weather_program,
            weather_planar_uniform: uniform(weather_program, "uPlanar"),
            weather_coverage_uniform: uniform(weather_program, "uCoverage"),
            weather_type_uniform: uniform(weather_program, "uType"),
            weather_drift_a_uniform: uniform(weather_program, "uCoverageDriftA"),
            weather_drift_b_uniform: uniform(weather_program, "uCoverageDriftB"),
            weather_size_uniform: uniform(weather_program, "uSize"),
            sky_view_program,
            sky_view_sun_direction_uniform: uniform(sky_view_program, "uSunDirection"),
            sky_view_sun_illuminance_uniform: uniform(sky_view_program, "uSunIlluminance"),
            sky_view_altitude_uniform: uniform(sky_view_program, "uCameraAltitude"),
            cloud_shadow_program,
            cloud_shadow_light_dir_uniform: uniform(cloud_shadow_program, "uLightDir"),
            cloud_shadow_cloud_layer_uniform: uniform(cloud_shadow_program, "uCloudLayer"),
            cloud_shadow_shape_noise_uniform: uniform(cloud_shadow_program, "uShapeNoise"),
            cloud_shadow_detail_noise_uniform: uniform(cloud_shadow_program, "uDetailNoise"),
            cloud_shadow_shape_drift_uniform: uniform(cloud_shadow_program, "uShapeDrift"),
            cloud_shadow_detail_drift_uniform: uniform(cloud_shadow_program, "uDetailDrift"),
            cloud_shadow_weather_uniform: uniform(cloud_shadow_program, "uWeather"),
            cloud_shadow_high_clouds_uniform: uniform(cloud_shadow_program, "uHighClouds"),
            cloud_shadow_mid_clouds_uniform: uniform(cloud_shadow_program, "uMidClouds"),
            cloud_shadow_low_clouds_uniform: uniform(cloud_shadow_program, "uLowClouds"),
            cloud_shadow_storm_clouds_uniform: uniform(cloud_shadow_program, "uStormClouds"),
            cloud_shadow_cloud_noise_uniform: uniform(cloud_shadow_program, "uCloudNoise"),
            cloud_shadow_formation_phase_uniform: uniform(cloud_shadow_program, "uFormationPhase"),
            cloud_shadow_high_drift_uniform: uniform(cloud_shadow_program, "uHighDrift"),
            cloud_shadow_mid_drift_uniform: uniform(cloud_shadow_program, "uMidDrift"),
            cloud_shadow_low_drift_uniform: uniform(cloud_shadow_program, "uLowDrift"),
            cloud_shadow_storm_drift_uniform: uniform(cloud_shadow_program, "uStormDrift"),
            cloud_shadow_weather_map_uniform: uniform(cloud_shadow_program, "uWeatherMap"),
        };

        unsafe {
            gl::GenVertexArrays(1, &mut resources.fullscreen_vao);
            gl::GenFramebuffers(1, &mut resources.framebuffer);
            resources.shape_noise = create_volume_texture(SHAPE_NOISE_SIZE);
            resources.detail_noise = create_volume_texture(DETAIL_NOISE_SIZE);
            resources.planar_noise = create_flat_texture(PLANAR_NOISE_SIZE);
            resources.weather_map = create_flat_texture(WEATHER_MAP_SIZE);
            resources.sky_view = create_flat_sized_texture(SKY_VIEW_WIDTH, SKY_VIEW_HEIGHT);
            resources.cloud_shadow_map = create_flat_texture(CLOUD_SHADOW_MAP_SIZE);
        }

        generate_volume(
            &resources,
            resources.shape_noise,
            SHAPE_NOISE_SIZE,
            shape_noise_fragment_source(),
        )?;
        generate_volume(
            &resources,
            resources.detail_noise,
            DETAIL_NOISE_SIZE,
            detail_noise_fragment_source(),
        )?;
        generate_flat(
            &resources,
            resources.planar_noise,
            PLANAR_NOISE_SIZE,
            planar_noise_fragment_source(),
        )?;

        // El mapa de clima se rellena al menos una vez para que nunca se
        // muestree una textura sin inicializar.
        resources.update_weather(&CloudState::new());
        Ok(resources)
    }

    /// Actualiza el mapa de clima 2D con la cobertura y las derivas actuales.
    pub fn update_weather(&self, state: &CloudState) {
        unsafe {
            let (previous_width, previous_height) = current_viewport();
            gl::BindFramebuffer(gl::FRAMEBUFFER, self.framebuffer);
            gl::FramebufferTexture2D(
                gl::FRAMEBUFFER,
                gl::COLOR_ATTACHMENT0,
                gl::TEXTURE_2D,
                self.weather_map,
                0,
            );
            gl::DrawBuffer(gl::COLOR_ATTACHMENT0);
            gl::Viewport(0, 0, WEATHER_MAP_SIZE, WEATHER_MAP_SIZE);

            gl::Disable(gl::DEPTH_TEST);
            gl::Disable(gl::CULL_FACE);
            gl::Disable(gl::BLEND);
            gl::DepthMask(gl::FALSE);

            gl::UseProgram(self.weather_program);
            gl::Uniform1i(self.weather_planar_uniform, 0);
            gl::Uniform1f(self.weather_coverage_uniform, state.coverage());
            gl::Uniform1f(self.weather_type_uniform, state.cloud_type());
            gl::Uniform2fv(
                self.weather_drift_a_uniform,
                1,
                state.coverage_drift_a().as_ptr(),
            );
            gl::Uniform2fv(
                self.weather_drift_b_uniform,
                1,
                state.coverage_drift_b().as_ptr(),
            );
            gl::Uniform1f(self.weather_size_uniform, WEATHER_MAP_SIZE as f32);

            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, self.planar_noise);
            gl::BindVertexArray(self.fullscreen_vao);
            gl::DrawArrays(gl::TRIANGLES, 0, 3);

            gl::BindVertexArray(0);
            gl::BindTexture(gl::TEXTURE_2D, 0);
            gl::UseProgram(0);
            gl::DepthMask(gl::TRUE);

            gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
            gl::Viewport(0, 0, previous_width, previous_height);
        }
    }

    /// Redibuja la tabla panorámica del cielo con el sol y la cámara actuales.
    pub fn update_sky_view(
        &self,
        sun_direction: Vec3,
        sun_illuminance: Vec3,
        camera_altitude: f32,
    ) {
        let sun_direction = sun_direction.to_array();
        let sun_illuminance = sun_illuminance.to_array();
        unsafe {
            let (previous_width, previous_height) = current_viewport();
            gl::BindFramebuffer(gl::FRAMEBUFFER, self.framebuffer);
            gl::FramebufferTexture2D(
                gl::FRAMEBUFFER,
                gl::COLOR_ATTACHMENT0,
                gl::TEXTURE_2D,
                self.sky_view,
                0,
            );
            gl::DrawBuffer(gl::COLOR_ATTACHMENT0);
            gl::Viewport(0, 0, SKY_VIEW_WIDTH, SKY_VIEW_HEIGHT);

            gl::Disable(gl::DEPTH_TEST);
            gl::Disable(gl::CULL_FACE);
            gl::Disable(gl::BLEND);
            gl::DepthMask(gl::FALSE);

            gl::UseProgram(self.sky_view_program);
            gl::Uniform3fv(
                self.sky_view_sun_direction_uniform,
                1,
                sun_direction.as_ptr(),
            );
            gl::Uniform3fv(
                self.sky_view_sun_illuminance_uniform,
                1,
                sun_illuminance.as_ptr(),
            );
            gl::Uniform1f(self.sky_view_altitude_uniform, camera_altitude);
            gl::BindVertexArray(self.fullscreen_vao);
            gl::DrawArrays(gl::TRIANGLES, 0, 3);

            gl::BindVertexArray(0);
            gl::UseProgram(0);
            gl::DepthMask(gl::TRUE);

            gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
            gl::Viewport(0, 0, previous_width, previous_height);
        }
    }

    /// Actualiza el mapa de sombras de nubes proyectando la densidad de nubes
    /// a lo largo de la dirección de la luz.
    pub fn update_cloud_shadow_map(
        &self,
        light_dir: Vec3,
        state: &CloudState,
    ) {
        unsafe {
            let (previous_width, previous_height) = current_viewport();
            gl::BindFramebuffer(gl::FRAMEBUFFER, self.framebuffer);
            gl::FramebufferTexture2D(
                gl::FRAMEBUFFER,
                gl::COLOR_ATTACHMENT0,
                gl::TEXTURE_2D,
                self.cloud_shadow_map,
                0,
            );
            gl::DrawBuffer(gl::COLOR_ATTACHMENT0);
            gl::Viewport(0, 0, CLOUD_SHADOW_MAP_SIZE, CLOUD_SHADOW_MAP_SIZE);

            gl::Disable(gl::DEPTH_TEST);
            gl::Disable(gl::CULL_FACE);
            gl::Disable(gl::BLEND);
            gl::DepthMask(gl::FALSE);

            gl::UseProgram(self.cloud_shadow_program);
            gl::Uniform3fv(
                self.cloud_shadow_light_dir_uniform,
                1,
                light_dir.to_array().as_ptr(),
            );
            gl::Uniform4fv(
                self.cloud_shadow_cloud_layer_uniform,
                1,
                [CLOUD_BASE_HEIGHT, CLOUD_TOP_HEIGHT, CLOUD_EXTINCTION, CLOUD_EROSION].as_ptr(),
            );
            gl::Uniform1i(self.cloud_shadow_shape_noise_uniform, 0);
            gl::Uniform1i(self.cloud_shadow_detail_noise_uniform, 1);
            gl::Uniform3fv(
                self.cloud_shadow_shape_drift_uniform,
                1,
                state.shape_drift().to_array().as_ptr(),
            );
            gl::Uniform3fv(
                self.cloud_shadow_detail_drift_uniform,
                1,
                state.detail_drift().to_array().as_ptr(),
            );
            gl::Uniform4fv(
                self.cloud_shadow_weather_uniform,
                1,
                [state.coverage(), state.cloud_type(), CLOUD_WEATHER_TILE, 0.0].as_ptr(),
            );
            gl::Uniform4fv(
                self.cloud_shadow_high_clouds_uniform,
                1,
                [HIGH_CLOUD_ALTITUDE, state.cirrus(), state.ripple(), HIGH_CLOUD_TILE].as_ptr(),
            );
            gl::Uniform4fv(
                self.cloud_shadow_mid_clouds_uniform,
                1,
                [MID_CLOUD_ALTITUDE, state.mid_coverage(), CLOUD_EXTINCTION * 0.8, MID_CLOUD_THICKNESS].as_ptr(),
            );
            gl::Uniform4fv(
                self.cloud_shadow_low_clouds_uniform,
                1,
                [LOW_CLOUD_ALTITUDE, state.low_coverage(), CLOUD_EXTINCTION * 1.2, LOW_CLOUD_THICKNESS].as_ptr(),
            );
            gl::Uniform4fv(
                self.cloud_shadow_storm_clouds_uniform,
                1,
                [(STORM_CLOUD_BASE + STORM_CLOUD_TOP) * 0.5, state.storm_coverage(), CLOUD_EXTINCTION * 2.0, (STORM_CLOUD_TOP - STORM_CLOUD_BASE) * 0.5].as_ptr(),
            );
            gl::Uniform4fv(
                self.cloud_shadow_cloud_noise_uniform,
                1,
                [CLOUD_SHAPE_TILE, CLOUD_DETAIL_TILE, CLOUD_DETAIL_DISTORTION, 0.0].as_ptr(),
            );
            gl::Uniform1f(self.cloud_shadow_formation_phase_uniform, state.formation_phase());
            gl::Uniform2fv(self.cloud_shadow_high_drift_uniform, 1, state.high_drift().as_ptr());
            gl::Uniform2fv(self.cloud_shadow_mid_drift_uniform, 1, state.mid_drift().as_ptr());
            gl::Uniform2fv(self.cloud_shadow_low_drift_uniform, 1, state.low_drift().as_ptr());
            let storm_drift = state.storm_drift();
            gl::Uniform3fv(
                self.cloud_shadow_storm_drift_uniform,
                1,
                [storm_drift[0], storm_drift[1], 0.0].as_ptr(),
            );
            gl::Uniform1i(self.cloud_shadow_weather_map_uniform, 2);

            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_3D, self.shape_noise_texture());
            gl::ActiveTexture(gl::TEXTURE1);
            gl::BindTexture(gl::TEXTURE_3D, self.detail_noise_texture());
            gl::ActiveTexture(gl::TEXTURE2);
            gl::BindTexture(gl::TEXTURE_2D, self.weather_map_texture());
            gl::BindVertexArray(self.fullscreen_vao());
            gl::DrawArrays(gl::TRIANGLES, 0, 3);

            gl::BindVertexArray(0);
            gl::BindTexture(gl::TEXTURE_3D, 0);
            gl::UseProgram(0);
            gl::DepthMask(gl::TRUE);

            gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
            gl::Viewport(0, 0, previous_width, previous_height);
        }
    }

    /// Devuelve la textura de la tabla panorámica del cielo.
    pub fn sky_view_texture(&self) -> u32 {
        self.sky_view
    }

    /// Devuelve la textura 3D de ruido de forma.
    pub fn shape_noise_texture(&self) -> u32 {
        self.shape_noise
    }

    /// Devuelve la textura 3D de ruido de detalle.
    pub fn detail_noise_texture(&self) -> u32 {
        self.detail_noise
    }

    /// Devuelve la textura 2D de ruido planar.
    pub fn planar_noise_texture(&self) -> u32 {
        self.planar_noise
    }

    /// Devuelve la textura 2D del mapa de clima.
    pub fn weather_map_texture(&self) -> u32 {
        self.weather_map
    }

    /// Devuelve la textura del mapa de sombras de nubes.
    pub fn cloud_shadow_map_texture(&self) -> u32 {
        self.cloud_shadow_map
    }

    /// Devuelve el VAO de pantalla completa.
    pub fn fullscreen_vao(&self) -> u32 {
        self.fullscreen_vao
    }
}

impl Drop for SkyResources {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteTextures(1, &self.shape_noise);
            gl::DeleteTextures(1, &self.detail_noise);
            gl::DeleteTextures(1, &self.planar_noise);
            gl::DeleteTextures(1, &self.weather_map);
            gl::DeleteTextures(1, &self.sky_view);
            gl::DeleteTextures(1, &self.cloud_shadow_map);
            gl::DeleteFramebuffers(1, &self.framebuffer);
            gl::DeleteVertexArrays(1, &self.fullscreen_vao);
            gl::DeleteProgram(self.weather_program);
            gl::DeleteProgram(self.sky_view_program);
            gl::DeleteProgram(self.cloud_shadow_program);
        }
    }
}

/// Fondo de cielo físico en pantalla completa.
pub struct SkyRenderer {
    resources: Rc<SkyResources>,
    program: u32,
    inv_view_projection_uniform: i32,
    camera_position_uniform: i32,
    sky_view_uniform: i32,
    night_ambient_uniform: i32,
    daylight_uniform: i32,
    exposure_uniform: i32,
}

impl SkyRenderer {
    /// Compila el shader del fondo y crea los recursos compartidos del cielo.
    pub fn new() -> Result<Self, String> {
        let resources = Rc::new(SkyResources::new()?);
        let program = link_program(FULLSCREEN_VERTEX_SHADER, &sky_background_fragment_source())?;
        Ok(Self {
            resources,
            program,
            inv_view_projection_uniform: uniform(program, "uInvViewProjection"),
            camera_position_uniform: uniform(program, "uCameraPos"),
            sky_view_uniform: uniform(program, "uSkyView"),
            night_ambient_uniform: uniform(program, "uNightAmbient"),
            daylight_uniform: uniform(program, "uDaylight"),
            exposure_uniform: uniform(program, "uExposure"),
        })
    }

    /// Devuelve la copia compartida de los recursos para el pase de nubes.
    pub fn resources(&self) -> Rc<SkyResources> {
        Rc::clone(&self.resources)
    }

    /// Redibuja la tabla del cielo y la pinta sobre el framebuffer activo.
    ///
    /// Deja el depth test, el culling y la escritura de profundidad activos,
    /// como el final de `renderSkyBackdrop` en el juego original. El blending
    /// queda desactivado porque el fondo es opaco.
    pub fn render(&self, camera: &Camera, aspect_ratio: f32, time_system: &TimeSystem) {
        let daylight = clamp01(time_system.daylight_strength());
        let eclipse = clamp01(time_system.eclipse_strength());
        let math = CelestialMath::new(CelestialConfig::odeug());
        let sun_direction = Vec3::from(math.sun_direction(time_system)).normalize_or_zero();
        let sun_illuminance =
            Vec3::splat(SUN_ILLUMINANCE * (0.02 + 0.98 * daylight) * (1.0 - eclipse * 0.8));
        let night_ambient = Vec3::from_array(NIGHT_AMBIENT) * (1.0 - daylight);
        let camera_position = camera.position();

        self.resources
            .update_sky_view(sun_direction, sun_illuminance, camera_position.y);

        let inv_view_projection = camera.inverse_view_projection(aspect_ratio);
        unsafe {
            gl::UseProgram(self.program);
            gl::UniformMatrix4fv(
                self.inv_view_projection_uniform,
                1,
                gl::FALSE,
                inv_view_projection.to_glam().to_cols_array().as_ptr(),
            );
            gl::Uniform3fv(
                self.camera_position_uniform,
                1,
                camera_position.to_array().as_ptr(),
            );
            gl::Uniform3fv(
                self.night_ambient_uniform,
                1,
                night_ambient.to_array().as_ptr(),
            );
            gl::Uniform1f(self.daylight_uniform, daylight);
            gl::Uniform1f(self.exposure_uniform, SKY_EXPOSURE);
            gl::Uniform1i(self.sky_view_uniform, 0);

            gl::Disable(gl::DEPTH_TEST);
            gl::DepthMask(gl::FALSE);
            gl::Disable(gl::CULL_FACE);
            gl::Disable(gl::BLEND);

            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, self.resources.sky_view_texture());
            gl::BindVertexArray(self.resources.fullscreen_vao());
            gl::DrawArrays(gl::TRIANGLES, 0, 3);

            gl::BindVertexArray(0);
            gl::BindTexture(gl::TEXTURE_2D, 0);
            gl::UseProgram(0);
            gl::DepthMask(gl::TRUE);
            gl::Enable(gl::DEPTH_TEST);
            gl::Enable(gl::CULL_FACE);
        }
    }
}

impl Drop for SkyRenderer {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteProgram(self.program);
        }
    }
}

const CELESTIAL_VERTEX_SHADER: &str = r#"#version 330 core
layout (location = 0) in vec3 aPosition;
layout (location = 1) in vec4 aColor;
layout (location = 2) in vec2 aUv;
uniform mat4 uViewProjection;
out vec4 vColor;
out vec2 vUv;
void main() {
    vColor = aColor;
    vUv = aUv;
    gl_Position = uViewProjection * vec4(aPosition, 1.0);
}
"#;

const CELESTIAL_FRAGMENT_SHADER: &str = r#"#version 330 core
in vec4 vColor;
in vec2 vUv;
uniform sampler2D s;
out vec4 FragColor;
void main() {
    vec4 texel = texture(s, vUv) * vColor;
    if (texel.a <= 0.01) discard;
    FragColor = texel;
}
"#;

/// Pase de sol, luna y eclipse de `CelestialRenderer`.
pub struct CelestialRenderer {
    program: u32,
    vertex_array: u32,
    vertex_buffer: u32,
    view_projection_uniform: i32,
    sampler_uniform: i32,
    math: CelestialMath,
    sun_texture: Texture2D,
    moon_texture: Texture2D,
    eclipse_texture: Texture2D,
}

impl CelestialRenderer {
    /// Carga `sun.png`, `moon.png` y `eclipse.png` con filtrado lineal y máscara
    /// de negro a alfa, como `Odeug.initTextures`.
    pub fn new() -> Result<Self, String> {
        let program = link_program(CELESTIAL_VERTEX_SHADER, CELESTIAL_FRAGMENT_SHADER)?;
        let view_projection_uniform = uniform(program, "uViewProjection");
        let sampler_uniform = uniform(program, "s");
        let (mut vertex_array, mut vertex_buffer) = (0, 0);
        unsafe {
            gl::GenVertexArrays(1, &mut vertex_array);
            gl::GenBuffers(1, &mut vertex_buffer);
            gl::BindVertexArray(vertex_array);
            gl::BindBuffer(gl::ARRAY_BUFFER, vertex_buffer);
            let stride = (12 * std::mem::size_of::<f32>()) as i32;
            for (location, size, offset) in [(0, 3, 0), (1, 4, 3), (2, 2, 7)] {
                gl::VertexAttribPointer(
                    location,
                    size,
                    gl::FLOAT,
                    gl::FALSE,
                    stride,
                    (offset * std::mem::size_of::<f32>()) as *const _,
                );
                gl::EnableVertexAttribArray(location as u32);
            }
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
            gl::BindVertexArray(0);
        }

        Ok(Self {
            program,
            vertex_array,
            vertex_buffer,
            view_projection_uniform,
            sampler_uniform,
            math: CelestialMath::new(CelestialConfig::odeug()),
            sun_texture: Texture2D::load("sun.png", true, true)?,
            moon_texture: Texture2D::load("moon.png", true, true)?,
            eclipse_texture: Texture2D::load("eclipse.png", true, true)?,
        })
    }

    /// Dibuja los tres cuerpos con el mismo orden y umbrales que Java.
    ///
    /// El eclipse se dibuja en el centro del sol y usa la intensidad del
    /// eclipse como alfa. Al terminar se restauran depth test, culling y
    /// escritura de profundidad; el blending queda activo para el siguiente
    /// pase, igual que en el original.
    pub fn render(
        &self,
        time_system: &TimeSystem,
        camera: &Camera,
        aspect_ratio: f32,
        eye_pos: [f32; 3],
        camera_right: [f32; 3],
        camera_up: [f32; 3],
    ) {
        let daylight = clamp01(time_system.daylight_strength());
        let eclipse_strength = clamp01(time_system.eclipse_strength());
        let sun_alpha = sun_alpha(daylight, eclipse_strength);
        let moon_alpha = moon_alpha(daylight);

        let right = crate::world::celestial::normalize(camera_right);
        let up = crate::world::celestial::normalize(camera_up);
        let sun_center = self.math.sun_center(time_system, eye_pos);
        let moon_center = self.math.moon_center(time_system, eye_pos);
        let view_projection = camera.view_projection(aspect_ratio).to_cols_array();

        unsafe {
            gl::UseProgram(self.program);
            gl::UniformMatrix4fv(
                self.view_projection_uniform,
                1,
                gl::FALSE,
                view_projection.as_ptr(),
            );
            gl::Uniform1i(self.sampler_uniform, 0);
            gl::Disable(gl::DEPTH_TEST);
            gl::DepthMask(gl::FALSE);
            gl::Disable(gl::CULL_FACE);
            gl::Enable(gl::BLEND);
            gl::BlendFunc(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindVertexArray(self.vertex_array);
            gl::BindBuffer(gl::ARRAY_BUFFER, self.vertex_buffer);
        }

        if sun_alpha > 0.01 {
            self.draw_quad(
                self.sun_texture.id(),
                sun_center,
                right,
                up,
                self.math.config().sun_quad_size,
                sun_alpha,
            );
        }
        if moon_alpha > 0.01 {
            self.draw_quad(
                self.moon_texture.id(),
                moon_center,
                right,
                up,
                self.math.config().moon_quad_size,
                moon_alpha,
            );
        }
        if eclipse_strength > 0.01 {
            self.draw_quad(
                self.eclipse_texture.id(),
                sun_center,
                right,
                up,
                self.math.config().eclipse_quad_size,
                eclipse_strength,
            );
        }

        unsafe {
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
            gl::BindVertexArray(0);
            gl::BindTexture(gl::TEXTURE_2D, 0);
            gl::DepthMask(gl::TRUE);
            gl::Enable(gl::DEPTH_TEST);
            gl::Enable(gl::CULL_FACE);
            gl::UseProgram(0);
        }
    }

    fn draw_quad(
        &self,
        texture_id: u32,
        center: [f32; 3],
        right: [f32; 3],
        up: [f32; 3],
        size: f32,
        alpha: f32,
    ) {
        let vertices = quad_vertices(center, right, up, size, alpha);
        if vertices.is_empty() {
            return;
        }
        unsafe {
            gl::BindTexture(gl::TEXTURE_2D, texture_id);
            gl::BufferData(
                gl::ARRAY_BUFFER,
                (vertices.len() * std::mem::size_of::<f32>()) as isize,
                vertices.as_ptr().cast(),
                gl::DYNAMIC_DRAW,
            );
            gl::DrawArrays(gl::TRIANGLES, 0, (vertices.len() / 12) as i32);
        }
    }
}

impl Drop for CelestialRenderer {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteBuffers(1, &self.vertex_buffer);
            gl::DeleteVertexArrays(1, &self.vertex_array);
            gl::DeleteProgram(self.program);
        }
    }
}

/// Nubes volumétricas y cirros con ray-marching, portadas de SmartCore.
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
}

impl CloudRenderer {
    /// Compila el shader de nubes usando los recursos del cielo.
    pub fn new(resources: Rc<SkyResources>) -> Result<Self, String> {
        let program = link_program(FULLSCREEN_VERTEX_SHADER, &cloud_fragment_source())?;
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
    ///
    /// `_cloud_color` y `_rain_strength` se conservan por compatibilidad con el
    /// renderer anterior; la iluminación sale de la atmósfera física y la
    /// cobertura ya se aplicó en [`CloudRenderer::update`].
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

        // `w` es la fuerza de erosión del ruido de detalle (0.5 en SmartCore).
        // Con 1.0 el término `+0.5 * strength` de la densidad abría nubes en
        // casi toda la columna y el cielo quedaba cubierto de más.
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
            CLOUD_EXTINCTION * 0.8, // Extinción ligeramente menor para nubes medias.
            MID_CLOUD_THICKNESS,
        ];
        let low_clouds = [
            LOW_CLOUD_ALTITUDE,
            self.state.low_coverage(),
            CLOUD_EXTINCTION * 1.2, // Extinción mayor para nubes bajas (más densas visualmente).
            LOW_CLOUD_THICKNESS,
        ];
        let storm_clouds = [
            (STORM_CLOUD_BASE + STORM_CLOUD_TOP) * 0.5,
            self.state.storm_coverage(),
            CLOUD_EXTINCTION * 2.0, // Muy densa.
            (STORM_CLOUD_TOP - STORM_CLOUD_BASE) * 0.5,
        ];

        unsafe {
            gl::UseProgram(self.program);
            gl::UniformMatrix4fv(
                self.inv_view_projection_uniform,
                1,
                gl::FALSE,
                inv_view_projection.to_cols_array().as_ptr(),
            );
            gl::UniformMatrix4fv(
                self.view_projection_uniform,
                1,
                gl::FALSE,
                view_projection.to_cols_array().as_ptr(),
            );
            gl::Uniform3fv(
                self.camera_position_uniform,
                1,
                camera_position.to_array().as_ptr(),
            );
            gl::Uniform3fv(
                self.light_direction_uniform,
                1,
                light_direction.to_array().as_ptr(),
            );
            gl::Uniform3fv(
                self.light_illuminance_uniform,
                1,
                light_illuminance.to_array().as_ptr(),
            );
            gl::Uniform3fv(
                self.night_ambient_uniform,
                1,
                night_ambient.to_array().as_ptr(),
            );
            gl::Uniform4fv(self.cloud_layer_uniform, 1, cloud_layer.as_ptr());
            gl::Uniform4fv(self.cloud_noise_uniform, 1, cloud_noise.as_ptr());
            gl::Uniform3fv(
                self.shape_drift_uniform,
                1,
                self.state.shape_drift().to_array().as_ptr(),
            );
            gl::Uniform3fv(
                self.detail_drift_uniform,
                1,
                self.state.detail_drift().to_array().as_ptr(),
            );
            gl::Uniform4fv(self.weather_uniform, 1, weather.as_ptr());
            gl::Uniform4fv(self.high_clouds_uniform, 1, high_clouds.as_ptr());
            gl::Uniform2fv(self.high_drift_uniform, 1, self.state.high_drift().as_ptr());
            gl::Uniform4fv(self.mid_clouds_uniform, 1, mid_clouds.as_ptr());
            gl::Uniform2fv(self.mid_drift_uniform, 1, self.state.mid_drift().as_ptr());
            gl::Uniform4fv(self.low_clouds_uniform, 1, low_clouds.as_ptr());
            gl::Uniform2fv(self.low_drift_uniform, 1, self.state.low_drift().as_ptr());
            gl::Uniform4fv(self.storm_clouds_uniform, 1, storm_clouds.as_ptr());
            // `uStormDrift` es vec3: pasarle un array de dos componentes con
            // `Uniform2fv` genera GL_INVALID_OPERATION.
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

            gl::Uniform1i(self.sky_view_uniform, 0);
            gl::Uniform1i(self.shape_noise_uniform, 1);
            gl::Uniform1i(self.detail_noise_uniform, 2);
            gl::Uniform1i(self.planar_noise_uniform, 3);
            gl::Uniform1i(self.weather_map_uniform, 4);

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
            gl::ActiveTexture(gl::TEXTURE0);

            gl::Disable(gl::CULL_FACE);
            gl::Enable(gl::BLEND);
            // El shader devuelve luz ya atenuada por la transmitancia
            // (alfa premultiplicado). Con `SRC_ALPHA` las nubes finas se
            // oscurecían dos veces y parecían velos grises.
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
            gl::UseProgram(0);
        }
    }
}

impl Drop for CloudRenderer {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteProgram(self.program);
        }
    }
}

fn uniform(program: u32, name: &str) -> i32 {
    let name = CString::new(name).expect("nombre de uniform válido");
    unsafe { gl::GetUniformLocation(program, name.as_ptr()) }
}

fn clamp01(value: f32) -> f32 {
    value.max(0.0).min(1.0)
}

/// Devuelve el viewport activo en píxeles.
fn current_viewport() -> (i32, i32) {
    let mut viewport = [0_i32; 4];
    unsafe {
        gl::GetIntegerv(gl::VIEWPORT, viewport.as_mut_ptr());
    }
    (viewport[2], viewport[3])
}

/// Crea una textura 3D RGBA16F vacía con filtrado lineal y wrap repetido.
unsafe fn create_volume_texture(size: i32) -> u32 {
    let mut texture = 0;
    unsafe {
        gl::GenTextures(1, &mut texture);
        gl::BindTexture(gl::TEXTURE_3D, texture);
        gl::TexParameteri(gl::TEXTURE_3D, gl::TEXTURE_MIN_FILTER, gl::LINEAR as i32);
        gl::TexParameteri(gl::TEXTURE_3D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as i32);
        gl::TexParameteri(gl::TEXTURE_3D, gl::TEXTURE_WRAP_S, gl::REPEAT as i32);
        gl::TexParameteri(gl::TEXTURE_3D, gl::TEXTURE_WRAP_T, gl::REPEAT as i32);
        gl::TexParameteri(gl::TEXTURE_3D, gl::TEXTURE_WRAP_R, gl::REPEAT as i32);
        gl::TexImage3D(
            gl::TEXTURE_3D,
            0,
            gl::RGBA16F as i32,
            size,
            size,
            size,
            0,
            gl::RGBA,
            gl::FLOAT,
            std::ptr::null(),
        );
        gl::BindTexture(gl::TEXTURE_3D, 0);
    }
    texture
}

/// Crea una textura 2D RGBA16F cuadrada.
unsafe fn create_flat_texture(size: i32) -> u32 {
    unsafe { create_flat_sized_texture(size, size) }
}

/// Crea una textura 2D RGBA16F del tamaño indicado.
unsafe fn create_flat_sized_texture(width: i32, height: i32) -> u32 {
    let mut texture = 0;
    unsafe {
        gl::GenTextures(1, &mut texture);
        gl::BindTexture(gl::TEXTURE_2D, texture);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::REPEAT as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::REPEAT as i32);
        gl::TexImage2D(
            gl::TEXTURE_2D,
            0,
            gl::RGBA16F as i32,
            width,
            height,
            0,
            gl::RGBA,
            gl::FLOAT,
            std::ptr::null(),
        );
        gl::BindTexture(gl::TEXTURE_2D, 0);
    }
    texture
}

/// Genera una textura 3D capa a capa con un shader de pantalla completa.
fn generate_volume(
    resources: &SkyResources,
    texture: u32,
    size: i32,
    fragment_source: String,
) -> Result<(), String> {
    let program = link_program(FULLSCREEN_VERTEX_SHADER, &fragment_source)?;
    let layer_uniform = uniform(program, "uLayer");
    let size_uniform = uniform(program, "uSize");

    unsafe {
        let (previous_width, previous_height) = current_viewport();
        gl::BindFramebuffer(gl::FRAMEBUFFER, resources.framebuffer);
        gl::DrawBuffer(gl::COLOR_ATTACHMENT0);
        gl::Viewport(0, 0, size, size);
        gl::Disable(gl::DEPTH_TEST);
        gl::Disable(gl::CULL_FACE);
        gl::Disable(gl::BLEND);
        gl::DepthMask(gl::FALSE);

        gl::UseProgram(program);
        gl::Uniform1f(size_uniform, size as f32);
        gl::BindVertexArray(resources.fullscreen_vao);

        for layer in 0..size {
            gl::FramebufferTextureLayer(gl::FRAMEBUFFER, gl::COLOR_ATTACHMENT0, texture, 0, layer);
            let status = gl::CheckFramebufferStatus(gl::FRAMEBUFFER);
            if status != gl::FRAMEBUFFER_COMPLETE {
                gl::BindVertexArray(0);
                gl::UseProgram(0);
                gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
                gl::Viewport(0, 0, previous_width, previous_height);
                gl::DepthMask(gl::TRUE);
                gl::DeleteProgram(program);
                return Err(format!(
                    "framebuffer incompleto al generar ruido 3D (0x{status:x})"
                ));
            }
            gl::Uniform1f(layer_uniform, layer as f32);
            gl::DrawArrays(gl::TRIANGLES, 0, 3);
        }

        gl::BindVertexArray(0);
        gl::UseProgram(0);
        gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
        gl::Viewport(0, 0, previous_width, previous_height);
        gl::DepthMask(gl::TRUE);
        gl::DeleteProgram(program);
    }
    Ok(())
}

/// Genera una textura 2D con un shader de pantalla completa.
fn generate_flat(
    resources: &SkyResources,
    texture: u32,
    size: i32,
    fragment_source: String,
) -> Result<(), String> {
    let program = link_program(FULLSCREEN_VERTEX_SHADER, &fragment_source)?;
    let size_uniform = uniform(program, "uSize");
    unsafe {
        let (previous_width, previous_height) = current_viewport();
        gl::BindFramebuffer(gl::FRAMEBUFFER, resources.framebuffer);
        gl::FramebufferTexture2D(
            gl::FRAMEBUFFER,
            gl::COLOR_ATTACHMENT0,
            gl::TEXTURE_2D,
            texture,
            0,
        );
        gl::DrawBuffer(gl::COLOR_ATTACHMENT0);
        gl::Viewport(0, 0, size, size);
        let status = gl::CheckFramebufferStatus(gl::FRAMEBUFFER);
        if status != gl::FRAMEBUFFER_COMPLETE {
            gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
            gl::Viewport(0, 0, previous_width, previous_height);
            gl::DeleteProgram(program);
            return Err(format!(
                "framebuffer incompleto al generar ruido 2D (0x{status:x})"
            ));
        }

        gl::Disable(gl::DEPTH_TEST);
        gl::Disable(gl::CULL_FACE);
        gl::Disable(gl::BLEND);
        gl::DepthMask(gl::FALSE);

        gl::UseProgram(program);
        gl::Uniform1f(size_uniform, size as f32);
        gl::BindVertexArray(resources.fullscreen_vao);
        gl::DrawArrays(gl::TRIANGLES, 0, 3);

        gl::BindVertexArray(0);
        gl::UseProgram(0);
        gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
        gl::Viewport(0, 0, previous_width, previous_height);
        gl::DepthMask(gl::TRUE);
        gl::DeleteProgram(program);
    }
    Ok(())
}
