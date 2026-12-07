//! Port de `lighting.*` de Java.
//!
//! Incluye constantes de luz, empaquetado de luz por voxel, curva legacy de luz
//! del cielo, muestreo de vértices/AO, propagación de luz normal y utilidades
//! de ajustes de iluminación. Las funciones que dependen del mundo usan el
//! trait [`LightAccess`] para replicar la interfaz `LightingEngine`.

use std::collections::{HashMap, VecDeque};

pub const MAX_LIGHT_LEVEL: i32 = 15;
pub const RELIGHT_CHUNK_RADIUS: i32 = 1;
pub const WORLD_MIN_Y: i32 = -64;
pub const WORLD_MAX_Y: i32 = 320;

pub const AO_NONE: f32 = 1.00;
pub const AO_LIGHT: f32 = 0.985;
pub const AO_MEDIUM: f32 = 0.965;
pub const AO_HEAVY: f32 = 0.94;

pub const BLOCK_WATER_MIN: i16 = 6;
pub const BLOCK_WATER_MAX: i16 = 15;
pub const BLOCK_LAVA_MIN: i16 = 16;
pub const BLOCK_LAVA_MAX: i16 = 25;
pub const BLOCK_SNOW_LAYER: i16 = 34;
pub const BLOCK_ICE: i16 = 35;
pub const BLOCK_LEAVES: i16 = 36;
pub const BLOCK_ALIAGA_BASE: i16 = 39;
pub const BLOCK_ALIAGA_TOP: i16 = 40;
pub const BLOCK_GRASS2: i16 = 41;
pub const BLOCK_ROSEFLOWER: i16 = 42;
pub const BLOCK_FIRE: i16 = 51;

#[inline]
fn java_min_f32(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        return f32::NAN;
    }
    if a == b {
        if a == 0.0 && (a.is_sign_negative() || b.is_sign_negative()) {
            return -0.0;
        }
        return a;
    }
    if a < b { a } else { b }
}

#[inline]
fn java_max_f32(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        return f32::NAN;
    }
    if a == b {
        if a == 0.0 && (a.is_sign_positive() || b.is_sign_positive()) {
            return 0.0;
        }
        return a;
    }
    if a > b { a } else { b }
}

#[inline]
fn clamp01(value: f32) -> f32 {
    java_max_f32(0.0, java_min_f32(1.0, value))
}

#[inline]
fn clamp_light(level: i32) -> i32 {
    level.max(0).min(MAX_LIGHT_LEVEL)
}

#[inline]
fn clamp_light_f32(value: f32) -> f32 {
    java_max_f32(0.0, java_min_f32(MAX_LIGHT_LEVEL as f32, value))
}

/// `LightConstants.clampLight`.
#[inline]
pub fn clamp_light_level(light: i32) -> i32 {
    clamp_light(light)
}

pub fn is_water(block_id: i16) -> bool {
    (BLOCK_WATER_MIN..=BLOCK_WATER_MAX).contains(&block_id)
}

pub fn is_lava(block_id: i16) -> bool {
    (BLOCK_LAVA_MIN..=BLOCK_LAVA_MAX).contains(&block_id)
}

pub fn is_fluid(block_id: i16) -> bool {
    is_water(block_id) || is_lava(block_id)
}

pub fn is_plant(block_id: i16) -> bool {
    block_id == BLOCK_ALIAGA_BASE
        || block_id == BLOCK_ALIAGA_TOP
        || block_id == BLOCK_GRASS2
        || block_id == BLOCK_ROSEFLOWER
}

pub fn is_fire(block_id: i16) -> bool {
    block_id == BLOCK_FIRE
}

pub fn get_light_opacity(block_id: i16) -> i32 {
    if block_id == 0 || is_plant(block_id) || is_fire(block_id) || block_id == BLOCK_SNOW_LAYER {
        return 0;
    }
    if is_water(block_id) {
        return 3;
    }
    if block_id == BLOCK_ICE {
        return 2;
    }
    if block_id == BLOCK_LEAVES {
        return 1;
    }
    if is_lava(block_id) {
        return 0;
    }
    MAX_LIGHT_LEVEL
}

pub fn uses_neighbor_brightness(block_id: i16) -> bool {
    block_id != 0 && get_light_opacity(block_id) < MAX_LIGHT_LEVEL
}

pub fn is_opaque_for_light(block_id: i16) -> bool {
    get_light_opacity(block_id) >= MAX_LIGHT_LEVEL
}

pub fn is_ao_occluder(block_id: i16) -> bool {
    is_opaque_for_light(block_id)
}

pub fn get_light_emission(block_id: i16) -> i32 {
    if is_fire(block_id) {
        return 14;
    }
    if !is_lava(block_id) {
        return 0;
    }
    if block_id == BLOCK_LAVA_MIN {
        return MAX_LIGHT_LEVEL;
    }
    let falloff = (block_id - BLOCK_LAVA_MIN) as i32;
    clamp_light(MAX_LIGHT_LEVEL - falloff.min(4))
}

/// `lighting.LightData` (skyLight, blockLight).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct LightData {
    pub sky_light: i32,
    pub block_light: i32,
}

impl LightData {
    pub const DARK: LightData = LightData {
        sky_light: 0,
        block_light: 0,
    };

    pub fn new(sky_light: i32, block_light: i32) -> Self {
        Self {
            sky_light: clamp_light(sky_light),
            block_light: clamp_light(block_light),
        }
    }

    pub fn of(sky_light: i32, block_light: i32) -> Self {
        Self::new(sky_light, block_light)
    }

    pub fn pack(sky_light: i32, block_light: i32) -> u8 {
        ((clamp_light(sky_light) << 4) | clamp_light(block_light)) as u8
    }

    pub fn unpack_sky(packed_light: u8) -> i32 {
        ((packed_light as u32) >> 4) as i32 & 0x0F
    }

    pub fn unpack_block(packed_light: u8) -> i32 {
        (packed_light as i32) & 0x0F
    }

    pub fn pack_chunk_lighting(
        sky_light: Option<&[u8]>,
        block_light: Option<&[u8]>,
    ) -> Result<Vec<u8>, String> {
        let (Some(sky_light), Some(block_light)) = (sky_light, block_light) else {
            return Ok(Vec::new());
        };
        if sky_light.len() != block_light.len() {
            return Err("Skylight and blocklight arrays must have the same length".to_string());
        }
        Ok(sky_light
            .iter()
            .zip(block_light)
            .map(|(&sky, &block)| Self::pack(sky as i32 & 0xFF, block as i32 & 0xFF))
            .collect())
    }

    pub fn copy_packed_chunk_lighting(packed_light: Option<&[u8]>) -> Vec<u8> {
        packed_light
            .map(|packed| packed.to_vec())
            .unwrap_or_default()
    }

    pub fn unpack_chunk_lighting_split(
        payload: Option<&[u8]>,
        sky_light: &mut [u8],
        block_light: &mut [u8],
    ) -> Result<(), String> {
        sky_light.fill(0);
        block_light.fill(0);
        let Some(payload) = payload else {
            return Ok(());
        };
        if payload.is_empty() {
            return Ok(());
        }
        if block_light.len() != sky_light.len() {
            return Err("Skylight and blocklight arrays must have the same length".to_string());
        }
        if payload.len() == sky_light.len() {
            for (index, &value) in payload.iter().enumerate() {
                sky_light[index] = Self::unpack_sky(value) as u8;
                block_light[index] = Self::unpack_block(value) as u8;
            }
            return Ok(());
        }
        let legacy_length = sky_light.len() * 2;
        if payload.len() != legacy_length {
            return Err(format!(
                "Unexpected lighting payload length {}, expected {} or {}",
                payload.len(),
                sky_light.len(),
                legacy_length
            ));
        }
        for index in 0..sky_light.len() {
            sky_light[index] = clamp_light(payload[index * 2] as i32 & 0xFF) as u8;
            block_light[index] = clamp_light(payload[index * 2 + 1] as i32 & 0xFF) as u8;
        }
        Ok(())
    }

    pub fn unpack_chunk_lighting_packed(
        payload: Option<&[u8]>,
        packed_light: &mut [u8],
    ) -> Result<(), String> {
        packed_light.fill(0);
        let Some(payload) = payload else {
            return Ok(());
        };
        if payload.is_empty() {
            return Ok(());
        }
        if payload.len() == packed_light.len() {
            packed_light.copy_from_slice(payload);
            return Ok(());
        }
        let legacy_length = packed_light.len() * 2;
        if payload.len() != legacy_length {
            return Err(format!(
                "Unexpected lighting payload length {}, expected {} or {}",
                payload.len(),
                packed_light.len(),
                legacy_length
            ));
        }
        for index in 0..packed_light.len() {
            packed_light[index] = Self::pack(
                payload[index * 2] as i32 & 0xFF,
                payload[index * 2 + 1] as i32 & 0xFF,
            );
        }
        Ok(())
    }

    pub fn empty_chunk_payload() -> Vec<u8> {
        vec![0; 16 * 16 * 16]
    }
}

/// `lighting.LegacySkyLightCurve`.
pub const MIN_GLOBAL_SKY_LIGHT: f32 = 4.0;
pub const MAX_GLOBAL_SKY_LIGHT: f32 = MAX_LIGHT_LEVEL as f32;

pub fn get_global_sky_light_level(daylight_strength: f32) -> i32 {
    java_round_f32(get_global_sky_light_value(daylight_strength, 0.0))
}

pub fn get_global_sky_light_value(daylight_strength: f32, eclipse_strength: f32) -> f32 {
    let day = clamp01(daylight_strength);
    let eclipse = clamp01(eclipse_strength);
    let day_after_eclipse = clamp01(day * (1.0 - eclipse * 0.85));
    lerp(
        MIN_GLOBAL_SKY_LIGHT,
        MAX_GLOBAL_SKY_LIGHT,
        day_after_eclipse,
    )
}

pub fn combine_sky_and_block_light(
    sky_stored: f32,
    block_light: f32,
    global_sky_light: f32,
) -> f32 {
    let visible_sky = java_min_f32(
        clamp_light_f32(sky_stored),
        clamp_light_f32(global_sky_light),
    );
    java_max_f32(clamp_light_f32(block_light), visible_sky)
}

fn lerp(start: f32, end: f32, t: f32) -> f32 {
    start + (end - start) * t
}

/// Java `Math.round(float)`.
pub fn java_round_f32(value: f32) -> i32 {
    if value.is_nan() {
        return 0;
    }
    (value + 0.5).floor() as i32
}

/// `lighting.IlluminationMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IlluminationMode {
    Normal,
    Legacy,
}

impl IlluminationMode {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Legacy => "LEGACY",
        }
    }

    pub fn config_value(self) -> &'static str {
        self.display_name()
    }

    pub fn is_legacy(self) -> bool {
        matches!(self, Self::Legacy)
    }

    pub fn next(self) -> Self {
        match self {
            Self::Normal => Self::Legacy,
            Self::Legacy => Self::Normal,
        }
    }

    /// `fromConfigValue`: vacío/nulo → NORMAL, recorta y compara en mayúsculas.
    pub fn from_config_value(value: Option<&str>) -> Self {
        let Some(value) = value else {
            return Self::Normal;
        };
        if value.trim().is_empty() {
            return Self::Normal;
        }
        let normalized = value.trim().to_uppercase();
        match normalized.as_str() {
            "NORMAL" => Self::Normal,
            "LEGACY" => Self::Legacy,
            _ => Self::Normal,
        }
    }
}

/// `lighting.IlluminationSettingsController` sobre un mapa de propiedades.
#[derive(Debug, Clone)]
pub struct IlluminationSettingsController {
    mode: IlluminationMode,
}

impl Default for IlluminationSettingsController {
    fn default() -> Self {
        Self::new()
    }
}

impl IlluminationSettingsController {
    pub const PROPERTY_KEY: &'static str = "illumination";
    pub const RELOAD_NOTICE: &'static str = "Illumination change requires a quick renderer reload";

    pub fn new() -> Self {
        Self {
            mode: IlluminationMode::Normal,
        }
    }

    pub fn mode(&self) -> IlluminationMode {
        self.mode
    }

    /// Devuelve `true` sólo si el modo cambió.
    pub fn set_mode(&mut self, mode: Option<IlluminationMode>) -> bool {
        let effective = mode.unwrap_or(IlluminationMode::Normal);
        if self.mode == effective {
            return false;
        }
        self.mode = effective;
        true
    }

    pub fn cycle_mode(&mut self) -> IlluminationMode {
        self.mode = self.mode.next();
        self.mode
    }

    pub fn load(&mut self, properties: Option<&HashMap<String, String>>) {
        let Some(properties) = properties else {
            self.mode = IlluminationMode::Normal;
            return;
        };
        self.mode = IlluminationMode::from_config_value(
            properties.get(Self::PROPERTY_KEY).map(String::as_str),
        );
    }

    pub fn save(&self, properties: &mut HashMap<String, String>) {
        properties.insert(
            Self::PROPERTY_KEY.to_string(),
            self.mode.config_value().to_string(),
        );
    }

    pub fn button_label(&self) -> String {
        format!("Illumination: {}", self.mode.display_name())
    }

    pub fn reload_notice(&self) -> &'static str {
        Self::RELOAD_NOTICE
    }
}

/// Acceso al mundo usado por los algoritmos de luz. Equivale a la parte de
/// `WorldManager` que consume `LightingEngine`.
pub trait LightAccess {
    /// Devuelve `-1` si el bloque no está cargado.
    fn loaded_block(&self, x: i32, y: i32, z: i32) -> i16;
    fn sky_light(&self, x: i32, y: i32, z: i32) -> i32;
    fn block_light(&self, x: i32, y: i32, z: i32) -> i32;
    fn set_sky_light(&mut self, x: i32, y: i32, z: i32, light: i32) -> bool;
    fn set_block_light(&mut self, x: i32, y: i32, z: i32, light: i32) -> bool;

    fn record_lighting_fallback_sample(&mut self) {}
}

/// `AmbientOcclusion.sample`.
pub fn ambient_occlusion_sample(
    access: &dyn LightAccess,
    block_x: i32,
    block_y: i32,
    block_z: i32,
    face: i32,
    vx: f32,
    vy: f32,
    vz: f32,
) -> f32 {
    let dx = if vx > 0.5 { 1 } else { -1 };
    let dy = if vy > 0.5 { 1 } else { -1 };
    let dz = if vz > 0.5 { 1 } else { -1 };

    let (side1_x, side1_y, side1_z, side2_x, side2_y, side2_z, corner_x, corner_y, corner_z) =
        match face {
            0 | 1 => {
                let nx = if face == 0 { 1 } else { -1 };
                (nx, dy, 0, nx, 0, dz, nx, dy, dz)
            }
            2 | 3 => {
                let ny = if face == 2 { 1 } else { -1 };
                (dx, ny, 0, 0, ny, dz, dx, ny, dz)
            }
            4 | 5 => {
                let nz = if face == 4 { 1 } else { -1 };
                (dx, 0, nz, 0, dy, nz, dx, dy, nz)
            }
            _ => return AO_NONE,
        };

    let side1 = is_occluding(
        access,
        block_x + side1_x,
        block_y + side1_y,
        block_z + side1_z,
    );
    let side2 = is_occluding(
        access,
        block_x + side2_x,
        block_y + side2_y,
        block_z + side2_z,
    );
    let corner = is_occluding(
        access,
        block_x + corner_x,
        block_y + corner_y,
        block_z + corner_z,
    );

    let occlusion = if side1 && side2 {
        3
    } else {
        i32::from(side1) + i32::from(side2) + i32::from(corner)
    };
    match occlusion {
        1 => AO_LIGHT,
        2 => AO_MEDIUM,
        3 => AO_HEAVY,
        _ => AO_NONE,
    }
}

fn is_occluding(access: &dyn LightAccess, x: i32, y: i32, z: i32) -> bool {
    let block = access.loaded_block(x, y, z);
    block != -1 && is_ao_occluder(block)
}

/// `LightingEngineNormal.sampleVertexLight`.
pub fn sample_vertex_light_normal(
    access: &mut dyn LightAccess,
    block_x: i32,
    block_y: i32,
    block_z: i32,
    face: i32,
    vx: f32,
    vy: f32,
    vz: f32,
) -> LightData {
    let dx = if vx > 0.5 { 1 } else { -1 };
    let dy = if vy > 0.5 { 1 } else { -1 };
    let dz = if vz > 0.5 { 1 } else { -1 };
    let (nx, ny, nz, ax, ay, az, bx, by, bz) = match face {
        0 => (1, 0, 0, 0, dy, 0, 0, 0, dz),
        1 => (-1, 0, 0, 0, dy, 0, 0, 0, dz),
        2 => (0, 1, 0, dx, 0, 0, 0, 0, dz),
        3 => (0, -1, 0, dx, 0, 0, 0, 0, dz),
        4 => (0, 0, 1, dx, 0, 0, 0, dy, 0),
        5 => (0, 0, -1, dx, 0, 0, 0, dy, 0),
        _ => return LightData::DARK,
    };

    let base_x = block_x + nx;
    let base_y = block_y + ny;
    let base_z = block_z + nz;

    let mut sky_sum = 0i32;
    let mut block_sum = 0i32;
    let mut count = 0i32;
    for (sx, sy, sz) in [
        (base_x, base_y, base_z),
        (base_x + ax, base_y + ay, base_z + az),
        (base_x + bx, base_y + by, base_z + bz),
        (base_x + ax + bx, base_y + ay + by, base_z + az + bz),
    ] {
        let sample = normal_light_sample(access, sx, sy, sz);
        count += sample.count;
        sky_sum += sample.sky;
        block_sum += sample.block;
    }

    if count == 0 {
        return LightData::of(
            access.sky_light(block_x, block_y, block_z),
            access.block_light(block_x, block_y, block_z),
        );
    }

    LightData::of(
        java_round_f32(sky_sum as f32 / count as f32),
        java_round_f32(block_sum as f32 / count as f32),
    )
}

struct NormalLightSample {
    count: i32,
    sky: i32,
    block: i32,
}

fn normal_light_sample(access: &dyn LightAccess, x: i32, y: i32, z: i32) -> NormalLightSample {
    if access.loaded_block(x, y, z) == -1 {
        return NormalLightSample {
            count: 0,
            sky: 0,
            block: 0,
        };
    }
    NormalLightSample {
        count: 1,
        sky: access.sky_light(x, y, z) & 0xFFFF,
        block: access.block_light(x, y, z) & 0xFFFF,
    }
}

/// `LightingEngineNormal.samplePlantLight`.
pub fn sample_plant_light_normal(
    access: &dyn LightAccess,
    world_x: i32,
    world_y: i32,
    world_z: i32,
) -> LightData {
    let sky = access
        .sky_light(world_x, world_y, world_z)
        .max(access.sky_light(world_x, world_y + 1, world_z));
    let block = access
        .block_light(world_x, world_y, world_z)
        .max(access.block_light(world_x, world_y + 1, world_z));
    LightData::of(sky, block)
}

/// `LegacyLightingRuntime.sampleFaceLight` + `sampleBrightness`.
pub fn sample_face_light_legacy(
    access: &mut dyn LightAccess,
    block_x: i32,
    block_y: i32,
    block_z: i32,
    face: i32,
) -> LightData {
    let (sample_x, sample_y, sample_z) = match face {
        0 => (block_x + 1, block_y, block_z),
        1 => (block_x - 1, block_y, block_z),
        2 => (block_x, block_y + 1, block_z),
        3 => (block_x, block_y - 1, block_z),
        4 => (block_x, block_y, block_z + 1),
        5 => (block_x, block_y, block_z - 1),
        _ => return LightData::DARK,
    };
    sample_brightness_legacy(
        access, sample_x, sample_y, sample_z, block_x, block_y, block_z,
    )
}

pub fn sample_plant_light_legacy(
    access: &mut dyn LightAccess,
    world_x: i32,
    world_y: i32,
    world_z: i32,
) -> LightData {
    // `sampleBrightness(worldX, worldY, worldZ, worldX, worldY, worldZ)`.
    // Se evita el préstamo doble leyendo primero el bloque muestreado igual que Java.
    sample_brightness_legacy(access, world_x, world_y, world_z, world_x, world_y, world_z)
}

fn sample_brightness_legacy(
    access: &mut dyn LightAccess,
    sample_x: i32,
    sample_y: i32,
    sample_z: i32,
    fallback_x: i32,
    fallback_y: i32,
    fallback_z: i32,
) -> LightData {
    let loaded = access.loaded_block(sample_x, sample_y, sample_z);
    if loaded == -1 {
        access.record_lighting_fallback_sample();
        return LightData::of(
            access.sky_light(fallback_x, fallback_y, fallback_z),
            access.block_light(fallback_x, fallback_y, fallback_z),
        );
    }
    if !uses_neighbor_brightness(loaded) {
        return LightData::of(
            access.sky_light(sample_x, sample_y, sample_z),
            access.block_light(sample_x, sample_y, sample_z),
        );
    }
    let mut sky = access.sky_light(sample_x, sample_y + 1, sample_z);
    let mut block = access.block_light(sample_x, sample_y + 1, sample_z);
    sky = sky.max(access.sky_light(sample_x + 1, sample_y, sample_z));
    block = block.max(access.block_light(sample_x + 1, sample_y, sample_z));
    sky = sky.max(access.sky_light(sample_x - 1, sample_y, sample_z));
    block = block.max(access.block_light(sample_x - 1, sample_y, sample_z));
    sky = sky.max(access.sky_light(sample_x, sample_y, sample_z + 1));
    block = block.max(access.block_light(sample_x, sample_y, sample_z + 1));
    sky = sky.max(access.sky_light(sample_x, sample_y, sample_z - 1));
    block = block.max(access.block_light(sample_x, sample_y, sample_z - 1));
    LightData::of(sky, block)
}

/// Empaquetado de coordenadas de `LightPropagation`/`LegacyLightingRuntime`.
pub fn pack_position(x: i32, y: i32, z: i32) -> i64 {
    let px = (x as i64) & 0x1F_FFFF;
    let py = ((y - WORLD_MIN_Y) as i64) & 0x3F_FFFF;
    let pz = (z as i64) & 0x1F_FFFF;
    px | (py << 21) | (pz << 43)
}

pub fn unpack_x(packed: i64) -> i32 {
    sign_extend((packed & 0x1F_FFFF) as i32, 21)
}

pub fn unpack_y(packed: i64) -> i32 {
    sign_extend(((packed as u64 >> 21) & 0x3F_FFFF) as i32, 22) + WORLD_MIN_Y
}

pub fn unpack_z(packed: i64) -> i32 {
    sign_extend(((packed as u64 >> 43) & 0x1F_FFFF) as i32, 21)
}

fn sign_extend(value: i32, bits: u32) -> i32 {
    let shift = 32 - bits;
    (value << shift) >> shift
}

/// `LightPropagation.propagateSkylight`.
pub fn propagate_skylight(
    access: &mut dyn LightAccess,
    min_x: i32,
    min_y: i32,
    min_z: i32,
    max_x: i32,
    max_y: i32,
    max_z: i32,
) {
    let mut queue = VecDeque::new();
    seed_existing_light(
        access, &mut queue, true, min_x, min_y, min_z, max_x, max_y, max_z,
    );
    flood_fill(
        access, &mut queue, true, min_x, min_y, min_z, max_x, max_y, max_z,
    );
}

/// `LightPropagation.propagateBlockLight`.
pub fn propagate_block_light(
    access: &mut dyn LightAccess,
    min_x: i32,
    min_y: i32,
    min_z: i32,
    max_x: i32,
    max_y: i32,
    max_z: i32,
) {
    let mut queue = VecDeque::new();

    for x in min_x..=max_x {
        for y in min_y..=max_y {
            for z in min_z..=max_z {
                access.set_block_light(x, y, z, 0);
            }
        }
    }

    for x in min_x..=max_x {
        for y in min_y..=max_y {
            for z in min_z..=max_z {
                let block = access.loaded_block(x, y, z);
                if block == -1 {
                    continue;
                }
                let emission = get_light_emission(block);
                if emission > 0 {
                    access.set_block_light(x, y, z, emission);
                    queue.push_back(pack_position(x, y, z));
                }
            }
        }
    }

    for x in min_x..=max_x {
        for y in min_y..=max_y {
            for z in min_z..=max_z {
                if x == min_x || x == max_x || y == min_y || y == max_y || z == min_z || z == max_z
                {
                    check_and_seed_from_neighbor(
                        access,
                        &mut queue,
                        x,
                        y,
                        z,
                        x - 1,
                        y,
                        z,
                        min_x,
                        min_y,
                        min_z,
                        max_x,
                        max_y,
                        max_z,
                    );
                    check_and_seed_from_neighbor(
                        access,
                        &mut queue,
                        x,
                        y,
                        z,
                        x + 1,
                        y,
                        z,
                        min_x,
                        min_y,
                        min_z,
                        max_x,
                        max_y,
                        max_z,
                    );
                    check_and_seed_from_neighbor(
                        access,
                        &mut queue,
                        x,
                        y,
                        z,
                        x,
                        y - 1,
                        z,
                        min_x,
                        min_y,
                        min_z,
                        max_x,
                        max_y,
                        max_z,
                    );
                    check_and_seed_from_neighbor(
                        access,
                        &mut queue,
                        x,
                        y,
                        z,
                        x,
                        y + 1,
                        z,
                        min_x,
                        min_y,
                        min_z,
                        max_x,
                        max_y,
                        max_z,
                    );
                    check_and_seed_from_neighbor(
                        access,
                        &mut queue,
                        x,
                        y,
                        z,
                        x,
                        y,
                        z - 1,
                        min_x,
                        min_y,
                        min_z,
                        max_x,
                        max_y,
                        max_z,
                    );
                    check_and_seed_from_neighbor(
                        access,
                        &mut queue,
                        x,
                        y,
                        z,
                        x,
                        y,
                        z + 1,
                        min_x,
                        min_y,
                        min_z,
                        max_x,
                        max_y,
                        max_z,
                    );
                }
            }
        }
    }

    flood_fill(
        access, &mut queue, false, min_x, min_y, min_z, max_x, max_y, max_z,
    );
}

#[allow(clippy::too_many_arguments)]
fn check_and_seed_from_neighbor(
    access: &mut dyn LightAccess,
    queue: &mut VecDeque<i64>,
    x: i32,
    y: i32,
    z: i32,
    nx: i32,
    ny: i32,
    nz: i32,
    min_x: i32,
    min_y: i32,
    min_z: i32,
    max_x: i32,
    max_y: i32,
    max_z: i32,
) {
    if nx < min_x || nx > max_x || ny < min_y || ny > max_y || nz < min_z || nz > max_z {
        let outside_level = access.block_light(nx, ny, nz);
        if outside_level > 1 {
            let current = access.block_light(x, y, z);
            if outside_level - 1 > current {
                let block = access.loaded_block(x, y, z);
                if block != -1 && !is_opaque_for_light(block) {
                    access.set_block_light(x, y, z, outside_level - 1);
                    queue.push_back(pack_position(x, y, z));
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn seed_existing_light(
    access: &mut dyn LightAccess,
    queue: &mut VecDeque<i64>,
    skylight: bool,
    min_x: i32,
    min_y: i32,
    min_z: i32,
    max_x: i32,
    max_y: i32,
    max_z: i32,
) {
    for x in min_x..=max_x {
        for y in min_y..=max_y {
            for z in min_z..=max_z {
                let block = access.loaded_block(x, y, z);
                if block == -1 || is_opaque_for_light(block) {
                    continue;
                }
                let level = if skylight {
                    access.sky_light(x, y, z)
                } else {
                    access.block_light(x, y, z)
                };
                if level > 0 {
                    queue.push_back(pack_position(x, y, z));
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn flood_fill(
    access: &mut dyn LightAccess,
    queue: &mut VecDeque<i64>,
    skylight: bool,
    min_x: i32,
    min_y: i32,
    min_z: i32,
    max_x: i32,
    max_y: i32,
    max_z: i32,
) {
    while let Some(packed) = queue.pop_front() {
        let x = unpack_x(packed);
        let y = unpack_y(packed);
        let z = unpack_z(packed);
        let source = if skylight {
            access.sky_light(x, y, z)
        } else {
            access.block_light(x, y, z)
        };
        if source <= 1 {
            continue;
        }
        for (sx, sy, sz) in [
            (x + 1, y, z),
            (x - 1, y, z),
            (x, y + 1, z),
            (x, y - 1, z),
            (x, y, z + 1),
            (x, y, z - 1),
        ] {
            spread(
                access, queue, skylight, sx, sy, sz, source, min_x, min_y, min_z, max_x, max_y,
                max_z,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn spread(
    access: &mut dyn LightAccess,
    queue: &mut VecDeque<i64>,
    skylight: bool,
    x: i32,
    y: i32,
    z: i32,
    source_level: i32,
    min_x: i32,
    min_y: i32,
    min_z: i32,
    max_x: i32,
    max_y: i32,
    max_z: i32,
) {
    if x < min_x || x > max_x || y < min_y || y > max_y || z < min_z || z > max_z {
        return;
    }
    let block = access.loaded_block(x, y, z);
    if block == -1 || is_opaque_for_light(block) {
        return;
    }
    let candidate = source_level - 1;
    if candidate <= 0 {
        return;
    }
    let current = if skylight {
        access.sky_light(x, y, z)
    } else {
        access.block_light(x, y, z)
    };
    if candidate <= current {
        return;
    }
    let changed = if skylight {
        access.set_sky_light(x, y, z, candidate)
    } else {
        access.set_block_light(x, y, z, candidate)
    };
    if changed {
        queue.push_back(pack_position(x, y, z));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_and_unpacks_light_pair() {
        assert_eq!(0xF0u8, LightData::pack(15, 0));
        assert_eq!(15, LightData::unpack_sky(0xF0));
        assert_eq!(0, LightData::unpack_block(0xF0));
        assert_eq!(LightData::of(15, 7), LightData::of(15, 7));
    }

    #[test]
    fn legacy_curve_uses_java_minimum() {
        // El test Java espera 2, pero el código Java vigente devuelve 4.
        assert_eq!(4, get_global_sky_light_level(0.0));
        assert_eq!(15, get_global_sky_light_level(1.0));
        assert_eq!(2.0, combine_sky_and_block_light(15.0, 0.0, 2.0));
        assert_eq!(4.0, combine_sky_and_block_light(15.0, 4.0, 2.0));
    }

    #[test]
    fn opacity_matches_java_table() {
        assert_eq!(0, get_light_opacity(0));
        assert_eq!(0, get_light_opacity(BLOCK_ALIAGA_BASE));
        assert_eq!(3, get_light_opacity(BLOCK_WATER_MIN));
        assert_eq!(2, get_light_opacity(BLOCK_ICE));
        assert_eq!(1, get_light_opacity(BLOCK_LEAVES));
        assert_eq!(0, get_light_opacity(BLOCK_LAVA_MIN));
        assert_eq!(15, get_light_opacity(1));
        assert_eq!(15, get_light_emission(BLOCK_LAVA_MIN));
        assert_eq!(11, get_light_emission(BLOCK_LAVA_MAX));
        assert_eq!(14, get_light_emission(BLOCK_FIRE));
    }

    #[test]
    fn position_packing_roundtrips() {
        for &(x, y, z) in &[
            (0, 0, 0),
            (-1, -64, -1),
            (123456, 320, -654321),
            (-1_000_000, -64, 1_000_000),
        ] {
            let packed = pack_position(x, y, z);
            assert_eq!(
                (x, y, z),
                (unpack_x(packed), unpack_y(packed), unpack_z(packed))
            );
        }
    }

    #[test]
    fn illumination_mode_roundtrip() {
        let mut controller = IlluminationSettingsController::new();
        assert!(controller.set_mode(Some(IlluminationMode::Legacy)));
        assert_eq!("Illumination: LEGACY", controller.button_label());
        let mut properties = HashMap::new();
        controller.save(&mut properties);
        let mut restored = IlluminationSettingsController::new();
        restored.load(Some(&properties));
        assert_eq!(IlluminationMode::Legacy, restored.mode());
        assert_eq!(
            IlluminationMode::Legacy,
            IlluminationMode::from_config_value(Some(" legacy "))
        );
        assert_eq!(
            IlluminationMode::Normal,
            IlluminationMode::from_config_value(Some("unknown"))
        );
    }
}
