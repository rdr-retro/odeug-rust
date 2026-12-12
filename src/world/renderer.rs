use std::ffi::{CStr, CString};
use std::ptr;
use std::rc::Rc;

use crate::camera::Camera;
use crate::world::atmosphere::WorldAtmosphere;
use crate::world::chunk::VoxelChunk;
use crate::world::clouds::{CLOUD_BASE_HEIGHT, CLOUD_TOP_HEIGHT};
use crate::world::texture_atlas::{TextureAtlas, TextureRegion};

const VERTEX_SHADER: &str = r#"#version 330 core
layout (location = 0) in vec3 aPosition;
layout (location = 1) in vec4 aColor;
layout (location = 2) in vec2 aUv;
layout (location = 3) in float aMaterial;
layout (location = 4) in float aSkyLight;
layout (location = 5) in float aBlockLight;
uniform mat4 uViewProjection;
out vec4 vColor;
// `centroid` y `flat` replican `OdeugShaderSources.buildVertexShaderSource`.
// Sin `centroid`, con MSAA el UV interpolado en el borde de un triángulo puede
// salirse del tile del atlas y muestrear el tile vecino, dibujando una rejilla
// de líneas sobre el terreno en cada borde de bloque.
centroid out vec2 vUv;
flat out float vMaterial;
out vec3 vWorldPos;
void main() {
    vColor = aColor;
    vUv = aUv;
    vMaterial = aMaterial;
    vWorldPos = aPosition;
    gl_Position = uViewProjection * vec4(aPosition, 1.0);
}
"#;

const FRAGMENT_SHADER: &str = r#"#version 330 core
in vec4 vColor;
centroid in vec2 vUv;
flat in float vMaterial;
in vec3 vWorldPos;
uniform sampler2D uAtlas;
uniform int uCutout;
uniform float uTime;
uniform vec3 uCameraPos;
uniform vec3 uFogColor;
uniform vec3 uSkyLightColor;
uniform float uFogStrength;
uniform float uRenderDistanceChunks;
uniform vec4 uFireFrames[12];
uniform vec4 uWaterFrames[5];
uniform vec4 uLavaFrames[5];
// Cloud shadow uniforms.
uniform float uCloudShadowStrength;
uniform vec3 uCloudLightDir;
uniform vec3 uCloudLightColor;
uniform float uCloudBaseHeight;
uniform float uCloudTopHeight;
uniform float uCloudCoverage;
uniform sampler2D uCloudShadowMap;
out vec4 FragColor;

// Sample cloud shadow at world position.
float sampleCloudShadow(vec3 worldPos) {
    if (uCloudCoverage <= 0.01 || uCloudShadowStrength <= 0.0) return 1.0;

    // Project position along light direction to cloud layer.
    float cloudHeight = mix(uCloudBaseHeight, uCloudTopHeight, 0.5);
    float t = (cloudHeight - worldPos.y) / uCloudLightDir.y;
    if (t <= 0.0) return 1.0; // Light from below or level.

    vec3 cloudPos = worldPos + uCloudLightDir * t;
    // Simple 2D shadow map lookup (could be enhanced with 3D texture).
    vec2 shadowUv = cloudPos.xz * 0.001 + 0.5; // Scale for world size.
    float shadow = texture(uCloudShadowMap, shadowUv).r;
    return mix(1.0, 0.3, shadow * uCloudShadowStrength);
}

void main() {
    vec4 texel;
    float blockType = abs(vMaterial);
    bool waterBottom = vMaterial < 0.0 && blockType > 5.5 && blockType < 15.5;
    if (vMaterial > 50.5 && vMaterial < 51.5) {
        float animation = mod(uTime * 20.0, 12.0);
        int frameA = int(floor(animation));
        int frameB = (frameA + 1) % 12;
        vec4 base = uFireFrames[0];
        vec2 localUv = clamp((vUv - base.xy) / max(base.zw - base.xy, vec2(0.000001)), vec2(0.001), vec2(0.999));
        vec4 uvA = uFireFrames[frameA];
        vec4 uvB = uFireFrames[frameB];
        vec4 colorA = texture(uAtlas, uvA.xy + localUv * (uvA.zw - uvA.xy));
        vec4 colorB = texture(uAtlas, uvB.xy + localUv * (uvB.zw - uvB.xy));
        texel = mix(colorA, colorB, fract(animation)) * vColor;
    } else if (blockType > 5.5 && blockType < 25.5 && !waterBottom) {
        bool water = blockType < 15.5;
        int frame = int(floor(uTime * 3.0)) % 5;
        vec4 base = water ? uWaterFrames[0] : uLavaFrames[0];
        vec4 selected = water ? uWaterFrames[frame] : uLavaFrames[frame];
        vec2 localUv = clamp((vUv - base.xy) / max(base.zw - base.xy, vec2(0.000001)), vec2(0.001), vec2(0.999));
        texel = texture(uAtlas, selected.xy + localUv * (selected.zw - selected.xy)) * vColor;
    } else {
        texel = texture(uAtlas, vUv) * vColor;
    }
    if (waterBottom) {
        texel = vec4(vec3(0.16, 0.40, 0.88) * vColor.rgb, 0.66 * vColor.a);
    } else if (blockType > 5.5 && blockType < 15.5) {
        float alphaPattern = clamp((texel.a - 0.50) * 9.0, 0.0, 1.0);
        float luminance = dot(texel.rgb, vec3(0.2126, 0.7152, 0.0722));
        float detail = clamp((luminance - 0.18) * 2.8 + alphaPattern * 0.55, 0.0, 1.0);
        texel.rgb = mix(vec3(0.08, 0.28, 0.78), vec3(0.24, 0.54, 0.98), detail) * vColor.rgb;
        texel.a = clamp(0.42 + alphaPattern * 0.26, 0.0, 0.78) * vColor.a;
    }
    if (uCutout != 0) {
        // Java usa uAlphaCutoff = 0.5f en el pase cutout y normaliza el alfa.
        if (texel.a < 0.5) discard;
        texel.a = 1.0;
    } else if (texel.a <= 0.01) {
        // En el pase translúcido Java también descarta píxeles sin alfa.
        discard;
    }
    // Misma niebla de horizonte y distancia de OdeugShaderSources.java.
    float chunkRadius = (uRenderDistanceChunks + 0.5) * 16.0;
    float horizonDist = distance(vWorldPos.xz, uCameraPos.xz);
    float fadeStart = max(12.0, chunkRadius * 0.62);
    float fadeEnd = max(fadeStart + 1.0, chunkRadius * 0.98);
    float horizonFade = smoothstep(fadeStart, fadeEnd, horizonDist);
    float heightDelta = abs(vWorldPos.y - uCameraPos.y);
    float horizonMask = 1.0 - smoothstep(20.0, 150.0, heightDelta);
    float fogBlend = horizonFade * (0.35 + 0.65 * horizonMask);
    float distToCam = distance(vWorldPos, uCameraPos);
    float fogDensity = mix(0.0020, 0.0600, uFogStrength);
    float fogFactor = clamp(1.0 - exp(-distToCam * fogDensity), 0.0, 0.98);
    fogBlend = max(fogBlend, fogFactor);

    // Apply cloud shadows.
    float cloudShadow = sampleCloudShadow(vWorldPos);
    texel.rgb *= uSkyLightColor * cloudShadow;
    texel.rgb = mix(texel.rgb, uFogColor, clamp(fogBlend, 0.0, 0.98));
    FragColor = texel;
}
"#;

/// Programa GLSL compartido por todas las mallas de chunks.
///
/// Java enlaza el shader una vez para todo el mundo. El renderer Rust creaba
/// anteriormente un programa por chunk, lo que multiplicaba el coste de
/// compilación al cargar un volumen procedural; este `Rc` conserva las mismas
/// localizaciones de uniforms y libera el programa cuando cae la última malla.
pub struct ChunkProgram {
    program: u32,
    view_projection_uniform: i32,
    atlas_uniform: i32,
    cutout_uniform: i32,
    time_uniform: i32,
    camera_pos_uniform: i32,
    fog_color_uniform: i32,
    sky_light_color_uniform: i32,
    fog_strength_uniform: i32,
    render_distance_uniform: i32,
    fire_frames_uniform: i32,
    water_frames_uniform: i32,
    lava_frames_uniform: i32,
    // Cloud shadow uniforms.
    cloud_shadow_strength_uniform: i32,
    cloud_light_dir_uniform: i32,
    cloud_light_color_uniform: i32,
    cloud_base_height_uniform: i32,
    cloud_top_height_uniform: i32,
    cloud_coverage_uniform: i32,
    cloud_shadow_map_uniform: i32,
}

impl ChunkProgram {
    pub fn new() -> Result<Self, String> {
        let program = link_program(VERTEX_SHADER, FRAGMENT_SHADER)?;
        let view_projection_uniform = unsafe {
            gl::GetUniformLocation(program, CString::new("uViewProjection").unwrap().as_ptr())
        };
        let atlas_uniform =
            unsafe { gl::GetUniformLocation(program, CString::new("uAtlas").unwrap().as_ptr()) };
        let cutout_uniform =
            unsafe { gl::GetUniformLocation(program, CString::new("uCutout").unwrap().as_ptr()) };
        let time_uniform =
            unsafe { gl::GetUniformLocation(program, CString::new("uTime").unwrap().as_ptr()) };
        let camera_pos_uniform = unsafe {
            gl::GetUniformLocation(program, CString::new("uCameraPos").unwrap().as_ptr())
        };
        let fog_color_uniform =
            unsafe { gl::GetUniformLocation(program, CString::new("uFogColor").unwrap().as_ptr()) };
        let sky_light_color_uniform = unsafe {
            gl::GetUniformLocation(program, CString::new("uSkyLightColor").unwrap().as_ptr())
        };
        let fog_strength_uniform = unsafe {
            gl::GetUniformLocation(program, CString::new("uFogStrength").unwrap().as_ptr())
        };
        let render_distance_uniform = unsafe {
            gl::GetUniformLocation(
                program,
                CString::new("uRenderDistanceChunks").unwrap().as_ptr(),
            )
        };
        let fire_frames_uniform = unsafe {
            gl::GetUniformLocation(program, CString::new("uFireFrames[0]").unwrap().as_ptr())
        };
        let water_frames_uniform = unsafe {
            gl::GetUniformLocation(program, CString::new("uWaterFrames[0]").unwrap().as_ptr())
        };
        let lava_frames_uniform = unsafe {
            gl::GetUniformLocation(program, CString::new("uLavaFrames[0]").unwrap().as_ptr())
        };
        // Cloud shadow uniforms.
        let cloud_shadow_strength_uniform = unsafe {
            gl::GetUniformLocation(program, CString::new("uCloudShadowStrength").unwrap().as_ptr())
        };
        let cloud_light_dir_uniform = unsafe {
            gl::GetUniformLocation(program, CString::new("uCloudLightDir").unwrap().as_ptr())
        };
        let cloud_light_color_uniform = unsafe {
            gl::GetUniformLocation(program, CString::new("uCloudLightColor").unwrap().as_ptr())
        };
        let cloud_base_height_uniform = unsafe {
            gl::GetUniformLocation(program, CString::new("uCloudBaseHeight").unwrap().as_ptr())
        };
        let cloud_top_height_uniform = unsafe {
            gl::GetUniformLocation(program, CString::new("uCloudTopHeight").unwrap().as_ptr())
        };
        let cloud_coverage_uniform = unsafe {
            gl::GetUniformLocation(program, CString::new("uCloudCoverage").unwrap().as_ptr())
        };
        let cloud_shadow_map_uniform = unsafe {
            gl::GetUniformLocation(program, CString::new("uCloudShadowMap").unwrap().as_ptr())
        };
        Ok(Self {
            program,
            view_projection_uniform,
            atlas_uniform,
            cutout_uniform,
            time_uniform,
            camera_pos_uniform,
            fog_color_uniform,
            sky_light_color_uniform,
            fog_strength_uniform,
            render_distance_uniform,
            fire_frames_uniform,
            water_frames_uniform,
            lava_frames_uniform,
            cloud_shadow_strength_uniform,
            cloud_light_dir_uniform,
            cloud_light_color_uniform,
            cloud_base_height_uniform,
            cloud_top_height_uniform,
            cloud_coverage_uniform,
            cloud_shadow_map_uniform,
        })
    }
}

impl Drop for ChunkProgram {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteProgram(self.program);
        }
    }
}

/// GPU malla opaca de un chunk. La generación de vértices permanece en CPU.
pub struct ChunkRenderer {
    program: Rc<ChunkProgram>,
    vertex_array: u32,
    vertex_buffer: u32,
    vertex_count: i32,
    cutout_vertex_count: i32,
    translucent_vertex_count: i32,
    fire_uvs: Vec<f32>,
    water_uvs: Vec<f32>,
    lava_uvs: Vec<f32>,
}

impl ChunkRenderer {
    /// Programa compartido que usa esta malla.
    pub fn program(&self) -> &Rc<ChunkProgram> {
        &self.program
    }

    pub fn new(chunk: &VoxelChunk, atlas: &TextureAtlas) -> Result<Self, String> {
        Self::new_with_neighbors(chunk, atlas, &[])
    }

    /// Crea el renderer usando vecinos para ocultar caras compartidas entre chunks.
    pub fn new_with_neighbors(
        chunk: &VoxelChunk,
        atlas: &TextureAtlas,
        neighbors: &[&VoxelChunk],
    ) -> Result<Self, String> {
        Self::new_with_neighbors_frame(chunk, atlas, neighbors, 1)
    }

    pub fn new_with_neighbors_frame(
        chunk: &VoxelChunk,
        atlas: &TextureAtlas,
        neighbors: &[&VoxelChunk],
        fluid_frame: u8,
    ) -> Result<Self, String> {
        Self::new_with_neighbors_frame_shared(
            chunk,
            atlas,
            neighbors,
            fluid_frame,
            Rc::new(ChunkProgram::new()?),
        )
    }

    /// Crea una malla reutilizando el programa GLSL ya enlazado.
    pub fn new_with_neighbors_shared(
        chunk: &VoxelChunk,
        atlas: &TextureAtlas,
        neighbors: &[&VoxelChunk],
        program: &Rc<ChunkProgram>,
    ) -> Result<Self, String> {
        Self::new_with_neighbors_frame_shared(chunk, atlas, neighbors, 1, Rc::clone(program))
    }

    pub fn new_with_neighbors_frame_shared(
        chunk: &VoxelChunk,
        atlas: &TextureAtlas,
        neighbors: &[&VoxelChunk],
        fluid_frame: u8,
        program: Rc<ChunkProgram>,
    ) -> Result<Self, String> {
        let (mut vertices, cutout, translucent) =
            chunk.build_mesh_layers_with_neighbors_frame(atlas, neighbors, fluid_frame)?;
        let opaque_count = (vertices.len() / 12) as i32;
        let cutout_count = (cutout.len() / 12) as i32;
        let translucent_count = (translucent.len() / 12) as i32;
        vertices.extend(cutout);
        vertices.extend(translucent);

        let (fire_uvs, water_uvs, lava_uvs) = atlas_frame_uniforms(atlas);

        let mut vertex_array = 0;
        let mut vertex_buffer = 0;
        unsafe {
            gl::GenVertexArrays(1, &mut vertex_array);
            gl::GenBuffers(1, &mut vertex_buffer);
            gl::BindVertexArray(vertex_array);
            gl::BindBuffer(gl::ARRAY_BUFFER, vertex_buffer);
            gl::BufferData(
                gl::ARRAY_BUFFER,
                (vertices.len() * std::mem::size_of::<f32>()) as isize,
                vertices.as_ptr().cast(),
                gl::STATIC_DRAW,
            );

            let stride = (12 * std::mem::size_of::<f32>()) as i32;
            for (location, size, offset) in [
                (0, 3, 0),
                (1, 4, 3),
                (2, 2, 7),
                (3, 1, 9),
                (4, 1, 10),
                (5, 1, 11),
            ] {
                gl::VertexAttribPointer(
                    location as u32,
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
            vertex_count: opaque_count,
            cutout_vertex_count: cutout_count,
            translucent_vertex_count: translucent_count,
            fire_uvs,
            water_uvs,
            lava_uvs,
        })
    }

    /// Prepara una pasada completa del mundo. Todos los valores son comunes a
    /// los chunks; mantenerlos fuera del draw individual evita repetir cientos
    /// de llamadas a uniforms y cambios de estado OpenGL por frame.
    pub fn begin_render_pass(
        &self,
        camera: &Camera,
        aspect_ratio: f32,
        atlas: &TextureAtlas,
        time: f32,
        atmosphere: &WorldAtmosphere,
        translucent: bool,
        cutout: bool,
        cloud_coverage: f32,
        cloud_light_dir: [f32; 3],
        cloud_shadow_map: u32,
    ) {
        let view_projection = camera.view_projection(aspect_ratio).to_cols_array();
        unsafe {
            gl::UseProgram(self.program.program);
            gl::UniformMatrix4fv(
                self.program.view_projection_uniform,
                1,
                gl::FALSE,
                view_projection.as_ptr(),
            );
            gl::Uniform1i(self.program.atlas_uniform, 0);
            gl::Uniform1i(self.program.cutout_uniform, i32::from(cutout));
            gl::Uniform1f(self.program.time_uniform, time);
            let camera_pos = camera.position().to_array();
            gl::Uniform3f(
                self.program.camera_pos_uniform,
                camera_pos[0],
                camera_pos[1],
                camera_pos[2],
            );
            gl::Uniform3f(
                self.program.fog_color_uniform,
                atmosphere.fog_color[0],
                atmosphere.fog_color[1],
                atmosphere.fog_color[2],
            );
            gl::Uniform3f(
                self.program.sky_light_color_uniform,
                atmosphere.sky_light_color[0],
                atmosphere.sky_light_color[1],
                atmosphere.sky_light_color[2],
            );
            gl::Uniform1f(self.program.fog_strength_uniform, 0.15);
            gl::Uniform1f(self.program.render_distance_uniform, 2.0);
            gl::Uniform4fv(self.program.fire_frames_uniform, 12, self.fire_uvs.as_ptr());
            gl::Uniform4fv(
                self.program.water_frames_uniform,
                5,
                self.water_uvs.as_ptr(),
            );
            gl::Uniform4fv(self.program.lava_frames_uniform, 5, self.lava_uvs.as_ptr());

            // Cloud shadow uniforms.
            gl::Uniform1f(self.program.cloud_shadow_strength_uniform, 0.7);
            gl::Uniform3f(
                self.program.cloud_light_dir_uniform,
                cloud_light_dir[0],
                cloud_light_dir[1],
                cloud_light_dir[2],
            );
            gl::Uniform3f(
                self.program.cloud_light_color_uniform,
                1.0,
                1.0,
                1.0,
            );
            gl::Uniform1f(self.program.cloud_base_height_uniform, CLOUD_BASE_HEIGHT);
            gl::Uniform1f(self.program.cloud_top_height_uniform, CLOUD_TOP_HEIGHT);
            gl::Uniform1f(self.program.cloud_coverage_uniform, cloud_coverage);
            gl::Uniform1i(self.program.cloud_shadow_map_uniform, 5); // Texture unit 5.

            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, atlas.texture_id());
            gl::ActiveTexture(gl::TEXTURE5);
            gl::BindTexture(gl::TEXTURE_2D, cloud_shadow_map);
            gl::ActiveTexture(gl::TEXTURE0);

            if translucent {
                gl::Enable(gl::BLEND);
                gl::BlendFunc(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
                gl::Enable(gl::DEPTH_TEST);
                gl::DepthMask(gl::FALSE);
            } else {
                gl::Disable(gl::BLEND);
                gl::DepthMask(gl::TRUE);
                gl::Enable(gl::DEPTH_TEST);
            }
        }
    }

    pub fn draw_opaque(&self) {
        self.draw_range(0, self.vertex_count);
    }

    pub fn draw_cutout(&self) {
        self.draw_range(self.vertex_count, self.cutout_vertex_count);
    }

    pub fn draw_translucent(&self) {
        self.draw_range(
            self.vertex_count + self.cutout_vertex_count,
            self.translucent_vertex_count,
        );
    }

    pub fn end_render_pass(&self, translucent: bool) {
        unsafe {
            if translucent {
                gl::DepthMask(gl::TRUE);
                gl::Disable(gl::BLEND);
            }
            gl::Disable(gl::DEPTH_TEST);
            gl::BindVertexArray(0);
            gl::BindTexture(gl::TEXTURE_2D, 0);
            gl::UseProgram(0);
        }
    }

    fn draw_range(&self, first: i32, count: i32) {
        if count == 0 {
            return;
        }
        unsafe {
            gl::BindVertexArray(self.vertex_array);
            gl::DrawArrays(gl::TRIANGLES, first, count);
        }
    }

    pub fn render(
        &self,
        camera: &Camera,
        aspect_ratio: f32,
        atlas: &TextureAtlas,
        time: f32,
        atmosphere: &WorldAtmosphere,
    ) {
        self.render_with_clouds(camera, aspect_ratio, atlas, time, atmosphere, 0.0, [0.0, -1.0, 0.0], 0);
    }

    /// Render with cloud shadows.
    pub fn render_with_clouds(
        &self,
        camera: &Camera,
        aspect_ratio: f32,
        atlas: &TextureAtlas,
        time: f32,
        atmosphere: &WorldAtmosphere,
        cloud_coverage: f32,
        cloud_light_dir: [f32; 3],
        cloud_shadow_map: u32,
    ) {
        self.render_opaque_with_clouds(camera, aspect_ratio, atlas, time, atmosphere, cloud_coverage, cloud_light_dir, cloud_shadow_map);
        self.render_cutout_with_clouds(camera, aspect_ratio, atlas, time, atmosphere, cloud_coverage, cloud_light_dir, cloud_shadow_map);
        self.render_translucent_with_clouds(camera, aspect_ratio, atlas, time, atmosphere, cloud_coverage, cloud_light_dir, cloud_shadow_map);
    }

    pub fn render_opaque(
        &self,
        camera: &Camera,
        aspect_ratio: f32,
        atlas: &TextureAtlas,
        time: f32,
        atmosphere: &WorldAtmosphere,
    ) {
        self.render_opaque_with_clouds(camera, aspect_ratio, atlas, time, atmosphere, 0.0, [0.0, -1.0, 0.0], 0);
    }

    pub fn render_opaque_with_clouds(
        &self,
        camera: &Camera,
        aspect_ratio: f32,
        atlas: &TextureAtlas,
        time: f32,
        atmosphere: &WorldAtmosphere,
        cloud_coverage: f32,
        cloud_light_dir: [f32; 3],
        cloud_shadow_map: u32,
    ) {
        self.render_range(
            camera,
            aspect_ratio,
            atlas,
            0,
            self.vertex_count,
            false,
            false,
            time,
            atmosphere,
            cloud_coverage,
            cloud_light_dir,
            cloud_shadow_map,
        );
    }

    pub fn render_cutout(
        &self,
        camera: &Camera,
        aspect_ratio: f32,
        atlas: &TextureAtlas,
        time: f32,
        atmosphere: &WorldAtmosphere,
    ) {
        self.render_cutout_with_clouds(camera, aspect_ratio, atlas, time, atmosphere, 0.0, [0.0, -1.0, 0.0], 0);
    }

    pub fn render_cutout_with_clouds(
        &self,
        camera: &Camera,
        aspect_ratio: f32,
        atlas: &TextureAtlas,
        time: f32,
        atmosphere: &WorldAtmosphere,
        cloud_coverage: f32,
        cloud_light_dir: [f32; 3],
        cloud_shadow_map: u32,
    ) {
        self.render_range(
            camera,
            aspect_ratio,
            atlas,
            self.vertex_count,
            self.cutout_vertex_count,
            false,
            true,
            time,
            atmosphere,
            cloud_coverage,
            cloud_light_dir,
            cloud_shadow_map,
        );
    }

    pub fn render_translucent(
        &self,
        camera: &Camera,
        aspect_ratio: f32,
        atlas: &TextureAtlas,
        time: f32,
        atmosphere: &WorldAtmosphere,
    ) {
        self.render_translucent_with_clouds(camera, aspect_ratio, atlas, time, atmosphere, 0.0, [0.0, -1.0, 0.0], 0);
    }

    pub fn render_translucent_with_clouds(
        &self,
        camera: &Camera,
        aspect_ratio: f32,
        atlas: &TextureAtlas,
        time: f32,
        atmosphere: &WorldAtmosphere,
        cloud_coverage: f32,
        cloud_light_dir: [f32; 3],
        cloud_shadow_map: u32,
    ) {
        self.render_range(
            camera,
            aspect_ratio,
            atlas,
            self.vertex_count + self.cutout_vertex_count,
            self.translucent_vertex_count,
            true,
            false,
            time,
            atmosphere,
            cloud_coverage,
            cloud_light_dir,
            cloud_shadow_map,
        );
    }

    fn render_range(
        &self,
        camera: &Camera,
        aspect_ratio: f32,
        atlas: &TextureAtlas,
        first: i32,
        count: i32,
        translucent: bool,
        cutout: bool,
        time: f32,
        atmosphere: &WorldAtmosphere,
        cloud_coverage: f32,
        cloud_light_dir: [f32; 3],
        cloud_shadow_map: u32,
    ) {
        if count == 0 {
            return;
        }
        self.begin_render_pass(
            camera,
            aspect_ratio,
            atlas,
            time,
            atmosphere,
            translucent,
            cutout,
            cloud_coverage,
            cloud_light_dir,
            cloud_shadow_map,
        );
        self.draw_range(first, count);
        self.end_render_pass(translucent);
    }

    /// Reconstruye y sube la malla después de editar el chunk.
    pub fn update_mesh(&mut self, chunk: &VoxelChunk, atlas: &TextureAtlas) -> Result<(), String> {
        self.update_mesh_with_neighbors(chunk, atlas, &[])
    }

    /// Actualiza el buffer GPU usando los bloques de los chunks vecinos.
    pub fn update_mesh_with_neighbors(
        &mut self,
        chunk: &VoxelChunk,
        atlas: &TextureAtlas,
        neighbors: &[&VoxelChunk],
    ) -> Result<(), String> {
        self.update_mesh_with_neighbors_frame(chunk, atlas, neighbors, 1)
    }

    pub fn update_mesh_with_neighbors_frame(
        &mut self,
        chunk: &VoxelChunk,
        atlas: &TextureAtlas,
        neighbors: &[&VoxelChunk],
        fluid_frame: u8,
    ) -> Result<(), String> {
        let (mut vertices, cutout, translucent) =
            chunk.build_mesh_layers_with_neighbors_frame(atlas, neighbors, fluid_frame)?;
        let opaque_count = (vertices.len() / 12) as i32;
        let cutout_count = (cutout.len() / 12) as i32;
        let translucent_count = (translucent.len() / 12) as i32;
        vertices.extend(cutout);
        vertices.extend(translucent);
        unsafe {
            gl::BindBuffer(gl::ARRAY_BUFFER, self.vertex_buffer);
            gl::BufferData(
                gl::ARRAY_BUFFER,
                (vertices.len() * std::mem::size_of::<f32>()) as isize,
                vertices.as_ptr().cast(),
                gl::DYNAMIC_DRAW,
            );
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
        }
        self.vertex_count = opaque_count;
        self.cutout_vertex_count = cutout_count;
        self.translucent_vertex_count = translucent_count;
        Ok(())
    }
}

fn atlas_frame_uniforms(atlas: &TextureAtlas) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let pack = |frames: &[TextureRegion]| {
        frames
            .iter()
            .flat_map(|frame| [frame.u0, frame.v0, frame.u1, frame.v1])
            .collect()
    };
    (
        pack(atlas.fire_frames()),
        pack(&atlas.water_frames()),
        pack(&atlas.lava_frames()),
    )
}

impl Drop for ChunkRenderer {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteBuffers(1, &self.vertex_buffer);
            gl::DeleteVertexArrays(1, &self.vertex_array);
        }
    }
}

/// Resalta la cara del bloque que atraviesa la cruz, igual que el marco de selección Java.
pub struct SelectionRenderer {
    program: u32,
    vertex_array: u32,
    vertex_buffer: u32,
    view_projection_uniform: i32,
    color_uniform: i32,
}

impl SelectionRenderer {
    pub fn new() -> Result<Self, String> {
        const VERTEX: &str = "#version 330 core\nlayout(location=0) in vec3 aPosition; uniform mat4 uViewProjection; void main(){ gl_Position=uViewProjection*vec4(aPosition,1.0); }";
        const FRAGMENT: &str = "#version 330 core\nuniform vec4 uColor; out vec4 FragColor; void main(){ FragColor=uColor; }";
        let program = link_program(VERTEX, FRAGMENT)?;
        let view_projection_uniform = unsafe {
            gl::GetUniformLocation(program, CString::new("uViewProjection").unwrap().as_ptr())
        };
        let color_uniform =
            unsafe { gl::GetUniformLocation(program, CString::new("uColor").unwrap().as_ptr()) };
        let (mut vertex_array, mut vertex_buffer) = (0, 0);
        unsafe {
            gl::GenVertexArrays(1, &mut vertex_array);
            gl::GenBuffers(1, &mut vertex_buffer);
            gl::BindVertexArray(vertex_array);
            gl::BindBuffer(gl::ARRAY_BUFFER, vertex_buffer);
            gl::EnableVertexAttribArray(0);
            gl::VertexAttribPointer(0, 3, gl::FLOAT, gl::FALSE, 12, std::ptr::null());
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
            gl::BindVertexArray(0);
        }
        Ok(Self {
            program,
            vertex_array,
            vertex_buffer,
            view_projection_uniform,
            color_uniform,
        })
    }

    /// Dibuja el contorno del bloque completo (12 aristas), estilo Minecraft.
    pub fn render(&self, camera: &Camera, aspect_ratio: f32, block: [i32; 3], _previous: [i32; 3]) {
        let matrix = camera.view_projection(aspect_ratio).to_cols_array();
        let (black, white) = block_wireframe(block);
        unsafe {
            gl::UseProgram(self.program);
            gl::UniformMatrix4fv(self.view_projection_uniform, 1, gl::FALSE, matrix.as_ptr());
            gl::BindVertexArray(self.vertex_array);
            gl::BindBuffer(gl::ARRAY_BUFFER, self.vertex_buffer);
            gl::Disable(gl::CULL_FACE);
            gl::Enable(gl::BLEND);
            gl::BlendFunc(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
            gl::DepthMask(gl::FALSE);
            gl::LineWidth(1.0);
            gl::BufferData(
                gl::ARRAY_BUFFER,
                std::mem::size_of_val(black.as_slice()) as isize,
                black.as_ptr().cast(),
                gl::DYNAMIC_DRAW,
            );
            gl::Uniform4f(self.color_uniform, 0.0, 0.0, 0.0, 0.92);
            gl::DrawArrays(gl::LINES, 0, black.len() as i32 / 3);
            gl::BufferData(
                gl::ARRAY_BUFFER,
                std::mem::size_of_val(white.as_slice()) as isize,
                white.as_ptr().cast(),
                gl::DYNAMIC_DRAW,
            );
            gl::Uniform4f(self.color_uniform, 1.0, 1.0, 1.0, 0.98);
            gl::DrawArrays(gl::LINES, 0, white.len() as i32 / 3);
            gl::DepthMask(gl::TRUE);
            gl::Disable(gl::BLEND);
            gl::Enable(gl::CULL_FACE);
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
            gl::BindVertexArray(0);
            gl::UseProgram(0);
        }
    }
}

impl Drop for SelectionRenderer {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteBuffers(1, &self.vertex_buffer);
            gl::DeleteVertexArrays(1, &self.vertex_array);
            gl::DeleteProgram(self.program);
        }
    }
}

fn block_wireframe(block: [i32; 3]) -> (Vec<f32>, Vec<f32>) {
    let x = block[0] as f32;
    let y = block[1] as f32;
    let z = block[2] as f32;
    let eps = 0.002;

    // 12 edges of the cube (each edge = 2 vertices for LINES)
    let edges = [
        // bottom face (y)
        (
            [x - eps, y - eps, z - eps],
            [x + 1.0 + eps, y - eps, z - eps],
        ),
        (
            [x + 1.0 + eps, y - eps, z - eps],
            [x + 1.0 + eps, y - eps, z + 1.0 + eps],
        ),
        (
            [x + 1.0 + eps, y - eps, z + 1.0 + eps],
            [x - eps, y - eps, z + 1.0 + eps],
        ),
        (
            [x - eps, y - eps, z + 1.0 + eps],
            [x - eps, y - eps, z - eps],
        ),
        // top face (y + 1)
        (
            [x - eps, y + 1.0 + eps, z - eps],
            [x + 1.0 + eps, y + 1.0 + eps, z - eps],
        ),
        (
            [x + 1.0 + eps, y + 1.0 + eps, z - eps],
            [x + 1.0 + eps, y + 1.0 + eps, z + 1.0 + eps],
        ),
        (
            [x + 1.0 + eps, y + 1.0 + eps, z + 1.0 + eps],
            [x - eps, y + 1.0 + eps, z + 1.0 + eps],
        ),
        (
            [x - eps, y + 1.0 + eps, z + 1.0 + eps],
            [x - eps, y + 1.0 + eps, z - eps],
        ),
        // vertical edges
        (
            [x - eps, y - eps, z - eps],
            [x - eps, y + 1.0 + eps, z - eps],
        ),
        (
            [x + 1.0 + eps, y - eps, z - eps],
            [x + 1.0 + eps, y + 1.0 + eps, z - eps],
        ),
        (
            [x + 1.0 + eps, y - eps, z + 1.0 + eps],
            [x + 1.0 + eps, y + 1.0 + eps, z + 1.0 + eps],
        ),
        (
            [x - eps, y - eps, z + 1.0 + eps],
            [x - eps, y + 1.0 + eps, z + 1.0 + eps],
        ),
    ];

    let mut black = Vec::with_capacity(edges.len() * 2 * 3);
    let mut white = Vec::with_capacity(edges.len() * 2 * 3);

    // Black outer line (slightly larger)
    for (a, b) in edges {
        black.extend_from_slice(&a);
        black.extend_from_slice(&b);
    }

    // White inner line (exact block bounds)
    let inner_edges = [
        ([x, y, z], [x + 1.0, y, z]),
        ([x + 1.0, y, z], [x + 1.0, y, z + 1.0]),
        ([x + 1.0, y, z + 1.0], [x, y, z + 1.0]),
        ([x, y, z + 1.0], [x, y, z]),
        ([x, y + 1.0, z], [x + 1.0, y + 1.0, z]),
        ([x + 1.0, y + 1.0, z], [x + 1.0, y + 1.0, z + 1.0]),
        ([x + 1.0, y + 1.0, z + 1.0], [x, y + 1.0, z + 1.0]),
        ([x, y + 1.0, z + 1.0], [x, y + 1.0, z]),
        ([x, y, z], [x, y + 1.0, z]),
        ([x + 1.0, y, z], [x + 1.0, y + 1.0, z]),
        ([x + 1.0, y, z + 1.0], [x + 1.0, y + 1.0, z + 1.0]),
        ([x, y, z + 1.0], [x, y + 1.0, z + 1.0]),
    ];
    for (a, b) in inner_edges {
        white.extend_from_slice(&a);
        white.extend_from_slice(&b);
    }

    (black, white)
}

pub(crate) fn link_program(vertex_source: &str, fragment_source: &str) -> Result<u32, String> {
    let vertex = compile_shader(gl::VERTEX_SHADER, vertex_source)?;
    let fragment = match compile_shader(gl::FRAGMENT_SHADER, fragment_source) {
        Ok(shader) => shader,
        Err(error) => {
            unsafe { gl::DeleteShader(vertex) };
            return Err(error);
        }
    };

    let program = unsafe { gl::CreateProgram() };
    unsafe {
        gl::AttachShader(program, vertex);
        gl::AttachShader(program, fragment);
        gl::LinkProgram(program);
        gl::DeleteShader(vertex);
        gl::DeleteShader(fragment);
    }
    let mut linked = 0;
    unsafe { gl::GetProgramiv(program, gl::LINK_STATUS, &mut linked) };
    if linked == 0 {
        let log = program_log(program);
        unsafe { gl::DeleteProgram(program) };
        return Err(format!("Error enlazando shaders del chunk: {log}"));
    }
    Ok(program)
}

fn compile_shader(kind: u32, source: &str) -> Result<u32, String> {
    let source = CString::new(source).map_err(|error| error.to_string())?;
    let shader = unsafe { gl::CreateShader(kind) };
    unsafe {
        gl::ShaderSource(shader, 1, &source.as_ptr(), ptr::null());
        gl::CompileShader(shader);
    }
    let mut compiled = 0;
    unsafe { gl::GetShaderiv(shader, gl::COMPILE_STATUS, &mut compiled) };
    if compiled == 0 {
        let log = shader_log(shader);
        unsafe { gl::DeleteShader(shader) };
        return Err(format!("Error compilando shader del chunk: {log}"));
    }
    Ok(shader)
}

fn shader_log(shader: u32) -> String {
    let mut length = 0;
    unsafe { gl::GetShaderiv(shader, gl::INFO_LOG_LENGTH, &mut length) };
    if length <= 1 {
        return "sin detalles del driver".to_owned();
    }
    let mut log = vec![0_i8; length as usize];
    unsafe { gl::GetShaderInfoLog(shader, length, ptr::null_mut(), log.as_mut_ptr()) };
    unsafe { CStr::from_ptr(log.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

fn program_log(program: u32) -> String {
    let mut length = 0;
    unsafe { gl::GetProgramiv(program, gl::INFO_LOG_LENGTH, &mut length) };
    if length <= 1 {
        return "sin detalles del driver".to_owned();
    }
    let mut log = vec![0_i8; length as usize];
    unsafe { gl::GetProgramInfoLog(program, length, ptr::null_mut(), log.as_mut_ptr()) };
    unsafe { CStr::from_ptr(log.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::{FRAGMENT_SHADER, VERTEX_SHADER};

    #[test]
    fn chunk_shader_keeps_java_centroid_and_flat_varyings() {
        // `centroid` evita que el UV del borde muestree el tile vecino del atlas
        // con MSAA (la cuadrícula de líneas sobre el suelo); `flat` replica el
        // `flat out float vType` de Java para el tipo de material.
        assert!(VERTEX_SHADER.contains("centroid out vec2 vUv;"));
        assert!(FRAGMENT_SHADER.contains("centroid in vec2 vUv;"));
        assert!(VERTEX_SHADER.contains("flat out float vMaterial;"));
        assert!(FRAGMENT_SHADER.contains("flat in float vMaterial;"));
    }
}
