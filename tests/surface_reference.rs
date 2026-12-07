//! Comparación de `SurfaceRuleResolver` con fixtures generados desde Java.

use odeug_rust::generation::surface::{ColumnContext, SurfaceRuleResolver};
use serde_json::Value;

fn fixtures() -> Vec<Value> {
    include_str!("fixtures/surface.jsonl")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("fixture JSON válido"))
        .collect()
}

fn decode(value: &Value) -> f64 {
    f64::from_bits(value.as_u64().expect("bits de double"))
}

#[test]
fn surface_resolution_matches_java_for_all_branches() {
    let resolver = SurfaceRuleResolver::new();
    let mut checked = 0;
    for fixture in fixtures() {
        let variant = fixture["variant"].as_i64().unwrap() as i32;
        let context = ColumnContext {
            biome_id: fixture["biome"].as_str().unwrap().to_string(),
            land: variant & 1 == 0,
            frozen_water: variant & 2 != 0,
            volcanic_zone: variant & 4 != 0,
            is_sandy_coast: variant == 2,
            is_gravel_flat: variant == 4,
            is_clay_basin: variant == 6,
            temperature: 0.5,
            humidity: 0.5,
            slope: decode(&fixture["slope"]),
            surface_noise: decode(&fixture["noise"]),
        };
        let actual = resolver.resolve(&context);
        let index = fixture["index"].as_i64().unwrap();
        assert_eq!(
            fixture["top"].as_i64().unwrap() as u8,
            actual.top_block,
            "top row {index}"
        );
        assert_eq!(
            fixture["filler"].as_i64().unwrap() as u8,
            actual.filler_block,
            "filler row {index}"
        );
        assert_eq!(
            fixture["deep"].as_i64().unwrap() as u8,
            actual.deep_block,
            "deep row {index}"
        );
        assert_eq!(
            fixture["depth"].as_i64().unwrap() as i32,
            actual.filler_depth,
            "depth row {index}"
        );
        assert_eq!(
            fixture["cover"].as_i64().unwrap() as u8,
            actual.cover_block,
            "cover row {index}"
        );
        assert_eq!(
            fixture["liquid"].as_i64().unwrap() as u8,
            actual.liquid_block,
            "liquid row {index}"
        );
        assert_eq!(
            fixture["trees"].as_i64().unwrap() == 1,
            actual.allow_trees,
            "trees row {index}"
        );
        assert_eq!(
            fixture["structures"].as_i64().unwrap() == 1,
            actual.allow_structures,
            "structures row {index}"
        );
        assert_eq!(
            fixture["underwater"].as_i64().unwrap() == 1,
            actual.underwater,
            "underwater row {index}"
        );
        checked += 1;
    }
    assert_eq!(12320, checked);
}
