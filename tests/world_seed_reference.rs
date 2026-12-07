//! Comparación de `Odeug.resolveWorldSeed` con Java.
//!
//! El fixture cubre enteros válidos, desbordamientos de `Long.parseLong`,
//! espacios recortados y cadenas Unicode, incluidas unidades UTF-16 sustitutas.

use odeug_rust::generation_config::resolve_world_seed;
use serde_json::Value;

fn rows() -> Vec<Value> {
    include_str!("fixtures/world_seeds.jsonl")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("fixture JSON válido"))
        .collect()
}

#[test]
fn world_seed_resolution_matches_java() {
    let mut checked = 0;
    for row in rows() {
        match row["kind"].as_str() {
            Some("meta") => {
                assert_eq!(row["format"], "odeug_world_seeds");
                assert_eq!(row["version"], 1);
            }
            Some("seed") => {
                let text = row["text"].as_str().expect("texto");
                let expected = row["seed"].as_i64().expect("semilla");
                assert_eq!(
                    resolve_world_seed(text, i64::MIN),
                    expected,
                    "semilla distinta para {text:?}"
                );
                checked += 1;
            }
            other => panic!("fila desconocida: {other:?}"),
        }
    }
    assert!(checked >= 15, "faltan semillas en el fixture");
}

#[test]
fn blank_seed_uses_random_fallback() {
    assert_eq!(resolve_world_seed("", 1234), 1234);
    assert_eq!(resolve_world_seed(" \t\n", -77), -77);
    assert_eq!(resolve_world_seed("\u{000b}", 456), 456);
}
