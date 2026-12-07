//! Listado de partidas guardadas en el selector de mundos.
//!
//! Java recorre `worlds/` y presenta cada carpeta como un `WorldMenuEntry`
//! ordenado por última partida, con el nombre visible de `world.json` y una
//! línea de detalles `carpeta (fecha, tamaño)`. En el formato Rust cada mundo
//! es un archivo `<nombre>.odeug` con sidecars junto a él, así que este módulo
//! reproduce la misma vista leyendo los archivos y sus metadatos.
//!
//! Las rutas de los sidecars coinciden con [`WorldMetadata::sidecar_path`] y
//! con los archivos que escribe `main.rs`: `.world.json`, `.procedural.json` e
//! `.inventory.json`.

use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use crate::generation_config::WorldType;

use super::metadata::WorldMetadata;

/// Entrada del selector de mundos equivalente a `Odeug.WorldMenuEntry`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorldEntry {
    /// Nombre visible tomado de los metadatos (`displayName`).
    pub display_name: String,
    /// Nombre saneado del archivo, equivalente al nombre de carpeta Java.
    pub file_stem: String,
    /// Ruta absoluta o relativa del archivo `.odeug`.
    pub path: PathBuf,
    /// Tipo de generador guardado.
    pub world_type: WorldType,
    /// Semilla resuelta del mundo.
    pub seed: i64,
    /// Última modificación relevante en milisegundos desde Unix epoch.
    pub last_played_millis: u64,
    /// Suma de los archivos que componen la partida.
    pub size_bytes: u64,
}

impl WorldEntry {
    /// Línea secundaria del selector, con el mismo formato que Java:
    /// `<carpeta> (<dd/MM/yy HH:mm>, <tamaño> MB)`.
    pub fn details_line(&self) -> String {
        format!(
            "{} ({}, {})",
            self.file_stem,
            format_world_timestamp(self.last_played_millis),
            format_world_size(self.size_bytes)
        )
    }
}

/// Extensiones de los archivos que pertenecen a una misma partida Rust.
const COMPANION_EXTENSIONS: [&str; 3] = ["world.json", "procedural.json", "inventory.json"];

/// Escanea el directorio de mundos y devuelve las partidas ordenadas por
/// última modificación descendente, como
/// `selectWorldEntries.sort(Comparator.comparingLong(...).reversed())`.
///
/// Se ignoran entradas que no sean archivos `.odeug` y los errores de lectura
/// individuales, igual que el `try/catch` de Java al recorrer el directorio.
pub fn scan_worlds(root: &Path) -> Vec<WorldEntry> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut worlds = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || !is_world_file(&path) {
            continue;
        }
        if let Some(world) = read_world_entry(&path) {
            worlds.push(world);
        }
    }
    worlds.sort_by(|a, b| b.last_played_millis.cmp(&a.last_played_millis));
    worlds
}

/// Construye la entrada de un archivo `.odeug` concreto.
///
/// Si falta el sidecar de metadatos se usa el nombre del archivo con guiones
/// bajos convertidos en espacios, como `folderName.replace('_', " ")` en Java.
pub fn read_world_entry(path: &Path) -> Option<WorldEntry> {
    let file_stem = path.file_stem()?.to_str()?.to_owned();
    let sidecar = WorldMetadata::sidecar_path(path);
    let metadata = WorldMetadata::load_or_legacy(path);
    let has_sidecar = sidecar.is_file();
    let display_name = if has_sidecar {
        metadata.display_name
    } else {
        file_stem.replace('_', " ")
    };

    let mut last_played_millis = 0;
    let mut size_bytes = 0;
    for companion in std::iter::once(path.to_path_buf()).chain(
        COMPANION_EXTENSIONS
            .iter()
            .map(|extension| path.with_extension(extension)),
    ) {
        let Ok(metadata) = fs::metadata(&companion) else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        size_bytes += metadata.len();
        if let Ok(modified) = metadata.modified() {
            last_played_millis = last_played_millis.max(system_time_millis(modified));
        }
    }

    Some(WorldEntry {
        display_name,
        file_stem,
        path: path.to_path_buf(),
        world_type: metadata.world_type,
        seed: metadata.seed,
        last_played_millis,
        size_bytes,
    })
}

/// Borra el archivo de mundo y todos sus sidecars conocidos.
///
/// Java elimina la carpeta completa; el equivalente Rust elimina únicamente
/// los archivos que forman la partida para no tocar otros guardados.
pub fn remove_world_files(world_path: &Path) -> Result<(), String> {
    let mut errors = Vec::new();
    for path in std::iter::once(world_path.to_path_buf()).chain(
        COMPANION_EXTENSIONS
            .iter()
            .map(|extension| world_path.with_extension(extension)),
    ) {
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => errors.push(format!("{}: {error}", path.display())),
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "No se pudieron borrar todos los archivos del mundo: {}",
            errors.join("; ")
        ))
    }
}

/// Formato `dd/MM/yy HH:mm` en hora local, igual que `formatWorldTimestamp`.
///
/// `0` representa una fecha desconocida, el mismo valor que Java usa cuando no
/// hay metadatos ni fecha de archivo.
pub fn format_world_timestamp(epoch_millis: u64) -> String {
    if epoch_millis == 0 {
        return "Unknown date".to_owned();
    }
    let seconds = (epoch_millis / 1_000) as libc::time_t;
    match local_time(seconds) {
        Some(local) => format!(
            "{:02}/{:02}/{:02} {:02}:{:02}",
            local.tm_mday,
            local.tm_mon + 1,
            (local.tm_year + 1900).rem_euclid(100),
            local.tm_hour,
            local.tm_min
        ),
        None => "Unknown date".to_owned(),
    }
}

/// Tamaño con dos decimales en MB, igual que `formatWorldSize`.
pub fn format_world_size(bytes: u64) -> String {
    format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
}

fn is_world_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("odeug"))
}

fn system_time_millis(time: std::time::SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(unix)]
fn local_time(seconds: libc::time_t) -> Option<libc::tm> {
    let mut local = std::mem::MaybeUninit::<libc::tm>::uninit();
    if unsafe { libc::localtime_r(&seconds, local.as_mut_ptr()) }.is_null() {
        None
    } else {
        Some(unsafe { local.assume_init() })
    }
}

#[cfg(windows)]
fn local_time(seconds: libc::time_t) -> Option<libc::tm> {
    let mut local = std::mem::MaybeUninit::<libc::tm>::uninit();
    if unsafe { libc::localtime_s(local.as_mut_ptr(), &seconds) } != 0 {
        None
    } else {
        Some(unsafe { local.assume_init() })
    }
}

#[cfg(not(any(unix, windows)))]
fn local_time(_seconds: libc::time_t) -> Option<libc::tm> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generation_config::SpawnPoint;

    fn temp_root(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "odeug-browser-{label}-{}-{nanos}",
            std::process::id()
        ))
    }

    #[test]
    fn formats_size_and_unknown_date_like_java() {
        assert_eq!(format_world_size(0), "0.00 MB");
        assert_eq!(format_world_size(1024 * 1024), "1.00 MB");
        assert_eq!(format_world_size(3 * 1024 * 1024 + 512 * 1024), "3.50 MB");
        assert_eq!(format_world_timestamp(0), "Unknown date");
    }

    #[test]
    fn scan_reads_metadata_and_ignores_other_files() {
        let root = temp_root("scan");
        fs::create_dir_all(&root).expect("carpeta temporal");
        let world_path = root.join("Costa_Norte.odeug");
        fs::write(&world_path, b"mundo").expect("mundo de prueba");
        WorldMetadata::new(
            "Costa Norte",
            -42,
            WorldType::NoBoxel,
            "no_boxel",
            "",
            SpawnPoint::new(8.5, 59.0, 8.5),
        )
        .save(&world_path)
        .expect("metadatos de prueba");
        fs::write(root.join("notas.txt"), b"ignorar").expect("archivo ajeno");

        let worlds = scan_worlds(&root);
        assert_eq!(worlds.len(), 1);
        let world = &worlds[0];
        assert_eq!(world.display_name, "Costa Norte");
        assert_eq!(world.file_stem, "Costa_Norte");
        assert_eq!(world.seed, -42);
        assert_eq!(world.world_type, WorldType::NoBoxel);
        assert!(world.size_bytes >= b"mundo".len() as u64);
        assert!(world.last_played_millis > 0);
        assert!(world.details_line().starts_with("Costa_Norte ("));
        assert!(world.details_line().ends_with(" MB)"));
        fs::remove_dir_all(root).expect("limpieza");
    }

    #[test]
    fn legacy_world_without_sidecar_uses_spaced_file_name() {
        let root = temp_root("legacy");
        fs::create_dir_all(&root).expect("carpeta temporal");
        let world_path = root.join("New_World.odeug");
        fs::write(&world_path, b"mundo").expect("mundo de prueba");

        let worlds = scan_worlds(&root);
        assert_eq!(worlds.len(), 1);
        assert_eq!(worlds[0].display_name, "New World");
        assert_eq!(worlds[0].world_type, WorldType::NoBoxel);
        fs::remove_dir_all(root).expect("limpieza");
    }

    #[test]
    fn remove_world_files_deletes_world_and_companions() {
        let root = temp_root("remove");
        fs::create_dir_all(&root).expect("carpeta temporal");
        let world_path = root.join("Mundo.odeug");
        fs::write(&world_path, b"mundo").expect("mundo de prueba");
        for extension in COMPANION_EXTENSIONS {
            fs::write(world_path.with_extension(extension), b"sidecar").expect("sidecar de prueba");
        }

        remove_world_files(&world_path).expect("borrado correcto");
        assert!(!world_path.exists());
        for extension in COMPANION_EXTENSIONS {
            assert!(!world_path.with_extension(extension).exists());
        }
        // Un segundo borrado es idempotente, como ignorar `NoSuchFileException`.
        remove_world_files(&world_path).expect("borrado idempotente");
        fs::remove_dir_all(root).expect("limpieza");
    }
}
