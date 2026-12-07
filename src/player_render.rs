//! Modelo 3D del jugador y sus animaciones, portado de `player.render.PlayerModel`.

use std::ffi::CString;

use glam::{EulerRot, Mat4, Vec3, Vec4};

use crate::{camera::Camera, player::Player, world::texture::Texture2D};

const PIXEL: f32 = 1.8 / 32.0;
const TEXTURE_SIZE: f32 = 64.0;

const VERTEX_SHADER: &str = r#"#version 330 core
layout(location = 0) in vec3 aPosition;
layout(location = 1) in vec2 aUv;
uniform mat4 uViewProjection;
out vec2 vUv;
void main() {
    vUv = aUv;
    gl_Position = uViewProjection * vec4(aPosition, 1.0);
}
"#;

const FRAGMENT_SHADER: &str = r#"#version 330 core
in vec2 vUv;
uniform sampler2D uTexture;
out vec4 FragColor;
void main() {
    vec4 texel = texture(uTexture, vUv);
    if (texel.a < 0.1) discard;
    FragColor = texel;
}
"#;

#[derive(Clone, Copy)]
struct Part {
    dimensions: Vec3,
    base_pivot: Vec3,
    pivot: Vec3,
    base_offset: Vec3,
    offset: Vec3,
    rotation: Vec3,
    uv: [f32; 2],
}

impl Part {
    fn new(dimensions: [f32; 3], pivot: [f32; 3], offset: [f32; 3], uv: [f32; 2]) -> Self {
        let scale = Vec3::splat(PIXEL);
        let dimensions = Vec3::from_array(dimensions) * scale;
        let base_pivot = Vec3::from_array(pivot) * scale;
        let base_offset = Vec3::from_array(offset) * scale;
        Self {
            dimensions,
            base_pivot,
            pivot: base_pivot,
            base_offset,
            offset: base_offset,
            rotation: Vec3::ZERO,
            uv,
        }
    }

    fn reset(&mut self) {
        self.pivot = self.base_pivot;
        self.offset = self.base_offset;
        self.rotation = Vec3::ZERO;
    }

    fn append(&self, out: &mut Vec<f32>, world: Mat4) {
        let transform = world
            * Mat4::from_translation(self.pivot)
            * Mat4::from_euler(
                EulerRot::XYZ,
                self.rotation.x,
                self.rotation.y,
                self.rotation.z,
            )
            * Mat4::from_translation(self.offset);
        let half = self.dimensions * 0.5;
        let x = half.x;
        let y = half.y;
        let z = half.z;
        let [u, v] = self.uv;
        let width = self.dimensions.x / PIXEL;
        let height = self.dimensions.y / PIXEL;
        let depth = self.dimensions.z / PIXEL;
        let s = 1.0 / TEXTURE_SIZE;
        let uv = |u0: f32, v0: f32| [u0 * s, v0 * s];

        let mut quad = |a: Vec3, b: Vec3, c: Vec3, d: Vec3, uv0: [f32; 2], uv1: [f32; 2]| {
            let vertices = [
                (a, uv0),
                (d, [uv0[0], uv1[1]]),
                (c, uv1),
                (a, uv0),
                (c, uv1),
                (b, [uv1[0], uv0[1]]),
            ];
            for (position, texcoord) in vertices {
                let transformed = transform * Vec4::new(position.x, position.y, position.z, 1.0);
                out.extend_from_slice(&[
                    transformed.x,
                    transformed.y,
                    transformed.z,
                    texcoord[0],
                    texcoord[1],
                ]);
            }
        };

        // Same 64x64 skin layout and face order as PlayerModel.Part.addVertices.
        quad(
            Vec3::new(-x, y, z),
            Vec3::new(x, y, z),
            Vec3::new(x, -y, z),
            Vec3::new(-x, -y, z),
            uv(u + depth, v + depth),
            uv(u + depth + width, v + depth + height),
        );
        quad(
            Vec3::new(x, y, -z),
            Vec3::new(-x, y, -z),
            Vec3::new(-x, -y, -z),
            Vec3::new(x, -y, -z),
            uv(u + depth * 2.0 + width, v + depth),
            uv(u + depth * 2.0 + width * 2.0, v + depth + height),
        );
        quad(
            Vec3::new(-x, y, -z),
            Vec3::new(x, y, -z),
            Vec3::new(x, y, z),
            Vec3::new(-x, y, z),
            uv(u + depth, v),
            uv(u + depth + width, v + depth),
        );
        quad(
            Vec3::new(-x, -y, z),
            Vec3::new(x, -y, z),
            Vec3::new(x, -y, -z),
            Vec3::new(-x, -y, -z),
            uv(u + depth + width, v),
            uv(u + depth + width * 2.0, v + depth),
        );
        quad(
            Vec3::new(x, y, z),
            Vec3::new(x, y, -z),
            Vec3::new(x, -y, -z),
            Vec3::new(x, -y, z),
            uv(u, v + depth),
            uv(u + depth, v + depth + height),
        );
        quad(
            Vec3::new(-x, y, -z),
            Vec3::new(-x, y, z),
            Vec3::new(-x, -y, z),
            Vec3::new(-x, -y, -z),
            uv(u + depth + width, v + depth),
            uv(u + depth * 2.0 + width, v + depth + height),
        );
    }
}

pub struct PlayerRenderer {
    program: u32,
    vertex_array: u32,
    vertex_buffer: u32,
    view_projection_uniform: i32,
    texture_uniform: i32,
    texture: Texture2D,
}

impl PlayerRenderer {
    pub fn new() -> Result<Self, String> {
        let program = link_program(VERTEX_SHADER, FRAGMENT_SHADER)?;
        let view_projection_uniform = unsafe {
            gl::GetUniformLocation(program, CString::new("uViewProjection").unwrap().as_ptr())
        };
        let texture_uniform =
            unsafe { gl::GetUniformLocation(program, CString::new("uTexture").unwrap().as_ptr()) };
        let mut vertex_array = 0;
        let mut vertex_buffer = 0;
        unsafe {
            gl::GenVertexArrays(1, &mut vertex_array);
            gl::GenBuffers(1, &mut vertex_buffer);
            gl::BindVertexArray(vertex_array);
            gl::BindBuffer(gl::ARRAY_BUFFER, vertex_buffer);
            let stride = (5 * std::mem::size_of::<f32>()) as i32;
            gl::VertexAttribPointer(0, 3, gl::FLOAT, gl::FALSE, stride, std::ptr::null());
            gl::EnableVertexAttribArray(0);
            gl::VertexAttribPointer(
                1,
                2,
                gl::FLOAT,
                gl::FALSE,
                stride,
                (3 * std::mem::size_of::<f32>()) as *const _,
            );
            gl::EnableVertexAttribArray(1);
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
            gl::BindVertexArray(0);
        }
        Ok(Self {
            program,
            vertex_array,
            vertex_buffer,
            view_projection_uniform,
            texture_uniform,
            texture: Texture2D::load("player.png", false, false)?,
        })
    }

    pub fn render_third_person(
        &self,
        camera: &Camera,
        aspect_ratio: f32,
        player: &Player,
        partial: f32,
    ) {
        let mut parts = [
            Part::new(
                [8.0, 8.0, 8.0],
                [0.0, 24.0, 0.0],
                [0.0, 4.0, 0.0],
                [0.0, 0.0],
            ),
            Part::new(
                [8.0, 12.0, 4.0],
                [0.0, 24.0, 0.0],
                [0.0, -6.0, 0.0],
                [16.0, 16.0],
            ),
            Part::new(
                [4.0, 12.0, 4.0],
                [5.0, 22.0, 0.0],
                [1.0, -4.0, 0.0],
                [40.0, 16.0],
            ),
            Part::new(
                [4.0, 12.0, 4.0],
                [-5.0, 22.0, 0.0],
                [-1.0, -4.0, 0.0],
                [32.0, 48.0],
            ),
            Part::new(
                [4.0, 12.0, 4.0],
                [1.9, 12.0, 0.0],
                [0.0, -6.0, 0.0],
                [0.0, 16.0],
            ),
            Part::new(
                [4.0, 12.0, 4.0],
                [-1.9, 12.0, 0.0],
                [0.0, -6.0, 0.0],
                [16.0, 48.0],
            ),
        ];
        for part in &mut parts {
            part.reset();
        }

        let walk_time = player.walk_anim_time(partial);
        let walk_speed = player.walk_anim_speed(partial);
        parts[2].rotation.x = (walk_time * 0.6662).cos() * 2.0 * walk_speed * 0.5;
        parts[3].rotation.x =
            (walk_time * 0.6662 + std::f32::consts::PI).cos() * 2.0 * walk_speed * 0.5;
        parts[4].rotation.x = (walk_time * 0.6662 + std::f32::consts::PI).cos() * 1.4 * walk_speed;
        parts[5].rotation.x = (walk_time * 0.6662).cos() * 1.4 * walk_speed;

        let attack = player.attack_anim(partial);
        if attack > 0.0 {
            let body_y = (attack.sqrt() * std::f32::consts::PI * 2.0).sin() * 0.2;
            parts[1].rotation.y = body_y;
            parts[2].rotation.y += body_y;
            parts[3].rotation.y += body_y;
            parts[3].rotation.x += body_y;
            let mut swing = 1.0 - attack;
            swing *= swing;
            swing *= swing;
            swing = 1.0 - swing;
            let aa = (swing * std::f32::consts::PI).sin();
            let bb = (attack * std::f32::consts::PI).sin()
                * (0.7 - player.pitch_degrees().to_radians())
                * 0.75;
            parts[2].rotation.x -= aa * 1.2 + bb;
            parts[2].rotation.y += body_y * 2.0;
            parts[2].rotation.z = (attack * std::f32::consts::PI).sin() * -0.4;
        }

        if player.is_sneaking() {
            let crouch_angle = 0.5;
            parts[1].rotation.x = crouch_angle;
            parts[2].rotation.x += 0.4;
            parts[3].rotation.x += 0.4;
            let hip_y = 12.0 * PIXEL;
            for index in [0_usize, 2, 3] {
                let part = &mut parts[index];
                let rel_y = part.base_pivot.y - hip_y;
                let rel_z = part.base_pivot.z;
                let (sin, cos) = crouch_angle.sin_cos();
                part.pivot.y = hip_y + rel_y * cos - rel_z * sin;
                part.pivot.z = rel_y * sin + rel_z * cos;
            }
            parts[4].pivot.y += 3.0 * PIXEL;
            parts[5].pivot.y += 3.0 * PIXEL;
            parts[4].pivot.z += 2.5 * PIXEL;
            parts[5].pivot.z += 2.5 * PIXEL;
        }

        let position = player.render_position(partial);
        let world = Mat4::from_translation(position)
            * Mat4::from_rotation_y((-player.yaw_degrees() + 90.0).to_radians());
        let mut vertices = Vec::with_capacity(6 * 6 * 5 * 6);
        for part in parts {
            part.append(&mut vertices, world);
        }

        unsafe {
            gl::UseProgram(self.program);
            let view_projection = camera.view_projection(aspect_ratio).to_cols_array();
            gl::UniformMatrix4fv(
                self.view_projection_uniform,
                1,
                gl::FALSE,
                view_projection.as_ptr(),
            );
            gl::Uniform1i(self.texture_uniform, 0);
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, self.texture.id());
            gl::BindVertexArray(self.vertex_array);
            gl::BindBuffer(gl::ARRAY_BUFFER, self.vertex_buffer);
            gl::BufferData(
                gl::ARRAY_BUFFER,
                (vertices.len() * std::mem::size_of::<f32>()) as isize,
                vertices.as_ptr().cast(),
                gl::DYNAMIC_DRAW,
            );
            gl::Enable(gl::DEPTH_TEST);
            gl::Disable(gl::CULL_FACE);
            gl::Disable(gl::BLEND);
            gl::DrawArrays(gl::TRIANGLES, 0, (vertices.len() / 5) as i32);
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
            gl::BindVertexArray(0);
            gl::BindTexture(gl::TEXTURE_2D, 0);
            gl::UseProgram(0);
        }
    }
}

impl Drop for PlayerRenderer {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteBuffers(1, &self.vertex_buffer);
            gl::DeleteVertexArrays(1, &self.vertex_array);
            gl::DeleteProgram(self.program);
        }
    }
}

fn link_program(vertex_source: &str, fragment_source: &str) -> Result<u32, String> {
    unsafe {
        let vertex = compile_shader(vertex_source, gl::VERTEX_SHADER)?;
        let fragment = compile_shader(fragment_source, gl::FRAGMENT_SHADER)?;
        let program = gl::CreateProgram();
        gl::AttachShader(program, vertex);
        gl::AttachShader(program, fragment);
        gl::LinkProgram(program);
        gl::DeleteShader(vertex);
        gl::DeleteShader(fragment);
        let mut success = 0;
        gl::GetProgramiv(program, gl::LINK_STATUS, &mut success);
        if success == 0 {
            let mut length = 0;
            gl::GetProgramiv(program, gl::INFO_LOG_LENGTH, &mut length);
            let mut buffer = vec![0_u8; length.max(1) as usize];
            gl::GetProgramInfoLog(
                program,
                length,
                std::ptr::null_mut(),
                buffer.as_mut_ptr().cast(),
            );
            gl::DeleteProgram(program);
            return Err(String::from_utf8_lossy(&buffer)
                .trim_end_matches('\0')
                .to_owned());
        }
        Ok(program)
    }
}

fn compile_shader(source: &str, kind: u32) -> Result<u32, String> {
    unsafe {
        let shader = gl::CreateShader(kind);
        let source = CString::new(source).map_err(|error| error.to_string())?;
        gl::ShaderSource(shader, 1, &source.as_ptr(), std::ptr::null());
        gl::CompileShader(shader);
        let mut success = 0;
        gl::GetShaderiv(shader, gl::COMPILE_STATUS, &mut success);
        if success == 0 {
            let mut length = 0;
            gl::GetShaderiv(shader, gl::INFO_LOG_LENGTH, &mut length);
            let mut buffer = vec![0_u8; length.max(1) as usize];
            gl::GetShaderInfoLog(
                shader,
                length,
                std::ptr::null_mut(),
                buffer.as_mut_ptr().cast(),
            );
            gl::DeleteShader(shader);
            return Err(String::from_utf8_lossy(&buffer)
                .trim_end_matches('\0')
                .to_owned());
        }
        Ok(shader)
    }
}
