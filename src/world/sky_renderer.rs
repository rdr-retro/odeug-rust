//! Pases GPU del cielo: fondo atmosférico, sol/luna/eclipse y nubes.
//!
//! El orden y el estado OpenGL replican `Odeug.renderSkyBackdrop`,
//! `CelestialRenderer.renderCelestialBodies` y `CloudManager.render`:
//!
//! 1. El fondo se dibuja en NDC, sin blending, sin culling y sin depth test.
//! 2. Los cuerpos celestes usan blending alfa, sin depth test ni culling y sin
//!    escribir profundidad.
//! 3. Las nubes planas usan el shader procedural (`uUseTexture == 3`) con
//!    blending y sin escribir profundidad; las 3D usan color sólido
//!    (`uUseTexture == 0`), sin blending y escribiendo profundidad.
//!
//! Las texturas y los buffers se liberan en [`Drop`], por lo que estos tipos
//! deben destruirse antes que el contexto OpenGL del [`Engine`].
//!
//! [`Engine`]: crate::engine::Engine

use std::ffi::CString;

use crate::camera::Camera;
use crate::time::TimeSystem;
use crate::world::celestial::{
    CelestialConfig, CelestialMath, moon_alpha, quad_vertices, sun_alpha,
};
use crate::world::clouds::{
    CLOUD_FRAGMENT_SHADER, CLOUD_VERTEX_SHADER, CloudState, cloud_screen_quad_vertices,
};
use crate::world::renderer::link_program;
use crate::world::texture::Texture2D;
use glam::Vec3;

const SKY_VERTEX_SHADER: &str = r#"#version 330 core
layout (location = 0) in vec3 aPosition;
layout (location = 1) in vec4 aColor;
out vec4 vColor;
void main() {
    vColor = aColor;
    gl_Position = vec4(aPosition, 1.0);
}
"#;

const SKY_FRAGMENT_SHADER: &str = r#"#version 330 core
in vec4 vColor;
out vec4 FragColor;
void main() {
    FragColor = vColor;
}
"#;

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

/// Dibuja la rejilla de 48×24 que genera `Odeug.renderSkyBackdrop`.
pub struct SkyRenderer {
    program: u32,
    vertex_array: u32,
    vertex_buffer: u32,
}

impl SkyRenderer {
    pub fn new() -> Result<Self, String> {
        let program = link_program(SKY_VERTEX_SHADER, SKY_FRAGMENT_SHADER)?;
        let (mut vertex_array, mut vertex_buffer) = (0, 0);
        unsafe {
            gl::GenVertexArrays(1, &mut vertex_array);
            gl::GenBuffers(1, &mut vertex_buffer);
            gl::BindVertexArray(vertex_array);
            gl::BindBuffer(gl::ARRAY_BUFFER, vertex_buffer);
            let stride = (12 * std::mem::size_of::<f32>()) as i32;
            for (location, size, offset) in [(0, 3, 0), (1, 4, 3)] {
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
        })
    }

    /// Sube y dibuja los vértices en coordenadas de pantalla.
    ///
    /// Deja el blending desactivado, el culling activo y el depth test activo,
    /// igual que el final de `renderSkyBackdrop`.
    pub fn render(&self, vertices: &[f32]) {
        if vertices.is_empty() {
            return;
        }
        unsafe {
            gl::UseProgram(self.program);
            gl::Disable(gl::BLEND);
            gl::Disable(gl::CULL_FACE);
            gl::Disable(gl::DEPTH_TEST);
            gl::DepthMask(gl::FALSE);
            gl::BindVertexArray(self.vertex_array);
            gl::BindBuffer(gl::ARRAY_BUFFER, self.vertex_buffer);
            gl::BufferData(
                gl::ARRAY_BUFFER,
                (vertices.len() * std::mem::size_of::<f32>()) as isize,
                vertices.as_ptr().cast(),
                gl::DYNAMIC_DRAW,
            );
            gl::DrawArrays(gl::TRIANGLES, 0, (vertices.len() / 12) as i32);
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
            gl::BindVertexArray(0);
            gl::DepthMask(gl::TRUE);
            gl::Enable(gl::DEPTH_TEST);
            gl::Enable(gl::CULL_FACE);
            gl::UseProgram(0);
        }
    }
}

impl Drop for SkyRenderer {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteBuffers(1, &self.vertex_buffer);
            gl::DeleteVertexArrays(1, &self.vertex_array);
            gl::DeleteProgram(self.program);
        }
    }
}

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

/// Nubes volumétricas estilo PS2 con ray-marching.
pub struct CloudRenderer {
    program: u32,
    vertex_array: u32,
    vertex_buffer: u32,
    inv_view_projection_uniform: i32,
    camera_pos_uniform: i32,
    sun_dir_uniform: i32,
    moon_dir_uniform: i32,
    time_uniform: i32,
    coverage_uniform: i32,
    daylight_uniform: i32,
    cloud_color_uniform: i32,
    ambient_color_uniform: i32,
    cloud_base_height_uniform: i32,
    cloud_layer_thickness_uniform: i32,
    view_projection_uniform: i32,
    state: CloudState,
}

impl CloudRenderer {
    pub fn new() -> Result<Self, String> {
        let program = link_program(CLOUD_VERTEX_SHADER, CLOUD_FRAGMENT_SHADER)?;
        let inv_view_projection_uniform = uniform(program, "uInvViewProjection");
        let camera_pos_uniform = uniform(program, "uCameraPos");
        let sun_dir_uniform = uniform(program, "uSunDir");
        let moon_dir_uniform = uniform(program, "uMoonDir");
        let time_uniform = uniform(program, "uTime");
        let coverage_uniform = uniform(program, "uCoverage");
        let daylight_uniform = uniform(program, "uDaylight");
        let cloud_color_uniform = uniform(program, "uCloudColor");
        let ambient_color_uniform = uniform(program, "uAmbientColor");
        let cloud_base_height_uniform = uniform(program, "uCloudBaseHeight");
        let cloud_layer_thickness_uniform = uniform(program, "uCloudLayerThickness");
        let view_projection_uniform = uniform(program, "uViewProjection");
        let (mut vertex_array, mut vertex_buffer) = (0, 0);
        unsafe {
            gl::GenVertexArrays(1, &mut vertex_array);
            gl::GenBuffers(1, &mut vertex_buffer);
            gl::BindVertexArray(vertex_array);
            gl::BindBuffer(gl::ARRAY_BUFFER, vertex_buffer);
            let vertices = cloud_screen_quad_vertices();
            gl::BufferData(
                gl::ARRAY_BUFFER,
                (vertices.len() * std::mem::size_of::<f32>()) as isize,
                vertices.as_ptr().cast(),
                gl::STATIC_DRAW,
            );
            let stride = (6 * std::mem::size_of::<f32>()) as i32;
            gl::VertexAttribPointer(0, 3, gl::FLOAT, gl::FALSE, stride, std::ptr::null());
            gl::EnableVertexAttribArray(0);
            gl::VertexAttribPointer(1, 2, gl::FLOAT, gl::FALSE, stride, (3 * 4) as *const _);
            gl::EnableVertexAttribArray(1);
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
            gl::BindVertexArray(0);
        }
        Ok(Self {
            program,
            vertex_array,
            vertex_buffer,
            inv_view_projection_uniform,
            camera_pos_uniform,
            sun_dir_uniform,
            moon_dir_uniform,
            time_uniform,
            coverage_uniform,
            daylight_uniform,
            cloud_color_uniform,
            ambient_color_uniform,
            cloud_base_height_uniform,
            cloud_layer_thickness_uniform,
            view_projection_uniform,
            state: CloudState::new(),
        })
    }

    pub fn update(&mut self, dt: f32, rain_strength: f32) {
        self.state.update(dt, rain_strength);
    }

    pub fn render(
        &mut self,
        camera: &Camera,
        aspect_ratio: f32,
        cloud_color: [f32; 3],
        _rain_strength: f32,
        time_system: &TimeSystem,
    ) {
        let view_projection = camera.view_projection(aspect_ratio);
        let inv_view_projection = view_projection.inverse();
        let camera_pos = camera.position().to_array();

        // Direcciones del sol y luna (desde CelestialMath)
        let daylight = clamp01(time_system.daylight_strength());
        let math = CelestialMath::new(CelestialConfig::odeug());
        let sun_pos = math.sun_center(time_system, camera_pos);
        let moon_pos = math.moon_center(time_system, camera_pos);
        let sun_dir = Vec3::from(sun_pos).normalize().to_array();
        let moon_dir = Vec3::from(moon_pos).normalize().to_array();

        // Color ambiente basado en hora del día
        let ambient = [
            0.3 + 0.4 * daylight,
            0.3 + 0.35 * daylight,
            0.4 + 0.3 * daylight,
        ];

        unsafe {
            gl::UseProgram(self.program);
            gl::UniformMatrix4fv(
                self.inv_view_projection_uniform,
                1,
                gl::FALSE,
                inv_view_projection.to_cols_array().as_ptr(),
            );
            gl::Uniform3fv(self.camera_pos_uniform, 1, camera_pos.as_ptr());
            gl::Uniform3fv(self.sun_dir_uniform, 1, sun_dir.as_ptr());
            gl::Uniform3fv(self.moon_dir_uniform, 1, moon_dir.as_ptr());
            gl::Uniform1f(self.time_uniform, self.state.time());
            gl::Uniform1f(self.coverage_uniform, self.state.coverage());
            gl::Uniform1f(self.daylight_uniform, daylight);
            gl::Uniform3fv(self.cloud_color_uniform, 1, cloud_color.as_ptr());
            gl::Uniform3fv(self.ambient_color_uniform, 1, ambient.as_ptr());
            gl::Uniform1f(self.cloud_base_height_uniform, 120.0);
            gl::Uniform1f(self.cloud_layer_thickness_uniform, 40.0);
            gl::UniformMatrix4fv(
                self.view_projection_uniform,
                1,
                gl::FALSE,
                view_projection.to_cols_array().as_ptr(),
            );

            gl::Disable(gl::CULL_FACE);
            gl::Enable(gl::BLEND);
            gl::BlendFunc(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
            gl::Enable(gl::DEPTH_TEST);
            gl::DepthMask(gl::FALSE);

            gl::BindVertexArray(self.vertex_array);
            gl::DrawArrays(gl::TRIANGLES, 0, 6);

            gl::DepthMask(gl::TRUE);
            gl::Disable(gl::DEPTH_TEST);
            gl::Disable(gl::BLEND);
            gl::Enable(gl::CULL_FACE);
            gl::BindVertexArray(0);
            gl::UseProgram(0);
        }
    }
}

impl Drop for CloudRenderer {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteBuffers(1, &self.vertex_buffer);
            gl::DeleteVertexArrays(1, &self.vertex_array);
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
