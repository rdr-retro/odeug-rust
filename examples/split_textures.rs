//! Genera los PNG individuales a partir de los *sprite sheets* del proyecto.
//!
//! Se ejecuta con `cargo run --example split_textures`. El juego ya no lee
//! `texture.png`, `block_menu.png`, `hotbar.png`, `font/font.png` ni `fire.gif`
//! directamente: [`odeug_rust::world::texture_atlas::TextureAtlas::load`] y
//! [`odeug_rust::ui::UiRenderer::new`] reconstruyen sus atlas en memoria desde
//! los recortes que escribe esta herramienta.
//!
//! Los archivos se reparten así:
//!
//! - `assets/textures/blocks/<slug>.png`: una textura por entrada de
//!   `blocks.json`.
//! - `assets/textures/fire/fire_XX.png`: los 12 frames de `fire.gif` ya
//!   escalados y con alfa, tal como los usa el shader.
//! - `assets/textures/font/ascii_XXX.png`: un glifo por entrada de
//!   `font.json`.
//! - `assets/textures/block_menu/panel.png`, `item_XX.png` y `hotbar_XX.png`:
//!   el fondo del selector y sus iconos.
//! - `assets/textures/hotbar/slot_XX.png`, `selector.png`, `hotbar_base.png` y
//!   `face.png`: las piezas de `hotbar.png`.
//!
//! Las hojas originales se conservan como fuente; la herramienta se puede
//! volver a ejecutar sin borrar nada.

use std::path::Path;

use image::{RgbaImage, imageops};
use odeug_rust::ui::font_glyph_path;
use odeug_rust::world::texture_atlas::{
    block_texture_path, block_texture_slug, parse_block_sprites, write_fire_frames,
};
use serde_json::Value;

fn main() -> Result<(), String> {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let textures = assets.join("textures");

    let blocks = split_blocks(&assets)?;
    let fire = write_fire_frames(&textures.join("fire"))?;
    let glyphs = split_font(&assets)?;
    let (menu_items, menu_slots) = split_block_menu(&assets)?;
    let hotbar = split_hotbar(&assets)?;

    println!("bloques: {blocks}");
    println!("frames de fuego: {fire}");
    println!("glifos: {glyphs}");
    println!("selector de bloques: {menu_items} iconos, {menu_slots} ranuras");
    println!("piezas de hotbar: {hotbar}");
    println!("texturas individuales escritas en {}", textures.display());
    Ok(())
}

/// Recorta cada entrada de `blocks.json` de `texture.png`.
///
/// Algunas entradas (`slidermenu`, `splashscreen`) declaran un píxel más de lo
/// que cabe en el atlas. Esos recortes se rellenan con transparencia hasta el
/// tamaño declarado para que el cargador pueda validarlos; al recomponer, el
/// píxel sobrante queda fuera del lienzo y el resultado es idéntico al original.
fn split_blocks(assets: &Path) -> Result<usize, String> {
    let atlas = open_rgba(&assets.join("texture.png"))?;
    let sprites = parse_block_sprites(assets)?;
    for sprite in &sprites {
        let visible_w = sprite.width.min(atlas.width().saturating_sub(sprite.x));
        let visible_h = sprite
            .height
            .min(atlas.height().saturating_sub(sprite.y));
        if visible_w == 0 || visible_h == 0 {
            return Err(format!(
                "{} queda fuera de texture.png",
                block_texture_slug(&sprite.name, &sprite.variant)
            ));
        }
        let visible =
            imageops::crop_imm(&atlas, sprite.x, sprite.y, visible_w, visible_h).to_image();
        let piece = if visible_w == sprite.width && visible_h == sprite.height {
            visible
        } else {
            let mut padded = RgbaImage::new(sprite.width, sprite.height);
            imageops::replace(&mut padded, &visible, 0, 0);
            padded
        };
        save(&piece, &block_texture_path(assets, &sprite.name, &sprite.variant))?;
    }
    Ok(sprites.len())
}

/// Recorta cada glifo de `font/font.png` usando las coordenadas de `font.json`.
fn split_font(assets: &Path) -> Result<usize, String> {
    let source = open_rgba(&assets.join("font").join("font.png"))?;
    let json = std::fs::read_to_string(assets.join("font").join("font.json"))
        .map_err(|error| format!("No se pudo leer font.json: {error}"))?;
    let entries: Vec<Value> =
        serde_json::from_str(&json).map_err(|error| format!("font.json no es válido: {error}"))?;

    let mut written = 0;
    for entry in &entries {
        let Some(character) = entry
            .get("char")
            .and_then(Value::as_str)
            .and_then(|text| text.chars().next())
        else {
            continue;
        };
        let ascii = entry
            .get("ascii")
            .and_then(Value::as_u64)
            .map(|value| value as u32)
            .unwrap_or(character as u32);
        let read = |key| entry.get(key).and_then(Value::as_u64).unwrap_or(0) as u32;
        let (x, y, w, h) = (read("x"), read("y"), read("w"), read("h"));
        if w == 0 || h == 0 {
            continue;
        }
        let glyph = imageops::crop_imm(&source, x, y, w, h).to_image();
        save(&glyph, &font_glyph_path(assets, ascii))?;
        written += 1;
    }
    Ok(written)
}

/// Separa el fondo del selector de sus iconos y de las ranuras de la hotbar.
///
/// El fondo se guarda con el mismo tamaño y transparencia que la hoja original
/// para que la detección de límites de `UiRenderer` siga dando el mismo
/// resultado. Los rectángulos de iconos se rellenan con el gris del panel.
fn split_block_menu(assets: &Path) -> Result<(usize, usize), String> {
    let source = open_rgba(&assets.join("block_menu.png"))?;
    let json = std::fs::read_to_string(assets.join("block_menu.json"))
        .map_err(|error| format!("No se pudo leer block_menu.json: {error}"))?;
    let data: Value = serde_json::from_str(&json)
        .map_err(|error| format!("block_menu.json no es válido: {error}"))?;

    let directory = assets.join("textures").join("block_menu");
    let items = read_slots(&data, "items");
    let slots = read_slots(&data, "hotbar");

    let mut panel = source.clone();
    for (index, slot) in items.iter().enumerate() {
        let piece = crop_slot(&source, slot);
        save(&piece, &directory.join(format!("item_{index:02}.png")))?;
        fill_slot(&mut panel, &source, slot);
    }
    for (index, slot) in slots.iter().enumerate() {
        let piece = crop_slot(&source, slot);
        save(&piece, &directory.join(format!("hotbar_{index:02}.png")))?;
        fill_slot(&mut panel, &source, slot);
    }
    save(&panel, &directory.join("panel.png"))?;
    Ok((items.len(), slots.len()))
}

/// Separa `hotbar.png` en sus ranuras, selector, base y cara.
fn split_hotbar(assets: &Path) -> Result<usize, String> {
    let source = open_rgba(&assets.join("hotbar.png"))?;
    let json = std::fs::read_to_string(assets.join("hotbar.json"))
        .map_err(|error| format!("No se pudo leer hotbar.json: {error}"))?;
    let data: Value =
        serde_json::from_str(&json).map_err(|error| format!("hotbar.json no es válido: {error}"))?;

    let directory = assets.join("textures").join("hotbar");
    let slots = read_slots(&data, "slots");
    for (index, slot) in slots.iter().enumerate() {
        let piece = crop_slot(&source, slot);
        save(&piece, &directory.join(format!("slot_{index:02}.png")))?;
    }

    let mut written = slots.len();
    for (key, name) in [
        ("selector", "selector.png"),
        ("hotbar_base", "hotbar_base.png"),
        ("face", "face.png"),
    ] {
        let Some(slot) = read_slot(data.get(key)) else {
            continue;
        };
        let piece = crop_slot(&source, &slot);
        save(&piece, &directory.join(name))?;
        written += 1;
    }
    Ok(written)
}

#[derive(Clone, Copy)]
struct Slot {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

fn read_slots(data: &Value, key: &str) -> Vec<Slot> {
    data.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| read_slot(Some(entry)))
        .collect()
}

fn read_slot(entry: Option<&Value>) -> Option<Slot> {
    let entry = entry?;
    let read = |key| entry.get(key).and_then(Value::as_u64).unwrap_or(0) as u32;
    let slot = Slot {
        x: read("x"),
        y: read("y"),
        w: read("w"),
        h: read("h"),
    };
    (slot.w > 0 && slot.h > 0).then_some(slot)
}

fn crop_slot(source: &RgbaImage, slot: &Slot) -> RgbaImage {
    imageops::crop_imm(source, slot.x, slot.y, slot.w, slot.h).to_image()
}

/// Pinta el hueco del icono con el color del panel que lo rodea.
///
/// Se muestrea dos píxeles a la izquierda y arriba del rectángulo; si el borde
/// de la hoja no lo permite, se usa el píxel inmediatamente anterior.
fn fill_slot(panel: &mut RgbaImage, source: &RgbaImage, slot: &Slot) {
    let sample_x = slot.x.saturating_sub(2).min(source.width().saturating_sub(1));
    let sample_y = slot.y.saturating_sub(2).min(source.height().saturating_sub(1));
    let color = *source.get_pixel(sample_x, sample_y);
    for y in slot.y..(slot.y + slot.h).min(panel.height()) {
        for x in slot.x..(slot.x + slot.w).min(panel.width()) {
            panel.put_pixel(x, y, color);
        }
    }
}

fn open_rgba(path: &Path) -> Result<RgbaImage, String> {
    image::open(path)
        .map_err(|error| format!("No se pudo abrir {}: {error}", path.display()))
        .map(|image| image.to_rgba8())
}

fn save(image: &RgbaImage, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("No se pudo crear {}: {error}", parent.display()))?;
    }
    image
        .save(path)
        .map_err(|error| format!("No se pudo guardar {}: {error}", path.display()))
}
