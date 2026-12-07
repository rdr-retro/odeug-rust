//! Resolución de rutas de recursos del juego en tiempo de ejecución.
//!
//! Las distribuciones portables colocan la carpeta `assets/` junto al
//! ejecutable, mientras que durante el desarrollo (`cargo run`) los recursos
//! viven en la raíz del proyecto. Resolver la ruta en tiempo de ejecución evita
//! incrustar en el binario la ruta absoluta de la máquina que compiló el juego,
//! que no existe en otros equipos.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Variable de entorno que fuerza la carpeta de recursos.
///
/// Si se define con una ruta no vacía, [`assets_dir`] la usa tal cual (las rutas
/// relativas se interpretan respecto al directorio de trabajo actual). Sirve
/// para instalaciones personalizadas y para las pruebas.
pub const ASSETS_DIR_ENV: &str = "ODEUG_ASSETS_DIR";

static ASSETS_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Devuelve la carpeta `assets` que debe usar el juego.
///
/// Orden de búsqueda:
/// 1. La ruta indicada por `ODEUG_ASSETS_DIR`, si está definida.
/// 2. `<carpeta del ejecutable>/assets` (distribución portable).
/// 3. `<carpeta del ejecutable>/../assets` (por si el ejecutable va en `bin/`).
/// 4. `<raíz del proyecto>/assets` (desarrollo con `cargo run`).
/// 5. `<directorio actual>/assets`.
///
/// El resultado se calcula una sola vez y se reutiliza durante toda la
/// ejecución. Si ninguna candidata existe todavía se devuelve `assets`, de modo
/// que los mensajes de error muestren una ruta relativa reconocible.
pub fn assets_dir() -> &'static Path {
    ASSETS_DIR.get_or_init(|| {
        if let Some(configured) = std::env::var_os(ASSETS_DIR_ENV) {
            if !configured.is_empty() {
                return PathBuf::from(configured);
            }
        }

        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Ok(executable) = std::env::current_exe() {
            if let Some(directory) = executable.parent() {
                candidates.push(directory.join("assets"));
                if let Some(parent) = directory.parent() {
                    candidates.push(parent.join("assets"));
                }
            }
        }
        candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"));
        if let Ok(current) = std::env::current_dir() {
            candidates.push(current.join("assets"));
        }

        candidates
            .into_iter()
            .find(|candidate| candidate.is_dir())
            .unwrap_or_else(|| PathBuf::from("assets"))
    })
}

/// Construye la ruta de un recurso dentro de [`assets_dir`].
///
/// `relative` se interpreta respecto a la carpeta `assets`, por ejemplo
/// `asset("blocks.json")` o `asset("textures/blocks/dirt.png")`.
pub fn asset(relative: impl AsRef<Path>) -> PathBuf {
    assets_dir().join(relative)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assets_dir_exists_in_development() {
        assert!(
            assets_dir().is_dir(),
            "la carpeta de recursos debe existir: {}",
            assets_dir().display()
        );
    }

    #[test]
    fn asset_joins_relative_path() {
        let path = asset("blocks.json");
        assert!(path.starts_with(assets_dir()));
        assert!(path.ends_with("blocks.json"));
    }
}
