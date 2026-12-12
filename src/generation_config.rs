//! Port de la configuración del generador Legacy de Java.
//!
//! Incluye [`LegacyGenLayerConfig`], sus secciones [`Designer`], [`Pipeline`] y
//! [`Metadata`], la validación, el IO JSON y las rutas de
//! `world.generation.procedural.config`. También se portan [`WorldType`] y
//! [`FlatChunkGenerator`].
//!
//! El IO reproduce el parser laxo de Java basado en expresiones regulares (no
//! es un parser JSON estricto), el formato con cuatro decimales y la semántica
//! de los errores de `LegacyGenLayerConfigIO`. Los dobles se comparan como
//! `Double.compare`, por lo que `NaN` es igual a `NaN` y `-0.0` no es igual a
//! `0.0`.

use std::cmp::Ordering;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::world::block::BlockId;
use crate::world::chunk::{CHUNK_SIZE, VoxelChunk};

pub const FORMAT: &str = "odeug_legacy_genlayer_config";
pub const GENERATOR_ID: &str = "legacy_genlayer_odeug";
pub const CURRENT_VERSION: i32 = 1;
pub const DEFAULT_SEED_MODE: &str = "world_input";

const FNV_OFFSET_BASIS: i64 = 1_469_598_103_934_665_603;
const FNV_PRIME: i64 = 1_099_511_628_211;

// ---------------------------------------------------------------------------
// Utilidades con semántica de Java
// ---------------------------------------------------------------------------

/// `Character.isWhitespace` de Java: espacios Unicode que no son espacios
/// duros (U+00A0, U+2007, U+202F) más los controles usados por `isBlank`.
fn java_is_whitespace(ch: char) -> bool {
    matches!(
        ch,
        '\u{0009}'..='\u{000D}'
            | '\u{001C}'..='\u{001F}'
            | '\u{0020}'
            | '\u{1680}'
            | '\u{2000}'..='\u{2006}'
            | '\u{2008}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{205F}'
            | '\u{3000}'
    )
}

/// Equivalente a `String.isBlank()`.
fn is_blank_java(value: &str) -> bool {
    value.chars().all(java_is_whitespace)
}

/// Equivalente a `String.trim()`: elimina caracteres `<= U+0020` en los
/// extremos, no todo el espacio Unicode.
fn trim_java(value: &str) -> &str {
    value.trim_matches(|ch: char| (ch as u32) <= 0x20)
}

/// Expone [`is_blank_java`] para los módulos que replican `String.isBlank()`.
pub fn java_is_blank(value: &str) -> bool {
    is_blank_java(value)
}

/// Expone [`trim_java`] para los módulos que replican `String.trim()`.
pub fn java_trim(value: &str) -> &str {
    trim_java(value)
}

/// `Odeug.resolveWorldSeed`: entero decimal, o hash FNV-1a de los `char` Java
/// cuando el texto no es un `long` válido.
///
/// El texto vacío o en blanco usa `random_fallback`, que en Java proviene de
/// `ThreadLocalRandom.current().nextLong()`. El hash recorre unidades UTF-16
/// para conservar el comportamiento de `String.toCharArray()` en pares
/// sustitutos.
pub fn resolve_world_seed(text: &str, random_fallback: i64) -> i64 {
    if is_blank_java(text) {
        return random_fallback;
    }
    let trimmed = trim_java(text);
    if let Ok(seed) = trimmed.parse::<i64>() {
        return seed;
    }
    let mut hash = 0xcbf29ce484222325_u64 as i64;
    for unit in trimmed.encode_utf16() {
        hash ^= unit as i64;
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// `Math.min(double, double)`: propaga NaN y conserva el cero negativo.
fn java_min_f64(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    if a == b {
        if a == 0.0 && (a.is_sign_negative() || b.is_sign_negative()) {
            return -0.0;
        }
        return a;
    }
    if a < b { a } else { b }
}

/// `Math.max(double, double)`: propaga NaN y conserva el cero positivo.
fn java_max_f64(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    if a == b {
        if a == 0.0 && (a.is_sign_positive() || b.is_sign_positive()) {
            return 0.0;
        }
        return a;
    }
    if a > b { a } else { b }
}

/// `Double.compare`: todos los NaN son iguales y `-0.0 < 0.0`.
fn java_double_compare(a: f64, b: f64) -> Ordering {
    if a < b {
        return Ordering::Less;
    }
    if a > b {
        return Ordering::Greater;
    }
    fn canonical_bits(value: f64) -> i64 {
        if value.is_nan() {
            0x7ff8_0000_0000_0000u64 as i64
        } else {
            value.to_bits() as i64
        }
    }
    canonical_bits(a).cmp(&canonical_bits(b))
}

/// `Float.compare`: todos los NaN son iguales y `-0.0 < 0.0`.
fn java_float_compare(a: f32, b: f32) -> Ordering {
    if a < b {
        return Ordering::Less;
    }
    if a > b {
        return Ordering::Greater;
    }
    fn canonical_bits(value: f32) -> i32 {
        if value.is_nan() {
            0x7fc0_0000u32 as i32
        } else {
            value.to_bits() as i32
        }
    }
    canonical_bits(a).cmp(&canonical_bits(b))
}

fn clamp01(value: f64, name: &str, warnings: &mut Vec<String>) -> f64 {
    let clamped = java_max_f64(0.0, java_min_f64(1.0, value));
    if java_double_compare(clamped, value) != Ordering::Equal {
        warnings.push(format!(
            "Parameter '{name}' was out of range and was clamped."
        ));
    }
    clamped
}

/// `Math.round(double)` con saturación a los límites de `long`.
fn java_math_round(value: f64) -> i64 {
    if value.is_nan() {
        return 0;
    }
    let limit = 9_223_372_036_854_775_808.0; // 2^63
    if value >= limit {
        return i64::MAX;
    }
    if value <= -limit {
        return i64::MIN;
    }
    (value + 0.5).floor() as i64
}

/// `String.format(Locale.US, "%.4f", value)`.
///
/// Java redondea el valor binario exacto con `HALF_UP`; formatear con Rust
/// directamente usaría empates al par. Se calcula el entero `value * 10000`
/// de forma exacta a partir de la mantisa para reproducir el redondeo.
fn format_fixed_4(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value == f64::INFINITY {
        return "Infinity".to_owned();
    }
    if value == f64::NEG_INFINITY {
        return "-Infinity".to_owned();
    }
    if value == 0.0 {
        return if value.is_sign_negative() {
            "-0.0000".to_owned()
        } else {
            "0.0000".to_owned()
        };
    }

    let negative = value.is_sign_negative();
    let magnitude = value.abs();
    let bits = magnitude.to_bits();
    let exponent_bits = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & ((1u64 << 52) - 1);
    let (mantissa, exponent) = if exponent_bits == 0 {
        (fraction, -1074)
    } else {
        ((1u64 << 52) | fraction, exponent_bits - 1075)
    };

    let scaled = mantissa as u128 * 10_000u128;
    let scaled_four_decimals = if exponent >= 0 {
        match scaled.checked_shl(exponent as u32) {
            Some(scaled) => scaled,
            None => return format!("{magnitude:.4}"),
        }
    } else {
        let shift = (-exponent) as u32;
        if shift >= 128 {
            0
        } else {
            let denominator = 1u128 << shift;
            let mut quotient = scaled / denominator;
            let remainder = scaled % denominator;
            if remainder * 2 >= denominator {
                quotient += 1;
            }
            quotient
        }
    };

    let whole = scaled_four_decimals / 10_000;
    let fraction = scaled_four_decimals % 10_000;
    let text = format!("{whole}.{fraction:04}");
    if negative { format!("-{text}") } else { text }
}

/// Instante UTC con el mismo formato que `Instant.toString()`.
///
/// Java suele exponer precisión de microsegundos en `Instant.now()`, así que
/// se descartan los nanosegundos sobrantes y se usan grupos de 0, 3, 6 o 9
/// dígitos fraccionarios.
fn now_instant() -> String {
    let (seconds, nanos) = match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => (duration.as_secs() as i64, duration.subsec_nanos()),
        Err(error) => {
            let duration = error.duration();
            let secs = duration.as_secs() as i64;
            if duration.subsec_nanos() == 0 {
                (-secs, 0)
            } else {
                (-secs - 1, 1_000_000_000 - duration.subsec_nanos())
            }
        }
    };
    format_instant(seconds, nanos / 1_000 * 1_000)
}

fn format_instant(seconds: i64, nanos: u32) -> String {
    let days = seconds.div_euclid(86_400);
    let second_of_day = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = second_of_day / 3_600;
    let minute = (second_of_day % 3_600) / 60;
    let second = second_of_day % 60;

    let fraction = if nanos == 0 {
        String::new()
    } else if nanos % 1_000_000 == 0 {
        format!(".{:03}", nanos / 1_000_000)
    } else if nanos % 1_000 == 0 {
        format!(".{:06}", nanos / 1_000)
    } else {
        format!(".{nanos:09}")
    };

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}{fraction}Z")
}

/// Algoritmo `civil_from_days` de Howard Hinnant (días desde 1970-01-01).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    if month <= 2 {
        year += 1;
    }
    (year, month, day)
}

// ---------------------------------------------------------------------------
// Modelo de configuración
// ---------------------------------------------------------------------------

/// `LegacyGenLayerConfig.Designer`.
#[derive(Clone, Copy, Debug)]
pub struct Designer {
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

impl Designer {
    #[allow(clippy::too_many_arguments)]
    pub const fn new(
        ocean: f64,
        mountains: f64,
        snow: f64,
        forests: f64,
        caves: f64,
        sand: f64,
        rockiness: f64,
        volcanoes: f64,
        biome_size: f64,
        water_level: f64,
        naturality: f64,
        erosion_strength: f64,
        coast_organic: f64,
        river_strength: f64,
        micro_detail: f64,
    ) -> Self {
        Self {
            ocean,
            mountains,
            snow,
            forests,
            caves,
            sand,
            rockiness,
            volcanoes,
            biome_size,
            water_level,
            naturality,
            erosion_strength,
            coast_organic,
            river_strength,
            micro_detail,
        }
    }

    pub const fn defaults() -> Self {
        Self::new(
            0.48, 0.54, 0.24, 0.52, 0.38, 0.32, 0.36, 0.08, 0.50, 0.50, 0.74, 0.58, 0.62, 0.46,
            0.34,
        )
    }

    pub const fn ocean(&self) -> f64 {
        self.ocean
    }

    pub const fn mountains(&self) -> f64 {
        self.mountains
    }

    pub const fn snow(&self) -> f64 {
        self.snow
    }

    pub const fn forests(&self) -> f64 {
        self.forests
    }

    pub const fn caves(&self) -> f64 {
        self.caves
    }

    pub const fn sand(&self) -> f64 {
        self.sand
    }

    pub const fn rockiness(&self) -> f64 {
        self.rockiness
    }

    pub const fn volcanoes(&self) -> f64 {
        self.volcanoes
    }

    pub const fn biome_size(&self) -> f64 {
        self.biome_size
    }

    pub const fn water_level(&self) -> f64 {
        self.water_level
    }

    pub const fn naturality(&self) -> f64 {
        self.naturality
    }

    pub const fn erosion_strength(&self) -> f64 {
        self.erosion_strength
    }

    pub const fn coast_organic(&self) -> f64 {
        self.coast_organic
    }

    pub const fn river_strength(&self) -> f64 {
        self.river_strength
    }

    pub const fn micro_detail(&self) -> f64 {
        self.micro_detail
    }
}

// Los `record` de Java comparan sus componentes double con `Double.compare`.
impl PartialEq for Designer {
    fn eq(&self, other: &Self) -> bool {
        java_double_compare(self.ocean, other.ocean) == Ordering::Equal
            && java_double_compare(self.mountains, other.mountains) == Ordering::Equal
            && java_double_compare(self.snow, other.snow) == Ordering::Equal
            && java_double_compare(self.forests, other.forests) == Ordering::Equal
            && java_double_compare(self.caves, other.caves) == Ordering::Equal
            && java_double_compare(self.sand, other.sand) == Ordering::Equal
            && java_double_compare(self.rockiness, other.rockiness) == Ordering::Equal
            && java_double_compare(self.volcanoes, other.volcanoes) == Ordering::Equal
            && java_double_compare(self.biome_size, other.biome_size) == Ordering::Equal
            && java_double_compare(self.water_level, other.water_level) == Ordering::Equal
            && java_double_compare(self.naturality, other.naturality) == Ordering::Equal
            && java_double_compare(self.erosion_strength, other.erosion_strength) == Ordering::Equal
            && java_double_compare(self.coast_organic, other.coast_organic) == Ordering::Equal
            && java_double_compare(self.river_strength, other.river_strength) == Ordering::Equal
            && java_double_compare(self.micro_detail, other.micro_detail) == Ordering::Equal
    }
}

impl Default for Designer {
    fn default() -> Self {
        Self::defaults()
    }
}

/// `LegacyGenLayerConfig.Pipeline`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pipeline {
    pub enable_fuzzy_zoom: bool,
    pub enable_deep_ocean: bool,
    pub enable_voronoi: bool,
}

impl Pipeline {
    pub const fn new(
        enable_fuzzy_zoom: bool,
        enable_deep_ocean: bool,
        enable_voronoi: bool,
    ) -> Self {
        Self {
            enable_fuzzy_zoom,
            enable_deep_ocean,
            enable_voronoi,
        }
    }

    pub const fn defaults() -> Self {
        Self::new(true, true, true)
    }

    pub const fn enable_fuzzy_zoom(&self) -> bool {
        self.enable_fuzzy_zoom
    }

    pub const fn enable_deep_ocean(&self) -> bool {
        self.enable_deep_ocean
    }

    pub const fn enable_voronoi(&self) -> bool {
        self.enable_voronoi
    }
}

impl Default for Pipeline {
    fn default() -> Self {
        Self::defaults()
    }
}

/// `LegacyGenLayerConfig.Metadata`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Metadata {
    pub created_by: String,
    pub created_at: String,
    pub last_modified: String,
    pub notes: String,
}

impl Metadata {
    pub fn new(
        created_by: impl Into<String>,
        created_at: impl Into<String>,
        last_modified: impl Into<String>,
        notes: impl Into<String>,
    ) -> Self {
        Self {
            created_by: created_by.into(),
            created_at: created_at.into(),
            last_modified: last_modified.into(),
            notes: notes.into(),
        }
    }

    pub fn defaults() -> Self {
        let now = now_instant();
        Self::new("Odeug Procedural Studio", now.clone(), now, "")
    }

    pub fn created_by(&self) -> &str {
        &self.created_by
    }

    pub fn created_at(&self) -> &str {
        &self.created_at
    }

    pub fn last_modified(&self) -> &str {
        &self.last_modified
    }

    pub fn notes(&self) -> &str {
        &self.notes
    }

    /// Actualiza `last_modified` conservando la creación cuando existe.
    pub fn touch(&self) -> Self {
        let created_at = if is_blank_java(&self.created_at) {
            now_instant()
        } else {
            self.created_at.clone()
        };
        let last_modified = now_instant();
        Self::new(
            if is_blank_java(&self.created_by) {
                "Odeug Procedural Studio".to_owned()
            } else {
                self.created_by.clone()
            },
            created_at,
            last_modified,
            self.notes.clone(),
        )
    }
}

impl Default for Metadata {
    fn default() -> Self {
        Self::defaults()
    }
}

/// `LegacyGenLayerConfig`.
#[derive(Clone, Debug, PartialEq)]
pub struct LegacyGenLayerConfig {
    pub format: String,
    pub version: i32,
    pub generator_id: String,
    pub preset_name: String,
    pub seed_mode: String,
    pub preview_seed: Option<i64>,
    pub designer: Option<Designer>,
    pub pipeline: Option<Pipeline>,
    pub metadata: Option<Metadata>,
}

impl LegacyGenLayerConfig {
    pub const FORMAT: &'static str = FORMAT;
    pub const GENERATOR_ID: &'static str = GENERATOR_ID;
    pub const CURRENT_VERSION: i32 = CURRENT_VERSION;
    pub const DEFAULT_SEED_MODE: &'static str = DEFAULT_SEED_MODE;

    #[allow(clippy::too_many_arguments)]
    pub fn new(
        format: impl Into<String>,
        version: i32,
        generator_id: impl Into<String>,
        preset_name: impl Into<String>,
        seed_mode: impl Into<String>,
        preview_seed: Option<i64>,
        designer: Option<Designer>,
        pipeline: Option<Pipeline>,
        metadata: Option<Metadata>,
    ) -> Self {
        Self {
            format: format.into(),
            version,
            generator_id: generator_id.into(),
            preset_name: preset_name.into(),
            seed_mode: seed_mode.into(),
            preview_seed,
            designer,
            pipeline,
            metadata,
        }
    }

    pub fn defaults() -> Self {
        Self::new(
            FORMAT,
            CURRENT_VERSION,
            GENERATOR_ID,
            "Suave y natural",
            DEFAULT_SEED_MODE,
            None,
            Some(Designer::defaults()),
            Some(Pipeline::defaults()),
            Some(Metadata::defaults()),
        )
    }

    pub fn with_metadata(self, metadata: Option<Metadata>) -> Self {
        Self { metadata, ..self }
    }

    pub fn with_preview_seed(self, preview_seed: Option<i64>) -> Self {
        Self {
            preview_seed,
            ..self
        }
    }

    pub fn format(&self) -> &str {
        &self.format
    }

    pub fn version(&self) -> i32 {
        self.version
    }

    pub fn generator_id(&self) -> &str {
        &self.generator_id
    }

    pub fn preset_name(&self) -> &str {
        &self.preset_name
    }

    pub fn seed_mode(&self) -> &str {
        &self.seed_mode
    }

    pub fn preview_seed(&self) -> Option<i64> {
        self.preview_seed
    }

    pub fn designer(&self) -> Option<&Designer> {
        self.designer.as_ref()
    }

    pub fn pipeline(&self) -> Option<&Pipeline> {
        self.pipeline.as_ref()
    }

    pub fn metadata(&self) -> Option<&Metadata> {
        self.metadata.as_ref()
    }

    /// Firma estable usada por la caché de samplers Legacy.
    pub fn signature(&self) -> i64 {
        let designer = self
            .designer
            .as_ref()
            .expect("designer nulo al calcular la firma");
        let pipeline = self
            .pipeline
            .as_ref()
            .expect("pipeline nulo al calcular la firma");

        let mut hash = FNV_OFFSET_BASIS;
        hash = mix_int(hash, self.version);
        hash = mix_str(hash, &self.preset_name);
        hash = mix_str(hash, &self.seed_mode);
        hash = mix_double(hash, designer.ocean);
        hash = mix_double(hash, designer.mountains);
        hash = mix_double(hash, designer.snow);
        hash = mix_double(hash, designer.forests);
        hash = mix_double(hash, designer.caves);
        hash = mix_double(hash, designer.sand);
        hash = mix_double(hash, designer.rockiness);
        hash = mix_double(hash, designer.volcanoes);
        hash = mix_double(hash, designer.biome_size);
        hash = mix_double(hash, designer.water_level);
        hash = mix_double(hash, designer.naturality);
        hash = mix_double(hash, designer.erosion_strength);
        hash = mix_double(hash, designer.coast_organic);
        hash = mix_double(hash, designer.river_strength);
        hash = mix_double(hash, designer.micro_detail);
        hash = mix_bool(hash, pipeline.enable_fuzzy_zoom);
        hash = mix_bool(hash, pipeline.enable_deep_ocean);
        hash = mix_bool(hash, pipeline.enable_voronoi);
        hash
    }
}

impl Default for LegacyGenLayerConfig {
    fn default() -> Self {
        Self::defaults()
    }
}

fn mix_str(mut hash: i64, value: &str) -> i64 {
    // Java itera `charAt`, es decir, unidades UTF-16 (pares sustitutos
    // incluidos), no escalares Unicode.
    for unit in value.encode_utf16() {
        hash ^= unit as i64;
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

fn mix_double(hash: i64, value: f64) -> i64 {
    hash.wrapping_mul(FNV_PRIME)
        .wrapping_add(java_math_round(value * 1000.0))
}

fn mix_int(hash: i64, value: i32) -> i64 {
    hash.wrapping_mul(FNV_PRIME).wrapping_add(value as i64)
}

fn mix_bool(hash: i64, value: bool) -> i64 {
    hash.wrapping_mul(FNV_PRIME).wrapping_add(i64::from(value))
}

// ---------------------------------------------------------------------------
// Validación
// ---------------------------------------------------------------------------

/// `LegacyGenLayerConfigValidator.ValidationResult`.
#[derive(Clone, Debug, PartialEq)]
pub struct ValidationResult {
    pub config: LegacyGenLayerConfig,
    pub warnings: Vec<String>,
    pub used_fallback: bool,
}

impl ValidationResult {
    pub fn config(&self) -> &LegacyGenLayerConfig {
        &self.config
    }

    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn used_fallback(&self) -> bool {
        self.used_fallback
    }
}

/// `LegacyGenLayerConfigValidator`.
pub struct LegacyGenLayerConfigValidator;

impl LegacyGenLayerConfigValidator {
    pub fn validate(input: Option<&LegacyGenLayerConfig>) -> ValidationResult {
        let mut warnings = Vec::new();
        let Some(input) = input else {
            warnings.push("Configuration was null. Using defaults.".to_owned());
            return ValidationResult {
                config: LegacyGenLayerConfig::defaults(),
                warnings,
                used_fallback: true,
            };
        };

        let defaults = LegacyGenLayerConfig::defaults();

        if input.format != FORMAT {
            warnings.push(format!(
                "Unknown config format '{}'. Falling back to defaults.",
                input.format
            ));
            return ValidationResult {
                config: defaults,
                warnings,
                used_fallback: true,
            };
        }

        if input.version != CURRENT_VERSION {
            warnings.push(format!(
                "Unsupported config version '{}'. Falling back to defaults.",
                input.version
            ));
            return ValidationResult {
                config: defaults,
                warnings,
                used_fallback: true,
            };
        }

        let generator_id = safe_string(&input.generator_id, GENERATOR_ID);
        if generator_id != GENERATOR_ID {
            warnings.push(format!(
                "Unknown generator id '{generator_id}'. Falling back to defaults."
            ));
            return ValidationResult {
                config: defaults,
                warnings,
                used_fallback: true,
            };
        }

        let default_designer = *defaults
            .designer
            .as_ref()
            .expect("defaults siempre contiene designer");
        let default_pipeline = *defaults
            .pipeline
            .as_ref()
            .expect("defaults siempre contiene pipeline");
        let default_metadata = defaults
            .metadata
            .as_ref()
            .expect("defaults siempre contiene metadata");

        let raw_designer = input.designer.unwrap_or(default_designer);
        let raw_pipeline = input.pipeline.unwrap_or(default_pipeline);
        let raw_metadata = input
            .metadata
            .clone()
            .unwrap_or_else(|| default_metadata.clone());

        let designer = Designer::new(
            clamp01(raw_designer.ocean, "ocean", &mut warnings),
            clamp01(raw_designer.mountains, "mountains", &mut warnings),
            clamp01(raw_designer.snow, "snow", &mut warnings),
            clamp01(raw_designer.forests, "forests", &mut warnings),
            clamp01(raw_designer.caves, "caves", &mut warnings),
            clamp01(raw_designer.sand, "sand", &mut warnings),
            clamp01(raw_designer.rockiness, "rockiness", &mut warnings),
            clamp01(raw_designer.volcanoes, "volcanoes", &mut warnings),
            clamp01(raw_designer.biome_size, "biomeSize", &mut warnings),
            clamp01(raw_designer.water_level, "waterLevel", &mut warnings),
            clamp01(raw_designer.naturality, "naturality", &mut warnings),
            clamp01(
                raw_designer.erosion_strength,
                "erosionStrength",
                &mut warnings,
            ),
            clamp01(raw_designer.coast_organic, "coastOrganic", &mut warnings),
            clamp01(raw_designer.river_strength, "riverStrength", &mut warnings),
            clamp01(raw_designer.micro_detail, "microDetail", &mut warnings),
        );

        let pipeline = Pipeline::new(
            raw_pipeline.enable_fuzzy_zoom,
            raw_pipeline.enable_deep_ocean,
            raw_pipeline.enable_voronoi,
        );

        let metadata = Metadata::new(
            safe_string(&raw_metadata.created_by, &default_metadata.created_by),
            safe_string(&raw_metadata.created_at, &default_metadata.created_at),
            safe_string(&raw_metadata.last_modified, &default_metadata.last_modified),
            safe_string(&raw_metadata.notes, ""),
        );

        let sanitized = LegacyGenLayerConfig::new(
            FORMAT,
            CURRENT_VERSION,
            GENERATOR_ID,
            safe_string(&input.preset_name, &defaults.preset_name),
            safe_string(&input.seed_mode, DEFAULT_SEED_MODE),
            input.preview_seed,
            Some(designer),
            Some(pipeline),
            Some(metadata),
        );

        ValidationResult {
            config: sanitized,
            warnings,
            used_fallback: false,
        }
    }
}

fn safe_string(value: &str, fallback: &str) -> String {
    if is_blank_java(value) {
        fallback.to_owned()
    } else {
        value.to_owned()
    }
}

// ---------------------------------------------------------------------------
// IO JSON
// ---------------------------------------------------------------------------

/// `LegacyGenLayerConfigIO.LoadResult`.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadResult {
    pub path: Option<PathBuf>,
    pub config: LegacyGenLayerConfig,
    pub warnings: Vec<String>,
    pub used_fallback: bool,
    pub existed: bool,
}

impl LoadResult {
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn config(&self) -> &LegacyGenLayerConfig {
        &self.config
    }

    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn used_fallback(&self) -> bool {
        self.used_fallback
    }

    pub fn existed(&self) -> bool {
        self.existed
    }

    pub fn warning_summary(&self) -> String {
        self.warnings.join(" | ")
    }
}

/// `LegacyGenLayerConfigIO`.
pub struct LegacyGenLayerConfigIo;

impl LegacyGenLayerConfigIo {
    pub fn write(path: &Path, config: &LegacyGenLayerConfig) -> io::Result<()> {
        Self::write_optional(path, Some(config))
    }

    pub fn write_optional(path: &Path, config: Option<&LegacyGenLayerConfig>) -> io::Result<()> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        // Java llama a prepareForWrite en write() y otra vez dentro de
        // toJson(), por lo que la marca de tiempo se actualiza dos veces.
        let prepared = Self::prepare_for_write(config);
        let json = Self::to_json(&prepared);
        fs::write(path, json)
    }

    pub fn read(path: &Path) -> io::Result<LegacyGenLayerConfig> {
        let content = fs::read_to_string(path)?;
        Ok(Self::parse(&content))
    }

    pub fn load_validated(path: Option<&Path>) -> LoadResult {
        let defaults = LegacyGenLayerConfig::defaults();
        let Some(path) = path else {
            return LoadResult {
                path: None,
                config: defaults,
                warnings: vec!["Config path was null. Using defaults.".to_owned()],
                used_fallback: true,
                existed: false,
            };
        };
        if !path.exists() {
            return LoadResult {
                path: Some(path.to_path_buf()),
                config: defaults,
                warnings: vec!["Config file was not found. Using defaults.".to_owned()],
                used_fallback: true,
                existed: false,
            };
        }
        match Self::read(path) {
            Ok(parsed) => {
                let validation = LegacyGenLayerConfigValidator::validate(Some(&parsed));
                LoadResult {
                    path: Some(path.to_path_buf()),
                    config: validation.config,
                    warnings: validation.warnings,
                    used_fallback: validation.used_fallback,
                    existed: true,
                }
            }
            Err(error) => LoadResult {
                path: Some(path.to_path_buf()),
                config: defaults,
                warnings: vec![format!("Failed to read config: {error}. Using defaults.")],
                used_fallback: true,
                existed: true,
            },
        }
    }

    pub fn parse(json: &str) -> LegacyGenLayerConfig {
        Self::parse_optional(Some(json))
    }

    pub fn parse_optional(json: Option<&str>) -> LegacyGenLayerConfig {
        let defaults = LegacyGenLayerConfig::defaults();
        let Some(json) = json else {
            return defaults;
        };
        if is_blank_java(json) {
            return defaults;
        }

        let designer_section = extract_object(json, "designer");
        let pipeline_section =
            extract_object(json, "legacy_pipeline").or_else(|| extract_object(json, "pipeline"));
        let metadata_section = extract_object(json, "metadata");

        let default_designer = *defaults
            .designer
            .as_ref()
            .expect("defaults siempre contiene designer");
        let default_pipeline = *defaults
            .pipeline
            .as_ref()
            .expect("defaults siempre contiene pipeline");
        let default_metadata = defaults
            .metadata
            .as_ref()
            .expect("defaults siempre contiene metadata");

        LegacyGenLayerConfig::new(
            find_string(json, "format", &defaults.format),
            find_int(json, "version", defaults.version),
            find_string(json, "generator_id", &defaults.generator_id),
            find_string(json, "preset_name", &defaults.preset_name),
            find_string(json, "seed_mode", &defaults.seed_mode),
            find_nullable_long(json, "preview_seed"),
            Some(parse_designer(
                designer_section.as_deref(),
                &default_designer,
            )),
            Some(parse_pipeline(
                pipeline_section.as_deref(),
                &default_pipeline,
            )),
            Some(parse_metadata(
                metadata_section.as_deref(),
                default_metadata,
            )),
        )
    }

    pub fn to_json(config: &LegacyGenLayerConfig) -> String {
        Self::to_json_optional(Some(config))
    }

    pub fn to_json_optional(config: Option<&LegacyGenLayerConfig>) -> String {
        let value = Self::prepare_for_write(config);
        let designer = value
            .designer
            .as_ref()
            .expect("configuración preparada sin designer");
        let pipeline = value
            .pipeline
            .as_ref()
            .expect("configuración preparada sin pipeline");
        let metadata = value
            .metadata
            .as_ref()
            .expect("configuración preparada sin metadata");

        let mut builder = String::with_capacity(1024);
        builder.push_str("{\n");
        append_string(&mut builder, 1, "format", &value.format, true);
        append_number(&mut builder, 1, "version", value.version, true);
        append_string(&mut builder, 1, "generator_id", &value.generator_id, true);
        append_string(&mut builder, 1, "preset_name", &value.preset_name, true);
        append_string(&mut builder, 1, "seed_mode", &value.seed_mode, true);
        append_nullable_number(&mut builder, 1, "preview_seed", value.preview_seed, true);

        builder.push_str(&indent(1));
        builder.push_str("\"designer\": {\n");
        append_decimal(&mut builder, 2, "ocean", designer.ocean, true);
        append_decimal(&mut builder, 2, "mountains", designer.mountains, true);
        append_decimal(&mut builder, 2, "snow", designer.snow, true);
        append_decimal(&mut builder, 2, "forests", designer.forests, true);
        append_decimal(&mut builder, 2, "caves", designer.caves, true);
        append_decimal(&mut builder, 2, "sand", designer.sand, true);
        append_decimal(&mut builder, 2, "rockiness", designer.rockiness, true);
        append_decimal(&mut builder, 2, "volcanoes", designer.volcanoes, true);
        append_decimal(&mut builder, 2, "biomeSize", designer.biome_size, true);
        append_decimal(&mut builder, 2, "waterLevel", designer.water_level, true);
        append_decimal(&mut builder, 2, "naturality", designer.naturality, true);
        append_decimal(
            &mut builder,
            2,
            "erosionStrength",
            designer.erosion_strength,
            true,
        );
        append_decimal(
            &mut builder,
            2,
            "coastOrganic",
            designer.coast_organic,
            true,
        );
        append_decimal(
            &mut builder,
            2,
            "riverStrength",
            designer.river_strength,
            true,
        );
        append_decimal(&mut builder, 2, "microDetail", designer.micro_detail, false);
        builder.push_str(&indent(1));
        builder.push_str("},\n");

        builder.push_str(&indent(1));
        builder.push_str("\"legacy_pipeline\": {\n");
        append_boolean(
            &mut builder,
            2,
            "enable_fuzzy_zoom",
            pipeline.enable_fuzzy_zoom,
            true,
        );
        append_boolean(
            &mut builder,
            2,
            "enable_deep_ocean",
            pipeline.enable_deep_ocean,
            true,
        );
        append_boolean(
            &mut builder,
            2,
            "enable_voronoi",
            pipeline.enable_voronoi,
            false,
        );
        builder.push_str(&indent(1));
        builder.push_str("},\n");

        builder.push_str(&indent(1));
        builder.push_str("\"metadata\": {\n");
        append_string(&mut builder, 2, "created_by", &metadata.created_by, true);
        append_string(&mut builder, 2, "created_at", &metadata.created_at, true);
        append_string(
            &mut builder,
            2,
            "last_modified",
            &metadata.last_modified,
            true,
        );
        append_string(&mut builder, 2, "notes", &metadata.notes, false);
        builder.push_str(&indent(1));
        builder.push_str("}\n");
        builder.push_str("}\n");
        builder
    }

    fn prepare_for_write(config: Option<&LegacyGenLayerConfig>) -> LegacyGenLayerConfig {
        let validation = LegacyGenLayerConfigValidator::validate(config);
        let sanitized = validation.config;
        let metadata = sanitized
            .metadata
            .clone()
            .unwrap_or_else(Metadata::defaults);
        sanitized.with_metadata(Some(metadata.touch()))
    }
}

fn parse_designer(section: Option<&str>, defaults: &Designer) -> Designer {
    let Some(section) = section else {
        return *defaults;
    };
    Designer::new(
        find_double(section, "ocean", defaults.ocean),
        find_double(section, "mountains", defaults.mountains),
        find_double(section, "snow", defaults.snow),
        find_double(section, "forests", defaults.forests),
        find_double(section, "caves", defaults.caves),
        find_double(section, "sand", defaults.sand),
        find_double(section, "rockiness", defaults.rockiness),
        find_double(section, "volcanoes", defaults.volcanoes),
        find_double(section, "biomeSize", defaults.biome_size),
        find_double(section, "waterLevel", defaults.water_level),
        find_double(section, "naturality", defaults.naturality),
        find_double(section, "erosionStrength", defaults.erosion_strength),
        find_double(section, "coastOrganic", defaults.coast_organic),
        find_double(section, "riverStrength", defaults.river_strength),
        find_double(section, "microDetail", defaults.micro_detail),
    )
}

fn parse_pipeline(section: Option<&str>, defaults: &Pipeline) -> Pipeline {
    let Some(section) = section else {
        return *defaults;
    };
    Pipeline::new(
        find_boolean(section, "enable_fuzzy_zoom", defaults.enable_fuzzy_zoom),
        find_boolean(section, "enable_deep_ocean", defaults.enable_deep_ocean),
        find_boolean(section, "enable_voronoi", defaults.enable_voronoi),
    )
}

fn parse_metadata(section: Option<&str>, defaults: &Metadata) -> Metadata {
    let Some(section) = section else {
        return defaults.clone();
    };
    Metadata::new(
        find_string(section, "created_by", &defaults.created_by),
        find_string(section, "created_at", &defaults.created_at),
        find_string(section, "last_modified", &defaults.last_modified),
        find_string(section, "notes", ""),
    )
}

fn extract_object(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let key_index = json.find(&needle)?;
    let colon_index = key_index + json[key_index..].find(':')?;
    let start = colon_index + json[colon_index..].find('{')?;
    let bytes = json.as_bytes();
    let mut depth = 0i32;
    for (offset, byte) in bytes[start..].iter().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    let end = start + offset + 1;
                    return Some(json[start..end].to_owned());
                }
            }
            _ => {}
        }
    }
    None
}

fn find_string(json: &str, key: &str, fallback: &str) -> String {
    match find_raw(json, key, match_string_value) {
        Some(raw) => unescape(raw),
        None => fallback.to_owned(),
    }
}

fn find_int(json: &str, key: &str, fallback: i32) -> i32 {
    match find_raw(json, key, match_int_value) {
        Some(raw) => raw.parse::<i32>().unwrap_or(fallback),
        None => fallback,
    }
}

fn find_nullable_long(json: &str, key: &str) -> Option<i64> {
    find_raw(json, key, match_int_value).and_then(|raw| raw.parse::<i64>().ok())
}

fn find_double(json: &str, key: &str, fallback: f64) -> f64 {
    match find_raw(json, key, match_double_value) {
        Some(raw) => raw.parse::<f64>().unwrap_or(fallback),
        None => fallback,
    }
}

fn find_boolean(json: &str, key: &str, fallback: bool) -> bool {
    match find_raw(json, key, match_boolean_value) {
        Some(raw) => raw == "true",
        None => fallback,
    }
}

/// Busca `"key"\s*:\s*<valor>` igual que `Matcher.find()` de Java. Si la clave
/// aparece pero el valor no encaja, continúa con la siguiente aparición.
fn find_raw<'a, F>(json: &'a str, key: &str, mut match_value: F) -> Option<&'a str>
where
    F: FnMut(&'a str, usize) -> Option<&'a str>,
{
    let needle = format!("\"{key}\"");
    let bytes = json.as_bytes();
    let mut search_from = 0;
    while let Some(relative) = json[search_from..].find(&needle) {
        let key_index = search_from + relative;
        let mut index = key_index + needle.len();
        index = skip_regex_whitespace(bytes, index);
        if bytes.get(index) != Some(&b':') {
            search_from = key_index + 1;
            continue;
        }
        index += 1;
        index = skip_regex_whitespace(bytes, index);
        if let Some(value) = match_value(json, index) {
            return Some(value);
        }
        search_from = key_index + 1;
    }
    None
}

/// `\s` de Java sin `UNICODE_CHARACTER_CLASS`.
fn skip_regex_whitespace(bytes: &[u8], mut index: usize) -> usize {
    while let Some(byte) = bytes.get(index) {
        if matches!(byte, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r') {
            index += 1;
        } else {
            break;
        }
    }
    index
}

fn match_string_value(json: &str, start: usize) -> Option<&str> {
    if json.as_bytes().get(start) != Some(&b'"') {
        return None;
    }
    let content_start = start + 1;
    let mut iterator = json[content_start..].char_indices();
    while let Some((offset, ch)) = iterator.next() {
        if ch == '\\' {
            // El regex `\\.` consume el carácter escapado; si el siguiente es
            // un terminador de línea, el segundo `[^"]` lo consumiría igual.
            iterator.next();
            continue;
        }
        if ch == '"' {
            return Some(&json[content_start..content_start + offset]);
        }
    }
    None
}

fn match_int_value(json: &str, start: usize) -> Option<&str> {
    let bytes = json.as_bytes();
    let mut index = start;
    if bytes.get(index) == Some(&b'-') {
        index += 1;
    }
    let digits_start = index;
    while matches!(bytes.get(index), Some(b'0'..=b'9')) {
        index += 1;
    }
    if index == digits_start {
        return None;
    }
    Some(&json[start..index])
}

fn match_double_value(json: &str, start: usize) -> Option<&str> {
    let bytes = json.as_bytes();
    let mut index = start;
    if bytes.get(index) == Some(&b'-') {
        index += 1;
    }
    let digits_start = index;
    while matches!(bytes.get(index), Some(b'0'..=b'9')) {
        index += 1;
    }
    if index == digits_start {
        return None;
    }
    if bytes.get(index) == Some(&b'.') {
        let fraction_start = index + 1;
        let mut fraction_end = fraction_start;
        while matches!(bytes.get(fraction_end), Some(b'0'..=b'9')) {
            fraction_end += 1;
        }
        if fraction_end > fraction_start {
            index = fraction_end;
        }
    }
    Some(&json[start..index])
}

fn match_boolean_value(json: &str, start: usize) -> Option<&str> {
    let rest = &json[start..];
    if rest.starts_with("true") {
        Some(&json[start..start + 4])
    } else if rest.starts_with("false") {
        Some(&json[start..start + 5])
    } else {
        None
    }
}

fn unescape(value: &str) -> String {
    // El orden secuencial es el de Java y produce resultados no ideales para
    // secuencias como `\\n`; se conserva para que el roundtrip sea idéntico.
    value
        .replace("\\n", "\n")
        .replace("\\\"", "\"")
        .replace("\\\\", "\\")
}

fn indent(level: usize) -> String {
    "  ".repeat(level)
}

fn append_string(builder: &mut String, level: usize, key: &str, value: &str, comma: bool) {
    builder.push_str(&indent(level));
    builder.push('"');
    builder.push_str(key);
    builder.push_str("\": \"");
    builder.push_str(&escape(value));
    builder.push('"');
    append_comma(builder, comma);
}

fn append_number(builder: &mut String, level: usize, key: &str, value: i32, comma: bool) {
    builder.push_str(&indent(level));
    builder.push('"');
    builder.push_str(key);
    builder.push_str("\": ");
    builder.push_str(&value.to_string());
    append_comma(builder, comma);
}

fn append_nullable_number(
    builder: &mut String,
    level: usize,
    key: &str,
    value: Option<i64>,
    comma: bool,
) {
    builder.push_str(&indent(level));
    builder.push('"');
    builder.push_str(key);
    builder.push_str("\": ");
    match value {
        Some(value) => builder.push_str(&value.to_string()),
        None => builder.push_str("null"),
    }
    append_comma(builder, comma);
}

fn append_decimal(builder: &mut String, level: usize, key: &str, value: f64, comma: bool) {
    builder.push_str(&indent(level));
    builder.push('"');
    builder.push_str(key);
    builder.push_str("\": ");
    builder.push_str(&format_fixed_4(value));
    append_comma(builder, comma);
}

fn append_boolean(builder: &mut String, level: usize, key: &str, value: bool, comma: bool) {
    builder.push_str(&indent(level));
    builder.push('"');
    builder.push_str(key);
    builder.push_str("\": ");
    builder.push_str(if value { "true" } else { "false" });
    append_comma(builder, comma);
}

fn append_comma(builder: &mut String, comma: bool) {
    if comma {
        builder.push(',');
    }
    builder.push('\n');
}

fn escape(value: &str) -> String {
    // Igual que Java: solo barra invertida, comilla y salto de línea.
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

// ---------------------------------------------------------------------------
// Rutas
// ---------------------------------------------------------------------------

/// `LegacyGenLayerConfigPaths`.
pub struct LegacyGenLayerConfigPaths;

impl LegacyGenLayerConfigPaths {
    /// Directorio de ejecución absoluto, como
    /// `Paths.get("").toAbsolutePath().normalize()`.
    ///
    /// # Panics
    ///
    /// Si el sistema no puede informar el directorio actual. Java lanzaría una
    /// excepción no comprobada en el mismo escenario.
    pub fn game_root() -> PathBuf {
        std::env::current_dir().expect("no se pudo obtener el directorio de ejecución")
    }

    pub fn global_template_path() -> PathBuf {
        Self::game_root()
            .join("config")
            .join("procedural")
            .join("legacy_genlayer_active.json")
    }

    pub fn worlds_root() -> PathBuf {
        Self::game_root().join("worlds")
    }

    pub fn world_directory(world_name: Option<&str>) -> PathBuf {
        Self::worlds_root().join(Self::sanitize_world_name(world_name))
    }

    pub fn world_config_path(world_name: Option<&str>) -> PathBuf {
        Self::world_directory(world_name).join("procedural_legacy_genlayer.json")
    }

    pub fn sanitize_world_name(world_name: Option<&str>) -> String {
        let raw = match world_name {
            Some(name) if !is_blank_java(name) => trim_java(name),
            _ => "New_World",
        };

        let mut sanitized = String::with_capacity(raw.len());
        let mut in_invalid_run = false;
        for ch in raw.chars() {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
                sanitized.push(ch);
                in_invalid_run = false;
            } else if !in_invalid_run {
                sanitized.push('_');
                in_invalid_run = true;
            }
        }
        sanitized
    }
}

// ---------------------------------------------------------------------------
// Tipos de mundo y generador plano
// ---------------------------------------------------------------------------

/// Tipo de mundo seleccionable al crear una partida.
///
/// [`WorldType::Flat`] genera una llanura de césped sin relieve y
/// [`WorldType::NoBoxel`] genera el terreno normal con colinas y montañas
/// procedurales. El nombre persistido `NO_BOXEL` se conserva para que los
/// guardados anteriores sigan cargando como mundo normal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WorldType {
    Flat,
    NoBoxel,
}

impl WorldType {
    pub const fn values() -> [Self; 2] {
        [Self::Flat, Self::NoBoxel]
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Flat => "Flat World",
            Self::NoBoxel => "Normal World",
        }
    }

    /// Nombre del enum persistido en `WorldMetadata.worldType`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Flat => "FLAT",
            Self::NoBoxel => "NO_BOXEL",
        }
    }

    /// Interpreta el nombre persistido; los valores desconocidos caen en
    /// `NoBoxel`.
    pub fn from_name(name: &str) -> Self {
        match trim_java(name) {
            "FLAT" | "FLAT_WORLD" => Self::Flat,
            "NO_BOXEL" | "NORMAL" | "NORMAL_WORLD" | "PROCEDURAL" | "ODEUG_PROCEDURAL" => {
                Self::NoBoxel
            }
            _ => Self::NoBoxel,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Flat => Self::NoBoxel,
            Self::NoBoxel => Self::Flat,
        }
    }
}

/// `ChunkGenerator.SpawnPoint`.
#[derive(Clone, Copy, Debug)]
pub struct SpawnPoint {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl SpawnPoint {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub const fn x(&self) -> f32 {
        self.x
    }

    pub const fn y(&self) -> f32 {
        self.y
    }

    pub const fn z(&self) -> f32 {
        self.z
    }
}

// El `record` de Java compara floats con `Float.compare`.
impl PartialEq for SpawnPoint {
    fn eq(&self, other: &Self) -> bool {
        java_float_compare(self.x, other.x) == Ordering::Equal
            && java_float_compare(self.y, other.y) == Ordering::Equal
            && java_float_compare(self.z, other.z) == Ordering::Equal
    }
}

/// `ChunkGenerator` de Java.
pub trait ChunkGenerator {
    fn id(&self) -> &'static str;

    fn display_name(&self) -> &'static str;

    fn generate_chunk(&self, chunk: &mut VoxelChunk);

    fn suggest_spawn_point(&self) -> SpawnPoint;

    fn vertical_chunk_range_below_player(&self) -> i32 {
        2
    }

    fn vertical_chunk_range_above_player(&self) -> i32 {
        2
    }
}

/// `FlatChunkGenerator`.
#[derive(Clone, Copy, Debug, Default)]
pub struct FlatChunkGenerator;

impl FlatChunkGenerator {
    pub const fn new() -> Self {
        Self
    }
}

impl ChunkGenerator for FlatChunkGenerator {
    fn id(&self) -> &'static str {
        "flat"
    }

    fn display_name(&self) -> &'static str {
        "Flat World"
    }

    fn generate_chunk(&self, chunk: &mut VoxelChunk) {
        // `VoxelChunk` guarda su altura mínima en `origin[1]`; al estar alineada
        // a 16 bloques equivale a `chunk.getChunkY()`.
        let chunk_y = chunk.origin()[1] >> 4;
        let world_y_min = chunk_y << 4;
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                if world_y_min > 4 {
                    continue;
                }
                for y in 0..CHUNK_SIZE as i32 {
                    let world_y = (chunk_y << 4) + y;
                    let block = match world_y {
                        0 => Some(BlockId::Rock),
                        1..=3 => Some(BlockId::Dirt),
                        4 => Some(BlockId::Grass),
                        _ => None,
                    };
                    if let Some(block) = block {
                        chunk.set_block(x, y as usize, z, block);
                    }
                }
            }
        }
    }

    fn suggest_spawn_point(&self) -> SpawnPoint {
        SpawnPoint::new(8.5, 6.0, 8.5)
    }
}

/// `NoBoxelChunkGenerator`: genera un plano de césped sin cubos apilados.
///
/// Todos los chunks quedan con una sola capa de [`BlockId::Grass`] en `y = 0`
/// (textura de césped), sin generación de terreno 3D ni sistemas de bloques en
/// volumen. Sirve como mundo plano base con superficie de hierba.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoBoxelChunkGenerator;

impl NoBoxelChunkGenerator {
    pub const fn new() -> Self {
        Self
    }
}

impl ChunkGenerator for NoBoxelChunkGenerator {
    fn id(&self) -> &'static str {
        "no_boxel"
    }

    fn display_name(&self) -> &'static str {
        "No Boxel"
    }

    fn generate_chunk(&self, chunk: &mut VoxelChunk) {
        // Una sola capa de césped en y = 0; el resto queda como aire.
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                chunk.set_block(x, 0, z, BlockId::Grass);
            }
        }
    }

    fn suggest_spawn_point(&self) -> SpawnPoint {
        SpawnPoint::new(8.5, 1.0, 8.5)
    }

    fn vertical_chunk_range_below_player(&self) -> i32 {
        0
    }

    fn vertical_chunk_range_above_player(&self) -> i32 {
        0
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> LegacyGenLayerConfig {
        LegacyGenLayerConfig::new(
            FORMAT,
            CURRENT_VERSION,
            GENERATOR_ID,
            "Costa organica",
            DEFAULT_SEED_MODE,
            Some(4_827_735_523),
            Some(Designer::new(
                0.66, 0.34, 0.06, 0.32, 0.24, 0.78, 0.22, 0.00, 0.52, 0.58, 0.80, 0.62, 0.92, 0.48,
                0.34,
            )),
            Some(Pipeline::new(true, true, false)),
            Some(Metadata::defaults()),
        )
    }

    fn temp_path(name: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("reloj posterior a epoch")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "odeug-generation-config-{name}-{}-{unique}.json",
            std::process::id()
        ))
    }

    #[test]
    fn defaults_match_java() {
        let config = LegacyGenLayerConfig::defaults();
        assert_eq!(config.format, FORMAT);
        assert_eq!(config.version, CURRENT_VERSION);
        assert_eq!(config.generator_id, GENERATOR_ID);
        assert_eq!(config.preset_name, "Suave y natural");
        assert_eq!(config.seed_mode, DEFAULT_SEED_MODE);
        assert_eq!(config.preview_seed, None);
        assert_eq!(config.designer, Some(Designer::defaults()));
        assert_eq!(config.pipeline, Some(Pipeline::defaults()));
    }

    #[test]
    fn signatures_match_java() {
        assert_eq!(
            LegacyGenLayerConfig::defaults().signature(),
            2_898_845_079_397_340_186
        );
        assert_eq!(test_config().signature(), 3_331_805_504_516_975_609);
    }

    #[test]
    fn round_trip_preserves_designer_values_and_preview_seed() {
        let path = temp_path("roundtrip");
        LegacyGenLayerConfigIo::write(&path, &test_config()).expect("write");
        let loaded = LegacyGenLayerConfigIo::read(&path).expect("read");
        fs::remove_file(&path).ok();

        assert_eq!(loaded.preset_name(), "Costa organica");
        assert_eq!(loaded.preview_seed(), Some(4_827_735_523));
        assert!((loaded.designer().unwrap().ocean() - 0.66).abs() < 0.0001);
        assert!((loaded.designer().unwrap().coast_organic() - 0.92).abs() < 0.0001);
        assert!(loaded.pipeline().unwrap().enable_deep_ocean());
        assert!(!loaded.pipeline().unwrap().enable_voronoi());
    }

    #[test]
    fn json_is_parseable_by_serde_json() {
        let json = LegacyGenLayerConfigIo::to_json(&test_config());
        let value: serde_json::Value = serde_json::from_str(&json).expect("JSON válido");
        assert_eq!(value["format"], FORMAT);
        assert_eq!(value["version"], CURRENT_VERSION);
        assert_eq!(value["preview_seed"], 4_827_735_523i64);
        assert_eq!(value["designer"]["biomeSize"], 0.52);
        assert_eq!(value["legacy_pipeline"]["enable_voronoi"], false);
    }

    #[test]
    fn load_validated_falls_back_for_broken_config() {
        let path = temp_path("broken");
        fs::write(&path, "{\"format\":\"broken\"}").expect("write");
        let result = LegacyGenLayerConfigIo::load_validated(Some(&path));
        fs::remove_file(&path).ok();

        assert!(result.used_fallback());
        assert!(result.existed());
        assert_eq!(result.config().preset_name(), "Suave y natural");
        assert!(
            result.warning_summary().contains("defaults")
                || result.warning_summary().contains("Unknown")
        );
    }

    #[test]
    fn load_validated_handles_missing_paths() {
        let missing = LegacyGenLayerConfigIo::load_validated(Some(Path::new(
            "/ruta/que/no/existe/odeug.json",
        )));
        assert!(missing.used_fallback());
        assert!(!missing.existed());
        assert_eq!(
            missing.warning_summary(),
            "Config file was not found. Using defaults."
        );

        let none = LegacyGenLayerConfigIo::load_validated(None);
        assert!(none.used_fallback());
        assert!(!none.existed());
        assert!(none.path().is_none());
        assert_eq!(
            none.warning_summary(),
            "Config path was null. Using defaults."
        );
    }

    #[test]
    fn parse_is_lenient_like_java() {
        let json = "{\"format\":\"odeug_legacy_genlayer_config\",\"version\":1,\
                    \"generator_id\":\"legacy_genlayer_odeug\",\"preview_seed\":-12.9,\
                    \"designer\":{\"ocean\":1.5,\"mountains\":-2,\"snow\":\".5\"},\
                    \"pipeline\":{\"enable_voronoi\":false},\"metadata\":{}}";
        let parsed = LegacyGenLayerConfigIo::parse(json);

        assert_eq!(parsed.preview_seed(), Some(-12));
        assert_eq!(parsed.designer().unwrap().ocean(), 1.5);
        assert_eq!(parsed.designer().unwrap().mountains(), -2.0);
        assert_eq!(parsed.designer().unwrap().snow(), 0.24);
        assert!(!parsed.pipeline().unwrap().enable_voronoi());
        assert!(parsed.pipeline().unwrap().enable_fuzzy_zoom());
        assert_eq!(
            parsed.metadata().unwrap().created_by(),
            "Odeug Procedural Studio"
        );
    }

    #[test]
    fn blank_or_null_json_returns_defaults() {
        for value in [None, Some(""), Some(" "), Some("\t"), Some("\u{00a0}")] {
            let parsed = LegacyGenLayerConfigIo::parse_optional(value);
            assert_eq!(parsed.preset_name(), "Suave y natural");
        }
    }

    #[test]
    fn validator_clamps_and_warns_but_keeps_nan() {
        let mut designer = Designer::defaults();
        designer.ocean = 1.5;
        designer.mountains = -2.0;
        designer.snow = f64::NAN;
        let config = LegacyGenLayerConfig::new(
            FORMAT,
            CURRENT_VERSION,
            GENERATOR_ID,
            " ",
            "",
            None,
            Some(designer),
            None,
            None,
        );

        let result = LegacyGenLayerConfigValidator::validate(Some(&config));
        assert!(!result.used_fallback);
        let sanitized = result.config();
        assert_eq!(sanitized.designer().unwrap().ocean(), 1.0);
        assert_eq!(sanitized.designer().unwrap().mountains(), 0.0);
        assert!(sanitized.designer().unwrap().snow().is_nan());
        assert_eq!(sanitized.preset_name(), "Suave y natural");
        assert_eq!(sanitized.seed_mode(), DEFAULT_SEED_MODE);
        assert_eq!(result.warnings().len(), 2);
        assert_eq!(
            result.warnings()[0],
            "Parameter 'ocean' was out of range and was clamped."
        );
        assert_eq!(
            result.warnings()[1],
            "Parameter 'mountains' was out of range and was clamped."
        );
    }

    #[test]
    fn validator_falls_back_for_format_version_and_generator() {
        let mut config = LegacyGenLayerConfig::defaults();
        config.format = "otro".to_owned();
        let result = LegacyGenLayerConfigValidator::validate(Some(&config));
        assert!(result.used_fallback);
        assert_eq!(result.config().format(), FORMAT);

        let mut config = LegacyGenLayerConfig::defaults();
        config.version = 99;
        let result = LegacyGenLayerConfigValidator::validate(Some(&config));
        assert!(result.used_fallback);

        let mut config = LegacyGenLayerConfig::defaults();
        config.generator_id = "otro".to_owned();
        let result = LegacyGenLayerConfigValidator::validate(Some(&config));
        assert!(result.used_fallback);

        let result = LegacyGenLayerConfigValidator::validate(None);
        assert!(result.used_fallback);
        assert_eq!(
            result.warnings(),
            &["Configuration was null. Using defaults.".to_owned()]
        );
    }

    #[test]
    fn decimal_formatting_uses_java_half_up_rounding() {
        assert_eq!(format_fixed_4(0.03125), "0.0313");
        assert_eq!(format_fixed_4(1.00005), "1.0001");
        assert_eq!(format_fixed_4(-0.00001), "-0.0000");
        assert_eq!(format_fixed_4(f64::NAN), "NaN");
        assert_eq!(format_fixed_4(f64::INFINITY), "Infinity");
        assert_eq!(format_fixed_4(f64::NEG_INFINITY), "-Infinity");
    }

    #[test]
    fn string_escaping_matches_java() {
        let mut config = test_config();
        config.preset_name = "línea\n\"citada\"\\ok".to_owned();
        let json = LegacyGenLayerConfigIo::to_json(&config);
        let parsed = LegacyGenLayerConfigIo::parse(&json);
        assert_eq!(parsed.preset_name(), "línea\n\"citada\"\\ok");
    }

    #[test]
    fn sanitize_world_name_matches_java() {
        assert_eq!(
            LegacyGenLayerConfigPaths::sanitize_world_name(None),
            "New_World"
        );
        assert_eq!(
            LegacyGenLayerConfigPaths::sanitize_world_name(Some("   ")),
            "New_World"
        );
        assert_eq!(
            LegacyGenLayerConfigPaths::sanitize_world_name(Some(" Hola Mundo ")),
            "Hola_Mundo"
        );
        assert_eq!(
            LegacyGenLayerConfigPaths::sanitize_world_name(Some("a/b\\c:d*e?f\"g<h>i|j")),
            "a_b_c_d_e_f_g_h_i_j"
        );
        assert_eq!(
            LegacyGenLayerConfigPaths::sanitize_world_name(Some("__ok.name-1")),
            "__ok.name-1"
        );
        assert_eq!(
            LegacyGenLayerConfigPaths::sanitize_world_name(Some("áé")),
            "_"
        );
    }

    #[test]
    fn world_type_cycles_and_persisted_names() {
        assert_eq!(WorldType::Flat.display_name(), "Flat World");
        assert_eq!(WorldType::NoBoxel.display_name(), "Normal World");
        assert_eq!(WorldType::Flat.next(), WorldType::NoBoxel);
        assert_eq!(WorldType::NoBoxel.next(), WorldType::Flat);
        assert_eq!(WorldType::values(), [WorldType::Flat, WorldType::NoBoxel]);
        assert_eq!(WorldType::Flat.name(), "FLAT");
        assert_eq!(WorldType::NoBoxel.name(), "NO_BOXEL");
        assert_eq!(WorldType::from_name("FLAT"), WorldType::Flat);
        assert_eq!(WorldType::from_name("NO_BOXEL"), WorldType::NoBoxel);
        assert_eq!(WorldType::from_name("NORMAL"), WorldType::NoBoxel);
        assert_eq!(
            WorldType::from_name("ODEUG_PROCEDURAL"),
            WorldType::NoBoxel
        );
        assert_eq!(WorldType::from_name("DESCONOCIDO"), WorldType::NoBoxel);
    }

    #[test]
    fn no_boxel_generator_matches_empty_chunk() {
        let generator = NoBoxelChunkGenerator::new();
        assert_eq!(generator.id(), "no_boxel");
        assert_eq!(generator.display_name(), "No Boxel");
        assert_eq!(
            generator.suggest_spawn_point(),
            SpawnPoint::new(8.5, 1.0, 8.5)
        );
        assert_eq!(generator.vertical_chunk_range_below_player(), 0);
        assert_eq!(generator.vertical_chunk_range_above_player(), 0);

        let mut chunk = VoxelChunk::new([0, 0, 0]);
        generator.generate_chunk(&mut chunk);
        for x in 0..CHUNK_SIZE {
            for y in 0..CHUNK_SIZE {
                for z in 0..CHUNK_SIZE {
                    let expected = if y == 0 { BlockId::Grass } else { BlockId::Air };
                    assert_eq!(chunk.block(x as i32, y as i32, z as i32), expected);
                }
            }
        }
    }

    #[test]
    fn flat_generator_matches_java_layers() {
        assert_eq!(FlatChunkGenerator::new().id(), "flat");
        assert_eq!(FlatChunkGenerator::new().display_name(), "Flat World");
        assert_eq!(
            FlatChunkGenerator::new().suggest_spawn_point(),
            SpawnPoint::new(8.5, 6.0, 8.5)
        );

        let mut chunk = VoxelChunk::new([0, 0, 0]);
        FlatChunkGenerator::new().generate_chunk(&mut chunk);
        assert_eq!(chunk.block(0, 0, 0), BlockId::Rock);
        assert_eq!(chunk.block(0, 1, 0), BlockId::Dirt);
        assert_eq!(chunk.block(0, 3, 0), BlockId::Dirt);
        assert_eq!(chunk.block(0, 4, 0), BlockId::Grass);
        assert_eq!(chunk.block(0, 5, 0), BlockId::Air);

        let mut above = VoxelChunk::new([0, 16, 0]);
        FlatChunkGenerator::new().generate_chunk(&mut above);
        assert_eq!(above.block(0, 0, 0), BlockId::Air);
    }
}
