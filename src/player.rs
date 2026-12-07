use glam::{DVec3, Vec3};

use crate::camera::{Camera, CameraEffects};
use crate::controls::ActionState;
use crate::input::InputState;
use crate::world::{block::BlockId, voxel_world::VoxelWorld};

const PLAYER_WIDTH: f32 = 0.6;
const PLAYER_HEIGHT: f32 = 1.8;
const CROUCH_OFFSET: f32 = 0.2;
const EYE_HEIGHT: f32 = 1.62;
const STEP_HEIGHT: f32 = 0.61;
const GRAVITY: f32 = 0.08;
const DRAG: f32 = 0.98;
const SNEAK_SPEED: f32 = 0.3;
const RUN_THRESHOLD: f32 = 0.8;
const INPUT_TRIGGER_WINDOW: u8 = 7;
const SPRINT_DURATION: u16 = 20 * 30;
const MAX_FOOD: i32 = 20;
const MAX_SATURATION: f32 = 20.0;
const START_SATURATION: f32 = MAX_SATURATION / 4.0;
const EXHAUSTION_DROP: f32 = 4.0;
const HEALTH_TICK_COUNT: u16 = 80;
const HEAL_LEVEL: i32 = 18;
const EXHAUSTION_HEAL: f32 = 3.0;
const EXHAUSTION_JUMP: f32 = 0.2;
const EXHAUSTION_SPRINT_JUMP: f32 = EXHAUSTION_JUMP * 4.0;
const EXHAUSTION_WALK: f32 = 0.010;
const EXHAUSTION_SPRINT: f32 = EXHAUSTION_WALK * 10.0;
const SWING_DURATION: i32 = 12;

/// Dificultad usada por las reglas de supervivencia Java.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Difficulty {
    Peaceful,
    Easy,
    Normal,
    Hard,
}

/// Reglas de supervivencia aplicadas al jugador.
#[derive(Clone, Copy, Debug)]
pub struct GameRules {
    pub difficulty: Difficulty,
    pub natural_regeneration: bool,
}

impl Default for GameRules {
    fn default() -> Self {
        Self {
            difficulty: Difficulty::Normal,
            natural_regeneration: true,
        }
    }
}

/// Estado del jugador y movimiento por ticks, siguiendo el orden de `Player.tick` de Java.
///
/// La posición y la velocidad se guardan en `f64` porque `player.Player` de Java
/// las declara como `double`. Las entradas, la fricción y las cajas de colisión
/// siguen siendo `f32`, igual que en el original, y se convierten en el mismo
/// punto que hace Java para no introducir redondeos distintos.
pub struct Player {
    position: DVec3,
    /// Posición al inicio del último tick, usada para interpolar la cámara como `xo/yo/zo`.
    previous_position: DVec3,
    velocity: DVec3,
    yaw_degrees: f32,
    pitch_degrees: f32,
    walking_speed: f32,
    /// Velocidad base de vuelo. Con el multiplicador en `1.0` rinde unos
    /// 7.5 bloques/s sin esprintar, un rango manejable parecido a Minecraft.
    flying_speed: f32,
    mouse_sensitivity: f32,
    /// Escala opcional de la velocidad de vuelo. `1.0` es vuelo normal; el
    /// valor original de Java era `100.0`, que volvía el vuelo incontrolable.
    boost_multiplier: f32,
    may_fly: bool,
    flight_mode: bool,
    on_ground: bool,
    sneaking: bool,
    sprinting: bool,
    last_jumping: bool,
    last_forward_input: f32,
    jump_trigger_time: u8,
    sprint_trigger_time: u8,
    sprint_trigger_registered_return: bool,
    sprint_time: u16,
    collided_horizontally: bool,
    health: f32,
    max_health: f32,
    hurt_time: u8,
    /// `Player.hurtDir` de Java. El original declara el campo y lo expone con
    /// `getHurtDir`, pero nunca lo asigna: se mantiene en `0.0` para conservar
    /// exactamente el balanceo de daño.
    hurt_dir: f32,
    invulnerable_time: u8,
    fire_ticks: u16,
    fall_distance: f32,
    /// Distancia horizontal restante hasta el siguiente paso de Java.
    next_step_distance: f32,
    step_sound_pending: bool,
    hurt_sound_pending: bool,
    walk_dist: f32,
    previous_walk_dist: f32,
    walk_anim_speed: f32,
    walk_anim_pos: f32,
    bob: f32,
    previous_bob: f32,
    tilt: f32,
    previous_tilt: f32,
    walk_anim_speed_previous: f32,
    attack_anim: f32,
    attack_anim_previous: f32,
    swinging: bool,
    swing_time: i32,
    third_person_view: u8,
    tick_count: u64,
    rules: GameRules,
    food_level: i32,
    last_food_level: i32,
    saturation_level: f32,
    exhaustion_level: f32,
    food_tick_timer: u16,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            position: DVec3::new(8.0, 2.0, 8.0),
            previous_position: DVec3::new(8.0, 2.0, 8.0),
            velocity: DVec3::ZERO,
            yaw_degrees: -90.0,
            pitch_degrees: 0.0,
            walking_speed: 0.2,
            flying_speed: 0.1,
            mouse_sensitivity: 0.5,
            boost_multiplier: 1.0,
            may_fly: true,
            flight_mode: false,
            on_ground: false,
            sneaking: false,
            sprinting: false,
            last_jumping: false,
            last_forward_input: 0.0,
            jump_trigger_time: 0,
            sprint_trigger_time: 0,
            sprint_trigger_registered_return: false,
            sprint_time: 0,
            collided_horizontally: false,
            health: 20.0,
            max_health: 20.0,
            hurt_time: 0,
            hurt_dir: 0.0,
            invulnerable_time: 0,
            fire_ticks: 0,
            fall_distance: 0.0,
            next_step_distance: 0.0,
            step_sound_pending: false,
            hurt_sound_pending: false,
            walk_dist: 0.0,
            previous_walk_dist: 0.0,
            walk_anim_speed: 0.0,
            walk_anim_pos: 0.0,
            bob: 0.0,
            previous_bob: 0.0,
            tilt: 0.0,
            previous_tilt: 0.0,
            walk_anim_speed_previous: 0.0,
            attack_anim: 0.0,
            attack_anim_previous: 0.0,
            swinging: false,
            swing_time: 0,
            third_person_view: 0,
            tick_count: 0,
            rules: GameRules::default(),
            food_level: MAX_FOOD,
            last_food_level: MAX_FOOD,
            saturation_level: START_SATURATION,
            exhaustion_level: 0.0,
            food_tick_timer: 0,
        }
    }
}

impl Player {
    /// Actualiza el giro del ratón una vez por frame, igual que el cliente Java.
    ///
    /// Se conserva para pruebas y para cualquier consumidor que todavía entregue
    /// un [`InputState`] crudo. El bucle principal usa
    /// [`Player::update_look_with_actions`] para incluir también el stick derecho.
    pub fn update_look(&mut self, input: &InputState) {
        let (mouse_dx, mouse_dy) = input.cursor_delta();
        self.update_look_with_actions(&ActionState {
            look: (mouse_dx as f32, mouse_dy as f32),
            ..ActionState::default()
        });
    }

    /// Aplica el delta de cámara ya combinado por la capa de acciones.
    ///
    /// La fórmula de sensibilidad es exactamente la de Java; los deltas del
    /// mando se convierten antes a píxeles equivalentes en [`crate::controls`].
    pub fn update_look_with_actions(&mut self, actions: &ActionState) {
        let sensitivity = 0.05 + self.mouse_sensitivity * 0.45;
        self.yaw_degrees += actions.look.0 * sensitivity;
        self.pitch_degrees = (self.pitch_degrees + actions.look.1 * sensitivity).clamp(-90.0, 90.0);
    }

    /// Avanza un tick de simulación. El cliente lo llama a 20 Hz; Java recibe `dt`
    /// pero sus ecuaciones de movimiento usan constantes por tick y no lo integran.
    ///
    /// Se respeta el orden exacto de `Player.tick`: primero temporizadores y
    /// comida, luego fluidos y, por último, movimiento, caída y agotamiento.
    ///
    /// Esta variante conserva las teclas históricas para las pruebas Java y los
    /// consumidores que no usan bindings; el bucle principal llama a
    /// [`Player::update_physics_with_actions`].
    pub fn update_physics(&mut self, input: &InputState, delta_seconds: f32, world: &VoxelWorld) {
        self.update_physics_with_actions(
            &ActionState::from_legacy_keys(input),
            delta_seconds,
            world,
        );
    }

    /// Avanza un tick de simulación usando acciones abstractas.
    ///
    /// El movimiento digital y el analógico llegan ya normalizados en
    /// `actions.forward`/`actions.strafe`; el resto de la física permanece igual
    /// que en Java y no integra `delta_seconds`.
    pub fn update_physics_with_actions(
        &mut self,
        actions: &ActionState,
        _delta_seconds: f32,
        world: &VoxelWorld,
    ) {
        self.tick_count += 1;
        self.previous_position = self.position;
        self.previous_walk_dist = self.walk_dist;
        self.previous_bob = self.bob;
        self.previous_tilt = self.tilt;
        self.walk_anim_speed_previous = self.walk_anim_speed;
        self.attack_anim_previous = self.attack_anim;
        self.update_swing_time();

        self.hurt_time = self.hurt_time.saturating_sub(1);
        self.invulnerable_time = self.invulnerable_time.saturating_sub(1);
        self.jump_trigger_time = self.jump_trigger_time.saturating_sub(1);
        self.sprint_trigger_time = self.sprint_trigger_time.saturating_sub(1);
        if self.sprint_time > 0 {
            self.sprint_time -= 1;
            if self.sprint_time == 0 {
                self.set_sprinting(false);
            }
        }

        if self.rules.difficulty == Difficulty::Peaceful
            && self.rules.natural_regeneration
            && self.is_hurt()
            && self.tick_count % 20 == 0
        {
            self.heal(1.0);
        }

        self.tick_food();

        let mut strafe = actions.strafe;
        let mut forward = actions.forward;
        if self.third_person_view == 2 {
            strafe = -strafe;
            forward = -forward;
        }
        let jumping = actions.jump;
        let sneaking = actions.sneak;
        let sprint_key = actions.sprint;

        self.sneaking = sneaking;
        self.update_sprint_state(forward, sprint_key);
        self.update_flight_toggle(jumping);

        let in_water = self.intersects_fluid(world, BlockId::Water);
        let in_lava = self.intersects_fluid(world, BlockId::Lava);

        if in_lava {
            self.fire_ticks = 300;
        }
        if self.fire_ticks > 0 {
            if in_water {
                self.fire_ticks = 0;
            } else {
                self.fire_ticks -= 1;
                if self.tick_count % 20 == 0 {
                    self.hurt(1.0);
                }
            }
        }

        let previous_position = self.position;

        if self.flight_mode {
            self.travel_flying(strafe, forward, jumping, sneaking, world);
        } else if in_water {
            if jumping {
                // Java suma el literal float `0.04f` a un campo double.
                self.velocity.y += 0.04_f32 as f64;
            }
            self.travel_in_fluid(strafe, forward, 0.04, 0.8, 0.02, world);
        } else if in_lava {
            if jumping {
                self.velocity.y += 0.04_f32 as f64;
            }
            self.travel_in_fluid(strafe, forward, 0.02, 0.5, 0.02, world);
        } else {
            if jumping && self.on_ground {
                self.jump_from_ground();
            }
            self.travel_grounded(strafe, forward, world);
        }

        self.update_fall_distance();
        self.apply_movement_exhaustion(self.position - previous_position);
        // Java actualiza la animación después de caída y agotamiento; ese
        // orden evita que el bob/tilt use el estado del tick anterior.
        self.update_animation_state(self.position - previous_position);

        self.last_jumping = jumping;
        self.last_forward_input = forward;
    }

    fn set_sprinting(&mut self, sprinting: bool) {
        self.sprinting = sprinting;
        self.sprint_time = if sprinting { SPRINT_DURATION } else { 0 };
    }

    fn update_sprint_state(&mut self, forward: f32, sprint_key: bool) {
        let enough_food = self.food_level > 6 || self.may_fly;
        let was_running = self.last_forward_input >= RUN_THRESHOLD;
        let forward_enough = forward >= RUN_THRESHOLD;
        let start_forward_press = !was_running && forward_enough;

        if self.on_ground && !self.sprinting && enough_food {
            if start_forward_press {
                if self.sprint_trigger_time == 0 {
                    self.sprint_trigger_time = INPUT_TRIGGER_WINDOW;
                    self.sprint_trigger_registered_return = false;
                } else if self.sprint_trigger_registered_return {
                    self.set_sprinting(true);
                    self.sprint_trigger_time = 0;
                    self.sprint_trigger_registered_return = false;
                }
            } else if self.sprint_trigger_time > 0 && forward == 0.0 {
                self.sprint_trigger_registered_return = true;
            }
        }

        if self.sneaking {
            self.sprint_trigger_time = 0;
            self.sprint_trigger_registered_return = false;
        }
        if sprint_key && !self.sprinting && self.on_ground && enough_food && !self.sneaking {
            self.set_sprinting(true);
        }
        if self.sprinting && (!forward_enough || !enough_food || self.sneaking) {
            self.set_sprinting(false);
        }
    }

    fn update_flight_toggle(&mut self, jumping: bool) {
        if !self.may_fly {
            self.flight_mode = false;
            return;
        }
        if !self.last_jumping && jumping {
            if self.jump_trigger_time > 0 {
                self.flight_mode = !self.flight_mode;
                self.jump_trigger_time = 0;
            } else {
                self.jump_trigger_time = 12;
            }
        }
        if self.flight_mode && self.sneaking {
            self.sneaking = false;
        }
    }

    fn travel_grounded(&mut self, mut strafe: f32, mut forward: f32, world: &VoxelWorld) {
        if self.sneaking {
            strafe *= SNEAK_SPEED;
            forward *= SNEAK_SPEED;
        }
        let slipperiness = 0.6_f32;
        let friction = if self.on_ground {
            slipperiness * 0.91
        } else {
            0.91
        };
        let acceleration = if self.on_ground {
            let f3 = 0.16277136 / (friction * friction * friction);
            self.walking_speed * if self.sprinting { 1.3 } else { 1.0 } * f3
        } else {
            0.02
        };
        self.move_relative(strafe, forward, acceleration);
        let delta = self.velocity;
        self.move_with_collisions(delta, world);
        // Java actualiza la velocidad como double con operandos float.
        self.velocity.y = (self.velocity.y - GRAVITY as f64) * DRAG as f64;
        self.velocity.x *= friction as f64;
        self.velocity.z *= friction as f64;
    }

    fn travel_flying(
        &mut self,
        strafe: f32,
        forward: f32,
        jumping: bool,
        sneaking: bool,
        world: &VoxelWorld,
    ) {
        let sprint_factor = if self.sprinting { 2.5 } else { 1.5 };
        let mut speed = self.flying_speed * sprint_factor;
        if self.boost_multiplier > 0.0 {
            speed *= self.boost_multiplier;
        }
        self.move_relative(strafe, forward, speed);
        self.velocity.y = 0.0;
        let mut vertical_speed = 0.18;
        if self.boost_multiplier > 0.0 {
            vertical_speed *= self.boost_multiplier;
        }
        if sneaking {
            self.velocity.y -= vertical_speed as f64;
        }
        if jumping {
            self.velocity.y += vertical_speed as f64;
        }
        self.move_with_collisions(self.velocity, world);
        self.velocity.x *= 0.6;
        self.velocity.z *= 0.6;
        self.velocity.y = 0.0;
        self.on_ground = true;
        self.fall_distance = 0.0;
    }

    fn travel_in_fluid(
        &mut self,
        mut strafe: f32,
        mut forward: f32,
        acceleration: f32,
        drag: f32,
        gravity: f32,
        world: &VoxelWorld,
    ) {
        if self.sneaking {
            strafe *= SNEAK_SPEED;
            forward *= SNEAK_SPEED;
        }
        self.move_relative(strafe, forward, acceleration);
        self.move_with_collisions(self.velocity, world);
        self.velocity *= drag as f64;
        self.velocity.y -= gravity as f64;
        if self.collided_horizontally {
            // Java evalúa literalmente `yd + 0.6f - y + y` antes de convertirlo a float.
            let vertical = (self.velocity.y + 0.6_f32 as f64 - self.position.y) + self.position.y;
            if self.is_free_after(
                world,
                DVec3::new(self.velocity.x, vertical, self.velocity.z),
            ) {
                // `yd = 0.3f` en Java asigna el valor float promovido a double.
                self.velocity.y = 0.3_f32 as f64;
            }
        }
    }

    fn move_relative(&mut self, mut strafe: f32, mut forward: f32, speed: f32) {
        let mut magnitude_squared = strafe * strafe + forward * forward;
        if magnitude_squared < 1.0e-4 {
            return;
        }
        // Java calcula `(float) Math.sqrt(...)`, es decir, raíz en double y luego cast.
        magnitude_squared = (magnitude_squared as f64).sqrt() as f32;
        if magnitude_squared < 1.0 {
            magnitude_squared = 1.0;
        }
        let scale = speed / magnitude_squared;
        strafe *= scale;
        forward *= scale;

        let yaw = java_to_radians(self.yaw_degrees + 90.0);
        let sin_yaw = java_sin(yaw) as f32;
        let cos_yaw = java_cos(yaw) as f32;

        // Los productos se hacen en f32 y el resultado se suma a la velocidad double.
        self.velocity.x += (strafe * cos_yaw + forward * sin_yaw) as f64;
        self.velocity.z += (strafe * sin_yaw - forward * cos_yaw) as f64;
    }

    fn jump_from_ground(&mut self) {
        // Java asigna el literal float `0.42f` a un campo double.
        self.velocity.y = 0.42_f32 as f64;
        if self.sprinting {
            let forward = self.forward_vector();
            self.velocity.x += (forward.x * 0.2_f32) as f64;
            self.velocity.z += (forward.z * 0.2_f32) as f64;
            self.add_exhaustion(EXHAUSTION_SPRINT_JUMP);
        } else {
            self.add_exhaustion(EXHAUSTION_JUMP);
        }
    }

    fn tick_food(&mut self) {
        self.last_food_level = self.food_level;
        if self.exhaustion_level > EXHAUSTION_DROP {
            self.exhaustion_level -= EXHAUSTION_DROP;
            if self.saturation_level > 0.0 {
                self.saturation_level = (self.saturation_level - 1.0).max(0.0);
            } else if self.rules.difficulty != Difficulty::Peaceful {
                self.food_level = (self.food_level - 1).max(0);
            }
        }

        if self.rules.natural_regeneration && self.food_level >= HEAL_LEVEL && self.is_hurt() {
            self.food_tick_timer += 1;
            if self.food_tick_timer >= HEALTH_TICK_COUNT {
                self.heal(1.0);
                self.add_exhaustion(EXHAUSTION_HEAL);
                self.food_tick_timer = 0;
            }
        } else if self.food_level <= 0 {
            self.food_tick_timer += 1;
            if self.food_tick_timer >= HEALTH_TICK_COUNT {
                let can_starve = self.health > 10.0
                    || self.rules.difficulty == Difficulty::Hard
                    || (self.health > 1.0 && self.rules.difficulty == Difficulty::Normal);
                if can_starve {
                    self.hurt(1.0);
                }
                self.food_tick_timer = 0;
            }
        } else {
            self.food_tick_timer = 0;
        }
    }

    fn update_fall_distance(&mut self) {
        if self.on_ground {
            if self.fall_distance > 3.0 {
                // Java resta `3.0f` en float y luego aplica Math.floor.
                self.hurt(((self.fall_distance - 3.0) as f64).floor() as f32);
            }
            self.fall_distance = 0.0;
        } else if self.velocity.y < 0.0 {
            self.fall_distance = (self.fall_distance as f64 - self.velocity.y) as f32;
        }
    }

    fn apply_movement_exhaustion(&mut self, delta: DVec3) {
        if self.flight_mode || !self.on_ground {
            return;
        }
        let horizontal_distance = (delta.x * delta.x + delta.z * delta.z).sqrt() as f32;
        let amount = if self.sprinting {
            EXHAUSTION_SPRINT
        } else {
            EXHAUSTION_WALK
        };
        self.add_exhaustion(amount * horizontal_distance);
    }

    /// Réplica de `Player.updateAnimationState(dx, dy, dz)`.
    ///
    /// `walkDist` usa el desplazamiento del tick, mientras que `bob` y `tilt`
    /// usan la velocidad restante en `xd/yd/zd`, igual que Java. Las raíces y
    /// `atan` se evalúan en `f64` y se truncan a `f32` en el mismo punto.
    ///
    /// En vuelo se anula `bob` aunque `travel_flying` marque `on_ground`: el
    /// original de Java deja que la cámara balancee al volar, pero Minecraft no
    /// aplica el balanceo de caminar durante el vuelo creativo. `walk_dist` y
    /// `walk_anim_*` sí siguen avanzando para que el modelo en tercera persona
    /// mantenga la animación de piernas si se dibuja.
    fn update_animation_state(&mut self, displacement: DVec3) {
        let horizontal =
            (displacement.x * displacement.x + displacement.z * displacement.z).sqrt() as f32;
        self.walk_dist += horizontal * 0.35;

        let mut walk_speed_target = horizontal * 4.0;
        if walk_speed_target > 1.0 {
            walk_speed_target = 1.0;
        }
        self.walk_anim_speed += (walk_speed_target - self.walk_anim_speed) * 0.4;
        if self.walk_anim_speed < 0.001 {
            self.walk_anim_speed = 0.0;
        }
        self.walk_anim_pos += self.walk_anim_speed;

        let mut target_bob =
            (self.velocity.x * self.velocity.x + self.velocity.z * self.velocity.z).sqrt() as f32;
        if target_bob > 0.1 {
            target_bob = 0.1;
        }
        let mut target_tilt = ((-self.velocity.y * 0.2_f32 as f64).atan() as f32) * 15.0;
        if self.flight_mode || !self.on_ground || self.health <= 0.0 {
            target_bob = 0.0;
        }
        if self.on_ground || self.health <= 0.0 {
            target_tilt = 0.0;
        }
        self.bob += (target_bob - self.bob) * 0.4;
        self.tilt += (target_tilt - self.tilt) * 0.8;
    }

    fn update_swing_time(&mut self) {
        if self.swinging {
            self.swing_time += 1;
            if self.swing_time >= SWING_DURATION {
                self.swing_time = 0;
                self.swinging = false;
            }
        } else {
            self.swing_time = 0;
        }
        self.attack_anim = self.swing_time as f32 / SWING_DURATION as f32;
    }

    fn add_exhaustion(&mut self, amount: f32) {
        self.exhaustion_level = (self.exhaustion_level + amount).min(MAX_SATURATION * 2.0);
    }

    fn is_hurt(&self) -> bool {
        self.health < self.max_health
    }

    fn heal(&mut self, amount: f32) {
        self.health = (self.health + amount).min(self.max_health);
    }

    fn hurt(&mut self, amount: f32) {
        if self.invulnerable_time > 0 {
            return;
        }
        self.health -= amount;
        self.hurt_time = 10;
        self.invulnerable_time = 20;
        self.hurt_sound_pending = true;
    }

    pub fn forward_vector(&self) -> Vec3 {
        // Réplica exacta de Player.getForwardVector: yaw+90, grados a radianes
        // en double y cast a float, y trigonometría double redondeada a float.
        let rad_yaw = java_to_radians(self.yaw_degrees + 90.0);
        let rad_pitch = java_to_radians(self.pitch_degrees);
        let cos_pitch = java_cos(rad_pitch) as f32;
        Vec3::new(
            (java_sin(rad_yaw) * cos_pitch as f64) as f32,
            -(java_sin(rad_pitch) as f32),
            -(java_cos(rad_yaw) * cos_pitch as f64) as f32,
        )
    }

    /// Reproduce `Player.move` de Java: colisión por ejes, agachado y escalón.
    ///
    /// Las cajas y los desplazamientos de colisión son `f32`, pero la posición,
    /// la velocidad y los desplazamientos de entrada son `f64`. Cada clip se
    /// convierte a `f32` y de vuelta a `f64` en el mismo punto que el original.
    fn move_with_collisions(&mut self, delta: DVec3, world: &VoxelWorld) {
        let mut xa = delta.x;
        let mut ya = delta.y;
        let mut za = delta.z;

        let collision_height = if self.sneaking {
            PLAYER_HEIGHT - CROUCH_OFFSET
        } else {
            PLAYER_HEIGHT
        };
        let mut bounds = self.player_bounds(collision_height);

        if self.sneaking && self.on_ground {
            let step = 0.05_f32 as f64;
            while xa != 0.0
                && self
                    .collision_boxes(world, bounds.translated(Vec3::new(xa as f32, -1.0, 0.0)))
                    .is_empty()
            {
                if xa < step && xa >= -step {
                    xa = 0.0;
                } else if xa > 0.0 {
                    xa -= step;
                } else {
                    xa += step;
                }
            }
            while za != 0.0
                && self
                    .collision_boxes(world, bounds.translated(Vec3::new(0.0, -1.0, za as f32)))
                    .is_empty()
            {
                if za < step && za >= -step {
                    za = 0.0;
                } else if za > 0.0 {
                    za -= step;
                } else {
                    za += step;
                }
            }
        }

        // Java memoriza xaOrg/zaOrg después del ajuste de agachado.
        let xa_org = xa;
        let za_org = za;
        let ya_org = ya;

        let collisions = self.collision_boxes(
            world,
            bounds.expanded(Vec3::new(xa as f32, ya as f32, za as f32)),
        );
        for obstacle in &collisions {
            ya = obstacle.clip_y(bounds, ya as f32) as f64;
        }
        bounds = bounds.translated(Vec3::new(0.0, ya as f32, 0.0));

        let mut xa_move = xa;
        for obstacle in &collisions {
            xa_move = obstacle.clip_x(bounds, xa_move as f32) as f64;
        }
        bounds = bounds.translated(Vec3::new(xa_move as f32, 0.0, 0.0));

        let mut za_move = za;
        for obstacle in &collisions {
            za_move = obstacle.clip_z(bounds, za_move as f32) as f64;
        }
        bounds = bounds.translated(Vec3::new(0.0, 0.0, za_move as f32));

        if STEP_HEIGHT > 0.0 && self.on_ground && (xa_org != xa_move || za_org != za_move) {
            let normal_x = xa_move;
            let normal_y = ya;
            let normal_z = za_move;

            xa_move = xa_org;
            ya = STEP_HEIGHT as f64;
            za_move = za_org;

            let mut step_box = self.player_bounds(collision_height);
            let step_collisions = self.collision_boxes(
                world,
                step_box.expanded(Vec3::new(xa_move as f32, ya as f32, za_move as f32)),
            );

            let mut step_y = ya;
            for obstacle in &step_collisions {
                step_y = obstacle.clip_y(step_box, step_y as f32) as f64;
            }
            step_box = step_box.translated(Vec3::new(0.0, step_y as f32, 0.0));

            let mut step_x = xa_move;
            for obstacle in &step_collisions {
                step_x = obstacle.clip_x(step_box, step_x as f32) as f64;
            }
            step_box = step_box.translated(Vec3::new(step_x as f32, 0.0, 0.0));

            let mut step_z = za_move;
            for obstacle in &step_collisions {
                step_z = obstacle.clip_z(step_box, step_z as f32) as f64;
            }
            step_box = step_box.translated(Vec3::new(0.0, 0.0, step_z as f32));

            step_y = -(STEP_HEIGHT as f64);
            for obstacle in &step_collisions {
                step_y = obstacle.clip_y(step_box, step_y as f32) as f64;
            }
            step_box = step_box.translated(Vec3::new(0.0, step_y as f32, 0.0));

            if normal_x * normal_x + normal_z * normal_z < step_x * step_x + step_z * step_z {
                xa_move = step_x;
                ya = step_y;
                za_move = step_z;
                bounds = step_box;
            } else {
                xa_move = normal_x;
                ya = normal_y;
                za_move = normal_z;
            }
        }

        self.position = DVec3::new(
            ((bounds.min.x + bounds.max.x) as f64) / 2.0,
            bounds.min.y as f64,
            ((bounds.min.z + bounds.max.z) as f64) / 2.0,
        );
        self.collided_horizontally = xa_org != xa_move || za_org != za_move;
        self.on_ground = ya_org != ya && ya_org < 0.0;
        if xa_org != xa_move {
            self.velocity.x = 0.0;
        }
        if ya_org != ya {
            self.velocity.y = 0.0;
        }
        if za_org != za_move {
            self.velocity.z = 0.0;
        }

        // Réplica del contador de pasos de `Player.move` de Java.
        if self.on_ground && !self.sneaking {
            let distance = ((self.position.x - self.previous_position.x).powi(2)
                + (self.position.z - self.previous_position.z).powi(2))
            .sqrt() as f32;
            self.next_step_distance -= distance;
            if self.next_step_distance <= 0.0 {
                let block_position = [
                    self.position.x.floor() as i32,
                    (self.position.y - 0.1).floor() as i32,
                    self.position.z.floor() as i32,
                ];
                if world.block_at(block_position) != BlockId::Air {
                    self.step_sound_pending = true;
                    self.next_step_distance = 1.5;
                }
            }
        }
    }

    fn player_bounds(&self, height: f32) -> Aabb {
        let half_width = (PLAYER_WIDTH / 2.0) as f64;
        Aabb {
            min: Vec3::new(
                (self.position.x - half_width) as f32,
                self.position.y as f32,
                (self.position.z - half_width) as f32,
            ),
            max: Vec3::new(
                (self.position.x + half_width) as f32,
                (self.position.y + height as f64) as f32,
                (self.position.z + half_width) as f32,
            ),
        }
    }

    fn collision_boxes(&self, world: &VoxelWorld, bounds: Aabb) -> Vec<Aabb> {
        let x0 = bounds.min.x.floor() as i32;
        let x1 = (bounds.max.x + 1.0).floor() as i32;
        let y0 = bounds.min.y.floor() as i32;
        let y1 = (bounds.max.y + 1.0).floor() as i32;
        let z0 = bounds.min.z.floor() as i32;
        let z1 = (bounds.max.z + 1.0).floor() as i32;
        let mut boxes = Vec::new();
        // Mismo orden que WorldManager.getCubes: x, después y, después z.
        for x in x0..x1 {
            for y in y0..y1 {
                for z in z0..z1 {
                    let block = world.block_at([x, y, z]);
                    if let Some(height) = block.collision_height() {
                        boxes.push(Aabb {
                            min: Vec3::new(x as f32, y as f32, z as f32),
                            max: Vec3::new(x as f32 + 1.0, y as f32 + height, z as f32 + 1.0),
                        });
                    }
                }
            }
        }
        boxes
    }

    fn intersects_fluid(&self, world: &VoxelWorld, fluid: BlockId) -> bool {
        let bounds = self.player_bounds(PLAYER_HEIGHT);
        let x0 = bounds.min.x.floor() as i32;
        let x1 = (bounds.max.x + 1.0).floor() as i32;
        let y0 = bounds.min.y.floor() as i32;
        let y1 = (bounds.max.y + 1.0).floor() as i32;
        let z0 = bounds.min.z.floor() as i32;
        let z1 = (bounds.max.z + 1.0).floor() as i32;
        (y0..y1).any(|y| {
            (x0..x1).any(|x| {
                (z0..z1).any(|z| {
                    // Java compara el ID exacto del fluido, no toda la familia de niveles.
                    world.block_at([x, y, z]) == fluid
                })
            })
        })
    }

    fn is_free_after(&self, world: &VoxelWorld, delta: DVec3) -> bool {
        self.collision_boxes(
            world,
            self.player_bounds(PLAYER_HEIGHT).translated(Vec3::new(
                delta.x as f32,
                delta.y as f32,
                delta.z as f32,
            )),
        )
        .is_empty()
    }

    pub fn position(&self) -> Vec3 {
        self.position.as_vec3()
    }

    /// Posición interpolada de los pies para el modelo 3D del jugador.
    pub fn render_position(&self, partial: f32) -> Vec3 {
        let partial = partial.clamp(0.0, 1.0) as f64;
        DVec3::new(
            self.previous_position.x + (self.position.x - self.previous_position.x) * partial,
            self.previous_position.y + (self.position.y - self.previous_position.y) * partial,
            self.previous_position.z + (self.position.z - self.previous_position.z) * partial,
        )
        .as_vec3()
    }

    /// Posición en doble precisión, como los campos `x/y/z` de `Player.java`.
    pub fn position_f64(&self) -> DVec3 {
        self.position
    }

    /// Devuelve la velocidad integrada del jugador en unidades por tick.
    pub fn velocity(&self) -> Vec3 {
        self.velocity.as_vec3()
    }

    /// Velocidad en doble precisión, como los campos `xd/yd/zd` de `Player.java`.
    pub fn velocity_f64(&self) -> DVec3 {
        self.velocity
    }

    /// Indica si el último desplazamiento terminó apoyado sobre un bloque.
    pub fn is_on_ground(&self) -> bool {
        self.on_ground
    }

    /// Consume el evento de paso generado por el último tick.
    pub fn take_step_sound(&mut self) -> bool {
        std::mem::take(&mut self.step_sound_pending)
    }

    /// Consume el evento de daño generado por el último tick.
    pub fn take_hurt_sound(&mut self) -> bool {
        std::mem::take(&mut self.hurt_sound_pending)
    }

    /// Indica si está activo el vuelo permitido por las capacidades Java.
    pub fn is_flying(&self) -> bool {
        self.flight_mode
    }

    /// Vista Java: 0 primera persona, 1 tercera persona trasera, 2 frontal.
    pub fn third_person_view(&self) -> u8 {
        self.third_person_view
    }

    pub fn cycle_third_person_view(&mut self) {
        self.third_person_view = (self.third_person_view + 1) % 3;
    }

    pub fn yaw_degrees(&self) -> f32 {
        self.yaw_degrees
    }

    pub fn pitch_degrees(&self) -> f32 {
        self.pitch_degrees
    }

    pub fn is_sneaking(&self) -> bool {
        self.sneaking
    }

    pub fn is_sprinting(&self) -> bool {
        self.sprinting
    }

    pub fn walk_anim_speed(&self, partial: f32) -> f32 {
        self.walk_anim_speed_previous
            + (self.walk_anim_speed - self.walk_anim_speed_previous) * partial
    }

    pub fn walk_anim_time(&self, partial: f32) -> f32 {
        self.walk_anim_pos - self.walk_anim_speed * (1.0 - partial)
    }

    pub fn attack_anim(&self, partial: f32) -> f32 {
        let mut delta = self.attack_anim - self.attack_anim_previous;
        if delta < 0.0 {
            delta += 1.0;
        }
        self.attack_anim_previous + delta * partial
    }

    /// Starts the 12-tick Java arm swing used by the player model.
    pub fn swing(&mut self) {
        if !self.swinging || self.swing_time >= SWING_DURATION / 2 || self.swing_time < 0 {
            self.swing_time = -1;
            self.swinging = true;
        }
    }

    /// Devuelve la salud actual del jugador.
    pub fn health(&self) -> f32 {
        self.health
    }

    /// Devuelve la comida actual (0–20 en supervivencia normal).
    pub fn food_level(&self) -> i32 {
        self.food_level
    }

    /// Devuelve la saturación que se consume antes que la comida.
    pub fn saturation_level(&self) -> f32 {
        self.saturation_level
    }

    /// Devuelve el agotamiento acumulado antes de su siguiente conversión.
    pub fn exhaustion_level(&self) -> f32 {
        self.exhaustion_level
    }

    /// Cambia las reglas de supervivencia que se consultan en los siguientes ticks.
    pub fn set_game_rules(&mut self, rules: GameRules) {
        self.rules = rules;
    }

    /// Aplica comida y saturación con las mismas cotas que `FoodData.eat`.
    pub fn eat(&mut self, food: i32, saturation_modifier: f32) {
        self.food_level = (self.food_level + food).min(MAX_FOOD);
        self.saturation_level = (self.saturation_level + food as f32 * saturation_modifier * 2.0)
            .min(self.food_level as f32);
    }

    /// FOV objetivo de `Player.getTargetFovDegrees(baseFov)`.
    ///
    /// Java parte del FOV configurado (75° por defecto), multiplica por `1.1`
    /// al volar y por `1.15` al esprintar, en ese orden y en `f32`.
    pub fn target_fov_degrees(&self, base_fov: f32) -> f32 {
        let mut modifier = 1.0_f32;
        if self.flight_mode {
            modifier *= 1.1;
        }
        if self.sprinting {
            modifier *= 1.15;
        }
        base_fov * modifier
    }

    /// Cámara en la posición actual, sin interpolación entre ticks.
    pub fn camera(&self) -> Camera {
        self.camera_interpolated(1.0)
    }

    /// Cámara interpolada entre la posición del tick anterior y la actual.
    ///
    /// `partial` es la fracción de tick pendiente (`unprocessed / MS_PER_TICK`),
    /// igual que el `partialTick` que Java pasa a `getCameraPos`.
    pub fn camera_interpolated(&self, partial: f32) -> Camera {
        self.camera_interpolated_with_fov(partial, Camera::DEFAULT_FOV_DEGREES)
    }

    /// Cámara interpolada con el `currentFov` que mantiene el bucle principal.
    ///
    /// `vertical_fov_degrees` corresponde a `Odeug.currentFov`, que se interpola
    /// por frame hacia [`Player::target_fov_degrees`]. Los efectos de cámara se
    /// calculan con el mismo `partial` que la posición, como en Java.
    pub fn camera_interpolated_with_fov(&self, partial: f32, vertical_fov_degrees: f32) -> Camera {
        let partial64 = partial as f64;
        let lerp = |start: f64, end: f64| (start + (end - start) * partial64) as f32;
        let render_x = lerp(self.previous_position.x, self.position.x);
        let render_y = lerp(self.previous_position.y, self.position.y);
        let render_z = lerp(self.previous_position.z, self.position.z);
        let eye_offset = EYE_HEIGHT - if self.sneaking { CROUCH_OFFSET } else { 0.0 };
        let walk_dist =
            self.previous_walk_dist + (self.walk_dist - self.previous_walk_dist) * partial;
        let bob = self.previous_bob + (self.bob - self.previous_bob) * partial;
        let tilt = self.previous_tilt + (self.tilt - self.previous_tilt) * partial;
        // Java suma la altura de los ojos en float, no en double.
        Camera::with_fov_degrees(
            Vec3::new(render_x, render_y + eye_offset, render_z),
            self.yaw_degrees,
            self.pitch_degrees,
            vertical_fov_degrees,
        )
        .with_effects(CameraEffects {
            hurt_time: self.hurt_time as f32 - partial,
            hurt_dir: self.hurt_dir,
            walk_dist,
            bob,
            tilt,
        })
    }

    pub fn set_position(&mut self, position: Vec3) {
        self.position = position.as_dvec3();
        self.previous_position = self.position;
        self.velocity = DVec3::ZERO;
    }

    /// Corrige la posición vertical sobre un plano sin voxeles, estableciendo
    /// `on_ground` cuando el jugador toca la superficie. No reinicia la
    /// velocidad, por lo que el salto sigue funcionando.
    pub fn snap_to_plane(&mut self, plane_height: f32) {
        if self.position.y <= plane_height as f64 {
            self.position.y = plane_height as f64;
            self.previous_position.y = self.position.y;
            self.velocity.y = 0.0;
            self.on_ground = true;
        }
    }

    /// Fija los ángulos de vista como `Player.setLookAngles` de Java.
    pub fn set_look_angles(&mut self, yaw_degrees: f32, pitch_degrees: f32) {
        self.yaw_degrees = yaw_degrees;
        self.pitch_degrees = pitch_degrees.clamp(-90.0, 90.0);
    }

    /// Fija el multiplicador de vuelo como `Player.setBoostMultiplier` de Java.
    pub fn set_boost_multiplier(&mut self, multiplier: f32) {
        self.boost_multiplier = multiplier;
    }

    /// Devuelve el multiplicador de vuelo actual.
    pub fn boost_multiplier(&self) -> f32 {
        self.boost_multiplier
    }

    pub fn set_mouse_sensitivity(&mut self, sensitivity: f32) {
        self.mouse_sensitivity = sensitivity.clamp(0.0, 1.0);
    }

    /// Devuelve la sensibilidad actual del ratón.
    pub fn mouse_sensitivity(&self) -> f32 {
        self.mouse_sensitivity
    }
}

/// `Math.toRadians` de Java: división y multiplicación en double, cast a float.
fn java_to_radians(degrees: f32) -> f32 {
    (degrees as f64 / 180.0 * std::f64::consts::PI) as f32
}

/// `Math.sin` de Java: recibe un float promovido a double y devuelve double.
fn java_sin(value: f32) -> f64 {
    (value as f64).sin()
}

/// `Math.cos` de Java: recibe un float promovido a double y devuelve double.
fn java_cos(value: f32) -> f64 {
    (value as f64).cos()
}

#[derive(Clone, Copy)]
struct Aabb {
    min: Vec3,
    max: Vec3,
}

impl Aabb {
    fn translated(self, delta: Vec3) -> Self {
        Self {
            min: self.min + delta,
            max: self.max + delta,
        }
    }

    fn expanded(self, delta: Vec3) -> Self {
        let mut result = self;
        if delta.x < 0.0 {
            result.min.x += delta.x;
        } else if delta.x > 0.0 {
            result.max.x += delta.x;
        }
        if delta.y < 0.0 {
            result.min.y += delta.y;
        } else if delta.y > 0.0 {
            result.max.y += delta.y;
        }
        if delta.z < 0.0 {
            result.min.z += delta.z;
        } else if delta.z > 0.0 {
            result.max.z += delta.z;
        }
        result
    }

    fn clip_x(self, moving: Self, mut amount: f32) -> f32 {
        if moving.max.y <= self.min.y
            || moving.min.y >= self.max.y
            || moving.max.z <= self.min.z
            || moving.min.z >= self.max.z
        {
            return amount;
        }
        if amount > 0.0 && moving.max.x <= self.min.x {
            amount = amount.min(self.min.x - moving.max.x);
        } else if amount < 0.0 && moving.min.x >= self.max.x {
            amount = amount.max(self.max.x - moving.min.x);
        }
        amount
    }

    fn clip_y(self, moving: Self, mut amount: f32) -> f32 {
        if moving.max.x <= self.min.x
            || moving.min.x >= self.max.x
            || moving.max.z <= self.min.z
            || moving.min.z >= self.max.z
        {
            return amount;
        }
        if amount > 0.0 && moving.max.y <= self.min.y {
            amount = amount.min(self.min.y - moving.max.y);
        } else if amount < 0.0 && moving.min.y >= self.max.y {
            amount = amount.max(self.max.y - moving.min.y);
        }
        amount
    }

    fn clip_z(self, moving: Self, mut amount: f32) -> f32 {
        if moving.max.x <= self.min.x
            || moving.min.x >= self.max.x
            || moving.max.y <= self.min.y
            || moving.min.y >= self.max.y
        {
            return amount;
        }
        if amount > 0.0 && moving.max.z <= self.min.z {
            amount = amount.min(self.min.z - moving.max.z);
        } else if amount < 0.0 && moving.min.z >= self.max.z {
            amount = amount.max(self.max.z - moving.min.z);
        }
        amount
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_falls_and_settles_on_flat_ground() {
        let world = VoxelWorld::flat(1);
        let mut player = Player::default();
        player.set_position(Vec3::new(8.0, 3.0, 8.0));
        let input = InputState::default();

        for _ in 0..40 {
            player.update_physics(&input, 0.05, &world);
        }

        assert!(player.is_on_ground());
        assert!((player.position().y - 2.0).abs() < 1.0e-5);
        assert!((player.velocity().y + 0.0784).abs() < 1.0e-5);
    }

    #[test]
    fn snow_layer_uses_java_collision_height() {
        let mut world = VoxelWorld::flat(1);
        assert!(world.edit_block([8, 2, 8], BlockId::SnowLayer));
        let mut player = Player::default();
        player.set_position(Vec3::new(8.0, 3.0, 8.0));
        let input = InputState::default();

        for _ in 0..40 {
            player.update_physics(&input, 0.05, &world);
        }

        assert!(player.is_on_ground());
        assert!((player.position().y - 2.125).abs() < 1.0e-5);
    }

    #[test]
    fn sprint_double_tap_requires_release_between_forward_presses() {
        let mut player = Player::default();
        player.on_ground = true;

        player.update_sprint_state(1.0, false);
        assert!(!player.sprinting);
        player.update_sprint_state(0.0, false);
        player.update_sprint_state(1.0, false);

        assert!(player.sprinting);
        player.update_sprint_state(0.0, false);
        assert!(!player.sprinting);
    }

    #[test]
    fn sprint_requires_food_like_java_when_flying_is_disabled() {
        let mut player = Player::default();
        player.may_fly = false;
        player.food_level = 6;
        player.on_ground = true;

        player.update_sprint_state(1.0, true);
        assert!(!player.sprinting);

        player.food_level = 7;
        player.update_sprint_state(1.0, true);
        assert!(player.sprinting);
    }

    #[test]
    fn flight_toggle_uses_two_jump_edges_within_the_window() {
        let mut player = Player::default();

        player.update_flight_toggle(true);
        assert!(!player.is_flying());
        player.last_jumping = false;
        player.update_flight_toggle(true);

        assert!(player.is_flying());
        player.sneaking = true;
        player.update_flight_toggle(false);
        assert!(!player.sneaking);
    }

    #[test]
    fn flying_suppresses_view_bob_but_keeps_limb_animation() {
        let world = VoxelWorld::flat(1);
        let mut player = Player::default();
        player.set_position(Vec3::new(8.0, 3.0, 8.0));
        player.flight_mode = true;

        let mut input = InputState::default();
        input.set_key_down(glfw::Key::W, true);
        for _ in 0..40 {
            player.update_physics(&input, 0.05, &world);
        }

        // La cámara no debe balancearse como al caminar (Minecraft no aplica
        // view bobbing en vuelo), pero el estado de animación de piernas sigue
        // avanzando con el desplazamiento horizontal.
        assert_eq!(player.bob, 0.0);
        assert!(player.walk_dist > 0.0);
        assert!(player.walk_anim_speed > 0.0);
    }

    #[test]
    fn jump_uses_the_float_literal_like_java() {
        let mut player = Player::default();
        player.sprinting = false;
        player.jump_from_ground();
        assert_eq!(player.velocity.y, 0.42_f32 as f64);
    }

    #[test]
    fn horizontal_motion_matches_java_yaw_convention() {
        let mut player = Player::default();
        player.yaw_degrees = -90.0;
        player.walking_speed = 0.2;
        player.on_ground = true;
        player.sprinting = false;

        // Un tick con W pulsado: yaw -90 implica avanzar hacia -Z.
        player.travel_grounded(0.0, 1.0, &VoxelWorld::flat(0));

        assert_eq!(player.velocity.x, 0.0);
        assert!(player.velocity.z < 0.0);
        assert!(player.velocity.z > -0.2);
    }

    #[test]
    fn camera_forward_matches_java_forward_vector() {
        let mut player = Player::default();
        for (yaw, pitch) in [
            (-90.0, 0.0),
            (0.0, 0.0),
            (33.5, 12.5),
            (135.0, -45.0),
            (-180.0, 89.9),
        ] {
            player.set_look_angles(yaw, pitch);
            let expected = player.forward_vector();
            let actual = player.camera().forward();
            assert!(
                (actual - expected).length() < 1.0e-6,
                "yaw {yaw} pitch {pitch}: {actual:?} != {expected:?}"
            );
        }
    }

    #[test]
    fn exhaustion_consumes_saturation_only_after_strict_threshold() {
        let mut player = Player::default();
        player.exhaustion_level = 4.0;
        player.tick_food();
        assert_eq!(player.exhaustion_level(), 4.0);
        assert_eq!(player.saturation_level(), START_SATURATION);

        player.exhaustion_level = 4.01;
        player.tick_food();
        assert!((player.exhaustion_level() - 0.01).abs() < 1.0e-5);
        assert_eq!(player.saturation_level(), START_SATURATION - 1.0);
        assert_eq!(player.food_level(), MAX_FOOD);
    }

    #[test]
    fn natural_regeneration_heals_and_adds_exhaustion_after_eighty_ticks() {
        let mut player = Player::default();
        player.health = 19.0;
        for _ in 0..HEALTH_TICK_COUNT {
            player.tick_food();
        }

        assert_eq!(player.health(), 20.0);
        assert_eq!(player.exhaustion_level(), EXHAUSTION_HEAL);
    }

    #[test]
    fn starvation_keeps_javas_health_threshold_even_on_peaceful() {
        let mut player = Player::default();
        player.set_game_rules(GameRules {
            difficulty: Difficulty::Peaceful,
            natural_regeneration: false,
        });
        player.food_level = 0;
        player.saturation_level = 0.0;
        for _ in 0..HEALTH_TICK_COUNT {
            player.tick_food();
        }

        // El código Java permite el daño en cualquier dificultad si health > 10.
        assert_eq!(player.health(), 19.0);
        assert_eq!(player.food_level(), 0);
    }

    #[test]
    fn lava_ignites_and_water_extinguishes_before_damage() {
        let mut world = VoxelWorld::flat(1);
        assert!(world.edit_block([8, 2, 8], BlockId::Lava));
        let mut player = Player::default();
        let input = InputState::default();
        player.update_physics(&input, 0.05, &world);
        assert_eq!(player.fire_ticks, 299);

        assert!(world.edit_block([8, 2, 8], BlockId::Water));
        player.update_physics(&input, 0.05, &world);
        assert_eq!(player.fire_ticks, 0);
        assert_eq!(player.health(), 20.0);
    }
}
