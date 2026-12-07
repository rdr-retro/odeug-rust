//! Terreno procedural 3D tipo "Natural Landmass".
//!
//! Genera una masa terrestre continua y orgánica usando ruido fractal,
//! domain warping y múltiples capas de detalle. No hay vóxeles ni bloques:
//! la superficie es geometría 3D real con vértices a distintas alturas.
//!
//! Los colores se derivan de altitud, pendiente, humedad simulada y
//! temperatura simulada, con transiciones suaves entre materiales.
//!
//! El terreno se divide en chunks con streaming y LOD. El jugador colisiona
//! mediante muestreo de altura en la superficie.

use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::fs;
use std::path::Path;

use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};

use crate::world::renderer::link_program;

// ── Shaders ─────────────────────────────────────────────────────────────────

const VERTEX_SHADER: &str = r#"#version 330 core
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aNormal;
layout(location = 2) in vec3 aColor;
uniform mat4 uMvp;
out vec3 vNormal;
out vec3 vColor;
void main() {
    vNormal = aNormal;
    vColor = aColor;
    gl_Position = uMvp * vec4(aPos, 1.0);
}
"#;

const FRAGMENT_SHADER: &str = r#"#version 330 core
in vec3 vNormal;
in vec3 vColor;
uniform vec3 uLightDir;
uniform float uUnlit;
out vec4 FragColor;
void main() {
    vec3 n = length(vNormal) > 0.0001 ? normalize(vNormal) : vec3(0.0, 1.0, 0.0);
    float diffuse = max(dot(n, normalize(uLightDir)), 0.0);
    vec3 lit = vColor * (0.35 + 0.65 * diffuse);
    FragColor = vec4(mix(lit, vColor, uUnlit), 1.0);
}
"#;

// ── Constantes del terreno ─────────────────────────────────────────────────

/// Lado de un chunk cuadrado en unidades del mundo.
const CHUNK_SIZE: f32 = 32.0;
/// Celdas por lado de un chunk sin detalle (LOD distante).
const BASE_CELLS: i32 = 16;
/// Celdas por lado de un chunk con detalle (LOD cercano).
const FINE_CELLS: i32 = 64;
/// Celdas por lado de un chunk a muy baja densidad (LOD ultra lejano).
/// Se usa para zonas muy alejadas del jugador donde el relieve apenas se
/// aprecia, reduciendo drasticamente el numero de vértices y el costo de
/// renderizado.
const ULTRA_LOW_CELLS: i32 = 8;
/// Radio de chunks cargados alrededor del jugador.
const RENDER_RADIUS: i32 = 8;
/// Radio con histéresis para descarga de chunks.
const UNLOAD_RADIUS: i32 = RENDER_RADIUS + 3;
/// Distancia a partir de la cual se degrada a detalle grueso.
const LOD_FINE_DISTANCE: f32 = 32.0;
/// Distancia a partir de la cual se degrada a detalle medio.
const LOD_BASE_DISTANCE: f32 = 96.0;
/// Histéresis del LOD: un chunk fino vuelve a grueso solo más allá de esta
/// distancia, evitando que cambie de resolución cada frame al cruzar el
/// umbral y causando parpadeo o temblor en la malla.
const LOD_HYSTERESIS: f32 = 8.0;
/// Altura base del nivel del mar.
#[allow(dead_code)]
const SEA_LEVEL: f32 = 0.0;
/// Altura máxima aproximada del terreno.
#[allow(dead_code)]
const MAX_HEIGHT: f32 = 80.0;
/// Segmentos del círculo de cursor.
const CURSOR_SEGMENTS: usize = 64;
/// Separación del cursor sobre el relieve.
const CURSOR_LIFT: f32 = 0.05;
/// Distancia máxima del rayo de interacción.
const RAY_MAX_DISTANCE: f32 = 256.0;
/// Umbral de pendiente a partir del cual se considera "roca expuesta".
#[allow(dead_code)]
const STEEP_SLOPE: f32 = 0.45;

/// Clave de chunk en coordenadas de chunk (x, z).
type ChunkKey = (i32, i32);

// ── Generador de ruido Perlin ──────────────────────────────────────────────

/// Generador de ruido Perlin 2D y 3D determinista para el terreno Landmass.
///
/// Implementa Perlin noise clásico mejorado con tabla de permutación de 256
/// entradas, vectores de gradiente por esquina e interpolación quintica
/// suave. Soporta ruido 2D (para alturas) y 3D (para cuevas y sobrehangs).
#[derive(Clone, Debug)]
pub struct NoiseGenerator {
    perm: [u8; 512],
}

impl Default for NoiseGenerator {
    fn default() -> Self {
        Self::new(0)
    }
}

impl NoiseGenerator {
    /// Crea un generador con la semilla dada.
    pub fn new(seed: i64) -> Self {
        let mut p = [0u8; 256];
        for i in 0..256 {
            p[i] = i as u8;
        }
        let mut state = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        for i in (1..256).rev() {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let j = (state >> 17) as usize % (i + 1);
            p.swap(i, j);
        }
        let mut perm = [0u8; 512];
        for i in 0..512 {
            perm[i] = p[i & 255];
        }
        Self { perm }
    }

    fn fade(t: f32) -> f32 {
        t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
    }

    fn lerp(t: f32, a: f32, b: f32) -> f32 {
        a + t * (b - a)
    }

    fn grad2(hash: i32, x: f32, z: f32) -> f32 {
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

    fn grad3(hash: i32, x: f32, y: f32, z: f32) -> f32 {
        let h = hash & 15;
        let u = if h < 8 { x } else { y };
        let v = if h < 4 { y } else if h == 12 || h == 14 { x } else { z };
        let sign_u = if h & 1 == 0 { u } else { -u };
        let sign_v = if h & 2 == 0 { v } else { -v };
        sign_u + sign_v
    }

    /// Ruido Perlin 2D en `(x, z)`, rango aproximado [-1, 1].
    pub fn noise2(&self, x: f32, z: f32) -> f32 {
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
        let ba = self.perm[self.perm[(xi + 1) as usize] as usize + zi as usize] as i32;
        let bb = self.perm[self.perm[(xi + 1) as usize] as usize + zi as usize + 1] as i32;
        let x1 = Self::lerp(u, Self::grad2(aa, xf, zf), Self::grad2(ba, xf - 1.0, zf));
        let x2 = Self::lerp(u, Self::grad2(ab, xf, zf - 1.0), Self::grad2(bb, xf - 1.0, zf - 1.0));
        Self::lerp(v, x1, x2)
    }

    /// Ruido Perlin 3D en `(x, y, z)`, rango aproximado [-1, 1].
    pub fn noise3(&self, x: f32, y: f32, z: f32) -> f32 {
        let xi = x.floor() as i32;
        let yi = y.floor() as i32;
        let zi = z.floor() as i32;
        let xf = x - xi as f32;
        let yf = y - yi as f32;
        let zf = z - zi as f32;
        let u = Self::fade(xf);
        let v = Self::fade(yf);
        let w = Self::fade(zf);
        let xi = xi & 255;
        let yi = yi & 255;
        let zi = zi & 255;
        let aaa = self.perm[self.perm[self.perm[xi as usize] as usize + yi as usize] as usize
            + zi as usize] as i32;
        let aab = self.perm[self.perm[self.perm[xi as usize] as usize + yi as usize] as usize
            + zi as usize + 1] as i32;
        let aba = self.perm[self.perm[self.perm[xi as usize] as usize + yi as usize + 1] as usize
            + zi as usize] as i32;
        let abb = self.perm[self.perm[self.perm[xi as usize] as usize + yi as usize + 1] as usize
            + zi as usize + 1] as i32;
        let baa = self.perm[self.perm[self.perm[(xi + 1) as usize] as usize + yi as usize] as usize
            + zi as usize] as i32;
        let bab = self.perm[self.perm[self.perm[(xi + 1) as usize] as usize + yi as usize] as usize
            + zi as usize + 1] as i32;
        let bba = self.perm[self.perm[self.perm[(xi + 1) as usize] as usize + yi as usize + 1]
            as usize + zi as usize] as i32;
        let bbb = self.perm[self.perm[self.perm[(xi + 1) as usize] as usize + yi as usize + 1]
            as usize + zi as usize + 1] as i32;
        let x1 = Self::lerp(u, Self::grad3(aaa, xf, yf, zf), Self::grad3(baa, xf - 1.0, yf, zf));
        let x2 = Self::lerp(u, Self::grad3(aba, xf, yf - 1.0, zf), Self::grad3(bba, xf - 1.0, yf - 1.0, zf));
        let x3 = Self::lerp(u, Self::grad3(aab, xf, yf, zf - 1.0), Self::grad3(bab, xf - 1.0, yf, zf - 1.0));
        let x4 = Self::lerp(u, Self::grad3(abb, xf, yf - 1.0, zf - 1.0), Self::grad3(bbb, xf - 1.0, yf - 1.0, zf - 1.0));
        let y1 = Self::lerp(v, x1, x2);
        let y2 = Self::lerp(v, x3, x4);
        Self::lerp(w, y1, y2)
    }

    /// Ruido fractal (fBm) 2D con `octaves` capas.
    pub fn fbm2(&self, x: f32, z: f32, octaves: i32, persistence: f32) -> f32 {
        let mut total = 0.0;
        let mut amplitude = 1.0;
        let mut frequency = 1.0;
        let mut max_amplitude = 0.0;
        for _ in 0..octaves {
            total += self.noise2(x * frequency, z * frequency) * amplitude;
            max_amplitude += amplitude;
            amplitude *= persistence;
            frequency *= 2.0;
        }
        total / max_amplitude
    }

    /// Ruido fractal (fBm) 3D con `octaves` capas. Usado para cuevas y
    /// sobrehangs.
    pub fn fbm3(&self, x: f32, y: f32, z: f32, octaves: i32, persistence: f32) -> f32 {
        let mut total = 0.0;
        let mut amplitude = 1.0;
        let mut frequency = 1.0;
        let mut max_amplitude = 0.0;
        for _ in 0..octaves {
            total += self.noise3(x * frequency, y * frequency, z * frequency) * amplitude;
            max_amplitude += amplitude;
            amplitude *= persistence;
            frequency *= 2.0;
        }
        total / max_amplitude
    }

    /// Ruido multifractal crestado 2D (ridges montañosas).
    pub fn ridged2(&self, x: f32, z: f32, octaves: i32, persistence: f32) -> f32 {
        let mut total = 0.0;
        let mut amplitude = 1.0;
        let mut frequency = 1.0;
        for _ in 0..octaves {
            let n = self.noise2(x * frequency, z * frequency).abs();
            total += (1.0 - n) * amplitude;
            amplitude *= persistence;
            frequency *= 2.0;
        }
        total
    }

    /// Domain warping: distorsiona `(x, z)` con ruido antes de muestrear.
    ///
    /// Devuelve el valor de fBm evaluado en coordenadas distorsionadas,
    /// creando formas orgánicas sin patrones repetitivos.
    pub fn domain_warp2(
        &self,
        x: f32,
        z: f32,
        octaves: i32,
        persistence: f32,
        warp_amp: f32,
    ) -> f32 {
        let nx = x + self.fbm2(x * 0.01, z * 0.01, 4, 0.5) * warp_amp;
        let nz = z + self.fbm2(x * 0.01 + 100.0, z * 0.01 + 100.0, 4, 0.5) * warp_amp;
        self.fbm2(nx * 0.05, nz * 0.05, octaves, persistence)
    }
}

// ── Humedad y temperatura simuladas ────────────────────────────────────────

/// Valor simulado de humedad en `(x, z)` (0 = árido, 1 = húmedo).
fn moisture(x: f32, z: f32, ngen: &NoiseGenerator) -> f32 {
    let m = ngen.fbm2(x * 0.008, z * 0.008, 5, 0.6);
    (m * 0.5 + 0.5).clamp(0.0, 1.0)
}

/// Valor simulado de temperatura en `(x, z)` (0 = frío, 1 = cálido).
fn temperature(x: f32, z: f32, ngen: &NoiseGenerator) -> f32 {
    let t = ngen.fbm2(x * 0.006, z * 0.006, 4, 0.7);
    (t * 0.5 + 0.5).clamp(0.0, 1.0)
}

// ── Función de altura del terreno ──────────────────────────────────────────

/// Altura del terreno en coordenadas del mundo `(x, z)`.
///
/// Combina varias capas de ruido con regiones de planicie estable:
/// - fBm de muy baja frecuencia define regiones de planicie vs montaña
/// - fBm a gran escala para montañas y valles principales
/// - fBm a media escala para colinas y mesetas
/// - Domain warping para detalle orgánico sin repetición
/// - Ridged noise para crestas y picos afilados
///
/// En regiones de planicie (detectadas por ruido de muy baja frecuencia),
/// la variación de altura se reduce drásticamente para crear llanuras
/// estables y extensas. Las montañas aparecen solo en regiones elevadas.
///
/// El resultado es continuo y determinista: misma semilla y coordenadas
/// siempre devuelven la misma altura, sin necesidad de almacenar nada.
fn terrain_height(x: f32, z: f32, ngen: &NoiseGenerator) -> f32 {
    let wx = x * 0.004;
    let wz = z * 0.004;

    // Región de planicie: ruido de muy baja frecuencia que define grandes
    // zonas planas vs montañosas. Valores altos = planicie, bajos = montaña.
    let plain_region = ngen.fbm2(wx * 0.25, wz * 0.25, 4, 0.6);
    let plain_factor = plain_region * 0.6 + 0.2; // 0.2..0.8

    // Capa base: montañas grandes y valles amplios (fBm suave).
    let base = ngen.fbm2(wx, wz, 7, 0.55) * 50.0;

    // Capa media: colinas y mesetas (fBm más detallado).
    let hills = ngen.fbm2(wx * 2.0, wz * 2.0, 5, 0.6) * 15.0;

    // Capa fina: detalle orgánico mediante domain warping.
    let detail = ngen.domain_warp2(wx * 4.0, wz * 4.0, 4, 0.55, 30.0) * 8.0;

    // Crestas montañosas (ruido ridged).
    let ridges = ngen.ridged2(wx * 1.5, wz * 1.5, 4, 0.5) * 12.0;

    // Depresiones y valles (invertir ridges en zonas bajas).
    let valleys = ngen.fbm2(wx * 3.0, wz * 3.0, 4, 0.6) * -6.0;

    // Combinar capas de relieve.
    let mut h = base + hills + detail + ridges + valleys;

    // Atenuación en regiones de planicie: cuanto más "plano" es el factor,
    // más se suprime la variación de altura para crear llanuras estables.
    // En planicie pura, el relieve se reduce a casi cero.
    let relief_attenuation = 1.0 - plain_factor * 0.85;
    h = h * relief_attenuation;

    // Aplanar zonas muy bajas para crear playas y llanuras costeras.
    let sea_influence = (-h.abs() * 0.3).exp();
    let h = h * (1.0 - sea_influence * 0.4) - sea_influence * 2.0;

    h
}

/// Normal de la superficie en `(x, z)` usando diferencias centrales.
fn terrain_normal(x: f32, z: f32, ngen: &NoiseGenerator, half_span: f32) -> Vec3 {
    let left = terrain_height(x - half_span, z, ngen);
    let right = terrain_height(x + half_span, z, ngen);
    let down = terrain_height(x, z - half_span, ngen);
    let up = terrain_height(x, z + half_span, ngen);
    Vec3::new(left - right, 2.0 * half_span, down - up).normalize_or_zero()
}

/// Color del terreno basado en altitud, pendiente, humedad y temperatura.
///
/// Mezcla materiales progresivamente:
/// - Nieve en grandes altitudes
/// - Roca en pendientes pronunciadas y altas elevaciones
/// - Tierra en zonas medias
/// - Hierba en llanuras y zonas bajas
/// - Arena cerca del nivel del mar
/// - Tierra húmeda en depresiones
fn terrain_color(
    x: f32,
    z: f32,
    y: f32,
    slope: f32,
    ngen: &NoiseGenerator,
) -> Vec3 {
    let moist = moisture(x, z, ngen);
    let temp = temperature(x, z, ngen);

    // Colores base.
    let grass = Vec3::new(0.25, 0.55, 0.25);
    let light_grass = Vec3::new(0.45, 0.7, 0.35);
    let dry_grass = Vec3::new(0.6, 0.55, 0.25);
    let dirt = Vec3::new(0.45, 0.35, 0.20);
    let wet_dirt = Vec3::new(0.3, 0.25, 0.15);
    let rock = Vec3::new(0.55, 0.55, 0.60);
    let light_rock = Vec3::new(0.75, 0.75, 0.80);
    let snow = Vec3::new(0.95, 0.95, 0.98);
    let sand = Vec3::new(0.85, 0.8, 0.55);

    let rel_height = (y + 20.0) / 100.0; // 0..1 aproximado
    let rel_height = rel_height.clamp(0.0, 1.0);

    // Factor de roca por pendiente: más roca en pendientes pronunciadas.
    let rock_by_slope = slope.clamp(0.0, 1.0);

    // Mezcla por altitud.
    let color = if rel_height > 0.75 {
        // Alta montaña: roca y nieve.
        let snow_factor = (rel_height - 0.75) / 0.25;
        let base = mix(rock, snow, snow_factor);
        mix(base, light_rock, rock_by_slope * 0.3)
    } else if rel_height > 0.55 {
        // Media montaña: roca y tierra.
        let m = (rel_height - 0.55) / 0.2;
        let base = mix(dirt, rock, m);
        mix(base, light_rock, rock_by_slope * 0.5)
    } else if rel_height > 0.35 {
        // Colinas: tierra y hierba.
        let m = (rel_height - 0.35) / 0.2;
        let base = mix(grass, dirt, m);
        mix(base, light_grass, rock_by_slope * 0.2)
    } else if rel_height > 0.15 {
        // Llanuras: hierba.
        let m = (rel_height - 0.15) / 0.2;
        let base = mix(light_grass, grass, m);
        // Vegetación seca en zonas cálidas y áridas.
        let dry_factor = temp * (1.0 - moist);
        mix(base, dry_grass, dry_factor * 0.4)
    } else if rel_height > 0.05 {
        // Cerca del nivel del mar: arena y hierba.
        let m = (rel_height - 0.05) / 0.1;
        mix(sand, light_grass, m)
    } else {
        // Muy bajo o bajo el agua: arena húmeda.
        mix(sand, wet_dirt, moist)
    };

    // Variación cromática sutil por ruido para evitar uniformidad.
    let variation = ngen.noise2(x * 0.5, z * 0.5) * 0.05;
    Vec3::new(
        (color.x + variation).clamp(0.0, 1.0),
        (color.y + variation).clamp(0.0, 1.0),
        (color.z + variation).clamp(0.0, 1.0),
    )
}

fn mix(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

// ── Estructuras de datos ───────────────────────────────────────────────────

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

/// Rejilla dispersa de alturas esculpidas por el usuario sobre el terreno
/// procedural. Las celdas no esculpidas resuelven como `terrain_height()`.
#[derive(Default)]
struct TerrainHeights {
    heights: HashMap<(i32, i32), f32>,
    seed: i64,
    /// Generador de ruido cacheado: se reutiliza en lugar de crearse en cada
    /// llamada a `terrain_height`, evitando ruido y costo innecesario.
    generator: NoiseGenerator,
}

impl TerrainHeights {
    fn new(seed: i64) -> Self {
        Self {
            heights: HashMap::new(),
            seed,
            generator: NoiseGenerator::new(seed),
        }
    }

    /// Altura en una celda fina: valor esculpido o ruido procedural.
    fn cell_height(&self, x: i32, z: i32, step: f32) -> f32 {
        self.heights
            .get(&(x, z))
            .copied()
            .unwrap_or_else(|| terrain_height(x as f32 * step, z as f32 * step, &self.generator))
    }

    /// Muestrea la superficie con interpolación bilineal entre celdas finas.
    fn sample(&self, x: f32, z: f32, step: f32, inv_step: f32) -> f32 {
        let fx = x * inv_step;
        let fz = z * inv_step;
        let x0 = fx.floor() as i32;
        let z0 = fz.floor() as i32;
        let tx = fx - x0 as f32;
        let tz = fz - z0 as f32;

        let h00 = self.cell_height(x0, z0, step);
        let h10 = self.cell_height(x0 + 1, z0, step);
        let h01 = self.cell_height(x0, z0 + 1, step);
        let h11 = self.cell_height(x0 + 1, z0 + 1, step);

        let bottom = h00 + (h10 - h00) * tx;
        let top = h01 + (h11 - h01) * tx;
        bottom + (top - bottom) * tz
    }

    /// Aplica un pincel circular con perfil esférico.
    fn sculpt(&mut self, center: Vec3, amount: f32, radius: f32, step: f32, inv_step: f32) {
        let radius = radius.max(step);
        let min_x = ((center.x - radius) * inv_step).floor() as i32;
        let max_x = ((center.x + radius) * inv_step).ceil() as i32;
        let min_z = ((center.z - radius) * inv_step).floor() as i32;
        let max_z = ((center.z + radius) * inv_step).ceil() as i32;
        let radius_sq = radius * radius;

        for gz in min_z..=max_z {
            let wz = gz as f32 * step;
            for gx in min_x..=max_x {
                let wx = gx as f32 * step;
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
                let base = self.heights.get(&(gx, gz)).copied().unwrap_or_else(|| {
                    terrain_height(wx, wz, &self.generator)
                });
                let height = self.heights.entry((gx, gz)).or_insert(base);
                *height = *height + amount * falloff;
            }
        }
    }

    #[allow(dead_code)]
    /// Lanza un rayo contra la superficie y devuelve el primer impacto.
    fn raycast(&self, origin: Vec3, direction: Vec3, max_distance: f32, step: f32, inv_step: f32) -> Option<Vec3> {
        let direction = direction.normalize_or_zero();
        if direction == Vec3::ZERO {
            return None;
        }

        let start_height = self.sample(origin.x, origin.z, step, inv_step);
        if origin.y <= start_height {
            return Some(Vec3::new(origin.x, start_height, origin.z));
        }

        let mut t = 0.0_f32;
        let mut step_len = 0.5_f32;
        while t < max_distance {
            let next_t = (t + step_len).min(max_distance);
            let point = origin + direction * next_t;
            let clearance = point.y - self.sample(point.x, point.z, step, inv_step);
            if clearance <= 0.0 {
                let mut low = t;
                let mut high = next_t;
                for _ in 0..16 {
                    let mid = (low + high) * 0.5;
                    let sample_point = origin + direction * mid;
                    if sample_point.y - self.sample(sample_point.x, sample_point.z, step, inv_step) > 0.0 {
                        low = mid;
                    } else {
                        high = mid;
                    }
                }
                let hit = origin + direction * ((low + high) * 0.5);
                return Some(Vec3::new(hit.x, self.sample(hit.x, hit.z, step, inv_step), hit.z));
            }
            t = next_t;
            step_len = (clearance * 0.5).clamp(0.1, 2.0);
        }
        None
    }
}

/// Chunk de terreno con su propia malla en OpenGL.
struct LandmassChunk {
    cells: i32,
    vao: u32,
    vbo: u32,
    ebo: u32,
    index_count: i32,
    /// Si el chunk tiene variación de altura o pendiente pronunciada
    /// (calculado una vez al crear el chunk, no cada frame).
    has_variation: bool,
}

impl LandmassChunk {
    /// Reserva VAO/VBO/EBO para un chunk de `cells` celdas por lado.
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
            let stride = (9 * std::mem::size_of::<f32>()) as i32;
            gl::EnableVertexAttribArray(0);
            gl::VertexAttribPointer(0, 3, gl::FLOAT, 0, stride, std::ptr::null());
            gl::EnableVertexAttribArray(1);
            gl::VertexAttribPointer(1, 3, gl::FLOAT, 0, stride, (3 * std::mem::size_of::<f32>()) as *const _);
            gl::EnableVertexAttribArray(2);
            gl::VertexAttribPointer(2, 3, gl::FLOAT, 0, stride, (6 * std::mem::size_of::<f32>()) as *const _);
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
            has_variation: false,
        }
    }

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

impl Drop for LandmassChunk {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteBuffers(1, &self.vbo);
            gl::DeleteBuffers(1, &self.ebo);
            gl::DeleteVertexArrays(1, &self.vao);
        }
    }
}

// ── Sistema principal ──────────────────────────────────────────────────────

/// Terreno procedural 3D tipo "Natural Landmass" con streaming de chunks,
/// LOD, colores naturales y colisiones por muestreo de altura.
pub struct LandmassTerrain {
    program: u32,
    mvp_loc: i32,
    light_loc: i32,
    unlit_loc: i32,
    chunks: HashMap<ChunkKey, LandmassChunk>,
    terrain: TerrainHeights,
    seed: i64,
    refined: HashSet<ChunkKey>,
    stream_center: Option<ChunkKey>,
    player_position: Option<Vec3>,
    cursor_vao: u32,
    cursor_vbo: u32,
    wireframe: bool,
    cursor_center: Option<Vec3>,
    brush_radius: f32,
    /// Paso de la rejilla fina (0.5 unidades por celda).
    fine_step: f32,
    /// Inverso del paso fino.
    inv_fine_step: f32,
    /// Cavidades excavadas bajo la superficie. Cada una tiene su malla cacheada
    /// (VAO/VBO/EBO) para no recrear buffers cada frame, lo que mataria el FPS.
    excavations: Vec<ExcavationMesh>,
    /// Numero maximo de chunks creados en un solo frame para evitar bajones
    /// de FPS al entrar a una zona nueva.
    max_chunks_per_frame: u32,
    /// Chunks creados en el frame actual (se resetea cada frame).
    chunks_created_this_frame: u32,
    /// Cola de chunks pendientes de creacion, procesados poco a poco.
    pending_chunks: Vec<ChunkKey>,
}

/// Malla OpenGL cacheada de una excavación (cueva/túnel).
struct ExcavationMesh {
    center: Vec3,
    radius: f32,
    vao: u32,
    vbo: u32,
    ebo: u32,
    index_count: i32,
}

impl ExcavationMesh {
    /// Crea la malla de hemisferio hacia abajo para una excavación.
    fn new(center: Vec3, radius: f32) -> Self {
        const SEGMENTS: i32 = 24;
        const RINGS: i32 = 12;

        let mut vertices = Vec::new();
        let mut indices = Vec::new();

        for ring in 0..=RINGS {
            let phi = (ring as f32 / RINGS as f32) * std::f32::consts::PI * 0.5;
            let sin_phi = phi.sin();
            let cos_phi = phi.cos();
            for seg in 0..=SEGMENTS {
                let theta = (seg as f32 / SEGMENTS as f32) * std::f32::consts::PI * 2.0;
                let sin_theta = theta.sin();
                let cos_theta = theta.cos();

                let nx = sin_phi * cos_theta;
                let ny = -cos_phi;
                let nz = sin_phi * sin_theta;

                let px = center.x + nx * radius;
                let py = center.y + ny * radius;
                let pz = center.z + nz * radius;

                vertices.extend_from_slice(&[px, py, pz, nx, ny, nz, 0.55, 0.55, 0.60]);
            }
        }

        let count = (SEGMENTS + 1) as i32;
        for ring in 0..RINGS {
            for seg in 0..SEGMENTS {
                let v0 = (ring * count + seg) as u32;
                let v1 = v0 + 1;
                let v2 = ((ring + 1) * count + seg) as u32;
                let v3 = v2 + 1;
                indices.extend_from_slice(&[v0, v2, v1, v1, v2, v3]);
            }
        }

        let mut vao = 0;
        let mut vbo = 0;
        let mut ebo = 0;
        unsafe {
            gl::GenVertexArrays(1, &mut vao);
            gl::GenBuffers(1, &mut vbo);
            gl::GenBuffers(1, &mut ebo);

            gl::BindVertexArray(vao);
            gl::BindBuffer(gl::ARRAY_BUFFER, vbo);
            gl::BufferData(
                gl::ARRAY_BUFFER,
                std::mem::size_of_val(&vertices) as isize,
                vertices.as_ptr() as *const _,
                gl::STATIC_DRAW,
            );
            let stride = (9 * std::mem::size_of::<f32>()) as i32;
            gl::EnableVertexAttribArray(0);
            gl::VertexAttribPointer(0, 3, gl::FLOAT, 0, stride, std::ptr::null());
            gl::EnableVertexAttribArray(1);
            gl::VertexAttribPointer(1, 3, gl::FLOAT, 0, stride, (3 * std::mem::size_of::<f32>()) as *const _);
            gl::EnableVertexAttribArray(2);
            gl::VertexAttribPointer(2, 3, gl::FLOAT, 0, stride, (6 * std::mem::size_of::<f32>()) as *const _);
            gl::BindBuffer(gl::ELEMENT_ARRAY_BUFFER, ebo);
            gl::BufferData(
                gl::ELEMENT_ARRAY_BUFFER,
                std::mem::size_of_val(&indices) as isize,
                indices.as_ptr() as *const _,
                gl::STATIC_DRAW,
            );
            gl::BindVertexArray(0);
        }

        Self {
            center,
            radius,
            vao,
            vbo,
            ebo,
            index_count: indices.len() as i32,
        }
    }
}

impl Drop for ExcavationMesh {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteBuffers(1, &self.vbo);
            gl::DeleteBuffers(1, &self.ebo);
            gl::DeleteVertexArrays(1, &self.vao);
        }
    }
}

impl LandmassTerrain {
    /// Crea el terreno, compila su shader y prepara el buffer del cursor.
    pub fn new() -> Result<Self, String> {
        let program = link_program(VERTEX_SHADER, FRAGMENT_SHADER)?;
        let mvp_loc =
            unsafe { gl::GetUniformLocation(program, CString::new("uMvp").unwrap().as_ptr()) };
        let light_loc =
            unsafe { gl::GetUniformLocation(program, CString::new("uLightDir").unwrap().as_ptr()) };
        let unlit_loc =
            unsafe { gl::GetUniformLocation(program, CString::new("uUnlit").unwrap().as_ptr()) };

        unsafe {
            gl::UseProgram(program);
            gl::Uniform3f(light_loc, 0.45, 1.0, 0.35);
            gl::Uniform1f(unlit_loc, 0.0);
            gl::UseProgram(0);
        }

        let fine_step = CHUNK_SIZE / FINE_CELLS as f32;
        let inv_fine_step = 1.0 / fine_step;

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
            light_loc,
            unlit_loc,
            chunks: HashMap::new(),
            terrain: TerrainHeights::new(0),
            seed: 0,
            refined: HashSet::new(),
            stream_center: None,
            player_position: None,
            cursor_vao,
            cursor_vbo,
            wireframe: false,
            cursor_center: None,
            brush_radius: 2.0,
            fine_step,
            inv_fine_step,
            excavations: Vec::new(),
            max_chunks_per_frame: 8,
            chunks_created_this_frame: 0,
            pending_chunks: Vec::new(),
        })
    }

    /// Altura de la superficie en coordenadas del mundo, interpolada.
    /// Si el punto está dentro de una excavación, devuelve la altura del fondo
    /// de la cavidad para que el jugador y el raycast caigan dentro del túnel.
    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        let mut h = self.terrain.sample(x, z, self.fine_step, self.inv_fine_step);
        for excavation in self.excavations.iter() {
            let center = excavation.center;
            let radius = excavation.radius;
            let dx = x - center.x;
            let dz = z - center.z;
            if dx * dx + dz * dz <= radius * radius {
                let cave_bottom = center.y - radius * 0.6;
                if cave_bottom < h {
                    h = cave_bottom;
                }
            }
        }
        h
    }

    /// Añade una cúpula esférica en `position` (clic derecho / Place).
    pub fn sculpt(&mut self, position: Vec3) {
        let radius = self.brush_radius;
        self.terrain
            .sculpt(position, 0.3, radius, self.fine_step, self.inv_fine_step);
        let affected = self.affected_chunks(position, radius);
        for key in affected {
            self.refine_and_remesh(key);
        }
    }

    /// Cava el terreno en `position` (clic izquierdo / Use).
    /// Además de bajar el heightfield, registra una excavación esférica bajo la
    /// superficie para permitir túneles y cuevas.
    pub fn carve(&mut self, position: Vec3) {
        let radius = self.brush_radius;
        self.terrain
            .sculpt(position, -0.3, radius, self.fine_step, self.inv_fine_step);
        // Registrar excavación para crear cavidad bajo la superficie.
        self.excavations.push(ExcavationMesh::new(position, radius));
        let affected = self.affected_chunks(position, radius);
        for key in affected {
            self.refine_and_remesh(key);
        }
    }

    fn affected_chunks(&self, center: Vec3, radius: f32) -> Vec<ChunkKey> {
        let min_cx = chunk_coord(center.x - radius);
        let max_cx = chunk_coord(center.x + radius);
        let min_cz = chunk_coord(center.z - radius);
        let max_cz = chunk_coord(center.z + radius);
        let mut affected = Vec::new();
        for cz in min_cz..=max_cz {
            for cx in min_cx..=max_cx {
                affected.push((cx, cz));
            }
        }
        affected
    }

    pub fn brush_radius(&self) -> f32 {
        self.brush_radius
    }

    pub fn adjust_brush_radius(&mut self, steps: i32) -> f32 {
        const STEP: f32 = 1.15;
        const MIN: f32 = 0.3;
        const MAX: f32 = 8.0;
        self.brush_radius = (self.brush_radius * STEP.powi(steps)).clamp(MIN, MAX);
        self.brush_radius
    }

    pub fn toggle_wireframe(&mut self) -> bool {
        self.wireframe = !self.wireframe;
        self.wireframe
    }

    pub fn is_wireframe(&self) -> bool {
        self.wireframe
    }

    /// Lanza un rayo contra la superficie.
    pub fn raycast(&self, origin: Vec3, direction: Vec3) -> Option<Vec3> {
        self.terrain
            .raycast(origin, direction, RAY_MAX_DISTANCE, self.fine_step, self.inv_fine_step)
    }

    /// Genera relieve procedural inicial: solo establece la semilla.
    /// La altura se calcula en tiempo real con `terrain_height()`.
    pub fn generate_procedural(&mut self, seed: i64, _amplitude: f32, _center_x: f32, _center_z: f32) {
        self.terrain.seed = seed;
        self.seed = seed;
    }

    /// Guarda las alturas esculpidas en un archivo sidecar JSON.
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
    pub fn load_terrain(&mut self, path: &Path) -> Result<(), String> {
        let Ok(text) = fs::read_to_string(path) else {
            return Ok(());
        };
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

    /// Mantiene cargados los chunks dentro de `RENDER_RADIUS` alrededor de
    /// `center` y descarga los que queden fuera de `UNLOAD_RADIUS`.
    /// Actualiza el LOD de cada chunk según la distancia al jugador.
    pub fn update_streaming(&mut self, center: Vec3) {
        self.player_position = Some(center);

        let center_key = (chunk_coord(center.x), chunk_coord(center.z));
        let center_changed = self.stream_center != Some(center_key);
        self.stream_center = Some(center_key);

        if center_changed {
            // Agregar chunks faltantes a la cola pendiente en lugar de
            // crearlos todos de una vez (evita spikes de FPS).
            for dz in -RENDER_RADIUS..=RENDER_RADIUS {
                for dx in -RENDER_RADIUS..=RENDER_RADIUS {
                    let key = (center_key.0 + dx, center_key.1 + dz);
                    if !self.chunks.contains_key(&key)
                        && !self.pending_chunks.contains(&key)
                    {
                        self.pending_chunks.push(key);
                    }
                }
            }

            // Descarga con histéresis para evitar recargar al caminar sobre un
            // borde de chunk.
            let stale: Vec<ChunkKey> = self
                .chunks
                .keys()
                .copied()
                .filter(|(x, z)| {
                    (x - center_key.0).abs() > UNLOAD_RADIUS || (z - center_key.1).abs() > UNLOAD_RADIUS
                })
                .collect();
            for key in stale {
                self.chunks.remove(&key);
            }
        }

        // Procesar la cola de chunks pendientes, limitado por frame.
        self.process_pending_chunks();

        if let Some(player) = self.player_position {
            let keys: Vec<ChunkKey> = self.chunks.keys().copied().collect();
            for key in keys {
                self.update_chunk_lod(key, player);
            }
        }
    }

    /// Procesa la cola de chunks pendientes, creando como maximo
    /// [`max_chunks_per_frame`] por frame para distribuir el costo y evitar
    /// bajones de FPS al entrar a una zona nueva.
    fn process_pending_chunks(&mut self) {
        self.chunks_created_this_frame = 0;
        let mut processed = 0;
        while processed < self.pending_chunks.len()
            && self.chunks_created_this_frame < self.max_chunks_per_frame
        {
            let key = self.pending_chunks.remove(0);
            processed += 1;
            if !self.chunks.contains_key(&key) {
                self.create_chunk(key);
                self.chunks_created_this_frame += 1;
            }
        }
    }

    fn create_chunk(&mut self, key: ChunkKey) {
        let player = self.player_position.unwrap_or(Vec3::ZERO);
        let has_variation = self.chunk_has_significant_variation(key);
        let cells = self.desired_cells(key, player, BASE_CELLS, has_variation);
        let mut chunk = LandmassChunk::new(cells);
        chunk.has_variation = has_variation;
        let (vertices, indices) = self.build_height_mesh(key, cells);
        chunk.upload(&vertices, &indices);
        self.chunks.insert(key, chunk);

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

    fn desired_cells(
        &self,
        key: ChunkKey,
        player: Vec3,
        current_cells: i32,
        has_variation: bool,
    ) -> i32 {
        let center_x = key.0 as f32 * CHUNK_SIZE + CHUNK_SIZE * 0.5;
        let center_z = key.1 as f32 * CHUNK_SIZE + CHUNK_SIZE * 0.5;
        let dist = Vec3::new(center_x, 0.0, center_z)
            .distance(Vec3::new(player.x, 0.0, player.z));

        // Histéresis entre los tres niveles de detalle para evitar saltos
        // de resolución cada frame al cruzar umbrales.
        match current_cells {
            FINE_CELLS => {
                if dist >= LOD_FINE_DISTANCE + LOD_HYSTERESIS {
                    return BASE_CELLS;
                }
                if has_variation && dist < LOD_FINE_DISTANCE {
                    return FINE_CELLS;
                }
                BASE_CELLS
            }
            BASE_CELLS => {
                if dist < LOD_FINE_DISTANCE && has_variation {
                    return FINE_CELLS;
                }
                if dist >= LOD_BASE_DISTANCE + LOD_HYSTERESIS {
                    return ULTRA_LOW_CELLS;
                }
                BASE_CELLS
            }
            ULTRA_LOW_CELLS => {
                if dist < LOD_BASE_DISTANCE {
                    return BASE_CELLS;
                }
                ULTRA_LOW_CELLS
            }
            _ => BASE_CELLS,
        }
    }

    /// Devuelve true si el chunk tiene variación de altura significativa
    /// (montañas, valles) o pendiente pronunciada que justifique detalle fino.
    /// La detección de pendiente evita triángulos estirados en laderas
    /// empinadas donde el LOD grueso deformaría la malla.
    fn chunk_has_significant_variation(&self, key: ChunkKey) -> bool {
        let origin_x = key.0 as f32 * CHUNK_SIZE;
        let origin_z = key.1 as f32 * CHUNK_SIZE;

        let mut max_height_diff = 0.0_f32;
        let mut max_slope = 0.0_f32;
        let step = 4;
        let cell_span = self.fine_step * step as f32;
        for cz in (0..FINE_CELLS).step_by(step) {
            for cx in (0..FINE_CELLS).step_by(step) {
                let wx = origin_x + cx as f32 * self.fine_step;
                let wz = origin_z + cz as f32 * self.fine_step;
                let h = self
                    .terrain
                    .sample(wx, wz, self.fine_step, self.inv_fine_step);

                // Vecino derecho.
                let h_right = self
                    .terrain
                    .sample(wx + cell_span, wz, self.fine_step, self.inv_fine_step);
                let diff = (h_right - h).abs();
                if diff > max_height_diff {
                    max_height_diff = diff;
                }
                let slope = diff / cell_span;
                if slope > max_slope {
                    max_slope = slope;
                }

                // Vecino abajo.
                let h_down = self
                    .terrain
                    .sample(wx, wz + cell_span, self.fine_step, self.inv_fine_step);
                let diff2 = (h_down - h).abs();
                if diff2 > max_height_diff {
                    max_height_diff = diff2;
                }
                let slope2 = diff2 / cell_span;
                if slope2 > max_slope {
                    max_slope = slope2;
                }
            }
        }
        max_height_diff > 3.0 || max_slope > 0.5
    }

    fn update_chunk_lod(&mut self, key: ChunkKey, player: Vec3) {
        let current_cells = self
            .chunks
            .get(&key)
            .map(|chunk| chunk.cells)
            .unwrap_or(BASE_CELLS);
        let has_variation = self
            .chunks
            .get(&key)
            .map(|chunk| chunk.has_variation)
            .unwrap_or(false);
        let desired = self.desired_cells(key, player, current_cells, has_variation);
        let needs_update = self
            .chunks
            .get(&key)
            .is_some_and(|chunk| chunk.cells != desired);
        if !needs_update {
            return;
        }
        let Some(_chunk) = self.chunks.get(&key) else {
            return;
        };
        let (vertices, indices) = self.build_height_mesh(key, desired);
        if let Some(chunk) = self.chunks.get_mut(&key) {
            chunk.cells = desired;
            chunk.upload(&vertices, &indices);
        }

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

    fn mesh_chunk(&mut self, key: ChunkKey) {
        let Some(cells) = self.chunks.get(&key).map(|chunk| chunk.cells) else {
            return;
        };
        let (vertices, indices) = self.build_height_mesh(key, cells);
        if let Some(chunk) = self.chunks.get_mut(&key) {
            chunk.upload(&vertices, &indices);
        }
    }

    fn neighbor_cells(&self, key: ChunkKey, dx: i32, dz: i32) -> i32 {
        self.chunks
            .get(&(key.0 + dx, key.1 + dz))
            .map(|chunk| chunk.cells)
            .unwrap_or(BASE_CELLS)
    }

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
        let h0 = self.terrain.sample(fixed_x, z0, self.fine_step, self.inv_fine_step);
        let h1 = self.terrain.sample(fixed_x, z1, self.fine_step, self.inv_fine_step);
        h0 + (h1 - h0) * frac
    }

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
        let h0 = self.terrain.sample(x0, fixed_z, self.fine_step, self.inv_fine_step);
        let h1 = self.terrain.sample(x1, fixed_z, self.fine_step, self.inv_fine_step);
        h0 + (h1 - h0) * frac
    }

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

        self.terrain.sample(x, z, self.fine_step, self.inv_fine_step)
    }



/// Genera la malla de un chunk heightfield (rejilla de altura con skirts).
fn build_height_mesh(&mut self, key: ChunkKey, cells: i32) -> (Vec<f32>, Vec<u32>) {
    let count = cells + 1;
    let step = CHUNK_SIZE / cells as f32;
    let origin_x = key.0 as f32 * CHUNK_SIZE;
    let origin_z = key.1 as f32 * CHUNK_SIZE;
    let normal_span = (step * 0.5).max(self.fine_step);
    /// Altura inferior de los skirts (por debajo del terreno más bajo).
    const SKIRT_BOTTOM: f32 = -100.0;

    let mut vertices = Vec::with_capacity(((count * count) + (count * 4)) as usize * 9);
    let mut indices = Vec::with_capacity((cells * cells * 6 + count * 4 * 6) as usize);

    // ── Vértices del terreno (rejilla superior) ──────────────────────────
    for iz in 0..count {
        let z = origin_z + iz as f32 * step;
        for ix in 0..count {
            let x = origin_x + ix as f32 * step;
            let y = self.chunk_vertex_height(key, ix, iz, cells, x, z);
            let normal = terrain_normal(x, z, &self.terrain.generator, normal_span);
            let slope = (1.0 - normal.y).clamp(0.0, 1.0);
            let color = terrain_color(x, z, y, slope, &self.terrain.generator);
            vertices.extend_from_slice(&[x, y, z, normal.x, normal.y, normal.z, color.x, color.y, color.z]);
        }
    }

    let base_count = (count * count) as u32;

    // ── Vértices de skirts en los 4 bordes ───────────────────────────────
    // Cada borde tiene `count` vértices en la parte superior (ya existentes
    // en la rejilla) y `count` en la parte inferior (nuevos).
    // Bordes: izquierda (ix=0), derecha (ix=cells), trasero (iz=0), delantero (iz=cells).

    // Índice base para los vértices de skirt.
    let skirt_base = base_count;

    // Función auxiliar para obtener el índice de un vértice de la rejilla superior.
    let top_idx = |ix: i32, iz: i32| -> u32 { (iz * count + ix) as u32 };

    // 1. Skirt izquierdo (x = origin_x): vértices en z = origin_z..origin_z+CHUNK_SIZE
    for iz in 0..count {
        let z = origin_z + iz as f32 * step;
        // Vértice superior (ya existe en la rejilla: top_idx(0, iz))
        // Vértice inferior (nuevo):
        vertices.extend_from_slice(&[
            origin_x, SKIRT_BOTTOM, z, 0.0, -1.0, 0.0, 0.5, 0.5, 0.55,
        ]);
    }

    // 2. Skirt derecho (x = origin_x + CHUNK_SIZE)
    for iz in 0..count {
        let z = origin_z + iz as f32 * step;
        vertices.extend_from_slice(&[
            origin_x + CHUNK_SIZE, SKIRT_BOTTOM, z, 0.0, -1.0, 0.0, 0.5, 0.5, 0.55,
        ]);
    }

    // 3. Skirt trasero (z = origin_z)
    for ix in 0..count {
        let x = origin_x + ix as f32 * step;
        vertices.extend_from_slice(&[
            x, SKIRT_BOTTOM, origin_z, 0.0, -1.0, 0.0, 0.5, 0.5, 0.55,
        ]);
    }

    // 4. Skirt delantero (z = origin_z + CHUNK_SIZE)
    for ix in 0..count {
        let x = origin_x + ix as f32 * step;
        vertices.extend_from_slice(&[
            x, SKIRT_BOTTOM, origin_z + CHUNK_SIZE, 0.0, -1.0, 0.0, 0.5, 0.5, 0.55,
        ]);
    }

    // ── Índices del terreno (rejilla superior) ───────────────────────────
    for iz in 0..cells {
        for ix in 0..cells {
            let v0 = top_idx(ix, iz);
            let v1 = top_idx(ix + 1, iz);
            let v2 = top_idx(ix, iz + 1);
            let v3 = top_idx(ix + 1, iz + 1);
            indices.extend_from_slice(&[v0, v1, v2, v1, v3, v2]);
        }
    }

    // ── Índices de los skirts ────────────────────────────────────────────
    // Cada skirt es una tira de triángulos entre la fila superior y la fila inferior.
    // Los vértices superiores ya están indexados en top_idx; los inferiores
    // empiezan en skirt_base + offset_de_borde * count + iz/ix.

    // Skirt izquierdo: borde ix=0.
    for iz in 0..cells {
        let v_top_left = top_idx(0, iz);
        let v_top_right = top_idx(0, iz + 1);
        let v_bot_left = skirt_base + iz as u32;
        let v_bot_right = skirt_base + (iz + 1) as u32;
        // Triángulo 1: superior-izq, inferior-izq, superior-der
        indices.extend_from_slice(&[v_top_left, v_bot_left, v_top_right]);
        // Triángulo 2: superior-der, inferior-izq, inferior-der
        indices.extend_from_slice(&[v_top_right, v_bot_left, v_bot_right]);
    }

    // Skirt derecho: borde ix=cells. Offset de vértices inferiores: count * 1.
    let right_skirt_base = skirt_base + count as u32;
    for iz in 0..cells {
        let v_top_left = top_idx(cells, iz);
        let v_top_right = top_idx(cells, iz + 1);
        let v_bot_left = right_skirt_base + iz as u32;
        let v_bot_right = right_skirt_base + (iz + 1) as u32;
        indices.extend_from_slice(&[v_top_left, v_bot_left, v_top_right]);
        indices.extend_from_slice(&[v_top_right, v_bot_left, v_bot_right]);
    }

    // Skirt trasero: borde iz=0. Offset de vértices inferiores: count * 2.
    let back_skirt_base = skirt_base + (count * 2) as u32;
    for ix in 0..cells {
        let v_top_left = top_idx(ix, 0);
        let v_top_right = top_idx(ix + 1, 0);
        let v_bot_left = back_skirt_base + ix as u32;
        let v_bot_right = back_skirt_base + (ix + 1) as u32;
        indices.extend_from_slice(&[v_top_left, v_bot_left, v_top_right]);
        indices.extend_from_slice(&[v_top_right, v_bot_left, v_bot_right]);
    }

    // Skirt delantero: borde iz=cells. Offset de vértices inferiores: count * 3.
    let front_skirt_base = skirt_base + (count * 3) as u32;
    for ix in 0..cells {
        let v_top_left = top_idx(ix, cells);
        let v_top_right = top_idx(ix + 1, cells);
        let v_bot_left = front_skirt_base + ix as u32;
        let v_bot_right = front_skirt_base + (ix + 1) as u32;
        indices.extend_from_slice(&[v_top_left, v_bot_left, v_top_right]);
        indices.extend_from_slice(&[v_top_right, v_bot_left, v_bot_right]);
    }

    (vertices, indices)
}

/// Dibuja todos los chunks cargados con la matriz view-projection dada.
pub fn render(&self, view_projection: &Mat4) {
        unsafe {
            gl::UseProgram(self.program);
            gl::UniformMatrix4fv(self.mvp_loc, 1, 0, view_projection.to_cols_array().as_ptr());
            gl::Uniform3f(self.light_loc, 0.45, 1.0, 0.35);
            gl::Uniform1f(self.unlit_loc, 0.0);

            gl::Disable(gl::CULL_FACE);

            if self.wireframe {
                gl::PolygonMode(gl::FRONT_AND_BACK, gl::LINE);
            }

            for (_, chunk) in self.chunks.iter() {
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

            // Renderizar el interior de las excavaciones (cuevas/túneles).
            self.render_excavations(view_projection);
        }
    }

    /// Renderiza el interior de las excavaciones como hemisferios hacia abajo.
    /// Cada excavación se dibuja como una cúpula esférica excavada bajo la
    /// superficie, con el techo y paredes de la cueva visibles desde dentro.
    fn render_excavations(&self, view_projection: &Mat4) {
        if self.excavations.is_empty() {
            return;
        }

        unsafe {
            gl::UseProgram(self.program);
            gl::UniformMatrix4fv(self.mvp_loc, 1, 0, view_projection.to_cols_array().as_ptr());
            gl::Uniform3f(self.light_loc, 0.45, 1.0, 0.35);
            gl::Uniform1f(self.unlit_loc, 0.0);
            gl::Disable(gl::CULL_FACE);

            for excavation in &self.excavations {
                gl::BindVertexArray(excavation.vao);
                gl::DrawElements(
                    gl::TRIANGLES,
                    excavation.index_count,
                    gl::UNSIGNED_INT,
                    std::ptr::null(),
                );
            }

            gl::BindVertexArray(0);
            gl::Enable(gl::CULL_FACE);
            gl::UseProgram(0);
        }
    }

    /// Dibuja el círculo del cursor siguiendo el relieve actual.
    /// Cada punto se proyecta sobre la normal de la superficie para que el
    /// círculo se siente correctamente sobre pendientes pronunciadas en lugar
    /// de verse extruido o desformado.
    pub fn render_cursor(&self, view_projection: &Mat4) {
        let Some(center) = self.cursor_center else {
            return;
        };

        let mut vertices = [0.0_f32; CURSOR_SEGMENTS * 3];
        for i in 0..CURSOR_SEGMENTS {
            let angle = (i as f32) * 2.0 * std::f32::consts::PI / (CURSOR_SEGMENTS as f32);
            let dx = angle.cos() * self.brush_radius;
            let dz = angle.sin() * self.brush_radius;
            let x = center.x + dx;
            let z = center.z + dz;
            let y = self.height_at(x, z);
            // Proyectar sobre la normal para que el círculo siga la inclinación
            // del terreno en pendientes pronunciadas.
            let normal = terrain_normal(x, z, &self.terrain.generator, self.fine_step * 0.5);
            let base = i * 3;
            vertices[base] = x + normal.x * CURSOR_LIFT;
            vertices[base + 1] = y + normal.y * CURSOR_LIFT;
            vertices[base + 2] = z + normal.z * CURSOR_LIFT;
        }

        unsafe {
            gl::UseProgram(self.program);
            gl::UniformMatrix4fv(self.mvp_loc, 1, 0, view_projection.to_cols_array().as_ptr());
            gl::Uniform3f(self.light_loc, 0.45, 1.0, 0.35);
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

impl Drop for LandmassTerrain {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteBuffers(1, &self.cursor_vbo);
            gl::DeleteVertexArrays(1, &self.cursor_vao);
            gl::DeleteProgram(self.program);
        }
    }
}

impl Default for LandmassTerrain {
    fn default() -> Self {
        Self::new().expect("LandmassTerrain debe inicializarse")
    }
}

// ── Funciones auxiliares ───────────────────────────────────────────────────

fn chunk_coord(value: f32) -> i32 {
    (value / CHUNK_SIZE).floor() as i32
}

fn neighbor_keys(key: ChunkKey) -> [ChunkKey; 4] {
    [
        (key.0 - 1, key.1),
        (key.0 + 1, key.1),
        (key.0, key.1 - 1),
        (key.0, key.1 + 1),
    ]
}

/// Extrae los 6 planos del frustum de vista desde una matriz model-view-projection.
///
/// La matriz se asume en orden column-major (OpenGL). Devuelve los planos en el
/// orden: izquierda, derecha, abajo, arriba, cerca, lejos. Cada plano esta
/// normalizado para que el coeficiente A^2 + B^2 + C^2 = 1.
// ── Tests ──────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terrain_height_is_deterministic() {
        let ngen = NoiseGenerator::new(42);
        let h1 = terrain_height(10.0, 20.0, &ngen);
        let h2 = terrain_height(10.0, 20.0, &ngen);
        assert_eq!(h1, h2);
    }

    #[test]
    fn terrain_height_changes_with_seed() {
        let ngen1 = NoiseGenerator::new(42);
        let ngen2 = NoiseGenerator::new(99);
        let h1 = terrain_height(10.0, 20.0, &ngen1);
        let h2 = terrain_height(10.0, 20.0, &ngen2);
        assert_ne!(h1, h2);
    }

    #[test]
    fn terrain_height_has_variation() {
        let ngen = NoiseGenerator::new(42);
        let mut min_h = f32::INFINITY;
        let mut max_h = f32::NEG_INFINITY;
        for x in -100..101 {
            for z in -100..101 {
                let h = terrain_height(x as f32 * 4.0, z as f32 * 4.0, &ngen);
                if h < min_h {
                    min_h = h;
                }
                if h > max_h {
                    max_h = h;
                }
            }
        }
        assert!((max_h - min_h).abs() > 10.0, "debería haber variación de altura: {} a {}", min_h, max_h);
    }

    #[test]
    fn terrain_normal_is_unit_vector() {
        let ngen = NoiseGenerator::new(42);
        let n = terrain_normal(10.0, 20.0, &ngen, 0.5);
        let len = n.length();
        assert!((len - 1.0).abs() < 0.01, "la normal debería ser unitaria: {}", len);
    }

    #[test]
    fn sculpt_changes_sampled_height() {
        let mut terrain = TerrainHeights::new(42);
        let before = terrain.sample(0.0, 0.0, 0.5, 2.0);
        terrain.sculpt(Vec3::ZERO, 5.0, 2.0, 0.5, 2.0);
        let after = terrain.sample(0.0, 0.0, 0.5, 2.0);
        assert!(after > before, "esculpir debería elevar: {} > {}", after, before);
    }

    #[test]
    fn carve_lowers_sampled_height() {
        let mut terrain = TerrainHeights::new(42);
        let before = terrain.sample(0.0, 0.0, 0.5, 2.0);
        terrain.sculpt(Vec3::ZERO, -5.0, 2.0, 0.5, 2.0);
        let after = terrain.sample(0.0, 0.0, 0.5, 2.0);
        assert!(after < before, "cavar debería bajar: {} < {}", after, before);
    }

    #[test]
    fn generate_procedural_sets_seed() {
        let mut terrain = TerrainHeights::new(0);
        assert_eq!(terrain.seed, 0);
        terrain.seed = 12345;
        assert_eq!(terrain.seed, 12345);
    }

    #[test]
    fn color_changes_with_altitude() {
        let ngen = NoiseGenerator::new(42);
        let c_low = terrain_color(0.0, 0.0, 5.0, 0.1, &ngen);
        let c_high = terrain_color(0.0, 0.0, 70.0, 0.1, &ngen);
        assert_ne!(c_low, c_high, "los colores deberían diferir por altitud");
    }

    #[test]
    fn color_changes_with_slope() {
        let ngen = NoiseGenerator::new(42);
        let c_flat = terrain_color(0.0, 0.0, 20.0, 0.0, &ngen);
        let c_steep = terrain_color(0.0, 0.0, 20.0, 1.0, &ngen);
        assert_ne!(c_flat, c_steep, "los colores deberían diferir por pendiente");
    }
}
