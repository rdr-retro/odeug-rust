//! Comparación del port de `lighting.*` con fixtures del bytecode Java.

use odeug_rust::lighting::*;
use serde_json::Value;
use std::collections::HashMap;

fn fixtures() -> Vec<Value> {
    include_str!("fixtures/lighting.jsonl")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("fixture JSON válido"))
        .collect()
}

fn f32_from(bits: i64) -> f32 {
    f32::from_bits(bits as u32)
}

fn assert_bits(expected: i64, actual: f32, context: &str) {
    assert_eq!(
        expected as u32,
        actual.to_bits(),
        "{context}: Java bits {} Rust bits {} ({actual})",
        expected as u32,
        actual.to_bits()
    );
}

#[test]
fn constants_match_java_for_all_byte_ids() {
    let mut checked = 0;
    for fixture in fixtures() {
        match fixture["kind"].as_str().unwrap() {
            "constants" => {
                for row in fixture["values"].as_array().unwrap() {
                    let id = row[0].as_i64().unwrap();
                    let block = id as u8 as i8 as i16;
                    assert_eq!(
                        row[1].as_i64().unwrap() as i32,
                        get_light_opacity(block),
                        "opacity id {id}"
                    );
                    assert_eq!(
                        row[2].as_i64().unwrap() as i32,
                        get_light_emission(block),
                        "emission id {id}"
                    );
                    assert_eq!(
                        row[3].as_i64().unwrap() == 1,
                        uses_neighbor_brightness(block),
                        "neighborBrightness id {id}"
                    );
                    assert_eq!(
                        row[4].as_i64().unwrap() == 1,
                        is_opaque_for_light(block),
                        "opaque id {id}"
                    );
                    assert_eq!(
                        row[5].as_i64().unwrap() == 1,
                        is_ao_occluder(block),
                        "aoOccluder id {id}"
                    );
                    assert_eq!(
                        row[6].as_i64().unwrap() == 1,
                        is_water(block),
                        "water id {id}"
                    );
                    assert_eq!(
                        row[7].as_i64().unwrap() == 1,
                        is_lava(block),
                        "lava id {id}"
                    );
                    assert_eq!(
                        row[8].as_i64().unwrap() == 1,
                        is_fluid(block),
                        "fluid id {id}"
                    );
                    assert_eq!(
                        row[9].as_i64().unwrap() == 1,
                        is_plant(block),
                        "plant id {id}"
                    );
                    assert_eq!(
                        row[10].as_i64().unwrap() == 1,
                        is_fire(block),
                        "fire id {id}"
                    );
                    checked += 1;
                }
            }
            "clamp" => {
                for (index, expected) in fixture["values"].as_array().unwrap().iter().enumerate() {
                    let value = index as i32 - 20;
                    assert_eq!(
                        expected.as_i64().unwrap() as i32,
                        clamp_light_level(value),
                        "clamp {value}"
                    );
                }
            }
            _ => {}
        }
    }
    assert_eq!(256, checked);
}

#[test]
fn light_data_packing_matches_java() {
    for fixture in fixtures() {
        match fixture["kind"].as_str().unwrap() {
            "lightData" => {
                for row in fixture["pairs"].as_array().unwrap() {
                    let sky = row[0].as_i64().unwrap() as i32;
                    let block = row[1].as_i64().unwrap() as i32;
                    let data = LightData::of(sky, block);
                    assert_eq!(row[2].as_i64().unwrap() as i32, data.sky_light);
                    assert_eq!(row[3].as_i64().unwrap() as i32, data.block_light);
                    assert_eq!(
                        row[4].as_i64().unwrap() as u8,
                        LightData::pack(sky, block),
                        "pack {sky}/{block}"
                    );
                }
            }
            "packChunk" => {
                let expected: Vec<u8> = fixture["packed"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|value| value.as_i64().unwrap() as u8)
                    .collect();
                let actual =
                    LightData::pack_chunk_lighting(Some(&[15, 8, 3, 0]), Some(&[0, 4, 12, 15]))
                        .unwrap();
                assert_eq!(expected, actual);
            }
            "unpackLegacy" => {
                let legacy = [15u8, 0, 8, 4, 3, 12, 0, 15];
                let expected_packed: Vec<u8> = fixture["packed"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|value| value.as_i64().unwrap() as u8)
                    .collect();
                let expected_sky: Vec<u8> = fixture["sky"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|value| value.as_i64().unwrap() as u8)
                    .collect();
                let expected_block: Vec<u8> = fixture["block"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|value| value.as_i64().unwrap() as u8)
                    .collect();

                let mut packed = [0u8; 4];
                LightData::unpack_chunk_lighting_packed(Some(&legacy), &mut packed).unwrap();
                assert_eq!(expected_packed, packed);

                let mut sky = [0u8; 4];
                let mut block = [0u8; 4];
                LightData::unpack_chunk_lighting_split(Some(&legacy), &mut sky, &mut block)
                    .unwrap();
                assert_eq!(expected_sky, sky);
                assert_eq!(expected_block, block);
            }
            "emptyPayload" => {
                assert_eq!(
                    fixture["length"].as_i64().unwrap() as usize,
                    LightData::empty_chunk_payload().len()
                );
            }
            "error" => {
                let name = fixture["name"].as_str().unwrap();
                let expected = fixture["message"].as_str();
                let actual = match name {
                    "mismatch" => {
                        LightData::pack_chunk_lighting(Some(&[0; 2]), Some(&[0; 3])).unwrap_err()
                    }
                    "unpackSplitMismatch" => {
                        let mut sky = [0u8; 2];
                        let mut block = [0u8; 3];
                        LightData::unpack_chunk_lighting_split(
                            Some(&[1, 2, 3]),
                            &mut sky,
                            &mut block,
                        )
                        .unwrap_err()
                    }
                    "unpackBadLength" => {
                        let mut sky = [0u8; 3];
                        let mut block = [0u8; 3];
                        LightData::unpack_chunk_lighting_split(
                            Some(&[1, 2, 3, 4, 5]),
                            &mut sky,
                            &mut block,
                        )
                        .unwrap_err()
                    }
                    "unpackPackedBadLength" => {
                        let mut packed = [0u8; 3];
                        LightData::unpack_chunk_lighting_packed(Some(&[1, 2, 3, 4, 5]), &mut packed)
                            .unwrap_err()
                    }
                    other => panic!("error desconocido: {other}"),
                };
                assert_eq!(expected, Some(actual.as_str()), "error {name}");
            }
            _ => {}
        }
    }
}

#[test]
fn sky_light_curve_matches_java() {
    for fixture in fixtures() {
        match fixture["kind"].as_str().unwrap() {
            "skyCurve" => {
                for row in fixture["rows"].as_array().unwrap() {
                    let daylight = f32_from(row[0].as_i64().unwrap());
                    if row.as_array().unwrap().len() == 5 {
                        let expected_level = row[4].as_i64().unwrap() as i32;
                        assert_eq!(
                            expected_level,
                            get_global_sky_light_level(daylight),
                            "level({daylight})"
                        );
                    } else {
                        let eclipse = f32_from(row[1].as_i64().unwrap());
                        let expected = row[2].as_i64().unwrap();
                        assert_bits(
                            expected,
                            get_global_sky_light_value(daylight, eclipse),
                            &format!("skyCurve({daylight},{eclipse})"),
                        );
                    }
                }
            }
            "combine" => {
                for row in fixture["rows"].as_array().unwrap() {
                    let sky = f32_from(row[0].as_i64().unwrap());
                    let block = f32_from(row[1].as_i64().unwrap());
                    let global = f32_from(row[2].as_i64().unwrap());
                    assert_bits(
                        row[3].as_i64().unwrap(),
                        combine_sky_and_block_light(sky, block, global),
                        &format!("combine({sky},{block},{global})"),
                    );
                }
            }
            _ => {}
        }
    }
}

#[test]
fn illumination_settings_match_java() {
    for fixture in fixtures() {
        match fixture["kind"].as_str().unwrap() {
            "settings" => {
                for row in fixture["rows"].as_array().unwrap() {
                    let source = row[0].as_str();
                    let expected_mode = row[1].as_str().unwrap();
                    let expected_label = row[2].as_str().unwrap();
                    let mut properties = HashMap::new();
                    if let Some(source) = source {
                        properties.insert("illumination".to_string(), source.to_string());
                    }
                    let mut controller = IlluminationSettingsController::new();
                    controller.load(Some(&properties));
                    assert_eq!(
                        expected_mode,
                        format!("{:?}", controller.mode()).to_uppercase()
                    );
                    assert_eq!(expected_label, controller.button_label());
                }
            }
            "settingsTransition" => {
                let mut controller = IlluminationSettingsController::new();
                assert_eq!(IlluminationMode::Normal, controller.mode());
                assert!(controller.set_mode(Some(IlluminationMode::Legacy)));
                assert!(!controller.set_mode(Some(IlluminationMode::Legacy)));
                assert!(controller.set_mode(None));
                assert_eq!(IlluminationMode::Legacy, controller.cycle_mode());
                assert_eq!("Illumination: LEGACY", controller.button_label());
                let _ = &fixture;
            }
            _ => {}
        }
    }
}

const SIZE: usize = 12;
const INDEX_STRIDE: usize = SIZE * SIZE;

struct TestWorld {
    blocks: Vec<i16>,
    sky: Vec<u8>,
    block: Vec<u8>,
    fallback_samples: i32,
}

impl TestWorld {
    fn scenario() -> Self {
        let mut world = Self {
            blocks: vec![0; SIZE * SIZE * SIZE],
            sky: vec![0; SIZE * SIZE * SIZE],
            block: vec![0; SIZE * SIZE * SIZE],
            fallback_samples: 0,
        };
        for x in 0..SIZE as i32 {
            for y in 0..SIZE as i32 {
                for z in 0..SIZE as i32 {
                    let mut id = 0i16;
                    if y == 1 {
                        id = 1;
                    }
                    if y == 2 && (x + z) % 3 == 0 {
                        id = 1;
                    }
                    if x == 5 && (3..=6).contains(&y) {
                        id = 6;
                    }
                    if z == 7 && (3..=5).contains(&y) {
                        id = 36;
                    }
                    if x == 3 && z == 3 {
                        id = 16;
                    }
                    if x == 9 && z == 9 {
                        id = 51;
                    }
                    if (x == 0 || z == 0) && y == 4 {
                        id = 1;
                    }
                    world.blocks[index(x, y, z)] = id;
                    if y == 9 {
                        world.sky[index(x, y, z)] = 15;
                    }
                }
            }
        }
        world.block[index(4, 5, 4)] = 12;
        world.block[index(1, 5, 5)] = 10;
        world
    }

    fn in_bounds(x: i32, y: i32, z: i32) -> bool {
        (0..SIZE as i32).contains(&x)
            && (0..SIZE as i32).contains(&y)
            && (0..SIZE as i32).contains(&z)
    }

    fn sky_dump(&self) -> Vec<i64> {
        self.sky.iter().map(|&value| value as i64).collect()
    }

    fn block_dump(&self) -> Vec<i64> {
        self.block.iter().map(|&value| value as i64).collect()
    }
}

fn index(x: i32, y: i32, z: i32) -> usize {
    x as usize + y as usize * SIZE + z as usize * INDEX_STRIDE
}

impl LightAccess for TestWorld {
    fn loaded_block(&self, x: i32, y: i32, z: i32) -> i16 {
        if !Self::in_bounds(x, y, z) {
            return -1;
        }
        self.blocks[index(x, y, z)]
    }

    fn sky_light(&self, x: i32, y: i32, z: i32) -> i32 {
        if !Self::in_bounds(x, y, z) {
            return 0;
        }
        self.sky[index(x, y, z)] as i32
    }

    fn block_light(&self, x: i32, y: i32, z: i32) -> i32 {
        if !Self::in_bounds(x, y, z) {
            return 0;
        }
        self.block[index(x, y, z)] as i32
    }

    fn set_sky_light(&mut self, x: i32, y: i32, z: i32, light: i32) -> bool {
        if !Self::in_bounds(x, y, z) {
            return false;
        }
        let updated = clamp_light_level(light) as u8;
        let slot = &mut self.sky[index(x, y, z)];
        if *slot == updated {
            return false;
        }
        *slot = updated;
        true
    }

    fn set_block_light(&mut self, x: i32, y: i32, z: i32, light: i32) -> bool {
        if !Self::in_bounds(x, y, z) {
            return false;
        }
        let updated = clamp_light_level(light) as u8;
        let slot = &mut self.block[index(x, y, z)];
        if *slot == updated {
            return false;
        }
        *slot = updated;
        true
    }

    fn record_lighting_fallback_sample(&mut self) {
        self.fallback_samples += 1;
    }
}

#[test]
fn light_propagation_matches_java() {
    let mut checked = 0;
    for fixture in fixtures() {
        if fixture["kind"] != "propagation" {
            continue;
        }
        let mut world = TestWorld::scenario();
        match fixture["stage"].as_str().unwrap() {
            "sky" => propagate_skylight(&mut world, 2, 2, 2, 9, 9, 9),
            "block" => propagate_block_light(&mut world, 2, 2, 2, 9, 9, 9),
            "both" => {
                propagate_skylight(&mut world, 2, 2, 2, 9, 9, 9);
                propagate_block_light(&mut world, 2, 2, 2, 9, 9, 9);
            }
            other => panic!("stage desconocido: {other}"),
        }
        let expected_sky: Vec<i64> = fixture["sky"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_i64().unwrap())
            .collect();
        let expected_block: Vec<i64> = fixture["block"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_i64().unwrap())
            .collect();
        assert_eq!(expected_sky, world.sky_dump(), "sky stage");
        assert_eq!(expected_block, world.block_dump(), "block stage");
        checked += 1;
    }
    assert_eq!(3, checked);
}
