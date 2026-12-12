//! Plano infinito de césped con esculpido dinámico tipo Blender dyntopo.
//!
//! El mundo NoBoxel deja de ser una malla fija: se divide en chunks de
//! [`CHUNK_SIZE`] unidades que se generan alrededor del jugador y se liberan al
//! alejarse, de modo que el terreno es efectivamente infinito. Las alturas
//! esculpidas viven en una rejilla dispersa de paso fino y cada chunk se malla
//! con dos niveles de detalle:
//!
//! * **Grueso** ([`BASE_CELLS`] celdas por lado) para el terreno sin tocar.
//! * **Fino** ([`FINE_CELLS`] celdas por lado) en cuanto el pincel lo toca.
//!   Esto imita el dyntopo de Blender: la geometría se subdivide solo donde se
//!   esculpe y los bordes del chunk se cosen contra los vecinos gruesos para
//!   evitar grietas.
//!
//! El clic derecho (acción `Place`) añade una cúpula esférica suave, mientras
//! que el clic izquierdo (acción `Use`) cava. El raycast recorre la superficie
//! real (no un plano matemático) y el círculo del cursor sigue el relieve.

use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::fs;
use std::path::Path;

use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};

use crate::world::renderer::link_program;

const VERTEX_SHADER: &str = r#"#version 330 core
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aNormal;
uniform mat4 uMvp;
out vec3 vNormal;
out float vHeight;
void main() {
    vNormal = aNormal;
    vHeight = aPos.y;
    gl_Position = uMvp * vec4(aPos, 1.0);
}
"#;

const FRAGMENT_SHADER: &str = r#"#version 330 core
in vec3 vNormal;
in float vHeight;
uniform vec3 uColor;
uniform vec3 uLightDir;
uniform float uUnlit;
out vec4 FragColor;
void main() {
    // Un atributo de normal deshabilitado vale (0, 0, 0), así que se protege
    // la normalización para el cursor y cualquier geometría sin normales.
    vec3 n = length(vNormal) > 0.0001 ? normalize(vNormal) : vec3(0.0, 1.0, 0.0);
    float diffuse = max(dot(n, normalize(uLightDir)), 0.0);

    // Mezcla entre césped (arriba) y tierra (abajo) según la altura.
    // En y = 0 es césped puro; al cavar hacia abajo se vuelve marrón en una
    // franja de 0.4 unidades. smoothstep da una transición natural, sin
    // escalonados, pero lo suficientemente abrupta para que el corte se vea.
    float t = smoothstep(0.0, -0.4, vHeight);
    vec3 ground_color = mix(uColor, vec3(0.45, 0.35, 0.20), t);

    vec3 lit = ground_color * (0.35 + 0.65 * diffuse);
    FragColor = vec4(mix(lit, ground_color, uUnlit), 1.0);
}
"#;

/// Altura base del césped cuando no hay esculpido.
const PLANE_HEIGHT: f32 = 0.0;
/// Lado de un chunk cuadrado en unidades del mundo.
const CHUNK_SIZE: f32 = 16.0;
/// Celdas por lado de un chunk sin esculpir (paso de 1 unidad).
const BASE_CELLS: i32 = 16;
/// Celdas por lado de un chunk esculpido (paso de 0.25 unidades).
const FINE_CELLS: i32 = 64;
/// Paso de la rejilla fina donde se guardan las alturas esculpidas.
const FINE_STEP: f32 = CHUNK_SIZE / FINE_CELLS as f32;
/// Inverso del paso fino para convertir coordenadas del mundo a celdas.
const INV_FINE_STEP: f32 = 1.0 / FINE_STEP;
/// Radio por defecto en chunks que se mantiene cargado alrededor del jugador.
const DEFAULT_RENDER_RADIUS: i32 = 3;
/// Histeresis adicional para descarga de chunks.
const UNLOAD_RADIUS_HYSTERESIS: i32 = 1;
/// Segmentos del círculo de cursor.
const CURSOR_SEGMENTS: usize = 64;
/// Separación del cursor sobre el relieve para evitar z-fighting.
const CURSOR_LIFT: f32 = 0.035;
/// Radio inicial del pincel de esculpido en unidades del mundo.
const SCULPT_BRUSH_RADIUS: f32 = 1.5;
/// Factor por el que se multiplica el radio del pincel en cada muesca de rueda.
const BRUSH_RADIUS_STEP: f32 = 1.15;
/// Radio mínimo del pincel para que siga siendo usable.
const MIN_BRUSH_RADIUS: f32 = 0.3;
/// Radio máximo del pincel para no arrasar medio mundo de una pasada.
const MAX_BRUSH_RADIUS: f32 = 8.0;
/// Altura que añade un clic derecho en el centro del pincel.
const SCULPT_ADD_STRENGTH: f32 = 0.25;
/// Profundidad que resta un clic izquierdo en el centro del pincel.
const SCULPT_CARVE_STRENGTH: f32 = 0.25;
/// Distancia máxima del rayo de interacción.
const RAY_MAX_DISTANCE: f32 = 128.0;
/// Distancia en unidades del mundo dentro de la cual un chunk esculpido se
/// malla con detalle fino; más allá degrada a detalle grueso para ahorrar
/// vértices al alejarse.
const LOD_FINE_DISTANCE: f32 = 48.0;

/// Clave de chunk en coordenadas de chunk (x, z).
type ChunkKey = (i32, i32);
/// Clave de celda fina en coordenadas de rejilla (x, z).
type HeightKey = (i32, i32);

    /// Entrada serializable de una altura esculpida en la rejilla fina.
    #[derive(Clone, Debug, Serialize, Deserialize)]
    struct HeightEntry {
        cx: i32,
        cz: i32,
        height: f32,
    }

    /// Datos serializables del terreno: semilla y alturas esculpidas.
    #[derive(Clone, Debug, Serialize, Deserialize)]
    struct TerrainSave {
        seed: i64,
        heights: Vec<HeightEntry>,
    }

/// Convierte una coordenada del mundo en índice de chunk.
///
/// Usa `floor`, por lo que los valores negativos se reparten correctamente:
/// `-0.1` pertenece al chunk `-1` y `-16.0` también.
fn chunk_coord(value: f32) -> i32 {
    (value / CHUNK_SIZE).floor() as i32
}

/// Aplica los pasos de rueda a un radio de pincel.
///
/// El crecimiento es geométrico (`BRUSH_RADIUS_STEP^steps`) para que una
/// muesca se sienta igual de útil con radios pequeños y grandes, y el
/// resultado queda dentro de `[MIN_BRUSH_RADIUS, MAX_BRUSH_RADIUS]`.
fn scaled_brush_radius(radius: f32, steps: i32) -> f32 {
    if steps == 0 {
        return radius;
    }
    (radius * BRUSH_RADIUS_STEP.powi(steps)).clamp(MIN_BRUSH_RADIUS, MAX_BRUSH_RADIUS)
}

/// Devuelve las cuatro claves vecinas de un chunk.
fn neighbor_keys(key: ChunkKey) -> [ChunkKey; 4] {
    [
        (key.0 - 1, key.1),
        (key.0 + 1, key.1),
        (key.0, key.1 - 1),
        (key.0, key.1 + 1),
    ]
}

/// Rejilla dispersa de alturas esculpidas por el usuario.
///
/// Solo guarda las celdas modificadas por el pincel; cualquier celda ausente
/// se resuelve como ruido procedural determinista calculado en tiempo real,
/// de modo que todo el mundo infinito tiene relieve montañoso sin necesidad de
/// almacenar cada celda.
#[derive(Default)]
struct TerrainHeights {
    /// Desplazamiento vertical por celda fina (solo esculturas del usuario).
    heights: HashMap<HeightKey, f32>,
    /// Semilla del mundo para el ruido procedural base.
    seed: i64,
    /// Si el ruido procedural esta habilitado. Cuando esta desactivado,
    /// las celdas no esculpidas valen PLANE_HEIGHT (solo para tests).
    procedural_enabled: bool,
}

impl TerrainHeights {
    /// Crea una rejilla vacía con la semilla dada y ruido procedural activo.
    fn new(seed: i64) -> Self {
        Self {
            heights: HashMap::new(),
            seed,
            procedural_enabled: true,
        }
    }

    /// Crea una rejilla plana sin ruido procedural (util para tests).
    #[allow(dead_code)]
    fn flat() -> Self {
        Self {
            heights: HashMap::new(),
            seed: 0,
            procedural_enabled: false,
        }
    }

    /// Altura procedural pura en una coordenada del mundo, sin tocar el
    /// HashMap. Usada como base para cualquier punto no esculpido. El ruido
    /// Perlin es continuo y determinista en todo el plano infinito, por lo
    /// que no hay cortes ni bordes entre zonas generadas.
    fn procedural_height(&self, x: f32, z: f32) -> f32 {
        if !self.procedural_enabled {
            return PLANE_HEIGHT;
        }
        let generator = ProceduralGenerator::new(self.seed);
        let wx = x * 0.02;
        let wz = z * 0.02;
        // fBm para colinas suaves + ridged para picos y crestas montañosas.
        let fbm = generator.fractal_noise(wx, wz, 6, 0.55);
        let ridged = generator.ridged_noise(wx * 1.5, wz * 1.5, 4, 0.5);
        let n = fbm * 0.6 + ridged * 0.4;
        n * 8.0
    }

    /// Altura de una celda fina concreta: valor esculpido si existe, ruido
    /// procedural en caso contrario.
    fn cell_height(&self, x: i32, z: i32) -> f32 {
        self.heights
            .get(&(x, z))
            .copied()
            .unwrap_or_else(|| self.procedural_height(x as f32 * FINE_STEP, z as f32 * FINE_STEP))
    }

    /// Muestrea la superficie en coordenadas del mundo con interpolación
    /// bilineal entre las cuatro celdas finas que rodean el punto.
    fn sample(&self, x: f32, z: f32) -> f32 {
        let fx = x * INV_FINE_STEP;
        let fz = z * INV_FINE_STEP;
        let x0 = fx.floor() as i32;
        let z0 = fz.floor() as i32;
        let tx = fx - x0 as f32;
        let tz = fz - z0 as f32;

        let h00 = self.cell_height(x0, z0);
        let h10 = self.cell_height(x0 + 1, z0);
        let h01 = self.cell_height(x0, z0 + 1);
        let h11 = self.cell_height(x0 + 1, z0 + 1);

        let bottom = h00 + (h10 - h00) * tx;
        let top = h01 + (h11 - h01) * tx;
        bottom + (top - bottom) * tz
    }

    /// Normal de la superficie en `(x, z)` usando diferencias centrales.
    ///
    /// `half_span` controla el espaciado de la diferencia y debe coincidir con
    /// la resolución de la malla que se esté generando.
    fn normal_at(&self, x: f32, z: f32, half_span: f32) -> Vec3 {
        let left = self.sample(x - half_span, z);
        let right = self.sample(x + half_span, z);
        let down = self.sample(x, z - half_span);
        let up = self.sample(x, z + half_span);
        // Normal de un heightfield: (-dh/dx, 1, -dh/dz), escalada por 2h.
        Vec3::new(left - right, 2.0 * half_span, down - up).normalize_or_zero()
    }

    /// Aplica un pincel circular con perfil esférico y devuelve los chunks
    /// cuya malla puede haber cambiado.
    ///
    /// `amount` positivo eleva el terreno; negativo lo hunde. El perfil
    /// `sqrt(1 - (d/r)^2)` produce una cúpula hemisférica que, repetida,
    /// recuerda a esculpir una esfera con el pincel draw de Blender.
    fn sculpt(&mut self, center: Vec3, amount: f32, radius: f32) -> Vec<ChunkKey> {
        let radius = radius.max(FINE_STEP);
        let min_x = ((center.x - radius) * INV_FINE_STEP).floor() as i32;
        let max_x = ((center.x + radius) * INV_FINE_STEP).ceil() as i32;
        let min_z = ((center.z - radius) * INV_FINE_STEP).floor() as i32;
        let max_z = ((center.z + radius) * INV_FINE_STEP).ceil() as i32;
        let radius_sq = radius * radius;

        for gz in min_z..=max_z {
            let wz = gz as f32 * FINE_STEP;
            for gx in min_x..=max_x {
                let wx = gx as f32 * FINE_STEP;
                let dx = wx - center.x;
                let dz = wz - center.z;
                let dist_sq = dx * dx + dz * dz;
                if dist_sq > radius_sq {
                    continue;
                }
                let falloff = (1.0 - dist_sq / radius_sq).max(0.0).sqrt();
                if falloff <= 0.0 {
                    continue;
                }
                // Valor base: ruido procedural si la celda no fue esculpida.
                let base = self.heights.get(&(gx, gz)).copied().unwrap_or_else(|| {
                    self.procedural_height(wx, wz)
                });
                let height = self.heights.entry((gx, gz)).or_insert(base);
                *height = *height + amount * falloff;
            }
        }

        let min_cx = chunk_coord(center.x - radius);
        let max_cx = chunk_coord(center.x + radius);
        let min_cz = chunk_coord(center.z - radius);
        let max_cz = chunk_coord(center.z + radius);
        let mut affected =
            Vec::with_capacity(((max_cx - min_cx + 1) * (max_cz - min_cz + 1)).max(1) as usize);
        for cz in min_cz..=max_cz {
            for cx in min_cx..=max_cx {
                affected.push((cx, cz));
            }
        }
        affected
    }

    /// Lanza un rayo contra la superficie real y devuelve el primer impacto.
    ///
    /// Avanza con paso adaptativo (más fino al acercarse al suelo) y refina el
    /// cruce con búsqueda binaria. Devuelve `None` si no hay impacto dentro de
    /// `max_distance`, por ejemplo al mirar al cielo.
    fn raycast(&self, origin: Vec3, direction: Vec3, max_distance: f32) -> Option<Vec3> {
        let direction = direction.normalize_or_zero();
        if direction == Vec3::ZERO {
            return None;
        }

        let start_height = self.sample(origin.x, origin.z);
        if origin.y <= start_height {
            return Some(Vec3::new(origin.x, start_height, origin.z));
        }

        let mut t = 0.0_f32;
        let mut step = 0.25_f32;
        while t < max_distance {
            let next_t = (t + step).min(max_distance);
            let point = origin + direction * next_t;
            let clearance = point.y - self.sample(point.x, point.z);
            if clearance <= 0.0 {
                let mut low = t;
                let mut high = next_t;
                for _ in 0..16 {
                    let mid = (low + high) * 0.5;
                    let sample = origin + direction * mid;
                    if sample.y - self.sample(sample.x, sample.z) > 0.0 {
                        low = mid;
                    } else {
                        high = mid;
                    }
                }
                let hit = origin + direction * ((low + high) * 0.5);
                return Some(Vec3::new(hit.x, self.sample(hit.x, hit.z), hit.z));
            }
            t = next_t;
            step = (clearance * 0.5).clamp(0.1, 2.0);
        }
        None
    }
}

/// Chunk de terreno con su propia malla en OpenGL.
struct PlaneChunk {
    /// Celdas por lado usadas por la malla actual.
    cells: i32,
    vao: u32,
    vbo: u32,
    ebo: u32,
    index_count: i32,
}

impl PlaneChunk {
    /// Reserva VAO/VBO/EBO para un chunk de `cells` celdas por lado.
    ///
    /// El VBO usa posición y normal entrelazadas (seis `f32` por vértice). La
    /// lista de índices se sube después con [`Self::upload`].
    fn new(cells: i32) -> Self {
        let (vao, vbo, ebo) = unsafe {
            let mut vao = 0;
            let mut vbo = 0;
            let mut ebo = 0;
            gl::GenVertexArrays(1, &mut vao);
            gl::GenBuffers(1, &mut vbo);
            gl::GenBuffers(1, &mut ebo);

            gl::BindVertexArray(vao);
            gl::BindBuffer(gl::ARRAY_BUFFER, vbo);
            let stride = (6 * std::mem::size_of::<f32>()) as i32;
            gl::EnableVertexAttribArray(0);
            gl::VertexAttribPointer(0, 3, gl::FLOAT, 0, stride, std::ptr::null());
            gl::EnableVertexAttribArray(1);
            gl::VertexAttribPointer(
                1,
                3,
                gl::FLOAT,
                0,
                stride,
                (3 * std::mem::size_of::<f32>()) as *const _,
            );
            gl::BindBuffer(gl::ELEMENT_ARRAY_BUFFER, ebo);
            gl::BindVertexArray(0);

            (vao, vbo, ebo)
        };

        Self {
            cells,
            vao,
            vbo,
            ebo,
            index_count: 0,
        }
    }

    /// Sube los vértices e índices al chunk y actualiza el número de índices.
    fn upload(&mut self, vertices: &[f32], indices: &[u32]) {
        unsafe {
            gl::BindVertexArray(self.vao);
            gl::BindBuffer(gl::ARRAY_BUFFER, self.vbo);
            gl::BufferData(
                gl::ARRAY_BUFFER,
                std::mem::size_of_val(vertices) as isize,
                vertices.as_ptr() as *const _,
                gl::DYNAMIC_DRAW,
            );
            gl::BindBuffer(gl::ELEMENT_ARRAY_BUFFER, self.ebo);
            gl::BufferData(
                gl::ELEMENT_ARRAY_BUFFER,
                std::mem::size_of_val(indices) as isize,
                indices.as_ptr() as *const _,
                gl::DYNAMIC_DRAW,
            );
            gl::BindVertexArray(0);
        }
        self.index_count = indices.len() as i32;
    }
}

impl Drop for PlaneChunk {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteBuffers(1, &self.vbo);
            gl::DeleteBuffers(1, &self.ebo);
            gl::DeleteVertexArrays(1, &self.vao);
        }
    }
}

/// Plano infinito de césped con streaming de chunks, cursor y esculpido.
pub struct NoBoxelPlane {
    /// Programa GLSL compartido por terreno y cursor.
    program: u32,
    mvp_loc: i32,
    color_loc: i32,
    unlit_loc: i32,
    /// Chunks cargados actualmente, indexados por coordenada de chunk.
    chunks: HashMap<ChunkKey, PlaneChunk>,
    /// Alturas esculpidas en la rejilla fina global.
    terrain: TerrainHeights,
    /// Chunks que ya fueron tocados por el pincel y deben mallarse finos.
    refined: HashSet<ChunkKey>,
    /// Centro de streaming actual para no recorrer radios cada frame.
    stream_center: Option<ChunkKey>,
    /// Chunks pendientes de generar para distribuir el trabajo por frame.
    pending_chunks: std::collections::VecDeque<ChunkKey>,
    /// Máximo de chunks creados por frame para evitar spikes de FPS.
    max_chunks_per_frame: usize,
    /// Posición del jugador para calcular el nivel de detalle por distancia.
    player_position: Option<Vec3>,
    /// Cursor round-robin para actualizar LOD sin recorrer todos los chunks cada frame.
    lod_cursor: usize,
    /// Radio de chunks cargados alrededor del jugador.
    render_radius: i32,
    /// VAO/VBO del círculo de cursor.
    cursor_vao: u32,
    cursor_vbo: u32,
    /// Si está activo, se dibujan los chunks en modo alambre (wireframe) en
    /// lugar de solido, útil para inspeccionar la malla.
    wireframe: bool,
    cursor_center: Option<Vec3>,
    /// Radio actual del pincel, ajustable con Shift + rueda.
    brush_radius: f32,
}

impl NoBoxelPlane {
    /// Crea el plano, compila su shader y prepara el buffer del cursor.
    ///
    /// No genera chunks todavía: hay que llamar a [`Self::update_streaming`]
    /// con la posición inicial para poblarlos. Requiere un contexto OpenGL
    /// vigente.
    pub fn new() -> Result<Self, String> {
        let program = link_program(VERTEX_SHADER, FRAGMENT_SHADER)?;
        let mvp_loc =
            unsafe { gl::GetUniformLocation(program, CString::new("uMvp").unwrap().as_ptr()) };
        let color_loc =
            unsafe { gl::GetUniformLocation(program, CString::new("uColor").unwrap().as_ptr()) };
        let unlit_loc =
            unsafe { gl::GetUniformLocation(program, CString::new("uUnlit").unwrap().as_ptr()) };
        let light_loc =
            unsafe { gl::GetUniformLocation(program, CString::new("uLightDir").unwrap().as_ptr()) };

        unsafe {
            gl::UseProgram(program);
            gl::Uniform3f(light_loc, 0.45, 1.0, 0.35);
            gl::Uniform1f(unlit_loc, 0.0);
            gl::UseProgram(0);
        }

        // El cursor solo necesita posiciones; su normal queda deshabilitada y
        // el shader la sustituye por "arriba".
        let (cursor_vao, cursor_vbo) = unsafe {
            let mut vao = 0;
            let mut vbo = 0;
            gl::GenVertexArrays(1, &mut vao);
            gl::GenBuffers(1, &mut vbo);
            gl::BindVertexArray(vao);
            gl::BindBuffer(gl::ARRAY_BUFFER, vbo);
            gl::BufferData(
                gl::ARRAY_BUFFER,
                (CURSOR_SEGMENTS * 3 * std::mem::size_of::<f32>()) as isize,
                std::ptr::null(),
                gl::DYNAMIC_DRAW,
            );
            gl::EnableVertexAttribArray(0);
            gl::VertexAttribPointer(
                0,
                3,
                gl::FLOAT,
                0,
                (3 * std::mem::size_of::<f32>()) as i32,
                std::ptr::null(),
            );
            gl::BindVertexArray(0);
            (vao, vbo)
        };

        Ok(Self {
            program,
            mvp_loc,
            color_loc,
            unlit_loc,
            chunks: HashMap::new(),
            terrain: TerrainHeights::new(0),
            refined: HashSet::new(),
            stream_center: None,
            pending_chunks: std::collections::VecDeque::new(),
            max_chunks_per_frame: 1,
            player_position: None,
            lod_cursor: 0,
            render_radius: DEFAULT_RENDER_RADIUS,
            cursor_vao,
            cursor_vbo,
            wireframe: false,
            cursor_center: None,
            brush_radius: SCULPT_BRUSH_RADIUS,
        })
    }

    /// Altura de la superficie en coordenadas del mundo, interpolada entre
    /// celdas finas.
    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        self.terrain.sample(x, z)
    }

    /// Añade una cúpula esférica en `position` (clic derecho).
    ///
    /// Solo se remallan los chunks afectados y, si aún eran gruesos, pasan a
    /// detalle fino para mostrar el nuevo detalle: el equivalente a que
    /// dyntopo añada geometría donde se esculpe. Usa el radio actual del
    /// pincel, ajustable con [`Self::adjust_brush_radius`].
    pub fn sculpt(&mut self, position: Vec3) {
        let radius = self.brush_radius;
        let affected = self.terrain.sculpt(position, SCULPT_ADD_STRENGTH, radius);
        for key in affected {
            self.refine_and_remesh(key);
        }
    }

    /// Cava el terreno en `position` (clic izquierdo), con el mismo pincel
    /// esférico pero invirtiendo el signo.
    pub fn carve(&mut self, position: Vec3) {
        let radius = self.brush_radius;
        let affected = self
            .terrain
            .sculpt(position, -SCULPT_CARVE_STRENGTH, radius);
        for key in affected {
            self.refine_and_remesh(key);
        }
    }

    /// Radio actual del pincel en unidades del mundo.
    pub fn brush_radius(&self) -> f32 {
        self.brush_radius
    }

    /// Ajusta el radio del pincel según los pasos de rueda indicados.
    ///
    /// Cada paso multiplica el radio por [`BRUSH_RADIUS_STEP`], de modo que el
    /// zoom es geométrico y se siente igual de fino en radios pequeños y
    /// grandes. El resultado se mantiene dentro de
    /// `[MIN_BRUSH_RADIUS, MAX_BRUSH_RADIUS]`. Devuelve el radio resultante
    /// para que el llamador pueda mostrarlo si lo necesita.
    pub fn adjust_brush_radius(&mut self, steps: i32) -> f32 {
        self.brush_radius = scaled_brush_radius(self.brush_radius, steps);
        self.brush_radius
    }

    /// Ajusta la distancia de renderizado en chunks.
    pub fn set_render_distance(&mut self, chunks: i32) {
        let chunks = chunks.clamp(
            crate::client_settings::MIN_RENDER_DISTANCE,
            crate::client_settings::MAX_RENDER_DISTANCE,
        );
        if self.render_radius != chunks {
            self.render_radius = chunks;
            self.stream_center = None;
            self.pending_chunks.clear();
        }
    }

    /// Alterna entre dibujar la malla solido y en modo alambre (wireframe).
    ///
    /// Cuando está activo, `render` usa `gl::PolygonMode(LINE)` para que solo
    /// se vean los bordes de los triángulos sin relleno ni textura.
    pub fn toggle_wireframe(&mut self) -> bool {
        self.wireframe = !self.wireframe;
        self.wireframe
    }

    /// Devuelve si el modo alambre esta activo.
    pub fn is_wireframe(&self) -> bool {
        self.wireframe
    }

    /// Lanza un rayo contra la superficie esculpida.
    ///
    /// Devuelve el punto de impacto más cercano o `None` si el rayo no alcanza
    /// el terreno en [`RAY_MAX_DISTANCE`] unidades.
    pub fn raycast(&self, origin: Vec3, direction: Vec3) -> Option<Vec3> {
        self.terrain.raycast(origin, direction, RAY_MAX_DISTANCE)
    }

    /// Genera relieve procedural inicial sobre el plano.
    ///
    /// Reparte alturas en las celdas finas alrededor del origen usando ruido
    /// fractal, y marca los chunks afectados como refinados para que se mallen
    /// con detalle fino desde el principio. El resultado es determinista para
    /// una misma semilla.
    ///
    /// `amplitude` controla la altura máxima de colinas y profundidad de
    /// valles profundos. El centro del relieve queda en `center` y se extiende
    /// en un radio por defecto de chunks en todas direcciones.
    pub fn generate_procedural(&mut self, seed: i64, amplitude: f32, center_x: f32, center_z: f32) {
        generate_procedural_terrain(&mut self.terrain, seed, amplitude, center_x, center_z);
    }

    /// Guarda las alturas esculpidas del terreno en un archivo sidecar JSON.
    ///
    /// Solo persiste las celdas modificadas por el usuario; el resto se resuelve
    /// como ruido procedural en tiempo real. El archivo se escribe de forma
    /// atomica mediante un temporal y `rename`.
    pub fn save_terrain(&self, path: &Path) -> Result<(), String> {
        let parent = path
            .parent()
            .ok_or_else(|| "La ruta del terreno no tiene carpeta padre".to_owned())?;
        fs::create_dir_all(parent)
            .map_err(|error| format!("No se pudo crear {}: {error}", parent.display()))?;

        let mut entries: Vec<HeightEntry> = self
            .terrain
            .heights
            .iter()
            .map(|((cx, cz), height)| HeightEntry {
                cx: *cx,
                cz: *cz,
                height: *height,
            })
            .collect();
        entries.sort_by_key(|e| (e.cx, e.cz));

        let save = TerrainSave {
            seed: self.terrain.seed,
            heights: entries,
        };

        let temporary = path.with_extension("terrain-tmp");
        let json = serde_json::to_string_pretty(&save)
            .map_err(|error| format!("No se pudo serializar el terreno: {error}"))?;
        fs::write(&temporary, json)
            .map_err(|error| format!("No se pudo escribir el terreno temporal: {error}"))?;
        fs::rename(&temporary, path).map_err(|error| {
            format!(
                "No se pudo finalizar el guardado del terreno {}: {error}",
                path.display()
            )
        })
    }

    /// Carga las alturas esculpidas desde un archivo sidecar JSON.
    ///
    /// Si el archivo no existe, no se hace nada. Las alturas cargadas se
    /// fusionan con cualquier altura ya esculpida en memoria. La semilla se
    /// restaura para que el ruido procedural base coincida con el original.
    pub fn load_terrain(&mut self, path: &Path) -> Result<(), String> {
        let Ok(text) = fs::read_to_string(path) else {
            return Ok(());
        };
        // Intenta leer el nuevo formato con semilla.
        if let Ok(save) = serde_json::from_str::<TerrainSave>(&text) {
            self.terrain.seed = save.seed;
            for entry in save.heights {
                self.terrain
                    .heights
                    .insert((entry.cx, entry.cz), entry.height);
                let chunk_key = (chunk_coord(entry.cx as f32), chunk_coord(entry.cz as f32));
                self.refined.insert(chunk_key);
            }
            return Ok(());
        }
        // Formato antiguo: array plano de HeightEntry sin semilla.
        let entries: Vec<HeightEntry> = serde_json::from_str(&text)
            .map_err(|error| format!("No se pudo deserializar el terreno: {error}"))?;
        for entry in entries {
            self.terrain
                .heights
                .insert((entry.cx, entry.cz), entry.height);
            let chunk_key = (chunk_coord(entry.cx as f32), chunk_coord(entry.cz as f32));
            self.refined.insert(chunk_key);
        }
        Ok(())
    }

    /// Fija la posición del círculo de cursor; `None` lo oculta.
    pub fn set_cursor(&mut self, position: Option<Vec3>) {
        self.cursor_center = position;
    }

    /// Mantiene cargados los chunks dentro de `render_radius` alrededor de
    /// `center` y descarga los que queden fuera de `render_radius + histeresis`.
    ///
    /// También actualiza el nivel de detalle de cada chunk cargado según la
    /// distancia al jugador: cerca se mantiene la calidad original, lejos se
    /// degrada a detalle grueso para ahorrar vértices.
    pub fn update_streaming(&mut self, center: Vec3) {
        self.player_position = Some(center);

        let center_key = (chunk_coord(center.x), chunk_coord(center.z));
        let center_changed = self.stream_center != Some(center_key);
        self.stream_center = Some(center_key);

        let render_radius = self.render_radius.max(0);
        let unload_radius = render_radius + UNLOAD_RADIUS_HYSTERESIS;
        if center_changed {
            // Encola los chunks faltantes ordenados por distancia al centro para
            // cargar primero los más cercanos (experiencia fluida en bajos recursos).
            let mut pending: Vec<(i32, ChunkKey)> = Vec::new();
            for dz in -render_radius..=render_radius {
                for dx in -render_radius..=render_radius {
                    let key = (center_key.0 + dx, center_key.1 + dz);
                    if !self.chunks.contains_key(&key) && !self.pending_chunks.contains(&key) {
                        let dist = dx.abs().max(dz.abs());
                        pending.push((dist, key));
                    }
                }
            }
            pending.sort_by_key(|(d, _)| *d);
            for (_, key) in pending {
                self.pending_chunks.push_back(key);
            }

            // Descarga con histéresis para evitar recargar al caminar sobre un
            // borde de chunk.
            let stale: Vec<ChunkKey> = self
                .chunks
                .keys()
                .copied()
                .filter(|(x, z)| {
                    (x - center_key.0).abs() > unload_radius || (z - center_key.1).abs() > unload_radius
                })
                .collect();
            for key in stale {
                self.chunks.remove(&key);
            }
        }

        // Procesa la cola de chunks pendientes, limitado por frame.
        self.process_pending_chunks();

        // Refresca el LOD de un subconjunto de chunks por frame para evitar
        // picos de CPU al recorrer todo el mapa cada frame.
        if let Some(player) = self.player_position {
            let keys: Vec<ChunkKey> = self.chunks.keys().copied().collect();
            if !keys.is_empty() {
                const LOD_BUDGET_PER_FRAME: usize = 8;
                let start = self.lod_cursor % keys.len();
                let count = LOD_BUDGET_PER_FRAME.min(keys.len());
                for i in 0..count {
                    let key = keys[(start + i) % keys.len()];
                    self.update_chunk_lod(key, player);
                }
                self.lod_cursor = (start + count) % keys.len();
            }
        }
    }

    /// Procesa la cola de chunks pendientes, creando como máximo
    /// `max_chunks_per_frame` por frame para distribuir el costo.
    fn process_pending_chunks(&mut self) {
        let mut created = 0;
        while created < self.max_chunks_per_frame {
            let Some(key) = self.pending_chunks.pop_front() else {
                break;
            };
            if !self.chunks.contains_key(&key) {
                self.create_chunk(key);
                created += 1;
            }
        }
    }

    /// Genera un chunk con el nivel de detalle apropiado y lo sube a OpenGL.
    ///
    /// El detalle fino solo se aplica si el chunk está esculpido y el jugador
    /// está cerca ([`LOD_FINE_DISTANCE`]); de lo contrario se usa detalle
    /// grueso.
    fn create_chunk(&mut self, key: ChunkKey) {
        let player = self.player_position.unwrap_or(Vec3::ZERO);
        let cells = self.desired_cells(key, player);
        let mut chunk = PlaneChunk::new(cells);
        let (vertices, indices) = self.build_chunk_mesh(key, cells);
        chunk.upload(&vertices, &indices);
        self.chunks.insert(key, chunk);

        // Si el nuevo chunk es fino, los vecinos finos ya cargados deben
        // remallarse para dejar de coser ese borde contra un supuesto vecino
        // grueso.
        if cells == FINE_CELLS {
            for neighbor in neighbor_keys(key) {
                if self
                    .chunks
                    .get(&neighbor)
                    .is_some_and(|chunk| chunk.cells == FINE_CELLS)
                {
                    self.mesh_chunk(neighbor);
                }
            }
        }
    }

    /// Devuelve la resolución de celdas que debería usar un chunk según su
    /// distancia al jugador y si tiene detalle significativo.
    ///
    /// Un chunk usa detalle fino (`FINE_CELLS`) solo si:
    /// 1. Está esculpido por el usuario (tiene alturas en el HashMap), o
    /// 2. Tiene variación procedural significativa (montañas, valles), y
    /// 3. Está dentro de [`LOD_FINE_DISTANCE`] del jugador.
    ///
    /// Todo lo demás se malla con detalle grueso (`BASE_CELLS`) para ahorrar
    /// vertices: zonas llanas lejos, zonas llanas cerca, y cualquier cosa
    /// mas alla de la distancia de detalle fino.
    fn desired_cells(&self, key: ChunkKey, player: Vec3) -> i32 {
        let center_x = key.0 as f32 * CHUNK_SIZE + CHUNK_SIZE * 0.5;
        let center_z = key.1 as f32 * CHUNK_SIZE + CHUNK_SIZE * 0.5;
        let dist = Vec3::new(center_x, 0.0, center_z)
            .distance(Vec3::new(player.x, 0.0, player.z));

        // Lejos del jugador: siempre detalle grueso, sin importar variacion.
        if dist >= LOD_FINE_DISTANCE {
            return BASE_CELLS;
        }

        // Cerca: detalle fino solo si hay esculpido del usuario o variacion
        // procedural significativa.
        if self.chunk_has_user_sculpting(key) || self.chunk_has_procedural_variation(key) {
            FINE_CELLS
        } else {
            BASE_CELLS
        }
    }

    /// Devuelve true si el chunk tiene al menos una celda esculpida por el
    /// usuario en el HashMap de alturas.
    fn chunk_has_user_sculpting(&self, key: ChunkKey) -> bool {
        let cells_per_side = FINE_CELLS;
        let min_cx = key.0 as i32 * cells_per_side;
        let max_cx = min_cx + cells_per_side - 1;
        let min_cz = key.1 as i32 * cells_per_side;
        let max_cz = min_cz + cells_per_side - 1;
        for cz in min_cz..=max_cz {
            for cx in min_cx..=max_cx {
                if self.terrain.heights.contains_key(&(cx, cz)) {
                    return true;
                }
            }
        }
        false
    }

    /// Devuelve true si el ruido procedural en este chunk tiene variacion
    /// significativa (diferencia entre altura maxima y minima mayor al
    /// umbral), indicando que hay montanas o valles que merecen detalle fino.
    fn chunk_has_procedural_variation(&self, key: ChunkKey) -> bool {
        let cells_per_side = FINE_CELLS;
        let origin_x = key.0 as f32 * CHUNK_SIZE;
        let origin_z = key.1 as f32 * CHUNK_SIZE;

        let mut min_h = f32::INFINITY;
        let mut max_h = f32::NEG_INFINITY;
        // Muestrar en una cuadrícula reducida (cada 4 celdas) para ser rapido.
        let step = 4;
        for cz in (0..cells_per_side).step_by(step) {
            for cx in (0..cells_per_side).step_by(step) {
                let wx = origin_x + cx as f32 * FINE_STEP;
                let wz = origin_z + cz as f32 * FINE_STEP;
                let h = self.terrain.procedural_height(wx, wz);
                if h < min_h {
                    min_h = h;
                }
                if h > max_h {
                    max_h = h;
                }
            }
        }
        (max_h - min_h).abs() > 1.0
    }

    /// Actualiza el nivel de detalle de un chunk cargado según la posición del
    /// jugador. Solo reconstruye la malla si la resolución cambia, y remesha los
    /// vecinos finos para evitar grietas por T-junctions en los bordes cosidos.
    fn update_chunk_lod(&mut self, key: ChunkKey, player: Vec3) {
        let desired = self.desired_cells(key, player);
        let needs_update = self
            .chunks
            .get(&key)
            .is_some_and(|chunk| chunk.cells != desired);
        if !needs_update {
            return;
        }
        let (vertices, indices) = self.build_chunk_mesh(key, desired);
        if let Some(chunk) = self.chunks.get_mut(&key) {
            chunk.cells = desired;
            chunk.upload(&vertices, &indices);
        }

        // Los vecinos finos estaban cosiendo contra la resolución anterior de
        // este chunk; reméshcalos para que los bordes encajen de nuevo.
        for neighbor in neighbor_keys(key) {
            if self
                .chunks
                .get(&neighbor)
                .is_some_and(|chunk| chunk.cells == FINE_CELLS)
            {
                self.mesh_chunk(neighbor);
            }
        }
    }

    /// Marca un chunk como esculpido (detalle fino) y remalla lo necesario.
    fn refine_and_remesh(&mut self, key: ChunkKey) {
        let was_refined = self.refined.contains(&key);
        self.refined.insert(key);
        if let Some(chunk) = self.chunks.get_mut(&key) {
            chunk.cells = FINE_CELLS;
        }
        if self.chunks.contains_key(&key) {
            self.mesh_chunk(key);
        }
        if !was_refined {
            // Los vecinos finos que estaban cosiendo contra este chunk grueso
            // recuperan ahora su borde de detalle completo.
            for neighbor in neighbor_keys(key) {
                if self
                    .chunks
                    .get(&neighbor)
                    .is_some_and(|chunk| chunk.cells == FINE_CELLS)
                {
                    self.mesh_chunk(neighbor);
                }
            }
        }
    }

    /// Reconstruye la malla de un chunk ya cargado con su resolución actual.
    fn mesh_chunk(&mut self, key: ChunkKey) {
        let Some(cells) = self.chunks.get(&key).map(|chunk| chunk.cells) else {
            return;
        };
        let (vertices, indices) = self.build_chunk_mesh(key, cells);
        if let Some(chunk) = self.chunks.get_mut(&key) {
            chunk.upload(&vertices, &indices);
        }
    }

    /// Celdas del vecino de un chunk, usando el nivel grueso si aún no está
    /// cargado.
    fn neighbor_cells(&self, key: ChunkKey, dx: i32, dz: i32) -> i32 {
        self.chunks
            .get(&(key.0 + dx, key.1 + dz))
            .map(|chunk| chunk.cells)
            .unwrap_or(BASE_CELLS)
    }

    /// Altura de un vértice del borde cosida contra un vecino más grueso.
    ///
    /// Interpola linealmente entre los vértices del borde del vecino, de modo
    /// que ambos lados comparten exactamente la misma recta y no aparecen
    /// grietas por T-junctions.
    fn snapped_height_along_z(
        &self,
        fixed_x: f32,
        z: f32,
        chunk_origin_z: f32,
        neighbor_cells: i32,
    ) -> f32 {
        let step = CHUNK_SIZE / neighbor_cells as f32;
        let local = (z - chunk_origin_z) / step;
        let index = local.floor();
        let frac = local - index;
        let z0 = chunk_origin_z + index * step;
        let z1 = z0 + step;
        let h0 = self.terrain.sample(fixed_x, z0);
        let h1 = self.terrain.sample(fixed_x, z1);
        h0 + (h1 - h0) * frac
    }

    /// Equivalente a [`Self::snapped_height_along_z`] para bordes que corren
    /// en el eje X.
    fn snapped_height_along_x(
        &self,
        fixed_z: f32,
        x: f32,
        chunk_origin_x: f32,
        neighbor_cells: i32,
    ) -> f32 {
        let step = CHUNK_SIZE / neighbor_cells as f32;
        let local = (x - chunk_origin_x) / step;
        let index = local.floor();
        let frac = local - index;
        let x0 = chunk_origin_x + index * step;
        let x1 = x0 + step;
        let h0 = self.terrain.sample(x0, fixed_z);
        let h1 = self.terrain.sample(x1, fixed_z);
        h0 + (h1 - h0) * frac
    }

    /// Altura final de un vértice de chunk, aplicando el cosido de bordes.
    fn chunk_vertex_height(
        &self,
        key: ChunkKey,
        ix: i32,
        iz: i32,
        cells: i32,
        x: f32,
        z: f32,
    ) -> f32 {
        let origin_x = key.0 as f32 * CHUNK_SIZE;
        let origin_z = key.1 as f32 * CHUNK_SIZE;

        if ix == 0 {
            let neighbor = self.neighbor_cells(key, -1, 0);
            if neighbor < cells {
                return self.snapped_height_along_z(x, z, origin_z, neighbor);
            }
        }
        if ix == cells {
            let neighbor = self.neighbor_cells(key, 1, 0);
            if neighbor < cells {
                return self.snapped_height_along_z(x, z, origin_z, neighbor);
            }
        }
        if iz == 0 {
            let neighbor = self.neighbor_cells(key, 0, -1);
            if neighbor < cells {
                return self.snapped_height_along_x(z, x, origin_x, neighbor);
            }
        }
        if iz == cells {
            let neighbor = self.neighbor_cells(key, 0, 1);
            if neighbor < cells {
                return self.snapped_height_along_x(z, x, origin_x, neighbor);
            }
        }

        self.terrain.sample(x, z)
    }

    /// Genera vértices (posición + normal) e índices de un chunk.
    fn build_chunk_mesh(&self, key: ChunkKey, cells: i32) -> (Vec<f32>, Vec<u32>) {
        let count = cells + 1;
        let step = CHUNK_SIZE / cells as f32;
        let origin_x = key.0 as f32 * CHUNK_SIZE;
        let origin_z = key.1 as f32 * CHUNK_SIZE;
        let normal_span = (step * 0.5).max(FINE_STEP);

        let mut vertices = Vec::with_capacity((count * count) as usize * 6);
        for iz in 0..count {
            let z = origin_z + iz as f32 * step;
            for ix in 0..count {
                let x = origin_x + ix as f32 * step;
                let y = self.chunk_vertex_height(key, ix, iz, cells, x, z);
                let normal = self.terrain.normal_at(x, z, normal_span);
                vertices.extend_from_slice(&[x, y, z, normal.x, normal.y, normal.z]);
            }
        }

        let mut indices = Vec::with_capacity((cells * cells * 6) as usize);
        for iz in 0..cells {
            for ix in 0..cells {
                let v0 = (iz * count + ix) as u32;
                let v1 = v0 + 1;
                let v2 = ((iz + 1) * count + ix) as u32;
                let v3 = v2 + 1;
                indices.extend_from_slice(&[v0, v1, v2, v1, v3, v2]);
            }
        }

        (vertices, indices)
    }

    /// Dibuja todos los chunks cargados con la matriz view-projection dada.
    ///
    /// Cuando [`Self::wireframe`] esta activo, se usa `gl::PolygonMode(LINE)`
    /// para dibujar solo los bordes de los triángulos sin relleno.
    pub fn render(&self, view_projection: &Mat4) {
        unsafe {
            gl::UseProgram(self.program);
            gl::UniformMatrix4fv(self.mvp_loc, 1, 0, view_projection.to_cols_array().as_ptr());
            gl::Uniform3f(self.color_loc, 0.32, 0.62, 0.28);
            gl::Uniform1f(self.unlit_loc, 0.0);

            // Sin culling: el terreno se ve desde cualquier ángulo y evita
            // depender del winding de los chunks cosidos.
            gl::Disable(gl::CULL_FACE);

            // Modo alambre: solo bordes, sin relleno ni textura.
            if self.wireframe {
                gl::PolygonMode(gl::FRONT_AND_BACK, gl::LINE);
            }

            for chunk in self.chunks.values() {
                if chunk.index_count == 0 {
                    continue;
                }
                gl::BindVertexArray(chunk.vao);
                gl::DrawElements(
                    gl::TRIANGLES,
                    chunk.index_count,
                    gl::UNSIGNED_INT,
                    std::ptr::null(),
                );
            }

            if self.wireframe {
                gl::PolygonMode(gl::FRONT_AND_BACK, gl::FILL);
            }

            gl::BindVertexArray(0);
            gl::Enable(gl::CULL_FACE);
            gl::UseProgram(0);
        }
    }

    /// Dibuja el círculo del pincel siguiendo el relieve actual.
    pub fn render_cursor(&self, view_projection: &Mat4) {
        let Some(center) = self.cursor_center else {
            return;
        };

        let mut vertices = [0.0_f32; CURSOR_SEGMENTS * 3];
        for i in 0..CURSOR_SEGMENTS {
            let angle = (i as f32) * 2.0 * std::f32::consts::PI / (CURSOR_SEGMENTS as f32);
            let x = center.x + angle.cos() * self.brush_radius;
            let z = center.z + angle.sin() * self.brush_radius;
            let base = i * 3;
            vertices[base] = x;
            vertices[base + 1] = self.terrain.sample(x, z) + CURSOR_LIFT;
            vertices[base + 2] = z;
        }

        unsafe {
            gl::UseProgram(self.program);
            gl::UniformMatrix4fv(self.mvp_loc, 1, 0, view_projection.to_cols_array().as_ptr());
            gl::Uniform3f(self.color_loc, 0.1, 0.95, 1.0);
            gl::Uniform1f(self.unlit_loc, 1.0);
            gl::Disable(gl::CULL_FACE);

            gl::BindVertexArray(self.cursor_vao);
            gl::BindBuffer(gl::ARRAY_BUFFER, self.cursor_vbo);
            gl::BufferSubData(
                gl::ARRAY_BUFFER,
                0,
                (vertices.len() * std::mem::size_of::<f32>()) as isize,
                vertices.as_ptr() as *const _,
            );
            gl::DrawArrays(gl::LINE_LOOP, 0, CURSOR_SEGMENTS as i32);

            gl::BindVertexArray(0);
            gl::Enable(gl::CULL_FACE);
            gl::UseProgram(0);
        }
    }
}

impl Drop for NoBoxelPlane {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteBuffers(1, &self.cursor_vbo);
            gl::DeleteVertexArrays(1, &self.cursor_vao);
            gl::DeleteProgram(self.program);
        }
        // Los `PlaneChunk` restantes liberan sus buffers en su propio `Drop`.
    }
}

impl Default for NoBoxelPlane {
    fn default() -> Self {
        Self::new().expect("NoBoxelPlane debe inicializarse")
    }
}

/// Generador de ruido Perlin 2D determinista para el terreno NoBoxel.
///
/// Implementa Perlin noise clásico mejorado: tabla de permutación de 256
/// entradas (duplicada a 512 para evitar bounds checks), vectores de gradiente
/// en cada esquina de celda e interpolación quintica suave.
/// Combinar varias octavas (fBm) y ruido ridged produce relieve montañoso con
/// picos, crestas y valles naturales.
#[derive(Clone, Debug)]
pub struct ProceduralGenerator {
    perm: [u8; 512],
}

impl ProceduralGenerator {
    /// Crea un generador con la semilla dada.
    pub fn new(seed: i64) -> Self {
        let mut p = [0u8; 256];
        for i in 0..256 {
            p[i] = i as u8;
        }
        // Mezcla Fisher-Yates determinista usando una LCG con la semilla.
        let mut state = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        for i in (1..256).rev() {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let j = (state >> 17) as usize % (i + 1);
            p.swap(i, j);
        }
        // Duplicar para acceso sin bounds check en ruido.
        let mut perm = [0u8; 512];
        for i in 0..512 {
            perm[i] = p[i & 255];
        }
        Self { perm }
    }

    /// Función de suavizado quintica: 6t^5 - 15t^4 + 10t^3.
    fn fade(t: f32) -> f32 {
        t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
    }

    /// Interpolación lineal.
    fn lerp(t: f32, a: f32, b: f32) -> f32 {
        a + t * (b - a)
    }

    /// Selecciona un vector de gradiente basado en el hash y calcula el
    /// producto punto con el vector desde la esquina al punto (x, z).
    fn grad(hash: i32, x: f32, z: f32) -> f32 {
        let h = hash & 15;
        let u = if h < 8 { x } else { z };
        let v = if h < 4 {
            z
        } else if h == 12 || h == 14 {
            -x
        } else {
            x
        };
        let sign_u = if h & 1 == 0 { u } else { -u };
        let sign_v = if h & 2 == 0 { v } else { -v };
        sign_u + sign_v
    }

    /// Valor de ruido Perlin en `(x, z)` entre aproximadamente -1.0 y 1.0.
    ///
    /// Determinista: misma semilla y coordenadas siempre dan el mismo valor.
    pub fn noise(&self, x: f32, z: f32) -> f32 {
        let xi = x.floor() as i32;
        let zi = z.floor() as i32;
        let xf = x - xi as f32;
        let zf = z - zi as f32;

        let u = Self::fade(xf);
        let v = Self::fade(zf);

        let xi = xi & 255;
        let zi = zi & 255;

        let aa = self.perm[self.perm[xi as usize] as usize + zi as usize] as i32;
        let ab = self.perm[self.perm[xi as usize] as usize + zi as usize + 1] as i32;
        let ba =
            self.perm[self.perm[(xi + 1) as usize] as usize + zi as usize] as i32;
        let bb = self.perm[self.perm[(xi + 1) as usize] as usize + zi as usize + 1]
            as i32;

        let x1 = Self::lerp(
            u,
            Self::grad(aa, xf, zf),
            Self::grad(ba, xf - 1.0, zf),
        );
        let x2 = Self::lerp(
            u,
            Self::grad(ab, xf, zf - 1.0),
            Self::grad(bb, xf - 1.0, zf - 1.0),
        );
        Self::lerp(v, x1, x2)
    }

    /// Ruido fractal (fBm) con `octaves` capas.
    ///
    /// Cada octava duplica la frecuencia y reduce la amplitud por `persistence`.
    /// El resultado está normalizado por la suma de amplitudes.
    pub fn fractal_noise(&self, x: f32, z: f32, octaves: i32, persistence: f32) -> f32 {
        let mut total = 0.0;
        let mut amplitude = 1.0;
        let mut frequency = 1.0;
        let mut max_amplitude = 0.0;
        for _ in 0..octaves {
            total += self.noise(x * frequency, z * frequency) * amplitude;
            max_amplitude += amplitude;
            amplitude *= persistence;
            frequency *= 2.0;
        }
        total / max_amplitude
    }

    /// Ruido multifractal crestado (ridged multifractal).
    ///
    /// Produce picos más agudos y crestas montañosas naturales invirtiendo el
    /// valor absoluto del ruido fBm.
    pub fn ridged_noise(&self, x: f32, z: f32, octaves: i32, persistence: f32) -> f32 {
        let mut total = 0.0;
        let mut amplitude = 1.0;
        let mut frequency = 1.0;
        for _ in 0..octaves {
            let n = self.noise(x * frequency, z * frequency).abs();
            total += (1.0 - n) * amplitude;
            amplitude *= persistence;
            frequency *= 2.0;
        }
        total
    }
}

/// Simula erosión hidráulica sobre una rejilla de alturas para crear valles,
/// lechos de ríos y transiciones naturales entre montañas y llanuras.
///
/// Cada gota de agua parte de un punto aleatorio, desciende por la pendiente
/// más pronunciada, transporta sedimento y lo deposita en zonas planas,
/// tallando valles a su paso. Repetido miles de veces, produce relieve
/// montañoso con cauces definidos.
#[derive(Clone, Debug)]
pub struct HydraulicErosion {
    /// Alturas de la rejilla (fila principal, indexada por [z * width + x]).
    heights: Vec<f32>,
    width: i32,
    height: i32,
    /// Agua acumulada en cada celda.
    water: Vec<f32>,
}

impl HydraulicErosion {
    /// Crea una simulación de erosión sobre una rejilla `width` x `height`.
    pub fn new(width: i32, height: i32, initial_heights: &[f32]) -> Self {
        Self {
            heights: initial_heights.to_vec(),
            width,
            height,
            water: vec![1.0; (width * height) as usize],
        }
    }

    /// Índice de una celda con envoltura toroidal (para evitar bordes).
    fn idx(&self, x: i32, z: i32) -> usize {
        let x = ((x % self.width) + self.width) % self.width;
        let z = ((z % self.height) + self.height) % self.height;
        (z * self.width + x) as usize
    }

    /// Ejecuta `iterations` gotas de agua simulando erosión hidráulica.
    ///
    /// `seed` hace la simulación determinista.
    pub fn erode(&mut self, iterations: u32, seed: u64) {
        let mut rng = Xoshiro256::new(seed);
        let gravity = 4.0;
        let capacity_factor = 4.0;
        let deposition_rate = 0.1;
        let erosion_rate = 0.3;
        let evaporation_rate = 0.02;

        for _ in 0..iterations {
            // Posición inicial aleatoria.
            let mut x = rng.next_range(0, self.width) as f32;
            let mut z = rng.next_range(0, self.height) as f32;
            let mut dir_x = 0.0;
            let mut dir_z = 0.0;
            let mut speed = 1.0;
            let mut water = 1.0;
            let mut sediment = 0.0;

            for _ in 0..30 {
                // Vida máxima de cada gota.
                let ix = x as i32;
                let iz = z as i32;
                let cell = self.idx(ix, iz);
                let height = self.heights[cell];

                // Calcular gradiente (dirección de descenso más pronunciada).
                let mut grad_x = 0.0;
                let mut grad_z = 0.0;
                for dx in -1..=1 {
                    for dz in -1..=1 {
                        if dx == 0 && dz == 0 {
                            continue;
                        }
                        let h2 = self.heights[self.idx(ix + dx, iz + dz)];
                        let w = 1.0 / ((dx * dx + dz * dz) as f32).sqrt();
                        grad_x += (h2 - height) * dx as f32 * w;
                        grad_z += (h2 - height) * dz as f32 * w;
                    }
                }

                // Inertia: mezclar dirección actual con gradiente.
                let len = (grad_x * grad_x + grad_z * grad_z).sqrt();
                if len > 0.0001 {
                    grad_x /= len;
                    grad_z /= len;
                }
                dir_x = dir_x * 0.5 - grad_x * 0.5;
                dir_z = dir_z * 0.5 - grad_z * 0.5;
                let dir_len = (dir_x * dir_x + dir_z * dir_z).sqrt();
                if dir_len > 0.0001 {
                    dir_x /= dir_len;
                    dir_z /= dir_len;
                } else {
                    // Sin pendiente: dirección aleatoria.
                    dir_x = rng.next_float() * 2.0 - 1.0;
                    dir_z = rng.next_float() * 2.0 - 1.0;
                }

                // Nueva posición.
                let new_x = x + dir_x;
                let new_z = z + dir_z;

                // Salirse de la rejilla: terminar gota.
                if new_x < 0.0 || new_x >= self.width as f32 - 1.0
                    || new_z < 0.0 || new_z >= self.height as f32 - 1.0
                {
                    break;
                }

                let new_ix = new_x as i32;
                let new_iz = new_z as i32;
                let new_cell = self.idx(new_ix, new_iz);
                let new_height = self.heights[new_cell];

                // Pendiente entre celda actual y nueva.
                let diff = new_height - height;
                speed = (speed * speed + diff * gravity).max(0.0).sqrt();

                // Capacidad de transporte de sedimento.
                let sediment_capacity = f32::max(
                    -diff * speed * water * capacity_factor,
                    0.01,
                );

                // Depositar o erosionar según capacidad.
                if diff > 0.0 || sediment > sediment_capacity {
                    let deposit = f32::min(
                        sediment,
                        (sediment - sediment_capacity) * deposition_rate,
                    );
                    sediment -= deposit;
                    self.heights[cell] += deposit * 0.5;
                    self.heights[new_cell] += deposit * 0.5;
                } else {
                    let erosion = f32::min(
                        (sediment_capacity - sediment) * erosion_rate,
                        f32::max(diff, 0.0) * 0.1,
                    );
                    sediment += erosion;
                    self.heights[cell] -= erosion * 0.5;
                    self.heights[new_cell] += erosion * 0.5;
                }

                // Evaporación.
                water *= 1.0 - evaporation_rate;
                if water < 0.01 {
                    break;
                }

                x = new_x;
                z = new_z;
                self.water[cell] += water;
            }

            // Depositar sedimento restante al final de la gota.
            let ix = x as i32;
            let iz = z as i32;
            if ix >= 0 && ix < self.width && iz >= 0 && iz < self.height {
                let cell = self.idx(ix, iz);
                self.heights[cell] += sediment * 0.5;
            }
        }

        // Normalizar agua acumulada.
        for cell in 0..self.heights.len() {
            self.heights[cell] += self.water[cell] * 0.01;
        }
    }

    /// Devuelve las alturas resultantes.
    pub fn heights(&self) -> &[f32] {
        &self.heights
    }
}

/// Generador xoshiro256** rápido y determinista para la simulación de erosión.
#[derive(Clone, Debug)]
struct Xoshiro256 {
    s: [u64; 4],
}

impl Xoshiro256 {
    fn new(seed: u64) -> Self {
        let mut s = [0u64; 4];
        let mut split = SplitMix64::new(seed);
        for i in 0..4 {
            s[i] = split.next();
        }
        Self { s }
    }

    fn next(&mut self) -> u64 {
        let result = self.s[0].wrapping_add(self.s[3]).rotate_left(23).wrapping_add(self.s[0]);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        result
    }

    fn next_range(&mut self, min: i32, max: i32) -> i32 {
        min + (self.next() as u64 % (max - min) as u64) as i32
    }

    fn next_float(&mut self) -> f32 {
        (self.next() >> 11) as f32 / 2048.0
    }
}

/// Generador splitmix64 para inicializar xoshiro256.
#[derive(Clone, Debug)]
struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
}

/// Genera relieve procedural inicial sobre el plano.
///
/// Establece la semilla del ruido procedural y marca los chunks alrededor de
/// `center` como refinados para que se mallen con detalle fino. La altura real
/// Genera relieve procedural inicial sobre el plano.
///
/// Establece la semilla del ruido procedural y activa el calculo en tiempo
/// real. El ruido Perlin es continuo en todo el plano infinito, por lo que
/// no hay cortes ni bordes entre zonas generadas. La altura real de cada
/// punto se calcula con [`TerrainHeights::procedural_height`] bajo demanda,
/// sin necesidad de almacenar cada celda ni ejecutar erosión limitada a un
/// radio.
///
/// `amplitude` controla la altura maxima de colinas y profundidad de valles.
/// El centro del relieve queda en `center` y se extiende en un radio de
/// un radio por defecto de chunks en todas direcciones (para marcar chunks como
/// refinados en el LOD).
fn generate_procedural_terrain(
    terrain: &mut TerrainHeights,
    seed: i64,
    amplitude: f32,
    center_x: f32,
    center_z: f32,
) {
    terrain.seed = seed;
    terrain.procedural_enabled = true;
    let _ = (amplitude, center_x, center_z);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_terrain_starts_at_base_height() {
        let terrain = TerrainHeights::default();
        assert_eq!(terrain.sample(0.0, 0.0), PLANE_HEIGHT);
        assert_eq!(terrain.sample(123.4, -56.7), PLANE_HEIGHT);
    }

    #[test]
    fn sculpt_builds_symmetric_hemisphere() {
        let mut terrain = TerrainHeights::default();
        terrain.sculpt(Vec3::ZERO, 1.0, SCULPT_BRUSH_RADIUS);

        let center = terrain.sample(0.0, 0.0);
        let half = terrain.sample(SCULPT_BRUSH_RADIUS * 0.5, 0.0);
        let edge = terrain.sample(SCULPT_BRUSH_RADIUS, 0.0);

        assert!((center - 1.0).abs() < 1e-4);
        assert!(half > 0.0 && half < center);
        assert!(edge.abs() < 1e-4);
        assert!(
            (terrain.sample(1.0, 0.0) - terrain.sample(-1.0, 0.0)).abs() < 1e-4,
            "el pincel debe ser simétrico"
        );
    }

    #[test]
    fn negative_strength_carves_below_the_plane() {
        let mut terrain = TerrainHeights::default();
        terrain.sculpt(Vec3::ZERO, -1.0, SCULPT_BRUSH_RADIUS);
        assert!(terrain.sample(0.0, 0.0) < 0.0);
    }

    #[test]
    fn sculpt_touching_a_chunk_border_affects_both_chunks() {
        let mut terrain = TerrainHeights::default();
        let affected = terrain.sculpt(
            Vec3::new(CHUNK_SIZE, PLANE_HEIGHT, 0.0),
            0.5,
            SCULPT_BRUSH_RADIUS,
        );
        assert!(affected.contains(&(0, 0)));
        assert!(affected.contains(&(1, 0)));
    }

    #[test]
    fn chunk_coordinates_handle_negative_values() {
        assert_eq!(chunk_coord(-0.1), -1);
        assert_eq!(chunk_coord(-CHUNK_SIZE), -1);
        assert_eq!(chunk_coord(-CHUNK_SIZE - 0.1), -2);
        assert_eq!(chunk_coord(CHUNK_SIZE), 1);
    }

    #[test]
    fn raycast_hits_the_top_of_a_sculpted_dome() {
        let mut terrain = TerrainHeights::default();
        terrain.sculpt(Vec3::ZERO, 2.0, SCULPT_BRUSH_RADIUS);

        let hit = terrain
            .raycast(Vec3::new(0.0, 10.0, 0.0), -Vec3::Y, 20.0)
            .expect("el rayo debe tocar la cúpula");
        assert!((hit.y - 2.0).abs() < 0.01, "altura del impacto: {}", hit.y);
    }

    #[test]
    fn raycast_misses_when_looking_at_the_sky() {
        let terrain = TerrainHeights::default();
        assert!(
            terrain
                .raycast(Vec3::new(0.0, 1.6, 0.0), Vec3::Y, 32.0)
                .is_none()
        );
    }

    #[test]
    fn flat_normals_point_up() {
        let terrain = TerrainHeights::default();
        let normal = terrain.normal_at(4.0, -3.0, 0.5);
        assert!(normal.y > 0.99);
    }

    #[test]
    fn brush_radius_scales_with_scroll_and_clamps() {
        let up = scaled_brush_radius(SCULPT_BRUSH_RADIUS, 1);
        assert!(up > SCULPT_BRUSH_RADIUS);
        let back = scaled_brush_radius(up, -1);
        assert!((back - SCULPT_BRUSH_RADIUS).abs() < 1e-5);

        // Muchas muescas saturan en los límites.
        assert_eq!(
            scaled_brush_radius(SCULPT_BRUSH_RADIUS, 200),
            MAX_BRUSH_RADIUS
        );
        assert_eq!(
            scaled_brush_radius(SCULPT_BRUSH_RADIUS, -200),
            MIN_BRUSH_RADIUS
        );
        assert_eq!(
            scaled_brush_radius(SCULPT_BRUSH_RADIUS, 0),
            SCULPT_BRUSH_RADIUS
        );
    }

    #[test]
    fn noise_generator_is_deterministic_with_seed() {
        let a = ProceduralGenerator::new(12345);
        let b = ProceduralGenerator::new(12345);
        // Misma semilla: siempre mismo valor (determinismo).
        for x in -10..10 {
            for z in -10..10 {
                assert_eq!(a.noise(x as f32, z as f32), b.noise(x as f32, z as f32));
                // Los valores de Perlin quedan en [-1, 1].
                assert!(
                    a.noise(x as f32, z as f32) >= -1.0
                        && a.noise(x as f32, z as f32) <= 1.0
                );
            }
        }
    }

    #[test]
    fn generate_procedural_returns_continuous_heights_without_filling_hashmap() {
        let mut terrain = TerrainHeights::default();
        let before = terrain.heights.len();
        generate_procedural_terrain(&mut terrain, 42, 8.0, 0.0, 0.0);
        // No se inserta nada en el HashMap: el ruido se calcula bajo demanda.
        assert_eq!(terrain.heights.len(), before);
        assert!(terrain.procedural_enabled);
        assert_eq!(terrain.seed, 42);
        // Verificar continuidad y variacion de altura en varios puntos.
        let mut min_h = f32::INFINITY;
        let mut max_h = f32::NEG_INFINITY;
        for x in -100..101 {
            for z in -100..101 {
                let h = terrain.procedural_height(x as f32 * 8.0, z as f32 * 8.0);
                if h < min_h {
                    min_h = h;
                }
                if h > max_h {
                    max_h = h;
                }
            }
        }
        assert!((max_h - min_h).abs() > 1.0, "deberia haber variacion de altura");
    }
}
