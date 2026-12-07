use crate::world::block::{BlockFace, BlockId};
use crate::world::texture_atlas::TextureAtlas;

pub const CHUNK_SIZE: usize = 16;
const BLOCK_COUNT: usize = CHUNK_SIZE * CHUNK_SIZE * CHUNK_SIZE;

/// Chunk CPU de 16³ bloques. La malla omite las caras pegadas a otro bloque sólido.
pub struct VoxelChunk {
    origin: [i32; 3],
    blocks: [u8; BLOCK_COUNT],
}

impl VoxelChunk {
    pub fn new(origin: [i32; 3]) -> Self {
        Self {
            origin,
            blocks: [0; BLOCK_COUNT],
        }
    }

    pub fn demo() -> Self {
        let mut chunk = Self::new([0, 0, 0]);
        for z in 0..CHUNK_SIZE {
            for x in 0..CHUNK_SIZE {
                chunk.set_block(x, 0, z, BlockId::Dirt);
                chunk.set_block(x, 1, z, BlockId::Grass);
            }
        }
        for z in 5..8 {
            for x in 5..8 {
                chunk.set_block(x, 2, z, BlockId::Stone);
            }
        }
        chunk
    }

    /// Origen global en bloques de este chunk.
    pub fn origin(&self) -> [i32; 3] {
        self.origin
    }

    /// Reconstruye un chunk a partir de sus bytes serializados del mismo formato de bloques.
    pub fn from_serialized(origin: [i32; 3], blocks: &[u8]) -> Result<Self, String> {
        if blocks.len() != BLOCK_COUNT {
            return Err(format!("Chunk inválido: se esperaban {BLOCK_COUNT} bytes"));
        }
        let mut data = [0; BLOCK_COUNT];
        data.copy_from_slice(blocks);
        Ok(Self {
            origin,
            blocks: data,
        })
    }

    /// Devuelve los bytes de bloques en el orden X + Y·16 + Z·256.
    pub fn serialized_blocks(&self) -> &[u8; BLOCK_COUNT] {
        &self.blocks
    }

    pub fn set_block(&mut self, x: usize, y: usize, z: usize, block: BlockId) {
        if x < CHUNK_SIZE && y < CHUNK_SIZE && z < CHUNK_SIZE {
            self.blocks[index(x, y, z)] = block as u8;
        }
    }

    /// Cambia un bloque local y devuelve `false` si la posición queda fuera del chunk.
    pub fn edit_block(&mut self, position: [i32; 3], block: BlockId) -> bool {
        let [x, y, z] = position;
        if x < 0
            || y < 0
            || z < 0
            || x >= CHUNK_SIZE as i32
            || y >= CHUNK_SIZE as i32
            || z >= CHUNK_SIZE as i32
        {
            return false;
        }
        self.blocks[index(x as usize, y as usize, z as usize)] = block as u8;
        true
    }

    /// Busca el primer bloque seleccionable en el rayo y devuelve su celda y la celda vacía anterior.
    pub fn raycast(
        &self,
        origin: glam::Vec3,
        direction: glam::Vec3,
        max_distance: f32,
    ) -> Option<([i32; 3], [i32; 3])> {
        if direction.length_squared() < 1.0e-8 || max_distance < 0.0 {
            return None;
        }
        let direction = direction.normalize();
        let mut cell = [
            origin.x.floor() as i32,
            origin.y.floor() as i32,
            origin.z.floor() as i32,
        ];
        let mut previous = cell;
        let step = [
            if direction.x > 0.0 {
                1
            } else if direction.x < 0.0 {
                -1
            } else {
                0
            },
            if direction.y > 0.0 {
                1
            } else if direction.y < 0.0 {
                -1
            } else {
                0
            },
            if direction.z > 0.0 {
                1
            } else if direction.z < 0.0 {
                -1
            } else {
                0
            },
        ];
        let components = [direction.x, direction.y, direction.z];
        let origins = [origin.x, origin.y, origin.z];
        let mut t_max = [0.0_f32; 3];
        let mut t_delta = [f32::INFINITY; 3];
        for axis in 0..3 {
            if components[axis] != 0.0 {
                let boundary = if step[axis] > 0 {
                    cell[axis] as f32 + 1.0
                } else {
                    cell[axis] as f32
                };
                t_max[axis] = ((boundary - origins[axis]) / components[axis]).max(0.0);
                t_delta[axis] = (1.0 / components[axis]).abs();
            } else {
                t_max[axis] = f32::INFINITY;
            }
        }
        loop {
            let local = [
                cell[0] - self.origin[0],
                cell[1] - self.origin[1],
                cell[2] - self.origin[2],
            ];
            let block = self.block(local[0], local[1], local[2]);
            if block != BlockId::Air && !block.is_fluid() {
                return Some((
                    local,
                    [
                        previous[0] - self.origin[0],
                        previous[1] - self.origin[1],
                        previous[2] - self.origin[2],
                    ],
                ));
            }
            let axis = if t_max[0] <= t_max[1] && t_max[0] <= t_max[2] {
                0
            } else if t_max[1] <= t_max[2] {
                1
            } else {
                2
            };
            if t_max[axis] > max_distance {
                return None;
            }
            previous = cell;
            cell[axis] += step[axis];
            t_max[axis] += t_delta[axis];
        }
    }

    pub fn block(&self, x: i32, y: i32, z: i32) -> BlockId {
        if x < 0
            || y < 0
            || z < 0
            || x >= CHUNK_SIZE as i32
            || y >= CHUNK_SIZE as i32
            || z >= CHUNK_SIZE as i32
        {
            return BlockId::Air;
        }
        BlockId::from_raw(self.blocks[index(x as usize, y as usize, z as usize)])
            .unwrap_or(BlockId::Air)
    }

    pub fn build_mesh(&self, atlas: &TextureAtlas) -> Result<Vec<f32>, String> {
        self.build_mesh_with_neighbors(atlas, &[])
    }

    /// Genera la malla ocultando caras contra este chunk y los vecinos suministrados.
    pub fn build_mesh_with_neighbors(
        &self,
        atlas: &TextureAtlas,
        neighbors: &[&VoxelChunk],
    ) -> Result<Vec<f32>, String> {
        Ok(self.build_mesh_layers_with_neighbors(atlas, neighbors)?.0)
    }

    /// Genera geometría opaca, cutout y translúcida en buffers independientes.
    pub fn build_mesh_layers_with_neighbors(
        &self,
        atlas: &TextureAtlas,
        neighbors: &[&VoxelChunk],
    ) -> Result<(Vec<f32>, Vec<f32>, Vec<f32>), String> {
        self.build_mesh_layers_with_neighbors_frame(atlas, neighbors, 1)
    }

    pub fn build_mesh_layers_with_neighbors_frame(
        &self,
        atlas: &TextureAtlas,
        neighbors: &[&VoxelChunk],
        fluid_frame: u8,
    ) -> Result<(Vec<f32>, Vec<f32>, Vec<f32>), String> {
        let mut vertices = Vec::with_capacity(16 * 1024);
        let mut cutout = Vec::new();
        let mut translucent = Vec::new();
        for z in 0..CHUNK_SIZE as i32 {
            for y in 0..CHUNK_SIZE as i32 {
                for x in 0..CHUNK_SIZE as i32 {
                    let block = self.block(x, y, z);
                    if block == BlockId::Air {
                        continue;
                    }
                    if block.is_fluid() {
                        self.emit_fluid(
                            &mut translucent,
                            atlas,
                            neighbors,
                            [x, y, z],
                            block,
                            fluid_frame,
                        )?;
                        continue;
                    }
                    if block == BlockId::SnowLayer {
                        for face in BlockFace::ALL {
                            let d = face.neighbor_offset();
                            let neighbor =
                                self.block_or_neighbor([x + d[0], y + d[1], z + d[2]], neighbors);
                            if snow_layer_face_visible(face, neighbor) {
                                let region = atlas
                                    .region(block, face)
                                    .ok_or_else(|| "Falta textura de capa de nieve".to_owned())?;
                                emit_face_height(
                                    &mut vertices,
                                    self.origin,
                                    [x, y, z],
                                    block,
                                    face,
                                    region,
                                    0.125,
                                    self.face_ambient_occlusion([x, y, z], face, neighbors),
                                );
                            }
                        }
                        continue;
                    }
                    if is_plant(block) {
                        let variant = match block {
                            BlockId::AliagaBase => "0",
                            BlockId::AliagaTop => "1",
                            _ => "",
                        };
                        let region = atlas
                            .region_named(block.definition().texture_name, variant)
                            .ok_or_else(|| format!("Falta textura de planta {block:?}"))?;
                        emit_plant(&mut cutout, self.origin, [x, y, z], region);
                        continue;
                    }
                    if block == BlockId::Leaves || block == BlockId::Ice {
                        let target = if block == BlockId::Leaves {
                            &mut cutout
                        } else {
                            &mut translucent
                        };
                        for face in BlockFace::ALL {
                            let d = face.neighbor_offset();
                            let neighbor =
                                self.block_or_neighbor([x + d[0], y + d[1], z + d[2]], neighbors);
                            let hidden = if block == BlockId::Leaves {
                                is_occluding(neighbor)
                            } else {
                                neighbor == BlockId::Ice || is_occluding(neighbor)
                            };
                            if hidden {
                                continue;
                            }
                            let region = atlas.region(block, face).ok_or_else(|| {
                                format!("Falta textura de bloque transparente {block:?}")
                            })?;
                            emit_face_height(
                                target,
                                self.origin,
                                [x, y, z],
                                block,
                                face,
                                region,
                                1.0,
                                [1.0; 4],
                            );
                        }
                        continue;
                    }
                    if block == BlockId::Fire {
                        emit_fire(
                            &mut translucent,
                            self.origin,
                            [x, y, z],
                            atlas.fire_frames()[0],
                            load_fire_layers(),
                        );
                        continue;
                    }
                    if !block.is_solid() {
                        continue;
                    }
                    for face in BlockFace::ALL {
                        let offset = face.neighbor_offset();
                        let neighbor = self.block_or_neighbor(
                            [x + offset[0], y + offset[1], z + offset[2]],
                            neighbors,
                        );
                        if is_occluding(neighbor) {
                            continue;
                        }
                        let region = atlas.region(block, face).ok_or_else(|| {
                            format!("No hay textura atlas para {block:?} ({face:?})")
                        })?;
                        emit_face_height(
                            &mut vertices,
                            self.origin,
                            [x, y, z],
                            block,
                            face,
                            region,
                            1.0,
                            self.face_ambient_occlusion([x, y, z], face, neighbors),
                        );
                    }
                }
            }
        }
        Ok((vertices, cutout, translucent))
    }

    fn emit_fluid(
        &self,
        out: &mut Vec<f32>,
        atlas: &TextureAtlas,
        neighbors: &[&VoxelChunk],
        pos: [i32; 3],
        block: BlockId,
        fluid_frame: u8,
    ) -> Result<(), String> {
        // Java keeps liquids out of the opaque pass, gives sources 88% height,
        // and averages the four cells touching each surface corner.
        let frame = atlas
            .region_named(
                if block.is_water() { "water" } else { "lava" },
                &format!("F{}", fluid_frame.clamp(1, 5)),
            )
            .ok_or_else(|| format!("Falta textura de fluido para {block:?}"))?;
        let level = block.fluid_level().unwrap_or(0);
        let depth = liquid_depth(level);
        let base_height = 1.0 - depth;
        let [x, y, z] = pos;
        for face in BlockFace::ALL {
            let d = face.neighbor_offset();
            let neighbor = self.block_or_neighbor([x + d[0], y + d[1], z + d[2]], neighbors);
            if if block.is_water() {
                neighbor.is_water()
            } else {
                neighbor.is_lava()
            } {
                continue;
            }
            if face == BlockFace::Bottom && is_occluding(neighbor) {
                continue;
            }
            let corners = face.corners();
            let mut verts = [[0.0; 3]; 4];
            for (i, c) in corners.iter().enumerate() {
                let mut h = base_height;
                if c[1] > 0.5 {
                    let mut sum = 0.0;
                    let mut count = 0.0;
                    let mut source = false;
                    for ox in [-1, 0] {
                        for oz in [-1, 0] {
                            let at = self.block_or_neighbor(
                                [x + c[0] as i32 + ox, y, z + c[2] as i32 + oz],
                                neighbors,
                            );
                            if at.is_fluid() {
                                let l = at.fluid_level().unwrap_or(0);
                                let dep = liquid_depth(l);
                                if l == 0 || l >= 8 {
                                    sum += dep * 10.0;
                                    count += 10.0;
                                    source = true;
                                }
                                sum += dep;
                                count += 1.0;
                            } else {
                                sum += 1.0;
                                count += 1.0;
                            }
                        }
                    }
                    let mut dep = if count == 0.0 { depth } else { sum / count };
                    if source {
                        dep = dep.min(0.12);
                    }
                    h = 1.0 - dep;
                    if self
                        .block_or_neighbor([x + c[0] as i32, y + 1, z + c[2] as i32], neighbors)
                        .is_fluid()
                    {
                        h = 1.0;
                    }
                    h -= 0.001;
                }
                verts[i] = [c[0], if c[1] > 0.5 { h } else { c[1] }, c[2]];
            }
            let order = [0, 1, 2, 0, 2, 3];
            for idx in order {
                let p = verts[idx];
                let (uf, vf) = if face == BlockFace::Top || face == BlockFace::Bottom {
                    (p[0], p[2])
                } else if face == BlockFace::PositiveX || face == BlockFace::NegativeX {
                    (p[2], 1.0 - p[1])
                } else {
                    (p[0], 1.0 - p[1])
                };
                let tint = if block.is_water() {
                    [1.0, 1.0, 1.0, 1.0]
                } else {
                    [1.0, 0.4, 0.1, 1.0]
                };
                let material = if face == BlockFace::Bottom && block.is_water() {
                    -(block as u8 as f32)
                } else {
                    block as u8 as f32
                };
                out.extend_from_slice(&[
                    self.origin[0] as f32 + x as f32 + p[0],
                    self.origin[1] as f32 + y as f32 + p[1],
                    self.origin[2] as f32 + z as f32 + p[2],
                    tint[0] * face.shade(),
                    tint[1] * face.shade(),
                    tint[2] * face.shade(),
                    tint[3],
                    frame.u0 + uf * (frame.u1 - frame.u0),
                    frame.v0 + vf * (frame.v1 - frame.v0),
                    material,
                    15.0,
                    0.0,
                ]);
            }
        }
        Ok(())
    }

    fn block_or_neighbor(&self, local: [i32; 3], neighbors: &[&VoxelChunk]) -> BlockId {
        if (0..CHUNK_SIZE as i32).contains(&local[0])
            && (0..CHUNK_SIZE as i32).contains(&local[1])
            && (0..CHUNK_SIZE as i32).contains(&local[2])
        {
            return self.block(local[0], local[1], local[2]);
        }
        let world = [
            self.origin[0] + local[0],
            self.origin[1] + local[1],
            self.origin[2] + local[2],
        ];
        for chunk in neighbors {
            let origin = chunk.origin;
            let point = [
                world[0] - origin[0],
                world[1] - origin[1],
                world[2] - origin[2],
            ];
            if (0..CHUNK_SIZE as i32).contains(&point[0])
                && (0..CHUNK_SIZE as i32).contains(&point[1])
                && (0..CHUNK_SIZE as i32).contains(&point[2])
            {
                return chunk.block(point[0], point[1], point[2]);
            }
        }
        BlockId::Air
    }

    /// Calcula el AO por esquina con los mismos factores y suavizado que Java.
    fn face_ambient_occlusion(
        &self,
        pos: [i32; 3],
        face: BlockFace,
        neighbors: &[&VoxelChunk],
    ) -> [f32; 4] {
        let corners = face.corners();
        let mut ao: [f32; 4] = corners.map(|corner| {
            let dx = if corner[0] > 0.5 { 1 } else { -1 };
            let dy = if corner[1] > 0.5 { 1 } else { -1 };
            let dz = if corner[2] > 0.5 { 1 } else { -1 };
            let (side1, side2, diagonal) = match face {
                BlockFace::PositiveX | BlockFace::NegativeX => {
                    let nx = face.neighbor_offset()[0];
                    ([nx, dy, 0], [nx, 0, dz], [nx, dy, dz])
                }
                BlockFace::Top | BlockFace::Bottom => {
                    let ny = face.neighbor_offset()[1];
                    ([dx, ny, 0], [0, ny, dz], [dx, ny, dz])
                }
                BlockFace::PositiveZ | BlockFace::NegativeZ => {
                    let nz = face.neighbor_offset()[2];
                    ([dx, 0, nz], [0, dy, nz], [dx, dy, nz])
                }
            };
            let occludes = |offset: [i32; 3]| {
                let block = self.block_or_neighbor(
                    [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]],
                    neighbors,
                );
                is_ao_occluder(block)
            };
            let a = occludes(side1);
            let b = occludes(side2);
            let c = occludes(diagonal);
            let count = if a && b {
                3
            } else {
                a as u8 + b as u8 + c as u8
            };
            match count {
                1 => 0.985,
                2 => 0.965,
                3 => 0.94,
                _ => 1.0,
            }
        });

        let original = ao;
        for i in 0..4 {
            let edge_a = (i + 1) % 4;
            let edge_b = (i + 3) % 4;
            let diagonal = (i + 2) % 4;
            let blurred = (original[i] * 4.0
                + original[edge_a] * 2.0
                + original[edge_b] * 2.0
                + original[diagonal])
                / 9.0;
            let blended = original[i] + (blurred - original[i]) * 0.95;
            ao[i] = (blended + (1.0 - blended) * 0.18).clamp(0.0, 1.0);
        }
        ao
    }
}

#[cfg(test)]
mod fluid_mesh_tests {
    use super::*;

    #[test]
    fn fluid_mesh_generates_surface_at_java_source_height() {
        assert!((liquid_depth(0) - 0.12).abs() < f32::EPSILON);
        assert!((1.0 - liquid_depth(0) - 0.001 - 0.879).abs() < 1.0e-6);
        assert!((liquid_depth(7) - 8.0 / 8.5).abs() < f32::EPSILON);
        assert_eq!(liquid_depth(8), liquid_depth(0));
        assert_eq!(BlockId::Water.fluid_level(), Some(0));
    }

    #[test]
    fn snow_layer_mesh_is_one_eighth_block_high() {
        let mut vertices = Vec::new();
        let region = crate::world::texture_atlas::TextureRegion {
            u0: 0.0,
            v0: 0.0,
            u1: 1.0,
            v1: 1.0,
        };
        emit_face_height(
            &mut vertices,
            [0; 3],
            [0; 3],
            BlockId::SnowLayer,
            BlockFace::Top,
            region,
            0.125,
            [1.0; 4],
        );
        let highest = vertices
            .chunks_exact(12)
            .map(|vertex| vertex[1])
            .fold(0.0_f32, f32::max);
        assert_eq!(vertices.len(), 72);
        assert!((highest - 0.125).abs() < f32::EPSILON);
        assert!(!snow_layer_face_visible(BlockFace::Top, BlockId::SnowLayer));
        assert!(snow_layer_face_visible(BlockFace::Top, BlockId::Air));
    }

    #[test]
    fn plant_mesh_contains_two_double_sided_crossed_planes() {
        let mut vertices = Vec::new();
        let region = crate::world::texture_atlas::TextureRegion {
            u0: 0.0,
            v0: 0.0,
            u1: 1.0,
            v1: 1.0,
        };
        emit_plant(&mut vertices, [0; 3], [2, 3, 4], region);
        assert_eq!(vertices.len(), 24 * 12);
        assert!(vertices.chunks_exact(12).all(|vertex| vertex[6] == 1.0));
    }

    #[test]
    fn fire_layout_emits_all_six_configured_layers_on_both_sides() {
        let layers = load_fire_layers();
        assert_eq!(layers.len(), 6);
        let mut vertices = Vec::new();
        let frame = crate::world::texture_atlas::TextureRegion {
            u0: 0.25,
            v0: 0.0,
            u1: 0.3125,
            v1: 0.0625,
        };
        emit_fire(&mut vertices, [0; 3], [0; 3], frame, layers);
        assert_eq!(vertices.len(), 6 * 12 * 12);
        assert!(
            vertices
                .chunks_exact(12)
                .all(|vertex| vertex[9] == BlockId::Fire as u8 as f32)
        );
    }

    #[test]
    fn transparent_neighbors_do_not_occlude_opaque_faces() {
        for transparent in [
            BlockId::Leaves,
            BlockId::Ice,
            BlockId::SnowLayer,
            BlockId::Water,
            BlockId::Fire,
            BlockId::Grass2,
        ] {
            assert!(
                !is_occluding(transparent),
                "{transparent:?} debe dejar visible la cara vecina"
            );
        }
        assert!(is_occluding(BlockId::Stone));
        assert!(is_occluding(BlockId::Snow));
    }
}

fn index(x: usize, y: usize, z: usize) -> usize {
    x + y * CHUNK_SIZE + z * CHUNK_SIZE * CHUNK_SIZE
}

fn liquid_depth(level: u8) -> f32 {
    if level == 0 || level >= 8 {
        0.12
    } else {
        (level as f32 + 1.0) / 8.5
    }
}

fn snow_layer_face_visible(face: BlockFace, neighbor: BlockId) -> bool {
    if neighbor == BlockId::Air {
        return true;
    }
    if face == BlockFace::Top && neighbor == BlockId::SnowLayer {
        return false;
    }
    if face == BlockFace::Bottom {
        return false;
    }
    if matches!(neighbor, BlockId::SnowLayer | BlockId::Snow) {
        return false;
    }
    matches!(neighbor, BlockId::Ice | BlockId::Leaves | BlockId::Fire)
        || neighbor.is_fluid()
        || !neighbor.is_solid()
}

fn is_plant(block: BlockId) -> bool {
    matches!(
        block,
        BlockId::AliagaBase | BlockId::AliagaTop | BlockId::Grass2 | BlockId::RoseFlower
    )
}

fn is_occluding(block: BlockId) -> bool {
    block.is_solid() && !matches!(block, BlockId::Ice | BlockId::Leaves | BlockId::SnowLayer)
}

#[derive(Clone, Copy)]
struct FireLayer {
    x: f32,
    y: f32,
    z: f32,
    width: f32,
    height: f32,
    stretch: f32,
    yaw: f32,
    tilt_x: f32,
    tilt_z: f32,
    alpha: f32,
}

fn load_fire_layers() -> &'static [FireLayer] {
    static LAYERS: std::sync::OnceLock<Vec<FireLayer>> = std::sync::OnceLock::new();
    LAYERS.get_or_init(|| {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fire_layout.json");
        let parsed = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
        let layers = parsed
            .and_then(|json| json.get("layers")?.as_array().cloned())
            .unwrap_or_default();
        let parsed: Vec<_> = layers
            .iter()
            .filter_map(|layer| {
                Some(FireLayer {
                    x: layer.get("x")?.as_f64()? as f32,
                    y: layer.get("y")?.as_f64()? as f32,
                    z: layer.get("z")?.as_f64()? as f32,
                    width: layer.get("width")?.as_f64()? as f32,
                    height: layer.get("height")?.as_f64()? as f32,
                    stretch: layer.get("stretchUp")?.as_f64()? as f32,
                    yaw: layer.get("yawDeg")?.as_f64()? as f32,
                    tilt_x: layer.get("tiltXDeg")?.as_f64()? as f32,
                    tilt_z: layer.get("tiltZDeg")?.as_f64()? as f32,
                    alpha: layer.get("alpha")?.as_f64()? as f32,
                })
            })
            .collect();
        if parsed.is_empty() {
            vec![
                FireLayer {
                    x: 0.0,
                    y: 0.52,
                    z: 0.0,
                    width: 0.70,
                    height: 1.05,
                    stretch: 1.25,
                    yaw: 0.0,
                    tilt_x: 0.0,
                    tilt_z: 0.0,
                    alpha: 1.0,
                },
                FireLayer {
                    x: 0.0,
                    y: 0.52,
                    z: 0.0,
                    width: 0.70,
                    height: 1.05,
                    stretch: 1.25,
                    yaw: 90.0,
                    tilt_x: 0.0,
                    tilt_z: 0.0,
                    alpha: 1.0,
                },
            ]
        } else {
            parsed
        }
    })
}

fn emit_fire(
    out: &mut Vec<f32>,
    origin: [i32; 3],
    pos: [i32; 3],
    frame: crate::world::texture_atlas::TextureRegion,
    layers: &[FireLayer],
) {
    let aspect = 1.0_f32;
    let [bx, by, bz] = pos;
    for layer in layers {
        let mut width = layer.width;
        let mut height = layer.height;
        let plane_aspect = width / layer.height.max(0.0001);
        if aspect > plane_aspect {
            height = width / aspect;
        } else {
            width = height * aspect;
        }
        height *= layer.stretch.max(0.25);
        let base = [
            [-width * 0.5, 0.0, 0.0],
            [width * 0.5, 0.0, 0.0],
            [width * 0.5, height, 0.0],
            [-width * 0.5, height, 0.0],
        ];
        let (sy, cy) = (layer.yaw.to_radians().sin(), layer.yaw.to_radians().cos());
        let (sx, cx) = (
            layer.tilt_x.to_radians().sin(),
            layer.tilt_x.to_radians().cos(),
        );
        let (sz, cz) = (
            layer.tilt_z.to_radians().sin(),
            layer.tilt_z.to_radians().cos(),
        );
        let vertices: Vec<[f32; 3]> = base
            .iter()
            .map(|p| {
                let rx = [p[0], p[1] * cx - p[2] * sx, p[1] * sx + p[2] * cx];
                let rz = [rx[0] * cz - rx[1] * sz, rx[0] * sz + rx[1] * cz, rx[2]];
                let ry = [rz[0] * cy + rz[2] * sy, rz[1], -rz[0] * sy + rz[2] * cy];
                [
                    origin[0] as f32 + bx as f32 + 0.5 + layer.x + ry[0],
                    origin[1] as f32 + by as f32 + (layer.y - 0.5) + ry[1],
                    origin[2] as f32 + bz as f32 + 0.5 + layer.z + ry[2],
                ]
            })
            .collect();
        let uv = [
            [frame.u0, frame.v1],
            [frame.u1, frame.v1],
            [frame.u1, frame.v0],
            [frame.u0, frame.v0],
        ];
        for (order, shade) in [([0, 1, 2, 0, 2, 3], 1.0_f32), ([0, 3, 2, 0, 2, 1], 0.88)] {
            for idx in order {
                let p = vertices[idx];
                let t = uv[idx];
                out.extend_from_slice(&[
                    p[0],
                    p[1],
                    p[2],
                    shade,
                    shade,
                    shade,
                    layer.alpha.clamp(0.0, 1.0),
                    t[0],
                    t[1],
                    BlockId::Fire as u8 as f32,
                    15.0,
                    0.0,
                ]);
            }
        }
    }
}

fn emit_plant(
    out: &mut Vec<f32>,
    origin: [i32; 3],
    pos: [i32; 3],
    region: crate::world::texture_atlas::TextureRegion,
) {
    let [x, y, z] = pos;
    let planes = [
        [
            [0.0, 0.0, 0.5],
            [1.0, 0.0, 0.5],
            [1.0, 1.0, 0.5],
            [0.0, 1.0, 0.5],
        ],
        [
            [0.5, 0.0, 0.0],
            [0.5, 0.0, 1.0],
            [0.5, 1.0, 1.0],
            [0.5, 1.0, 0.0],
        ],
    ];
    let uv = [
        [region.u0, region.v1],
        [region.u1, region.v1],
        [region.u1, region.v0],
        [region.u0, region.v0],
    ];
    for plane in planes {
        for corner in [0, 1, 2, 0, 2, 3] {
            let p = plane[corner];
            let t = uv[corner];
            out.extend_from_slice(&[
                origin[0] as f32 + x as f32 + p[0],
                origin[1] as f32 + y as f32 + p[1],
                origin[2] as f32 + z as f32 + p[2],
                0.25,
                0.55,
                0.15,
                1.0,
                t[0],
                t[1],
                0.0,
                15.0,
                0.0,
            ]);
        }
        for corner in [0, 3, 2, 0, 2, 1] {
            let p = plane[corner];
            let t = uv[corner];
            out.extend_from_slice(&[
                origin[0] as f32 + x as f32 + p[0],
                origin[1] as f32 + y as f32 + p[1],
                origin[2] as f32 + z as f32 + p[2],
                0.20,
                0.44,
                0.12,
                1.0,
                t[0],
                t[1],
                0.0,
                15.0,
                0.0,
            ]);
        }
    }
}

fn emit_face_height(
    output: &mut Vec<f32>,
    origin: [i32; 3],
    block_pos: [i32; 3],
    block: BlockId,
    face: BlockFace,
    region: crate::world::texture_atlas::TextureRegion,
    height: f32,
    ambient_occlusion: [f32; 4],
) {
    let corners = face.corners();
    let tint = match block {
        BlockId::Grass => [0.82, 0.98, 0.74, 1.0],
        BlockId::Leaves => [0.25, 0.55, 0.15, 1.0],
        BlockId::Ice => [0.68, 0.82, 1.0, 0.65],
        _ => [1.0, 1.0, 1.0, 1.0],
    };
    // Java elige la diagonal según la iluminación de las cuatro esquinas.
    // La luz celeste del mundo plano es uniforme, así que aquí decide el AO.
    let order = if ambient_occlusion[0] + ambient_occlusion[2]
        < ambient_occlusion[1] + ambient_occlusion[3]
    {
        [0, 1, 3, 1, 2, 3]
    } else {
        [0, 1, 2, 0, 2, 3]
    };
    for corner_index in order {
        let local = corners[corner_index];
        let world_x = origin[0] as f32 + block_pos[0] as f32 + local[0];
        let world_y = origin[1] as f32 + block_pos[1] as f32 + local[1] * height;
        let world_z = origin[2] as f32 + block_pos[2] as f32 + local[2];
        let (u_factor, v_factor) = match face {
            BlockFace::Top | BlockFace::Bottom => (local[0], local[2]),
            BlockFace::PositiveX | BlockFace::NegativeX => (local[2], 1.0 - local[1]),
            BlockFace::PositiveZ | BlockFace::NegativeZ => (local[0], 1.0 - local[1]),
        };
        let u = region.u0 + u_factor * (region.u1 - region.u0);
        let v = region.v0 + v_factor * (region.v1 - region.v0);
        let shade = face.shade() * ambient_occlusion[corner_index];
        output.extend_from_slice(&[
            world_x,
            world_y,
            world_z,
            tint[0] * shade,
            tint[1] * shade,
            tint[2] * shade,
            tint[3],
            u,
            v,
            block as u8 as f32,
            15.0,
            0.0,
        ]);
    }
}

fn is_ao_occluder(block: BlockId) -> bool {
    block.is_solid()
        && !block.is_fluid()
        && !matches!(
            block,
            BlockId::Ice
                | BlockId::Leaves
                | BlockId::SnowLayer
                | BlockId::AliagaBase
                | BlockId::AliagaTop
                | BlockId::Grass2
                | BlockId::RoseFlower
                | BlockId::Fire
        )
}
