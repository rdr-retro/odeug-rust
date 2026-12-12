use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::CString,
    path::{Path, PathBuf},
};

use serde_json::Value;

use crate::generation_config::{LegacyGenLayerConfig, WorldType};
use crate::world::{
    block::BlockId,
    texture_atlas::{TextureAtlas, TextureRegion},
};

// Import CloudQuality for video settings
use crate::client_settings::CloudQuality;

// Almacena el modo de escala de interfaz actual para que `gui_scale` pueda
// acceder a él sin necesidad de pasarlo por toda la cadena de llamadas.
// Se actualiza cada frame desde `main.rs` a través de `UiSettings::gui_scale`.
thread_local! {
    static CURRENT_GUI_SCALE_MODE: RefCell<crate::client_settings::GuiScaleMode> = RefCell::new(crate::client_settings::GuiScaleMode::Normal);
}

/// Establece el modo de escala de interfaz para el frame actual.
pub fn set_gui_scale_mode(mode: crate::client_settings::GuiScaleMode) {
    CURRENT_GUI_SCALE_MODE.with(|cell| *cell.borrow_mut() = mode);
}

/// Obtiene el modo de escala de interfaz actual.
fn current_gui_scale_mode() -> crate::client_settings::GuiScaleMode {
    CURRENT_GUI_SCALE_MODE.with(|cell| *cell.borrow())
}

/// Pantallas incluidas en la primera capa de interfaz Rust.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UiScreen {
    /// Pantalla de presentación inicial de los estudios.
    Splash,
    /// Menú de título.
    MainMenu,
    /// Selector inicial de mundos en memoria.
    WorldSelect,
    /// Variante de servidor/multijugador del selector original.
    Multiplayer,
    /// Formulario de creación de mundo con nombre, semilla y tipo.
    CreateWorld,
    /// Mundo activo.
    Playing,
    /// Selector de bloques abierto con E.
    BlockMenu,
    /// Overlay de pausa sobre el mundo.
    PauseMenu,
    /// Pantalla sencilla de opciones.
    Options,
    /// Ajustes de vídeo del dashboard de pausa.
    VideoOptions,
    /// Ajustes de entrada del dashboard de pausa.
    InputOptions,
    /// Pantalla de carga con el fondo de tierra mientras se prepara un mundo.
    Loading,
}

/// Etiquetas de las tarjetas verticales del dashboard, en orden de pestaña.
const PAUSE_TAB_LABELS: [&str; 4] = ["Game", "Options", "Video", "Input"];
/// Número de pestañas del dashboard; se usa para animar, dibujar y detectar clics.
pub const PAUSE_TAB_COUNT: usize = PAUSE_TAB_LABELS.len();
/// Prefijo que `clicked_button` devuelve para las tarjetas del dashboard.
pub const PAUSE_TAB_BUTTON_BASE: usize = 10;
/// Prefijo que `clicked_button` devuelve para cabecera, filas y `Done` de `Input`.
///
/// Se separa de [`PAUSE_TAB_BUTTON_BASE`] para que las filas nunca puedan
/// confundirse con una pestaña, aunque la página tenga muchas entradas.
pub const INPUT_ITEM_BUTTON_BASE: usize = 100;

/// Resoluciones de ventana que ofrece el control de vídeo.
///
/// El índice es el valor que `main.rs` guarda en `UiSettings::resolution`; el
/// tamaño se aplica con `Engine::set_window_size`. Se ordenan de menor a mayor
/// para que el ciclo con clic izquierdo/derecho sea predecible.
pub const RESOLUTION_PRESETS: [(i32, i32); 7] = [
    (1024, 576),
    (1280, 720),
    (1366, 768),
    (1600, 900),
    (1920, 1080),
    (2560, 1440),
    (3840, 2160),
];

/// Texto `AnchoxAlto` de una resolución, recortado al último preset si el índice
/// viene fuera de rango.
pub fn resolution_label(index: usize) -> String {
    let (width, height) = RESOLUTION_PRESETS[index.min(RESOLUTION_PRESETS.len() - 1)];
    format!("{width}x{height}")
}

/// Índice del preset más cercano a un tamaño de ventana real.
///
/// Se usa para que las opciones sigan mostrando un valor coherente después de
/// alternar con F11 o de redimensionar la ventana. La comparación es por
/// distancia euclídea al cuadrado, siempre con enteros de 64 bits.
pub fn nearest_resolution_index(width: i32, height: i32) -> usize {
    RESOLUTION_PRESETS
        .iter()
        .enumerate()
        .min_by_key(|(_, (preset_width, preset_height))| {
            let dx = i64::from(width) - i64::from(*preset_width);
            let dy = i64::from(height) - i64::from(*preset_height);
            dx * dx + dy * dy
        })
        .map_or(0, |(index, _)| index)
}

/// Valor de una fila de la pestaña `Input`.
#[derive(Clone, Copy, Debug)]
pub enum InputRowValue {
    /// Valor numérico con dos decimales.
    Number(f32),
    /// Interruptor On/Off.
    Toggle(bool),
    /// Texto ya localizado y estático.
    Text(&'static str),
}

impl Default for InputRowValue {
    fn default() -> Self {
        Self::Number(0.0)
    }
}

/// Fila de la pestaña `Input`: etiqueta de la acción y valor actual.
#[derive(Clone, Copy, Debug, Default)]
pub struct InputRow {
    /// Nombre de la acción o del ajuste.
    pub label: &'static str,
    /// Valor que se dibuja a la derecha.
    pub value: InputRowValue,
}

impl InputRowValue {
    /// Texto que se concatena a la etiqueta de la fila.
    fn display(self) -> String {
        match self {
            Self::Number(number) => format!("{number:.2}"),
            Self::Toggle(enabled) => {
                if enabled {
                    "ON".to_owned()
                } else {
                    "OFF".to_owned()
                }
            }
            Self::Text(text) => text.to_owned(),
        }
    }
}

/// Opciones visuales que se muestran en el menú de ajustes.
#[derive(Clone, Debug)]
pub struct UiSettings {
    /// Estado actual de VSync.
    pub vsync: bool,
    /// Índice dentro de [`RESOLUTION_PRESETS`].
    pub resolution: usize,
    /// Sensibilidad actual de cámara.
    pub sensitivity: f32,
    /// Equivale a `Odeug.fovDegrees`.
    pub fov_degrees: f32,
    /// Calidad de nubes: Off / Low / High.
    pub cloud_quality: CloudQuality,
    /// Escala de interfaz (1=Pequeño, 2=Normal, 3=Grande, 4=Muy grande).
    pub gui_scale: i32,
    /// Página activa de la pestaña `Input` (`0..input_page_count`).
    pub input_page: usize,
    /// Número total de páginas de `Input`.
    pub input_page_count: usize,
    /// Título corto de la página activa de `Input`.
    pub input_page_caption: &'static str,
    /// Filas de la página activa de controles.
    pub input_rows: Vec<InputRow>,
    /// Pista contextual del dispositivo activo.
    pub input_device: &'static str,
    /// Acción que está esperando una nueva asignación.
    pub input_capturing: Option<&'static str>,
    /// Si la cámara está en modo top-down (F2). Cuando está activo, se oculta
    /// la hotbar y la rueda del ratón controla el zoom de la cámara.
    pub top_down_mode: bool,
    /// Distancia de renderizado actual en chunks.
    pub render_distance: i32,
}

#[derive(Clone, Copy)]
struct Glyph {
    y: f32,
    h: f32,
    draw_x: f32,
    draw_w: f32,
    logical_width: f32,
    advance: f32,
}

/// Renderizador 2D para menús, texto bitmap y composición de sprites del juego.
///
/// Requiere un contexto OpenGL activo durante su creación, render y destrucción.
pub struct UiRenderer {
    program: u32,
    vao: u32,
    vbo: u32,
    font_texture: u32,
    atlas_texture: u32,
    logo_texture: u32,
    /// Relación alto/ancho real del PNG del logo, para no deformarlo al dibujar.
    logo_aspect: f32,
    block_menu_texture: u32,
    dashboard_button_texture: u32,
    button_region: TextureRegion,
    dirt_region: TextureRegion,
    splash_region: TextureRegion,

    block_menu_size: (f32, f32),
    block_menu_origin: (f32, f32),
    block_menu_items: Vec<[f32; 4]>,
    viewport_uniform: i32,
    font_sampler: i32,
    atlas_sampler: i32,
    logo_sampler: i32,
    block_menu_sampler: i32,
    dashboard_button_sampler: i32,
    glyphs: HashMap<char, Glyph>,
    atlas_width: f32,
    atlas_height: f32,
    pause_tabs_x: [f32; PAUSE_TAB_COUNT],
    pause_tabs_initialized: bool,
    pause_tabs_active: usize,
    pause_tabs_time: f64,
}

impl UiRenderer {
    /// Carga los sprites originales de splash e inventario, la fuente bitmap, el logo y el atlas; prepara los recursos OpenGL.
    pub fn new(atlas: &TextureAtlas) -> Result<Self, String> {
        let assets = crate::paths::assets_dir().to_path_buf();
        let font_json = std::fs::read_to_string(assets.join("font").join("font.json"))
            .map_err(|error| format!("No se pudo leer font.json: {error}"))?;
        let entries: Vec<Value> = serde_json::from_str(&font_json)
            .map_err(|error| format!("font.json no es válido: {error}"))?;
        let image = load_font_atlas(&assets, &entries)?;
        let atlas_width = image.width() as f32;
        let atlas_height = image.height() as f32;
        let button_region = atlas
            .region_named("buttonmenu", "")
            .ok_or("Falta la región buttonmenu del atlas")?;
        let dirt_region = atlas
            .region_named("dirt", "")
            .ok_or("Falta la región dirt del atlas")?;
        let splash_region = atlas
            .region_named("splashscreen", "")
            .ok_or("Falta la región splashscreen del atlas")?;
        let block_menu_path = assets.join("textures").join("block_menu").join("panel.png");
        let block_menu_image = image::open(&block_menu_path)
            .map_err(|error| {
                format!(
                    "No se pudo cargar el selector de bloques {}: {error}",
                    block_menu_path.display()
                )
            })?
            .to_rgba8();
        let menu_w = block_menu_image.width();
        let menu_h = block_menu_image.height();
        let mut min_x = menu_w;
        let mut min_y = menu_h;
        let mut max_x = 0;
        let mut max_y = 0;
        for y in 0..menu_h {
            for x in 0..menu_w {
                if block_menu_image.get_pixel(x, y).0[3] > 0 {
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x + 1);
                    max_y = max_y.max(y + 1);
                }
            }
        }
        if min_x >= max_x || min_y >= max_y {
            return Err("El sprite block_menu.png no contiene píxeles visibles".into());
        }
        let block_menu_size = ((max_x - min_x) as f32, (max_y - min_y) as f32);
        let menu_json = std::fs::read_to_string(crate::paths::asset("block_menu.json"))
        .map_err(|error| format!("No se pudo leer block_menu.json: {error}"))?;
        let menu_data: Value = serde_json::from_str(&menu_json)
            .map_err(|error| format!("block_menu.json no es válido: {error}"))?;
        let parse_slots = |key: &str| -> Vec<[f32; 4]> {
            menu_data
                .get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|entry| {
                    let values = ["x", "y", "w", "h"]
                        .map(|key| entry.get(key).and_then(Value::as_f64).unwrap_or(0.0) as f32);
                    (values[2] > 0.0 && values[3] > 0.0).then_some(values)
                })
                .collect()
        };
        let block_menu_items = parse_slots("items");
        let logo = image::open(crate::paths::asset("odeug.png"))
            .map_err(|error| format!("No se pudo cargar el logo de Odeug: {error}"))?
            .to_rgba8();
        let logo_aspect = logo.height() as f32 / logo.width().max(1) as f32;
        let dashboard_button_image = image::open(crate::paths::asset("dashboard_b1.png"))
                .map_err(|error| {
                    format!("No se pudo cargar la textura de botones de pausa: {error}")
                })?
                .to_rgba8();
        let mut glyphs = HashMap::new();
        for entry in entries {
            let Some(character) = entry
                .get("char")
                .and_then(Value::as_str)
                .and_then(|text| text.chars().next())
            else {
                continue;
            };
            let read = |key| entry.get(key).and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let (x, y, w, h) = (
                read("x") as u32,
                read("y") as u32,
                read("w") as u32,
                read("h") as u32,
            );
            let mut first = w;
            let mut last = 0;
            for column in 0..w {
                let visible = (0..h).any(|row| {
                    let pixel = image.get_pixel(x + column, y + row).0;
                    pixel[3] > 0
                        && u16::from(pixel[0]) + u16::from(pixel[1]) + u16::from(pixel[2]) > 24
                });
                if visible {
                    first = first.min(column);
                    last = column;
                }
            }
            let has_pixels = first < w;
            let draw_w = if has_pixels { last - first + 1 } else { 0 };
            let logical_width = if has_pixels {
                ((draw_w + 5) / 6).max(1)
            } else {
                0
            };
            let advance = if has_pixels {
                logical_width
            } else if character == ' ' {
                3
            } else {
                4
            };
            glyphs.insert(
                character,
                Glyph {
                    y: y as f32,
                    h: h as f32,
                    draw_x: (x + first.min(w)) as f32,
                    draw_w: draw_w as f32,
                    logical_width: logical_width as f32,
                    advance: advance as f32,
                },
            );
        }

        let program = link_ui_program()?;
        let name = CString::new("uViewport").expect("uniform estático");
        let viewport_uniform = unsafe { gl::GetUniformLocation(program, name.as_ptr()) };
        let font_sampler =
            unsafe { gl::GetUniformLocation(program, CString::new("uFont").unwrap().as_ptr()) };
        let atlas_sampler =
            unsafe { gl::GetUniformLocation(program, CString::new("uAtlas").unwrap().as_ptr()) };
        let logo_sampler =
            unsafe { gl::GetUniformLocation(program, CString::new("uLogo").unwrap().as_ptr()) };
        let block_menu_sampler = unsafe {
            gl::GetUniformLocation(program, CString::new("uBlockMenu").unwrap().as_ptr())
        };
        let dashboard_button_sampler = unsafe {
            gl::GetUniformLocation(program, CString::new("uDashboardButton").unwrap().as_ptr())
        };
        let (
            mut vao,
            mut vbo,
            mut font_texture,
            mut logo_texture,
            mut block_menu_texture,
            mut dashboard_button_texture,
        ) = (0, 0, 0, 0, 0, 0);
        unsafe {
            gl::GenVertexArrays(1, &mut vao);
            gl::GenBuffers(1, &mut vbo);
            gl::BindVertexArray(vao);
            gl::BindBuffer(gl::ARRAY_BUFFER, vbo);
            let stride = (10 * std::mem::size_of::<f32>()) as i32;
            for (location, size, offset) in [(0, 2, 0), (1, 4, 2), (2, 2, 6), (3, 1, 8), (4, 1, 9)]
            {
                gl::VertexAttribPointer(
                    location,
                    size,
                    gl::FLOAT,
                    gl::FALSE,
                    stride,
                    (offset * 4) as *const _,
                );
                gl::EnableVertexAttribArray(location);
            }
            gl::BindVertexArray(0);
            gl::GenTextures(1, &mut font_texture);
            gl::BindTexture(gl::TEXTURE_2D, font_texture);
            gl::PixelStorei(gl::UNPACK_ALIGNMENT, 1);
            gl::TexImage2D(
                gl::TEXTURE_2D,
                0,
                gl::RGBA8 as i32,
                atlas_width as i32,
                atlas_height as i32,
                0,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                image.as_raw().as_ptr().cast(),
            );
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as i32);
            gl::BindTexture(gl::TEXTURE_2D, 0);
            gl::GenTextures(1, &mut dashboard_button_texture);
            gl::BindTexture(gl::TEXTURE_2D, dashboard_button_texture);
            gl::TexImage2D(
                gl::TEXTURE_2D,
                0,
                gl::RGBA8 as i32,
                dashboard_button_image.width() as i32,
                dashboard_button_image.height() as i32,
                0,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                dashboard_button_image.as_raw().as_ptr().cast(),
            );
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::REPEAT as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::REPEAT as i32);
            gl::BindTexture(gl::TEXTURE_2D, 0);
            gl::GenTextures(1, &mut block_menu_texture);
            gl::BindTexture(gl::TEXTURE_2D, block_menu_texture);
            gl::TexImage2D(
                gl::TEXTURE_2D,
                0,
                gl::RGBA8 as i32,
                menu_w as i32,
                menu_h as i32,
                0,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                block_menu_image.as_raw().as_ptr().cast(),
            );
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::NEAREST as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::NEAREST as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as i32);
            gl::BindTexture(gl::TEXTURE_2D, 0);
            gl::GenTextures(1, &mut logo_texture);
            gl::BindTexture(gl::TEXTURE_2D, logo_texture);
            gl::TexImage2D(
                gl::TEXTURE_2D,
                0,
                gl::RGBA8 as i32,
                logo.width() as i32,
                logo.height() as i32,
                0,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                logo.as_raw().as_ptr().cast(),
            );
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::NEAREST as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::NEAREST as i32);
            gl::BindTexture(gl::TEXTURE_2D, 0);
        }
        Ok(Self {
            program,
            vao,
            vbo,
            font_texture,
            atlas_texture: atlas.texture_id(),
            logo_texture,
            logo_aspect,
            block_menu_texture,
            dashboard_button_texture,
            button_region,
            dirt_region,
            splash_region,
            block_menu_size,
            block_menu_origin: (min_x as f32, min_y as f32),
            block_menu_items,
            viewport_uniform,
            font_sampler,
            atlas_sampler,
            logo_sampler,
            block_menu_sampler,
            dashboard_button_sampler,
            glyphs,
            atlas_width,
            atlas_height,
            pause_tabs_x: [0.0; PAUSE_TAB_COUNT],
            pause_tabs_initialized: false,
            pause_tabs_active: 0,
            pause_tabs_time: 0.0,
        })
    }

    /// Reinicia la posición animada de las pestañas al abrir el dashboard desde el juego.
    pub fn reset_pause_tabs(&mut self, time_seconds: f64) {
        self.pause_tabs_initialized = false;
        self.pause_tabs_active = 0;
        self.pause_tabs_time = time_seconds;
    }

    /// Dibuja la pantalla actual encima de la escena 3D.
    pub fn render(
        &mut self,
        screen: UiScreen,
        width: i32,
        height: i32,
        cursor: (f64, f64),
        selected_slot: usize,
        inventory: &[BlockId; 9],
        settings: UiSettings,
        focused_button: Option<usize>,
        pause_settings: bool,
        world_name: &str,
        world_seed: &str,
        world_type: WorldType,
        world_field: Option<usize>,
        world_rows: &[(String, String)],
        selected_world: Option<usize>,
        time_seconds: f64,
        pause_elapsed: f32,
        pause_overlay_alpha: f32,
    ) {
        if width <= 0 || height <= 0 {
            return;
        }
        let mut vertices = Vec::new();
        match screen {
            UiScreen::Splash => {
                rect(
                    &mut vertices,
                    0.0,
                    0.0,
                    width as f32,
                    height as f32,
                    [0.0, 0.0, 0.0, 1.0],
                );
                let scale = gui_scale(width, height) as f32;
                let gw = width as f32 / scale;
                let gh = height as f32 / scale;
                let size = 112.0;
                let x = (gw - size) * 0.5;
                let y = (gh - size) * 0.5;
                textured_rect(
                    &mut vertices,
                    x * scale,
                    y * scale,
                    size * scale,
                    size * scale,
                    self.splash_region,
                    [1.0; 4],
                    2.0,
                );
                let label = "Green Blue Studios";
                bitmap_text(
                    &mut vertices,
                    &self.glyphs,
                    self.atlas_width,
                    self.atlas_height,
                    label,
                    (gw - bitmap_width(&self.glyphs, label, 2.0)) * 0.5,
                    y + size + 12.0,
                    2.0,
                    scale,
                    [1.0; 4],
                    false,
                );
            }
            UiScreen::Playing => {
                let scale = gui_scale(width, height) as f32;
                let radius = 1.5 * scale;
                circle(
                    &mut vertices,
                    width as f32 * 0.5,
                    height as f32 * 0.5,
                    radius,
                    [1.0, 1.0, 1.0, 0.85],
                );
                if !settings.top_down_mode {
                    self.render_hotbar(&mut vertices, width, height, selected_slot, inventory);
                }
                // Durante los últimos 150 ms del cierre, Java mantiene el mundo
                // visible y desvanece el dashboard sobre el HUD.
                if pause_overlay_alpha < 0.999 && pause_elapsed < 0.18 {
                    self.render_pause_menu(
                        &mut vertices,
                        width,
                        height,
                        cursor,
                        None,
                        0,
                        time_seconds,
                        pause_elapsed,
                        pause_overlay_alpha,
                        true,
                    );
                }
            }
            UiScreen::MainMenu => {
                self.render_main_menu(&mut vertices, width, height, cursor, focused_button);
            }
            UiScreen::Loading => {
                self.render_loading(&mut vertices, width, height, world_name, time_seconds);
            }
            UiScreen::PauseMenu => self.render_pause_menu(
                &mut vertices,
                width,
                height,
                cursor,
                focused_button,
                0,
                time_seconds,
                pause_elapsed,
                pause_overlay_alpha,
                true,
            ),
            UiScreen::WorldSelect => {
                self.render_world_select(
                    &mut vertices,
                    width,
                    height,
                    cursor,
                    focused_button,
                    "Select World",
                    world_rows,
                    selected_world,
                );
            }
            UiScreen::Multiplayer => {
                self.render_world_select(
                    &mut vertices,
                    width,
                    height,
                    cursor,
                    focused_button,
                    "Multiplayer",
                    world_rows,
                    selected_world,
                );
            }
            UiScreen::CreateWorld => {
                self.render_create_world(
                    &mut vertices,
                    width,
                    height,
                    cursor,
                    focused_button,
                    world_name,
                    world_seed,
                    world_type,
                    world_field,
                );
            }
            UiScreen::Options => {
                if !pause_settings {
                    self.render_menu_backdrop(&mut vertices, width, height, true);
                }
                self.render_pause_menu(
                    &mut vertices,
                    width,
                    height,
                    cursor,
                    focused_button,
                    1,
                    time_seconds,
                    pause_elapsed,
                    pause_overlay_alpha,
                    pause_settings,
                );
                self.render_option_controls(
                    &mut vertices,
                    width,
                    height,
                    cursor,
                    focused_button,
                    settings,
                    ((pause_overlay_alpha - 0.5) * 2.0).clamp(0.0, 1.0),
                    1.0 - (1.0 - (pause_elapsed / 0.18).clamp(0.0, 1.0)).powi(3),
                );
            }
            UiScreen::VideoOptions => {
                if !pause_settings {
                    self.render_menu_backdrop(&mut vertices, width, height, true);
                }
                self.render_pause_menu(
                    &mut vertices,
                    width,
                    height,
                    cursor,
                    focused_button,
                    2,
                    time_seconds,
                    pause_elapsed,
                    pause_overlay_alpha,
                    pause_settings,
                );
                self.render_video_controls(
                    &mut vertices,
                    width,
                    height,
                    cursor,
                    focused_button,
                    settings,
                    ((pause_overlay_alpha - 0.5) * 2.0).clamp(0.0, 1.0),
                    1.0 - (1.0 - (pause_elapsed / 0.18).clamp(0.0, 1.0)).powi(3),
                );
            }
            UiScreen::InputOptions => {
                if !pause_settings {
                    self.render_menu_backdrop(&mut vertices, width, height, true);
                }
                self.render_pause_menu(
                    &mut vertices,
                    width,
                    height,
                    cursor,
                    focused_button,
                    3,
                    time_seconds,
                    pause_elapsed,
                    pause_overlay_alpha,
                    pause_settings,
                );
                self.render_input_controls(
                    &mut vertices,
                    width,
                    height,
                    cursor,
                    focused_button,
                    settings,
                    ((pause_overlay_alpha - 0.5) * 2.0).clamp(0.0, 1.0),
                    1.0 - (1.0 - (pause_elapsed / 0.18).clamp(0.0, 1.0)).powi(3),
                );
            }
            UiScreen::BlockMenu => {}
        }
        unsafe {
            gl::Disable(gl::DEPTH_TEST);
            gl::Disable(gl::CULL_FACE);
            gl::Enable(gl::BLEND);
            gl::BlendFunc(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
            gl::UseProgram(self.program);
            gl::Uniform2f(self.viewport_uniform, width as f32, height as f32);
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, self.font_texture);
            gl::Uniform1i(self.font_sampler, 0);
            gl::ActiveTexture(gl::TEXTURE1);
            gl::BindTexture(gl::TEXTURE_2D, self.atlas_texture);
            gl::Uniform1i(self.atlas_sampler, 1);
            gl::ActiveTexture(gl::TEXTURE2);
            gl::BindTexture(gl::TEXTURE_2D, self.logo_texture);
            gl::Uniform1i(self.logo_sampler, 2);
            gl::ActiveTexture(gl::TEXTURE3);
            gl::BindTexture(gl::TEXTURE_2D, self.block_menu_texture);
            gl::Uniform1i(self.block_menu_sampler, 3);
            gl::ActiveTexture(gl::TEXTURE4);
            gl::BindTexture(gl::TEXTURE_2D, self.dashboard_button_texture);
            gl::Uniform1i(self.dashboard_button_sampler, 4);
            gl::ActiveTexture(gl::TEXTURE5);
            gl::BindVertexArray(self.vao);
            gl::BindBuffer(gl::ARRAY_BUFFER, self.vbo);
            gl::BufferData(
                gl::ARRAY_BUFFER,
                (vertices.len() * 4) as isize,
                vertices.as_ptr().cast(),
                gl::DYNAMIC_DRAW,
            );
            gl::DrawArrays(gl::TRIANGLES, 0, (vertices.len() / 10) as i32);
            gl::BindVertexArray(0);
            gl::BindTexture(gl::TEXTURE_2D, 0);
            gl::ActiveTexture(gl::TEXTURE0);
            gl::UseProgram(0);
            gl::Disable(gl::BLEND);
            gl::Enable(gl::DEPTH_TEST);
            gl::Enable(gl::CULL_FACE);
        }
    }

    fn render_main_menu(
        &self,
        out: &mut Vec<f32>,
        width: i32,
        height: i32,
        cursor: (f64, f64),
        focus: Option<usize>,
    ) {
        let scale = gui_scale(width, height) as f32;
        let gui_width = width as f32 / scale;
        let gui_height = height as f32 / scale;
        self.render_menu_backdrop(out, width, height, true);
        let center = gui_width * 0.5;
        let btn_w = 200.0;
        let btn_h = 20.0;
        let gap = 6.0;
        let start_x = center - btn_w * 0.5;
        let start_y = gui_height * 0.5 - 15.0;
        let labels = ["Singleplayer", "Multiplayer", "Website"];
        for (index, label) in labels.iter().enumerate() {
            self.main_button(
                out,
                label,
                start_x,
                start_y + index as f32 * (btn_h + gap),
                btn_w,
                btn_h,
                scale,
                cursor,
                focus == Some(index),
                true,
            );
        }
        let small_w = (btn_w - gap) * 0.5;
        let row_y = start_y + (btn_h + gap) * 3.0 + 6.0;
        self.main_button(
            out,
            "Options...",
            start_x,
            row_y,
            small_w,
            btn_h,
            scale,
            cursor,
            focus == Some(3),
            true,
        );
        self.main_button(
            out,
            "Quit Game",
            start_x + small_w + gap,
            row_y,
            small_w,
            btn_h,
            scale,
            cursor,
            focus == Some(4),
            true,
        );

        let copyright = "Copyright Green Blue Studios.";
        bitmap_text(
            out,
            &self.glyphs,
            self.atlas_width,
            self.atlas_height,
            copyright,
            gui_width - bitmap_width(&self.glyphs, copyright, 2.0) - 8.0,
            gui_height - 18.0,
            2.0,
            scale,
            [1.0, 1.0, 1.0, 0.8],
            false,
        );
    }

    /// Pantalla de carga sobre el mismo fondo de tierra del menú principal.
    ///
    /// El texto anima puntos suspensivos con el reloj del motor; el mundo aún
    /// no se dibuja para que la generación y el remallado no produzcan tirones
    /// visibles. El nombre visible es el del guardado que se está abriendo o el
    /// que se acaba de crear.
    fn render_loading(
        &self,
        out: &mut Vec<f32>,
        width: i32,
        height: i32,
        world_name: &str,
        time_seconds: f64,
    ) {
        self.render_menu_backdrop(out, width, height, false);
        let scale = gui_scale(width, height) as f32;
        let gui_width = width as f32 / scale;
        let gui_height = height as f32 / scale;
        let dots = ".".repeat((time_seconds * 2.0) as usize % 4);
        let label = format!("Loading world{dots}");
        let panel_width = (bitmap_width(&self.glyphs, &label, 2.0) + 48.0).max(240.0);
        let panel_height = if world_name.is_empty() { 44.0 } else { 58.0 };
        let panel_x = (gui_width - panel_width) * 0.5;
        let panel_y = gui_height * 0.5 - panel_height * 0.5;
        rect(
            out,
            panel_x * scale,
            panel_y * scale,
            panel_width * scale,
            panel_height * scale,
            [0.0, 0.0, 0.0, 0.45],
        );
        bitmap_text(
            out,
            &self.glyphs,
            self.atlas_width,
            self.atlas_height,
            &label,
            (gui_width - bitmap_width(&self.glyphs, &label, 2.0)) * 0.5,
            panel_y + 10.0,
            2.0,
            scale,
            [1.0; 4],
            true,
        );
        if !world_name.is_empty() {
            bitmap_text(
                out,
                &self.glyphs,
                self.atlas_width,
                self.atlas_height,
                world_name,
                (gui_width - bitmap_width(&self.glyphs, world_name, 1.5)) * 0.5,
                panel_y + 32.0,
                1.5,
                scale,
                [1.0, 1.0, 1.0, 0.82],
                true,
            );
        }
    }

    fn render_menu_backdrop(&self, out: &mut Vec<f32>, width: i32, height: i32, logo: bool) {
        let scale = gui_scale(width, height) as f32;
        let gui_width = width as f32 / scale;
        let gui_height = height as f32 / scale;
        let tile = 32.0;
        let mut y = 0.0;
        while y < gui_height {
            let mut x = 0.0;
            while x < gui_width {
                textured_rect(
                    out,
                    x * scale,
                    y * scale,
                    tile * scale,
                    tile * scale,
                    self.dirt_region,
                    [1.0; 4],
                    2.0,
                );
                x += tile;
            }
            y += tile;
        }
        rect(
            out,
            0.0,
            0.0,
            width as f32,
            height as f32,
            [0.0, 0.0, 0.0, 0.5],
        );

        if !logo {
            return;
        }

        let logo_w = 510.0;
        let width_ratio = (gui_width / 800.0).clamp(0.60, 1.0);
        let display_w = (gui_width * (0.62 + 0.18 * width_ratio)).min(logo_w);
        // Se usa la proporción real del archivo para que un logo más ancho o más
        // alto no salga aplastado ni estirado.
        let display_h = display_w * self.logo_aspect;
        let logo_x = (gui_width - display_w) * 0.5;
        let logo_y = gui_height * 0.15;
        textured_rect(
            out,
            logo_x * scale,
            logo_y * scale,
            display_w * scale,
            display_h * scale,
            TextureRegion {
                u0: 0.0,
                v0: 0.0,
                u1: 1.0,
                v1: 1.0,
            },
            [1.0; 4],
            3.0,
        );
    }

    fn render_world_select(
        &self,
        out: &mut Vec<f32>,
        width: i32,
        height: i32,
        cursor: (f64, f64),
        focus: Option<usize>,
        title: &str,
        world_rows: &[(String, String)],
        selected_world: Option<usize>,
    ) {
        let scale = gui_scale(width, height) as f32;
        let gw = width as f32 / scale;
        let gh = height as f32 / scale;
        let layout = world_select_layout(gw, gh);
        self.render_menu_backdrop(out, width, height, false);
        rect(
            out,
            0.0,
            0.0,
            width as f32,
            height as f32,
            [0.05, 0.08, 0.12, 0.20],
        );
        rect(
            out,
            0.0,
            0.0,
            width as f32,
            layout.header_h * scale,
            [0.0, 0.0, 0.0, 0.42],
        );
        rect(
            out,
            0.0,
            layout.middle_y * scale,
            width as f32,
            layout.middle_h * scale,
            [0.0, 0.0, 0.0, 0.58],
        );
        rect(
            out,
            0.0,
            (gh - layout.footer_h) * scale,
            width as f32,
            layout.footer_h * scale,
            [0.0, 0.0, 0.0, 0.28],
        );
        bitmap_text(
            out,
            &self.glyphs,
            self.atlas_width,
            self.atlas_height,
            title,
            (gw - bitmap_width(&self.glyphs, title, 2.0)) * 0.5,
            (layout.header_h - 8.0) * 0.5,
            2.0,
            scale,
            [1.0; 4],
            true,
        );

        for (index, (display_name, details)) in world_rows.iter().take(5).enumerate() {
            let row = world_select_row_bounds(&layout, index);
            if selected_world == Some(index) {
                // Resaltado de la fila seleccionada, equivalente al fondo negro
                // y contorno blanco de `renderSelectWorldMenu`: el marco se
                // dibuja alrededor de la fila con 6 px de aire horizontal y 2
                // verticales.
                let pad_x = 6.0;
                let pad_y = 2.0;
                let border = 1.0;
                rect(
                    out,
                    (row.x - pad_x) * scale,
                    (row.y - pad_y) * scale,
                    (row.w + pad_x * 2.0) * scale,
                    (row.h + pad_y * 2.0) * scale,
                    [0.0, 0.0, 0.0, 0.45],
                );
                let frame_x = (row.x - pad_x) * scale;
                let frame_y = (row.y - pad_y) * scale;
                let frame_w = (row.w + pad_x * 2.0) * scale;
                let frame_h = (row.h + pad_y * 2.0) * scale;
                let thickness = border * scale;
                rect(out, frame_x, frame_y, frame_w, thickness, [1.0; 4]);
                rect(
                    out,
                    frame_x,
                    frame_y + frame_h - thickness,
                    frame_w,
                    thickness,
                    [1.0; 4],
                );
                rect(out, frame_x, frame_y, thickness, frame_h, [1.0; 4]);
                rect(
                    out,
                    frame_x + frame_w - thickness,
                    frame_y,
                    thickness,
                    frame_h,
                    [1.0; 4],
                );
            }
            let icon = (row.h - 2.0).max(1.0);
            textured_rect(
                out,
                (row.x + 1.0) * scale,
                (row.y + 1.0) * scale,
                icon * scale,
                icon * scale,
                self.dirt_region,
                [1.0; 4],
                2.0,
            );
            // Velo del 15 % sobre el icono de respaldo, igual que Java.
            rect(
                out,
                (row.x + 1.0) * scale,
                (row.y + 1.0) * scale,
                icon * scale,
                icon * scale,
                [0.0, 0.0, 0.0, 0.15],
            );
            let name_scale = if row.h >= 38.0 { 2.0 } else { 1.5 };
            let detail_scale = if row.h >= 38.0 { 1.5 } else { 1.0 };
            let text_x = row.x + row.h + 5.0;
            bitmap_text(
                out,
                &self.glyphs,
                self.atlas_width,
                self.atlas_height,
                display_name,
                text_x,
                row.y + row.h * 0.16,
                name_scale,
                scale,
                [1.0; 4],
                true,
            );
            bitmap_text(
                out,
                &self.glyphs,
                self.atlas_width,
                self.atlas_height,
                details,
                text_x,
                row.y + row.h * 0.56,
                detail_scale,
                scale,
                [0.62, 0.62, 0.62, 1.0],
                true,
            );
        }

        if world_rows.is_empty() {
            let label = "No worlds found";
            bitmap_text(
                out,
                &self.glyphs,
                self.atlas_width,
                self.atlas_height,
                label,
                layout.panel_x + (layout.panel_w - bitmap_width(&self.glyphs, label, 1.5)) * 0.5,
                layout.panel_y + layout.panel_h * 0.5 - 4.0,
                1.5,
                scale,
                [0.9, 0.9, 0.9, 1.0],
                true,
            );
        }

        let btn_h = 20.0;
        let btn_gap = 4.0;
        let panel_x = layout.panel_x;
        let panel_w = layout.panel_w;
        let half_w = (panel_w - btn_gap) * 0.5;
        let footer_y = gh - layout.footer_h;
        let row2_y = footer_y + layout.footer_h - btn_h - 5.0;
        let row1_y = row2_y - 3.0 - btn_h;
        let buttons = [
            ("Play Selected World", panel_x, row1_y, half_w),
            (
                "Create New World",
                panel_x + half_w + btn_gap,
                row1_y,
                half_w,
            ),
            ("Rename", panel_x, row2_y, (half_w - btn_gap) * 0.5),
            (
                "Delete",
                panel_x + (half_w - btn_gap) * 0.5 + btn_gap,
                row2_y,
                (half_w - btn_gap) * 0.5,
            ),
            ("Cancel", panel_x + panel_w - half_w, row2_y, half_w),
        ];
        let has_selection = selected_world.is_some_and(|index| index < world_rows.len());
        for (i, (label, x, y, w)) in buttons.iter().enumerate() {
            self.main_button(
                out,
                label,
                *x,
                *y,
                *w,
                btn_h,
                scale,
                cursor,
                focus == Some(i),
                // Java desactiva Play, Rename y Delete sin selección.
                has_selection || matches!(i, 1 | 4),
            );
        }
    }

    fn render_create_world(
        &self,
        out: &mut Vec<f32>,
        width: i32,
        height: i32,
        cursor: (f64, f64),
        focus: Option<usize>,
        world_name: &str,
        world_seed: &str,
        world_type: WorldType,
        world_field: Option<usize>,
    ) {
        let scale = gui_scale(width, height) as f32;
        let gw = width as f32 / scale;
        let gh = height as f32 / scale;
        self.render_menu_backdrop(out, width, height, false);
        bitmap_text(
            out,
            &self.glyphs,
            self.atlas_width,
            self.atlas_height,
            "Create New World",
            (gw - bitmap_width(&self.glyphs, "Create New World", 2.0)) * 0.5,
            24.0,
            2.0,
            scale,
            [1.0; 4],
            true,
        );
        let x = gw * 0.5 - 75.0;
        let field_w = 150.0;
        let field_h = 20.0;
        for (index, (label, y, value, hint)) in [
            ("World Name", gh * 0.25, world_name, "Will be saved in:"),
            (
                "Seed for the World Generator",
                gh * 0.46,
                world_seed,
                "Leave blank for a random seed",
            ),
        ]
        .iter()
        .enumerate()
        {
            let hint = if index == 0 {
                format!("Will be saved in: {world_name}")
            } else {
                (*hint).to_owned()
            };
            bitmap_text(
                out,
                &self.glyphs,
                self.atlas_width,
                self.atlas_height,
                label,
                x,
                y - 10.0,
                1.5,
                scale,
                [0.8, 0.8, 0.8, 1.0],
                false,
            );
            rect(
                out,
                (x - 1.0) * scale,
                (y - 1.0) * scale,
                (field_w + 2.0) * scale,
                (field_h + 2.0) * scale,
                if world_field == Some(index) {
                    [1.0, 1.0, 1.0, 1.0]
                } else {
                    [0.6, 0.6, 0.6, 1.0]
                },
            );
            rect(
                out,
                x * scale,
                y * scale,
                field_w * scale,
                field_h * scale,
                [0.0, 0.0, 0.0, 1.0],
            );
            let display_value = if world_field == Some(index)
                && (std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis()
                    / 500)
                    .is_multiple_of(2)
            {
                format!("{value}_")
            } else {
                value.to_string()
            };
            bitmap_text(
                out,
                &self.glyphs,
                self.atlas_width,
                self.atlas_height,
                &display_value,
                x + 3.0,
                y + 6.0,
                1.5,
                scale,
                [1.0; 4],
                false,
            );
            bitmap_text(
                out,
                &self.glyphs,
                self.atlas_width,
                self.atlas_height,
                &hint,
                x,
                y + field_h + 7.0,
                1.2,
                scale,
                [0.6, 0.6, 0.6, 1.0],
                false,
            );
        }
        let type_y = gh * 0.64;
        let type_label = format!("World Type: {}", world_type.display_name());
        self.main_button(
            out,
            &type_label,
            x,
            type_y,
            field_w,
            field_h,
            scale,
            cursor,
            focus == Some(4),
            true,
        );
        bitmap_text(
            out,
            &self.glyphs,
            self.atlas_width,
            self.atlas_height,
            world_type_description(world_type),
            x,
            type_y + field_h + 7.0,
            1.2,
            scale,
            [0.6, 0.6, 0.6, 1.0],
            false,
        );
        let btn_w = 100.0;
        let btn_h = 20.0;
        self.main_button(
            out,
            "Create New World",
            gw * 0.5 - btn_w * 0.5,
            gh * 0.82,
            btn_w,
            btn_h,
            scale,
            cursor,
            focus == Some(0),
            true,
        );
        self.main_button(
            out,
            "Cancel",
            gw * 0.5 - btn_w * 0.5,
            gh * 0.82 + btn_h + 7.5,
            btn_w,
            btn_h,
            scale,
            cursor,
            focus == Some(1),
            true,
        );
    }

    fn main_button(
        &self,
        out: &mut Vec<f32>,
        label: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        scale: f32,
        cursor: (f64, f64),
        focused: bool,
        enabled: bool,
    ) {
        let px = x * scale;
        let py = y * scale;
        let pw = w * scale;
        let ph = h * scale;
        let hovered = enabled
            && (focused
                || (cursor.0 as f32 >= px
                    && cursor.0 as f32 <= px + pw
                    && cursor.1 as f32 >= py
                    && cursor.1 as f32 <= py + ph));

        let uv = self.button_region;
        let du = (uv.u1 - uv.u0) / 16.0;
        let cap = 2.0 * scale;
        let source_cap = 2.0 * du;
        textured_rect(
            out,
            px,
            py,
            cap,
            ph,
            TextureRegion {
                u0: uv.u0,
                v0: uv.v0,
                u1: uv.u0 + source_cap,
                v1: uv.v1,
            },
            [1.0; 4],
            2.0,
        );
        textured_rect(
            out,
            px + cap,
            py,
            pw - cap * 2.0,
            ph,
            TextureRegion {
                u0: uv.u0 + source_cap,
                v0: uv.v0,
                u1: uv.u1 - source_cap,
                v1: uv.v1,
            },
            [1.0; 4],
            2.0,
        );
        textured_rect(
            out,
            px + pw - cap,
            py,
            cap,
            ph,
            TextureRegion {
                u0: uv.u1 - source_cap,
                v0: uv.v0,
                u1: uv.u1,
                v1: uv.v1,
            },
            [1.0; 4],
            2.0,
        );
        if !enabled {
            // Java oscurece el nine-patch y usa texto al 78 % cuando el botón
            // está desactivado.
            rect(out, px, py, pw, ph, [0.0, 0.0, 0.0, 0.42]);
        }
        if hovered {
            let pad = 2.0 * scale;
            let thickness = scale.max(1.0);
            rect(out, px - pad, py - pad, pw + pad * 2.0, thickness, [1.0; 4]);
            rect(
                out,
                px - pad,
                py + ph + pad - thickness,
                pw + pad * 2.0,
                thickness,
                [1.0; 4],
            );
            rect(out, px - pad, py - pad, thickness, ph + pad * 2.0, [1.0; 4]);
            rect(
                out,
                px + pw + pad - thickness,
                py - pad,
                thickness,
                ph + pad * 2.0,
                [1.0; 4],
            );
        }
        let font_scale = 2.0;
        let text_width = bitmap_width(&self.glyphs, label, font_scale);
        let text_height = 8.0;
        let tx = x + (w - text_width) * 0.5;
        let ty = y + (h - text_height) * 0.5;
        bitmap_text(
            out,
            &self.glyphs,
            self.atlas_width,
            self.atlas_height,
            label,
            tx,
            ty,
            font_scale,
            scale,
            if enabled {
                [1.0; 4]
            } else {
                [0.78, 0.78, 0.78, 1.0]
            },
            true,
        );
    }

    /// Dibuja la hotbar de 9 ranuras en la parte inferior de la pantalla.
    /// La ranura seleccionada se resalta con un borde blanco.
    fn render_hotbar(
        &self,
        out: &mut Vec<f32>,
        width: i32,
        height: i32,
        selected_slot: usize,
        _inventory: &[BlockId; 9],
    ) {
        let scale = gui_scale(width, height) as f32;
        let slot_size = 30.0 * scale;
        let gap = 6.0 * scale;
        let total_w = slot_size * 9.0 + gap * 8.0;
        let x = (width as f32 - total_w) * 0.5;
        let y = height as f32 - slot_size - 20.0 * scale;

        // Fondo de la hotbar.
        rect(
            out,
            x - 4.0 * scale,
            y - 4.0 * scale,
            total_w + 8.0 * scale,
            slot_size + 8.0 * scale,
            [0.15, 0.15, 0.15, 0.85],
        );

        for i in 0..9 {
            let sx = x + (i as f32) * (slot_size + gap);
            let is_selected = i == selected_slot;

            // Borde de la ranura.
            rect(
                out,
                sx,
                y,
                slot_size,
                slot_size,
                if is_selected {
                    [1.0, 1.0, 1.0, 0.9]
                } else {
                    [0.5, 0.5, 0.5, 0.6]
                },
            );

            // Interior de la ranura.
            rect(
                out,
                sx + 2.0 * scale,
                y + 2.0 * scale,
                slot_size - 4.0 * scale,
                slot_size - 4.0 * scale,
                [0.05, 0.05, 0.05, 0.9],
            );

            // Número de la ranura.
            let label = (i + 1).to_string();
            bitmap_text(
                out,
                &self.glyphs,
                self.atlas_width,
                self.atlas_height,
                &label,
                sx + 4.0 * scale,
                y + slot_size - 14.0 * scale,
                1.4,
                scale,
                [0.9, 0.9, 0.9, 0.9],
                false,
            );
        }
    }

    fn render_pause_menu(
        &mut self,
        out: &mut Vec<f32>,
        width: i32,
        height: i32,
        cursor: (f64, f64),
        focus: Option<usize>,
        active_tab: usize,
        time_seconds: f64,
        elapsed: f32,
        overlay_alpha: f32,
        show_game_tab: bool,
    ) {
        let scale = gui_scale(width, height) as f32;
        let gui_width = width as f32 / scale;
        let gui_height = height as f32 / scale;
        // Java: animación de entrada/cierre en 0,18 s, tabs con 0,12 s de retraso.
        // Java anima el panel en 0,18 s; el oscurecimiento global de apertura
        // tarda 0,25 s y se calcula aparte en Odeug.java.
        let progress = (elapsed / 0.18).clamp(0.0, 1.0);
        let panel_scale = 1.0 - (1.0 - progress).powi(3);
        let panel_alpha = (progress * 2.0).clamp(0.0, 1.0);
        let tabs_alpha = ((elapsed - 0.12) / 0.12).clamp(0.0, 1.0);
        rect(
            out,
            0.0,
            0.0,
            width as f32,
            height as f32,
            [0.0, 0.0, 0.0, 0.60 * overlay_alpha.clamp(0.0, 1.0)],
        );

        // Tamaño, sección y márgenes de PAUSE_DASHBOARD_* en Odeug.java.
        let (base_x, base_y, panel_w, panel_h) = pause_panel_bounds(gui_width, gui_height);
        let animated_w = panel_w * panel_scale;
        let animated_h = panel_h * panel_scale;
        let panel_x = base_x + (panel_w - animated_w) * 0.5;
        let panel_y = base_y + (panel_h - animated_h) * 0.5;
        let px = panel_x * scale;
        let py = panel_y * scale;
        let pw = animated_w * scale;
        let ph = animated_h * scale;
        // Las tarjetas van primero: Java las dibuja detrás del panel central.
        let order: Vec<usize> = (0..active_tab)
            .chain(((active_tab + 1)..PAUSE_TAB_COUNT).rev())
            .chain(std::iter::once(active_tab))
            .collect();
        let target_x: Vec<f32> = (0..PAUSE_TAB_COUNT)
            .map(|tab| dashboard_tab_x(base_x, panel_w, active_tab, tab))
            .collect();
        if !self.pause_tabs_initialized {
            self.pause_tabs_x.copy_from_slice(&target_x);
            self.pause_tabs_initialized = true;
            self.pause_tabs_active = active_tab;
        } else {
            // Al cambiar de pestaña Java conserva las posiciones anteriores y
            // las persigue suavemente; copiar aquí el destino hacía que el
            // cambio fuera instantáneo y anulaba la animación.
            self.pause_tabs_active = active_tab;
            let dt = (time_seconds - self.pause_tabs_time).clamp(0.0, 0.1) as f32;
            let amount = (dt * 10.0).min(1.0);
            for (position, target) in self.pause_tabs_x.iter_mut().zip(target_x.iter()) {
                *position += (*target - *position) * amount;
            }
        }
        self.pause_tabs_time = time_seconds;
        for index in order {
            if !show_game_tab && index == 0 {
                continue;
            }
            if tabs_alpha <= 0.01 {
                continue;
            }
            let label = PAUSE_TAB_LABELS[index];
            let x_gui = self.pause_tabs_x[index];
            let depth = if index < active_tab {
                active_tab - 1 - index
            } else {
                index.saturating_sub(active_tab + 1)
            };
            let card_h_gui = (panel_h - 15.0 - depth as f32 * 12.5).max(15.0);
            let y_gui = base_y + (panel_h - card_h_gui) * 0.5;
            let x = x_gui * scale;
            let y = y_gui * scale;
            let w = 45.0 * scale;
            let h = card_h_gui * scale;
            let active = index == active_tab;
            let shade = (0.92 - depth as f32 * 0.06).clamp(0.0, 1.0);
            let alpha = if active {
                let center = base_x + panel_w * 0.5 - 32.5;
                ((x_gui - center).abs() / 40.0).clamp(0.0, 0.5) * tabs_alpha
            } else {
                tabs_alpha
            };
            let shadow_direction = if index < active_tab && index > 0 {
                -1.0
            } else if index > active_tab && index < PAUSE_TAB_COUNT - 1 {
                1.0
            } else {
                0.0
            };
            if shadow_direction != 0.0 {
                dashboard_tab_shadow(out, x, y, w, h, 2.5 * scale, shadow_direction, alpha, scale);
            }
            concave_rect(
                out,
                x,
                y,
                w,
                h,
                2.5 * scale,
                5.0 * scale,
                [shade, shade, shade, alpha],
            );
            let label_inset = 7.5 * scale;
            let (visible_left, visible_right) = if index < active_tab {
                (
                    x + label_inset,
                    if index + 1 < active_tab {
                        self.pause_tabs_x[index + 1] * scale - label_inset
                    } else {
                        base_x * scale - label_inset
                    },
                )
            } else if index > active_tab {
                (
                    if index - 1 > active_tab {
                        self.pause_tabs_x[index - 1] * scale + w + label_inset
                    } else {
                        (base_x + panel_w) * scale + label_inset
                    },
                    x + w - label_inset,
                )
            } else {
                (x + label_inset, x + w - label_inset)
            };
            vertical_text(
                out,
                &self.glyphs,
                self.atlas_width,
                self.atlas_height,
                label,
                visible_left,
                y,
                (visible_right - visible_left).max(0.0),
                h,
                scale,
                [0.08, 0.09, 0.09, alpha],
            );
        }
        dashboard_panel_shadow(out, px, py, pw, ph, 2.5 * scale, scale);
        concave_rect(
            out,
            px,
            py,
            pw,
            ph,
            2.5 * scale,
            5.0 * scale,
            [0.19, 0.28, 0.36, panel_alpha],
        );
        let section_w = (35.0_f32).min(animated_w * 0.28) * scale;
        concave_section(
            out,
            px,
            py,
            section_w,
            ph,
            2.5 * scale,
            5.0 * scale,
            [0.15, 0.21, 0.27, panel_alpha],
        );
        vertical_text(
            out,
            &self.glyphs,
            self.atlas_width,
            self.atlas_height,
            PAUSE_TAB_LABELS[active_tab],
            px,
            py,
            section_w,
            ph,
            scale,
            [0.84, 0.88, 0.92, panel_alpha],
        );

        let (content_x, content_y, content_w, _) =
            pause_content_bounds(panel_x, panel_y, animated_w, animated_h);
        let start_x = content_x * scale;
        let start_y = content_y * scale;
        let button_w = content_w * scale;
        let button_h = 21.0 * scale;
        let content_alpha = ((overlay_alpha - 0.5) * 2.0).clamp(0.0, 1.0);
        for (index, label) in ["Back to Game", "Options", "Quit to Title"]
            .iter()
            .enumerate()
        {
            if active_tab != 0 {
                break;
            }
            dashboard_button(
                out,
                &self.glyphs,
                self.atlas_width,
                self.atlas_height,
                label,
                start_x,
                start_y + index as f32 * 26.0 * scale,
                button_w,
                button_h,
                cursor,
                focus == Some(index),
                scale,
                content_alpha,
            );
        }
        let clock_label = local_clock_hhmm();
        let clock_x = base_x + panel_w - bitmap_width(&self.glyphs, &clock_label, 2.0) - 20.0;
        bitmap_text(
            out,
            &self.glyphs,
            self.atlas_width,
            self.atlas_height,
            &clock_label,
            clock_x * scale,
            base_y * scale - 17.0 * scale,
            2.0,
            scale,
            [1.0, 1.0, 1.0, panel_alpha],
            false,
        );
    }

    fn render_option_controls(
        &self,
        out: &mut Vec<f32>,
        width: i32,
        height: i32,
        cursor: (f64, f64),
        focus: Option<usize>,
        settings: UiSettings,
        alpha: f32,
        panel_scale: f32,
    ) {
        let scale = gui_scale(width, height) as f32;
        let gw = width as f32 / scale;
        let gh = height as f32 / scale;
        let (base_x, base_y, panel_w, panel_h) = pause_panel_bounds(gw, gh);
        let animated_w = panel_w * panel_scale;
        let animated_h = panel_h * panel_scale;
        let panel_x = base_x + (panel_w - animated_w) * 0.5;
        let panel_y = base_y + (panel_h - animated_h) * 0.5;
        let (content_x, content_y, content_w, content_h) =
            pause_content_bounds(panel_x, panel_y, animated_w, animated_h);
        // Options solo contiene ajustes generales de cámara; VSync, resolución
        // y nubes viven en Video, y la sensibilidad en Input.
        let gui_scale_label =
            crate::client_settings::GuiScaleMode::from_scale_value(settings.gui_scale).label();
        let labels = [
            format!("FOV: {:.0}", settings.fov_degrees),
            format!("Escala de interfaz: {}", gui_scale_label),
            "Done".to_owned(),
        ];
        for (index, label) in labels.iter().enumerate() {
            let (row_y, row_h) = pause_button_row(content_y, content_h, index, labels.len());
            dashboard_button(
                out,
                &self.glyphs,
                self.atlas_width,
                self.atlas_height,
                label,
                content_x * scale,
                row_y * scale,
                content_w * scale,
                row_h * scale,
                cursor,
                focus == Some(index),
                scale,
                alpha,
            );
        }
    }

    fn render_video_controls(
        &self,
        out: &mut Vec<f32>,
        width: i32,
        height: i32,
        cursor: (f64, f64),
        focus: Option<usize>,
        settings: UiSettings,
        alpha: f32,
        panel_scale: f32,
    ) {
        let scale = gui_scale(width, height) as f32;
        let gw = width as f32 / scale;
        let gh = height as f32 / scale;
        let panel_w = 330.0_f32.min((gw - 85.0).max(140.0));
        let panel_h = 186.0_f32.min((gh - 36.0).max(75.0));
        let base_x = (gw - panel_w) * 0.5;
        let base_y = (gh - panel_h) * 0.5;
        let panel_x = base_x + panel_w * (1.0 - panel_scale) * 0.5;
        let panel_y = base_y + panel_h * (1.0 - panel_scale) * 0.5;
        let x = (panel_x + 45.0 * panel_scale) * scale;
        let y = (panel_y + 36.0 * panel_scale) * scale;
        let w = (panel_w - 60.0) * panel_scale * scale;
        let h = 21.0 * panel_scale * scale;
        let labels = [
            format!("VSync: {}", if settings.vsync { "ON" } else { "OFF" }),
            format!("Resolution: {}", resolution_label(settings.resolution)),
            format!("Clouds: {}", settings.cloud_quality.label()),
            format!(
                "Render Distance: {}",
                crate::client_settings::render_distance_label(settings.render_distance)
            ),
            "Done".to_owned(),
        ];
        for (index, label) in labels.iter().enumerate() {
            let row_y = y + index as f32 * 34.0 * panel_scale * scale;
            if index == 3 {
                self.render_slider(
                    out,
                    "Render Distance",
                    settings.render_distance,
                    crate::client_settings::MIN_RENDER_DISTANCE,
                    crate::client_settings::MAX_RENDER_DISTANCE,
                    x,
                    row_y,
                    w,
                    h,
                    cursor,
                    focus == Some(index),
                    scale,
                    alpha,
                    &crate::client_settings::render_distance_label,
                );
            } else {
                dashboard_button(
                    out,
                    &self.glyphs,
                    self.atlas_width,
                    self.atlas_height,
                    label,
                    x,
                    row_y,
                    w,
                    h,
                    cursor,
                    focus == Some(index),
                    scale,
                    alpha,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_slider(
        &self,
        out: &mut Vec<f32>,
        label: &str,
        value: i32,
        min: i32,
        max: i32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        cursor: (f64, f64),
        focused: bool,
        scale: f32,
        alpha: f32,
        format_value: &dyn Fn(i32) -> String,
    ) {
        let hovered = focused
            || (cursor.0 as f32 >= x
                && cursor.0 as f32 <= x + w
                && cursor.1 as f32 >= y
                && cursor.1 as f32 <= y + h);
        if hovered {
            tiled_rounded_button(out, x, y, w, h, 2.5 * scale, 12.0, 0.95 * alpha);
        } else {
            rounded_rect(
                out,
                x,
                y,
                w,
                h,
                2.5 * scale,
                [0.12, 0.14, 0.16, 0.65 * alpha],
            );
        }

        let label_w = bitmap_width(&self.glyphs, label, 1.5) * scale;
        bitmap_text(
            out,
            &self.glyphs,
            self.atlas_width,
            self.atlas_height,
            label,
            (x + 4.0 * scale) / scale,
            (y + (h - 6.0 * scale) * 0.5) / scale,
            1.5,
            scale,
            [1.0, 1.0, 1.0, alpha],
            false,
        );

        let value_text = format_value(value);
        let value_w = bitmap_width(&self.glyphs, &value_text, 1.5) * scale;
        bitmap_text(
            out,
            &self.glyphs,
            self.atlas_width,
            self.atlas_height,
            &value_text,
            (x + w - value_w - 4.0 * scale) / scale,
            (y + (h - 6.0 * scale) * 0.5) / scale,
            1.5,
            scale,
            [1.0, 1.0, 1.0, alpha],
            false,
        );

        let track_x = x + label_w + 8.0 * scale;
        let track_w = (w - label_w - value_w - 16.0 * scale).max(12.0 * scale);
        let track_y = y + h * 0.5 - 2.0 * scale;
        rect(
            out,
            track_x,
            track_y,
            track_w,
            4.0 * scale,
            [0.0, 0.0, 0.0, 0.55 * alpha],
        );
        let ratio = if max <= min {
            0.0
        } else {
            (value.clamp(min, max) - min) as f32 / (max - min) as f32
        };
        let fill_w = track_w * ratio;
        if fill_w > 0.0 {
            rect(
                out,
                track_x,
                track_y,
                fill_w,
                4.0 * scale,
                [0.28, 0.52, 0.72, alpha],
            );
        }
        let knob_x = track_x + fill_w;
        rect(
            out,
            knob_x - 2.0 * scale,
            y + 3.0 * scale,
            4.0 * scale,
            h - 6.0 * scale,
            [0.85, 0.9, 0.95, alpha],
        );
    }

    fn render_input_controls(
        &self,
        out: &mut Vec<f32>,
        width: i32,
        height: i32,
        cursor: (f64, f64),
        focus: Option<usize>,
        settings: UiSettings,
        alpha: f32,
        panel_scale: f32,
    ) {
        let scale = gui_scale(width, height) as f32;
        let gw = width as f32 / scale;
        let gh = height as f32 / scale;
        let (base_x, base_y, panel_w, panel_h) = pause_panel_bounds(gw, gh);
        let animated_w = panel_w * panel_scale;
        let animated_h = panel_h * panel_scale;
        let panel_x = base_x + (panel_w - animated_w) * 0.5;
        let panel_y = base_y + (panel_h - animated_h) * 0.5;
        let (content_x, content_y, content_w, content_h) =
            pause_content_bounds(panel_x, panel_y, animated_w, animated_h);
        // Cabecera + filas de la página + Done. El número de páginas y su
        // título vienen de `main` para que dibujo y clics compartan el mismo
        // estado; no se guarda nada en un thread-local entre frames.
        let mut labels = Vec::with_capacity(settings.input_rows.len() + 2);
        if let Some(action) = settings.input_capturing {
            labels.push(format!("Press key/button for {action} (Esc cancels)"));
        } else {
            labels.push(format!(
                "{} ({}/{}) - {}",
                settings.input_page_caption,
                settings.input_page + 1,
                settings.input_page_count.max(1),
                settings.input_device
            ));
        }
        for row in &settings.input_rows {
            labels.push(format!("{}: {}", row.label, row.value.display()));
        }
        labels.push("Done".to_owned());
        for (index, label) in labels.iter().enumerate() {
            let (row_y, row_h) = pause_button_row(content_y, content_h, index, labels.len());
            dashboard_button(
                out,
                &self.glyphs,
                self.atlas_width,
                self.atlas_height,
                label,
                content_x * scale,
                row_y * scale,
                content_w * scale,
                row_h * scale,
                cursor,
                focus == Some(index),
                scale,
                alpha,
            );
        }
    }

    /// Devuelve el botón situado bajo el cursor en la pantalla indicada.
    pub fn clicked_button(
        &self,
        screen: UiScreen,
        width: i32,
        height: i32,
        cursor: (f64, f64),
        pause_settings: bool,
        input_row_count: usize,
    ) -> Option<usize> {
        let (x, y) = (cursor.0 as f32, cursor.1 as f32);
        let active_tab = match screen {
            UiScreen::PauseMenu => Some(0),
            UiScreen::Options => Some(1),
            UiScreen::VideoOptions => Some(2),
            UiScreen::InputOptions => Some(3),
            _ => None,
        };
        if let Some(active) = active_tab {
            let show_game_tab = matches!(screen, UiScreen::PauseMenu) || pause_settings;
            if let Some(tab) = dashboard_tab_at(
                width,
                height,
                x,
                y,
                active,
                show_game_tab,
                Some(&self.pause_tabs_x),
            ) {
                return Some(10 + tab);
            }
        }
        match screen {
            UiScreen::Splash => None,
            UiScreen::MainMenu => {
                let scale = gui_scale(width, height) as f32;
                let gui_width = width as f32 / scale;
                let gui_height = height as f32 / scale;
                let start_x = gui_width * 0.5 - 100.0;
                let start_y = gui_height * 0.5 - 15.0;
                for index in 0..3 {
                    let top = (start_y + index as f32 * 26.0) * scale;
                    if x >= start_x * scale
                        && x <= (start_x + 200.0) * scale
                        && y >= top
                        && y <= top + 20.0 * scale
                    {
                        return Some(index);
                    }
                }
                let row_y = (start_y + 84.0) * scale;
                if x >= start_x * scale
                    && x <= (start_x + 97.0) * scale
                    && y >= row_y
                    && y <= row_y + 20.0 * scale
                {
                    Some(3)
                } else if x >= (start_x + 103.0) * scale
                    && x <= (start_x + 200.0) * scale
                    && y >= row_y
                    && y <= row_y + 20.0 * scale
                {
                    Some(4)
                } else {
                    None
                }
            }
            UiScreen::PauseMenu => {
                let scale = gui_scale(width, height) as f32;
                let gui_width = width as f32 / scale;
                let gui_height = height as f32 / scale;
                let (panel_x, panel_y, panel_w, panel_h) =
                    pause_panel_bounds(gui_width, gui_height);
                let (content_x, content_y, content_w, _) =
                    pause_content_bounds(panel_x, panel_y, panel_w, panel_h);
                let x0 = content_x * scale;
                let y0 = content_y * scale;
                let button_w = content_w * scale;
                let button_h = 21.0 * scale;
                (0..3).find(|index| {
                    x >= x0
                        && x <= x0 + button_w
                        && y >= y0 + *index as f32 * 26.0 * scale
                        && y <= y0 + *index as f32 * 26.0 * scale + button_h
                })
            }
            UiScreen::WorldSelect | UiScreen::Multiplayer => {
                let scale = gui_scale(width, height) as f32;
                let gw = width as f32 / scale;
                let gh = height as f32 / scale;
                let layout = world_select_layout(gw, gh);
                for index in 0..5 {
                    let row = world_select_row_bounds(&layout, index);
                    if x >= row.x * scale
                        && x <= (row.x + row.w) * scale
                        && y >= row.y * scale
                        && y <= (row.y + row.h) * scale
                    {
                        return Some(WORLD_ROW_BUTTON_BASE + index);
                    }
                }
                let panel_x = layout.panel_x;
                let panel_w = layout.panel_w;
                let footer_y = gh - layout.footer_h;
                let btn_h = 20.0;
                let gap = 4.0;
                let half_w = (panel_w - gap) * 0.5;
                let row2_y = footer_y + layout.footer_h - btn_h - 5.0;
                let row1_y = row2_y - 3.0 - btn_h;
                let bounds = [
                    (panel_x, row1_y, half_w, btn_h),
                    (panel_x + half_w + gap, row1_y, half_w, btn_h),
                    (panel_x, row2_y, (half_w - gap) * 0.5, btn_h),
                    (
                        panel_x + (half_w - gap) * 0.5 + gap,
                        row2_y,
                        (half_w - gap) * 0.5,
                        btn_h,
                    ),
                    (panel_x + panel_w - half_w, row2_y, half_w, btn_h),
                ];
                bounds.iter().position(|(bx, by, bw, bh)| {
                    x >= bx * scale
                        && x <= (bx + bw) * scale
                        && y >= by * scale
                        && y <= (by + bh) * scale
                })
            }
            UiScreen::CreateWorld => {
                let scale = gui_scale(width, height) as f32;
                let gw = width as f32 / scale;
                let gh = height as f32 / scale;
                let x0 = gw * 0.5 - 50.0;
                let field_x = gw * 0.5 - 75.0;
                let field_w = 150.0;
                let button_w = 100.0;
                let h = 20.0;
                let y0 = gh * 0.82;
                if x >= field_x * scale
                    && x <= (field_x + field_w) * scale
                    && y >= gh * 0.25 * scale
                    && y <= (gh * 0.25 + h) * scale
                {
                    return Some(2);
                }
                if x >= field_x * scale
                    && x <= (field_x + field_w) * scale
                    && y >= gh * 0.46 * scale
                    && y <= (gh * 0.46 + h) * scale
                {
                    return Some(3);
                }
                if x >= field_x * scale
                    && x <= (field_x + field_w) * scale
                    && y >= gh * 0.64 * scale
                    && y <= (gh * 0.64 + h) * scale
                {
                    return Some(4);
                }
                (0..2).find(|i| {
                    x >= x0 * scale
                        && x <= (x0 + button_w) * scale
                        && y >= (y0 + *i as f32 * 27.5) * scale
                        && y <= (y0 + *i as f32 * 27.5 + h) * scale
                })
            }
            UiScreen::Options => {
                let scale = gui_scale(width, height) as f32;
                let gw = width as f32 / scale;
                let gh = height as f32 / scale;
                let (panel_x, panel_y, panel_w, panel_h) = pause_panel_bounds(gw, gh);
                let (content_x, content_y, content_w, content_h) =
                    pause_content_bounds(panel_x, panel_y, panel_w, panel_h);
                let _ = pause_settings;
                (0..3).find(|index| {
                    let (row_y, row_h) = pause_button_row(content_y, content_h, *index, 3);
                    x >= content_x * scale
                        && x <= (content_x + content_w) * scale
                        && y >= row_y * scale
                        && y <= (row_y + row_h) * scale
                })
            }
            UiScreen::VideoOptions => {
                let scale = gui_scale(width, height) as f32;
                let gw = width as f32 / scale;
                let gh = height as f32 / scale;
                let panel_w = 330.0_f32.min((gw - 85.0).max(140.0));
                let panel_h = 186.0_f32.min((gh - 36.0).max(75.0));
                let panel_x = (gw - panel_w) * 0.5;
                let panel_y = (gh - panel_h) * 0.5;
                let x0 = (panel_x + 45.0) * scale;
                let y0 = (panel_y + 36.0) * scale;
                let button_w = (panel_w - 60.0) * scale;
                let button_h = 21.0 * scale;
                (0..5).find(|index| {
                    x >= x0
                        && x <= x0 + button_w
                        && y >= y0 + *index as f32 * 34.0 * scale
                        && y <= y0 + *index as f32 * 34.0 * scale + button_h
                })
            }
            UiScreen::InputOptions => {
                let scale = gui_scale(width, height) as f32;
                let gw = width as f32 / scale;
                let gh = height as f32 / scale;
                let (panel_x, panel_y, panel_w, panel_h) = pause_panel_bounds(gw, gh);
                let (content_x, content_y, content_w, content_h) =
                    pause_content_bounds(panel_x, panel_y, panel_w, panel_h);
                let row_count = input_row_count + 2;
                (0..row_count).find_map(|index| {
                    let (row_y, row_h) = pause_button_row(content_y, content_h, index, row_count);
                    (x >= content_x * scale
                        && x <= (content_x + content_w) * scale
                        && y >= row_y * scale
                        && y <= (row_y + row_h) * scale)
                        .then_some(INPUT_ITEM_BUTTON_BASE + index)
                })
            }
            UiScreen::BlockMenu => {
                let fractions = [0.0, 0.46, 0.57, 0.66, 0.76];
                let fraction = fractions[gui_scale(width, height).clamp(1, 4) as usize];
                let (menu_w, menu_h) = self.block_menu_size;
                let scale = (width as f32 * fraction / menu_w)
                    .min(width as f32 * 0.82 / menu_w)
                    .min(height as f32 * 0.90 / menu_h);
                let layout_x = (width as f32 - menu_w * scale) * 0.5;
                let layout_y = (height as f32 - menu_h * scale) * 0.5;
                for (index, slot) in self.block_menu_items.iter().enumerate() {
                    let sx = layout_x + (slot[0] - self.block_menu_origin.0) * scale;
                    let sy = layout_y + (slot[1] - self.block_menu_origin.1) * scale;
                    if x >= sx && x <= sx + slot[2] * scale && y >= sy && y <= sy + slot[3] * scale
                    {
                        return Some(index);
                    }
                }
                for (index, slot) in self.block_menu_items.iter().take(10).enumerate() {
                    let sx = layout_x + (slot[0] - self.block_menu_origin.0) * scale;
                    let sy = layout_y + (slot[1] - self.block_menu_origin.1) * scale;
                    if x >= sx && x <= sx + slot[2] * scale && y >= sy && y <= sy + slot[3] * scale
                    {
                        return Some(40 + index);
                    }
                }
                None
            }
            UiScreen::Playing => None,
            UiScreen::Loading => None,
        }
    }
}

impl Drop for UiRenderer {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteTextures(1, &self.font_texture);
            gl::DeleteTextures(1, &self.logo_texture);
            gl::DeleteTextures(1, &self.block_menu_texture);
            gl::DeleteTextures(1, &self.dashboard_button_texture);
            gl::DeleteBuffers(1, &self.vbo);
            gl::DeleteVertexArrays(1, &self.vao);
            gl::DeleteProgram(self.program);
        }
    }
}

fn rect(out: &mut Vec<f32>, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
    let points = [
        [x, y],
        [x + w, y],
        [x + w, y + h],
        [x, y],
        [x + w, y + h],
        [x, y + h],
    ];
    for [px, py] in points {
        out.extend_from_slice(&[
            px, py, color[0], color[1], color[2], color[3], 0.0, 0.0, 0.0, 0.0,
        ]);
    }
}

/// Dibuja un círculo relleno usando un abanico de triángulos desde el centro.
fn circle(out: &mut Vec<f32>, cx: f32, cy: f32, radius: f32, color: [f32; 4]) {
    const SEGMENTS: usize = 16;
    let mut points = Vec::with_capacity(SEGMENTS + 2);
    points.push([cx, cy]);
    for i in 0..=SEGMENTS {
        let angle = (i as f32) * 2.0 * std::f32::consts::PI / (SEGMENTS as f32);
        points.push([cx + angle.cos() * radius, cy + angle.sin() * radius]);
    }
    for i in 0..SEGMENTS {
        for point in [points[0], points[i + 1], points[i + 2]] {
            out.extend_from_slice(&[
                point[0], point[1], color[0], color[1], color[2], color[3], 0.0, 0.0, 0.0, 0.0,
            ]);
        }
    }
}

fn rounded_rect(out: &mut Vec<f32>, x: f32, y: f32, w: f32, h: f32, radius: f32, color: [f32; 4]) {
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    if r == 0.0 {
        rect(out, x, y, w, h, color);
        return;
    }
    let corners = [
        (x + w - r, y + r, -90.0_f32),
        (x + w - r, y + h - r, 0.0),
        (x + r, y + h - r, 90.0),
        (x + r, y + r, 180.0),
    ];
    let mut perimeter = Vec::with_capacity(28);
    for (cx, cy, start) in corners {
        for step in 0..=6 {
            let angle = (start + step as f32 * 15.0).to_radians();
            perimeter.push([cx + angle.cos() * r, cy + angle.sin() * r]);
        }
    }
    let center = [x + w * 0.5, y + h * 0.5];
    for index in 0..perimeter.len() {
        let a = perimeter[index];
        let b = perimeter[(index + 1) % perimeter.len()];
        for point in [center, a, b] {
            out.extend_from_slice(&[
                point[0], point[1], color[0], color[1], color[2], color[3], 0.0, 0.0, 0.0, 0.0,
            ]);
        }
    }
}

fn tiled_rounded_button(
    out: &mut Vec<f32>,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
    repetitions: f32,
    alpha: f32,
) {
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let r = radius.max(0.0).min(width.min(height) * 0.5);
    let mut perimeter = Vec::with_capacity(76);
    for (cx, cy, start) in [
        (x + r, y + r, 180.0_f32),
        (x + width - r, y + r, 270.0),
        (x + width - r, y + height - r, 0.0),
        (x + r, y + height - r, 90.0),
    ] {
        for step in 0..=18 {
            let angle = (start + step as f32 * 5.0).to_radians();
            perimeter.push([cx + angle.cos() * r, cy + angle.sin() * r]);
        }
    }
    let center = [x + width * 0.5, y + height * 0.5];
    let slice_width = width / repetitions.max(1.0);
    for index in 0..perimeter.len() {
        for point in [
            center,
            perimeter[index],
            perimeter[(index + 1) % perimeter.len()],
        ] {
            out.extend_from_slice(&[
                point[0],
                point[1],
                1.0,
                1.0,
                1.0,
                alpha,
                (point[0] - x) / slice_width,
                (point[1] - y) / height,
                1.0,
                5.0,
            ]);
        }
    }
}

fn dashboard_corner(
    points: &mut Vec<[f32; 2]>,
    cx: f32,
    cy: f32,
    radius: f32,
    start_degrees: f32,
    segments: usize,
) {
    for step in 0..=segments {
        let angle = (start_degrees + step as f32 * 90.0 / segments as f32).to_radians();
        points.push([cx + angle.cos() * radius, cy + angle.sin() * radius]);
    }
}

fn concave_perimeter(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
    intensity: f32,
) -> Vec<[f32; 2]> {
    let radius = radius.max(0.0).min(width.min(height) * 0.5);
    let intensity = intensity.max(0.0).min(width * 0.12);
    let mut points = Vec::with_capacity(210);
    dashboard_corner(
        &mut points,
        x + width - radius,
        y + radius,
        radius,
        270.0,
        24,
    );
    for step in 1..80 {
        let t = step as f32 / 80.0;
        let py = y + radius + t * (height - radius * 2.0);
        let offset = (t * std::f32::consts::PI).sin() * intensity;
        points.push([x + width - offset, py]);
    }
    dashboard_corner(
        &mut points,
        x + width - radius,
        y + height - radius,
        radius,
        0.0,
        24,
    );
    points.push([x + radius, y + height]);
    dashboard_corner(
        &mut points,
        x + radius,
        y + height - radius,
        radius,
        90.0,
        24,
    );
    for step in 1..80 {
        let t = step as f32 / 80.0;
        let py = y + height - radius - t * (height - radius * 2.0);
        let offset = (t * std::f32::consts::PI).sin() * intensity;
        points.push([x + offset, py]);
    }
    dashboard_corner(&mut points, x + radius, y + radius, radius, 180.0, 24);
    points.push([x + width - radius, y]);
    points
}

fn triangle_fan(out: &mut Vec<f32>, center: [f32; 2], points: &[[f32; 2]], color: [f32; 4]) {
    if points.len() < 3 {
        return;
    }
    for index in 0..points.len() {
        for point in [center, points[index], points[(index + 1) % points.len()]] {
            out.extend_from_slice(&[
                point[0], point[1], color[0], color[1], color[2], color[3], 0.0, 0.0, 0.0, 0.0,
            ]);
        }
    }
}

fn concave_shape(
    out: &mut Vec<f32>,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
    intensity: f32,
    color: [f32; 4],
) -> Vec<[f32; 2]> {
    if width <= 0.0 || height <= 0.0 {
        return Vec::new();
    }
    let points = concave_perimeter(x, y, width, height, radius, intensity);
    triangle_fan(out, [x + width * 0.5, y + height * 0.5], &points, color);
    points
}

fn concave_rim(out: &mut Vec<f32>, points: &[[f32; 2]], target_y: f32, color: [f32; 4]) {
    for index in 0..points.len() {
        let a = points[index];
        let b = points[(index + 1) % points.len()];
        if (a[1] - target_y).abs() > 0.35 || (b[1] - target_y).abs() > 0.35 {
            continue;
        }
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let length = (dx * dx + dy * dy).sqrt().max(0.0001);
        let ox = -dy / length * 0.55;
        let oy = dx / length * 0.55;
        let q = [
            [a[0] + ox, a[1] + oy],
            [b[0] + ox, b[1] + oy],
            [b[0] - ox, b[1] - oy],
            [a[0] - ox, a[1] - oy],
        ];
        for point in [q[0], q[1], q[2], q[0], q[2], q[3]] {
            out.extend_from_slice(&[
                point[0], point[1], color[0], color[1], color[2], color[3], 0.0, 0.0, 0.0, 0.0,
            ]);
        }
    }
}

fn concave_rect(
    out: &mut Vec<f32>,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
    intensity: f32,
    color: [f32; 4],
) {
    let points = concave_shape(out, x, y, width, height, radius, intensity, color);
    concave_rim(out, &points, y + height, [1.0, 1.0, 1.0, color[3] * 0.12]);
    concave_rim(out, &points, y, [0.0, 0.0, 0.0, color[3] * 0.15]);
}

fn concave_section(
    out: &mut Vec<f32>,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
    intensity: f32,
    color: [f32; 4],
) {
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let radius = radius.max(0.0).min(width.min(height) * 0.5);
    let left_intensity = intensity.min(width * 0.24);
    let right_intensity = (intensity * 0.8).min(width * 0.20);
    let mut points = Vec::with_capacity(220);
    for step in 0..=80 {
        let t = step as f32 / 80.0;
        let py = y + t * height;
        points.push([
            x + width + (t * std::f32::consts::PI).sin() * right_intensity,
            py,
        ]);
    }
    dashboard_corner(
        &mut points,
        x + radius,
        y + height - radius,
        radius,
        90.0,
        24,
    );
    for step in 1..80 {
        let t = step as f32 / 80.0;
        let py = y + height - radius - t * (height - radius * 2.0);
        points.push([x + (t * std::f32::consts::PI).sin() * left_intensity, py]);
    }
    dashboard_corner(&mut points, x + radius, y + radius, radius, 180.0, 24);
    points.push([x + width, y]);
    triangle_fan(out, [x + width * 0.5, y + height * 0.5], &points, color);
}

fn dashboard_panel_shadow(
    out: &mut Vec<f32>,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
    scale: f32,
) {
    let offsets_x = [0.0, 0.5, 1.0, 1.5, 2.0, 2.5];
    let offsets_y = [1.5, 2.5, 3.5, 5.0, 6.5, 8.0];
    let spreads = [2.0, 4.0, 6.0, 9.0, 12.0, 16.0];
    let opacity = [0.08, 0.06, 0.044, 0.03, 0.018, 0.01];
    for index in (0..6).rev() {
        let spread = spreads[index] * scale;
        concave_shape(
            out,
            x + offsets_x[index] * scale - spread * 0.5,
            y + offsets_y[index] * scale - spread * 0.5,
            width + spread,
            height + spread,
            radius + spread * 0.18,
            5.0 * scale,
            [0.0, 0.0, 0.0, opacity[index]],
        );
    }
}

fn dashboard_tab_shadow(
    out: &mut Vec<f32>,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
    direction: f32,
    alpha: f32,
    scale: f32,
) {
    let offsets = [1.5, 2.5, 3.5, 5.0, 6.5, 8.0];
    let spreads = [0.0, 1.0, 2.0, 3.5, 5.0, 7.0];
    let opacity = [0.06, 0.05, 0.036, 0.024, 0.014, 0.008];
    for index in (0..6).rev() {
        let spread = spreads[index] * scale;
        concave_shape(
            out,
            x + direction * offsets[index] * scale - spread * 0.5,
            y + scale - spread * 0.5,
            width + spread,
            height + spread,
            radius + spread * 0.25,
            5.0 * scale,
            [0.0, 0.0, 0.0, opacity[index] * alpha],
        );
    }
}

fn textured_rect(
    out: &mut Vec<f32>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    uv: TextureRegion,
    color: [f32; 4],
    texture: f32,
) {
    let points = [
        [x, y, uv.u0, uv.v0],
        [x + w, y, uv.u1, uv.v0],
        [x + w, y + h, uv.u1, uv.v1],
        [x, y, uv.u0, uv.v0],
        [x + w, y + h, uv.u1, uv.v1],
        [x, y + h, uv.u0, uv.v1],
    ];
    for [px, py, u, v] in points {
        out.extend_from_slice(&[
            px, py, color[0], color[1], color[2], color[3], u, v, 1.0, texture,
        ]);
    }
}

/// Hora local con el mismo formato `HH:mm` que usa el dashboard Java.
#[cfg(unix)]
fn local_clock_hhmm() -> String {
    let timestamp = unsafe { libc::time(std::ptr::null_mut()) };
    let mut local = std::mem::MaybeUninit::<libc::tm>::uninit();
    if unsafe { libc::localtime_r(&timestamp, local.as_mut_ptr()) }.is_null() {
        return "--:--".to_owned();
    }
    let local = unsafe { local.assume_init() };
    format!("{:02}:{:02}", local.tm_hour, local.tm_min)
}

#[cfg(not(unix))]
fn local_clock_hhmm() -> String {
    "--:--".to_owned()
}

/// Calcula la escala de interfaz a partir del modo guardado (1-4).
pub fn gui_scale_from_mode(
    mode: crate::client_settings::GuiScaleMode,
    _width: i32,
    _height: i32,
) -> i32 {
    mode.to_scale_value()
}

/// Calcula la escala de interfaz usando el modo actual del thread-local.
/// Si no se ha establecido ningún modo, usa Auto.
pub fn gui_scale(width: i32, height: i32) -> i32 {
    let mode = current_gui_scale_mode();
    gui_scale_from_mode(mode, width, height)
}

/// Prefijo que `clicked_button` devuelve para las filas del selector de mundos.
///
/// Los cinco botones inferiores usan `0..=4`; las filas usan este desplazamiento
/// para que `main` pueda distinguirlas sin ambigüedad.
pub const WORLD_ROW_BUTTON_BASE: usize = 100;

/// Geometría compartida por el dibujado y la detección de clics del selector.
struct WorldSelectLayout {
    header_h: f32,
    footer_h: f32,
    middle_y: f32,
    middle_h: f32,
    panel_x: f32,
    panel_y: f32,
    panel_w: f32,
    panel_h: f32,
    inset: f32,
    gap: f32,
    row_h: f32,
}

/// Calcula las bandas, el panel y las cinco filas del selector de mundos.
///
/// La separación se reduce respecto a Java para que las cinco entradas quepan
/// dentro del panel en todas las escalas; el orden y el tamaño relativo de las
/// filas se mantiene.
fn world_select_layout(gw: f32, gh: f32) -> WorldSelectLayout {
    let header_h = (27.0_f32).max(gh * 0.10);
    let footer_h = (53.0_f32).max(gh * 0.18);
    let middle_y = header_h;
    let middle_h = (gh - header_h - footer_h).max(1.0);
    let margin_x = (26.0_f32).max(gw * 0.18);
    let panel_w = (325.0_f32).min(gw - margin_x * 2.0);
    let panel_x = (gw - panel_w) * 0.5;
    let margin_top = (8.0_f32).max(middle_h * 0.10);
    let margin_bottom = (7.0_f32).max(middle_h * 0.08);
    let panel_y = middle_y + margin_top;
    let panel_h = (middle_h - margin_top - margin_bottom).max(1.0);
    let inset = 4.0;
    let gap = 6.0;
    let row_h = ((panel_h - inset * 2.0 - gap * 4.0) / 5.0).clamp(18.0, 54.0);
    WorldSelectLayout {
        header_h,
        footer_h,
        middle_y,
        middle_h,
        panel_x,
        panel_y,
        panel_w,
        panel_h,
        inset,
        gap,
        row_h,
    }
}

fn world_select_row_bounds(layout: &WorldSelectLayout, index: usize) -> RowBounds {
    RowBounds {
        x: layout.panel_x + layout.inset,
        y: layout.panel_y + layout.inset + index as f32 * (layout.row_h + layout.gap),
        w: layout.panel_w - layout.inset * 2.0,
        h: layout.row_h,
    }
}

struct RowBounds {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

/// Descripción del tipo de mundo pendiente en la pantalla de creación.
pub fn world_type_description(world_type: WorldType) -> &'static str {
    match world_type {
        WorldType::Flat => "Flat grass plane without hills or procedural relief.",
        WorldType::NoBoxel => "Normal terrain with hills, mountains and procedural relief.",
    }
}

/// Línea de configuración procedural de la pantalla de creación, equivalente a
/// `Odeug.getPendingProceduralConfigDescription`.
///
/// Incluye el preset de la plantilla activa y el sufijo de Java cuando la carga
/// usó los valores por defecto.
pub fn procedural_config_description(config: &LegacyGenLayerConfig, used_fallback: bool) -> String {
    let suffix = if used_fallback {
        " (fallback/default)"
    } else {
        ""
    };
    format!("Procedural config: {}{suffix}", config.preset_name())
}

/// Geometría base del dashboard de pausa en unidades GUI (sin escalar).
///
/// Devuelve `(x, y, ancho, alto)`. El tamaño y los márgenes son los mismos que
/// usa Java para `getPauseDashboardPanelBounds`; se comparten entre el dibujo y
/// la detección de clics para que un botón no pueda quedar fuera del panel.
fn pause_panel_bounds(gui_width: f32, gui_height: f32) -> (f32, f32, f32, f32) {
    // El panel ocupa un porcentaje del área usable de la pantalla para que se
    // ajuste a cualquier resolución y tamaño de ventana. Se respetan límites
    // mínimos y máximos para que nunca quede demasiado pequeño ni demasiado grande.
    let panel_w = (gui_width * 0.65).clamp(260.0, 440.0);
    let panel_h = (gui_height * 0.65).clamp(140.0, 220.0);
    (
        (gui_width - panel_w) * 0.5,
        (gui_height - panel_h) * 0.5,
        panel_w,
        panel_h,
    )
}

/// Área interior del dashboard: deja la sección lateral izquierda, el padding
/// y el margen derecho de Java. Devuelve `(x, y, ancho, alto)` sin escalar.
fn pause_content_bounds(
    panel_x: f32,
    panel_y: f32,
    panel_w: f32,
    panel_h: f32,
) -> (f32, f32, f32, f32) {
    let section_w = 35.0_f32.min(panel_w * 0.28);
    let padding = 10.0;
    let x = panel_x + section_w + padding;
    let y = panel_y + padding;
    let width = (panel_w - section_w - 5.0 - padding * 2.0).max(1.0);
    let height = (panel_h - padding * 2.0).max(1.0);
    (x, y, width, height)
}

/// Y y alto de una fila centrada dentro del contenido del dashboard.
///
/// Se usa en las pestañas con pocos controles (`Options` e `Input`) para que no
/// queden amontonados en la esquina superior. El alto y el hueco son los de los
/// botones ya existentes.
fn pause_button_row(content_y: f32, content_h: f32, index: usize, count: usize) -> (f32, f32) {
    let button_h = 21.0;
    let gap = 5.0;
    let total_h = count as f32 * button_h + count.saturating_sub(1) as f32 * gap;
    let start_y = content_y + ((content_h - total_h) * 0.5).max(0.0);
    (start_y + index as f32 * (button_h + gap), button_h)
}

fn dashboard_tab_x(panel_x: f32, panel_w: f32, active: usize, tab: usize) -> f32 {
    let tab_width = 32.5;
    // Con cinco pestañas el apilado original de 25 unidades sacaba la primera
    // tarjeta de la pantalla; 20 mantiene el mismo solapamiento sin recortes.
    let stack_offset = 20.0;
    if tab < active {
        let depth = (active - 1) - tab;
        panel_x - tab_width + 5.0 - depth as f32 * stack_offset
    } else if tab > active {
        let depth = tab - (active + 1);
        panel_x + panel_w - 17.5 + depth as f32 * stack_offset
    } else {
        panel_x + panel_w * 0.5 - tab_width * 0.5
    }
}

fn dashboard_tab_at(
    width: i32,
    height: i32,
    x: f32,
    y: f32,
    active: usize,
    show_game_tab: bool,
    visual_positions: Option<&[f32; PAUSE_TAB_COUNT]>,
) -> Option<usize> {
    let scale = gui_scale(width, height) as f32;
    let gw = width as f32 / scale;
    let gh = height as f32 / scale;
    let (panel_x, panel_y, panel_w, panel_h) = pause_panel_bounds(gw, gh);
    let card_w = 45.0;
    let tab_x = |tab: usize| {
        visual_positions.map_or_else(
            || dashboard_tab_x(panel_x, panel_w, active, tab),
            |positions| positions[tab],
        )
    };

    // Los laterales son las partes de las tarjetas que quedan fuera del panel.
    for tab in (active + 1)..PAUSE_TAB_COUNT {
        if !show_game_tab && tab == 0 {
            continue;
        }
        let depth = tab.saturating_sub(active + 1);
        let card_h = (panel_h - 15.0 - depth as f32 * 12.5).max(15.0);
        let card_y = panel_y + (panel_h - card_h) * 0.5;
        let left = tab_x(tab);
        let right = tab_x(tab) + card_w;
        if x >= left * scale
            && x <= right * scale
            && y >= card_y * scale
            && y <= (card_y + card_h) * scale
        {
            return Some(tab);
        }
    }
    for tab in (0..active).rev() {
        if !show_game_tab && tab == 0 {
            continue;
        }
        let depth = active.saturating_sub(1).saturating_sub(tab);
        let card_h = (panel_h - 15.0 - depth as f32 * 12.5).max(15.0);
        let card_y = panel_y + (panel_h - card_h) * 0.5;
        let left = tab_x(tab);
        let right = tab_x(tab) + card_w;
        if x >= left * scale
            && x <= right * scale
            && y >= card_y * scale
            && y <= (card_y + card_h) * scale
        {
            return Some(tab);
        }
    }
    // La pestaña activa queda detrás del panel central: su tarjeta no debe
    // consumir los clics de los botones que se dibujan encima. Java hace
    // `break` al pulsar la pestaña activa y deja que el clic llegue al
    // contenido; aquí basta con no devolverla como zona interactiva.
    None
}

fn bitmap_width(glyphs: &HashMap<char, Glyph>, value: &str, font_scale: f32) -> f32 {
    let mut width = 0.0;
    let mut first = true;
    for character in value.chars() {
        if !first {
            width += font_scale;
        }
        let advance = glyphs
            .get(&character)
            .or_else(|| glyphs.get(&'?'))
            .map_or(4.0, |glyph| glyph.advance);
        width += advance * font_scale;
        first = false;
    }
    width
}

fn bitmap_text(
    out: &mut Vec<f32>,
    glyphs: &HashMap<char, Glyph>,
    aw: f32,
    ah: f32,
    value: &str,
    x: f32,
    y: f32,
    font_scale: f32,
    pixel_scale: f32,
    color: [f32; 4],
    shadow: bool,
) {
    if shadow {
        bitmap_text(
            out,
            glyphs,
            aw,
            ah,
            value,
            x + 1.0,
            y + 1.0,
            font_scale,
            pixel_scale,
            [0.0, 0.0, 0.0, color[3] * 0.85],
            false,
        );
    }
    let mut pen_x = x;
    let mut first = true;
    for character in value.chars() {
        if !first {
            pen_x += font_scale;
        }
        let Some(glyph) = glyphs.get(&character).or_else(|| glyphs.get(&'?')) else {
            pen_x += 4.0 * font_scale;
            first = false;
            continue;
        };
        if glyph.draw_w > 0.0 {
            let width = glyph.logical_width * font_scale;
            let height = 4.0 * font_scale;
            let u0 = (glyph.draw_x + 0.5) / aw;
            let u1 = (glyph.draw_x + glyph.draw_w - 0.5) / aw;
            let v0 = (glyph.y + 0.5) / ah;
            let v1 = (glyph.y + glyph.h - 0.5) / ah;
            let px = pen_x * pixel_scale;
            let py = y * pixel_scale;
            let points = [
                [px, py, u0, v0],
                [px + width * pixel_scale, py, u1, v0],
                [px + width * pixel_scale, py + height * pixel_scale, u1, v1],
                [px, py, u0, v0],
                [px + width * pixel_scale, py + height * pixel_scale, u1, v1],
                [px, py + height * pixel_scale, u0, v1],
            ];
            for [vx, vy, u, v] in points {
                out.extend_from_slice(&[
                    vx, vy, color[0], color[1], color[2], color[3], u, v, 1.0, 1.0,
                ]);
            }
        }
        pen_x += glyph.advance * font_scale;
        first = false;
    }
}

fn vertical_text(
    out: &mut Vec<f32>,
    glyphs: &HashMap<char, Glyph>,
    aw: f32,
    ah: f32,
    value: &str,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    scale: f32,
    color: [f32; 4],
) {
    let font_scale = 1.0;
    let text_width = bitmap_width(glyphs, value, font_scale) * scale;
    let text_height = 4.0 * scale;
    let center_x = x + width * 0.5;
    let center_y = y + height * 0.5;
    let origin_x = center_x - text_width * 0.5;
    let origin_y = center_y - text_height * 0.5;
    let mut pen_x = 0.0;
    let mut first = true;
    for character in value.chars() {
        if !first {
            pen_x += scale;
        }
        let Some(glyph) = glyphs.get(&character).or_else(|| glyphs.get(&'?')) else {
            pen_x += 4.0 * scale;
            first = false;
            continue;
        };
        if glyph.draw_w > 0.0 {
            let glyph_width = glyph.logical_width * scale;
            let u0 = (glyph.draw_x + 0.5) / aw;
            let u1 = (glyph.draw_x + glyph.draw_w - 0.5) / aw;
            let v0 = (glyph.y + 0.5) / ah;
            let v1 = (glyph.y + glyph.h - 0.5) / ah;
            let corners = [
                (origin_x + pen_x, origin_y, u0, v0),
                (origin_x + pen_x + glyph_width, origin_y, u1, v0),
                (
                    origin_x + pen_x + glyph_width,
                    origin_y + text_height,
                    u1,
                    v1,
                ),
                (origin_x + pen_x, origin_y, u0, v0),
                (
                    origin_x + pen_x + glyph_width,
                    origin_y + text_height,
                    u1,
                    v1,
                ),
                (origin_x + pen_x, origin_y + text_height, u0, v1),
            ];
            for (vx, vy, u, v) in corners {
                // Giro de -90 grados como drawDashboardRotatedTextCenteredPx en Java.
                let dx = vx - center_x;
                let dy = vy - center_y;
                let (rx, ry) = (center_x + dy, center_y - dx);
                out.extend_from_slice(&[
                    rx, ry, color[0], color[1], color[2], color[3], u, v, 1.0, 1.0,
                ]);
            }
        }
        pen_x += glyph.advance * scale;
        first = false;
    }
}

fn dashboard_button(
    out: &mut Vec<f32>,
    glyphs: &HashMap<char, Glyph>,
    aw: f32,
    ah: f32,
    label: &str,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    cursor: (f64, f64),
    focused: bool,
    scale: f32,
    alpha: f32,
) {
    let hovered = focused
        || (cursor.0 as f32 >= x
            && cursor.0 as f32 <= x + width
            && cursor.1 as f32 >= y
            && cursor.1 as f32 <= y + height);
    if hovered {
        tiled_rounded_button(out, x, y, width, height, 2.5 * scale, 12.0, 0.95 * alpha);
    } else {
        rounded_rect(
            out,
            x,
            y,
            width,
            height,
            2.5 * scale,
            [0.12, 0.14, 0.16, 0.65 * alpha],
        );
    }
    let text_width = bitmap_width(glyphs, label, 2.0) * scale;
    let tx = (x + (width - text_width) * 0.5) / scale;
    let ty = (y + (height - 8.0 * scale) * 0.5) / scale;
    bitmap_text(
        out,
        glyphs,
        aw,
        ah,
        label,
        tx,
        ty,
        2.0,
        scale,
        [1.0, 1.0, 1.0, alpha],
        false,
    );
}

/// Ruta del PNG individual de un glifo dentro de `assets/textures/font`.
///
/// El nombre usa el código ASCII con tres dígitos (`ascii_033.png`), de modo
/// que `split_textures` y el cargador de la fuente coinciden sin ambigüedad.
pub fn font_glyph_path(assets: &Path, ascii: u32) -> PathBuf {
    assets
        .join("textures")
        .join("font")
        .join(format!("ascii_{ascii:03}.png"))
}

/// Recompone la fuente bitmap a partir de los glifos individuales.
///
/// `font.json` define la posición de cada glifo; esta función carga
/// `assets/textures/font/ascii_XXX.png` y lo copia en su celda. El lienzo
/// resultante conserva las mismas UV que el `font.png` original, así que el
/// shader de la interfaz no cambia.
fn load_font_atlas(assets: &Path, entries: &[Value]) -> Result<image::RgbaImage, String> {
    let mut parsed = Vec::with_capacity(entries.len());
    let mut width = 0u32;
    let mut height = 0u32;
    for entry in entries {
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
        let read = |key| entry.get(key).and_then(Value::as_f64).unwrap_or(0.0) as u32;
        let (x, y, w, h) = (read("x"), read("y"), read("w"), read("h"));
        if w == 0 || h == 0 {
            continue;
        }
        width = width.max(x + w);
        height = height.max(y + h);
        parsed.push((ascii, x, y, w, h));
    }
    if parsed.is_empty() {
        return Err("font.json no contiene glifos válidos".to_owned());
    }

    let mut atlas = image::RgbaImage::new(width.max(1), height.max(1));
    for (ascii, x, y, w, h) in parsed {
        let path = font_glyph_path(assets, ascii);
        let glyph = image::open(&path)
            .map_err(|error| format!("No se pudo abrir {}: {error}", path.display()))?
            .to_rgba8();
        if glyph.width() != w || glyph.height() != h {
            return Err(format!(
                "{} mide {}x{} y font.json espera {}x{}",
                path.display(),
                glyph.width(),
                glyph.height(),
                w,
                h
            ));
        }
        image::imageops::replace(&mut atlas, &glyph, i64::from(x), i64::from(y));
    }
    Ok(atlas)
}

fn link_ui_program() -> Result<u32, String> {
    const VS: &str = "#version 330 core\nlayout(location=0) in vec2 p; layout(location=1) in vec4 c; layout(location=2) in vec2 uv; layout(location=3) in float t; layout(location=4) in float tex; uniform vec2 uViewport; out vec4 color; out vec2 texcoord; out float textured; out float textureSlot; void main(){ color=c; texcoord=uv; textured=t; textureSlot=tex; vec2 n=vec2(p.x/uViewport.x*2.0-1.0,1.0-p.y/uViewport.y*2.0); gl_Position=vec4(n,0,1); }";
    const FS: &str = "#version 330 core\nin vec4 color; in vec2 texcoord; in float textured; in float textureSlot; uniform sampler2D uFont; uniform sampler2D uAtlas; uniform sampler2D uLogo; uniform sampler2D uBlockMenu; uniform sampler2D uDashboardButton; uniform sampler2D uHotbar; out vec4 outColor; void main(){ if(textureSlot>0.5 && textureSlot<1.5){ float mask=texture(uFont,texcoord).r; outColor=vec4(color.rgb,color.a*mask); } else if(textureSlot>1.5 && textureSlot<2.5){ vec4 sampleColor=texture(uAtlas,texcoord); outColor=vec4(color.rgb*sampleColor.rgb,color.a*sampleColor.a); } else if(textureSlot>2.5 && textureSlot<3.5){ vec4 sampleColor=texture(uLogo,texcoord); outColor=vec4(color.rgb*sampleColor.rgb,color.a*sampleColor.a); } else if(textureSlot>3.5 && textureSlot<4.5){ vec4 sampleColor=texture(uBlockMenu,texcoord); outColor=vec4(color.rgb*sampleColor.rgb,color.a*sampleColor.a); } else if(textureSlot>4.5 && textureSlot<5.5){ vec4 sampleColor=texture(uDashboardButton,texcoord); outColor=vec4(color.rgb*sampleColor.rgb,color.a*sampleColor.a); } else if(textureSlot>5.5){ vec4 sampleColor=texture(uHotbar,texcoord); outColor=vec4(color.rgb*sampleColor.rgb,color.a*sampleColor.a); } else { outColor=color; } }";
    let vs = compile_ui_shader(gl::VERTEX_SHADER, VS)?;
    let fs = compile_ui_shader(gl::FRAGMENT_SHADER, FS)?;
    let program = unsafe { gl::CreateProgram() };
    unsafe {
        gl::AttachShader(program, vs);
        gl::AttachShader(program, fs);
        gl::LinkProgram(program);
        gl::DeleteShader(vs);
        gl::DeleteShader(fs);
    }
    let mut linked = 0;
    unsafe {
        gl::GetProgramiv(program, gl::LINK_STATUS, &mut linked);
    }
    if linked == 0 {
        unsafe {
            gl::DeleteProgram(program);
        }
        return Err("No se pudo enlazar el shader de interfaz".into());
    }
    Ok(program)
}

fn compile_ui_shader(kind: u32, source: &str) -> Result<u32, String> {
    let source = CString::new(source).map_err(|error| error.to_string())?;
    let shader = unsafe { gl::CreateShader(kind) };
    unsafe {
        gl::ShaderSource(shader, 1, &source.as_ptr(), std::ptr::null());
        gl::CompileShader(shader);
    }
    let mut ok = 0;
    unsafe {
        gl::GetShaderiv(shader, gl::COMPILE_STATUS, &mut ok);
    }
    if ok == 0 {
        unsafe {
            gl::DeleteShader(shader);
        }
        return Err("No se pudo compilar el shader de interfaz".into());
    }
    Ok(shader)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_font_glyphs_recompose_the_original_font() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let json = std::fs::read_to_string(assets.join("font").join("font.json"))
            .expect("falta assets/font/font.json");
        let entries: Vec<Value> = serde_json::from_str(&json).expect("font.json no es válido");
        let rebuilt = load_font_atlas(&assets, &entries).expect("los glifos deben cargarse");
        let original = image::open(assets.join("font").join("font.png"))
            .expect("falta assets/font/font.png")
            .to_rgba8();
        assert_eq!(rebuilt.dimensions(), original.dimensions());
        assert_eq!(
            rebuilt.as_raw(),
            original.as_raw(),
            "los glifos individuales no reproducen font.png"
        );
    }

    #[test]
    fn create_world_descriptions_match_world_types() {
        assert_eq!(
            world_type_description(WorldType::Flat),
            "Flat grass plane without hills or procedural relief."
        );
        assert_eq!(
            world_type_description(WorldType::NoBoxel),
            "Normal terrain with hills, mountains and procedural relief."
        );
    }

    #[test]
    fn procedural_config_description_marks_fallback() {
        let config = LegacyGenLayerConfig::defaults();
        assert_eq!(
            procedural_config_description(&config, false),
            format!("Procedural config: {}", config.preset_name())
        );
        assert_eq!(
            procedural_config_description(&config, true),
            format!(
                "Procedural config: {} (fallback/default)",
                config.preset_name()
            )
        );
    }

    #[test]
    fn resolution_presets_have_stable_labels_and_nearest_match() {
        assert_eq!(resolution_label(0), "1024x576");
        assert_eq!(resolution_label(1), "1280x720");
        assert_eq!(resolution_label(4), "1920x1080");
        assert_eq!(resolution_label(usize::MAX), "3840x2160");
        assert_eq!(nearest_resolution_index(1024, 576), 0);
        assert_eq!(nearest_resolution_index(1279, 719), 1);
        assert_eq!(nearest_resolution_index(1366, 768), 2);
        assert_eq!(nearest_resolution_index(1600, 900), 3);
        assert_eq!(nearest_resolution_index(1920, 1080), 4);
    }

    #[test]
    fn four_pause_tabs_fit_in_the_reference_gui_width() {
        assert_eq!(PAUSE_TAB_LABELS, ["Game", "Options", "Video", "Input"]);
        let (panel_x, _, panel_w, _) = pause_panel_bounds(512.0, 288.0);
        for active in 0..PAUSE_TAB_COUNT {
            for tab in 0..PAUSE_TAB_COUNT {
                let x = dashboard_tab_x(panel_x, panel_w, active, tab);
                assert!(x >= 0.0, "tab {tab} with active {active} starts at {x}");
                assert!(
                    x + 45.0 <= 512.0,
                    "tab {tab} with active {active} ends at {}",
                    x + 45.0
                );
            }
        }
    }

    #[test]
    fn pause_content_stays_inside_the_dashboard_panel() {
        let (panel_x, panel_y, panel_w, panel_h) = pause_panel_bounds(512.0, 288.0);
        let (content_x, content_y, content_w, content_h) =
            pause_content_bounds(panel_x, panel_y, panel_w, panel_h);
        assert!(content_x >= panel_x);
        assert!(content_y >= panel_y);
        assert!(content_x + content_w <= panel_x + panel_w);
        assert!(content_y + content_h <= panel_y + panel_h);
        assert!(content_w > 0.0 && content_h > 0.0);
    }
}
