//! Generación de chunks: mundo plano, ruido procedural, reglas de superficie.

pub mod flat;
pub mod legacy;
pub mod noise;
pub mod procedural;
pub mod surface;

pub use flat::{FlatChunkGenerator, WorldType, generate_flat_chunk, suggest_flat_spawn_point};
pub use legacy::{DesignerValues, LegacyGenLayerSampler, PipelineValues, RuntimeConfig, Sample};
pub use noise::ProceduralNoise;
pub use procedural::OdeugProceduralChunkGenerator;
pub use surface::{BiomeSurfaceRule, ColumnContext, ResolvedSurfaceColumn, SurfaceRuleResolver};

pub use crate::generation_config::NoBoxelChunkGenerator;
