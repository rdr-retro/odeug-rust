use std::{collections::HashMap, fs, path::Path};

use glam::Vec3;

use crate::world::{
    block::BlockId,
    chunk::{CHUNK_SIZE, VoxelChunk},
};

const CHUNK: i32 = CHUNK_SIZE as i32;

/// Mundo de chunks cúbicos direccionados por coordenadas `(cx, cy, cz)`.
///
/// La generación actual solo rellena la capa `cy = 0`, pero el acceso, las
/// ediciones y el guardado ya admiten chunks por encima y por debajo del origen.
pub struct VoxelWorld {
    chunks: HashMap<(i32, i32, i32), VoxelChunk>,
}

impl VoxelWorld {
    const FILE_MAGIC: [u8; 8] = *b"ODEUGRS2";
    const FILE_MAGIC_V1: [u8; 8] = *b"ODEUGRS1";

    /// Crea un mundo sin chunks cargados.
    pub fn empty() -> Self {
        Self {
            chunks: HashMap::new(),
        }
    }
    /// Genera un mundo plano reproducible de `(2 * radius + 1)²` chunks.
    ///
    /// Todos los chunks se colocan en `cy = 0`; los huecos verticales quedan
    /// sin cargar y se leen como aire.
    pub fn flat(radius: i32) -> Self {
        let mut chunks = HashMap::new();
        for cz in -radius..=radius {
            for cx in -radius..=radius {
                let mut chunk = VoxelChunk::new([cx * CHUNK, 0, cz * CHUNK]);
                for z in 0..CHUNK_SIZE {
                    for x in 0..CHUNK_SIZE {
                        chunk.set_block(x, 0, z, BlockId::Dirt);
                        chunk.set_block(x, 1, z, BlockId::Grass);
                    }
                }
                chunks.insert((cx, 0, cz), chunk);
            }
        }
        Self { chunks }
    }

    /// Genera un mundo vacío sin chunks de voxeles.
    ///
    /// El plano de césped (`NoBoxelPlane`) provee la superficie, la malla y la
    /// colisión; este mundo no contiene chunks ni bloques.
    pub fn no_boxel(_radius: i32) -> Self {
        Self {
            chunks: HashMap::new(),
        }
    }

    /// Genera un volumen rectangular de chunks con un [`ChunkGenerator`].
    ///
    /// Reproduce el rango de chunks que Java solicita alrededor del jugador:
    /// las columnas `cx`/`cz` y las capas `cy` se generan completas, incluidas
    /// las vacías, para que las ediciones posteriores encuentren su chunk.
    pub fn generate_area<G: crate::generation_config::ChunkGenerator + ?Sized>(
        generator: &G,
        min_cx: i32,
        max_cx: i32,
        min_cz: i32,
        max_cz: i32,
        min_cy: i32,
        max_cy: i32,
    ) -> Self {
        let mut chunks = HashMap::new();
        for cz in min_cz..=max_cz {
            for cx in min_cx..=max_cx {
                for cy in min_cy..=max_cy {
                    let mut chunk = VoxelChunk::new([cx * CHUNK, cy * CHUNK, cz * CHUNK]);
                    generator.generate_chunk(&mut chunk);
                    chunks.insert((cx, cy, cz), chunk);
                }
            }
        }
        Self { chunks }
    }

    /// Genera el mundo inicial de prueba con un chunk de piedra en la superficie.
    pub fn demo(radius: i32) -> Self {
        let mut world = Self::flat(radius);
        if let Some(chunk) = world.chunks.get_mut(&(0, 0, 0)) {
            for z in 5..8 {
                for x in 5..8 {
                    chunk.set_block(x, 2, z, BlockId::Stone);
                }
            }
        }
        world
    }

    /// Devuelve el bloque en coordenadas globales; las zonas sin cargar se consideran aire.
    pub fn block_at(&self, position: [i32; 3]) -> BlockId {
        let chunk_key = chunk_coordinates(position);
        let local = local_coordinates(position);
        self.chunks.get(&chunk_key).map_or(BlockId::Air, |chunk| {
            chunk.block(local[0], local[1], local[2])
        })
    }

    /// Cambia un bloque global si su chunk está cargado.
    pub fn edit_block(&mut self, position: [i32; 3], block: BlockId) -> bool {
        let chunk_key = chunk_coordinates(position);
        let local = local_coordinates(position);
        self.chunks
            .get_mut(&chunk_key)
            .is_some_and(|chunk| chunk.edit_block([local[0], local[1], local[2]], block))
    }

    /// Raycast voxel global: devuelve la celda seleccionada y la celda vacía anterior.
    pub fn raycast(
        &self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
    ) -> Option<([i32; 3], [i32; 3])> {
        if direction.length_squared() < 1.0e-8 || max_distance < 0.0 {
            return None;
        }
        let direction = direction.normalize();
        let origins = [origin.x, origin.y, origin.z];
        let components = [direction.x, direction.y, direction.z];
        let mut cell = [
            origin.x.floor() as i32,
            origin.y.floor() as i32,
            origin.z.floor() as i32,
        ];
        let mut previous = cell;
        let step = [
            ray_step(direction.x),
            ray_step(direction.y),
            ray_step(direction.z),
        ];
        let mut t_max = [f32::INFINITY; 3];
        let mut t_delta = [f32::INFINITY; 3];
        for axis in 0..3 {
            if components[axis] != 0.0 {
                let boundary = if step[axis] > 0 {
                    cell[axis] as f32 + 1.0
                } else {
                    cell[axis] as f32
                };
                t_max[axis] = ((boundary - origins[axis]) / components[axis]).max(0.0);
                t_delta[axis] = components[axis].recip().abs();
            }
        }
        loop {
            let block = self.block_at(cell);
            if block != BlockId::Air && !block.is_fluid() {
                return Some((cell, previous));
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

    /// Itera pares `(coordenada de chunk, chunk)` para preparar mallas/renderers.
    pub fn chunks(&self) -> impl Iterator<Item = ((i32, i32, i32), &VoxelChunk)> {
        self.chunks.iter().map(|(key, chunk)| (*key, chunk))
    }

    /// Devuelve las coordenadas cargadas para actualizar sus mallas tras una edición.
    pub fn coordinates(&self) -> Vec<(i32, i32, i32)> {
        self.chunks.keys().copied().collect()
    }

    /// Devuelve todas las referencias cargadas para ocultar caras compartidas.
    pub fn neighbor_refs(&self) -> Vec<&VoxelChunk> {
        self.chunks.values().collect()
    }

    /// Referencias de los 26 chunks que comparten cara, arista o esquina con
    /// `key`.
    ///
    /// La malla consulta bloques del chunk actual y de sus diagonales para las
    /// caras y la oclusión ambiental; limitar la búsqueda a este vecindario
    /// evita recorrer todos los chunks cargados por cada vértice.
    pub fn neighbor_refs_around(&self, key: (i32, i32, i32)) -> Vec<&VoxelChunk> {
        let mut neighbors = Vec::with_capacity(26);
        for dy in -1..=1 {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    if dx == 0 && dy == 0 && dz == 0 {
                        continue;
                    }
                    if let Some(chunk) = self.chunks.get(&(key.0 + dx, key.1 + dy, key.2 + dz)) {
                        neighbors.push(chunk);
                    }
                }
            }
        }
        neighbors
    }

    /// Indica si el chunk ya está cargado en memoria.
    pub fn contains_chunk(&self, key: (i32, i32, i32)) -> bool {
        self.chunks.contains_key(&key)
    }

    /// Devuelve un chunk cargado por sus coordenadas.
    pub fn chunk(&self, key: (i32, i32, i32)) -> Option<&VoxelChunk> {
        self.chunks.get(&key)
    }

    /// Inserta o reemplaza un chunk generado.
    pub fn insert_chunk(&mut self, chunk: VoxelChunk) -> Option<VoxelChunk> {
        let origin = chunk.origin();
        let key = (
            origin[0].div_euclid(CHUNK),
            origin[1].div_euclid(CHUNK),
            origin[2].div_euclid(CHUNK),
        );
        self.chunks.insert(key, chunk)
    }

    /// Descarga un chunk y devuelve el contenido retirado.
    pub fn remove_chunk(&mut self, key: (i32, i32, i32)) -> Option<VoxelChunk> {
        self.chunks.remove(&key)
    }

    /// Guarda todos los chunks en formato versionado y reemplaza el archivo mediante un temporal.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let parent = path
            .parent()
            .ok_or_else(|| "La ruta del mundo no tiene carpeta padre".to_owned())?;
        fs::create_dir_all(parent)
            .map_err(|error| format!("No se pudo crear {}: {error}", parent.display()))?;
        let mut coordinates = self.coordinates();
        coordinates.sort_unstable();
        let block_bytes = CHUNK_SIZE.pow(3);
        let mut bytes = Vec::with_capacity(12 + coordinates.len() * (12 + block_bytes) + 8);
        bytes.extend_from_slice(&Self::FILE_MAGIC);
        bytes.extend_from_slice(&(coordinates.len() as u32).to_le_bytes());
        for (cx, cy, cz) in coordinates {
            let chunk = self
                .chunks
                .get(&(cx, cy, cz))
                .expect("coordenada de chunk enumerada");
            bytes.extend_from_slice(&cx.to_le_bytes());
            bytes.extend_from_slice(&cy.to_le_bytes());
            bytes.extend_from_slice(&cz.to_le_bytes());
            bytes.extend_from_slice(chunk.serialized_blocks());
        }
        let checksum = checksum(&bytes);
        bytes.extend_from_slice(&checksum.to_le_bytes());
        let temporary = path.with_extension("odeug-tmp");
        let mut file = fs::File::create(&temporary)
            .map_err(|error| format!("No se pudo crear el guardado temporal: {error}"))?;
        use std::io::Write;
        file.write_all(&bytes)
            .and_then(|_| file.sync_all())
            .map_err(|error| format!("No se pudo escribir el mundo: {error}"))?;
        fs::rename(&temporary, path).map_err(|error| {
            format!(
                "No se pudo finalizar el guardado {}: {error}",
                path.display()
            )
        })
    }

    /// Carga un mundo y valida su versión, longitud y checksum antes de exponer los chunks.
    ///
    /// Acepta el formato v1 (solo `cx`/`cz`, equivalente a `cy = 0`) para no
    /// invalidar guardados anteriores y escribe siempre el formato v2.
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path)
            .map_err(|error| format!("No se pudo leer {}: {error}", path.display()))?;
        if bytes.len() < 20 {
            return Err("Archivo de mundo inválido o versión desconocida".into());
        }
        let version = if bytes[..8] == Self::FILE_MAGIC {
            2_u32
        } else if bytes[..8] == Self::FILE_MAGIC_V1 {
            1_u32
        } else {
            return Err("Archivo de mundo inválido o versión desconocida".into());
        };
        let count = u32::from_le_bytes(bytes[8..12].try_into().expect("4 bytes")) as usize;
        let coordinate_bytes = if version == 2 { 12 } else { 8 };
        let chunk_bytes = coordinate_bytes + CHUNK_SIZE.pow(3);
        let expected = 12_usize
            .checked_add(
                count
                    .checked_mul(chunk_bytes)
                    .ok_or("Cantidad de chunks inválida")?,
            )
            .and_then(|size| size.checked_add(8))
            .ok_or("Tamaño de mundo inválido")?;
        if count > 16_384 || bytes.len() != expected {
            return Err("El tamaño del archivo no coincide con su índice de chunks".into());
        }
        let stored_checksum =
            u64::from_le_bytes(bytes[bytes.len() - 8..].try_into().expect("8 bytes"));
        if checksum(&bytes[..bytes.len() - 8]) != stored_checksum {
            return Err("El checksum del mundo no coincide".into());
        }
        let mut chunks = HashMap::with_capacity(count);
        let mut cursor = 12;
        for _ in 0..count {
            let cx = i32::from_le_bytes(bytes[cursor..cursor + 4].try_into().expect("4 bytes"));
            cursor += 4;
            let cy = if version == 2 {
                let value =
                    i32::from_le_bytes(bytes[cursor..cursor + 4].try_into().expect("4 bytes"));
                cursor += 4;
                value
            } else {
                0
            };
            let cz = i32::from_le_bytes(bytes[cursor..cursor + 4].try_into().expect("4 bytes"));
            cursor += 4;
            let blocks = &bytes[cursor..cursor + CHUNK_SIZE.pow(3)];
            cursor += CHUNK_SIZE.pow(3);
            let chunk = VoxelChunk::from_serialized([cx * CHUNK, cy * CHUNK, cz * CHUNK], blocks)?;
            if chunks.insert((cx, cy, cz), chunk).is_some() {
                return Err("El archivo repite coordenadas de chunk".into());
            }
        }
        Ok(Self { chunks })
    }
}

/// Convierte una posición global en la clave del chunk que la contiene.
fn chunk_coordinates(position: [i32; 3]) -> (i32, i32, i32) {
    (
        position[0].div_euclid(CHUNK),
        position[1].div_euclid(CHUNK),
        position[2].div_euclid(CHUNK),
    )
}

/// Convierte una posición global en coordenadas locales dentro de su chunk.
fn local_coordinates(position: [i32; 3]) -> [i32; 3] {
    [
        position[0].rem_euclid(CHUNK),
        position[1].rem_euclid(CHUNK),
        position[2].rem_euclid(CHUNK),
    ]
}

fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325_u64, |hash, byte| {
        (hash ^ *byte as u64).wrapping_mul(0x100000001b3)
    })
}

fn ray_step(component: f32) -> i32 {
    if component > 0.0 {
        1
    } else if component < 0.0 {
        -1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temporary_world_path() -> std::path::PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir().join(format!("odeug-rust-{}-{nonce}.odeug", std::process::id()))
    }

    #[test]
    fn flat_world_addresses_negative_chunk_coordinates() {
        let world = VoxelWorld::flat(1);
        assert_eq!(world.block_at([-1, 0, -1]), BlockId::Dirt);
        assert_eq!(world.block_at([-1, 1, -1]), BlockId::Grass);
        assert_eq!(world.block_at([-1, 2, -1]), BlockId::Air);
    }

    #[test]
    fn no_boxel_world_is_empty() {
        let world = VoxelWorld::no_boxel(1);
        for x in -16..16 {
            for z in -16..16 {
                assert_eq!(world.block_at([x, 0, z]), BlockId::Air);
                assert_eq!(world.block_at([x, 1, z]), BlockId::Air);
                assert_eq!(world.block_at([x, 8, z]), BlockId::Air);
            }
        }
        assert_eq!(world.block_at([0, 0, 0]), BlockId::Air);
    }

    #[test]
    fn chunks_address_positive_and_negative_y() {
        let mut world = VoxelWorld::flat(0);
        world
            .chunks
            .insert((0, 1, 0), VoxelChunk::new([0, CHUNK, 0]));
        world
            .chunks
            .insert((0, -1, 0), VoxelChunk::new([0, -CHUNK, 0]));

        // cy = 1, y local = 1.
        assert!(world.edit_block([0, CHUNK + 1, 0], BlockId::Stone));
        // cy = -1, y local = 15.
        assert!(world.edit_block([0, -1, 0], BlockId::Stone));

        assert_eq!(world.block_at([0, CHUNK + 1, 0]), BlockId::Stone);
        assert_eq!(world.block_at([0, -1, 0]), BlockId::Stone);
        assert_eq!(world.block_at([0, CHUNK + 2, 0]), BlockId::Air);
        // Chunk no cargado: se lee como aire.
        assert_eq!(world.block_at([0, CHUNK * 2, 0]), BlockId::Air);
    }

    #[test]
    fn raycast_returns_hit_and_previous_cell() {
        let world = VoxelWorld::demo(1);
        let hit = world.raycast(Vec3::new(4.5, 2.5, 6.5), Vec3::X, 8.0);
        assert_eq!(hit, Some(([5, 2, 6], [4, 2, 6])));
    }

    #[test]
    fn raycast_rejects_zero_direction_and_negative_distance() {
        let world = VoxelWorld::demo(1);
        assert_eq!(world.raycast(Vec3::ZERO, Vec3::ZERO, 8.0), None);
        assert_eq!(world.raycast(Vec3::ZERO, Vec3::X, -1.0), None);
    }

    #[test]
    fn save_load_round_trip_preserves_blocks_and_edits() {
        let path = temporary_world_path();
        let mut world = VoxelWorld::demo(1);
        world
            .chunks
            .insert((0, 1, 0), VoxelChunk::new([0, CHUNK, 0]));
        assert!(world.edit_block([5, 2, 5], BlockId::Air));
        assert!(world.edit_block([-1, 3, 0], BlockId::Stone));
        assert!(world.edit_block([5, CHUNK + 2, 5], BlockId::Stone));
        world
            .save(&path)
            .expect("el mundo de prueba debe guardarse");

        let loaded = VoxelWorld::load(&path).expect("el guardado de prueba debe cargarse");
        assert_eq!(loaded.block_at([5, 2, 5]), BlockId::Air);
        assert_eq!(loaded.block_at([-1, 3, 0]), BlockId::Stone);
        assert_eq!(loaded.block_at([-1, 1, 0]), BlockId::Grass);
        assert_eq!(loaded.block_at([5, CHUNK + 2, 5]), BlockId::Stone);

        std::fs::remove_file(&path).expect("el guardado de prueba debe borrarse");
    }

    #[test]
    fn load_accepts_v1_worlds_without_y_coordinates() {
        let path = temporary_world_path();
        let mut chunk = VoxelChunk::new([0, 0, 0]);
        chunk.set_block(1, 2, 3, BlockId::Stone);
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&VoxelWorld::FILE_MAGIC_V1);
        bytes.extend_from_slice(&1_u32.to_le_bytes());
        bytes.extend_from_slice(&0_i32.to_le_bytes());
        bytes.extend_from_slice(&0_i32.to_le_bytes());
        bytes.extend_from_slice(chunk.serialized_blocks());
        let checksum = checksum(&bytes);
        bytes.extend_from_slice(&checksum.to_le_bytes());
        std::fs::write(&path, bytes).expect("el mundo v1 de prueba debe escribirse");

        let loaded = VoxelWorld::load(&path).expect("el formato v1 debe seguir cargando");
        assert_eq!(loaded.block_at([1, 2, 3]), BlockId::Stone);

        std::fs::remove_file(&path).expect("el guardado de prueba debe borrarse");
    }

    #[test]
    fn load_rejects_corrupted_world_checksum() {
        let path = temporary_world_path();
        VoxelWorld::demo(0)
            .save(&path)
            .expect("el mundo de prueba debe guardarse");
        let mut bytes = std::fs::read(&path).expect("el archivo de prueba debe leerse");
        bytes[12] ^= 0x80;
        std::fs::write(&path, bytes).expect("el archivo de prueba debe corromperse");

        assert!(VoxelWorld::load(&path).is_err());
        std::fs::remove_file(&path).expect("el guardado de prueba debe borrarse");
    }
}
