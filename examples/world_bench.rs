//! Banco de CPU para la generación y el mallado de chunks.
//!
//! Reproduce el volumen que solicita el streaming alrededor del jugador
//! (5×5 columnas y los chunks verticales de `OdeugProceduralChunkGenerator`)
//! para medir cuánto cuesta generar y mallar sin abrir la ventana OpenGL.
//!
//! Se ejecuta con `cargo run --example world_bench` (o `--release`). El tiempo
//! se imprime por chunk, así que sirve para comparar optimizaciones con el
//! mismo volumen de trabajo que provoca los picos de frame del juego.

use std::ptr;
use std::time::Instant;

use glfw::{Context, WindowHint, WindowMode};

use odeug_rust::generation::OdeugProceduralChunkGenerator;
use odeug_rust::generation_config::{ChunkGenerator, LegacyGenLayerConfig};
use odeug_rust::world::chunk::{CHUNK_SIZE, VoxelChunk};
use odeug_rust::world::texture_atlas::TextureAtlas;

/// Crea un contexto OpenGL 3.3 oculto: el atlas sube una textura y necesita
/// que `gl::GenTextures` esté resuelto, pero el banco no dibuja nada.
fn hidden_context() -> Result<
    (
        glfw::Glfw,
        glfw::PWindow,
        glfw::GlfwReceiver<(f64, glfw::WindowEvent)>,
    ),
    String,
> {
    let mut glfw = glfw::init(glfw::fail_on_errors)
        .map_err(|error| format!("No se pudo inicializar GLFW: {error}"))?;
    glfw.window_hint(WindowHint::ContextVersion(3, 3));
    glfw.window_hint(WindowHint::OpenGlProfile(glfw::OpenGlProfileHint::Core));
    glfw.window_hint(WindowHint::OpenGlForwardCompat(true));
    glfw.window_hint(WindowHint::Visible(false));
    let (mut window, events) = glfw
        .create_window(1, 1, "world_bench", WindowMode::Windowed)
        .ok_or_else(|| "No se pudo crear la ventana GLFW".to_owned())?;
    window.make_current();
    gl::load_with(|name| {
        glfw.get_proc_address_raw(name)
            .map_or(ptr::null(), |function| {
                function as *const () as *const std::ffi::c_void
            })
    });
    Ok((glfw, window, events))
}

fn main() -> Result<(), String> {
    let (_glfw, _window, _events) = hidden_context()?;
    let seed = 0x5EED_1234;
    let generator = OdeugProceduralChunkGenerator::new(seed, LegacyGenLayerConfig::default());
    let below = generator.vertical_chunk_range_below_player();
    let above = generator.vertical_chunk_range_above_player();
    let radius = 2;

    let started = Instant::now();
    let mut chunks = Vec::new();
    for cz in -radius..=radius {
        for cx in -radius..=radius {
            for offset in -below..=above {
                let origin = [
                    cx * CHUNK_SIZE as i32,
                    offset * CHUNK_SIZE as i32,
                    cz * CHUNK_SIZE as i32,
                ];
                let mut chunk = VoxelChunk::new(origin);
                generator.generate_chunk(&mut chunk);
                chunks.push(chunk);
            }
        }
    }
    let generation = started.elapsed();

    let atlas = TextureAtlas::load()?;
    let started = Instant::now();
    let mut vertex_count = 0usize;
    let mut meshed = 0usize;
    // Malla cada chunk una vez, con todos los vecinos disponibles, que es el
    // coste que el juego reparte cuando termina de generar una columna.
    for chunk in &chunks {
        let neighbors: Vec<&VoxelChunk> = chunks
            .iter()
            .filter(|other| {
                let a = chunk.origin();
                let b = other.origin();
                (0..3).all(|axis| {
                    let delta = (a[axis] - b[axis]).abs();
                    delta == 0 || delta == CHUNK_SIZE as i32
                }) && a != b
            })
            .collect();
        let (opaque, cutout, translucent) =
            chunk.build_mesh_layers_with_neighbors_frame(&atlas, &neighbors, 1)?;
        vertex_count += opaque.len() + cutout.len() + translucent.len();
        meshed += 1;
    }
    let meshing = started.elapsed();

    println!(
        "chunks={} generation={:.1}ms ({:.3}ms/chunk) meshing={:.1}ms ({:.3}ms/chunk) vertex_floats={}",
        chunks.len(),
        generation.as_secs_f64() * 1000.0,
        generation.as_secs_f64() * 1000.0 / chunks.len() as f64,
        meshing.as_secs_f64() * 1000.0,
        meshing.as_secs_f64() * 1000.0 / meshed as f64,
        vertex_count
    );
    Ok(())
}
