use std::collections::HashSet;

use super::{block::BlockId, voxel_world::VoxelWorld};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum FluidType {
    Water,
    Lava,
}

impl FluidType {
    const fn tick_rate(self) -> i64 {
        match self {
            Self::Water => 5,
            Self::Lava => 30,
        }
    }

    const fn drop_off(self) -> i32 {
        match self {
            Self::Water => 1,
            Self::Lava => 2,
        }
    }

    const fn is_block(self, block: BlockId) -> bool {
        match self {
            Self::Water => block.is_water(),
            Self::Lava => block.is_lava(),
        }
    }

    const fn source(self) -> BlockId {
        match self {
            Self::Water => BlockId::Water,
            Self::Lava => BlockId::Lava,
        }
    }

    fn block_at_level(self, level: i32) -> BlockId {
        if level <= 0 {
            return self.source();
        }
        if level >= 8 {
            return match self {
                Self::Water => BlockId::WaterLevel8,
                Self::Lava => BlockId::LavaLevel8,
            };
        }
        let raw = match self {
            Self::Water => 6 + level as u8,
            Self::Lava => 16 + level as u8,
        };
        BlockId::from_raw(raw).unwrap_or_else(|| self.source())
    }
}

#[derive(Clone, Copy, Debug)]
struct ScheduledTick {
    position: [i32; 3],
    target_tick: i64,
    fluid: FluidType,
}

/// Simulación Java de fluidos con ticks diferidos y ordenados por tiempo objetivo.
#[derive(Default)]
pub struct FluidSimulation {
    queue: Vec<ScheduledTick>,
    scheduled: HashSet<([i32; 3], FluidType)>,
    tick_counter: i64,
    internal_update: bool,
}

impl FluidSimulation {
    /// Programa un cambio externo de bloque y ejecuta la interacción lava/agua inmediata.
    pub fn on_block_update(&mut self, world: &mut VoxelWorld, position: [i32; 3]) -> Vec<[i32; 3]> {
        if self.internal_update {
            return Vec::new();
        }
        let block = world.block_at(position);
        let mut changed = Vec::new();
        self.update_liquid(world, position, &mut changed);
        if let Some(fluid) = fluid_type(block) {
            self.schedule_tick(position, fluid, fluid.tick_rate());
        }
        self.schedule_neighbors(world, position);
        changed
    }

    /// Avanza un tick Java y devuelve las celdas que cambiaron durante la simulación.
    pub fn tick(&mut self, world: &mut VoxelWorld) -> Vec<[i32; 3]> {
        self.tick_counter = self.tick_counter.wrapping_add(1);
        let mut changed = Vec::new();
        while self
            .queue
            .first()
            .is_some_and(|tick| tick.target_tick <= self.tick_counter)
        {
            let tick = self.pop_tick();
            self.scheduled.remove(&(tick.position, tick.fluid));
            self.main_tick(world, tick, &mut changed);
        }
        changed
    }

    fn update_liquid(
        &mut self,
        world: &mut VoxelWorld,
        position: [i32; 3],
        changed: &mut Vec<[i32; 3]>,
    ) {
        if !world.block_at(position).is_lava() {
            return;
        }
        let [x, y, z] = position;
        let touches_water = [
            [x, y, z - 1],
            [x, y, z + 1],
            [x - 1, y, z],
            [x + 1, y, z],
            [x, y + 1, z],
        ]
        .into_iter()
        .any(|neighbor| world.block_at(neighbor).is_water());
        if !touches_water {
            return;
        }

        let depth = fluid_depth(world.block_at(position));
        self.internal_update = true;
        if depth == Some(0) {
            self.set_block(world, position, BlockId::Obsidian, changed);
        } else if depth.is_some_and(|level| level <= 4) {
            self.set_block(world, position, BlockId::Cobblestone, changed);
        }
        fizz(position);
        self.internal_update = false;
    }

    fn main_tick(
        &mut self,
        world: &mut VoxelWorld,
        tick: ScheduledTick,
        changed: &mut Vec<[i32; 3]>,
    ) {
        let position = tick.position;
        let fluid = tick.fluid;
        let Some(mut depth) = fluid_depth(world.block_at(position)) else {
            return;
        };
        let drop_off = fluid.drop_off();
        let tick_delay = fluid.tick_rate();

        if depth > 0 {
            let [x, y, z] = position;
            let mut source_count = 0;
            let mut highest = -100;
            for neighbor in [[x - 1, y, z], [x + 1, y, z], [x, y, z - 1], [x, y, z + 1]] {
                highest = self.get_highest(world, neighbor, highest, &mut source_count);
            }
            let mut new_depth = highest + drop_off;
            if new_depth >= 8 || highest < 0 {
                new_depth = -1;
            }

            if let Some(above_depth) = fluid_depth(world.block_at([x, y + 1, z])) {
                new_depth = if above_depth >= 8 {
                    above_depth
                } else {
                    above_depth + 8
                };
            }

            if source_count >= 2 && fluid == FluidType::Water {
                let below = world.block_at([x, y - 1, z]);
                if is_fluid_solid(below) || fluid_depth(below) == Some(0) {
                    new_depth = 0;
                }
            }

            if new_depth != depth {
                depth = new_depth;
                if depth < 0 {
                    self.internal_update = true;
                    self.set_block(world, position, BlockId::Air, changed);
                    self.internal_update = false;
                } else {
                    self.internal_update = true;
                    self.set_block(world, position, fluid.block_at_level(depth), changed);
                    self.internal_update = false;
                    self.schedule_tick(position, fluid, tick_delay);
                    self.schedule_neighbors(world, position);
                }
            }
        }

        if depth < 0 {
            return;
        }

        let [x, y, z] = position;
        let below = [x, y - 1, z];
        if can_spread_to(world.block_at(below), fluid) {
            if fluid == FluidType::Lava && world.block_at(below).is_water() {
                self.internal_update = true;
                self.set_block(world, below, BlockId::Stone, changed);
                self.internal_update = false;
                fizz(below);
                return;
            }
            let level = if depth >= 8 { depth } else { depth + 8 };
            self.try_spread_to(world, below, fluid, level, changed);
        } else if depth >= 0 && (depth == 0 || is_water_blocking(world.block_at(below), fluid)) {
            let directions = self.get_spread(world, position, fluid);
            let neighbor_level = if depth >= 8 { 1 } else { depth + drop_off };
            if neighbor_level < 8 {
                for (direction_index, direction) in HORIZONTAL_DIRECTIONS.into_iter().enumerate() {
                    if directions[direction_index] {
                        self.try_spread_to(
                            world,
                            [x + direction[0], y, z + direction[1]],
                            fluid,
                            neighbor_level,
                            changed,
                        );
                    }
                }
            }
        }
    }

    fn get_highest(
        &self,
        world: &VoxelWorld,
        position: [i32; 3],
        current: i32,
        source_count: &mut i32,
    ) -> i32 {
        let Some(mut depth) = fluid_depth(world.block_at(position)) else {
            return current;
        };
        if depth == 0 {
            *source_count += 1;
        }
        if depth >= 8 {
            depth = 0;
        }
        if current < 0 || depth < current {
            depth
        } else {
            current
        }
    }

    fn try_spread_to(
        &mut self,
        world: &mut VoxelWorld,
        position: [i32; 3],
        fluid: FluidType,
        level: i32,
        changed: &mut Vec<[i32; 3]>,
    ) {
        if can_spread_to(world.block_at(position), fluid) {
            self.internal_update = true;
            self.set_block(world, position, fluid.block_at_level(level), changed);
            self.internal_update = false;
            self.schedule_tick(position, fluid, fluid.tick_rate());
        }
    }

    fn get_spread(&self, world: &VoxelWorld, position: [i32; 3], fluid: FluidType) -> [bool; 4] {
        let [x, y, z] = position;
        let mut distances = [1000; 4];
        for (index, direction) in HORIZONTAL_DIRECTIONS.into_iter().enumerate() {
            let neighbor = [x + direction[0], y, z + direction[1]];
            let block = world.block_at(neighbor);
            if is_water_blocking(block, fluid) || is_same_material_source(block, fluid) {
                continue;
            }
            if !is_water_blocking(world.block_at([neighbor[0], y - 1, neighbor[2]]), fluid) {
                distances[index] = 0;
            } else {
                distances[index] = self.get_slope_distance(world, neighbor, 1, index, fluid);
            }
        }
        let lowest = *distances
            .iter()
            .min()
            .expect("siempre hay cuatro direcciones");
        distances.map(|distance| distance == lowest)
    }

    fn get_slope_distance(
        &self,
        world: &VoxelWorld,
        position: [i32; 3],
        pass: i32,
        from_direction: usize,
        fluid: FluidType,
    ) -> i32 {
        if pass >= 4 {
            return 1000;
        }
        let [x, y, z] = position;
        let mut lowest = 1000;
        for (direction_index, direction) in HORIZONTAL_DIRECTIONS.into_iter().enumerate() {
            if (direction_index == 0 && from_direction == 1)
                || (direction_index == 1 && from_direction == 0)
                || (direction_index == 2 && from_direction == 3)
                || (direction_index == 3 && from_direction == 2)
            {
                continue;
            }
            let neighbor = [x + direction[0], y, z + direction[1]];
            let block = world.block_at(neighbor);
            if is_water_blocking(block, fluid) || is_same_material_source(block, fluid) {
                continue;
            }
            if !is_water_blocking(world.block_at([neighbor[0], y - 1, neighbor[2]]), fluid) {
                return pass;
            }
            lowest = lowest.min(self.get_slope_distance(
                world,
                neighbor,
                pass + 1,
                direction_index,
                fluid,
            ));
        }
        lowest
    }

    fn schedule_neighbors(&mut self, world: &VoxelWorld, position: [i32; 3]) {
        let [x, y, z] = position;
        for direction in HORIZONTAL_DIRECTIONS {
            self.schedule_neighbor(world, [x + direction[0], y, z + direction[1]]);
        }
        self.schedule_neighbor(world, [x, y - 1, z]);
        self.schedule_neighbor(world, [x, y + 1, z]);
    }

    fn schedule_neighbor(&mut self, world: &VoxelWorld, position: [i32; 3]) {
        if let Some(fluid) = fluid_type(world.block_at(position)) {
            self.schedule_tick(position, fluid, fluid.tick_rate());
        }
    }

    fn schedule_tick(&mut self, position: [i32; 3], fluid: FluidType, delay: i64) {
        if !self.scheduled.insert((position, fluid)) {
            return;
        }
        self.push_tick(ScheduledTick {
            position,
            target_tick: self.tick_counter.wrapping_add(delay),
            fluid,
        });
    }

    // Java PriorityQueue ordering compares only targetTick. These operations preserve
    // its sift-up/sift-down tie behavior instead of making equal ticks artificially stable.
    fn push_tick(&mut self, tick: ScheduledTick) {
        let mut index = self.queue.len();
        self.queue.push(tick);
        while index > 0 {
            let parent = (index - 1) >> 1;
            if tick.target_tick >= self.queue[parent].target_tick {
                break;
            }
            self.queue[index] = self.queue[parent];
            index = parent;
        }
        self.queue[index] = tick;
    }

    fn pop_tick(&mut self) -> ScheduledTick {
        let result = self.queue[0];
        let Some(last) = self.queue.pop() else {
            unreachable!("la cola se consultó no vacía");
        };
        if !self.queue.is_empty() {
            let mut index = 0;
            let half = self.queue.len() >> 1;
            while index < half {
                let mut child = (index << 1) + 1;
                let right = child + 1;
                if right < self.queue.len()
                    && self.queue[child].target_tick > self.queue[right].target_tick
                {
                    child = right;
                }
                if last.target_tick <= self.queue[child].target_tick {
                    break;
                }
                self.queue[index] = self.queue[child];
                index = child;
            }
            self.queue[index] = last;
        }
        result
    }

    fn set_block(
        &mut self,
        world: &mut VoxelWorld,
        position: [i32; 3],
        block: BlockId,
        changed: &mut Vec<[i32; 3]>,
    ) {
        if world.edit_block(position, block) && !changed.contains(&position) {
            changed.push(position);
        }
    }
}

fn fluid_type(block: BlockId) -> Option<FluidType> {
    if block.is_water() {
        Some(FluidType::Water)
    } else if block.is_lava() {
        Some(FluidType::Lava)
    } else {
        None
    }
}

fn fluid_depth(block: BlockId) -> Option<i32> {
    block.fluid_level().map(i32::from)
}

fn is_fluid_solid(block: BlockId) -> bool {
    block != BlockId::Air && block != BlockId::SnowLayer && !block.is_fluid()
}

fn is_water_blocking(block: BlockId, fluid: FluidType) -> bool {
    if block == BlockId::Air || block == BlockId::SnowLayer || fluid.is_block(block) {
        return false;
    }
    true
}

fn can_spread_to(block: BlockId, fluid: FluidType) -> bool {
    if fluid.is_block(block) {
        return false;
    }
    !is_water_blocking(block, fluid)
}

fn is_same_material_source(block: BlockId, fluid: FluidType) -> bool {
    block == fluid.source()
}

fn fizz(position: [i32; 3]) {
    println!("FIZZ at {},{},{}", position[0], position[1], position[2]);
}

const HORIZONTAL_DIRECTIONS: [[i32; 2]; 4] = [[-1, 0], [1, 0], [0, -1], [0, 1]];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_flows_down_on_its_fifth_water_tick() {
        let mut world = VoxelWorld::flat(1);
        assert!(world.edit_block([8, 3, 8], BlockId::Water));
        let mut fluids = FluidSimulation::default();
        fluids.on_block_update(&mut world, [8, 3, 8]);

        for _ in 0..4 {
            fluids.tick(&mut world);
            assert_eq!(world.block_at([8, 2, 8]), BlockId::Air);
        }
        fluids.tick(&mut world);

        assert_eq!(world.block_at([8, 2, 8]), BlockId::WaterLevel8);
    }

    #[test]
    fn blocked_water_source_spreads_to_all_equally_short_sides() {
        let mut world = VoxelWorld::flat(1);
        assert!(world.edit_block([8, 2, 8], BlockId::Stone));
        assert!(world.edit_block([8, 3, 8], BlockId::Water));
        let mut fluids = FluidSimulation::default();
        fluids.on_block_update(&mut world, [8, 3, 8]);
        for _ in 0..5 {
            fluids.tick(&mut world);
        }

        for neighbor in [[7, 3, 8], [9, 3, 8], [8, 3, 7], [8, 3, 9]] {
            assert_eq!(world.block_at(neighbor), BlockId::WaterLevel1);
        }
    }

    #[test]
    fn lava_source_touching_water_becomes_obsidian_immediately() {
        let mut world = VoxelWorld::flat(1);
        assert!(world.edit_block([8, 3, 8], BlockId::Water));
        assert!(world.edit_block([9, 3, 8], BlockId::Lava));
        let mut fluids = FluidSimulation::default();

        let changed = fluids.on_block_update(&mut world, [9, 3, 8]);

        assert_eq!(world.block_at([9, 3, 8]), BlockId::Obsidian);
        assert_eq!(changed, vec![[9, 3, 8]]);
    }
}
