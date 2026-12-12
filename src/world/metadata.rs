//! Metadatos de partida en un sidecar JSON junto al archivo `.odeug`.
//!
//! Java guarda los campos equivalentes de `WorldMetadata` dentro del índice
//! SQLite del mundo. El port Rust todavía usa un archivo de chunks propio, así
//! que conserva los datos necesarios para reconstruir el generador (nombre,
//! semilla, tipo de mundo, ruta de configuración procedural y spawn) en
//! `<mundo>.world.json`.
//!
//! Los nombres de los campos siguen a `world.persistence.WorldMetadata`, pero
//! solo se persiste el subconjunto que el cliente Rust consume hoy. Un archivo
//! ausente o ilegible se interpreta como un mundo normal heredado para no
//! invalidar guardados anteriores.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::generation_config::{SpawnPoint, WorldType};

/// Datos persistentes mínimos de un mundo Rust.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldMetadata {
    /// Nombre visible escrito en `Create World`.
    pub display_name: String,
    /// Semilla resuelta con `Odeug.resolveWorldSeed`.
    pub seed: i64,
    /// Tipo de generador activo.
    pub world_type: WorldType,
    /// Identificador de `ChunkGenerator.id()`.
    pub generator_id: String,
    /// Configuración procedural embebida; vacío para mundos planos.
    pub generator_settings_path: String,
    /// Punto de aparición calculado con `suggestSpawnPoint()`.
    pub spawn: SpawnPoint,
}

impl WorldMetadata {
    pub fn new(
        display_name: impl Into<String>,
        seed: i64,
        world_type: WorldType,
        generator_id: impl Into<String>,
        generator_settings_path: impl Into<String>,
        spawn: SpawnPoint,
    ) -> Self {
        Self {
            display_name: display_name.into(),
            seed,
            world_type,
            generator_id: generator_id.into(),
            generator_settings_path: generator_settings_path.into(),
            spawn,
        }
    }

    /// Metadatos de un mundo normal heredado, sin sidecar.
    pub fn legacy_default(world_path: &Path) -> Self {
        // Java usa el nombre de carpeta con `_` convertidos en espacios.
        let display_name = world_path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .filter(|stem| !stem.is_empty())
            .unwrap_or("New World")
            .replace('_', " ");
        Self::new(
            display_name,
            0,
            WorldType::NoBoxel,
            "no_boxel",
            "",
            SpawnPoint::new(8.5, 6.0, 8.5),
        )
    }

    /// Ruta del sidecar: `demo.odeug` → `demo.world.json`.
    pub fn sidecar_path(world_path: &Path) -> PathBuf {
        world_path.with_extension("world.json")
    }

    /// Carga el sidecar y cae en [`Self::legacy_default`] si falta o es inválido.
    pub fn load_or_legacy(world_path: &Path) -> Self {
        let path = Self::sidecar_path(world_path);
        match fs::read_to_string(&path) {
            Ok(text) => match Self::from_json(&text) {
                Ok(metadata) => metadata,
                Err(error) => {
                    eprintln!(
                        "Metadatos de mundo inválidos en {}: {error}",
                        path.display()
                    );
                    Self::legacy_default(world_path)
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Self::legacy_default(world_path)
            }
            Err(error) => {
                eprintln!("No se pudieron leer {}: {error}", path.display());
                Self::legacy_default(world_path)
            }
        }
    }

    /// Guarda el sidecar de forma atómica.
    ///
    /// El temporal se escribe en la misma carpeta para que el `rename` final
    /// sea atómico. En Windows el destino existente se reemplaza, igual que en
    /// los guardados de chunks.
    pub fn save(&self, world_path: &Path) -> Result<(), String> {
        let path = Self::sidecar_path(world_path);
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|error| {
                format!(
                    "No se pudo crear la carpeta de metadatos {}: {error}",
                    parent.display()
                )
            })?;
        }
        let temp_path = path.with_extension("json.tmp");
        let bytes = self.to_json().into_bytes();
        fs::write(&temp_path, bytes).map_err(|error| {
            format!(
                "No se pudieron guardar los metadatos {}: {error}",
                path.display()
            )
        })?;
        fs::rename(&temp_path, &path).map_err(|error| {
            format!(
                "No se pudieron finalizar los metadatos {}: {error}",
                path.display()
            )
        })
    }

    pub fn to_json(&self) -> String {
        json!({
            "displayName": self.display_name,
            "seed": self.seed,
            "worldType": self.world_type.name(),
            "generatorId": self.generator_id,
            "generatorSettingsPath": self.generator_settings_path,
            "spawnX": self.spawn.x,
            "spawnY": self.spawn.y,
            "spawnZ": self.spawn.z,
        })
        .to_string()
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        let value: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
        let object = value
            .as_object()
            .ok_or_else(|| "los metadatos deben ser un objeto JSON".to_owned())?;
        let display_name = object
            .get("displayName")
            .and_then(Value::as_str)
            .unwrap_or("New World")
            .to_owned();
        let seed = object.get("seed").and_then(Value::as_i64).unwrap_or(0);
        let world_type = object
            .get("worldType")
            .and_then(Value::as_str)
            .map(WorldType::from_name)
            .unwrap_or(WorldType::NoBoxel);
        let generator_id = object
            .get("generatorId")
            .and_then(Value::as_str)
            .unwrap_or_else(|| world_type.default_generator_id())
            .to_owned();
        let generator_settings_path = object
            .get("generatorSettingsPath")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let spawn = SpawnPoint::new(
            read_f32(object.get("spawnX"), 8.5),
            read_f32(object.get("spawnY"), 6.0),
            read_f32(object.get("spawnZ"), 8.5),
        );
        Ok(Self::new(
            display_name,
            seed,
            world_type,
            generator_id,
            generator_settings_path,
            spawn,
        ))
    }
}

fn read_f32(value: Option<&Value>, fallback: f32) -> f32 {
    value
        .and_then(Value::as_f64)
        .map(|value| value as f32)
        .unwrap_or(fallback)
}

impl WorldType {
    /// `ChunkGenerator.id()` del generador por defecto para este tipo.
    pub const fn default_generator_id(self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::NoBoxel => "no_boxel",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_preserves_procedural_metadata() {
        let metadata = WorldMetadata::new(
            "Costa Norte",
            -9_876_543_210,
            WorldType::NoBoxel,
            "no_boxel",
            "",
            SpawnPoint::new(8.5, 59.0, 8.5),
        );
        let parsed = WorldMetadata::from_json(&metadata.to_json()).expect("JSON válido");
        assert_eq!(parsed, metadata);
    }

    #[test]
    fn round_trip_preserves_flat_metadata() {
        let metadata = WorldMetadata::new(
            "Llanura",
            123,
            WorldType::Flat,
            "flat",
            "",
            SpawnPoint::new(8.5, 1.0, 8.5),
        );
        let parsed = WorldMetadata::from_json(&metadata.to_json()).expect("JSON válido");
        assert_eq!(parsed, metadata);
        assert_eq!(parsed.world_type, WorldType::Flat);
        assert_eq!(parsed.generator_id, "flat");
    }

    #[test]
    fn unknown_world_type_falls_back_to_no_boxel() {
        let parsed = WorldMetadata::from_json(
            r#"{"displayName":"Viejo","seed":7,"worldType":"OTRO","spawnY":12.5}"#,
        )
        .expect("JSON válido");
        assert_eq!(parsed.world_type, WorldType::NoBoxel);
        assert_eq!(parsed.generator_id, "no_boxel");
        assert_eq!(parsed.spawn, SpawnPoint::new(8.5, 12.5, 8.5));
    }

    #[test]
    fn sidecar_path_replaces_odeug_extension() {
        assert_eq!(
            WorldMetadata::sidecar_path(Path::new("worlds/demo.odeug")),
            PathBuf::from("worlds/demo.world.json")
        );
    }

    #[test]
    fn legacy_world_name_replaces_underscores_like_java_folder_name() {
        let metadata = WorldMetadata::legacy_default(Path::new("worlds/Costa_Norte.odeug"));
        assert_eq!(metadata.display_name, "Costa Norte");
        assert_eq!(metadata.world_type, WorldType::NoBoxel);
        assert_eq!(metadata.spawn, SpawnPoint::new(8.5, 6.0, 8.5));
    }
}
