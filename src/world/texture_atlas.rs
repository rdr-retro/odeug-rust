use image::{AnimationDecoder, RgbaImage};
use std::path::{Path, PathBuf};
use std::{collections::HashMap, fs::File, io::BufReader};

use crate::world::block::{BlockFace, BlockId};

/// Ancho del atlas que se sube a la GPU.
///
/// Las texturas individuales se recomponen en memoria en este lienzo para que
/// el shader de chunks siga usando coordenadas UV de un único `sampler2D`.
pub const ATLAS_WIDTH: u32 = 1024;
/// Alto del atlas que se sube a la GPU.
pub const ATLAS_HEIGHT: u32 = 1024;

/// Zona reservada dentro del atlas para los frames animados de fuego.
const FIRE_ATLAS_X: u32 = 256;
const FIRE_ATLAS_Y: u32 = 0;
const FIRE_FRAME_SIZE: u32 = 64;
const FIRE_FRAME_COUNT: usize = 12;

#[derive(Clone, Copy, Debug)]
pub struct TextureRegion {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
}

/// Recorte de un bloque o variante definido en `blocks.json`.
///
/// `name` es el nombre original del JSON y `variant` la cara (`A`, `B`, `C`,
/// `F1`…) o el índice de planta (`0`, `1`). La pareja identifica tanto la
/// región UV como el archivo individual en `assets/textures/blocks`.
#[derive(Clone, Debug)]
pub struct BlockSprite {
    pub name: String,
    pub variant: String,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

pub struct TextureAtlas {
    texture_id: u32,
    regions: HashMap<(String, String), TextureRegion>,
    fire_frames: [TextureRegion; 12],
}

/// Convierte un nombre de `blocks.json` en un nombre de archivo seguro.
///
/// Se pasa a minúsculas, se sustituyen los caracteres no alfanuméricos por un
/// único `_` y se recorta el sufijo sobrante. La variante se añade con otro
/// `_`; así `Coal Ore` → `coal_ore` y `grass`/`A` → `grass_a`. Los nombres son
/// únicos para el `blocks.json` actual (hay una prueba que lo comprueba).
pub fn block_texture_slug(name: &str, variant: &str) -> String {
    fn slug(value: &str) -> String {
        let mut out = String::new();
        let mut last_underscore = false;
        for character in value.to_lowercase().chars() {
            if character.is_ascii_alphanumeric() {
                out.push(character);
                last_underscore = false;
            } else if !last_underscore && !out.is_empty() {
                out.push('_');
                last_underscore = true;
            }
        }
        while out.ends_with('_') {
            out.pop();
        }
        out
    }

    let base = slug(name);
    let suffix = slug(variant);
    if suffix.is_empty() {
        base
    } else {
        format!("{base}_{suffix}")
    }
}

/// Ruta del PNG individual de un bloque dentro de `assets/textures/blocks`.
pub fn block_texture_path(assets: &Path, name: &str, variant: &str) -> PathBuf {
    assets
        .join("textures")
        .join("blocks")
        .join(format!("{}.png", block_texture_slug(name, variant)))
}

/// Lee `assets/blocks.json` y devuelve los recortes del atlas original.
///
/// La herramienta `cargo run --example split_textures` usa esta lista para
/// generar los archivos individuales; [`TextureAtlas::load`] la usa para
/// recomponer el atlas en memoria.
pub fn parse_block_sprites(assets: &Path) -> Result<Vec<BlockSprite>, String> {
    let json_path = assets.join("blocks.json");
    let json = std::fs::read_to_string(&json_path)
        .map_err(|error| format!("No se pudo leer {}: {error}", json_path.display()))?;
    parse_block_sprites_json(&json)
}

fn parse_block_sprites_json(json: &str) -> Result<Vec<BlockSprite>, String> {
    let document: serde_json::Value =
        serde_json::from_str(json).map_err(|error| format!("blocks.json no es válido: {error}"))?;
    let blocks = document
        .get("blocks")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "blocks.json no contiene el array 'blocks'".to_owned())?;
    let mut sprites = Vec::with_capacity(blocks.len());
    for block in blocks {
        let Some(name) = block.get("name").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let variant = block
            .get("face")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .or_else(|| {
                block
                    .get("plant")
                    .and_then(serde_json::Value::as_u64)
                    .map(|plant| plant.to_string())
            })
            .unwrap_or_default();
        sprites.push(BlockSprite {
            name: name.to_owned(),
            variant,
            x: number(block, "x")? as u32,
            y: number(block, "y")? as u32,
            width: number(block, "w")? as u32,
            height: number(block, "h")? as u32,
        });
    }
    Ok(sprites)
}

impl TextureAtlas {
    /// Carga las texturas individuales de `assets/textures` y recompone el atlas.
    ///
    /// Cada recorte de `blocks.json` se lee de
    /// `assets/textures/blocks/<slug>.png`; los 12 frames de fuego se leen de
    /// `assets/textures/fire/fire_XX.png` (con respaldo al `fire.gif` original
    /// si faltan). El lienzo resultante conserva las mismas coordenadas que el
    /// `texture.png` del juego Java, así que las regiones UV no cambian.
    pub fn load() -> Result<Self, String> {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let sprites = parse_block_sprites(&assets)?;

        let mut image = RgbaImage::new(ATLAS_WIDTH, ATLAS_HEIGHT);
        for sprite in &sprites {
            let path = block_texture_path(&assets, &sprite.name, &sprite.variant);
            let piece = image::open(&path)
                .map_err(|error| format!("No se pudo abrir {}: {error}", path.display()))?
                .to_rgba8();
            if piece.width() != sprite.width || piece.height() != sprite.height {
                return Err(format!(
                    "{} mide {}x{} y blocks.json espera {}x{}",
                    path.display(),
                    piece.width(),
                    piece.height(),
                    sprite.width,
                    sprite.height
                ));
            }
            image::imageops::replace(
                &mut image,
                &piece,
                i64::from(sprite.x),
                i64::from(sprite.y),
            );
        }

        let width = image.width();
        let height = image.height();
        let mut regions = parse_regions(&sprites, width, height);
        let fire_frames = load_fire_frames(&assets, &mut image)?;
        for (index, region) in fire_frames.iter().copied().enumerate() {
            regions.insert(("fire".to_owned(), format!("F{}", index + 1)), region);
        }
        regions.insert(("fire".to_owned(), String::new()), fire_frames[0]);

        let mut texture_id = 0;
        unsafe {
            gl::GenTextures(1, &mut texture_id);
            gl::BindTexture(gl::TEXTURE_2D, texture_id);
            gl::PixelStorei(gl::UNPACK_ALIGNMENT, 1);
            gl::TexImage2D(
                gl::TEXTURE_2D,
                0,
                gl::RGBA8 as i32,
                width as i32,
                height as i32,
                0,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                image.as_raw().as_ptr().cast(),
            );
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::NEAREST as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::NEAREST as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as i32);
            gl::BindTexture(gl::TEXTURE_2D, 0);
        }

        Ok(Self {
            texture_id,
            regions,
            fire_frames,
        })
    }

    pub fn texture_id(&self) -> u32 {
        self.texture_id
    }

    pub fn fire_frames(&self) -> &[TextureRegion; 12] {
        &self.fire_frames
    }

    pub fn water_frames(&self) -> [TextureRegion; 5] {
        std::array::from_fn(|i| {
            self.region_named("water", &format!("F{}", i + 1))
                .unwrap_or(self.fire_frames[0])
        })
    }

    pub fn lava_frames(&self) -> [TextureRegion; 5] {
        std::array::from_fn(|i| {
            self.region_named("lava", &format!("F{}", i + 1))
                .unwrap_or(self.fire_frames[0])
        })
    }

    pub fn region(&self, block: BlockId, face: BlockFace) -> Option<TextureRegion> {
        let definition = block.definition();
        if definition.texture_name.is_empty() {
            return None;
        }
        let name = definition.texture_name;
        let face_key = match (block, face) {
            (BlockId::Grass, BlockFace::Top) => "A",
            (BlockId::Grass, BlockFace::Bottom) => "C",
            (BlockId::Grass, _) => "B",
            (BlockId::Wood, BlockFace::Top | BlockFace::Bottom) => "A",
            (BlockId::Sandstone, BlockFace::Top) => "A",
            (BlockId::Sandstone, BlockFace::Bottom) => "C",
            (BlockId::Sandstone, _) => "B",
            (BlockId::Snow, BlockFace::Top) => "A",
            (BlockId::Snow, BlockFace::Bottom) => "C",
            (BlockId::Snow, _) => "B",
            (BlockId::AliagaBase, _) => "0",
            (BlockId::AliagaTop, _) => "1",
            _ => "",
        };
        self.regions
            .get(&(name.to_owned(), face_key.to_owned()))
            .copied()
            .or_else(|| self.regions.get(&(name.to_owned(), String::new())).copied())
    }

    /// Devuelve una región por el nombre y la cara/variante de `blocks.json`.
    pub fn region_named(&self, name: &str, variant: &str) -> Option<TextureRegion> {
        self.regions
            .get(&(name.to_lowercase(), variant.to_owned()))
            .copied()
            .or_else(|| {
                self.regions
                    .get(&(name.to_lowercase(), String::new()))
                    .copied()
            })
    }
}

impl Drop for TextureAtlas {
    fn drop(&mut self) {
        unsafe { gl::DeleteTextures(1, &self.texture_id) };
    }
}

/// Decodifica `fire.gif` y devuelve los 12 frames ya escalados a 64×64.
///
/// Replica el reparto de Java (12 posiciones sobre todos los frames del GIF),
/// la síntesis de alfa del fondo negro y el escalado nearest. La herramienta
/// `split_textures` usa esta función para escribir los PNG individuales.
fn scaled_fire_frames() -> Result<Vec<RgbaImage>, String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fire.gif");
    let file = File::open(&path)
        .map_err(|error| format!("No se pudo abrir {}: {error}", path.display()))?;
    let decoder = image::codecs::gif::GifDecoder::new(BufReader::new(file))
        .map_err(|error| format!("GIF de fuego inválido: {error}"))?;
    let frames = decoder
        .into_frames()
        .collect_frames()
        .map_err(|error| format!("No se pudieron leer frames de fuego: {error}"))?;
    if frames.is_empty() {
        return Err("El GIF de fuego no contiene frames".to_owned());
    }

    let mut scaled_frames = Vec::with_capacity(FIRE_FRAME_COUNT);
    for index in 0..FIRE_FRAME_COUNT {
        // Java reparte los 12 frames del atlas sobre todos los del GIF.
        let frame_index = if frames.len() <= 1 {
            0
        } else {
            (index as f32 * (frames.len() - 1) as f32 / (FIRE_FRAME_COUNT - 1) as f32).round()
                as usize
        };
        let mut frame = frames[frame_index.min(frames.len() - 1)].buffer().clone();
        // El GIF de fuego no trae canal alfa: Java lo sintetiza desde el fondo negro.
        if !has_transparent_pixels(&frame) {
            apply_synthetic_alpha_key(&mut frame);
        }
        scaled_frames.push(scale_fire_frame_nearest(
            &frame,
            FIRE_FRAME_SIZE,
            FIRE_FRAME_SIZE,
        ));
    }
    Ok(scaled_frames)
}

/// Copia los frames de fuego en la zona reservada del atlas y calcula sus UV.
fn blit_fire_frames(
    atlas: &mut RgbaImage,
    frames: &[RgbaImage],
) -> Result<[TextureRegion; FIRE_FRAME_COUNT], String> {
    if frames.len() != FIRE_FRAME_COUNT {
        return Err(format!(
            "Se esperaban {FIRE_FRAME_COUNT} frames de fuego y llegaron {}",
            frames.len()
        ));
    }
    if atlas.width() < FIRE_ATLAS_X + FIRE_FRAME_COUNT as u32 * FIRE_FRAME_SIZE
        || atlas.height() < FIRE_ATLAS_Y + FIRE_FRAME_SIZE
    {
        return Err("El atlas no tiene espacio reservado para los 12 frames de fuego".to_owned());
    }

    let mut regions = [TextureRegion {
        u0: 0.0,
        v0: 0.0,
        u1: 0.0,
        v1: 0.0,
    }; FIRE_FRAME_COUNT];
    for (index, frame) in frames.iter().enumerate() {
        if frame.width() != FIRE_FRAME_SIZE || frame.height() != FIRE_FRAME_SIZE {
            return Err(format!(
                "El frame {index} mide {}x{} y se esperaban {FIRE_FRAME_SIZE}x{FIRE_FRAME_SIZE}",
                frame.width(),
                frame.height()
            ));
        }
        let x = FIRE_ATLAS_X + index as u32 * FIRE_FRAME_SIZE;
        image::imageops::replace(
            atlas,
            frame,
            i64::from(x),
            i64::from(FIRE_ATLAS_Y),
        );
        regions[index] = TextureRegion {
            u0: x as f32 / atlas.width() as f32,
            v0: FIRE_ATLAS_Y as f32 / atlas.height() as f32,
            u1: (x + FIRE_FRAME_SIZE) as f32 / atlas.width() as f32,
            v1: (FIRE_ATLAS_Y + FIRE_FRAME_SIZE) as f32 / atlas.height() as f32,
        };
    }
    Ok(regions)
}

/// Inyecta los frames de `fire.gif` en un atlas temporal.
///
/// Se conserva para las pruebas de referencia Java y para generar los PNG
/// individuales. El juego normal carga `assets/textures/fire/fire_XX.png`.
pub fn inject_fire_frames(atlas: &mut RgbaImage) -> Result<[TextureRegion; 12], String> {
    let frames = scaled_fire_frames()?;
    blit_fire_frames(atlas, &frames)
}

/// Escribe los 12 frames de fuego como PNG individuales en `destination`.
///
/// Devuelve cuántos archivos se generaron. Lo usa `split_textures` para que el
/// juego deje de depender del GIF en tiempo de ejecución.
pub fn write_fire_frames(destination: &Path) -> Result<usize, String> {
    let frames = scaled_fire_frames()?;
    std::fs::create_dir_all(destination).map_err(|error| {
        format!(
            "No se pudo crear {}: {error}",
            destination.display()
        )
    })?;
    for (index, frame) in frames.iter().enumerate() {
        let path = destination.join(format!("fire_{:02}.png", index + 1));
        frame
            .save(&path)
            .map_err(|error| format!("No se pudo guardar {}: {error}", path.display()))?;
    }
    Ok(frames.len())
}

/// Carga los frames individuales de fuego; si faltan, vuelve al GIF original.
fn load_fire_frames(
    assets: &Path,
    atlas: &mut RgbaImage,
) -> Result<[TextureRegion; FIRE_FRAME_COUNT], String> {
    let directory = assets.join("textures").join("fire");
    let mut frames = Vec::with_capacity(FIRE_FRAME_COUNT);
    for index in 0..FIRE_FRAME_COUNT {
        let path = directory.join(format!("fire_{:02}.png", index + 1));
        let Ok(frame) = image::open(&path) else {
            return inject_fire_frames(atlas);
        };
        frames.push(frame.to_rgba8());
    }
    blit_fire_frames(atlas, &frames)
}

/// Réplica de `OdeugFireAtlasSupport.scaleImageNearest`.
///
/// El mapeo de Java es `floor(destino / tamañoDestino * tamañoFuente)` sin el
/// medio píxel que usa `image::imageops::resize`; usar el mismo muestreo es
/// necesario para que el borde alfa de la llama caiga en los mismos píxeles.
fn scale_fire_frame_nearest(
    source: &image::RgbaImage,
    target_width: u32,
    target_height: u32,
) -> image::RgbaImage {
    let source_width = source.width().max(1);
    let source_height = source.height().max(1);
    let mut scaled = image::RgbaImage::new(target_width.max(1), target_height.max(1));
    for y in 0..scaled.height() {
        let source_y = (((y as f64) / (scaled.height() as f64) * source_height as f64) as u32)
            .min(source_height - 1);
        for x in 0..scaled.width() {
            let source_x = (((x as f64) / (scaled.width() as f64) * source_width as f64) as u32)
                .min(source_width - 1);
            scaled.put_pixel(x, y, *source.get_pixel(source_x, source_y));
        }
    }
    scaled
}

fn has_transparent_pixels(frame: &image::RgbaImage) -> bool {
    frame.pixels().any(|pixel| pixel[3] < 250)
}

/// Réplica de `OdeugFireAtlasSupport.applySyntheticAlphaKey`.
///
/// El GIF de fuego es opaco y usa negro como fondo. Java rellena desde los
/// bordes los píxeles casi negros, los vuelve transparentes y suaviza el alfa
/// de los píxeles oscuros del borde de la llama.
fn apply_synthetic_alpha_key(frame: &mut image::RgbaImage) {
    let width = frame.width() as usize;
    let height = frame.height() as usize;
    if width == 0 || height == 0 {
        return;
    }

    let mut transparent = vec![false; width * height];
    let mut queue = Vec::new();

    for x in 0..width {
        enqueue_fire_background_seed(frame, x, 0, width, &mut transparent, &mut queue);
        enqueue_fire_background_seed(frame, x, height - 1, width, &mut transparent, &mut queue);
    }
    for y in 1..height - 1 {
        enqueue_fire_background_seed(frame, 0, y, width, &mut transparent, &mut queue);
        enqueue_fire_background_seed(frame, width - 1, y, width, &mut transparent, &mut queue);
    }

    let mut head = 0;
    while head < queue.len() {
        let index = queue[head];
        head += 1;
        let x = index % width;
        let y = index / width;

        if x > 0 {
            enqueue_fire_background_fill(frame, x - 1, y, width, &mut transparent, &mut queue);
        }
        if x + 1 < width {
            enqueue_fire_background_fill(frame, x + 1, y, width, &mut transparent, &mut queue);
        }
        if y > 0 {
            enqueue_fire_background_fill(frame, x, y - 1, width, &mut transparent, &mut queue);
        }
        if y + 1 < height {
            enqueue_fire_background_fill(frame, x, y + 1, width, &mut transparent, &mut queue);
        }
    }

    for y in 0..height {
        for x in 0..width {
            let index = y * width + x;
            let pixel = frame.get_pixel_mut(x as u32, y as u32);
            let [r, g, b, alpha] = pixel.0;
            pixel.0[3] = if transparent[index] {
                0
            } else {
                soften_fire_edge_alpha(r, g, b, alpha)
            };
        }
    }
}

fn enqueue_fire_background_seed(
    frame: &image::RgbaImage,
    x: usize,
    y: usize,
    width: usize,
    transparent: &mut [bool],
    queue: &mut Vec<usize>,
) {
    let [r, g, b, _] = frame.get_pixel(x as u32, y as u32).0;
    if is_fire_background_seed(r, g, b) {
        enqueue_fire_background_pixel(x, y, width, transparent, queue);
    }
}

fn enqueue_fire_background_fill(
    frame: &image::RgbaImage,
    x: usize,
    y: usize,
    width: usize,
    transparent: &mut [bool],
    queue: &mut Vec<usize>,
) {
    let [r, g, b, _] = frame.get_pixel(x as u32, y as u32).0;
    if is_fire_background_fill_candidate(r, g, b) {
        enqueue_fire_background_pixel(x, y, width, transparent, queue);
    }
}

fn enqueue_fire_background_pixel(
    x: usize,
    y: usize,
    width: usize,
    transparent: &mut [bool],
    queue: &mut Vec<usize>,
) {
    let index = y * width + x;
    if !transparent[index] {
        transparent[index] = true;
        queue.push(index);
    }
}

fn is_fire_background_seed(r: u8, g: u8, b: u8) -> bool {
    let max = r.max(g).max(b);
    let sum = r as u16 + g as u16 + b as u16;
    max <= 18 || sum <= 24
}

fn is_fire_background_fill_candidate(r: u8, g: u8, b: u8) -> bool {
    let max = r.max(g).max(b);
    let sum = r as u16 + g as u16 + b as u16;
    max <= 34 || sum <= 48
}

fn soften_fire_edge_alpha(r: u8, g: u8, b: u8, alpha: u8) -> u8 {
    let max = r.max(g).max(b);
    let sum = r as u16 + g as u16 + b as u16;
    if max <= 26 || sum <= 40 {
        return 0;
    }
    if max <= 52 || sum <= 82 {
        let t = ((max as f32 - 26.0) / 26.0).clamp(0.0, 1.0);
        return (alpha as f32 * t).round().clamp(0.0, 255.0) as u8;
    }
    alpha
}

fn parse_regions(
    sprites: &[BlockSprite],
    atlas_width: u32,
    atlas_height: u32,
) -> HashMap<(String, String), TextureRegion> {
    let mut regions = HashMap::with_capacity(sprites.len());
    let inset = 0.05;
    for sprite in sprites {
        let x = sprite.x as f32;
        let y = sprite.y as f32;
        let width = sprite.width as f32;
        let height = sprite.height as f32;
        regions.insert(
            (sprite.name.to_lowercase(), sprite.variant.clone()),
            TextureRegion {
                u0: (x + inset) / atlas_width as f32,
                v0: (y + inset) / atlas_height as f32,
                u1: (x + width - inset) / atlas_width as f32,
                v1: (y + height - inset) / atlas_height as f32,
            },
        );
    }
    regions
}

fn number(block: &serde_json::Value, key: &str) -> Result<u64, String> {
    block
        .get(key)
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| format!("Entrada de bloque sin valor entero '{key}'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fire_gif_is_split_into_twelve_java_sized_atlas_frames() {
        let mut atlas = image::RgbaImage::new(1024, 1024);
        let frames = inject_fire_frames(&mut atlas)
            .expect("los recursos Java de fuego deben estar disponibles");
        assert_eq!(frames.len(), 12);
        assert!((frames[0].u0 - 0.25).abs() < f32::EPSILON);
        assert!((frames[11].u1 - 1.0).abs() < f32::EPSILON);

        // El GIF no trae alfa: debe sintetizarse desde el fondo negro.
        assert_eq!(atlas.get_pixel(256, 0)[3], 0);
        let frame_pixels = (0..64).flat_map(|y| (256..320).map(move |x| (x, y)));
        let mut transparent = 0;
        let mut opaque = 0;
        for (x, y) in frame_pixels {
            let alpha = atlas.get_pixel(x, y)[3];
            if alpha == 0 {
                transparent += 1;
            } else if alpha >= 250 {
                opaque += 1;
            }
        }
        assert!(transparent > 0, "el fondo negro debe quedar transparente");
        assert!(opaque > 0, "la llama debe conservar píxeles opacos");
    }

    #[test]
    fn block_texture_names_are_unique() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let sprites = parse_block_sprites(&assets).expect("blocks.json debe leerse");
        let mut seen = std::collections::HashSet::new();
        for sprite in &sprites {
            let slug = block_texture_slug(&sprite.name, &sprite.variant);
            assert!(
                seen.insert(slug.clone()),
                "el nombre de archivo {slug} se repite en blocks.json"
            );
        }
        assert_eq!(seen.len(), sprites.len());
    }

    #[test]
    fn split_block_textures_recompose_the_original_atlas() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let original = image::open(assets.join("texture.png"))
            .expect("falta assets/texture.png")
            .to_rgba8();
        let sprites = parse_block_sprites(&assets).expect("blocks.json debe leerse");
        let mut rebuilt = RgbaImage::new(original.width(), original.height());
        for sprite in &sprites {
            let path = block_texture_path(&assets, &sprite.name, &sprite.variant);
            let piece = image::open(&path)
                .unwrap_or_else(|error| panic!("falta {}: {error}", path.display()))
                .to_rgba8();
            assert_eq!(
                piece.dimensions(),
                (sprite.width, sprite.height),
                "{} no coincide con blocks.json",
                path.display()
            );
            image::imageops::replace(
                &mut rebuilt,
                &piece,
                i64::from(sprite.x),
                i64::from(sprite.y),
            );
        }
        // `texture.png` conserva píxeles fuera de las regiones declaradas (por
        // ejemplo en (80, 0)); el shader nunca los muestrea, así que la prueba
        // compara solo los rectángulos que blocks.json expone.
        let mut first_difference = None;
        let mut differences = 0usize;
        for sprite in &sprites {
            let max_x = (sprite.x + sprite.width).min(original.width());
            let max_y = (sprite.y + sprite.height).min(original.height());
            for y in sprite.y..max_y {
                for x in sprite.x..max_x {
                    let actual = rebuilt.get_pixel(x, y);
                    let expected = original.get_pixel(x, y);
                    if actual != expected {
                        differences += 1;
                        if first_difference.is_none() {
                            first_difference =
                                Some((x, y, actual.0.to_vec(), expected.0.to_vec()));
                        }
                    }
                }
            }
        }
        assert_eq!(
            differences, 0,
            "los PNG individuales no reproducen texture.png; primera diferencia: {first_difference:?}"
        );
    }

    #[test]
    fn split_fire_pngs_match_the_gif_frames() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut from_pngs = RgbaImage::new(1024, 1024);
        let png_frames = load_fire_frames(&assets, &mut from_pngs)
            .expect("los frames individuales de fuego deben cargarse");
        let mut from_gif = RgbaImage::new(1024, 1024);
        let gif_frames =
            inject_fire_frames(&mut from_gif).expect("fire.gif debe decodificarse");
        assert_eq!(png_frames.len(), gif_frames.len());
        for (png, gif) in png_frames.iter().zip(gif_frames.iter()) {
            assert_eq!(png.u0, gif.u0);
            assert_eq!(png.v0, gif.v0);
            assert_eq!(png.u1, gif.u1);
            assert_eq!(png.v1, gif.v1);
        }
        assert_eq!(
            from_pngs.as_raw(),
            from_gif.as_raw(),
            "los PNG de fuego no reproducen los frames del GIF"
        );
    }

    #[test]
    fn fire_frames_match_java_reference_pixels() {
        let mut atlas = image::RgbaImage::new(1024, 1024);
        inject_fire_frames(&mut atlas).expect("los frames de fuego deben generarse");
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fire_frames_java.png");
        let reference = image::open(path)
            .expect("falta el fixture Java de frames de fuego")
            .to_rgba8();
        assert_eq!(reference.dimensions(), (768, 64));

        // `FireAlphaFixture.java` reproduce el decodificado de GIF, la
        // síntesis de alfa y el escalado nearest de OdeugFireAtlasSupport.
        for frame in 0..12u32 {
            for y in 0..64u32 {
                for x in 0..64u32 {
                    let actual = atlas.get_pixel(256 + frame * 64 + x, y);
                    let expected = reference.get_pixel(frame * 64 + x, y);
                    assert_eq!(
                        actual, expected,
                        "diferencia con Java en el frame {frame}, píxel ({x}, {y})"
                    );
                }
            }
        }
    }
}
