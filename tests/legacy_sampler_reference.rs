//! Comparación de `LegacyGenLayerSampler` con fixtures generados desde Java.

use odeug_rust::generation::legacy::{
    DesignerValues, LegacyGenLayerSampler, PipelineValues, RuntimeConfig, Sample,
};
use serde_json::Value;

fn fixtures() -> Vec<Value> {
    include_str!("fixtures/legacy_sampler.jsonl")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("fixture JSON válido"))
        .collect()
}

fn bits(value: f64) -> u64 {
    value.to_bits()
}

fn designer_for(config: i64) -> DesignerValues {
    let defaults = DesignerValues::default();
    match config {
        0 | 4 | 5 => defaults,
        1 => DesignerValues {
            ocean: 0.66,
            mountains: 0.34,
            snow: 0.06,
            forests: 0.32,
            caves: 0.24,
            sand: 0.78,
            rockiness: 0.22,
            volcanoes: 0.00,
            biome_size: 0.52,
            water_level: 0.58,
            naturality: 0.80,
            erosion_strength: 0.62,
            coast_organic: 0.92,
            river_strength: 0.48,
            micro_detail: 0.34,
        },
        2 => DesignerValues {
            ocean: 0.20,
            ..defaults
        },
        3 => DesignerValues {
            biome_size: 0.15,
            ..defaults
        },
        6 => DesignerValues {
            ocean: 0.90,
            mountains: 0.90,
            snow: 0.90,
            forests: 0.90,
            caves: 0.90,
            sand: 0.90,
            rockiness: 0.90,
            volcanoes: 0.90,
            biome_size: 0.90,
            water_level: 0.90,
            naturality: 0.90,
            erosion_strength: 0.90,
            coast_organic: 0.90,
            river_strength: 0.90,
            micro_detail: 0.90,
        },
        other => panic!("config desconocida: {other}"),
    }
}

fn pipeline_for(config: i64) -> PipelineValues {
    match config {
        1 => PipelineValues {
            enable_fuzzy_zoom: true,
            enable_deep_ocean: true,
            enable_voronoi: false,
        },
        4 => PipelineValues {
            enable_fuzzy_zoom: false,
            enable_deep_ocean: false,
            enable_voronoi: false,
        },
        5 => PipelineValues {
            enable_fuzzy_zoom: true,
            enable_deep_ocean: false,
            enable_voronoi: true,
        },
        _ => PipelineValues::default(),
    }
}

fn runtime_config(fixture: &Value) -> RuntimeConfig {
    let config = fixture["config"].as_i64().unwrap();
    RuntimeConfig::new(
        fixture["seed"].as_i64().unwrap(),
        0,
        designer_for(config),
        pipeline_for(config),
    )
}

/// Tolerancia relativa para los campos derivados de `Math.sin`.
///
/// El sampler Java calcula ruido con `Math.sin`, cuya implementación no está
/// fijada por el lenguaje: cambia entre JDK y plataforma (fdlibm, libm del
/// sistema o un intrinsic). Diferencias de pocos ulps en `sin` se amplifican
/// por la constante del hash de ruido y alteran los últimos bits de los
/// resultados. Los fixtures se generaron en otro entorno, así que comparamos
/// estos campos con un margen que cubre esa variación sin ocultar errores de
/// fórmula, que producen diferencias mucho mayores.
const FLOAT_TOLERANCE: f64 = 1e-9;

fn approx_equal(expected: f64, actual: f64) -> bool {
    if expected == actual {
        return true;
    }
    let scale = expected.abs().max(actual.abs()).max(1.0);
    (expected - actual).abs() <= FLOAT_TOLERANCE * scale
}

fn assert_sample_matches(index: usize, expected: &Value, actual: &Sample) -> f64 {
    assert_eq!(
        expected["legacyBiomeId"].as_i64().unwrap() as i32,
        actual.legacy_biome_id,
        "legacyBiomeId row {index}"
    );
    assert_eq!(
        expected["biome"].as_str().unwrap(),
        actual.biome,
        "biome row {index}"
    );
    assert_eq!(
        expected["land"].as_i64().unwrap() == 1,
        actual.land,
        "land row {index}"
    );
    // Estos cuatro campos provienen del pipeline de capas enteras y no pasan
    // por `Math.sin`, por lo que deben coincidir bit a bit.
    for (name, expected_bits, actual_bits) in [
        ("seaLevel", &expected["seaLevel"], bits(actual.sea_level)),
        (
            "landSignal",
            &expected["landSignal"],
            bits(actual.land_signal),
        ),
        (
            "landDensity",
            &expected["landDensity"],
            bits(actual.land_density),
        ),
        (
            "snowDensity",
            &expected["snowDensity"],
            bits(actual.snow_density),
        ),
    ] {
        assert_eq!(
            expected_bits.as_u64().unwrap(),
            actual_bits,
            "{name} row {index}"
        );
    }
    let mut max_relative_diff = 0.0_f64;
    for (name, expected_bits, actual_bits) in [
        (
            "temperature",
            &expected["temperature"],
            bits(actual.temperature),
        ),
        ("humidity", &expected["humidity"], bits(actual.humidity)),
        (
            "macroRelief",
            &expected["macroRelief"],
            bits(actual.macro_relief),
        ),
        (
            "detailRelief",
            &expected["detailRelief"],
            bits(actual.detail_relief),
        ),
        ("height", &expected["height"], bits(actual.height)),
        ("slope", &expected["slope"], bits(actual.slope)),
        ("erosion", &expected["erosion"], bits(actual.erosion)),
        (
            "coastFactor",
            &expected["coastFactor"],
            bits(actual.coast_factor),
        ),
        ("riverMask", &expected["riverMask"], bits(actual.river_mask)),
        (
            "rockExposure",
            &expected["rockExposure"],
            bits(actual.rock_exposure),
        ),
        (
            "gravelExposure",
            &expected["gravelExposure"],
            bits(actual.gravel_exposure),
        ),
        ("sandiness", &expected["sandiness"], bits(actual.sandiness)),
        ("clayness", &expected["clayness"], bits(actual.clayness)),
        (
            "snowCoverage",
            &expected["snowCoverage"],
            bits(actual.snow_coverage),
        ),
        (
            "caveRichness",
            &expected["caveRichness"],
            bits(actual.cave_richness),
        ),
        (
            "vegetationSuitability",
            &expected["vegetationSuitability"],
            bits(actual.vegetation_suitability),
        ),
        (
            "volcanicMask",
            &expected["volcanicMask"],
            bits(actual.volcanic_mask),
        ),
    ] {
        let expected_value = f64::from_bits(expected_bits.as_u64().unwrap());
        let actual_value = f64::from_bits(actual_bits);
        let scale = expected_value.abs().max(actual_value.abs()).max(1.0);
        let relative_diff = (expected_value - actual_value).abs() / scale;
        max_relative_diff = max_relative_diff.max(relative_diff);
        assert!(
            approx_equal(expected_value, actual_value),
            "{name} row {index}: esperado {expected_value:e}, real {actual_value:e} \
             (diferencia relativa {relative_diff:e} > {FLOAT_TOLERANCE:e})"
        );
    }
    for (name, expected_text, actual_text) in [
        ("top", &expected["top"], &actual.top_block),
        ("under", &expected["under"], &actual.under_block),
        ("deep", &expected["deep"], &actual.deep_block),
        ("cover", &expected["cover"], &actual.cover_block),
        ("liquid", &expected["liquid"], &actual.liquid),
        ("vegetation", &expected["vegetation"], &actual.vegetation),
        ("structure", &expected["structure"], &actual.structure),
        ("reason", &expected["reason"], &actual.reason),
    ] {
        assert_eq!(
            expected_text.as_str().unwrap(),
            actual_text,
            "{name} row {index}"
        );
    }
    max_relative_diff
}

#[test]
fn legacy_sampler_matches_java_fixture() {
    let fixtures = fixtures();
    assert_eq!(315, fixtures.len());
    let mut checked = 0;
    let mut max_relative_diff = 0.0_f64;
    for (index, fixture) in fixtures.iter().enumerate() {
        let config = runtime_config(fixture);
        let sampler = LegacyGenLayerSampler::for_runtime_config(config);
        let x = fixture["x"].as_i64().unwrap() as i32;
        let z = fixture["z"].as_i64().unwrap() as i32;
        let sample = sampler.sample(x, z);
        max_relative_diff = max_relative_diff.max(assert_sample_matches(index, fixture, &sample));
        let expected_raw = f64::from_bits(fixture["raw"].as_u64().unwrap());
        let actual_raw = sampler.raw_height(x, z);
        let scale = expected_raw.abs().max(actual_raw.abs()).max(1.0);
        assert!(
            approx_equal(expected_raw, actual_raw),
            "raw row {index}: esperado {expected_raw:e}, real {actual_raw:e}"
        );
        max_relative_diff = max_relative_diff.max((expected_raw - actual_raw).abs() / scale);
        checked += 1;
    }
    assert_eq!(315, checked);
    eprintln!(
        "legacy_sampler: máxima diferencia relativa de coma flotante = {max_relative_diff:e}"
    );
}
