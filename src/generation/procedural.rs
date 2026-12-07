//! Port de `world.generation.procedural.OdeugProceduralChunkGenerator`.
//!
//! Genera columnas de terreno a partir de [`LegacyGenLayerSampler`], añade
//! árboles y estructuras y respeta el mismo orden de operaciones y conversiones
//! que Java. El sampler se guarda junto con la configuración validada, igual
//! que en el constructor de Java.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::generation::legacy::{LegacyGenLayerSampler, RuntimeConfig, Sample};
use crate::generation::noise::ProceduralNoise;
use crate::generation_config::{ChunkGenerator, LegacyGenLayerConfig, SpawnPoint};
use crate::world::block::BlockId;
use crate::world::chunk::{CHUNK_SIZE, VoxelChunk};

const BLOCK_AIR: BlockId = BlockId::Air;
const BEDROCK_LEVEL: i32 = 0;
const LAVA_LEVEL: i32 = 8;
const STRUCTURE_REGION_SIZE: i32 = 48;

/// `OdeugProceduralChunkGenerator`.
pub struct OdeugProceduralChunkGenerator {
    seed: i64,
    config: LegacyGenLayerConfig,
    config_source: String,
    used_fallback: bool,
    sampler: LegacyGenLayerSampler,
    snapshots: RefCell<HashMap<(i32, i32), ChunkSnapshot>>,
}

impl OdeugProceduralChunkGenerator {
    pub fn new(seed: i64, config: LegacyGenLayerConfig) -> Self {
        Self::with_source(seed, config, "", false)
    }

    pub fn with_source(
        seed: i64,
        config: LegacyGenLayerConfig,
        config_source: impl Into<String>,
        used_fallback: bool,
    ) -> Self {
        let sampler =
            LegacyGenLayerSampler::for_runtime_config(RuntimeConfig::from_config(seed, &config));
        Self {
            seed,
            config,
            config_source: config_source.into(),
            used_fallback,
            sampler,
            snapshots: RefCell::new(HashMap::new()),
        }
    }

    pub fn seed(&self) -> i64 {
        self.seed
    }

    pub fn config(&self) -> &LegacyGenLayerConfig {
        &self.config
    }

    pub fn config_source(&self) -> &str {
        &self.config_source
    }

    pub fn used_fallback(&self) -> bool {
        self.used_fallback
    }

    /// Port directo de `generateChunk`.
    pub fn generate_chunk(&self, chunk: &mut VoxelChunk) {
        let chunk_x = chunk.origin()[0].div_euclid(CHUNK_SIZE as i32);
        let chunk_z = chunk.origin()[2].div_euclid(CHUNK_SIZE as i32);
        let snapshot = self.snapshot_for(chunk_x, chunk_z);
        self.fill_terrain(chunk, &snapshot);
        self.apply_tree_pass(chunk);
        self.apply_structure_pass(chunk);
    }

    fn fill_terrain(&self, chunk: &mut VoxelChunk, snapshot: &ChunkSnapshot) {
        let chunk_y = chunk.origin()[1].div_euclid(CHUNK_SIZE as i32);
        let chunk_min_y = chunk_y << 4;
        let chunk_max_y = chunk_min_y + 15;
        if chunk_max_y < 0 || chunk_min_y > 128 {
            return;
        }

        for local_x in 0..CHUNK_SIZE {
            let world_x = (chunk.origin()[0].div_euclid(CHUNK_SIZE as i32) << 4) + local_x as i32;
            for local_z in 0..CHUNK_SIZE {
                let world_z =
                    (chunk.origin()[2].div_euclid(CHUNK_SIZE as i32) << 4) + local_z as i32;
                let column = self.column_profile(snapshot, world_x, world_z);
                self.fill_column(chunk, local_x, local_z, chunk_min_y, &column);
            }
        }
    }

    fn fill_column(
        &self,
        chunk: &mut VoxelChunk,
        local_x: usize,
        local_z: usize,
        chunk_min_y: i32,
        column: &ColumnProfile,
    ) {
        let column_top_y = column.surface_y.max(column.liquid_surface_y);
        let min_y = chunk_min_y.max(BEDROCK_LEVEL);
        let max_y = (chunk_min_y + 15)
            .min((column_top_y + 8).max((column.sample.sea_level.ceil() as i32) + 2));

        for world_y in min_y..=max_y {
            let local_y = world_y - chunk_min_y;
            if local_y < 0 || local_y >= CHUNK_SIZE as i32 {
                continue;
            }
            let block = Self::block_for(column, world_y);
            if block != BLOCK_AIR {
                chunk.set_block(local_x, local_y as usize, local_z, block);
            }
        }
    }

    fn block_for(column: &ColumnProfile, world_y: i32) -> BlockId {
        if world_y < BEDROCK_LEVEL {
            return BLOCK_AIR;
        }
        if world_y == BEDROCK_LEVEL {
            return BlockId::Rock;
        }
        if column.cover_y == world_y {
            return column.cover_block;
        }
        if column.liquid_surface_y >= world_y && world_y > column.surface_y {
            return column.liquid_block;
        }
        if world_y > column.surface_y {
            return BLOCK_AIR;
        }
        if Self::is_cave(column, world_y) {
            return if column.volcanic && world_y <= LAVA_LEVEL {
                BlockId::Lava
            } else {
                BLOCK_AIR
            };
        }
        if world_y == column.surface_y {
            return column.top_block;
        }
        if world_y >= column.surface_y - column.filler_depth {
            return column.filler_block;
        }
        if column.volcanic
            && world_y < column.surface_y - 8
            && column.sample.cave_richness > 0.40
            && column.cave_noise_at(world_y) > 0.72
        {
            return BlockId::Cobblestone;
        }
        column.deep_block
    }

    fn is_cave(column: &ColumnProfile, world_y: i32) -> bool {
        if world_y >= column.surface_y - 2 || world_y <= 2 {
            return false;
        }
        let mut cave = ProceduralNoise::value3d(
            column.cave_seed,
            column.world_x as f64 * 0.075,
            world_y as f64 * 0.080,
            column.world_z as f64 * 0.075,
        );
        cave += ProceduralNoise::value3d(
            column.cave_seed.wrapping_add(31),
            column.world_x as f64 * 0.032,
            world_y as f64 * 0.048,
            column.world_z as f64 * 0.032,
        ) * (0.12 + column.sample.cave_richness * 0.25);
        let threshold = 0.78 - column.sample.cave_richness * 0.18;
        cave > threshold
    }

    fn column_profile(
        &self,
        snapshot: &ChunkSnapshot,
        world_x: i32,
        world_z: i32,
    ) -> ColumnProfile {
        let local_x = world_x.rem_euclid(CHUNK_SIZE as i32);
        let local_z = world_z.rem_euclid(CHUNK_SIZE as i32);
        let sample = snapshot.sample_at(local_x, local_z).clone();

        let surface_y = 1.max(java_round_i32(sample.height));
        let mut liquid_surface_y = -1;
        let liquid_block = Self::block_from_name(&sample.liquid);

        if !sample.land {
            liquid_surface_y = java_round_i32(sample.sea_level);
        } else if sample.liquid != "none" {
            liquid_surface_y = if sample.liquid == "lava" {
                surface_y + 1
            } else {
                surface_y + 2
            };
        }

        let mut cover_block = Self::block_from_name(&sample.cover_block);
        let mut cover_y = if cover_block == BLOCK_AIR {
            -1
        } else {
            surface_y + 1
        };
        if cover_block == BlockId::SnowLayer && liquid_surface_y >= cover_y {
            cover_block = BLOCK_AIR;
            cover_y = -1;
        }

        ColumnProfile {
            world_x,
            world_z,
            surface_y,
            liquid_surface_y,
            top_block: Self::block_from_name(&sample.top_block),
            filler_block: Self::block_from_name(&sample.under_block),
            deep_block: Self::block_from_name(&sample.deep_block),
            filler_depth: Self::filler_depth_for(&sample),
            cover_block,
            cover_y,
            liquid_block,
            volcanic: sample.biome == "Volcanic Zone",
            cave_seed: ProceduralNoise::mix_seed(
                self.seed,
                &format!("{world_x}:{world_z}:legacy_cave"),
            ),
            sample,
        }
    }

    fn filler_depth_for(sample: &Sample) -> i32 {
        let top = sample.top_block.to_ascii_lowercase();
        if top.contains("sand") {
            return 4;
        }
        if top.contains("snow") || sample.biome == "Forest Simple" {
            return 4;
        }
        if top.contains("clay") || top.contains("gravel") {
            return 3;
        }
        3
    }

    fn snapshot_for(&self, chunk_x: i32, chunk_z: i32) -> ChunkSnapshot {
        if let Some(snapshot) = self.snapshots.borrow().get(&(chunk_x, chunk_z)) {
            return snapshot.clone();
        }
        let snapshot = self.build_snapshot(chunk_x, chunk_z);
        self.snapshots
            .borrow_mut()
            .insert((chunk_x, chunk_z), snapshot.clone());
        snapshot
    }

    fn build_snapshot(&self, chunk_x: i32, chunk_z: i32) -> ChunkSnapshot {
        let min_x = chunk_x << 4;
        let min_z = chunk_z << 4;
        let mut samples = Vec::with_capacity(CHUNK_SIZE * CHUNK_SIZE);
        for x in 0..CHUNK_SIZE as i32 {
            for z in 0..CHUNK_SIZE as i32 {
                samples.push(self.sampler.sample(min_x + x, min_z + z));
            }
        }
        ChunkSnapshot { samples }
    }

    fn apply_tree_pass(&self, chunk: &mut VoxelChunk) {
        let chunk_min_x = chunk.origin()[0].div_euclid(CHUNK_SIZE as i32) << 4;
        let chunk_min_z = chunk.origin()[2].div_euclid(CHUNK_SIZE as i32) << 4;
        let chunk_max_x = chunk_min_x + 15;
        let chunk_max_z = chunk_min_z + 15;
        let tree_seed = ProceduralNoise::mix_seed(self.seed, "legacy_tree_regions");

        for world_x in chunk_min_x - 6..=chunk_max_x + 6 {
            for world_z in chunk_min_z - 6..=chunk_max_z + 6 {
                if !Self::is_tree_anchor(tree_seed, world_x, world_z) {
                    continue;
                }
                let sample = self.sampler.sample(world_x, world_z);
                if sample.vegetation != "tree_simple"
                    || !sample.land
                    || sample.slope > 8.8
                    || sample.snow_coverage > 0.74
                {
                    continue;
                }
                let snowy = sample.biome.contains("Snow") || sample.biome.contains("Frozen");
                Self::stamp_tree(
                    chunk,
                    world_x,
                    java_round_i32(sample.height) + 1,
                    world_z,
                    snowy,
                );
            }
        }
    }

    fn is_tree_anchor(seed_salt: i64, world_x: i32, world_z: i32) -> bool {
        let cell_x = world_x.div_euclid(5);
        let cell_z = world_z.div_euclid(5);
        let candidate = ProceduralNoise::white2d(seed_salt, cell_x, cell_z);
        if candidate < 0.62 {
            return false;
        }
        let offset_x =
            ((ProceduralNoise::white2d(seed_salt.wrapping_add(11), cell_x, cell_z) * 0.5 + 0.5)
                * 4.999)
                .floor() as i32;
        let offset_z =
            ((ProceduralNoise::white2d(seed_salt.wrapping_add(23), cell_x, cell_z) * 0.5 + 0.5)
                * 4.999)
                .floor() as i32;
        world_x == cell_x * 5 + offset_x && world_z == cell_z * 5 + offset_z
    }

    fn stamp_tree(chunk: &mut VoxelChunk, base_x: i32, base_y: i32, base_z: i32, snowy: bool) {
        let trunk_height = if snowy { 4 } else { 5 };
        for i in 0..trunk_height {
            Self::set_block_if_inside(chunk, base_x, base_y + i, base_z, BlockId::Wood);
        }
        let leaf_radius: i32 = if snowy { 2 } else { 3 };
        let crown_base = base_y + trunk_height - 2;
        for dx in -leaf_radius..=leaf_radius {
            for dz in -leaf_radius..=leaf_radius {
                for dy in 0..=3_i32 {
                    let distance = dx.abs() + dz.abs() + (dy - 1).abs();
                    if distance > if snowy { 4 } else { 5 } {
                        continue;
                    }
                    if dx == 0 && dz == 0 && dy <= 1 {
                        continue;
                    }
                    Self::set_block_if_inside(
                        chunk,
                        base_x + dx,
                        crown_base + dy,
                        base_z + dz,
                        BlockId::Leaves,
                    );
                }
            }
        }
    }

    fn apply_structure_pass(&self, chunk: &mut VoxelChunk) {
        let chunk_min_x = chunk.origin()[0].div_euclid(CHUNK_SIZE as i32) << 4;
        let chunk_min_z = chunk.origin()[2].div_euclid(CHUNK_SIZE as i32) << 4;
        let chunk_max_x = chunk_min_x + 15;
        let chunk_max_z = chunk_min_z + 15;
        let structure_seed = ProceduralNoise::mix_seed(self.seed, "legacy_structures");

        let region_min_x = (chunk_min_x - 12).div_euclid(STRUCTURE_REGION_SIZE);
        let region_max_x = (chunk_max_x + 12).div_euclid(STRUCTURE_REGION_SIZE);
        let region_min_z = (chunk_min_z - 12).div_euclid(STRUCTURE_REGION_SIZE);
        let region_max_z = (chunk_max_z + 12).div_euclid(STRUCTURE_REGION_SIZE);

        for region_x in region_min_x..=region_max_x {
            for region_z in region_min_z..=region_max_z {
                let anchor_x = region_x * STRUCTURE_REGION_SIZE
                    + 8
                    + ((ProceduralNoise::white2d(
                        structure_seed.wrapping_add(13),
                        region_x,
                        region_z,
                    ) * 0.5
                        + 0.5)
                        * 24.0)
                        .floor() as i32;
                let anchor_z = region_z * STRUCTURE_REGION_SIZE
                    + 8
                    + ((ProceduralNoise::white2d(
                        structure_seed.wrapping_add(31),
                        region_x,
                        region_z,
                    ) * 0.5
                        + 0.5)
                        * 24.0)
                        .floor() as i32;
                let sample = self.sampler.sample(anchor_x, anchor_z);
                if !sample.land
                    || sample.slope > 5.8
                    || sample.height <= sample.sea_level
                    || (sample.structure == "none" && sample.biome != "Forest Simple")
                {
                    continue;
                }

                let base_y = java_round_i32(sample.height) + 1;
                if sample.structure == "altar_volcanico" || sample.biome == "Volcanic Zone" {
                    Self::stamp_volcanic_altar(chunk, anchor_x, base_y, anchor_z);
                } else if sample.biome == "Sandstone Desert" || sample.biome == "Sandy Coast" {
                    Self::stamp_sandstone_tower(chunk, anchor_x, base_y, anchor_z);
                } else if sample.biome == "Forest Simple" {
                    Self::stamp_plank_hut(chunk, anchor_x, base_y, anchor_z);
                } else {
                    Self::stamp_stone_ruin(chunk, anchor_x, base_y, anchor_z);
                }
            }
        }
    }

    fn stamp_stone_ruin(chunk: &mut VoxelChunk, base_x: i32, base_y: i32, base_z: i32) {
        for dx in -2..=2 {
            for dz in -2..=2 {
                Self::set_block_if_inside(
                    chunk,
                    base_x + dx,
                    base_y - 1,
                    base_z + dz,
                    BlockId::Cobblestone,
                );
                if dx.abs() == 2 || dz.abs() == 2 {
                    Self::set_block_if_inside(
                        chunk,
                        base_x + dx,
                        base_y,
                        base_z + dz,
                        BlockId::StoneBrick,
                    );
                    if (dx + dz) % 2 == 0 {
                        Self::set_block_if_inside(
                            chunk,
                            base_x + dx,
                            base_y + 1,
                            base_z + dz,
                            BlockId::Cobblestone,
                        );
                    }
                }
            }
        }
    }

    fn stamp_plank_hut(chunk: &mut VoxelChunk, base_x: i32, base_y: i32, base_z: i32) {
        for dx in -2..=2 {
            for dz in -2..=2 {
                Self::set_block_if_inside(
                    chunk,
                    base_x + dx,
                    base_y - 1,
                    base_z + dz,
                    BlockId::Planks,
                );
                let wall = dx.abs() == 2 || dz.abs() == 2;
                if wall {
                    Self::set_block_if_inside(
                        chunk,
                        base_x + dx,
                        base_y,
                        base_z + dz,
                        BlockId::Planks,
                    );
                    Self::set_block_if_inside(
                        chunk,
                        base_x + dx,
                        base_y + 1,
                        base_z + dz,
                        BlockId::Wood,
                    );
                }
            }
        }
        for dx in -2..=2 {
            for dz in -2..=2 {
                Self::set_block_if_inside(
                    chunk,
                    base_x + dx,
                    base_y + 2,
                    base_z + dz,
                    BlockId::Leaves,
                );
            }
        }
    }

    fn stamp_sandstone_tower(chunk: &mut VoxelChunk, base_x: i32, base_y: i32, base_z: i32) {
        for dx in -1..=1_i32 {
            for dz in -1..=1_i32 {
                for dy in -1..=3_i32 {
                    let shell = dx.abs() == 1 || dz.abs() == 1 || dy == -1 || dy == 3;
                    if shell {
                        Self::set_block_if_inside(
                            chunk,
                            base_x + dx,
                            base_y + dy,
                            base_z + dz,
                            BlockId::Sandstone,
                        );
                    }
                }
            }
        }
    }

    fn stamp_volcanic_altar(chunk: &mut VoxelChunk, base_x: i32, base_y: i32, base_z: i32) {
        for dx in -1..=1 {
            for dz in -1..=1 {
                Self::set_block_if_inside(
                    chunk,
                    base_x + dx,
                    base_y - 1,
                    base_z + dz,
                    BlockId::Cobblestone,
                );
            }
        }
        Self::set_block_if_inside(chunk, base_x, base_y, base_z, BlockId::Lava);
        Self::set_block_if_inside(chunk, base_x, base_y + 1, base_z, BlockId::Stone);
    }

    fn set_block_if_inside(
        chunk: &mut VoxelChunk,
        world_x: i32,
        world_y: i32,
        world_z: i32,
        block: BlockId,
    ) {
        let origin = chunk.origin();
        let chunk_x = world_x.div_euclid(CHUNK_SIZE as i32);
        let chunk_y = world_y.div_euclid(CHUNK_SIZE as i32);
        let chunk_z = world_z.div_euclid(CHUNK_SIZE as i32);
        if chunk_x != origin[0].div_euclid(CHUNK_SIZE as i32)
            || chunk_y != origin[1].div_euclid(CHUNK_SIZE as i32)
            || chunk_z != origin[2].div_euclid(CHUNK_SIZE as i32)
        {
            return;
        }
        let local_x = world_x.rem_euclid(CHUNK_SIZE as i32);
        let local_y = world_y.rem_euclid(CHUNK_SIZE as i32);
        let local_z = world_z.rem_euclid(CHUNK_SIZE as i32);
        if block != BLOCK_AIR && chunk.block(local_x, local_y, local_z) == BLOCK_AIR {
            chunk.set_block(local_x as usize, local_y as usize, local_z as usize, block);
        }
    }

    fn block_from_name(name: &str) -> BlockId {
        if name.trim().is_empty() || name == "none" {
            return BLOCK_AIR;
        }
        let normalized = name.to_ascii_lowercase();
        if normalized.starts_with("grass") {
            return BlockId::Grass;
        }
        if normalized.starts_with("dirt") {
            return BlockId::Dirt;
        }
        if normalized.starts_with("rock") {
            return BlockId::Stone;
        }
        if normalized.starts_with("cobblestone") {
            return BlockId::Cobblestone;
        }
        if normalized.starts_with("sandstone") {
            return BlockId::Sandstone;
        }
        if normalized.starts_with("sand") {
            return BlockId::Sand;
        }
        if normalized.starts_with("gravel") {
            return BlockId::Gravel;
        }
        if normalized.starts_with("clay") {
            return BlockId::Clay;
        }
        if normalized.starts_with("snow_layer") {
            return BlockId::SnowLayer;
        }
        if normalized.starts_with("snow_brick") {
            return BlockId::SnowBrick;
        }
        if normalized.starts_with("snow") {
            return BlockId::Snow;
        }
        if normalized.starts_with("ice") {
            return BlockId::Ice;
        }
        if normalized.starts_with("water") {
            return BlockId::Water;
        }
        if normalized.starts_with("lava") {
            return BlockId::Lava;
        }
        if normalized.starts_with("wood") {
            return BlockId::Wood;
        }
        if normalized.starts_with("planks") {
            return BlockId::Planks;
        }
        if normalized.starts_with("leaves") {
            return BlockId::Leaves;
        }
        if normalized.starts_with("stone brick") {
            return BlockId::StoneBrick;
        }
        if normalized.starts_with("obsidian") {
            return BlockId::Obsidian;
        }
        BlockId::Stone
    }
}

impl ChunkGenerator for OdeugProceduralChunkGenerator {
    fn id(&self) -> &'static str {
        "legacy_genlayer_procedural"
    }

    fn display_name(&self) -> &'static str {
        "Procedural Legacy"
    }

    fn generate_chunk(&self, chunk: &mut VoxelChunk) {
        OdeugProceduralChunkGenerator::generate_chunk(self, chunk);
    }

    fn suggest_spawn_point(&self) -> SpawnPoint {
        let origin = self.snapshot_for(0, 0);
        let probe = origin.sample_at(8, 8);
        let y = ((java_round_i64(probe.height) + 4) as f64).max(probe.sea_level + 4.0);
        SpawnPoint::new(8.5, y as f32, 8.5)
    }

    fn vertical_chunk_range_below_player(&self) -> i32 {
        3
    }

    fn vertical_chunk_range_above_player(&self) -> i32 {
        4
    }
}

/// `Sample[16][16]` de Java indexado como `samples[localX][localZ]`.
///
/// El build itera `x` exterior y `z` interior, por lo que el índice lineal es
/// `x * CHUNK_SIZE + z`, igual que `x * 16 + z`.
#[derive(Clone)]
struct ChunkSnapshot {
    samples: Vec<Sample>,
}

impl ChunkSnapshot {
    fn sample_at(&self, x: i32, z: i32) -> &Sample {
        &self.samples[(x as usize) * CHUNK_SIZE + z as usize]
    }
}

/// Datos derivados de una columna que `blockFor` necesita.
struct ColumnProfile {
    world_x: i32,
    world_z: i32,
    sample: Sample,
    surface_y: i32,
    liquid_surface_y: i32,
    top_block: BlockId,
    filler_block: BlockId,
    deep_block: BlockId,
    filler_depth: i32,
    cover_block: BlockId,
    cover_y: i32,
    liquid_block: BlockId,
    volcanic: bool,
    cave_seed: i64,
}

impl ColumnProfile {
    fn cave_noise_at(&self, world_y: i32) -> f64 {
        ProceduralNoise::value3d(
            self.cave_seed.wrapping_add(71),
            self.world_x as f64 * 0.046,
            world_y as f64 * 0.062,
            self.world_z as f64 * 0.046,
        )
    }
}

/// `Math.round(double)` devuelve `long`; esta versión conserva el redondeo
/// hacia arriba en los puntos medios y el resultado para NaN.
fn java_round_i64(value: f64) -> i64 {
    if value.is_nan() {
        return 0;
    }
    (value + 0.5).floor() as i64
}

fn java_round_i32(value: f64) -> i32 {
    java_round_i64(value) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_from_name_matches_java_order() {
        assert_eq!(
            BlockId::Air,
            OdeugProceduralChunkGenerator::block_from_name("none")
        );
        assert_eq!(
            BlockId::Grass,
            OdeugProceduralChunkGenerator::block_from_name("grass (A)")
        );
        assert_eq!(
            BlockId::Stone,
            OdeugProceduralChunkGenerator::block_from_name("rock")
        );
        assert_eq!(
            BlockId::Snow,
            OdeugProceduralChunkGenerator::block_from_name("snow layer (A)")
        );
        assert_eq!(
            BlockId::SnowLayer,
            OdeugProceduralChunkGenerator::block_from_name("snow_layer (A)")
        );
        assert_eq!(
            BlockId::Stone,
            OdeugProceduralChunkGenerator::block_from_name("unknown")
        );
    }

    #[test]
    fn generator_identifiers_match_java() {
        let generator = OdeugProceduralChunkGenerator::new(1234, LegacyGenLayerConfig::defaults());
        assert_eq!("legacy_genlayer_procedural", generator.id());
        assert_eq!("Procedural Legacy", generator.display_name());
        assert_eq!(3, generator.vertical_chunk_range_below_player());
        assert_eq!(4, generator.vertical_chunk_range_above_player());
    }
}
