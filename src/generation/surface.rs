//! Port de `world.generation.procedural.SurfaceRuleResolver` y `BiomeSurfaceRule`.

pub const BLOCK_AIR: u8 = 0;
pub const BLOCK_GRASS: u8 = 1;
pub const BLOCK_DIRT: u8 = 2;
pub const BLOCK_STONE: u8 = 3;
pub const BLOCK_ROCK: u8 = 4;
pub const BLOCK_WATER: u8 = 6;
pub const BLOCK_LAVA: u8 = 16;
pub const BLOCK_COBBLESTONE: u8 = 27;
pub const BLOCK_SAND: u8 = 28;
pub const BLOCK_SANDSTONE: u8 = 30;
pub const BLOCK_GRAVEL: u8 = 31;
pub const BLOCK_CLAY: u8 = 32;
pub const BLOCK_SNOWBLOCK: u8 = 33;
pub const BLOCK_SNOW: u8 = 34;
pub const BLOCK_ICE: u8 = 35;
pub const BLOCK_SNOW_LAYER: u8 = 38;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BiomeSurfaceRule {
    pub biome_id: String,
    pub top_block: u8,
    pub filler_block: u8,
    pub deep_block: u8,
    pub filler_depth: i32,
    pub cover_block: u8,
    pub allow_trees: bool,
    pub allow_structures: bool,
}

/// `SurfaceRuleResolver.ColumnContext`.
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnContext {
    pub biome_id: String,
    pub land: bool,
    pub frozen_water: bool,
    pub volcanic_zone: bool,
    pub is_sandy_coast: bool,
    pub is_gravel_flat: bool,
    pub is_clay_basin: bool,
    pub temperature: f64,
    pub humidity: f64,
    pub slope: f64,
    pub surface_noise: f64,
}

/// `SurfaceRuleResolver.ResolvedSurfaceColumn`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedSurfaceColumn {
    pub top_block: u8,
    pub filler_block: u8,
    pub deep_block: u8,
    pub filler_depth: i32,
    pub cover_block: u8,
    pub liquid_block: u8,
    pub allow_trees: bool,
    pub allow_structures: bool,
    pub underwater: bool,
}

#[derive(Debug, Clone)]
pub struct SurfaceRuleResolver {
    base_rules: Vec<BiomeSurfaceRule>,
}

impl Default for SurfaceRuleResolver {
    fn default() -> Self {
        Self::new()
    }
}

impl SurfaceRuleResolver {
    pub fn new() -> Self {
        let rule = |biome_id: &str,
                    top_block,
                    filler_block,
                    deep_block,
                    filler_depth,
                    cover_block,
                    allow_trees,
                    allow_structures| BiomeSurfaceRule {
            biome_id: biome_id.to_string(),
            top_block,
            filler_block,
            deep_block,
            filler_depth,
            cover_block,
            allow_trees,
            allow_structures,
        };
        Self {
            base_rules: vec![
                rule(
                    "plains",
                    BLOCK_GRASS,
                    BLOCK_DIRT,
                    BLOCK_STONE,
                    3,
                    BLOCK_AIR,
                    false,
                    true,
                ),
                rule(
                    "forest",
                    BLOCK_GRASS,
                    BLOCK_DIRT,
                    BLOCK_STONE,
                    4,
                    BLOCK_AIR,
                    true,
                    true,
                ),
                rule(
                    "desert",
                    BLOCK_SAND,
                    BLOCK_SANDSTONE,
                    BLOCK_STONE,
                    4,
                    BLOCK_AIR,
                    false,
                    true,
                ),
                rule(
                    "snowy_forest",
                    BLOCK_SNOW,
                    BLOCK_DIRT,
                    BLOCK_STONE,
                    4,
                    BLOCK_SNOW_LAYER,
                    true,
                    true,
                ),
                rule(
                    "snowy_tundra",
                    BLOCK_SNOWBLOCK,
                    BLOCK_SNOWBLOCK,
                    BLOCK_STONE,
                    3,
                    BLOCK_SNOW_LAYER,
                    false,
                    false,
                ),
                rule(
                    "windswept_hills",
                    BLOCK_STONE,
                    BLOCK_GRAVEL,
                    BLOCK_STONE,
                    3,
                    BLOCK_AIR,
                    false,
                    false,
                ),
                rule(
                    "frozen_ocean",
                    BLOCK_CLAY,
                    BLOCK_CLAY,
                    BLOCK_STONE,
                    2,
                    BLOCK_ICE,
                    false,
                    false,
                ),
                rule(
                    "ocean",
                    BLOCK_SAND,
                    BLOCK_CLAY,
                    BLOCK_STONE,
                    2,
                    BLOCK_WATER,
                    false,
                    false,
                ),
            ],
        }
    }

    fn base_rule(&self, biome_id: &str) -> &BiomeSurfaceRule {
        self.base_rules
            .iter()
            .find(|rule| rule.biome_id == biome_id)
            .unwrap_or_else(|| {
                self.base_rules
                    .iter()
                    .find(|rule| rule.biome_id == "plains")
                    .expect("regla base plains")
            })
    }

    pub fn resolve(&self, column: &ColumnContext) -> ResolvedSurfaceColumn {
        if column.volcanic_zone {
            let top = if column.surface_noise > 0.22 {
                BLOCK_COBBLESTONE
            } else {
                BLOCK_STONE
            };
            let filler = if column.surface_noise > 0.20 {
                BLOCK_STONE
            } else {
                BLOCK_COBBLESTONE
            };
            return ResolvedSurfaceColumn {
                top_block: top,
                filler_block: filler,
                deep_block: BLOCK_STONE,
                filler_depth: 4,
                cover_block: BLOCK_AIR,
                liquid_block: BLOCK_AIR,
                allow_trees: false,
                allow_structures: true,
                underwater: false,
            };
        }

        if !column.land {
            let floor = if column.is_clay_basin {
                BLOCK_CLAY
            } else if column.slope > 3.5 {
                BLOCK_GRAVEL
            } else {
                BLOCK_SAND
            };
            let liquid = if column.frozen_water {
                BLOCK_ICE
            } else {
                BLOCK_WATER
            };
            return ResolvedSurfaceColumn {
                top_block: floor,
                filler_block: if floor == BLOCK_SAND {
                    BLOCK_SANDSTONE
                } else {
                    floor
                },
                deep_block: BLOCK_STONE,
                filler_depth: 2,
                cover_block: liquid,
                liquid_block: liquid,
                allow_trees: false,
                allow_structures: false,
                underwater: true,
            };
        }

        if column.is_sandy_coast {
            return ResolvedSurfaceColumn {
                top_block: BLOCK_SAND,
                filler_block: BLOCK_SANDSTONE,
                deep_block: BLOCK_STONE,
                filler_depth: 3,
                cover_block: BLOCK_AIR,
                liquid_block: BLOCK_AIR,
                allow_trees: false,
                allow_structures: false,
                underwater: false,
            };
        }

        if column.is_clay_basin {
            return ResolvedSurfaceColumn {
                top_block: BLOCK_CLAY,
                filler_block: BLOCK_CLAY,
                deep_block: BLOCK_STONE,
                filler_depth: 3,
                cover_block: BLOCK_AIR,
                liquid_block: BLOCK_AIR,
                allow_trees: false,
                allow_structures: false,
                underwater: false,
            };
        }

        if column.is_gravel_flat {
            return ResolvedSurfaceColumn {
                top_block: BLOCK_GRAVEL,
                filler_block: BLOCK_GRAVEL,
                deep_block: BLOCK_STONE,
                filler_depth: 3,
                cover_block: BLOCK_AIR,
                liquid_block: BLOCK_AIR,
                allow_trees: false,
                allow_structures: false,
                underwater: false,
            };
        }

        let base_rule = self.base_rule(&column.biome_id);
        let mut top = base_rule.top_block;
        let mut filler = base_rule.filler_block;
        let deep = base_rule.deep_block;
        let mut cover = base_rule.cover_block;

        if column.slope > 6.0 {
            top = if column.surface_noise > 0.0 {
                BLOCK_STONE
            } else {
                BLOCK_COBBLESTONE
            };
            filler = if column.surface_noise > -0.2 {
                BLOCK_GRAVEL
            } else {
                BLOCK_STONE
            };
        } else if column.slope > 3.2 && top == BLOCK_GRASS {
            top = if column.surface_noise > 0.2 {
                BLOCK_GRAVEL
            } else {
                BLOCK_DIRT
            };
        }

        let wants_snow_cover = cover == BLOCK_SNOW_LAYER || column.frozen_water;
        if wants_snow_cover && supports_snow_layer(top) && column.slope < 2.35 {
            cover = BLOCK_SNOW_LAYER;
        } else if cover == BLOCK_SNOW_LAYER {
            cover = BLOCK_AIR;
        }
        ResolvedSurfaceColumn {
            top_block: top,
            filler_block: filler,
            deep_block: deep,
            filler_depth: base_rule.filler_depth,
            cover_block: cover,
            liquid_block: BLOCK_AIR,
            allow_trees: base_rule.allow_trees,
            allow_structures: base_rule.allow_structures,
            underwater: false,
        }
    }
}

fn supports_snow_layer(top_block: u8) -> bool {
    top_block == BLOCK_GRASS
        || top_block == BLOCK_DIRT
        || top_block == BLOCK_SNOW
        || top_block == BLOCK_SNOWBLOCK
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(biome_id: &str) -> ColumnContext {
        ColumnContext {
            biome_id: biome_id.to_string(),
            land: true,
            frozen_water: false,
            volcanic_zone: false,
            is_sandy_coast: false,
            is_gravel_flat: false,
            is_clay_basin: false,
            temperature: 0.5,
            humidity: 0.5,
            slope: 0.0,
            surface_noise: 0.0,
        }
    }

    #[test]
    fn base_biomes_match_java_table() {
        let resolver = SurfaceRuleResolver::new();
        let plains = resolver.resolve(&context("plains"));
        assert_eq!(
            (1, 2, 3, 3, 0, false, true),
            (
                plains.top_block,
                plains.filler_block,
                plains.deep_block,
                plains.filler_depth,
                plains.cover_block,
                plains.allow_trees,
                plains.allow_structures
            )
        );
        let forest = resolver.resolve(&context("forest"));
        assert_eq!(
            (1, 2, 3, 4, 0, true, true),
            (
                forest.top_block,
                forest.filler_block,
                forest.deep_block,
                forest.filler_depth,
                forest.cover_block,
                forest.allow_trees,
                forest.allow_structures
            )
        );
        let snowy = resolver.resolve(&context("snowy_forest"));
        assert_eq!(
            (34, 2, 3, 4, 38),
            (
                snowy.top_block,
                snowy.filler_block,
                snowy.deep_block,
                snowy.filler_depth,
                snowy.cover_block
            )
        );
        let unknown = resolver.resolve(&context("unknown"));
        assert_eq!(plains, unknown);
    }

    #[test]
    fn water_and_volcanic_overrides_match_java() {
        let resolver = SurfaceRuleResolver::new();
        let mut water = context("plains");
        water.land = false;
        water.slope = 4.0;
        let resolved = resolver.resolve(&water);
        assert_eq!(
            (31, 31, 3, 2, 6, 6, true),
            (
                resolved.top_block,
                resolved.filler_block,
                resolved.deep_block,
                resolved.filler_depth,
                resolved.cover_block,
                resolved.liquid_block,
                resolved.underwater
            )
        );

        water.frozen_water = true;
        let frozen = resolver.resolve(&water);
        assert_eq!(35, frozen.liquid_block);

        let mut volcanic = context("plains");
        volcanic.volcanic_zone = true;
        volcanic.surface_noise = 0.23;
        let resolved = resolver.resolve(&volcanic);
        assert_eq!(27, resolved.top_block);
        assert_eq!(3, resolved.filler_block);
        assert!(resolved.allow_structures);
    }

    #[test]
    fn slopes_replace_grass_and_snow_cover_rules_apply() {
        let resolver = SurfaceRuleResolver::new();
        let mut column = context("forest");
        column.slope = 6.5;
        column.surface_noise = 0.1;
        let resolved = resolver.resolve(&column);
        assert_eq!((3, 31), (resolved.top_block, resolved.filler_block));

        column.slope = 4.0;
        column.surface_noise = 0.3;
        let resolved = resolver.resolve(&column);
        assert_eq!((31, 2), (resolved.top_block, resolved.filler_block));

        let mut snowy = context("snowy_forest");
        snowy.slope = 2.0;
        assert_eq!(38, resolver.resolve(&snowy).cover_block);
        snowy.slope = 3.0;
        assert_eq!(0, resolver.resolve(&snowy).cover_block);
    }
}
