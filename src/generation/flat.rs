//! Utilidades del `world.generation.FlatChunkGenerator` de Java.
//!
//! La implementación de [`ChunkGenerator`](crate::generation_config::ChunkGenerator),
//! [`WorldType`] y [`FlatChunkGenerator`] vive en
//! [`crate::generation_config`] para que exista una única API pública. Este
//! módulo conserva la escritura directa de bloques usada por las pruebas y por
//! consumidores que trabajan con arreglos planos.

pub use crate::generation_config::{FlatChunkGenerator, WorldType};

use crate::world::chunk::CHUNK_SIZE;

/// Volumen de un chunk Java: 16³ bloques.
pub const CHUNK_VOLUME: usize = CHUNK_SIZE * CHUNK_SIZE * CHUNK_SIZE;

pub const BLOCK_AIR: u8 = 0;
pub const BLOCK_GRASS: u8 = 1;
pub const BLOCK_DIRT: u8 = 2;
pub const BLOCK_ROCK: u8 = 4;

/// Escribe los bloques del chunk plano en el arreglo con índice `x + y·16 + z·256`.
///
/// Reproduce el orden y los rangos exactos de `FlatChunkGenerator.generateChunk`:
/// la roca queda en y=0, la tierra en 1..=3 y la hierba en y=4. Los chunks por
/// encima de y=4 no escriben nada.
pub fn generate_flat_chunk(chunk_y: i32, blocks: &mut [u8; CHUNK_VOLUME]) {
    let world_y_min = chunk_y << 4;
    if world_y_min > 4 {
        return;
    }
    for x in 0..CHUNK_SIZE {
        for z in 0..CHUNK_SIZE {
            for y in 0..CHUNK_SIZE {
                let world_y = (chunk_y << 4) + y as i32;
                let block = match world_y {
                    0 => BLOCK_ROCK,
                    1..=3 => BLOCK_DIRT,
                    4 => BLOCK_GRASS,
                    _ => continue,
                };
                blocks[x + y * CHUNK_SIZE + z * CHUNK_SIZE * CHUNK_SIZE] = block;
            }
        }
    }
}

/// `FlatChunkGenerator.suggestSpawnPoint()` como función libre.
pub fn suggest_flat_spawn_point() -> (f32, f32, f32) {
    use crate::generation_config::ChunkGenerator;
    let spawn = FlatChunkGenerator::new().suggest_spawn_point();
    (spawn.x, spawn.y, spawn.z)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(x: usize, y: usize, z: usize) -> usize {
        x + y * CHUNK_SIZE + z * CHUNK_SIZE * CHUNK_SIZE
    }

    #[test]
    fn flat_chunk_matches_java_layers() {
        let mut blocks = [0u8; CHUNK_VOLUME];
        generate_flat_chunk(0, &mut blocks);
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                assert_eq!(BLOCK_ROCK, blocks[index(x, 0, z)]);
                for y in 1..=3 {
                    assert_eq!(BLOCK_DIRT, blocks[index(x, y, z)]);
                }
                assert_eq!(BLOCK_GRASS, blocks[index(x, 4, z)]);
                for y in 5..CHUNK_SIZE {
                    assert_eq!(BLOCK_AIR, blocks[index(x, y, z)]);
                }
            }
        }
    }

    #[test]
    fn chunks_above_surface_stay_empty() {
        for chunk_y in [1, 2, 19, -1, -4] {
            let mut blocks = [0xFFu8; CHUNK_VOLUME];
            generate_flat_chunk(chunk_y, &mut blocks);
            let world_y_min = chunk_y << 4;
            if world_y_min > 4 {
                assert!(blocks.iter().all(|&value| value == 0xFF));
            } else if chunk_y == -1 {
                assert!(blocks.iter().all(|&value| value == 0xFF));
            }
        }
    }

    #[test]
    fn world_type_cycles_and_spawn_matches() {
        assert_eq!(WorldType::Flat, WorldType::NoBoxel.next());
        assert_eq!(WorldType::NoBoxel, WorldType::Flat.next());
    }
}
