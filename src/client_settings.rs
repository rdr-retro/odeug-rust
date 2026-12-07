//! Preferencias de cliente guardadas en `config/client.properties`.
//!
//! Replica las claves que `Odeug.loadClientSettings` y
//! `Odeug.saveClientSettings` leen y escriben para el FOV y las nubes. El
//! formato es el de `java.util.Properties`, de modo que un archivo generado por
//! Java puede leerse aquí y viceversa para esas claves.
//!
//! Los valores ausentes o inválidos conservan el valor por defecto, igual que
//! `parseFloatSetting`. Para los booleanos se imita `Boolean.parseBoolean`: solo
//! la cadena `true` (sin distinguir mayúsculas) activa la opción.

use std::{collections::HashMap, fs, io, path::Path};

/// FOV base por defecto de `Odeug.fovDegrees`.
pub const DEFAULT_FOV_DEGREES: f32 = 75.0;
/// Límite inferior del control de FOV de Java.
pub const MIN_FOV_DEGREES: f32 = 70.0;
/// Límite superior del control de FOV de Java.
pub const MAX_FOV_DEGREES: f32 = 110.0;
/// Volumen de música por defecto, igual que `Odeug.musicVolume` de Java.
pub const DEFAULT_MUSIC_VOLUME: f32 = 0.5;
/// Volumen de efectos por defecto, igual que `Odeug.sfxVolume` de Java.
pub const DEFAULT_SFX_VOLUME: f32 = 1.0;

/// Modos de escala de interfaz, equivalentes a los de Minecraft (sin Auto).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuiScaleMode {
    /// Escala fija 1x (Pequeño).
    Small = 0,
    /// Escala fija 2x (Normal).
    Normal = 1,
    /// Escala fija 3x (Grande).
    Large = 2,
    /// Escala fija 4x (Muy grande).
    ExtraLarge = 3,
}

impl Default for GuiScaleMode {
    fn default() -> Self {
        Self::Normal
    }
}

impl GuiScaleMode {
    /// Devuelve la etiqueta localizada para el menú.
    pub fn label(self) -> &'static str {
        match self {
            Self::Small => "Pequeño",
            Self::Normal => "Normal",
            Self::Large => "Grande",
            Self::ExtraLarge => "Muy grande",
        }
    }

    /// Avanza al siguiente modo en orden cíclico.
    pub fn next(self) -> Self {
        match self {
            Self::Small => Self::Normal,
            Self::Normal => Self::Large,
            Self::Large => Self::ExtraLarge,
            Self::ExtraLarge => Self::Small,
        }
    }

    /// Convierte el modo a un valor de escala entero (1-4).
    pub fn to_scale_value(self) -> i32 {
        match self {
            Self::Small => 1,
            Self::Normal => 2,
            Self::Large => 3,
            Self::ExtraLarge => 4,
        }
    }

    /// Crea un modo a partir del valor guardado (1-4).
    pub fn from_scale_value(value: i32) -> Self {
        match value {
            1 => Self::Small,
            2 => Self::Normal,
            3 => Self::Large,
            4 => Self::ExtraLarge,
            _ => Self::Normal,
        }
    }
}

/// Estado persistente de las opciones que comparte Rust con Java.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClientSettings {
    /// FOV base; `Odeug.fovDegrees`.
    pub fov_degrees: f32,
    /// Visibilidad global de las nubes; `Odeug.showClouds`.
    pub show_clouds: bool,
    /// Nubes volumétricas; `Odeug.use3DClouds`.
    pub use_3d_clouds: bool,
    /// Escala de la interfaz; 1=Pequeño, 2=Normal, 3=Grande, 4=Muy grande.
    pub gui_scale: GuiScaleMode,
    /// Volumen de música persistente (`musicVolume` en Java).
    pub music_volume: f32,
    /// Volumen de efectos persistente (`sfxVolume` en Java).
    pub sfx_volume: f32,
}

impl Default for ClientSettings {
    fn default() -> Self {
        Self {
            fov_degrees: DEFAULT_FOV_DEGREES,
            show_clouds: true,
            use_3d_clouds: true,
            gui_scale: GuiScaleMode::default(),
            music_volume: DEFAULT_MUSIC_VOLUME,
            sfx_volume: DEFAULT_SFX_VOLUME,
        }
    }
}

impl ClientSettings {
    /// Lee el archivo indicado. Si no existe o no puede abrirse, devuelve los
    /// valores por defecto; Java hace lo mismo salvo que informa del error.
    pub fn load(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(contents) => Self::parse(&contents),
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    eprintln!(
                        "No se pudieron cargar los ajustes de cliente ({}): {error}",
                        path.display()
                    );
                }
                Self::default()
            }
        }
    }

    /// Interpreta el contenido de un archivo de propiedades de Java.
    ///
    /// Las claves que no aparecen conservan el valor por defecto. Un
    /// `fovDegrees` en blanco o no numérico también lo conserva, mientras que
    /// un booleano presente pero distinto de `true` se interpreta como `false`,
    /// como `Boolean.parseBoolean`.
    pub fn parse(contents: &str) -> Self {
        let Some(properties) = parse_properties(contents) else {
            return Self::default();
        };
        let mut settings = Self::default();

        if let Some(value) = properties.get("fovDegrees") {
            settings.fov_degrees = parse_float_setting(value, settings.fov_degrees);
        }
        if let Some(value) = properties.get("showClouds") {
            settings.show_clouds = value.eq_ignore_ascii_case("true");
        }
        if let Some(value) = properties.get("use3DClouds") {
            settings.use_3d_clouds = value.eq_ignore_ascii_case("true");
        }
        if let Some(value) = properties.get("guiScale") {
            if let Ok(scale_value) = value.trim().parse::<i32>() {
                settings.gui_scale = GuiScaleMode::from_scale_value(scale_value);
            }
        }
        if let Some(value) = properties.get("musicVolume") {
            settings.music_volume =
                parse_float_setting(value, settings.music_volume).clamp(0.0, 1.0);
        }
        if let Some(value) = properties.get("sfxVolume") {
            settings.sfx_volume = parse_float_setting(value, settings.sfx_volume).clamp(0.0, 1.0);
        }

        settings
    }

    /// Serializa las claves compartidas con el formato de `Properties.store`.
    pub fn to_properties(self) -> String {
        format!(
            "#odeug client settings\nfovDegrees={}\nshowClouds={}\nuse3DClouds={}\nguiScale={}\nmusicVolume={}\nsfxVolume={}\n",
            format_java_float(self.fov_degrees),
            self.show_clouds,
            self.use_3d_clouds,
            self.gui_scale.to_scale_value(),
            format_java_float(self.music_volume),
            format_java_float(self.sfx_volume),
        )
    }

    /// Escribe el archivo, creando el directorio `config` si hace falta.
    ///
    /// Conserva las claves de `client.properties` que Rust no interpreta, como
    /// `masterVolume` o `fullscreen`, para no borrar ajustes de Java al
    /// compartir la carpeta de datos.
    pub fn save(self, path: &Path) -> io::Result<()> {
        let mut properties = match fs::read_to_string(path) {
            Ok(contents) => parse_properties(&contents).unwrap_or_default(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => HashMap::new(),
            Err(error) => return Err(error),
        };
        properties.insert("fovDegrees".to_owned(), format_java_float(self.fov_degrees));
        properties.insert("showClouds".to_owned(), self.show_clouds.to_string());
        properties.insert("use3DClouds".to_owned(), self.use_3d_clouds.to_string());
        properties.insert(
            "guiScale".to_owned(),
            self.gui_scale.to_scale_value().to_string(),
        );
        properties.insert(
            "musicVolume".to_owned(),
            format_java_float(self.music_volume.clamp(0.0, 1.0)),
        );
        properties.insert(
            "sfxVolume".to_owned(),
            format_java_float(self.sfx_volume.clamp(0.0, 1.0)),
        );

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, serialize_properties(&properties))
    }
}

fn parse_float_setting(value: &str, fallback: f32) -> f32 {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return fallback;
    }
    parse_java_float(trimmed).unwrap_or(fallback)
}

/// Formatea un `f32` con los nombres que espera `Float.parseFloat` al releerlo:
/// `NaN`, `Infinity` y `-Infinity` en lugar de los nombres de Rust.
fn format_java_float(value: f32) -> String {
    if value.is_nan() {
        "NaN".to_owned()
    } else if value == f32::INFINITY {
        "Infinity".to_owned()
    } else if value == f32::NEG_INFINITY {
        "-Infinity".to_owned()
    } else {
        value.to_string()
    }
}

/// Replica `Float.parseFloat` para los valores que puede contener un archivo de
/// propiedades.
///
/// Acepta `NaN`, `Infinity`, notación decimal con exponente, notación
/// hexadecimal con exponente binario y el sufijo opcional `f`/`F`/`d`/`D`.
/// Los nombres especiales distinguen mayúsculas y un signo inicial es válido,
/// igual que en Java.
fn parse_java_float(value: &str) -> Option<f32> {
    let (negative, unsigned) = match value.as_bytes().first() {
        Some(b'-') => (true, &value[1..]),
        Some(b'+') => (false, &value[1..]),
        _ => (false, value),
    };

    if unsigned == "NaN" {
        return Some(f32::NAN);
    }
    if unsigned == "Infinity" {
        return Some(if negative {
            f32::NEG_INFINITY
        } else {
            f32::INFINITY
        });
    }

    let unsigned = unsigned
        .strip_suffix(['f', 'F', 'd', 'D'])
        .unwrap_or(unsigned);
    if unsigned.is_empty() {
        return None;
    }

    let magnitude = if let Some(hex) = unsigned
        .strip_prefix("0x")
        .or_else(|| unsigned.strip_prefix("0X"))
    {
        parse_hex_float(hex)?
    } else {
        parse_decimal_float(unsigned)?
    };

    Some(if negative { -magnitude } else { magnitude })
}

/// Valida la gramática decimal de Java antes de delegar el redondeo a Rust.
///
/// Rust acepta `inf`/`nan` en minúsculas y otras formas que `Float.parseFloat`
/// rechaza; esta comprobación conserva el fallback de Java.
fn parse_decimal_float(value: &str) -> Option<f32> {
    let bytes = value.as_bytes();
    let mut index = 0;
    let mut digits = 0;

    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
        digits += 1;
    }
    if index < bytes.len() && bytes[index] == b'.' {
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return None;
    }

    if index < bytes.len() && matches!(bytes[index], b'e' | b'E') {
        index += 1;
        if index < bytes.len() && matches!(bytes[index], b'+' | b'-') {
            index += 1;
        }
        let exponent_start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index == exponent_start {
            return None;
        }
    }

    if index != bytes.len() {
        return None;
    }
    value.parse::<f32>().ok()
}

/// Mantisa hexadecimal con exponente binario obligatorio, como exige Java.
fn parse_hex_float(value: &str) -> Option<f32> {
    let (mantissa, exponent) = value.split_once(['p', 'P'])?;
    let exponent: i32 = exponent.parse().ok()?;

    let mut result = 0.0_f64;
    let mut fraction_scale = 1.0_f64;
    let mut seen_digit = false;
    let mut seen_point = false;
    for character in mantissa.chars() {
        if character == '.' {
            if seen_point {
                return None;
            }
            seen_point = true;
            continue;
        }
        let digit = character.to_digit(16)? as f64;
        seen_digit = true;
        if seen_point {
            fraction_scale /= 16.0;
            result += digit * fraction_scale;
        } else {
            result = result * 16.0 + digit;
        }
    }
    if !seen_digit {
        return None;
    }

    Some((result * 2.0_f64.powi(exponent)) as f32)
}

/// Parser de `java.util.Properties` suficiente para las claves usadas.
///
/// Admite continuaciones de línea, comentarios con `#` o `!`, separadores `=`,
/// `:` o espacio, y las secuencias de escape habituales (`\t`, `\n`, `\r`, `\f`,
/// `\\`, `\uXXXX`). Devuelve `None` si encuentra un escape Unicode mal formado,
/// como la implementación de Java.
fn parse_properties(contents: &str) -> Option<HashMap<String, String>> {
    let mut properties = HashMap::new();
    for raw_line in logical_lines(contents) {
        let line = raw_line.trim_start_matches([' ', '\t', '\u{000c}']);
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }

        let mut escaped = false;
        let mut separator = None;
        for (index, character) in line.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            match character {
                '\\' => escaped = true,
                '=' | ':' | ' ' | '\t' | '\u{000c}' => {
                    separator = Some((index, character));
                    break;
                }
                _ => {}
            }
        }

        let Some((index, character)) = separator else {
            properties.insert(unescape(line)?, String::new());
            continue;
        };

        let key = unescape(&line[..index])?;
        let mut rest = &line[index..];
        if character == ' ' || character == '\t' || character == '\u{000c}' {
            rest = rest.trim_start_matches([' ', '\t', '\u{000c}']);
        }
        rest = rest
            .strip_prefix('=')
            .or_else(|| rest.strip_prefix(':'))
            .unwrap_or(rest);
        rest = rest.trim_start_matches([' ', '\t', '\u{000c}']);
        properties.insert(key, unescape(rest)?);
    }
    Some(properties)
}

/// Une las líneas naturales que terminan en un número impar de barras
/// invertidas, eliminando la barra final y el espacio inicial de la siguiente,
/// como `Properties$LineReader`.
fn logical_lines(contents: &str) -> Vec<String> {
    let normalized = contents.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut continuing = false;
    for raw_line in normalized.split('\n') {
        let raw_line = if continuing {
            raw_line.trim_start_matches([' ', '\t', '\u{000c}'])
        } else {
            raw_line
        };

        let trailing_backslashes = raw_line
            .chars()
            .rev()
            .take_while(|character| *character == '\\')
            .count();
        if trailing_backslashes % 2 == 1 {
            current.push_str(&raw_line[..raw_line.len() - 1]);
            continuing = true;
        } else {
            current.push_str(raw_line);
            lines.push(std::mem::take(&mut current));
            continuing = false;
        }
    }
    if continuing || !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// Serializa un mapa de propiedades con el formato de `Properties.store`.
///
/// Ordena las claves para que el archivo sea determinista y conserva las claves
/// desconocidas que ya estuvieran en disco.
fn serialize_properties(properties: &HashMap<String, String>) -> String {
    let mut entries: Vec<_> = properties.iter().collect();
    entries.sort_by(|left, right| left.0.cmp(right.0));

    let mut output = String::from("#odeug client settings\n");
    for (key, value) in entries {
        output.push_str(&escape_property(key, true));
        output.push('=');
        output.push_str(&escape_property(value, false));
        output.push('\n');
    }
    output
}

/// Escapa una clave o valor como `Properties.store(OutputStream)`, que usa
/// escapes ASCII para los caracteres de control y los separadores de clave.
fn escape_property(value: &str, is_key: bool) -> String {
    let mut escaped = String::with_capacity(value.len());
    for (index, character) in value.chars().enumerate() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '\t' => escaped.push_str("\\t"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\u{000c}' => escaped.push_str("\\f"),
            ' ' if is_key || index == 0 => escaped.push_str("\\ "),
            '=' | ':' | '#' | '!' if is_key => {
                escaped.push('\\');
                escaped.push(character);
            }
            character if character < ' ' || character > '~' => {
                use std::fmt::Write as _;
                let mut units = [0_u16; 2];
                for unit in character.encode_utf16(&mut units) {
                    let _ = write!(escaped, "\\u{unit:04X}");
                }
            }
            _ => escaped.push(character),
        }
    }
    escaped
}

fn unescape(value: &str) -> Option<String> {
    let mut units = Vec::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            push_utf16(&mut units, character);
            continue;
        }
        match characters.next() {
            Some('t') => push_utf16(&mut units, '\t'),
            Some('n') => push_utf16(&mut units, '\n'),
            Some('r') => push_utf16(&mut units, '\r'),
            Some('f') => push_utf16(&mut units, '\u{000c}'),
            Some('u') => {
                let digits: String = characters.by_ref().take(4).collect();
                if digits.len() != 4 {
                    return None;
                }
                units.push(u16::from_str_radix(&digits, 16).ok()?);
            }
            Some(other) => push_utf16(&mut units, other),
            None => push_utf16(&mut units, '\\'),
        }
    }
    String::from_utf16(&units).ok()
}

fn push_utf16(units: &mut Vec<u16>, character: char) {
    let mut buffer = [0_u16; 2];
    units.extend_from_slice(character.encode_utf16(&mut buffer));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_java() {
        let settings = ClientSettings::default();
        assert_eq!(settings.fov_degrees, 75.0);
        assert!(settings.show_clouds);
        assert_eq!(settings.gui_scale, GuiScaleMode::Normal);
        assert_eq!(settings.music_volume, DEFAULT_MUSIC_VOLUME);
        assert_eq!(settings.sfx_volume, DEFAULT_SFX_VOLUME);
    }

    #[test]
    fn parses_java_properties_format() {
        let contents = "\
            #odeug client settings\n\
            fovDegrees=92.5\n\
            showClouds=false\n\
            guiScale=2\n";
        let settings = ClientSettings::parse(contents);
        assert_eq!(settings.fov_degrees, 92.5);
        assert!(!settings.show_clouds);
        assert_eq!(settings.gui_scale, GuiScaleMode::Normal);
    }

    #[test]
    fn invalid_values_fall_back_like_java() {
        let contents = "fovDegrees=not-a-number\nshowClouds=yes\nguiScale=invalid\n";
        let settings = ClientSettings::parse(contents);
        assert_eq!(settings.fov_degrees, DEFAULT_FOV_DEGREES);
        assert!(!settings.show_clouds);
        assert_eq!(settings.gui_scale, GuiScaleMode::Normal);
    }

    #[test]
    fn missing_settings_keep_defaults() {
        let settings = ClientSettings::parse("fovDegrees=80\n");
        assert_eq!(settings.fov_degrees, 80.0);
        assert!(settings.show_clouds);
        assert_eq!(settings.gui_scale, GuiScaleMode::Normal);
    }

    #[test]
    fn round_trips_through_properties() {
        let settings = ClientSettings {
            fov_degrees: 88.0,
            show_clouds: false,
            use_3d_clouds: true,
            gui_scale: GuiScaleMode::Large,
            music_volume: 0.72,
            sfx_volume: 0.38,
        };
        assert_eq!(ClientSettings::parse(&settings.to_properties()), settings);
    }

    #[test]
    fn serializes_java_special_floats() {
        for (fov_degrees, text) in [
            (f32::NAN, "NaN"),
            (f32::INFINITY, "Infinity"),
            (f32::NEG_INFINITY, "-Infinity"),
        ] {
            let settings = ClientSettings {
                fov_degrees,
                show_clouds: true,
                use_3d_clouds: true,
                gui_scale: GuiScaleMode::Normal,
                music_volume: DEFAULT_MUSIC_VOLUME,
                sfx_volume: DEFAULT_SFX_VOLUME,
            };
            assert!(
                settings
                    .to_properties()
                    .contains(&format!("fovDegrees={text}\n"))
            );
        }
    }

    #[test]
    fn save_preserves_unknown_keys() {
        let directory = std::env::temp_dir().join(format!(
            "odeug-client-settings-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let path = directory.join("client.properties");
        fs::create_dir_all(&directory).expect("directorio temporal");
        fs::write(
            &path,
            "masterVolume=0.35\nfovDegrees=70\nshowClouds=false\nshowFog=true\n",
        )
        .expect("archivo inicial");

        ClientSettings {
            fov_degrees: 92.0,
            show_clouds: true,
            use_3d_clouds: true,
            gui_scale: GuiScaleMode::Normal,
            music_volume: DEFAULT_MUSIC_VOLUME,
            sfx_volume: DEFAULT_SFX_VOLUME,
        }
        .save(&path)
        .expect("guardar ajustes");

        let contents = fs::read_to_string(&path).expect("leer ajustes");
        assert!(contents.contains("masterVolume=0.35"));
        assert!(contents.contains("showFog=true"));
        assert!(contents.contains("fovDegrees=92"));
        assert!(contents.contains("showClouds=true"));
        assert!(contents.contains("guiScale=2"));

        let settings = ClientSettings::parse(&contents);
        assert_eq!(settings.fov_degrees, 92.0);
        assert!(settings.show_clouds);
        assert_eq!(settings.gui_scale, GuiScaleMode::Normal);

        fs::remove_dir_all(&directory).ok();
    }
}
