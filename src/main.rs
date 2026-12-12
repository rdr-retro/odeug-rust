use std::fs;
use std::path::{Path, PathBuf};

use glam::Vec3;

use glfw::{Key, MouseButton};
use odeug_rust::{
    camera::Camera,
    client_settings::{ClientSettings, CloudQuality, GuiScaleMode, MAX_FOV_DEGREES, MIN_FOV_DEGREES},
    controls::{Controls, InputConfig},
    engine::Engine,
    generation_config::{SpawnPoint, WorldType, resolve_world_seed},
    music::MusicManager,
    player::Player,
    sfx::SfxManager,
    ui::{
        PAUSE_TAB_BUTTON_BASE, PAUSE_TAB_COUNT, RESOLUTION_PRESETS, UiRenderer, UiScreen,
        UiSettings, set_gui_scale_mode,
    },
    world::{
        atmosphere::AtmosphereManager,
        block::{BlockId},
        browser::{remove_world_files, scan_worlds},
        cloud_renderer::CloudRenderer,
        metadata::WorldMetadata,
        landmass::LandmassTerrain,
        sky_renderer::{CelestialRenderer, SkyRenderer},
        texture_atlas::TextureAtlas,
        voxel_world::VoxelWorld,
    },
};

const MIN_FOV: f32 = MIN_FOV_DEGREES;
const MAX_FOV: f32 = MAX_FOV_DEGREES;
/// Intervalo mÃ­nimo entre estampados consecutivos del pincel mientras se
/// mantiene pulsado un botÃ³n, para que el trazo sea continuo sin acumular
/// altura a 60 Hz.
const SCULPT_STROKE_INTERVAL_SECONDS: f64 = 0.12;
const INPUT_PAGE_COUNT: usize = 6;
const INPUT_PAGE_CAPTIONS: [&str; INPUT_PAGE_COUNT] = [
    "Mouse & Camera",
    "Movement",
    "Actions",
    "Gamepad",
    "Menu",
    "Menu & System",
];

fn data_directory() -> PathBuf {
    std::env::var("ODEUG_DATA_DIR")
        .ok()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn client_settings_path() -> PathBuf {
    data_directory().join("client.properties")
}

fn input_config_path() -> PathBuf {
    data_directory().join("input.json")
}

fn worlds_directory() -> PathBuf {
    data_directory().join("worlds")
}

fn save_client_settings(
    path: &Path,
    fov_degrees: f32,
    cloud_quality: CloudQuality,
    gui_scale: GuiScaleMode,
    music_volume: f32,
    sfx_volume: f32,
    render_distance: i32,
) {
    if let Err(error) = (ClientSettings {
        fov_degrees,
        cloud_quality,
        gui_scale,
        music_volume,
        sfx_volume,
        render_distance,
    })
    .save(path)
    {
        eprintln!(
            "No se pudieron guardar los ajustes de cliente ({}): {error}",
            path.display()
        );
    }
}

fn save_input_config(path: &Path, controls: &Controls) {
    if let Err(error) = controls.config.save(path) {
        eprintln!(
            "No se pudo guardar la configuraciÃ³n de entrada ({}): {error}",
            path.display()
        );
    }
}

/// Guarda el terreno esculpido si hay un mundo cargado.
fn save_terrain_if_needed(
    landmass_terrain: &Option<LandmassTerrain>,
    world_path: &Path,
) {
    if let Some(plane) = landmass_terrain {
        if !world_path.as_os_str().is_empty() {
            let terrain_path = world_path.with_extension("terrain.json");
            if let Err(error) = plane.save_terrain(&terrain_path) {
                eprintln!("No se pudo guardar el terreno: {error}");
            }
        }
    }
}

fn input_page_actions(page: usize) -> [Option<odeug_rust::controls::InputAction>; 4] {
    use odeug_rust::controls::InputAction;
    match page % INPUT_PAGE_COUNT {
        1 => [
            Some(InputAction::MoveForward),
            Some(InputAction::MoveBack),
            Some(InputAction::MoveLeft),
            Some(InputAction::MoveRight),
        ],
        2 => [
            Some(InputAction::Jump),
            Some(InputAction::Sneak),
            Some(InputAction::Sprint),
            Some(InputAction::Use),
        ],
        3 => [Some(InputAction::Place), None, None, None],
        4 => [
            Some(InputAction::Confirm),
            Some(InputAction::Back),
            Some(InputAction::MenuUp),
            Some(InputAction::MenuDown),
        ],
        5 => [
            Some(InputAction::MenuLeft),
            Some(InputAction::MenuRight),
            Some(InputAction::Pause),
            None,
        ],
        _ => [None, None, None, None],
    }
}

fn find_action_for_row(
    _controls: &Controls,
    row_index: usize,
) -> Option<odeug_rust::controls::InputAction> {
    let mut idx = 0;
    for page in 0..INPUT_PAGE_COUNT {
        let actions = input_page_actions(page);
        for action in actions {
            if action.is_some() {
                if idx == row_index {
                    return action;
                }
                idx += 1;
            }
        }
        let settings_rows = match page {
            0 => 4,
            3 => 3,
            5 => 1,
            _ => 0,
        };
        for _ in 0..settings_rows {
            if idx == row_index {
                return None;
            }
            idx += 1;
        }
    }
    None
}

fn handle_input_row_setting(
    controls: &mut Controls,
    player: &mut Player,
    row_index: usize,
    increase: bool,
) {
    let mut idx = 0;
    for page in 0..INPUT_PAGE_COUNT {
        let actions = input_page_actions(page);
        for action in actions {
            if action.is_some() {
                if idx == row_index {
                    return;
                }
                idx += 1;
            }
        }
        match page {
            0 => {
                if idx == row_index {
                    let value = odeug_rust::controls::InputSettings::step_sensitivity(
                        controls.config.settings.mouse_sensitivity,
                        increase,
                    );
                    controls.set_mouse_sensitivity(value);
                    player.set_mouse_sensitivity(value);
                    return;
                }
                idx += 1;
                if idx == row_index {
                    controls.config.settings.camera_sensitivity =
                        odeug_rust::controls::InputSettings::step_sensitivity(
                            controls.config.settings.camera_sensitivity,
                            increase,
                        );
                    return;
                }
                idx += 1;
                if idx == row_index {
                    controls.config.settings.invert_x = !controls.config.settings.invert_x;
                    return;
                }
                idx += 1;
                if idx == row_index {
                    controls.config.settings.invert_y = !controls.config.settings.invert_y;
                    return;
                }
                idx += 1;
            }
            3 => {
                if idx == row_index {
                    controls.config.settings.deadzone =
                        odeug_rust::controls::InputSettings::step_deadzone(
                            controls.config.settings.deadzone,
                            increase,
                        );
                    return;
                }
                idx += 1;
                if idx == row_index {
                    controls.config.settings.trigger_threshold =
                        odeug_rust::controls::InputSettings::step_trigger_threshold(
                            controls.config.settings.trigger_threshold,
                            increase,
                        );
                    return;
                }
                idx += 1;
                if idx == row_index {
                    use odeug_rust::controls::GamepadFamily;
                    controls.config.settings.layout_override =
                        match controls.config.settings.layout_override {
                            None => Some(GamepadFamily::Xbox),
                            Some(GamepadFamily::Xbox) => Some(GamepadFamily::PlayStation),
                            Some(GamepadFamily::PlayStation) => Some(GamepadFamily::Nintendo),
                            Some(GamepadFamily::Nintendo) => Some(GamepadFamily::Generic),
                            Some(GamepadFamily::Generic) => None,
                        };
                    return;
                }
                idx += 1;
            }
            5 => {
                if idx == row_index {
                    controls.config = InputConfig::default();
                    player.set_mouse_sensitivity(controls.config.settings.mouse_sensitivity);
                    return;
                }
                idx += 1;
            }
            _ => {}
        }
    }
}

fn input_page_rows(controls: &Controls, page: usize) -> [odeug_rust::ui::InputRow; 4] {
    let settings = controls.config.settings;
    let device = controls.active_device;
    let binding = |action: odeug_rust::controls::InputAction| odeug_rust::ui::InputRow {
        label: action.label(),
        value: odeug_rust::ui::InputRowValue::Text(
            controls.config.bindings.primary_label(action, device),
        ),
    };
    let number = |label: &'static str, value: f32| odeug_rust::ui::InputRow {
        label,
        value: odeug_rust::ui::InputRowValue::Number(value),
    };
    let toggle = |label: &'static str, value: bool| odeug_rust::ui::InputRow {
        label,
        value: odeug_rust::ui::InputRowValue::Toggle(value),
    };
    let text = |label: &'static str, value: &'static str| odeug_rust::ui::InputRow {
        label,
        value: odeug_rust::ui::InputRowValue::Text(value),
    };
    match page % INPUT_PAGE_COUNT {
        0 => [
            number("Mouse Sensitivity", settings.mouse_sensitivity),
            number("Camera Sensitivity", settings.camera_sensitivity),
            toggle("Invert X", settings.invert_x),
            toggle("Invert Y", settings.invert_y),
        ],
        1 => [
            binding(odeug_rust::controls::InputAction::MoveForward),
            binding(odeug_rust::controls::InputAction::MoveBack),
            binding(odeug_rust::controls::InputAction::MoveLeft),
            binding(odeug_rust::controls::InputAction::MoveRight),
        ],
        2 => [
            binding(odeug_rust::controls::InputAction::Jump),
            binding(odeug_rust::controls::InputAction::Sneak),
            binding(odeug_rust::controls::InputAction::Sprint),
            binding(odeug_rust::controls::InputAction::Use),
        ],
        3 => [
            binding(odeug_rust::controls::InputAction::Place),
            number("Deadzone", settings.deadzone),
            number("Trigger Threshold", settings.trigger_threshold),
            text("Layout", layout_label(settings.layout_override)),
        ],
        4 => [
            binding(odeug_rust::controls::InputAction::Confirm),
            binding(odeug_rust::controls::InputAction::Back),
            binding(odeug_rust::controls::InputAction::MenuUp),
            binding(odeug_rust::controls::InputAction::MenuDown),
        ],
        _ => [
            binding(odeug_rust::controls::InputAction::MenuLeft),
            binding(odeug_rust::controls::InputAction::MenuRight),
            binding(odeug_rust::controls::InputAction::Pause),
            text("Restore Defaults", "Click"),
        ],
    }
}

fn layout_label(layout: Option<odeug_rust::controls::GamepadFamily>) -> &'static str {
    match layout {
        None => "Auto",
        Some(odeug_rust::controls::GamepadFamily::Xbox) => "Xbox",
        Some(odeug_rust::controls::GamepadFamily::PlayStation) => "PlayStation",
        Some(odeug_rust::controls::GamepadFamily::Nintendo) => "Nintendo",
        Some(odeug_rust::controls::GamepadFamily::Generic) => "Generic",
    }
}

fn input_page_caption(page: usize) -> &'static str {
    INPUT_PAGE_CAPTIONS[page % INPUT_PAGE_COUNT]
}

fn pause_tab_for_button(screen: UiScreen, button: usize) -> Option<usize> {
    let dashboard = matches!(
        screen,
        UiScreen::PauseMenu | UiScreen::Options | UiScreen::VideoOptions | UiScreen::InputOptions
    );
    let tab = button.checked_sub(PAUSE_TAB_BUTTON_BASE)?;
    (dashboard && tab < PAUSE_TAB_COUNT).then_some(tab)
}

fn dashboard_screen_for_tab(tab: usize, options_return: UiScreen) -> Option<UiScreen> {
    match tab {
        0 => Some(if options_return == UiScreen::PauseMenu {
            UiScreen::PauseMenu
        } else {
            UiScreen::MainMenu
        }),
        1 => Some(UiScreen::Options),
        2 => Some(UiScreen::VideoOptions),
        3 => Some(UiScreen::InputOptions),
        _ => None,
    }
}

fn input_config_button(screen: UiScreen, focus: usize) -> usize {
    if screen == UiScreen::InputOptions {
        PAUSE_TAB_BUTTON_BASE + focus
    } else {
        focus
    }
}

fn nearest_resolution_index(width: i32, height: i32) -> usize {
    RESOLUTION_PRESETS
        .iter()
        .enumerate()
        .min_by_key(|(_, (w, h))| (w - width).abs() + (h - height).abs())
        .map(|(i, _)| i)
        .unwrap_or(0)
}

fn cycled_resolution(current: usize, decrease: bool) -> usize {
    if decrease {
        (current + RESOLUTION_PRESETS.len() - 1) % RESOLUTION_PRESETS.len()
    } else {
        (current + 1) % RESOLUTION_PRESETS.len()
    }
}

fn player_camera(player: &Player, partial: f32, fov_degrees: f32) -> Camera {
    if player.third_person_view() == 0 {
        return player.camera_interpolated_with_fov(partial, fov_degrees);
    }

    const EYE_HEIGHT: f32 = 1.62;
    const CROUCH_OFFSET: f32 = 0.2;
    let feet = player.render_position(partial);
    let eye = feet
        + Vec3::new(
            0.0,
            EYE_HEIGHT
                - if player.is_sneaking() {
                    CROUCH_OFFSET
                } else {
                    0.0
                },
            0.0,
        );
    let forward = player.forward_vector();
    let backwards = player.third_person_view() == 1;
    let distance = 4.0_f32;
    // Sin voxeles: no hay raycast contra el mundo para third-person.
    let camera_position = if backwards {
        eye - forward * distance
    } else {
        eye + forward * distance
    };
    let yaw = if backwards {
        player.yaw_degrees()
    } else {
        player.yaw_degrees() + 180.0
    };
    let pitch = if backwards {
        player.pitch_degrees()
    } else {
        -player.pitch_degrees()
    };
    Camera::with_fov_degrees(camera_position, yaw, pitch, fov_degrees)
}

/// Abre la web del proyecto en el navegador predeterminado del sistema.
///
/// Se usa desde el botón "Website" del menú principal. El comando se lanza en
/// segundo plano para no bloquear el bucle del juego ni cerrar la ventana si
/// falla; cualquier error se registra en `stderr`.
fn open_website(url: &str) {
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();

    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(url).spawn();

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open").arg(url).spawn();

    if let Err(error) = result {
        eprintln!("No se pudo abrir la web {url}: {error}");
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut engine = Engine::new("odeug", 1280, 720)?;
    engine.set_vsync(true);

    let settings_path = client_settings_path();
    let input_settings_path = input_config_path();
    let client_settings = ClientSettings::load(&settings_path);
    let music_volume = client_settings.music_volume;
    let sfx_volume = client_settings.sfx_volume;
    let mut music_manager = MusicManager::new(music_volume);
    let mut sfx_manager = SfxManager::new(sfx_volume);
    let mut controls = Controls::new(InputConfig::load(&input_settings_path));
    let atlas = TextureAtlas::load()?;
    let sky_renderer = SkyRenderer::new()?;
    let celestial_renderer = CelestialRenderer::new()?;
    let mut cloud_renderer = CloudRenderer::new(sky_renderer.resources(), client_settings.cloud_quality)?;
    let mut input = odeug_rust::input::InputState::default();
    let mut player = Player::default();
    player.set_mouse_sensitivity(controls.mouse_sensitivity());
    let empty_world = VoxelWorld::empty();
    let mut ui = UiRenderer::new(&atlas)?;
    let mut screen = UiScreen::Splash;
    let splash_started = engine.time_seconds();
    let mut pause_close_started: Option<f64> = None;
    let mut pause_close_target = UiScreen::Playing;
    let mut pause_open_started: Option<f64> = None;
    let mut menu_focus: Option<usize> = None;
    let mut options_return = UiScreen::MainMenu;
    let mut world_name = String::new();
    let mut world_seed = String::new();
    let mut world_type = WorldType::NoBoxel;
    let mut world_field = Some(0_usize);
    let mut world_entries = scan_worlds(&worlds_directory());
    let mut selected_world_index = (!world_entries.is_empty()).then_some(0_usize);
    let mut vsync_enabled = true;
    let (initial_width, initial_height) = engine.window_size();
    let mut resolution = nearest_resolution_index(initial_width, initial_height);
    let mut cursor_captured = false;
    let mut tick_accumulator = 0.0_f64;
    const MS_PER_TICK: f64 = 0.05; // 20 Hz
    let mut landmass_terrain: Option<LandmassTerrain> = None;
    let mut selected_slot: usize = 0;
    let inventory: [BlockId; 9] = [
        BlockId::Grass,
        BlockId::Dirt,
        BlockId::Stone,
        BlockId::Wood,
        BlockId::Leaves,
        BlockId::Sand,
        BlockId::Gravel,
        BlockId::Snow,
        BlockId::Air,
    ];
    // Marcas temporales del Ãºltimo estampado de cada pincel para repetir la
    // modificaciÃ³n mientras se mantiene pulsado el botÃ³n, como un trazo de
    // Blender. Son independientes para que esculpir y cavar no se bloqueen
    // entre sÃ­ si se pulsan ambos botones.
    let mut last_sculpt_time = f64::NEG_INFINITY;
    let mut last_carve_time = f64::NEG_INFINITY;
    let mut fov_degrees = client_settings.fov_degrees;
    let mut time_system = odeug_rust::time::TimeSystem::new(0);
    let mut cloud_quality = client_settings.cloud_quality;
    let mut gui_scale_mode = client_settings.gui_scale;
    let mut render_distance = client_settings.render_distance.clamp(
        odeug_rust::client_settings::MIN_RENDER_DISTANCE,
        odeug_rust::client_settings::MAX_RENDER_DISTANCE,
    );
    let mut input_page: usize = 0;
    let atmosphere_manager = AtmosphereManager::new();
    engine.set_cursor_captured(false);

    let mut _world_path = PathBuf::new();
    let mut _world_metadata =
        WorldMetadata::legacy_default(&worlds_directory().join("demo.odeug"));
    let mut game_scene_loaded = false;
    let mut previous_frame_time = engine.time_seconds();
    let mut last_fps_title_update = previous_frame_time;


    // Vista inclinada (F2): camara fija arriba con angulo de 45 grados, sin
    // controles del jugador; arrastrar con el raton mueve la camara por el plano.
    let mut top_down_mode = false;
    let mut top_down_dragging = false;
    // Altura de la camara en modo top-down. La rueda del raton la cambia para
    // hacer zoom in/out sin afectar los chunks cargados.
    let mut top_down_camera_height: f32 = 24.0;

    while !engine.should_close() {
        let screen_at_frame_start = screen;
        set_gui_scale_mode(gui_scale_mode);
        input.begin_frame();
        for (_, event) in engine.poll_events() {
            input.handle_event(&event);
        }

        let joysticks = engine.poll_joysticks();
        let joystick_events = engine.poll_joystick_events();
        controls.update_gamepads(&joysticks, &joystick_events, &input);
        let was_capturing = controls.capture.is_some();
        if was_capturing {
            if let Some(source) = controls.take_captured_source(&input) {
                if let Some(action) = controls.capture {
                    controls.config.bindings.assign(action, source);
                    controls.capture = None;
                    save_input_config(&input_settings_path, &controls);
                }
            }
        }
        let now = engine.time_seconds();
        let delta_seconds = (now - previous_frame_time).clamp(0.0, 0.25);
        previous_frame_time = now;
        let actions = if was_capturing || controls.capture.is_some() {
            odeug_rust::controls::ActionState::default()
        } else {
            controls.resolve(&input, delta_seconds as f32)
        };
        let captured_this_frame = was_capturing && controls.capture.is_none();
        let pause_toggle = actions.pause
            || (!was_capturing
                && controls.capture.is_none()
                && input.key_just_pressed(Key::Escape));

        let is_in_menu = matches!(
            screen,
            UiScreen::Splash
                | UiScreen::MainMenu
                | UiScreen::Options
                | UiScreen::VideoOptions
                | UiScreen::InputOptions
                | UiScreen::WorldSelect
                | UiScreen::Multiplayer
                | UiScreen::CreateWorld
        );
        music_manager.update(
            is_in_menu,
            screen == UiScreen::Splash,
            std::time::Instant::now(),
        );
        if screen == UiScreen::PauseMenu && (pause_toggle || actions.back) {
            pause_close_started = Some(now);
            pause_close_target = UiScreen::Playing;
            pause_open_started = None;
            time_system.set_paused(false);
        }
        if matches!(
            screen,
            UiScreen::Options | UiScreen::VideoOptions | UiScreen::InputOptions
        ) && (actions.back || pause_toggle)
        {
            screen = match screen {
                UiScreen::Options => options_return,
                UiScreen::VideoOptions | UiScreen::InputOptions => UiScreen::Options,
                _ => unreachable!(),
            };
            pause_open_started = None;
            menu_focus = None;
        }
        if screen == UiScreen::Playing {
            if pause_toggle {
                screen = UiScreen::PauseMenu;
                menu_focus = Some(0);
                engine.set_cursor_captured(false);
                cursor_captured = false;
                time_system.set_paused(true);
                pause_open_started = Some(now);
                pause_close_started = None;
                ui.reset_pause_tabs(now);
            }
            if screen == UiScreen::Playing {
                if input.key_just_pressed(glfw::Key::F5) {
                    player.cycle_third_person_view();
                }
                if input.key_just_pressed(glfw::Key::F1) {
                    if let Some(plane) = landmass_terrain.as_mut() {
                        plane.toggle_wireframe();
                    }
                }
                if input.key_just_pressed(glfw::Key::F2) {
                    top_down_mode = !top_down_mode;
                    top_down_dragging = false;
                    engine.set_cursor_captured(false);
                    cursor_captured = false;
                    // Resetear altura de camara al entrar/salir del modo top-down.
                    top_down_camera_height = 24.0;
                }
                if input.key_just_pressed(glfw::Key::S)
                    && (input.is_key_down(Key::LeftControl) || input.is_key_down(Key::RightControl))
                {
                    if let Some(plane) = landmass_terrain.as_mut() {
                        if !_world_path.as_os_str().is_empty() {
                            let terrain_path = _world_path.with_extension("terrain.json");
                            match plane.save_terrain(&terrain_path) {
                                Ok(()) => {
                                    eprintln!("Terreno guardado en {}", terrain_path.display());
                                }
                                Err(error) => {
                                    eprintln!("No se pudo guardar el terreno: {error}");
                                }
                            }
                        } else {
                            eprintln!("No hay mundo cargado para guardar");
                        }
                    }
                }
                if top_down_mode {
                    // Vista inclinada: la camara queda fija con angulo de 45
                    // grados sobre el terreno. No hay fisicas ni controles
                    // de movimiento del jugador; se mueve arrastrando con el
                    // boton izquierdo del raton. Se captura el cursor para
                    // usar movimiento relativo y no toparse con los bordes de
                    // la pantalla.
                    if input.mouse_button_just_pressed(MouseButton::Button1) && !top_down_dragging {
                        top_down_dragging = true;
                        engine.set_cursor_captured(true);
                        cursor_captured = true;
                        // Descartar cualquier delta acumulado previo para
                        // evitar saltos al empezar a arrastrar.
                        let _ = input.take_cursor_delta();
                    }
                    if top_down_dragging {
                        if input.is_mouse_button_down(MouseButton::Button1) {
                            // El cursor esta capturado (movimiento relativo), por
                            // lo que engine.cursor_position() no se mueve. Se
                            // usa take_cursor_delta() para obtener el
                            // desplazamiento real del raton entre frames.
                            let (mouse_dx, mouse_dy) = input.take_cursor_delta();
                            let scale = 0.05;
                            let dx = mouse_dy as f32 * scale;
                            let dy = -mouse_dx as f32 * scale;
                            let p = player.position();
                            player.set_position(Vec3::new(p.x + dx, p.y, p.z + dy));
                        } else {
                            top_down_dragging = false;
                            engine.set_cursor_captured(false);
                            cursor_captured = false;
                        }
                    }
                } else if cursor_captured {
                    player.update_look_with_actions(&actions);
                }
                if !top_down_mode {
                    tick_accumulator += delta_seconds;
                    let mut ticks = 0u32;
                    while tick_accumulator >= MS_PER_TICK && ticks < 5 {
                        tick_accumulator -= MS_PER_TICK;
                        ticks += 1;
                    }
                    for _ in 0..ticks {
                        // Sin voxeles: no hay collisiÃ³n contra bloques. La altura
                        // del plano se ajusta en el render.
                        player.update_physics_with_actions(&actions, MS_PER_TICK as f32, &empty_world);
                        if player.take_step_sound() {
                            sfx_manager.play_step();
                        }
                        if player.take_hurt_sound() {
                            sfx_manager.play_hurt();
                        }
                    }
                    time_system.advance_ticks(ticks as i64);
                }
            }
            for i in 1..=9 {
                let key = match i {
                    1 => Key::Num1,
                    2 => Key::Num2,
                    3 => Key::Num3,
                    4 => Key::Num4,
                    5 => Key::Num5,
                    6 => Key::Num6,
                    7 => Key::Num7,
                    8 => Key::Num8,
                    9 => Key::Num9,
                    _ => Key::Unknown,
                };
                if input.key_just_pressed(key) {
                    selected_slot = i - 1;
                }
            }
        }

        let scroll = input.take_scroll_steps(now);
        if scroll != 0 {
            if top_down_mode && screen == UiScreen::Playing {
                // Zoom in/out infinito en modo top-down: cambiar la altura de
                // la camara sin mover al jugador ni recargar chunks.
                top_down_camera_height = (top_down_camera_height - scroll as f32 * 2.0).max(2.0);
            } else {
                let shift_held =
                    input.is_key_down(Key::LeftShift) || input.is_key_down(Key::RightShift);
                if shift_held && screen == UiScreen::Playing {
                    if let Some(plane) = landmass_terrain.as_mut() {
                        plane.adjust_brush_radius(scroll);
                    }
                } else if screen == UiScreen::Playing {
                    selected_slot = (selected_slot as i32 + scroll).rem_euclid(9) as usize;
                }
            }
        }

        let player_scene_screen = matches!(screen, UiScreen::Playing | UiScreen::PauseMenu)
            || (matches!(
                screen,
                UiScreen::Options | UiScreen::VideoOptions | UiScreen::InputOptions
            ) && options_return == UiScreen::PauseMenu);
        if game_scene_loaded && player_scene_screen {
            cloud_renderer.update(delta_seconds as f32, 0.0);
        }

        if screen == UiScreen::Splash {
            if now - splash_started > 2.0 {
                screen = UiScreen::MainMenu;
            }
        }

        if screen == UiScreen::CreateWorld && world_field.is_some() {
            if input.key_just_pressed(Key::Backspace) {
                let target = if world_field == Some(0) {
                    &mut world_name
                } else {
                    &mut world_seed
                };
                target.pop();
            }
            for ch in input.take_chars() {
                let target = if world_field == Some(0) {
                    &mut world_name
                } else {
                    &mut world_seed
                };
                match ch {
                    '\u{8}' | '\u{7f}' => {
                        target.pop();
                    }
                    '\r' | '\n' => {}
                    c if c.is_control() => {}
                    c => target.push(c),
                }
            }
            if input.key_just_pressed(Key::Tab) {
                world_field = match world_field {
                    Some(0) => Some(1),
                    _ => Some(0),
                };
            }
        }

        if screen == UiScreen::Loading {
            if let Some(path) = _world_path
                .clone()
                .into_os_string()
                .into_string()
                .ok()
                .and_then(|s| {
                    if s.is_empty() {
                        None
                    } else {
                        Some(PathBuf::from(s))
                    }
                })
            {
                let metadata = WorldMetadata::load_or_legacy(&path);
                _world_metadata = metadata;
                _world_path = path.clone();
                match LandmassTerrain::new() {
                    Ok(plane) => landmass_terrain = Some(plane),
                    Err(error) => {
                        eprintln!("No se pudo crear el terreno: {error}");
                    }
                }
                let spawn = _world_metadata.spawn;
                if let Some(plane) = landmass_terrain.as_mut() {
                    let flat = _world_metadata.world_type == WorldType::Flat;
                    plane.set_flat(flat);
                    plane.set_world_seed(_world_metadata.seed);
                    // Cargar primero el terreno guardado para marcar los chunks
                    // como refinados antes de generar la malla. Si no hay
                    // terreno guardado (o el archivo esta vacio), los mundos
                    // normales generan relieve procedural; los planos quedan
                    // como una superficie de cesped sin relieve.
                    let terrain_path = path.with_extension("terrain.json");
                    let has_saved_terrain = match fs::read_to_string(&terrain_path) {
                        Ok(text) => !text.trim().is_empty() && text.trim() != "[]",
                        Err(_) => false,
                    };
                    if has_saved_terrain {
                        if let Err(error) = plane.load_terrain(&terrain_path) {
                            eprintln!("No se pudo cargar el terreno: {error}");
                        }
                    } else if !flat {
                        let _ = fs::remove_file(&terrain_path);
                        plane.generate_procedural(
                            _world_metadata.seed,
                            8.0,
                            spawn.x,
                            spawn.z,
                        );
                    }
                    plane.set_render_distance(render_distance);
                    plane.update_streaming(Vec3::new(spawn.x, spawn.y, spawn.z));
                }
                player.set_position(Vec3::new(spawn.x, spawn.y, spawn.z));
                controls.cancel_capture();
                time_system.set_paused(false);
                screen = UiScreen::Playing;
                engine.set_cursor_captured(true);
                cursor_captured = true;
                game_scene_loaded = true;
            } else {
                screen = UiScreen::WorldSelect;
            }
        }

        let input_rows = input_page_rows(&controls, input_page);
        let input_row_count = input_rows.len();
        let button_count = match screen {
            UiScreen::Splash => 0,
            UiScreen::MainMenu => 5,
            UiScreen::PauseMenu => 3,
            UiScreen::WorldSelect => 5,
            UiScreen::Multiplayer => 5,
            UiScreen::CreateWorld => 5,
            UiScreen::Options => 3,
            UiScreen::VideoOptions => 5,
            UiScreen::InputOptions => input_row_count + 2,
            UiScreen::Playing => 0,
            UiScreen::BlockMenu => 0,
            UiScreen::Loading => 0,
        };
        if button_count > 0 {
            if let Some(focus) = menu_focus {
                menu_focus = Some(focus.min(button_count - 1));
            }
        } else {
            menu_focus = None;
        }
        if button_count > 0 && !was_capturing {
            if actions.menu_up {
                menu_focus = Some((menu_focus.unwrap_or(0) + button_count - 1) % button_count);
            }
            if actions.menu_down {
                menu_focus = Some((menu_focus.unwrap_or(button_count - 1) + 1) % button_count);
            }
        }
        if screen == UiScreen::InputOptions && !was_capturing {
            if actions.menu_left {
                input_page = (input_page + INPUT_PAGE_COUNT - 1) % INPUT_PAGE_COUNT;
                menu_focus = Some(0);
            }
            if actions.menu_right {
                input_page = (input_page + 1) % INPUT_PAGE_COUNT;
                menu_focus = Some(0);
            }
        }
        let (fb_w, fb_h) = engine.framebuffer_size();
        let (win_w, win_h) = engine.window_size();
        let cursor = engine.cursor_position();
        let cursor_fb = (
            cursor.0 * fb_w as f64 / win_w.max(1) as f64,
            cursor.1 * fb_h as f64 / win_h.max(1) as f64,
        );
        let pressed_menu_button =
            if !captured_this_frame && screen != UiScreen::Playing && pause_close_started.is_none()
            {
                if input.mouse_button_just_pressed(MouseButton::Button1) {
                    ui.clicked_button(
                        screen,
                        fb_w,
                        fb_h,
                        cursor_fb,
                        options_return == UiScreen::PauseMenu,
                        input_row_count,
                    )
                } else if actions.confirm && button_count > 0 {
                    let focus = menu_focus.unwrap_or(0).min(button_count - 1);
                    Some(input_config_button(screen, focus))
                } else {
                    None
                }
            } else {
                None
            };

        let screen_before_menu_click = screen;
        if let Some(button) = pressed_menu_button {
            if std::env::var_os("ODEUG_DEBUG_UI").is_some() {
                eprintln!(
                    "MENU_CLICK screen={screen:?} button={button} page={input_page} focus={menu_focus:?}"
                );
            }
            sfx_manager.play_button();
            if screen == UiScreen::InputOptions && button >= PAUSE_TAB_BUTTON_BASE {
                menu_focus = Some(button - PAUSE_TAB_BUTTON_BASE);
            } else if button < button_count {
                menu_focus = Some(button);
            }
            if let Some(tab) = pause_tab_for_button(screen, button) {
                if screen == UiScreen::PauseMenu {
                    options_return = UiScreen::PauseMenu;
                }
                if let Some(target) = dashboard_screen_for_tab(tab, options_return) {
                    if target != screen {
                        screen = target;
                        menu_focus = None;
                    }
                }
            } else {
                match screen {
                    UiScreen::MainMenu => match button {
                        0 => screen = UiScreen::WorldSelect,
                        1 => screen = UiScreen::Multiplayer,
                        2 => open_website("https://github.com/rdr-retro/odeug-releases"),
                        3 => {
                            options_return = UiScreen::MainMenu;
                            ui.reset_pause_tabs(now);
                            pause_open_started = Some(now);
                            pause_close_started = None;
                            screen = UiScreen::Options;
                        }
                        4 => engine.request_close(),
                        _ => {}
                    },
                    UiScreen::PauseMenu => match button {
                        0 => {
                            pause_close_started = Some(now);
                            pause_close_target = UiScreen::Playing;
                        }
                        1 => {
                            options_return = UiScreen::PauseMenu;
                            screen = UiScreen::Options;
                        }
                        2 => {
                            save_client_settings(
                                &settings_path,
                                fov_degrees,
                                cloud_quality,
                                gui_scale_mode,
                                music_volume,
                                sfx_volume,
                                render_distance,
                            );
                            pause_close_started = Some(now);
                            pause_close_target = UiScreen::MainMenu;
                        }
                        _ => {}
                    },
                    UiScreen::Options => match button {
                        0 => {
                            if cursor_fb.0 < fb_w as f64 * 0.5 {
                                fov_degrees = (fov_degrees - 1.0).clamp(MIN_FOV, MAX_FOV);
                            } else {
                                fov_degrees = (fov_degrees + 1.0).clamp(MIN_FOV, MAX_FOV);
                            }
                            save_client_settings(
                                &settings_path,
                                fov_degrees,
                                cloud_quality,
                                gui_scale_mode,
                                music_volume,
                                sfx_volume,
                                render_distance,
                            );
                        }
                        1 => {
                            gui_scale_mode = gui_scale_mode.next();
                            save_client_settings(
                                &settings_path,
                                fov_degrees,
                                cloud_quality,
                                gui_scale_mode,
                                music_volume,
                                sfx_volume,
                                render_distance,
                            );
                        }
                        2 => screen = options_return,
                        13 => screen = UiScreen::VideoOptions,
                        _ => {}
                    },
                    UiScreen::VideoOptions => match button {
                        0 => {
                            vsync_enabled = !vsync_enabled;
                            engine.set_vsync(vsync_enabled);
                        }
                        1 => {
                            resolution =
                                cycled_resolution(resolution, cursor_fb.0 < fb_w as f64 * 0.5);
                            let (width, height) = RESOLUTION_PRESETS[resolution];
                            engine.set_window_size(width, height);
                        }
                        2 => {
                            cloud_quality = cloud_quality.next();
                            cloud_renderer = CloudRenderer::new(sky_renderer.resources(), cloud_quality)?;
                            save_client_settings(
                                &settings_path,
                                fov_degrees,
                                cloud_quality,
                                gui_scale_mode,
                                music_volume,
                                sfx_volume,
                                render_distance,
                            );
                        }
                        3 => {
                            use odeug_rust::client_settings::{
                                MAX_RENDER_DISTANCE, MIN_RENDER_DISTANCE,
                            };
                            if cursor_fb.0 >= fb_w as f64 * 0.5 {
                                render_distance = (render_distance + 1).min(MAX_RENDER_DISTANCE);
                            } else {
                                render_distance = (render_distance - 1).max(MIN_RENDER_DISTANCE);
                            }
                            save_client_settings(
                                &settings_path,
                                fov_degrees,
                                cloud_quality,
                                gui_scale_mode,
                                music_volume,
                                sfx_volume,
                                render_distance,
                            );
                        }
                        4 => screen = UiScreen::Options,
                        _ => {}
                    },
                    UiScreen::InputOptions => {
                        let mut changed = false;
                        let increase = cursor_fb.0 >= fb_w as f64 * 0.5;
                        if button == PAUSE_TAB_BUTTON_BASE {
                            input_page = if increase {
                                (input_page + 1) % INPUT_PAGE_COUNT
                            } else {
                                (input_page + INPUT_PAGE_COUNT - 1) % INPUT_PAGE_COUNT
                            };
                            menu_focus = Some(0);
                        } else if button > PAUSE_TAB_BUTTON_BASE {
                            let item = button - PAUSE_TAB_BUTTON_BASE;
                            if item == input_row_count + 1 {
                                screen = if options_return == UiScreen::PauseMenu {
                                    UiScreen::PauseMenu
                                } else {
                                    UiScreen::MainMenu
                                };
                                menu_focus = None;
                            } else if item >= 1 && item <= input_row_count {
                                let row_index = input_page * input_row_count + (item - 1);
                                if let Some(action) = find_action_for_row(&controls, row_index) {
                                    controls.begin_capture(action);
                                } else {
                                    handle_input_row_setting(
                                        &mut controls,
                                        &mut player,
                                        row_index,
                                        increase,
                                    );
                                    changed = true;
                                }
                            }
                        }
                        if changed {
                            save_input_config(&input_settings_path, &controls);
                        }
                    }
                    UiScreen::WorldSelect | UiScreen::Multiplayer => match button {
                        0 => {
                            if let Some(index) = selected_world_index {
                                let entry = &world_entries[index];
                                _world_path = entry.path.clone();
                                screen = UiScreen::Loading;
                            }
                        }
                        1 => screen = UiScreen::CreateWorld,
                        2 => {
                            if let Some(index) = selected_world_index {
                                let entry = &world_entries[index];
                                world_name = entry.display_name.clone();
                                screen = UiScreen::CreateWorld;
                            }
                        }
                        3 => {
                            if let Some(index) = selected_world_index {
                                let entry = &world_entries[index];
                                if let Err(e) = remove_world_files(&entry.path) {
                                    eprintln!("Error deleting world: {e}");
                                } else {
                                    world_entries = scan_worlds(&worlds_directory());
                                    selected_world_index =
                                        (!world_entries.is_empty()).then_some(0_usize);
                                }
                            }
                        }
                        4 => screen = UiScreen::MainMenu,
                        _ => {}
                    },
                    UiScreen::CreateWorld => match button {
                        0 => {
                            let name = if world_name.is_empty() {
                                "New World".to_owned()
                            } else {
                                world_name.clone()
                            };
                            world_name = name.clone();
                            let safe_name =
                                odeug_rust::generation_config::LegacyGenLayerConfigPaths::sanitize_world_name(Some(&name));
                            let world_path =
                                worlds_directory().join(&safe_name).with_extension("odeug");

                            let random_seed = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_nanos() as i64;
                            let seed = resolve_world_seed(&world_seed, random_seed);

                            // El terreno se construye en la pantalla Loading,
                            // que lee este sidecar recién guardado.
                            landmass_terrain = None;
                            let spawn = SpawnPoint::new(8.5, 1.0, 8.5);
                            let metadata = WorldMetadata::new(
                                name,
                                seed,
                                world_type,
                                world_type.default_generator_id(),
                                String::new(),
                                spawn,
                            );
                            // Crear el archivo .odeug vacio para que el
                            // selector de mundos lo detecte; el terreno se
                            // genera al entrar en la partida.
                            std::fs::create_dir_all(worlds_directory())
                                .map_err(|e| eprintln!("No se pudo crear worlds/: {e}"))
                                .ok();
                            std::fs::File::create(&world_path)
                                .map_err(|e| eprintln!("No se pudo crear el mundo: {e}"))
                                .ok();
                            // Borrar cualquier terreno guardado anterior para
                            // que el mundo nuevo se genere desde cero.
                            let terrain_path = world_path.with_extension("terrain.json");
                            let _ = std::fs::remove_file(&terrain_path);
                            if let Err(e) = metadata.save(&world_path) {
                                eprintln!("No se pudieron guardar los metadatos: {e}");
                            }
                            _world_metadata = metadata;
                            _world_path = world_path;
                            world_entries = scan_worlds(&worlds_directory());
                            selected_world_index = world_entries
                                .iter()
                                .position(|entry| entry.path == _world_path)
                                .or_else(|| (!world_entries.is_empty()).then_some(0_usize));
                            screen = UiScreen::Loading;
                        }
                        1 => screen = UiScreen::WorldSelect,
                        2 => world_field = Some(0),
                        3 => world_field = Some(1),
                        4 => world_type = world_type.next(),
                        _ => {}
                    },
                    _ => {}
                }
            }
        }
        if screen != screen_before_menu_click {
            menu_focus = None;
        }

        if let Some(target) = Some(pause_close_target) {
            if let Some(started) = pause_close_started {
                if (now - started) > 0.15 {
                    screen = target;
                    pause_close_started = None;
                    pause_open_started = None;
                    pause_close_target = UiScreen::Playing;
                    time_system.set_paused(false);
                    if screen == UiScreen::Playing {
                        engine.set_cursor_captured(true);
                        cursor_captured = true;
                    } else if screen == UiScreen::MainMenu {
                        world_entries = scan_worlds(&worlds_directory());
                        selected_world_index = (!world_entries.is_empty()).then_some(0_usize);
                    }
                }
            }
        }

        if screen != screen_at_frame_start {
            menu_focus = None;
            if std::env::var_os("ODEUG_DEBUG_UI").is_some() {
                eprintln!("SCREEN_CHANGE from={screen_at_frame_start:?} to={screen:?}");
            }
            // Guardar el terreno esculpido al salir del mundo.
            if screen_at_frame_start == UiScreen::Playing {
                save_terrain_if_needed(&landmass_terrain, &_world_path);
            }
        }

        let pause_elapsed = if let Some(started) = pause_close_started {
            (0.18_f64 - (now - started).min(0.18)) as f32
        } else if let Some(started) = pause_open_started {
            (now - started).min(0.25) as f32
        } else if matches!(
            screen,
            UiScreen::PauseMenu
                | UiScreen::Options
                | UiScreen::VideoOptions
                | UiScreen::InputOptions
        ) {
            0.25
        } else {
            0.0
        };
        let pause_overlay_alpha = if let Some(started) = pause_close_started {
            (1.0 - (now - started) / 0.15).clamp(0.0, 1.0) as f32
        } else if let Some(started) = pause_open_started {
            ((now - started) / 0.25).clamp(0.0, 1.0) as f32
        } else if matches!(
            screen,
            UiScreen::PauseMenu
                | UiScreen::Options
                | UiScreen::VideoOptions
                | UiScreen::InputOptions
        ) {
            1.0
        } else {
            1.0
        };

        let aspect = fb_w as f32 / fb_h.max(1) as f32;
        let partial_tick = (tick_accumulator / MS_PER_TICK).clamp(0.0, 1.0) as f32;
        let player_camera = if top_down_mode {
            // Camara con vista inclinada sobre el terreno: no cenital pura,
            // sino con un angulo de 45 grados para ver relieve y profundidad.
            // La altura se controla con la rueda del raton (zoom infinito) y
            // no afecta a los chunks cargados.
            let p = player.position();
            Camera::with_fov_degrees(
                Vec3::new(p.x, top_down_camera_height, p.z),
                0.0,
                45.0,
                fov_degrees,
            )
        } else {
            player_camera(&player, partial_tick, fov_degrees)
        };
        let atmosphere = odeug_rust::world::atmosphere::WorldAtmosphere::from_time_system_with(
            &atmosphere_manager,
            &time_system,
        );

        engine.clear([
            atmosphere.sky_color[0],
            atmosphere.sky_color[1],
            atmosphere.sky_color[2],
            1.0,
        ]);

        let eye_pos: [f32; 3] = player_camera.position().into();
        sky_renderer.render(&player_camera, aspect, &time_system);
        celestial_renderer.render(
            &time_system,
            &player_camera,
            aspect,
            eye_pos,
            player_camera.right().into(),
            player_camera.up().into(),
        );

        if let Some(plane) = landmass_terrain.as_mut() {
            // El terreno es infinito: los chunks se generan y liberan alrededor
            // del jugador antes de dibujar.
            plane.set_render_distance(render_distance);
            plane.update_streaming(player.position());

            let view_proj = player_camera.view_projection(aspect);
            plane.render(&view_proj);

            if screen == UiScreen::Playing && cursor_captured && !top_down_mode {
                let (ray_origin, ray_direction) = player_camera.crosshair_ray(aspect);
                if let Some(hit) = plane.raycast(ray_origin, ray_direction) {
                    plane.set_cursor(Some(hit));

                    // Clic derecho: esculpir una cÃºpula esfÃ©rica. Mientras se
                    // mantiene pulsado se repite el estampado con un pequeÃ±o
                    // intervalo para que el trazo se sienta continuo.
                    let stroke = actions.place_just
                        || (actions.place_action
                            && now - last_sculpt_time >= SCULPT_STROKE_INTERVAL_SECONDS);
                    if stroke {
                        plane.sculpt(hit);
                        last_sculpt_time = now;
                    }
                    // Clic izquierdo: cavar con el mismo pincel. Igual que al
                    // esculpir, se repite mientras el botÃ³n siga pulsado.
                    let carve = actions.use_just
                        || (actions.use_action
                            && now - last_carve_time >= SCULPT_STROKE_INTERVAL_SECONDS);
                    if carve {
                        plane.carve(hit);
                        last_carve_time = now;
                    }
                } else {
                    plane.set_cursor(None);
                }
                plane.render_cursor(&view_proj);

                // Ajusta al jugador a la altura de soporte del terrain bajo sus
                // pies. Solo desciende a una cueva si ya está por debajo de la
                // superficie, evitando hundirse al caminar sobre una excavación.
                let p = player.position();
                player.snap_to_plane(plane.ground_height_at(p.x as f32, p.y as f32, p.z as f32));
            } else {
                plane.set_cursor(None);
            }
        }

        if cloud_quality.is_enabled() {
            cloud_renderer.render(
                &player_camera,
                aspect,
                atmosphere.cloud_color,
                atmosphere.rain_strength,
                &time_system,
            );
        }

        let visible_rows = input_page_rows(&controls, input_page).to_vec();
        let world_rows: Vec<(String, String)> =
            if matches!(screen, UiScreen::WorldSelect | UiScreen::Multiplayer) {
                world_entries
                    .iter()
                    .map(|e| (e.display_name.clone(), e.details_line()))
                    .collect()
            } else {
                Vec::new()
            };

        ui.render(
            screen,
            fb_w,
            fb_h,
            cursor_fb,
            selected_slot,
            &inventory,
            UiSettings {
                vsync: vsync_enabled,
                resolution,
                sensitivity: player.mouse_sensitivity(),
                fov_degrees,
                cloud_quality,
                gui_scale: gui_scale_mode.to_scale_value(),
                input_page,
                input_page_count: INPUT_PAGE_COUNT,
                input_page_caption: input_page_caption(input_page),
                input_rows: visible_rows,
                input_device: controls.active_device.label(),
                input_capturing: controls.capture.map(|a| a.label()),
                top_down_mode,
                render_distance,
            },
            menu_focus,
            options_return == UiScreen::PauseMenu,
            &world_name,
            &world_seed,
            world_type,
            world_field,
            &world_rows,
            selected_world_index,
            now,
            pause_elapsed,
            pause_overlay_alpha,
        );

        engine.present();
        if now - last_fps_title_update >= 0.25 {
            let fps = engine.frames_per_second();
            let window_title = format!("odeug | FPS: {fps}");
            engine.set_title(&window_title);
            last_fps_title_update = now;
        }

        save_client_settings(
            &settings_path,
            fov_degrees,
            cloud_quality,
            gui_scale_mode,
            music_volume,
            sfx_volume,
            render_distance,
        );
    }
    // Guardar el terreno esculpido al cerrar el juego si hay un mundo cargado.
    save_terrain_if_needed(&landmass_terrain, &_world_path);
    Ok(())
}
