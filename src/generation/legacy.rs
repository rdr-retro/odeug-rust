//! Port de `world.generation.procedural.legacy.LegacyGenLayerSampler`.
//!
//! Reproduce el pipeline de capas Legacy (islas, zooms, biomas, ríos y Voronoi)
//! con la misma aritmética entera de Java y el mismo orden de consumo del RNG.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

pub const CELL_SCALE: i32 = 4;

pub const LAND_OCEAN: i32 = 0;
pub const LAND_PLAINS: i32 = 1;
pub const LAND_SNOW: i32 = 2;
pub const LAND_DEEP_OCEAN: i32 = 3;

pub const BIOME_OCEAN: i32 = 0;
pub const BIOME_DEEP_OCEAN: i32 = 1;
pub const BIOME_PLAINS: i32 = 10;
pub const BIOME_MIXED: i32 = 11;
pub const BIOME_FOREST: i32 = 12;
pub const BIOME_ROCKY: i32 = 13;
pub const BIOME_DESERT: i32 = 14;
pub const BIOME_CLAY: i32 = 15;
pub const BIOME_SNOWY: i32 = 16;
pub const BIOME_FROZEN: i32 = 17;
pub const BIOME_WET: i32 = 18;
pub const BIOME_VOLCANIC: i32 = 19;
pub const BIOME_COAST: i32 = 20;
pub const BIOME_RIVER: i32 = 21;
pub const BIOME_FROZEN_RIVER: i32 = 22;

/// Valores de `LegacyGenLayerConfig.Designer` usados por el sampler.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DesignerValues {
    pub ocean: f64,
    pub mountains: f64,
    pub snow: f64,
    pub forests: f64,
    pub caves: f64,
    pub sand: f64,
    pub rockiness: f64,
    pub volcanoes: f64,
    pub biome_size: f64,
    pub water_level: f64,
    pub naturality: f64,
    pub erosion_strength: f64,
    pub coast_organic: f64,
    pub river_strength: f64,
    pub micro_detail: f64,
}

impl Default for DesignerValues {
    fn default() -> Self {
        Self {
            ocean: 0.48,
            mountains: 0.54,
            snow: 0.24,
            forests: 0.52,
            caves: 0.38,
            sand: 0.32,
            rockiness: 0.36,
            volcanoes: 0.08,
            biome_size: 0.50,
            water_level: 0.50,
            naturality: 0.74,
            erosion_strength: 0.58,
            coast_organic: 0.62,
            river_strength: 0.46,
            micro_detail: 0.34,
        }
    }
}

/// Valores de `LegacyGenLayerConfig.Pipeline`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PipelineValues {
    pub enable_fuzzy_zoom: bool,
    pub enable_deep_ocean: bool,
    pub enable_voronoi: bool,
}

impl Default for PipelineValues {
    fn default() -> Self {
        Self {
            enable_fuzzy_zoom: true,
            enable_deep_ocean: true,
            enable_voronoi: true,
        }
    }
}

/// Equivalente a `LegacyGenLayerSampler.RuntimeConfig`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RuntimeConfig {
    pub world_seed: i64,
    pub signature: i64,
    pub designer: DesignerValues,
    pub pipeline: PipelineValues,
}

impl RuntimeConfig {
    pub fn new(
        world_seed: i64,
        signature: i64,
        designer: DesignerValues,
        pipeline: PipelineValues,
    ) -> Self {
        Self {
            world_seed,
            signature,
            designer,
            pipeline,
        }
    }

    /// Equivalente a `LegacyGenLayerSampler.RuntimeConfig.from`.
    ///
    /// Valida la configuración como Java y mezcla la firma del JSON con la
    /// semilla del mundo mediante el mismo `mixSeed(long, long)`.
    pub fn from_config(
        world_seed: i64,
        config: &crate::generation_config::LegacyGenLayerConfig,
    ) -> Self {
        use crate::generation_config::LegacyGenLayerConfigValidator;

        let validated = LegacyGenLayerConfigValidator::validate(Some(config));
        let config = validated.config();
        let designer = config
            .designer()
            .expect("el validador garantiza una sección designer");
        let pipeline = config
            .pipeline()
            .expect("el validador garantiza una sección pipeline");
        let signature = mix_seed(config.signature(), world_seed);

        Self::new(
            world_seed,
            signature,
            DesignerValues {
                ocean: designer.ocean,
                mountains: designer.mountains,
                snow: designer.snow,
                forests: designer.forests,
                caves: designer.caves,
                sand: designer.sand,
                rockiness: designer.rockiness,
                volcanoes: designer.volcanoes,
                biome_size: designer.biome_size,
                water_level: designer.water_level,
                naturality: designer.naturality,
                erosion_strength: designer.erosion_strength,
                coast_organic: designer.coast_organic,
                river_strength: designer.river_strength,
                micro_detail: designer.micro_detail,
            },
            PipelineValues {
                enable_fuzzy_zoom: pipeline.enable_fuzzy_zoom,
                enable_deep_ocean: pipeline.enable_deep_ocean,
                enable_voronoi: pipeline.enable_voronoi,
            },
        )
    }

    fn ocean(self) -> f64 {
        self.designer.ocean
    }
    /// Sin uso: en Java la línea que aplica el slider de montañas quedó dentro
    /// de un comentario (`\n` literales). Se conserva para reflejar el original.
    #[allow(dead_code)]
    fn mountains(self) -> f64 {
        self.designer.mountains
    }
    fn snow(self) -> f64 {
        self.designer.snow
    }
    fn forests(self) -> f64 {
        self.designer.forests
    }
    fn caves(self) -> f64 {
        self.designer.caves
    }
    fn sand(self) -> f64 {
        self.designer.sand
    }
    fn rockiness(self) -> f64 {
        self.designer.rockiness
    }
    fn volcanoes(self) -> f64 {
        self.designer.volcanoes
    }
    fn biome_size(self) -> f64 {
        self.designer.biome_size
    }
    fn water_level(self) -> f64 {
        self.designer.water_level
    }
    fn naturality(self) -> f64 {
        self.designer.naturality
    }
    fn erosion_strength(self) -> f64 {
        self.designer.erosion_strength
    }
    fn coast_organic(self) -> f64 {
        self.designer.coast_organic
    }
    fn river_strength(self) -> f64 {
        self.designer.river_strength
    }
    fn micro_detail(self) -> f64 {
        self.designer.micro_detail
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub world_x: i32,
    pub world_z: i32,
    pub legacy_biome_id: i32,
    pub biome: String,
    pub land: bool,
    pub sea_level: f64,
    pub land_signal: f64,
    pub land_density: f64,
    pub snow_density: f64,
    pub temperature: f64,
    pub humidity: f64,
    pub macro_relief: f64,
    pub detail_relief: f64,
    pub height: f64,
    pub slope: f64,
    pub erosion: f64,
    pub coast_factor: f64,
    pub river_mask: f64,
    pub rock_exposure: f64,
    pub gravel_exposure: f64,
    pub sandiness: f64,
    pub clayness: f64,
    pub snow_coverage: f64,
    pub cave_richness: f64,
    pub vegetation_suitability: f64,
    pub volcanic_mask: f64,
    pub top_block: String,
    pub under_block: String,
    pub deep_block: String,
    pub cover_block: String,
    pub liquid: String,
    pub vegetation: String,
    pub structure: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq)]
struct TerrainContext {
    legacy_biome_id: i32,
    land: bool,
    sea_level: f64,
    land_signal: f64,
    land_density: f64,
    snow_density: f64,
    temperature: f64,
    humidity: f64,
    macro_relief: f64,
    detail_relief: f64,
    height: f64,
    slope: f64,
    erosion: f64,
    coast_factor: f64,
    river_mask: f64,
    rock_exposure: f64,
    gravel_exposure: f64,
    sandiness: f64,
    clayness: f64,
    snow_coverage: f64,
    cave_richness: f64,
    vegetation_suitability: f64,
    volcanic_mask: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct LegacySample {
    final_biome_id: i32,
    #[allow(dead_code)]
    coarse_biome_id: i32,
    #[allow(dead_code)]
    coarse_land_id: i32,
    land_density: f64,
    snow_density: f64,
    coast_factor: f64,
    river: bool,
}

pub struct LegacyGenLayerSampler {
    config: RuntimeConfig,
    pipeline: LegacyPipeline,
}

impl LegacyGenLayerSampler {
    pub fn for_runtime_config(config: RuntimeConfig) -> Self {
        let pipeline = LegacyPipeline::new(config);
        Self { config, pipeline }
    }

    pub fn sample(&self, world_x: i32, world_z: i32) -> Sample {
        let context = self.sample_context(world_x, world_z);
        let biome = LegacyPipeline::biome_name(context.legacy_biome_id, context.temperature);

        let mut top = "grass (A)".to_string();
        let mut under = "dirt".to_string();
        let deep = "rock".to_string();
        let mut cover = "none".to_string();
        let mut liquid = "none".to_string();
        let mut vegetation = "none".to_string();
        let mut structure = "none".to_string();
        let mut why = String::new();
        let config = self.config;

        if !context.land {
            if biome == "Deep Ocean" {
                top = if context.temperature < 0.22 {
                    "ice"
                } else {
                    "water"
                }
                .to_string();
                under = "rock".to_string();
            } else {
                top = if context.temperature < 0.24 {
                    "ice"
                } else if context.clayness > 0.56 {
                    "clay"
                } else {
                    "sand"
                }
                .to_string();
                under = if top == "clay" {
                    "clay".to_string()
                } else {
                    variant(world_x, world_z, "sandstone")
                };
            }
            liquid = if context.temperature < 0.24 {
                "ice"
            } else {
                "water"
            }
            .to_string();
            why.push_str("La coordenada cae en oceano tras el pipeline iterativo Legacy de islas, add-island, zooms y mezcla final. ");
            why.push_str(&format!(
                "La densidad de tierra vecina es {:.2}. ",
                context.land_density
            ));
            why.push_str(if context.temperature < 0.24 {
                "La familia fria del biome y la temperatura local congelan la superficie."
            } else {
                "La celda permanece como oceano abierto."
            });
        } else {
            match biome.as_str() {
                "Forest Simple" => {
                    top = variant(world_x, world_z, "grass");
                    under = "dirt".to_string();
                    vegetation = if context.vegetation_suitability
                        > (0.44 - config.forests() * 0.18)
                        && context.slope < 8.2
                        && context.sandiness < 0.42
                    {
                        "tree_simple"
                    } else {
                        "none"
                    }
                    .to_string();
                    why.push_str("BiomeInit seleccionó bosque y la superficie sigue siendo estable, húmeda y suave. ");
                }
                "Mixed Grassland" | "Grassy Plains" => {
                    top = variant(world_x, world_z, "grass");
                    under = "dirt".to_string();
                    why.push_str("El pipeline de capas dejó una masa templada y el relieve local mantiene cobertura herbosa. ");
                }
                "Sandy Coast" => {
                    top = if context.rock_exposure > 0.66 && context.coast_factor < 0.30 {
                        "rock"
                    } else {
                        "sand"
                    }
                    .to_string();
                    under = if top == "sand" {
                        variant(world_x, world_z, "sandstone")
                    } else {
                        "rock".to_string()
                    };
                    why.push_str(
                        "La capa Shore transforma el borde tierra-oceano en una costa arenosa. ",
                    );
                }
                "Sandstone Desert" => {
                    top = if context.rock_exposure > 0.52 {
                        "rock"
                    } else {
                        "sand"
                    }
                    .to_string();
                    under = variant(world_x, world_z, "sandstone");
                    why.push_str("BiomeInit cayó en familia seca y la erosión superficial favorece arena y sandstone. ");
                }
                "Clay Basin" => {
                    top = "clay".to_string();
                    under = if context.humidity > 0.72 {
                        "clay"
                    } else {
                        "dirt"
                    }
                    .to_string();
                    liquid = if context.river_mask > 0.58 {
                        "water"
                    } else {
                        "none"
                    }
                    .to_string();
                    why.push_str("La capa de bioma eligió una cuenca compacta y el valle húmedo deposita finos. ");
                }
                "Snowy Plains" => {
                    top = "snowblock".to_string();
                    under = "dirt".to_string();
                    cover = variant(world_x, world_z, "snow layer");
                    liquid = if context.river_mask > 0.55 || context.coast_factor > 0.46 {
                        if context.temperature < 0.32 {
                            "ice"
                        } else {
                            "water"
                        }
                    } else {
                        "none"
                    }
                    .to_string();
                    why.push_str("AddSnow marcó esta región como fría y BiomeInit la resolvió a llanura nevada. ");
                }
                "Frozen Zone" => {
                    top = variant(world_x, world_z, "snow");
                    under = "snowblock".to_string();
                    cover = variant(world_x, world_z, "snow layer");
                    liquid = "ice".to_string();
                    why.push_str("La familia fría llega hasta el mix final y mantiene nieve e hielo continuos. ");
                }
                "Rocky Highlands" => {
                    top = if context.slope > 10.5 {
                        "cobblestone"
                    } else {
                        "rock"
                    }
                    .to_string();
                    under = if context.gravel_exposure > 0.42 {
                        "gravel"
                    } else {
                        "rock"
                    }
                    .to_string();
                    why.push_str(
                        "BiomeInit y el relieve local coinciden en una zona rocosa y expuesta. ",
                    );
                }
                "Wet Lowlands" => {
                    top = if context.clayness > 0.62 {
                        "clay".to_string()
                    } else {
                        variant(world_x, world_z, "grass")
                    };
                    under = if context.clayness > 0.55 {
                        "clay"
                    } else {
                        "dirt"
                    }
                    .to_string();
                    liquid = if context.river_mask > 0.45 {
                        "water"
                    } else {
                        "none"
                    }
                    .to_string();
                    vegetation = if context.vegetation_suitability
                        > (0.48 - config.forests() * 0.18)
                        && context.slope < 7.5
                    {
                        "tree_simple"
                    } else {
                        "none"
                    }
                    .to_string();
                    why.push_str("La familia húmeda sale del BiomeInit y el drenaje refuerza una zona baja y mojada. ");
                }
                "Volcanic Zone" => {
                    top = if context.slope > 7.0 {
                        "cobblestone"
                    } else {
                        "rock"
                    }
                    .to_string();
                    under = if context.volcanic_mask > 0.82 {
                        "obsidian"
                    } else {
                        "rock"
                    }
                    .to_string();
                    liquid = if context.volcanic_mask > 0.60 && context.cave_richness > 0.40 {
                        "lava"
                    } else {
                        "none"
                    }
                    .to_string();
                    structure = if liquid == "lava"
                        && noise01(
                            config.world_seed.wrapping_add(357),
                            world_x as f64 * 0.08,
                            world_z as f64 * 0.08,
                        ) > 0.93
                    {
                        "altar_volcanico"
                    } else {
                        "none"
                    }
                    .to_string();
                    why.push_str("Una región rara del BiomeInit se convierte en zona volcánica y el relieve profundo añade lava puntual. ");
                }
                "River" => {
                    top = if context.sandiness > 0.52 {
                        "sand"
                    } else {
                        "clay"
                    }
                    .to_string();
                    under = if top == "sand" {
                        variant(world_x, world_z, "sandstone")
                    } else {
                        "clay".to_string()
                    };
                    liquid = "water".to_string();
                    why.push_str("La rama RiverInit -> River -> RiverMix ha cortado un cauce sobre un biome terrestre. ");
                }
                "Frozen River" => {
                    top = "ice".to_string();
                    under = "snowblock".to_string();
                    liquid = "ice".to_string();
                    cover = variant(world_x, world_z, "snow layer");
                    why.push_str("La rama de ríos se mezcla con un biome frío, así que el cauce acaba congelado. ");
                }
                _ => why.push_str("Se aplica la resolución base del terreno. "),
            }
        }

        if context.land {
            if liquid == "none" && context.river_mask > 0.62 {
                liquid = if context.temperature < 0.30 {
                    "ice"
                } else {
                    "water"
                }
                .to_string();
                why.push_str(
                    "La ruta de drenaje y el valle local justifican un cauce más creíble. ",
                );
            }

            if biome != "Volcanic Zone"
                && context.snow_coverage > 0.28
                && context.slope < 7.5
                && !top.contains("snow")
            {
                cover = variant(world_x, world_z, "snow layer");
                why.push_str(
                    "La continuidad fría añade una snow layer coherente sobre superficies suaves. ",
                );
            }

            if context.rock_exposure > 0.70
                && top != "sand"
                && top != "clay"
                && !top.contains("snow")
            {
                top = if context.slope > 12.5 {
                    "cobblestone"
                } else {
                    "rock"
                }
                .to_string();
                under = if context.gravel_exposure > 0.48 {
                    "gravel"
                } else {
                    "rock"
                }
                .to_string();
                why.push_str("La exposición de roca aumenta por pendiente, altitud y erosión. ");
            } else if context.gravel_exposure > 0.66
                && top != "sand"
                && top != "clay"
                && !top.contains("snow")
            {
                top = "gravel".to_string();
                under = "rock".to_string();
                why.push_str("La ladera pierde finos y deja grava visible en superficie. ");
            }

            if context.coast_factor > 0.52 && context.sandiness > 0.48 && biome != "Volcanic Zone" {
                if top == "rock" || top == "gravel" {
                    why.push_str("Aun cerca de la costa, la pendiente mantiene parte de la roca expuesta en vez de taparla con arena. ");
                } else {
                    top = "sand".to_string();
                    under = variant(world_x, world_z, "sandstone");
                    why.push_str("La costa orgánica deposita arena donde la pendiente y la cercanía al agua lo permiten. ");
                }
            }

            if vegetation == "none"
                && context.vegetation_suitability > 0.52
                && context.slope < 7.5
                && context.sandiness < 0.35
                && context.snow_coverage < 0.46
                && context.humidity > 0.30
            {
                vegetation = "tree_simple".to_string();
                why.push_str("La colocación de árboles se activa por humedad, estabilidad y poca exposición de roca. ");
            }

            if structure == "none"
                && context.land
                && context.slope < 6.5
                && context.height > context.sea_level + 12.0
                && noise01(
                    config.world_seed.wrapping_add(390),
                    world_x as f64 * 0.03,
                    world_z as f64 * 0.03,
                ) > 0.986
            {
                structure = if context.rock_exposure > 0.56 {
                    "tower_simple"
                } else {
                    "ruin_simple"
                }
                .to_string();
                why.push_str("Una regla de estructura encontró una plataforma razonablemente estable y natural. ");
            }
        }

        Sample {
            world_x,
            world_z,
            legacy_biome_id: context.legacy_biome_id,
            biome,
            land: context.land,
            sea_level: context.sea_level,
            land_signal: context.land_signal,
            land_density: context.land_density,
            snow_density: context.snow_density,
            temperature: context.temperature,
            humidity: context.humidity,
            macro_relief: context.macro_relief,
            detail_relief: context.detail_relief,
            height: context.height,
            slope: context.slope,
            erosion: context.erosion,
            coast_factor: context.coast_factor,
            river_mask: context.river_mask,
            rock_exposure: context.rock_exposure,
            gravel_exposure: context.gravel_exposure,
            sandiness: context.sandiness,
            clayness: context.clayness,
            snow_coverage: context.snow_coverage,
            cave_richness: context.cave_richness,
            vegetation_suitability: context.vegetation_suitability,
            volcanic_mask: context.volcanic_mask,
            top_block: top,
            under_block: under,
            deep_block: deep,
            cover_block: cover,
            liquid,
            vegetation,
            structure,
            reason: why.trim().to_string(),
        }
    }

    pub fn raw_height(&self, world_x: i32, world_z: i32) -> f64 {
        self.sample_context(world_x, world_z).height
    }

    fn sample_context(&self, world_x: i32, world_z: i32) -> TerrainContext {
        let legacy = self.pipeline.sample(world_x, world_z);
        let config = self.config;

        let sea_level = lerp(44.0, 66.0, config.water_level());
        let climate_scale = lerp(0.0014, 0.0050, 1.0 - config.biome_size());
        let detail_scale = lerp(0.0042, 0.0155, 1.0 - config.biome_size());

        let warp_scale = 0.0012 + config.naturality() * 0.0012;
        let warp_amplitude = 18.0 + config.coast_organic() * 34.0;
        let warp_x = (fbm(
            config.world_seed.wrapping_add(701),
            world_x as f64 * warp_scale,
            world_z as f64 * warp_scale,
            3,
        ) - 0.5)
            * warp_amplitude;
        let warp_z = (fbm(
            config.world_seed.wrapping_add(719),
            world_x as f64 * warp_scale,
            world_z as f64 * warp_scale,
            3,
        ) - 0.5)
            * warp_amplitude;
        let wx = world_x as f64 + warp_x;
        let wz = world_z as f64 + warp_z;

        let climate_noise_a = fbm(
            config.world_seed.wrapping_add(41),
            wx * climate_scale,
            wz * climate_scale,
            4,
        );
        let climate_noise_b = fbm(
            config.world_seed.wrapping_add(47),
            wx * climate_scale * 1.35,
            wz * climate_scale * 1.35,
            4,
        );

        let biome_base_temp = match legacy.final_biome_id {
            BIOME_DESERT => 0.84,
            BIOME_COAST => 0.68,
            BIOME_FOREST => 0.60,
            BIOME_WET => 0.63,
            BIOME_ROCKY => 0.44,
            BIOME_VOLCANIC => 0.82,
            BIOME_SNOWY => 0.22,
            BIOME_FROZEN | BIOME_FROZEN_RIVER => 0.08,
            BIOME_OCEAN | BIOME_DEEP_OCEAN => 0.48,
            _ => 0.56,
        };
        let biome_base_humidity = match legacy.final_biome_id {
            BIOME_DESERT => 0.14,
            BIOME_COAST => 0.46,
            BIOME_FOREST => 0.74,
            BIOME_WET => 0.86,
            BIOME_ROCKY => 0.30,
            BIOME_VOLCANIC => 0.10,
            BIOME_SNOWY => 0.36,
            BIOME_FROZEN | BIOME_FROZEN_RIVER => 0.28,
            BIOME_OCEAN | BIOME_DEEP_OCEAN => 0.66,
            _ => 0.54,
        };

        let land = LegacyPipeline::is_land(legacy.final_biome_id);
        let land_signal = legacy.land_density - (0.42 + config.ocean() * 0.22);

        let mut total_depth = 0.0;
        let mut total_scale = 0.0;
        let mut total_weight = 0.0;
        for dx in -2..=2 {
            for dz in -2..=2 {
                let neighbor = self.pipeline.sample(world_x + dx, world_z + dz);
                let (d, s) = match neighbor.final_biome_id {
                    BIOME_DEEP_OCEAN => (-1.4, 0.10),
                    BIOME_OCEAN => (-0.8, 0.10),
                    BIOME_COAST => (0.0, 0.02),
                    BIOME_PLAINS => (0.1, 0.02),
                    BIOME_MIXED => (0.1, 0.10),
                    BIOME_FOREST => (0.15, 0.15),
                    BIOME_WET => (0.05, 0.02),
                    BIOME_CLAY => (-0.05, 0.02),
                    BIOME_DESERT => (0.1, 0.08),
                    BIOME_SNOWY => (0.1, 0.10),
                    BIOME_FROZEN => (0.15, 0.10),
                    BIOME_ROCKY => (0.4, 0.25),
                    BIOME_VOLCANIC => (0.35, 0.20),
                    BIOME_RIVER | BIOME_FROZEN_RIVER => (-0.4, 0.02),
                    _ => (0.1, 0.05),
                };
                let weight = 1.0 / (1.0 + (dx * dx + dz * dz) as f64);
                total_depth += d * weight;
                total_scale += s * weight;
                total_weight += weight;
            }
        }

        let biome_depth = total_depth / total_weight;
        let biome_scale = total_scale / total_weight;
        let depth_multiplier = 8.0;
        let scale_multiplier = 7.0;
        // Java no aplica aquí el multiplicador de montañas: el código quedó
        // dentro de un comentario de una sola línea por los `\n` literales.

        let height_noise = fbm(
            config.world_seed.wrapping_add(59),
            wx * detail_scale * 0.55,
            wz * detail_scale * 0.55,
            4,
        );
        let macro_relief = sea_level
            + biome_depth * depth_multiplier
            + (height_noise - 0.5) * biome_scale * scale_multiplier;

        let medium_detail = (fbm(
            config.world_seed.wrapping_add(79),
            wx * detail_scale * 1.8,
            wz * detail_scale * 1.8,
            3,
        ) - 0.5)
            * (1.0 + biome_scale * 8.0 + config.micro_detail() * 1.5);
        let small_detail = (fbm(
            config.world_seed.wrapping_add(83),
            wx * detail_scale * 3.5,
            wz * detail_scale * 3.5,
            2,
        ) - 0.5)
            * (0.5 + biome_scale * 3.0 + config.micro_detail() * 1.0);
        let detail_relief = medium_detail + small_detail;

        let valley_field = 1.0
            - ridged(
                config.world_seed.wrapping_add(67),
                wx * detail_scale * 0.95,
                wz * detail_scale * 0.95,
                4,
            );
        let ruggedness = biome_scale * 1.5;

        let humidity = clamp(
            biome_base_humidity
                + (climate_noise_b - 0.5) * 0.34
                + legacy.coast_factor * 0.10
                + if legacy.river { 0.12 } else { 0.0 }
                - ruggedness * 0.05,
            0.0,
            1.0,
        );
        let drainage = clamp(
            valley_field * 0.58
                + humidity * 0.24
                + legacy.coast_factor * 0.10
                + legacy.land_density * 0.08,
            0.0,
            1.0,
        );
        let erosion_noise = fbm(
            config.world_seed.wrapping_add(89),
            wx * detail_scale * 0.72,
            wz * detail_scale * 0.72,
            3,
        );
        let pseudo_erosion = clamp(
            (drainage * 0.60 + erosion_noise * 0.40) * (0.12 + config.erosion_strength() * 0.60),
            0.0,
            1.0,
        );
        let shoreline_noise = (fbm(
            config.world_seed.wrapping_add(97),
            wx * detail_scale * 0.92,
            wz * detail_scale * 0.92,
            3,
        ) - 0.5)
            * (0.5 + config.coast_organic() * 3.0);

        let provisional_height = macro_relief + detail_relief
            - drainage * (0.5 + config.erosion_strength() * 1.2)
            - pseudo_erosion * (1.0 + biome_scale * 3.0)
            + shoreline_noise * legacy.coast_factor;

        let mut river_mask = if legacy.river {
            1.0
        } else {
            clamp(
                drainage * 0.46 + legacy.coast_factor * 0.14 + (1.0 - ruggedness) * 0.10 - 0.54,
                0.0,
                1.0,
            ) * config.river_strength()
        };
        if !land || provisional_height < sea_level - 1.0 {
            river_mask = 0.0;
        }

        let height = provisional_height - river_mask * (1.4 + config.river_strength() * 3.8);
        let altitude = clamp((height - sea_level) / 56.0, 0.0, 1.0);
        let temperature = clamp(
            biome_base_temp + (climate_noise_a - 0.5) * 0.28
                - altitude * 0.18
                - legacy.snow_density * 0.12
                - config.snow() * 0.08,
            0.0,
            1.0,
        );
        let coast_factor = clamp(
            legacy.coast_factor + (1.0 - (height - sea_level).abs() / 16.0) * 0.40,
            0.0,
            1.0,
        );
        let lowlandness = clamp((sea_level + 10.0 - height) / 18.0, 0.0, 1.0);

        let slope = clamp(
            biome_scale * 12.0
                + medium_detail.abs() * 1.1
                + small_detail.abs() * 1.7
                + pseudo_erosion * 4.2
                + river_mask * 1.8
                + ruggedness * 2.4
                - lowlandness * 2.8,
            0.0,
            18.0,
        );

        let rock_exposure = clamp(
            (slope - 4.0) / 7.4
                + altitude * 0.30
                + pseudo_erosion * 0.32
                + ruggedness * 0.26
                + config.rockiness() * 0.32
                - coast_factor * 0.20,
            0.0,
            1.0,
        );
        let gravel_exposure = clamp(
            ((slope - 2.8) / 7.0) * 0.56 + pseudo_erosion * 0.44 + river_mask * 0.10
                - humidity * 0.14,
            0.0,
            1.0,
        );
        let sandiness = clamp(
            if LegacyPipeline::biome_name(legacy.final_biome_id, temperature) == "Sandy Coast" {
                0.54
            } else {
                0.0
            } + if LegacyPipeline::biome_name(legacy.final_biome_id, temperature)
                == "Sandstone Desert"
            {
                0.62
            } else {
                0.0
            } + coast_factor * 0.34
                + (1.0 - humidity) * 0.20
                + config.sand() * 0.36
                - rock_exposure * 0.34,
            0.0,
            1.0,
        );
        let clayness = clamp(
            if LegacyPipeline::biome_name(legacy.final_biome_id, temperature) == "Clay Basin" {
                0.58
            } else {
                0.0
            } + humidity * 0.34
                + lowlandness * 0.28
                + river_mask * 0.28
                - sandiness * 0.24,
            0.0,
            1.0,
        );
        let snow_coverage = clamp(
            (0.42 - temperature) * 1.52
                + altitude * 0.66
                + legacy.snow_density * 0.54
                + if matches!(
                    LegacyPipeline::biome_name(legacy.final_biome_id, temperature).as_str(),
                    "Snowy Plains" | "Frozen Zone"
                ) {
                    0.24
                } else {
                    0.0
                }
                - sandiness * 0.18,
            0.0,
            1.0,
        );
        let cave_richness = clamp(
            (ridged(
                config.world_seed.wrapping_add(101),
                wx * detail_scale * 1.30,
                wz * detail_scale * 1.30,
                3,
            ) * 0.52
                + fbm(
                    config.world_seed.wrapping_add(107),
                    wx * detail_scale * 2.5,
                    wz * detail_scale * 2.5,
                    2,
                ) * 0.48)
                * (0.22 + config.caves() * 0.88),
            0.0,
            1.0,
        );
        let vegetation_suitability = clamp(
            humidity * 0.54 + (1.0 - rock_exposure) * 0.22 + (1.0 - snow_coverage) * 0.14
                - sandiness * 0.40
                - slope * 0.05
                - coast_factor * 0.08,
            0.0,
            1.0,
        );
        let volcanic_mask = clamp(
            if legacy.final_biome_id == BIOME_VOLCANIC {
                0.64
            } else {
                0.0
            } + ridged(
                config.world_seed.wrapping_add(113),
                wx * detail_scale * 0.48,
                wz * detail_scale * 0.48,
                3,
            ) - (0.92 - config.volcanoes() * 0.52),
            0.0,
            1.0,
        );

        TerrainContext {
            legacy_biome_id: legacy.final_biome_id,
            land,
            sea_level,
            land_signal,
            land_density: legacy.land_density,
            snow_density: legacy.snow_density,
            temperature,
            humidity,
            macro_relief,
            detail_relief,
            height,
            slope,
            erosion: pseudo_erosion,
            coast_factor,
            river_mask,
            rock_exposure,
            gravel_exposure,
            sandiness,
            clayness,
            snow_coverage,
            cave_richness,
            vegetation_suitability,
            volcanic_mask,
        }
    }
}

impl LegacyPipeline {
    pub fn is_ocean(biome_id: i32) -> bool {
        biome_id == BIOME_OCEAN || biome_id == BIOME_DEEP_OCEAN
    }

    pub fn is_land(biome_id: i32) -> bool {
        !Self::is_ocean(biome_id) && biome_id != BIOME_RIVER && biome_id != BIOME_FROZEN_RIVER
    }

    pub fn biome_name(biome_id: i32, temperature: f64) -> String {
        match biome_id {
            BIOME_OCEAN => {
                if temperature < 0.24 {
                    "Frozen Ocean"
                } else {
                    "Ocean"
                }
            }
            BIOME_DEEP_OCEAN => {
                if temperature < 0.22 {
                    "Frozen Ocean"
                } else {
                    "Deep Ocean"
                }
            }
            BIOME_PLAINS => "Grassy Plains",
            BIOME_MIXED => "Mixed Grassland",
            BIOME_FOREST => "Forest Simple",
            BIOME_ROCKY => "Rocky Highlands",
            BIOME_DESERT => "Sandstone Desert",
            BIOME_CLAY => "Clay Basin",
            BIOME_SNOWY => "Snowy Plains",
            BIOME_FROZEN => "Frozen Zone",
            BIOME_WET => "Wet Lowlands",
            BIOME_VOLCANIC => "Volcanic Zone",
            BIOME_COAST => "Sandy Coast",
            BIOME_RIVER => "River",
            BIOME_FROZEN_RIVER => "Frozen River",
            _ => "Grassy Plains",
        }
        .to_string()
    }
}

struct LegacyPipeline {
    land_base_layer: Rc<RefCell<Layer>>,
    mixed_layer: Rc<RefCell<Layer>>,
    final_layer: Rc<RefCell<Layer>>,
    enable_voronoi: bool,
}

impl LegacyPipeline {
    fn new(config: RuntimeConfig) -> Self {
        let mut island = layer_node(1, None, LayerKind::Island { config });
        if config.pipeline.enable_fuzzy_zoom {
            island = layer_node(2000, Some(island), LayerKind::FuzzyZoom);
        }
        island = layer_node(1, Some(island), LayerKind::AddIsland { config });
        island = layer_node(2001, Some(island), LayerKind::Zoom);
        island = layer_node(2, Some(island), LayerKind::AddIsland { config });
        island = layer_node(2, Some(island), LayerKind::AddSnow { config });
        island = layer_node(2002, Some(island), LayerKind::Zoom);
        island = layer_node(3, Some(island), LayerKind::AddIsland { config });
        if config.pipeline.enable_deep_ocean {
            island = layer_node(4, Some(island), LayerKind::DeepOcean);
        }
        island = layer_node(2003, Some(island), LayerKind::Zoom);
        island = layer_node(5, Some(island), LayerKind::AddIsland { config });
        island = layer_node(6, Some(island), LayerKind::Smooth);
        let land_base_layer = island;

        let mut river_seed = layer_node(100, Some(land_base_layer.clone()), LayerKind::RiverInit);
        let river_zooms = 3
            + if config.biome_size() < 0.45 { 1 } else { 0 }
            + if config.biome_size() < 0.22 { 1 } else { 0 };
        for i in 0..river_zooms {
            river_seed = layer_node(3000 + i as i64, Some(river_seed), LayerKind::Zoom);
        }
        river_seed = layer_node(130, Some(river_seed), LayerKind::River);
        let river_layer = layer_node(131, Some(river_seed), LayerKind::Smooth);

        let mut biome_seed = layer_node(
            200,
            Some(land_base_layer.clone()),
            LayerKind::BiomeInit { config },
        );
        let biome_zooms = 3
            + if config.biome_size() < 0.42 { 1 } else { 0 }
            + if config.biome_size() < 0.18 { 1 } else { 0 };
        for i in 0..biome_zooms {
            biome_seed = layer_node(4000 + i as i64, Some(biome_seed), LayerKind::Zoom);
            if i == 0 {
                biome_seed = layer_node(
                    5000 + i as i64,
                    Some(biome_seed),
                    LayerKind::AddIsland { config },
                );
            }
        }
        biome_seed = layer_node(240, Some(biome_seed), LayerKind::Shore);
        biome_seed = layer_node(241, Some(biome_seed), LayerKind::Smooth);

        let mixed_layer = layer_node(
            260,
            Some(biome_seed),
            LayerKind::RiverMix {
                secondary: river_layer,
            },
        );
        let final_layer = if config.pipeline.enable_voronoi {
            layer_node(10, Some(mixed_layer.clone()), LayerKind::Voronoi)
        } else {
            mixed_layer.clone()
        };

        init_world_seed(&final_layer, config.world_seed);

        Self {
            land_base_layer,
            mixed_layer,
            final_layer,
            enable_voronoi: config.pipeline.enable_voronoi,
        }
    }

    fn sample(&self, world_x: i32, world_z: i32) -> LegacySample {
        let cell_x = world_x.div_euclid(CELL_SCALE);
        let cell_z = world_z.div_euclid(CELL_SCALE);

        let final_biome = get_area(
            &self.final_layer,
            if self.enable_voronoi { world_x } else { cell_x },
            if self.enable_voronoi { world_z } else { cell_z },
            1,
            1,
        )[0];
        let coarse_biome = get_area(&self.mixed_layer, cell_x, cell_z, 1, 1)[0];
        let coarse_land = get_area(&self.land_base_layer, cell_x, cell_z, 1, 1)[0];

        let neighbourhood = get_area(&self.land_base_layer, cell_x - 2, cell_z - 2, 5, 5);
        let mut land_count = 0;
        let mut snow_count = 0;
        for value in neighbourhood {
            if value != LAND_OCEAN && value != LAND_DEEP_OCEAN {
                land_count += 1;
                if value == LAND_SNOW {
                    snow_count += 1;
                }
            }
        }

        let land_density = land_count as f64 / 25.0;
        let snow_density = snow_count as f64 / 25.0;
        let coast_factor = clamp(1.0 - (land_density - 0.56).abs() * 2.6, 0.0, 1.0);

        LegacySample {
            final_biome_id: final_biome,
            coarse_biome_id: coarse_biome,
            coarse_land_id: coarse_land,
            land_density,
            snow_density,
            coast_factor,
            river: final_biome == BIOME_RIVER || final_biome == BIOME_FROZEN_RIVER,
        }
    }
}

enum LayerKind {
    Island { config: RuntimeConfig },
    AddIsland { config: RuntimeConfig },
    Zoom,
    FuzzyZoom,
    AddSnow { config: RuntimeConfig },
    DeepOcean,
    Smooth,
    BiomeInit { config: RuntimeConfig },
    Shore,
    RiverInit,
    River,
    RiverMix { secondary: Rc<RefCell<Layer>> },
    Voronoi,
}

type AreaKey = (i32, i32, i32, i32);

#[derive(Default)]
struct AreaCache {
    entries: HashMap<AreaKey, Vec<i32>>,
    order: VecDeque<AreaKey>,
}

impl AreaCache {
    fn get(&mut self, key: AreaKey) -> Option<Vec<i32>> {
        if !self.entries.contains_key(&key) {
            return None;
        }
        if let Some(position) = self.order.iter().position(|&entry| entry == key) {
            self.order.remove(position);
        }
        self.order.push_back(key);
        self.entries.get(&key).cloned()
    }

    fn put(&mut self, key: AreaKey, value: Vec<i32>) {
        if self.entries.insert(key, value).is_none() {
            self.order.push_back(key);
        } else if let Some(position) = self.order.iter().position(|&entry| entry == key) {
            self.order.remove(position);
            self.order.push_back(key);
        }
        while self.entries.len() > 256 {
            if let Some(eldest) = self.order.pop_front() {
                self.entries.remove(&eldest);
            } else {
                break;
            }
        }
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }
}

struct Layer {
    salt: i64,
    primary: Option<Rc<RefCell<Layer>>>,
    kind: LayerKind,
    world_seed: i64,
    cache: AreaCache,
}

impl Layer {
    fn random_for(&self, x: i32, z: i32) -> LegacyRandom {
        let mixed = (x as i64).wrapping_mul(341_873_128_712)
            ^ (z as i64).wrapping_mul(132_897_987_541)
            ^ self.salt;
        LegacyRandom {
            state: mix_seed(self.world_seed, mixed),
        }
    }
}

fn layer_node(
    salt: i64,
    primary: Option<Rc<RefCell<Layer>>>,
    kind: LayerKind,
) -> Rc<RefCell<Layer>> {
    Rc::new(RefCell::new(Layer {
        salt,
        primary,
        kind,
        world_seed: 0,
        cache: AreaCache::default(),
    }))
}

fn init_world_seed(node: &Rc<RefCell<Layer>>, seed: i64) {
    let primary = node.borrow().primary.clone();
    if let Some(primary) = primary {
        init_world_seed(&primary, seed);
    }
    let secondary = match &node.borrow().kind {
        LayerKind::RiverMix { secondary } => Some(secondary.clone()),
        _ => None,
    };
    if let Some(secondary) = secondary {
        init_world_seed(&secondary, seed);
    }
    let mut layer = node.borrow_mut();
    layer.world_seed = mix_seed(
        seed,
        layer
            .salt
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407),
    );
    layer.cache.clear();
}

fn get_area(node: &Rc<RefCell<Layer>>, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
    let key = (x, z, width, height);
    if let Some(cached) = node.borrow_mut().cache.get(key) {
        return cached;
    }
    let generated = {
        let mut layer = node.borrow_mut();
        layer.generate_area(x, z, width, height)
    };
    node.borrow_mut().cache.put(key, generated.clone());
    generated
}

impl Layer {
    fn generate_area(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        match &self.kind {
            LayerKind::Island { config } => {
                let config = *config;
                let mut out = vec![0; (width * height) as usize];
                let land_seed_chance = 4.max(java_round(4.0 + config.ocean() * 10.0) as i32);
                for py in 0..height {
                    for px in 0..width {
                        let mut rnd = self.random_for(x + px, z + py);
                        out[idx(px, py, width)] = if rnd.next_int(land_seed_chance) == 0 {
                            LAND_PLAINS
                        } else {
                            LAND_OCEAN
                        };
                    }
                }
                if x <= 0 && x + width > 0 && z <= 0 && z + height > 0 {
                    out[idx(-x, -z, width)] = LAND_PLAINS;
                }
                out
            }
            LayerKind::AddIsland { config } => {
                let config = *config;
                let primary = self.primary.clone().expect("AddIsland primary");
                let parent = get_area(&primary, x - 1, z - 1, width + 2, height + 2);
                let pw = width + 2;
                let mut out = vec![0; (width * height) as usize];
                for py in 0..height {
                    for px in 0..width {
                        let up_left = parent[idx(px, py, pw)];
                        let up_right = parent[idx(px + 2, py, pw)];
                        let down_left = parent[idx(px, py + 2, pw)];
                        let down_right = parent[idx(px + 2, py + 2, pw)];
                        let center = parent[idx(px + 1, py + 1, pw)];
                        let mut rnd = self.random_for(x + px, z + py);
                        let land_expand_chance = 2.max(2 + java_round(config.ocean() * 5.0) as i32);
                        let ocean_carve_chance = 3.max(7 - java_round(config.ocean() * 3.0) as i32);
                        if (center == LAND_OCEAN || center == LAND_DEEP_OCEAN)
                            && has_land(&[up_left, up_right, down_left, down_right])
                        {
                            let selected = choose_land_neighbour(
                                &mut rnd,
                                &[up_left, up_right, down_left, down_right],
                            );
                            out[idx(px, py, width)] = if rnd.next_int(land_expand_chance) == 0 {
                                selected
                            } else {
                                center
                            };
                        } else if has_land(&[center])
                            && count_ocean(&[up_left, up_right, down_left, down_right]) >= 3
                            && rnd.next_int(ocean_carve_chance) == 0
                        {
                            out[idx(px, py, width)] = LAND_OCEAN;
                        } else {
                            out[idx(px, py, width)] = center;
                        }
                    }
                }
                out
            }
            LayerKind::Zoom => self.generate_zoom(x, z, width, height, false),
            LayerKind::FuzzyZoom => self.generate_zoom(x, z, width, height, true),
            LayerKind::AddSnow { config } => {
                let config = *config;
                let primary = self.primary.clone().expect("AddSnow primary");
                let base = get_area(&primary, x, z, width, height);
                let mut out = vec![0; (width * height) as usize];
                let snow_chance = java_round(1.0 + config.snow() * 5.0) as i32;
                for py in 0..height {
                    for px in 0..width {
                        let value = base[idx(px, py, width)];
                        if value == LAND_OCEAN || value == LAND_DEEP_OCEAN {
                            out[idx(px, py, width)] = value;
                            continue;
                        }
                        let mut rnd = self.random_for(x + px, z + py);
                        out[idx(px, py, width)] = if rnd.next_int(6) < snow_chance {
                            LAND_SNOW
                        } else {
                            LAND_PLAINS
                        };
                    }
                }
                out
            }
            LayerKind::DeepOcean => {
                let primary = self.primary.clone().expect("DeepOcean primary");
                let parent = get_area(&primary, x - 1, z - 1, width + 2, height + 2);
                let pw = width + 2;
                let mut out = vec![0; (width * height) as usize];
                for py in 0..height {
                    for px in 0..width {
                        let center = parent[idx(px + 1, py + 1, pw)];
                        let left = parent[idx(px, py + 1, pw)];
                        let right = parent[idx(px + 2, py + 1, pw)];
                        let up = parent[idx(px + 1, py, pw)];
                        let down = parent[idx(px + 1, py + 2, pw)];
                        out[idx(px, py, width)] = if center == LAND_OCEAN
                            && left == LAND_OCEAN
                            && right == LAND_OCEAN
                            && up == LAND_OCEAN
                            && down == LAND_OCEAN
                        {
                            LAND_DEEP_OCEAN
                        } else {
                            center
                        };
                    }
                }
                out
            }
            LayerKind::Smooth => {
                let primary = self.primary.clone().expect("Smooth primary");
                let parent = get_area(&primary, x - 1, z - 1, width + 2, height + 2);
                let pw = width + 2;
                let mut out = vec![0; (width * height) as usize];
                for py in 0..height {
                    for px in 0..width {
                        let left = parent[idx(px, py + 1, pw)];
                        let right = parent[idx(px + 2, py + 1, pw)];
                        let up = parent[idx(px + 1, py, pw)];
                        let down = parent[idx(px + 1, py + 2, pw)];
                        let mut center = parent[idx(px + 1, py + 1, pw)];
                        if left == right && up == down {
                            center = if self.random_for(x + px, z + py).next_int(2) == 0 {
                                left
                            } else {
                                up
                            };
                        } else if left == right {
                            center = left;
                        } else if up == down {
                            center = up;
                        }
                        out[idx(px, py, width)] = center;
                    }
                }
                out
            }
            LayerKind::BiomeInit { config } => {
                let config = *config;
                let primary = self.primary.clone().expect("BiomeInit primary");
                let land = get_area(&primary, x, z, width, height);
                let mut out = vec![0; (width * height) as usize];
                for py in 0..height {
                    for px in 0..width {
                        let value = land[idx(px, py, width)];
                        let mut rnd = self.random_for(x + px, z + py);
                        out[idx(px, py, width)] = match value {
                            LAND_OCEAN => BIOME_OCEAN,
                            LAND_DEEP_OCEAN => BIOME_DEEP_OCEAN,
                            LAND_SNOW => pick_cold_biome(&mut rnd, config),
                            _ => pick_temperate_biome(&mut rnd, config),
                        };
                    }
                }
                out
            }
            LayerKind::Shore => {
                let primary = self.primary.clone().expect("Shore primary");
                let parent = get_area(&primary, x - 1, z - 1, width + 2, height + 2);
                let pw = width + 2;
                let mut out = vec![0; (width * height) as usize];
                for py in 0..height {
                    for px in 0..width {
                        let center = parent[idx(px + 1, py + 1, pw)];
                        let left = parent[idx(px, py + 1, pw)];
                        let right = parent[idx(px + 2, py + 1, pw)];
                        let up = parent[idx(px + 1, py, pw)];
                        let down = parent[idx(px + 1, py + 2, pw)];
                        let ocean_edge =
                            is_ocean(left) || is_ocean(right) || is_ocean(up) || is_ocean(down);
                        out[idx(px, py, width)] = if ocean_edge
                            && center != BIOME_ROCKY
                            && center != BIOME_VOLCANIC
                            && center != BIOME_SNOWY
                            && center != BIOME_FROZEN
                        {
                            BIOME_COAST
                        } else {
                            center
                        };
                    }
                }
                out
            }
            LayerKind::RiverInit => {
                let primary = self.primary.clone().expect("RiverInit primary");
                let base = get_area(&primary, x, z, width, height);
                let mut out = vec![0; (width * height) as usize];
                for py in 0..height {
                    for px in 0..width {
                        let value = base[idx(px, py, width)];
                        out[idx(px, py, width)] = if value == LAND_OCEAN || value == LAND_DEEP_OCEAN
                        {
                            0
                        } else {
                            self.random_for(x + px, z + py).next_int(2) + 2
                        };
                    }
                }
                out
            }
            LayerKind::River => {
                let primary = self.primary.clone().expect("River primary");
                let parent = get_area(&primary, x - 1, z - 1, width + 2, height + 2);
                let pw = width + 2;
                let mut out = vec![0; (width * height) as usize];
                for py in 0..height {
                    for px in 0..width {
                        let left = parent[idx(px, py + 1, pw)];
                        let right = parent[idx(px + 2, py + 1, pw)];
                        let up = parent[idx(px + 1, py, pw)];
                        let down = parent[idx(px + 1, py + 2, pw)];
                        let center = parent[idx(px + 1, py + 1, pw)];
                        out[idx(px, py, width)] = if center == 0
                            || left == 0
                            || right == 0
                            || up == 0
                            || down == 0
                            || center != left
                            || center != right
                            || center != up
                            || center != down
                        {
                            1
                        } else {
                            -1
                        };
                    }
                }
                out
            }
            LayerKind::RiverMix { secondary } => {
                let secondary = secondary.clone();
                let primary = self.primary.clone().expect("RiverMix primary");
                let biomes = get_area(&primary, x, z, width, height);
                let rivers = get_area(&secondary, x, z, width, height);
                let mut out = vec![0; (width * height) as usize];
                for index in 0..out.len() {
                    let biome = biomes[index];
                    let river = rivers[index];
                    out[index] = if biome == BIOME_OCEAN || biome == BIOME_DEEP_OCEAN {
                        biome
                    } else if river >= 0 {
                        if biome == BIOME_SNOWY || biome == BIOME_FROZEN {
                            BIOME_FROZEN_RIVER
                        } else {
                            BIOME_RIVER
                        }
                    } else {
                        biome
                    };
                }
                out
            }
            LayerKind::Voronoi => {
                let primary = self.primary.clone().expect("Voronoi primary");
                let parent_x = (x - 2).div_euclid(CELL_SCALE);
                let parent_z = (z - 2).div_euclid(CELL_SCALE);
                let parent_w = width.div_euclid(CELL_SCALE) + 3;
                let parent_h = height.div_euclid(CELL_SCALE) + 3;
                let parent = get_area(&primary, parent_x, parent_z, parent_w, parent_h);

                let expanded_w = parent_w * CELL_SCALE;
                let expanded_h = parent_h * CELL_SCALE;
                let mut expanded = vec![0; (expanded_w * expanded_h) as usize];
                for py in 0..parent_h - 1 {
                    for px in 0..parent_w - 1 {
                        let ul = parent[idx(px, py, parent_w)];
                        let ur = parent[idx(px + 1, py, parent_w)];
                        let dl = parent[idx(px, py + 1, parent_w)];
                        let dr = parent[idx(px + 1, py + 1, parent_w)];

                        let jitter = CELL_SCALE as f64 * 0.8;
                        let mut a = self
                            .random_for((parent_x + px) * CELL_SCALE, (parent_z + py) * CELL_SCALE);
                        let mut b = self.random_for(
                            (parent_x + px + 1) * CELL_SCALE,
                            (parent_z + py) * CELL_SCALE,
                        );
                        let mut c = self.random_for(
                            (parent_x + px) * CELL_SCALE,
                            (parent_z + py + 1) * CELL_SCALE,
                        );
                        let mut d = self.random_for(
                            (parent_x + px + 1) * CELL_SCALE,
                            (parent_z + py + 1) * CELL_SCALE,
                        );
                        let x0 = a.next_offset(jitter);
                        let z0 = a.next_offset(jitter);
                        let x1 = CELL_SCALE as f64 + b.next_offset(jitter);
                        let z1 = b.next_offset(jitter);
                        let x2 = c.next_offset(jitter);
                        let z2 = CELL_SCALE as f64 + c.next_offset(jitter);
                        let x3 = CELL_SCALE as f64 + d.next_offset(jitter);
                        let z3 = CELL_SCALE as f64 + d.next_offset(jitter);

                        for sub_z in 0..CELL_SCALE {
                            for sub_x in 0..CELL_SCALE {
                                let d0 = sq(sub_x as f64 - x0) + sq(sub_z as f64 - z0);
                                let d1 = sq(sub_x as f64 - x1) + sq(sub_z as f64 - z1);
                                let d2 = sq(sub_x as f64 - x2) + sq(sub_z as f64 - z2);
                                let d3 = sq(sub_x as f64 - x3) + sq(sub_z as f64 - z3);
                                let chosen = if d0 < d1 && d0 < d2 && d0 < d3 {
                                    ul
                                } else if d1 < d0 && d1 < d2 && d1 < d3 {
                                    ur
                                } else if d2 < d0 && d2 < d1 && d2 < d3 {
                                    dl
                                } else {
                                    dr
                                };
                                expanded[idx(
                                    px * CELL_SCALE + sub_x,
                                    py * CELL_SCALE + sub_z,
                                    expanded_w,
                                )] = chosen;
                            }
                        }
                    }
                }

                let mut out = vec![0; (width * height) as usize];
                let off_x = (x - 2).rem_euclid(CELL_SCALE);
                let off_z = (z - 2).rem_euclid(CELL_SCALE);
                for py in 0..height {
                    let source = ((py + off_z) * expanded_w + off_x) as usize;
                    let target = (py * width) as usize;
                    out[target..target + width as usize]
                        .copy_from_slice(&expanded[source..source + width as usize]);
                }
                out
            }
        }
    }

    fn generate_zoom(&mut self, x: i32, z: i32, width: i32, height: i32, fuzzy: bool) -> Vec<i32> {
        let primary = self.primary.clone().expect("Zoom primary");
        let parent_x = x.div_euclid(2);
        let parent_z = z.div_euclid(2);
        let parent_w = width.div_euclid(2) + 3;
        let parent_h = height.div_euclid(2) + 3;
        let parent = get_area(&primary, parent_x, parent_z, parent_w, parent_h);

        let zoom_w = parent_w * 2;
        let zoom_h = parent_h * 2;
        let mut zoomed = vec![0; (zoom_w * zoom_h) as usize];

        for py in 0..parent_h - 1 {
            for px in 0..parent_w - 1 {
                let ul = parent[idx(px, py, parent_w)];
                let ur = parent[idx(px + 1, py, parent_w)];
                let dl = parent[idx(px, py + 1, parent_w)];
                let dr = parent[idx(px + 1, py + 1, parent_w)];
                let mut rnd = self.random_for((parent_x + px) << 1, (parent_z + py) << 1);

                let zx = px << 1;
                let zy = py << 1;
                zoomed[idx(zx, zy, zoom_w)] = ul;
                zoomed[idx(zx + 1, zy, zoom_w)] = if fuzzy {
                    rnd.pick(ul, ur)
                } else if rnd.next_int(2) == 0 {
                    ul
                } else {
                    ur
                };
                zoomed[idx(zx, zy + 1, zoom_w)] = if fuzzy {
                    rnd.pick(ul, dl)
                } else if rnd.next_int(2) == 0 {
                    ul
                } else {
                    dl
                };
                zoomed[idx(zx + 1, zy + 1, zoom_w)] = if fuzzy {
                    rnd.pick4(ul, ur, dl, dr)
                } else {
                    choose_majority(&mut rnd, ul, ur, dl, dr)
                };
            }
        }

        let mut out = vec![0; (width * height) as usize];
        let off_x = x.rem_euclid(2);
        let off_z = z.rem_euclid(2);
        for py in 0..height {
            let source = ((py + off_z) * zoom_w + off_x) as usize;
            let target = (py * width) as usize;
            out[target..target + width as usize]
                .copy_from_slice(&zoomed[source..source + width as usize]);
        }
        out
    }
}

fn choose_majority(rnd: &mut LegacyRandom, a: i32, b: i32, c: i32, d: i32) -> i32 {
    if a == b || a == c || a == d {
        return a;
    }
    if b == c || b == d {
        return b;
    }
    if c == d {
        return c;
    }
    match rnd.next_int(4) {
        0 => a,
        1 => b,
        2 => c,
        _ => d,
    }
}

fn pick_cold_biome(rnd: &mut LegacyRandom, config: RuntimeConfig) -> i32 {
    let roll = rnd.next_int(100);
    if roll < 46 + java_round(config.snow() * 18.0) as i32 {
        return BIOME_SNOWY;
    }
    if roll < 78 + java_round(config.rockiness() * 10.0) as i32 {
        return BIOME_FROZEN;
    }
    BIOME_ROCKY
}

fn pick_temperate_biome(rnd: &mut LegacyRandom, config: RuntimeConfig) -> i32 {
    let plains = 22;
    let mixed = 16;
    let forest = 16 + java_round(config.forests() * 18.0) as i32;
    let rocky = 10 + java_round(config.rockiness() * 18.0) as i32;
    let desert = 10 + java_round(config.sand() * 18.0) as i32;
    let clay = 6 + java_round(config.erosion_strength() * 10.0) as i32;
    let wet = 10 + java_round(config.forests() * 10.0) as i32;
    let volcanic = 2 + java_round(config.volcanoes() * 12.0) as i32;
    let total = plains + mixed + forest + rocky + desert + clay + wet + volcanic;
    let mut roll = rnd.next_int(total);
    roll -= plains;
    if roll < 0 {
        return BIOME_PLAINS;
    }
    roll -= mixed;
    if roll < 0 {
        return BIOME_MIXED;
    }
    roll -= forest;
    if roll < 0 {
        return BIOME_FOREST;
    }
    roll -= rocky;
    if roll < 0 {
        return BIOME_ROCKY;
    }
    roll -= desert;
    if roll < 0 {
        return BIOME_DESERT;
    }
    roll -= clay;
    if roll < 0 {
        return BIOME_CLAY;
    }
    roll -= wet;
    if roll < 0 {
        return BIOME_WET;
    }
    BIOME_VOLCANIC
}

fn has_land(values: &[i32]) -> bool {
    values
        .iter()
        .any(|&value| value != LAND_OCEAN && value != LAND_DEEP_OCEAN)
}

fn count_ocean(values: &[i32]) -> i32 {
    values
        .iter()
        .filter(|&&value| value == LAND_OCEAN || value == LAND_DEEP_OCEAN)
        .count() as i32
}

fn choose_land_neighbour(rnd: &mut LegacyRandom, values: &[i32]) -> i32 {
    let mut selected = LAND_PLAINS;
    let mut options = 0;
    for &value in values {
        if value != LAND_OCEAN && value != LAND_DEEP_OCEAN {
            options += 1;
            if rnd.next_int(options) == 0 {
                selected = if value == LAND_SNOW {
                    LAND_SNOW
                } else {
                    LAND_PLAINS
                };
            }
        }
    }
    selected
}

fn is_ocean(value: i32) -> bool {
    value == BIOME_OCEAN || value == BIOME_DEEP_OCEAN
}

struct LegacyRandom {
    state: i64,
}

impl LegacyRandom {
    fn next_int(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "bound debe ser positivo");
        self.state = self
            .state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (((self.state as u64) >> 24) % bound as u64) as i32
    }

    fn pick(&mut self, a: i32, b: i32) -> i32 {
        if self.next_int(2) == 0 { a } else { b }
    }

    fn pick4(&mut self, a: i32, b: i32, c: i32, d: i32) -> i32 {
        match self.next_int(4) {
            0 => a,
            1 => b,
            2 => c,
            _ => d,
        }
    }

    fn next_offset(&mut self, scale: f64) -> f64 {
        (self.next_int(1024) as f64 / 1024.0 - 0.5) * scale
    }
}

fn idx(x: i32, y: i32, width: i32) -> usize {
    (x + y * width) as usize
}

fn variant(world_x: i32, world_z: i32, family: &str) -> String {
    let value = ((world_x as i64)
        .wrapping_mul(31)
        .wrapping_add((world_z as i64).wrapping_mul(17)))
    .wrapping_abs()
        % 3;
    let value = value as i32;
    match family {
        "grass" => match value {
            0 => "grass (A)",
            1 => "grass (B)",
            _ => "grass (C)",
        },
        "sandstone" => match value {
            0 => "sandstone (A)",
            1 => "sandstone (B)",
            _ => "sandstone (C)",
        },
        "snow" => match value {
            0 => "snow (A)",
            1 => "snow (B)",
            _ => "snow (C)",
        },
        "snow layer" => match value {
            0 => "snow layer (A)",
            1 => "snow layer (B)",
            _ => "snow layer (C)",
        },
        _ => family,
    }
    .to_string()
}

fn fbm(seed: i64, x: f64, z: f64, octaves: i32) -> f64 {
    let mut amplitude = 0.5;
    let mut frequency = 1.0;
    let mut sum = 0.0;
    let mut norm = 0.0;
    for i in 0..octaves {
        sum += noise01(
            seed.wrapping_add((i as i64).wrapping_mul(131)),
            x * frequency,
            z * frequency,
        ) * amplitude;
        norm += amplitude;
        amplitude *= 0.5;
        frequency *= 2.0;
    }
    if norm == 0.0 { 0.0 } else { sum / norm }
}

fn ridged(seed: i64, x: f64, z: f64, octaves: i32) -> f64 {
    let value = fbm(seed, x, z, octaves);
    1.0 - (value * 2.0 - 1.0).abs()
}

fn noise01(seed: i64, x: f64, z: f64) -> f64 {
    let ix = x.floor();
    let iz = z.floor();
    let mut fx = x - ix;
    let mut fz = z - iz;
    fx = fx * fx * (3.0 - 2.0 * fx);
    fz = fz * fz * (3.0 - 2.0 * fz);

    let a = hash(seed, ix, iz);
    let b = hash(seed, ix + 1.0, iz);
    let c = hash(seed, ix, iz + 1.0);
    let d = hash(seed, ix + 1.0, iz + 1.0);
    lerp(lerp(a, b, fx), lerp(c, d, fx), fz)
}

fn hash(seed: i64, x: f64, z: f64) -> f64 {
    let n = (x * 127.1 + z * 311.7 + seed as f64 * 0.0017).sin() * 43758.5453123;
    n - n.floor()
}

fn mix_seed(a: i64, b: i64) -> i64 {
    let mut mixed = a;
    mixed ^= b
        .wrapping_add(0x9E37_79B9_7F4A_7C15u64 as i64)
        .wrapping_add(mixed.wrapping_shl(6))
        .wrapping_add(((mixed as u64) >> 2) as i64);
    mixed = mixed.wrapping_mul(6_364_136_223_846_793_005);
    mixed.wrapping_add(1_442_695_040_888_963_407)
}

fn java_round(value: f64) -> i64 {
    if value.is_nan() {
        0
    } else {
        (value + 0.5).floor() as i64
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn clamp(value: f64, min: f64, max: f64) -> f64 {
    value.max(min).min(max)
}

fn sq(value: f64) -> f64 {
    value * value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_defaults_match_java_config() {
        let designer = DesignerValues::default();
        assert_eq!(0.48, designer.ocean);
        assert_eq!(0.50, designer.biome_size);
        assert_eq!(0.34, designer.micro_detail);
        let pipeline = PipelineValues::default();
        assert!(pipeline.enable_fuzzy_zoom);
        assert!(pipeline.enable_deep_ocean);
        assert!(pipeline.enable_voronoi);
    }

    #[test]
    fn biome_ids_and_names_match_java() {
        assert_eq!(
            "Frozen Ocean",
            LegacyPipeline::biome_name(BIOME_DEEP_OCEAN, 0.21)
        );
        assert_eq!(
            "Deep Ocean",
            LegacyPipeline::biome_name(BIOME_DEEP_OCEAN, 0.22)
        );
        assert_eq!("Snowy Plains", LegacyPipeline::biome_name(BIOME_SNOWY, 0.0));
        assert_eq!("Grassy Plains", LegacyPipeline::biome_name(999, 0.0));
        assert!(LegacyPipeline::is_land(BIOME_PLAINS));
        assert!(!LegacyPipeline::is_land(BIOME_RIVER));
        assert!(!LegacyPipeline::is_land(BIOME_FROZEN_RIVER));
        assert!(LegacyPipeline::is_ocean(BIOME_OCEAN));
    }

    #[test]
    fn variant_wraps_like_java() {
        assert_eq!(variant(0, 0, "grass"), "grass (A)");
        assert_eq!(variant(1, 0, "sandstone"), "sandstone (B)");
        assert_eq!(variant(2, 0, "snow"), "snow (C)");
        assert_eq!(variant(0, 0, "other"), "other");
    }
}
