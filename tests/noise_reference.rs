//! Comparación de `ProceduralNoise` con fixtures generados desde Java.

use odeug_rust::generation::noise::ProceduralNoise;
use serde_json::Value;

fn fixtures() -> Vec<Value> {
    include_str!("fixtures/noise.jsonl")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("fixture JSON válido"))
        .collect()
}

fn bits(value: f64) -> u64 {
    value.to_bits()
}

/// Los fixtures codifican coordenadas `double` como bits para conservarlos exactos.
fn decode(value: &Value) -> f64 {
    f64::from_bits(value.as_u64().expect("bits de double"))
}

#[test]
fn procedural_noise_matches_java_bitwise() {
    let mut checked = 0;
    for fixture in fixtures() {
        let kind = fixture["kind"].as_str().unwrap();
        let seed = fixture["seed"].as_i64().unwrap();
        let expected = fixture["value"]
            .as_str()
            .map(|text| text.parse::<u64>().unwrap())
            .unwrap_or_else(|| {
                fixture["value"]
                    .as_i64()
                    .map(|value| value as u64)
                    .or_else(|| fixture["value"].as_u64())
                    .expect("valor numérico")
            });
        let actual = match kind {
            "mix" => ProceduralNoise::mix_seed(seed, fixture["salt"].as_str().unwrap()) as u64,
            "white2d" => {
                let value = ProceduralNoise::white2d(
                    seed,
                    fixture["x"].as_i64().unwrap() as i32,
                    fixture["z"].as_i64().unwrap() as i32,
                );
                assert_eq!(expected, bits(value), "white2d seed {seed}");
                checked += 1;
                continue;
            }
            "value2d" => bits(ProceduralNoise::value2d(
                seed,
                decode(&fixture["x"]),
                decode(&fixture["z"]),
            )),
            "value3d" => bits(ProceduralNoise::value3d(
                seed,
                decode(&fixture["x"]),
                decode(&fixture["y"]),
                decode(&fixture["z"]),
            )),
            "fbm2d" => bits(ProceduralNoise::fbm2d(
                seed,
                decode(&fixture["x"]),
                decode(&fixture["z"]),
                fixture["octaves"].as_i64().unwrap() as i32,
                decode(&fixture["persistence"]),
                decode(&fixture["lacunarity"]),
            )),
            "ridged2d" => bits(ProceduralNoise::ridged2d(
                seed,
                decode(&fixture["x"]),
                decode(&fixture["z"]),
                fixture["octaves"].as_i64().unwrap() as i32,
            )),
            other => panic!("kind desconocido: {other}"),
        };
        assert_eq!(expected, actual, "{kind} seed {seed}");
        checked += 1;
    }
    assert_eq!(216, checked);
}
