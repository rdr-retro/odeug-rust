//! Streaming de chunks alrededor del jugador.
//!
//! Reproduce el orden de solicitud de `WorldManager.requestChunksAroundPlayer`:
//! anillos concéntricos por radio Chebyshev, y en cada columna primero el chunk
//! del jugador, después los de arriba y por último los de abajo según
//! `verticalChunkRangeBelowPlayer` / `verticalChunkRangeAbovePlayer`.
//!
//! Java reparte generación, luz y malla en hilos y presupuestos por frame. El
//! cliente Rust mantiene una sola hebra OpenGL, así que genera un número fijo
//! de chunks por frame; la columna inicial se completa de forma síncrona para
//! que el jugador no caiga en el vacío durante los primeros frames.

use std::collections::VecDeque;

use crate::generation_config::ChunkGenerator;
use crate::world::chunk::{CHUNK_SIZE, VoxelChunk};
use crate::world::voxel_world::VoxelWorld;

/// Cambios producidos por una actualización del streamer.
#[derive(Default)]
pub struct StreamChanges {
    /// Chunks nuevos que necesitan malla.
    pub added: Vec<(i32, i32, i32)>,
    /// Chunks descargados cuya malla debe liberarse.
    pub removed: Vec<(i32, i32, i32)>,
}

impl StreamChanges {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty()
    }
}

/// Genera y descarga chunks alrededor del jugador con un generador fijo.
pub struct ChunkStreamer {
    generator: Box<dyn ChunkGenerator>,
    center: Option<(i32, i32, i32)>,
    render_distance: i32,
    pending: VecDeque<(i32, i32, i32)>,
}

impl ChunkStreamer {
    pub fn new(generator: Box<dyn ChunkGenerator>) -> Self {
        Self {
            generator,
            center: None,
            render_distance: i32::MIN,
            pending: VecDeque::new(),
        }
    }

    pub fn generator(&self) -> &dyn ChunkGenerator {
        self.generator.as_ref()
    }

    pub fn generator_id(&self) -> &'static str {
        self.generator.id()
    }

    /// Coordenada de chunk que contiene una posición global.
    pub fn chunk_of(position: glam::DVec3) -> (i32, i32, i32) {
        (
            (position.x.floor() as i32).div_euclid(CHUNK_SIZE as i32),
            (position.y.floor() as i32).div_euclid(CHUNK_SIZE as i32),
            (position.z.floor() as i32).div_euclid(CHUNK_SIZE as i32),
        )
    }

    /// Fuerza la reconstrucción de la cola de solicitudes.
    pub fn invalidate(&mut self) {
        self.center = None;
        self.pending.clear();
    }

    /// Genera de forma síncrona toda la columna vertical del centro.
    ///
    /// Se usa al entrar al mundo para que la física encuentre suelo bajo los
    /// pies antes de habilitar el tick del jugador.
    pub fn ensure_column(
        &mut self,
        world: &mut VoxelWorld,
        center: (i32, i32, i32),
    ) -> Vec<(i32, i32, i32)> {
        let mut added = Vec::new();
        let below = self.generator.vertical_chunk_range_below_player();
        let above = self.generator.vertical_chunk_range_above_player();
        let vertical = below.max(above);
        for offset in 0..=vertical {
            if offset <= above {
                let key = (center.0, center.1 + offset, center.2);
                if world.contains_chunk(key) {
                    continue;
                }
                let mut chunk = VoxelChunk::new([
                    key.0 * CHUNK_SIZE as i32,
                    key.1 * CHUNK_SIZE as i32,
                    key.2 * CHUNK_SIZE as i32,
                ]);
                self.generator.generate_chunk(&mut chunk);
                world.insert_chunk(chunk);
                added.push(key);
            }
            if offset > 0 && offset <= below {
                let key = (center.0, center.1 - offset, center.2);
                if world.contains_chunk(key) {
                    continue;
                }
                let mut chunk = VoxelChunk::new([
                    key.0 * CHUNK_SIZE as i32,
                    key.1 * CHUNK_SIZE as i32,
                    key.2 * CHUNK_SIZE as i32,
                ]);
                self.generator.generate_chunk(&mut chunk);
                world.insert_chunk(chunk);
                added.push(key);
            }
        }
        added
    }

    /// Avanza la generación y descarga hasta `max_new` chunks nuevos.
    pub fn update(
        &mut self,
        world: &mut VoxelWorld,
        center: (i32, i32, i32),
        render_distance: i32,
        max_new: usize,
    ) -> StreamChanges {
        let render_distance = render_distance.max(0);
        let mut changes = StreamChanges::default();
        if self.center != Some(center) || self.render_distance != render_distance {
            self.center = Some(center);
            self.render_distance = render_distance;
            self.rebuild_pending(center, render_distance);
            changes.removed = self.unload_far_chunks(world, center, render_distance);
        }

        let mut generated = 0;
        while generated < max_new {
            let Some(key) = self.pending.pop_front() else {
                break;
            };
            if world.contains_chunk(key) {
                continue;
            }
            let mut chunk = VoxelChunk::new([
                key.0 * CHUNK_SIZE as i32,
                key.1 * CHUNK_SIZE as i32,
                key.2 * CHUNK_SIZE as i32,
            ]);
            self.generator.generate_chunk(&mut chunk);
            world.insert_chunk(chunk);
            changes.added.push(key);
            generated += 1;
        }
        changes
    }

    /// Número de chunks pendientes de generar.
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    fn rebuild_pending(&mut self, center: (i32, i32, i32), render_distance: i32) {
        self.pending.clear();
        let below = self.generator.vertical_chunk_range_below_player();
        let above = self.generator.vertical_chunk_range_above_player();
        let vertical = below.max(above);
        for radius in 0..=render_distance {
            for x in -radius..=radius {
                for z in -radius..=radius {
                    if x.abs().max(z.abs()) != radius {
                        continue;
                    }
                    let cx = center.0 + x;
                    let cz = center.2 + z;
                    for offset in 0..=vertical {
                        if offset <= above {
                            self.pending.push_back((cx, center.1 + offset, cz));
                        }
                        if offset > 0 && offset <= below {
                            self.pending.push_back((cx, center.1 - offset, cz));
                        }
                    }
                }
            }
        }
    }

    /// Descarga lo que queda fuera del radio de histéresis de Java.
    fn unload_far_chunks(
        &self,
        world: &mut VoxelWorld,
        center: (i32, i32, i32),
        render_distance: i32,
    ) -> Vec<(i32, i32, i32)> {
        const UNLOAD_RADIUS_HYSTERESIS_CHUNKS: i32 = 3;
        let unload_radius = render_distance.max(render_distance + UNLOAD_RADIUS_HYSTERESIS_CHUNKS);
        let mut removed = Vec::new();
        for key in world.coordinates() {
            let distance = (key.0 - center.0)
                .abs()
                .max((key.1 - center.1).abs())
                .max((key.2 - center.2).abs());
            if distance > unload_radius && world.remove_chunk(key).is_some() {
                removed.push(key);
            }
        }
        removed
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::generation_config::{ChunkGenerator, SpawnPoint};

    struct RecordingGenerator {
        generated: RefCell<Vec<(i32, i32, i32)>>,
    }

    impl ChunkGenerator for RecordingGenerator {
        fn id(&self) -> &'static str {
            "recording"
        }

        fn display_name(&self) -> &'static str {
            "Recording"
        }

        fn generate_chunk(&self, chunk: &mut VoxelChunk) {
            let origin = chunk.origin();
            self.generated.borrow_mut().push((
                origin[0].div_euclid(CHUNK_SIZE as i32),
                origin[1].div_euclid(CHUNK_SIZE as i32),
                origin[2].div_euclid(CHUNK_SIZE as i32),
            ));
        }

        fn suggest_spawn_point(&self) -> SpawnPoint {
            SpawnPoint::new(0.0, 0.0, 0.0)
        }

        fn vertical_chunk_range_below_player(&self) -> i32 {
            1
        }

        fn vertical_chunk_range_above_player(&self) -> i32 {
            2
        }
    }

    #[test]
    fn requests_center_then_vertical_and_radial_rings() {
        let mut streamer = ChunkStreamer::new(Box::new(RecordingGenerator {
            generated: RefCell::new(Vec::new()),
        }));
        let mut world = VoxelWorld::generate_area(
            &crate::generation_config::FlatChunkGenerator::new(),
            0,
            0,
            0,
            0,
            0,
            0,
        );
        // Vacía el mundo de prueba para observar solo lo que genere el streamer.
        world.remove_chunk((0, 0, 0));
        let changes = streamer.update(&mut world, (0, 0, 0), 1, 100);
        let order: Vec<_> = changes.added;
        assert_eq!(
            &order[..4],
            &[(0, 0, 0), (0, 1, 0), (0, -1, 0), (0, 2, 0)],
            "la columna central debe intercalar arriba y abajo como Java"
        );
        assert_eq!(order.len(), 4 + 8 * 4);
    }

    #[test]
    fn unload_radius_matches_java_hysteresis() {
        let mut streamer = ChunkStreamer::new(Box::new(RecordingGenerator {
            generated: RefCell::new(Vec::new()),
        }));
        let mut world = VoxelWorld::flat(0);
        let changes = streamer.update(&mut world, (0, 0, 0), 0, 0);
        assert!(changes.removed.is_empty());
        let changes = streamer.update(&mut world, (3, 0, 0), 0, 0);
        // Radio de descarga = 0 + 3; el chunk en x=0 queda justo dentro.
        assert!(changes.removed.is_empty());
        let changes = streamer.update(&mut world, (4, 0, 0), 0, 0);
        assert_eq!(changes.removed, vec![(0, 0, 0)]);
    }
}
