//! Comparación del movimiento del jugador con `Player.java`.
//!
//! El fixture lo genera `tools/ref/PlayerMovementFixture.java`, una copia
//! literal de las ecuaciones de `player.Player` sobre un mundo controlable. Se
//! comparan posición y velocidad en cada tick con tolerancia relativa pequeña
//! para absorber únicamente la diferencia de `Math.sin`/`Math.cos` entre JDK y
//! la libm de Rust.

use std::collections::HashMap;

use glam::Vec3;
use glfw::Key;
use odeug_rust::input::InputState;
use odeug_rust::player::Player;
use odeug_rust::world::{block::BlockId, voxel_world::VoxelWorld};
use serde_json::Value;

const TOLERANCE: f64 = 1.0e-9;

fn fixtures() -> Vec<Value> {
    include_str!("fixtures/player_movement.jsonl")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("fixture JSON válido"))
        .collect()
}

fn decode(row: &Value, field: &str) -> f64 {
    f64::from_bits(
        row[field]
            .as_str()
            .expect("bits de double como cadena")
            .parse::<u64>()
            .expect("bits de double válidos"),
    )
}

fn scenarios() -> [&'static str; 9] {
    [
        "flat",
        "angled",
        "obstacles",
        "sneak",
        "flight",
        "water",
        "lava",
        "sprintjump",
        "snow",
    ]
}

fn start(scenario: &str) -> ([f32; 3], f32, f32, u32) {
    match scenario {
        "flat" => ([8.0, 3.0, 8.0], -90.0, 0.0, 420),
        "angled" => ([4.0, 3.0, 20.0], 33.5, 12.5, 260),
        "obstacles" => ([8.0, 3.0, 8.0], -90.0, 0.0, 220),
        "sneak" => ([8.0, 3.0, 8.0], -90.0, 0.0, 180),
        "flight" => ([8.0, 3.0, 8.0], -90.0, 0.0, 180),
        "water" => ([8.0, 3.0, 8.0], -90.0, 0.0, 160),
        "lava" => ([8.0, 3.0, 8.0], -90.0, 0.0, 160),
        "sprintjump" => ([4.0, 3.0, 20.0], 33.5, 12.5, 180),
        "snow" => ([8.0, 3.0, 8.0], -90.0, 0.0, 60),
        other => panic!("escenario desconocido: {other}"),
    }
}

fn world(scenario: &str) -> VoxelWorld {
    let mut world = VoxelWorld::flat(3);
    match scenario {
        "obstacles" => {
            for x in 7..=9 {
                for z in 3..=5 {
                    assert!(world.edit_block([x, 2, z], BlockId::Stone));
                }
            }
            for x in 6..=10 {
                for z in -1..=0 {
                    for y in 2..=3 {
                        assert!(world.edit_block([x, y, z], BlockId::Stone));
                    }
                }
            }
        }
        "sneak" => {
            // Hueco delante del jugador, igual que `ledgeWorld` del fixture.
            for x in 4..=12 {
                for z in 0..=4 {
                    for y in 0..=1 {
                        assert!(world.edit_block([x, y, z], BlockId::Air));
                    }
                }
            }
        }
        "water" => {
            for x in 5..=10 {
                for z in 3..=10 {
                    assert!(world.edit_block([x, 1, z], BlockId::Water));
                }
            }
        }
        "lava" => {
            for x in 5..=10 {
                for z in 3..=10 {
                    assert!(world.edit_block([x, 1, z], BlockId::Lava));
                }
            }
        }
        "snow" => {
            assert!(world.edit_block([8, 2, 8], BlockId::SnowLayer));
        }
        _ => {}
    }
    world
}

/// Teclas por tick en el orden W, S, A, D, espacio, shift, control.
fn keys(scenario: &str, tick: u32) -> [bool; 7] {
    let none = [false; 7];
    let jump = [false, false, false, false, true, false, false];
    match scenario {
        "flat" => {
            if tick < 40 {
                none
            } else if tick < 120 {
                [true, false, false, false, false, false, false]
            } else if tick == 120 {
                [true, false, false, false, true, false, false]
            } else if tick < 161 {
                [true, false, false, false, false, false, false]
            } else if tick < 201 {
                [true, false, false, false, false, true, false]
            } else if tick < 261 {
                [true, false, false, false, false, false, true]
            } else if tick < 301 {
                [false, false, true, false, false, false, false]
            } else if tick < 341 {
                [true, false, true, false, false, false, true]
            } else {
                [false, true, false, false, false, false, false]
            }
        }
        "angled" => {
            if tick < 20 {
                none
            } else if tick < 100 {
                [true, false, false, true, false, false, false]
            } else if tick == 100 {
                [true, false, false, true, true, false, false]
            } else if tick < 150 {
                [true, false, false, true, false, false, true]
            } else if tick < 200 {
                [true, false, false, true, false, false, false]
            } else {
                [false, false, true, false, false, false, false]
            }
        }
        "obstacles" => {
            if tick < 30 {
                none
            } else {
                [true, false, false, false, false, false, false]
            }
        }
        "sneak" => {
            if tick < 20 {
                none
            } else if tick < 120 {
                [true, false, false, false, false, true, false]
            } else {
                [false, false, true, false, false, true, false]
            }
        }
        "flight" => {
            if tick < 40 {
                none
            } else if tick == 40 {
                jump
            } else if tick == 41 {
                none
            } else if tick == 42 {
                jump
            } else if tick < 50 {
                jump
            } else if tick < 56 {
                none
            } else if tick < 62 {
                [false, false, false, false, false, true, false]
            } else if tick < 66 {
                none
            } else if tick == 66 {
                jump
            } else if tick == 67 {
                none
            } else if tick == 68 {
                jump
            } else if tick < 95 {
                none
            } else {
                [true, false, false, false, false, false, false]
            }
        }
        "water" | "lava" => {
            if tick < 20 {
                none
            } else if tick < 40 {
                jump
            } else if tick < 60 {
                none
            } else if tick < 140 {
                [true, false, false, false, false, false, false]
            } else {
                none
            }
        }
        "sprintjump" => {
            if tick < 40 {
                none
            } else if tick < 70 {
                [true, false, false, false, false, false, true]
            } else if tick == 70 {
                [true, false, false, false, true, false, true]
            } else if tick < 140 {
                [true, false, false, false, false, false, true]
            } else {
                none
            }
        }
        "snow" => none,
        other => panic!("escenario desconocido: {other}"),
    }
}

fn apply_keys(input: &mut InputState, keys: [bool; 7]) {
    input.set_key_down(Key::W, keys[0]);
    input.set_key_down(Key::S, keys[1]);
    input.set_key_down(Key::A, keys[2]);
    input.set_key_down(Key::D, keys[3]);
    input.set_key_down(Key::Space, keys[4]);
    input.set_key_down(Key::LeftShift, keys[5]);
    input.set_key_down(Key::LeftControl, keys[6]);
}

#[test]
fn player_movement_matches_java_reference() {
    let rows = fixtures();
    let mut by_tick: HashMap<(String, u32), &Value> = HashMap::new();
    for row in &rows {
        let name = row["scenario"].as_str().expect("escenario").to_owned();
        let tick = row["tick"].as_u64().expect("tick") as u32;
        by_tick.insert((name, tick), row);
    }

    let mut checked = 0;
    let mut max_difference = 0.0_f64;
    for scenario in scenarios() {
        let (position, yaw, pitch, ticks) = start(scenario);
        let world = world(scenario);
        let mut player = Player::default();
        player.set_position(Vec3::new(position[0], position[1], position[2]));
        player.set_look_angles(yaw, pitch);
        let mut input = InputState::default();

        for tick in 1..=ticks {
            apply_keys(&mut input, keys(scenario, tick));
            player.update_physics(&input, 0.05, &world);

            let expected = by_tick
                .get(&(scenario.to_owned(), tick))
                .unwrap_or_else(|| panic!("falta {scenario} tick {tick}"));
            let actual_position = player.position_f64();
            let actual_velocity = player.velocity_f64();
            for (field, expected_value, actual_value) in [
                ("x", decode(expected, "x"), actual_position.x),
                ("y", decode(expected, "y"), actual_position.y),
                ("z", decode(expected, "z"), actual_position.z),
                ("xd", decode(expected, "xd"), actual_velocity.x),
                ("yd", decode(expected, "yd"), actual_velocity.y),
                ("zd", decode(expected, "zd"), actual_velocity.z),
            ] {
                let scale = expected_value.abs().max(actual_value.abs()).max(1.0);
                let difference = (expected_value - actual_value).abs() / scale;
                max_difference = max_difference.max(difference);
                assert!(
                    difference <= TOLERANCE,
                    "{scenario} tick {tick} {field}: esperado {expected_value:e}, \
                     real {actual_value:e} (diferencia relativa {difference:e})"
                );
            }
            assert_eq!(
                expected["onGround"].as_u64().unwrap() == 1,
                player.is_on_ground(),
                "{scenario} tick {tick} onGround"
            );
            checked += 1;
        }
    }

    assert_eq!(rows.len(), checked);
    eprintln!(
        "player_movement: máxima diferencia relativa = {max_difference:e} en {checked} ticks"
    );
}
