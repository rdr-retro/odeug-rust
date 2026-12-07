//! Comparación de `OdeugProceduralChunkGenerator` con chunks generados por Java.
//!
//! El fixture contiene los 4096 bloques de cada chunk en el orden de Java
//! (`x + y * 16 + z * 256`), además del punto de aparición calculado con el
//! mismo `LegacyGenLayerSampler`.

use std::collections::HashMap;

use odeug_rust::generation::OdeugProceduralChunkGenerator;
use odeug_rust::generation_config::{
    ChunkGenerator, Designer, LegacyGenLayerConfig, Metadata, Pipeline,
};
use odeug_rust::world::chunk::{CHUNK_SIZE, VoxelChunk};
use serde_json::Value;

fn fixtures() -> Vec<Value> {
    include_str!("fixtures/procedural_chunks.jsonl")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("fixture JSON válido"))
        .collect()
}

fn config_for(id: i64) -> LegacyGenLayerConfig {
    match id {
        0 => LegacyGenLayerConfig::defaults(),
        1 => LegacyGenLayerConfig::new(
            odeug_rust::generation_config::FORMAT,
            odeug_rust::generation_config::CURRENT_VERSION,
            odeug_rust::generation_config::GENERATOR_ID,
            "Costa organica",
            odeug_rust::generation_config::DEFAULT_SEED_MODE,
            Some(4_827_735_523),
            Some(Designer::new(
                0.66, 0.34, 0.06, 0.32, 0.24, 0.78, 0.22, 0.00, 0.52, 0.58, 0.80, 0.62, 0.92, 0.48,
                0.34,
            )),
            Some(Pipeline::new(true, true, false)),
            Some(Metadata::new(
                "Fixture",
                "2024-01-01T00:00:00Z",
                "2024-01-01T00:00:00Z",
                "",
            )),
        ),
        other => panic!("config desconocida {other}"),
    }
}

fn hex_blocks(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len(), CHUNK_SIZE * CHUNK_SIZE * CHUNK_SIZE * 2);
    (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).expect("hex válido"))
        .collect()
}

#[test]
fn procedural_chunks_match_java_block_for_block() {
    let rows = fixtures();
    assert!(rows.iter().any(|row| row["kind"] == "spawn"));

    let mut generators: HashMap<(i64, i64), OdeugProceduralChunkGenerator> = HashMap::new();
    let mut checked_chunks = 0;

    for row in rows {
        match row["kind"].as_str() {
            Some("meta") => {
                assert_eq!(row["format"], "odeug_procedural_chunks");
                assert_eq!(row["version"], 1);
            }
            Some("spawn") => {
                let config_id = row["config"].as_i64().expect("config");
                let seed = row["seed"].as_i64().expect("seed");
                let generator = generators.entry((config_id, seed)).or_insert_with(|| {
                    OdeugProceduralChunkGenerator::new(seed, config_for(config_id))
                });
                let spawn = generator.suggest_spawn_point();
                assert_eq!(
                    spawn.x.to_bits(),
                    (row["x"].as_f64().unwrap() as f32).to_bits()
                );
                assert_eq!(
                    spawn.y.to_bits(),
                    (row["y"].as_f64().unwrap() as f32).to_bits()
                );
                assert_eq!(
                    spawn.z.to_bits(),
                    (row["z"].as_f64().unwrap() as f32).to_bits()
                );
            }
            Some("chunk") => {
                let config_id = row["config"].as_i64().expect("config");
                let seed = row["seed"].as_i64().expect("seed");
                let cx = row["cx"].as_i64().expect("cx") as i32;
                let cy = row["cy"].as_i64().expect("cy") as i32;
                let cz = row["cz"].as_i64().expect("cz") as i32;
                let generator = generators.entry((config_id, seed)).or_insert_with(|| {
                    OdeugProceduralChunkGenerator::new(seed, config_for(config_id))
                });

                let mut chunk = VoxelChunk::new([
                    cx * CHUNK_SIZE as i32,
                    cy * CHUNK_SIZE as i32,
                    cz * CHUNK_SIZE as i32,
                ]);
                generator.generate_chunk(&mut chunk);
                let expected = hex_blocks(row["blocks"].as_str().expect("blocks"));
                assert_eq!(
                    chunk.serialized_blocks().as_slice(),
                    expected.as_slice(),
                    "bloques distintos en config {config_id}, seed {seed}, chunk ({cx},{cy},{cz})"
                );
                checked_chunks += 1;
            }
            other => panic!("fila desconocida: {other:?}"),
        }
    }

    assert!(checked_chunks >= 100, "faltan chunks en el fixture");
}
