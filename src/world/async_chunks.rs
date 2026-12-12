//! Generación asíncrona de chunks de terreno Landmass.
//!
//! Los workers (hilos secundarios) calculan vértices, índices, normales y
//! colores en CPU sin tocar OpenGL. El hilo principal sube las mallas a
//! OpenGL progresivamente, respetando un presupuesto de trabajo por frame.
//!
//! Flujo:
//! 1. El hilo principal calcula la prioridad de cada chunk y encola un trabajo
//!    cuyo cierre captura todos los datos de terreno necesarios (sin bloqueos).
//! 2. Un worker ejecuta el cierre, genera la malla (sin GL) y la devuelve.
//! 3. El hilo principal recibe la malla, la sube a OpenGL (VAO/VBO/EBO) y la
//!    integra progresivamente respetando `upload_budget_per_frame`.
//!
//! Todos los recursos OpenGL se crean y destruyen exclusivamente en el hilo
//! principal, respetando la restricción del contexto GLFW.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;

use glam::Vec3;

/// Estado de vida de un chunk. Evita generaciones duplicadas, referencias
/// inválidas y condiciones de carrera entre workers y el hilo principal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChunkState {
    /// El chunk no existe en memoria.
    Unloaded,
    /// Pendiente de ser asignado a un worker.
    Queued,
    /// Un worker lo está generando en segundo plano.
    Generating,
    /// Geometría generada, esperando a subirse a OpenGL.
    Ready,
    /// Integrándose en el motor gráfico en este frame.
    Uploading,
    /// Completamente disponible para renderizar y colisión.
    Loaded,
    /// En proceso de descarga (sus recursos se liberarán pronto).
    Unloading,
}

/// Clave de chunk en coordenadas de chunk `(x, z)`.
pub type ChunkKey = (i32, i32);

/// Datos de malla generados por un worker. No contiene recursos OpenGL, por lo
/// que puede transferirse entre hilos con seguridad.
#[derive(Clone, Debug)]
pub struct GeneratedMesh {
    pub key: ChunkKey,
    /// Identificador de la generación que produjo esta malla. El hilo principal
    /// lo usa para descartar resultados antiguos que lleguen después de un
    /// remesh o de una descarga.
    pub generation_id: u64,
    pub cells: i32,
    pub has_variation: bool,
    /// Resolución de los vecinos (izquierda, derecha, atrás, delante) usada al
    /// construir la malla. Permite detectar cambios de LOD vecinos y remallar
    /// para evitar costuras abiertas. `0` significa vecino ausente.
    pub neighbor_cells: [i32; 4],
    pub vertices: Vec<f32>,
    pub indices: Vec<u32>,
}

/// Trabajo de generación autónomo: el cierre captura los datos de terreno que
/// necesita y se ejecuta en un hilo secundario sin tocar OpenGL.
struct GenerationJob {
    key: ChunkKey,
    cells: i32,
    #[allow(dead_code)]
    generation_id: u64,
    build: Box<dyn FnOnce() -> Option<GeneratedMesh> + Send>,
}

/// Resultado devuelto por un worker al hilo principal.
enum WorkerResult {
    Mesh(GeneratedMesh),
}

/// Entrada de seguimiento de un chunk en el gestor asíncrono.
struct ChunkEntry {
    state: ChunkState,
    generation_id: u64,
    cells: i32,
    has_variation: bool,
}

/// Prioridad de un chunk: mayor puntuación = más urgente.
#[derive(Clone, Copy, Debug)]
struct ChunkPriority {
    score: f32,
    key: ChunkKey,
}

impl Ord for ChunkPriority {
    fn cmp(&self, other: &Self) -> Ordering {
        self.score
            .partial_cmp(&other.score)
            .unwrap_or(Ordering::Equal)
            .then_with(|| self.key.cmp(&other.key))
    }
}

impl PartialOrd for ChunkPriority {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Eq for ChunkPriority {}

impl PartialEq for ChunkPriority {
    fn eq(&self, other: &Self) -> bool {
        self.score == other.score && self.key == other.key
    }
}

/// Configuración del gestor de chunks asíncrono.
#[derive(Clone, Debug)]
pub struct AsyncConfig {
    /// Número de workers (hilos secundarios de generación).
    pub worker_count: usize,
    /// Chunks de anticipación mínima por delante del jugador.
    pub preload_chunks: usize,
    /// Máximo de mallas subidas a OpenGL por frame (presupuesto).
    pub upload_budget_per_frame: usize,
    /// Radio de chunks cargados alrededor del jugador.
    pub render_radius: i32,
    /// Histeresis adicional para descarga (evita recargar en los bordes).
    pub unload_hysteresis: i32,
    /// Lado de un chunk en unidades del mundo (usado para prioridad).
    pub chunk_size: f32,
}

impl Default for AsyncConfig {
    fn default() -> Self {
        let worker_count = std::thread::available_parallelism()
            .map(|n| n.get().clamp(1, 6))
            .unwrap_or(2);
        Self {
            worker_count,
            preload_chunks: 2,
            upload_budget_per_frame: 2,
            render_radius: 3,
            unload_hysteresis: 3,
            chunk_size: 32.0,
        }
    }
}

/// Estadísticas de rendimiento expuestas para perfilado y medición.
#[derive(Clone, Debug, Default)]
pub struct ChunkStats {
    pub chunks_loaded: usize,
    pub chunks_generating: usize,
    pub chunks_queued: usize,
    pub pending_uploads: usize,
    pub workers_active: usize,
    pub generation_time_ms: f64,
    pub upload_time_ms: f64,
    pub total_mesh_time_ms: f64,
    pub memory_chunks_mb: f64,
}

/// Cálculo de prioridad basado en distancia, dirección y velocidad del jugador.
fn chunk_priority_score(
    key: ChunkKey,
    player: Vec3,
    velocity: Vec3,
    config: &AsyncConfig,
) -> f32 {
    let half = config.chunk_size * 0.5;
    let center_x = key.0 as f32 * config.chunk_size + half;
    let center_z = key.1 as f32 * config.chunk_size + half;
    let player_xz = Vec3::new(player.x, 0.0, player.z);
    let chunk_xz = Vec3::new(center_x, 0.0, center_z);
    let dist = chunk_xz.distance(player_xz);

    // Fuera del radio de carga: prioridad nula (no generar).
    let radius = (config.render_radius as f32 + config.preload_chunks as f32) * config.chunk_size;
    if dist > radius * 2.0 {
        return -1.0;
    }

    // Base: más cercano = más urgente.
    let mut score = (radius * 2.0 - dist) * 2.0;

    // Impulso direccional: chunks hacia donde se mueve el jugador ganan
    // prioridad proporcional a la velocidad y al alineamiento.
    let speed = velocity.length();
    if speed > 0.02 {
        let dir = velocity.normalize();
        let to_chunk = chunk_xz - player_xz;
        let to_chunk_dist = to_chunk.length();
        if to_chunk_dist > 0.0 {
            let to_chunk_dir = to_chunk / to_chunk_dist;
            let align = dir.dot(to_chunk_dir).clamp(0.0, 1.0);
            // Punto de anticipación: velocidad * tiempo de mira.
            let lookahead = speed * 0.6;
            let ahead_bonus = align * lookahead * 3.0;
            score += ahead_bonus;
        }
    }

    score
}

/// Gestor de generación y descarga de chunks asíncrona.
///
/// Posee los workers, la cola de prioridad y el mapa de estados. El hilo
/// principal es el único que toca OpenGL y que consume los resultados.
pub struct AsyncChunkManager {
    config: AsyncConfig,
    job_tx: mpsc::Sender<GenerationJob>,
    result_rx: mpsc::Receiver<WorkerResult>,
    queue: BinaryHeap<ChunkPriority>,
    states: HashMap<ChunkKey, ChunkEntry>,
    cancelled: HashSet<u64>,
    next_generation_id: u64,
    player_position: Vec3,
    player_velocity: Vec3,
    stats: ChunkStats,
    /// Mapa compartido con los workers: qué generación es la vigente para cada
    /// chunk. Permite que los hilos descarten trabajos obsoletos sin bloquearse.
    desired: Arc<Mutex<HashMap<ChunkKey, u64>>>,
}

impl AsyncChunkManager {
    /// Crea el gestor y lanza los workers. Cada worker permanece bloqueado en
    /// el canal de trabajos hasta que el gestor se destruye.
    pub fn new(config: AsyncConfig) -> Self {
        let (job_tx, job_rx): (mpsc::Sender<GenerationJob>, mpsc::Receiver<GenerationJob>) =
            mpsc::channel();
        let (result_tx, result_rx): (mpsc::Sender<WorkerResult>, mpsc::Receiver<WorkerResult>) =
            mpsc::channel();
        let job_rx = Arc::new(Mutex::new(job_rx));
        // Mapa compartido `clave -> generación deseada`. Los workers lo consultan
        // antes de generar para descartar trabajos que quedaron obsoletos por un
        // remesh, una descarga o un cambio de LOD. Sin esto, la cola de trabajos
        // antigua puede retrasar indefinidamente los chunks visibles.
        let desired: Arc<Mutex<HashMap<ChunkKey, u64>>> = Arc::new(Mutex::new(HashMap::new()));

        for _ in 0..config.worker_count {
            let job_rx = Arc::clone(&job_rx);
            let result_tx = result_tx.clone();
            let desired = Arc::clone(&desired);
            thread::spawn(move || {
                while let Ok(job) = job_rx.lock().unwrap().recv() {
                    // Saltar trabajos que ya no son la generación vigente.
                    let is_current = desired
                        .lock()
                        .unwrap()
                        .get(&job.key)
                        .copied()
                        == Some(job.generation_id);
                    if !is_current {
                        continue;
                    }
                    let mut mesh = (job.build)().unwrap_or_else(|| GeneratedMesh {
                        key: job.key,
                        generation_id: job.generation_id,
                        cells: job.cells,
                        has_variation: false,
                        neighbor_cells: [0; 4],
                        vertices: Vec::new(),
                        indices: Vec::new(),
                    });
                    // El identificador debe viajar con la malla para que el hilo
                    // principal pueda distinguir resultados vigentes de los que
                    // quedaron obsoletos por un remesh o una descarga.
                    mesh.generation_id = job.generation_id;
                    let _ = result_tx.send(WorkerResult::Mesh(mesh));
                }
            });
        }

        Self {
            config,
            job_tx,
            result_rx,
            queue: BinaryHeap::new(),
            states: HashMap::new(),
            cancelled: HashSet::new(),
            next_generation_id: 0,
            player_position: Vec3::ZERO,
            player_velocity: Vec3::ZERO,
            stats: ChunkStats::default(),
            desired,
        }
    }

    /// Actualiza la posición y velocidad del jugador para calcular prioridades.
    pub fn set_player_motion(&mut self, position: Vec3, velocity: Vec3) {
        self.player_position = position;
        self.player_velocity = velocity;
    }

    /// Devuelve una copia de las estadísticas actuales para perfilado.
    pub fn stats(&self) -> ChunkStats {
        self.stats.clone()
    }

    /// Marca un chunk como necesario. Lo encola con la prioridad calculada si
    /// todavía no está cargado, listo, en generación ni en cola.
    pub fn request_chunk(
        &mut self,
        key: ChunkKey,
        cells: i32,
        has_variation: bool,
        build: Box<dyn FnOnce() -> Option<GeneratedMesh> + Send>,
    ) {
        if let Some(entry) = self.states.get(&key) {
            if matches!(
                entry.state,
                ChunkState::Loaded
                    | ChunkState::Ready
                    | ChunkState::Generating
                    | ChunkState::Queued
                    | ChunkState::Uploading
                    | ChunkState::Unloading
            ) {
                return;
            }
        }

        let score = chunk_priority_score(key, self.player_position, self.player_velocity, &self.config);
        if score < 0.0 {
            return;
        }

        let generation_id = self.next_generation_id;
        self.next_generation_id = self.next_generation_id.saturating_add(1);
        self.states.insert(
            key,
            ChunkEntry {
                state: ChunkState::Queued,
                generation_id,
                cells,
                has_variation,
            },
        );
        // Publicar la generación vigente antes de enviar el trabajo para que el
        // worker no lo descarte como obsoleto por una carrera con el envío.
        self.desired.lock().unwrap().insert(key, generation_id);
        // El trabajo se envía directamente al canal de workers. La cola de
        // prioridad se mantiene para futuros modos de planificación, pero no
        // debe acumular entradas por cada frame: eso crecería sin límite.
        let job = GenerationJob {
            key,
            cells,
            generation_id,
            build,
        };
        let _ = self.job_tx.send(job);
        if let Some(entry) = self.states.get_mut(&key) {
            entry.state = ChunkState::Generating;
        }
        self.stats.chunks_queued = self
            .states
            .values()
            .filter(|e| e.state == ChunkState::Queued)
            .count();
        self.stats.chunks_generating = self
            .states
            .values()
            .filter(|e| e.state == ChunkState::Generating)
            .count();
    }

    /// Descarga un chunk que quedó lejos. Marca su estado como `Unloading` para
    /// que el hilo principal libere sus recursos y lo elimine del mapa.
    pub fn unload_chunk(&mut self, key: ChunkKey) {
        if let Some(entry) = self.states.get_mut(&key) {
            // Solo los trabajos aún no consumidos necesitan cancelación. Las
            // mallas ya generadas se descartan al no estar en estado `Ready`.
            if matches!(entry.state, ChunkState::Queued | ChunkState::Generating) {
                self.cancelled.insert(entry.generation_id);
            }
            entry.state = ChunkState::Unloading;
        }
        // Evita que un worker empiece a generar este chunk si aún estaba en cola.
        self.desired.lock().unwrap().remove(&key);
    }

    /// Elimina el seguimiento de un chunk que terminó de descargarse. Debe
    /// llamarse después de liberar su malla en el hilo principal.
    pub fn finish_unload(&mut self, key: ChunkKey) {
        if matches!(
            self.states.get(&key),
            Some(entry) if entry.state == ChunkState::Unloading
        ) {
            self.states.remove(&key);
        }
    }

    /// Devuelve `true` si el gestor ya tiene un trabajo o una malla para el
    /// chunk. Evita recalcular y clonar el terreno en cada frame.
    pub fn is_tracked(&self, key: ChunkKey) -> bool {
        matches!(
            self.states.get(&key),
            Some(entry)
                if !matches!(entry.state, ChunkState::Unloaded | ChunkState::Unloading)
        )
    }

    /// Devuelve `true` si la malla de `generation_id` sigue siendo la vigente y
    /// está lista para subirse a OpenGL.
    pub fn is_current_ready(&self, key: ChunkKey, generation_id: u64) -> bool {
        matches!(
            self.states.get(&key),
            Some(entry)
                if entry.generation_id == generation_id
                    && entry.state == ChunkState::Ready
        )
    }

    /// Ajusta el radio usado para decidir qué chunks descargar.
    pub fn set_render_radius(&mut self, radius: i32) {
        self.config.render_radius = radius.max(0);
    }

    /// Devuelve `true` si el chunk está listo para renderizar (cargado).
    pub fn is_loaded(&self, key: ChunkKey) -> bool {
        matches!(
            self.states.get(&key),
            Some(e) if e.state == ChunkState::Loaded
        )
    }

    /// Devuelve las celdas y variación cacheadas de un chunk.
    pub fn chunk_cells(&self, key: ChunkKey) -> Option<(i32, bool)> {
        self.states.get(&key).map(|e| (e.cells, e.has_variation))
    }

    /// Consume las mallas generadas por los workers y las marca como listas
    /// para subir (`Ready`). Se llama desde el hilo principal cada frame.
    pub fn poll_completed(&mut self) -> Vec<GeneratedMesh> {
        let mut completed = Vec::new();
        for result in self.result_rx.try_iter() {
            let WorkerResult::Mesh(mesh) = result;
            let key = mesh.key;

            let Some((current_id, is_generating)) = self
                .states
                .get(&key)
                .map(|entry| (entry.generation_id, entry.state == ChunkState::Generating))
            else {
                // El chunk se descargó o se olvidó: la malla ya no interesa.
                self.cancelled.remove(&mesh.generation_id);
                continue;
            };

            // Un remesh pudo sustituir el trabajo mientras el worker terminaba.
            if current_id != mesh.generation_id {
                self.cancelled.remove(&mesh.generation_id);
                continue;
            }

            if self.cancelled.remove(&mesh.generation_id) || !is_generating {
                continue;
            }

            if let Some(entry) = self.states.get_mut(&key) {
                entry.state = ChunkState::Ready;
                entry.cells = mesh.cells;
                entry.has_variation = mesh.has_variation;
            }
            completed.push(mesh);
        }
        self.stats.chunks_generating = self
            .states
            .values()
            .filter(|e| e.state == ChunkState::Generating)
            .count();
        self.stats.pending_uploads = completed.len();
        completed
    }

    /// Recalcula las prioridades de todos los chunks en cola según la nueva
    /// posición y velocidad del jugador. Permite cambiar de dirección sin
    /// regenerar chunks obsoletos.
    pub fn reprioritize(&mut self) {
        let mut rebuilt = BinaryHeap::new();
        // Nota: los trabajos ya enviados a workers no se cancela aquí si su
        // chunk sigue siendo necesario; solo se reordena lo que aún está en cola.
        for priority in self.queue.drain() {
            let key = priority.key;
            if let Some(entry) = self.states.get(&key) {
                if entry.state == ChunkState::Queued {
                    let score = chunk_priority_score(
                        key,
                        self.player_position,
                        self.player_velocity,
                        &self.config,
                    );
                    if score >= 0.0 {
                        rebuilt.push(ChunkPriority { score, key });
                    } else {
                        self.cancelled.insert(entry.generation_id);
                    }
                }
            }
        }
        self.queue = rebuilt;
        self.stats.chunks_queued = self
            .states
            .values()
            .filter(|e| e.state == ChunkState::Queued)
            .count();
    }

    /// Devuelve las claves de chunks que deben descargarse por estar fuera del
    /// radio de descarga con histeresis.
    pub fn chunks_to_unload(&self, center: ChunkKey) -> Vec<ChunkKey> {
        let unload_radius = self.config.render_radius + self.config.unload_hysteresis;
        self.states
            .iter()
            .filter_map(|(key, entry)| {
                if entry.state == ChunkState::Unloading {
                    return None;
                }
                let dx = (key.0 - center.0).abs();
                let dz = (key.1 - center.1).abs();
                if dx > unload_radius || dz > unload_radius {
                    Some(*key)
                } else {
                    None
                }
            })
            .collect()
    }

    /// Número de chunks en estado cargado.
    pub fn loaded_count(&self) -> usize {
        self.states
            .values()
            .filter(|e| e.state == ChunkState::Loaded)
            .count()
    }

    /// Presupuesto de subida de mallas a OpenGL por frame.
    pub fn upload_budget_per_frame(&self) -> usize {
        self.config.upload_budget_per_frame
    }

    /// Marca un chunk como completamente cargado tras subir su malla a OpenGL.
    /// Solo acepta la generación vigente para no dar por cargada una malla que
    /// ya fue sustituida por un remesh. Devuelve `true` si se marcó.
    pub fn mark_loaded(&mut self, key: ChunkKey, generation_id: u64) -> bool {
        let mut marked = false;
        if let Some(entry) = self.states.get_mut(&key) {
            if entry.generation_id == generation_id
                && matches!(entry.state, ChunkState::Ready | ChunkState::Uploading)
            {
                entry.state = ChunkState::Loaded;
                marked = true;
            }
        }
        if marked {
            self.stats.chunks_loaded = self
                .states
                .values()
                .filter(|e| e.state == ChunkState::Loaded)
                .count();
        }
        marked
    }

    /// Elimina el seguimiento de un chunk (por cambio de LOD o edición de
    /// terreno), permitiendo que se encole una nueva generación. El resultado
    /// de cualquier trabajo en vuelo se ignorará al llegar.
    pub fn forget_chunk(&mut self, key: ChunkKey) {
        if let Some(entry) = self.states.remove(&key) {
            self.cancelled.insert(entry.generation_id);
        }
        // Al olvidar el chunk, cualquier trabajo en cola deja de ser vigente.
        self.desired.lock().unwrap().remove(&key);
        // Las entradas en la cola con esta clave son inofensivas: al procesarse
        // ya no habrá estado que las valide, y los resultados se descartarán.
    }
}

impl Drop for AsyncChunkManager {
    fn drop(&mut self) {
        // Los workers terminan cuando el canal de jobs se cierra al caer el
        // gestor; no es necesario enviar apagado explícito.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn test_manager() -> AsyncChunkManager {
        AsyncChunkManager::new(AsyncConfig {
            worker_count: 1,
            preload_chunks: 2,
            upload_budget_per_frame: 2,
            render_radius: 3,
            unload_hysteresis: 3,
            chunk_size: 32.0,
        })
    }

    #[test]
    fn priority_prefers_chunks_in_movement_direction() {
        let mgr = test_manager();
        let player = Vec3::new(16.0, 0.0, 0.0);
        let ahead = chunk_priority_score((1, 0), player, Vec3::X, &mgr.config);
        let behind = chunk_priority_score((-1, 0), player, Vec3::X, &mgr.config);
        assert!(ahead > behind, "el chunk delante debe tener más prioridad");
    }

    #[test]
    fn stopped_player_reduces_directional_bonus() {
        let mgr = test_manager();
        let ahead_stopped =
            chunk_priority_score((1, 0), Vec3::ZERO, Vec3::ZERO, &mgr.config);
        let ahead_moving =
            chunk_priority_score((1, 0), Vec3::ZERO, Vec3::X, &mgr.config);
        assert!(
            ahead_moving > ahead_stopped,
            "la velocidad aumenta la anticipación"
        );
    }

    #[test]
    fn out_of_radius_has_no_priority() {
        let mgr = test_manager();
        let far = chunk_priority_score((100, 0), Vec3::ZERO, Vec3::ZERO, &mgr.config);
        assert!(far < 0.0, "fuera de radio no debe generar");
    }

    /// Inserta un estado de prueba sin pasar por un worker real.
    fn insert_state(
        mgr: &mut AsyncChunkManager,
        key: ChunkKey,
        state: ChunkState,
        generation_id: u64,
    ) {
        mgr.states.insert(
            key,
            ChunkEntry {
                state,
                generation_id,
                cells: 16,
                has_variation: false,
            },
        );
    }

    #[test]
    fn mark_loaded_ignores_stale_generation() {
        let mut mgr = test_manager();
        let key = (0, 0);
        insert_state(&mut mgr, key, ChunkState::Ready, 7);

        // Una malla de una generación anterior no debe marcar el chunk.
        assert!(!mgr.mark_loaded(key, 6));
        assert_eq!(mgr.states.get(&key).unwrap().state, ChunkState::Ready);

        // La generación vigente sí lo marca como cargado.
        assert!(mgr.mark_loaded(key, 7));
        assert_eq!(mgr.states.get(&key).unwrap().state, ChunkState::Loaded);
    }

    #[test]
    fn is_current_ready_requires_matching_generation_and_ready_state() {
        let mut mgr = test_manager();
        let key = (1, 2);
        insert_state(&mut mgr, key, ChunkState::Ready, 3);
        assert!(mgr.is_current_ready(key, 3));
        assert!(!mgr.is_current_ready(key, 2));

        insert_state(&mut mgr, key, ChunkState::Generating, 3);
        assert!(!mgr.is_current_ready(key, 3));
    }

    #[test]
    fn unload_clears_desired_generation_and_finishes() {
        let mut mgr = test_manager();
        let key = (4, -1);
        insert_state(&mut mgr, key, ChunkState::Generating, 5);
        mgr.desired.lock().unwrap().insert(key, 5);

        mgr.unload_chunk(key);
        assert_eq!(mgr.states.get(&key).unwrap().state, ChunkState::Unloading);
        // Un worker que aún no empezó debe descartar el trabajo.
        assert!(!mgr.desired.lock().unwrap().contains_key(&key));

        mgr.finish_unload(key);
        assert!(!mgr.states.contains_key(&key));
    }

    #[test]
    fn forget_chunk_allows_newer_generation() {
        let mut mgr = test_manager();
        let key = (2, 2);
        insert_state(&mut mgr, key, ChunkState::Loaded, 9);
        mgr.desired.lock().unwrap().insert(key, 9);

        mgr.forget_chunk(key);
        assert!(!mgr.states.contains_key(&key));
        assert!(!mgr.desired.lock().unwrap().contains_key(&key));
        assert!(mgr.cancelled.contains(&9));
    }

    #[test]
    fn is_tracked_excludes_unloaded_and_unloading() {
        let mut mgr = test_manager();
        let key = (0, 1);
        assert!(!mgr.is_tracked(key));
        insert_state(&mut mgr, key, ChunkState::Unloading, 1);
        assert!(!mgr.is_tracked(key));
        insert_state(&mut mgr, key, ChunkState::Loaded, 2);
        assert!(mgr.is_tracked(key));
    }
}
