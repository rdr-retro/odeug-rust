use std::ffi::{CStr, c_void};
use std::ptr;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use glfw::{
    Action, Context, CursorMode, Glfw, GlfwReceiver, PWindow, SwapInterval, WindowHint, WindowMode,
};
pub use glfw::{
    GamepadAxis, GamepadButton, GamepadState, JoystickEvent, JoystickId, Key, MouseButton,
    WindowEvent,
};

/// Estado de un joystick o mando en un instante del sondeo.
///
/// Incluye tanto la lectura genérica de GLFW (`buttons`, `axes`, `hats`) como la
/// lectura normalizada por el *gamepad mapping* de GLFW (`gamepad`). El primer
/// conjunto permite usar mandos y dispositivos HID que GLFW no reconoce como
/// gamepad; el segundo evita tener que interpretar índices en los modelos con
/// mapping oficial (Xbox, DualShock/DualSense, Switch Pro, etc.).
#[derive(Clone, Debug)]
pub struct JoystickSnapshot {
    /// Ranura GLFW (`Joystick1`..`Joystick16`) donde está conectado el dispositivo.
    pub id: JoystickId,
    /// Nombre reportado por el sistema operativo.
    pub name: String,
    /// GUID estable del dispositivo, si el backend lo proporciona.
    pub guid: Option<String>,
    /// `true` si GLFW dispone de un mapping de gamepad para este GUID.
    pub is_gamepad: bool,
    /// Nombre del mapping de gamepad; puede diferir del nombre del joystick.
    pub gamepad_name: Option<String>,
    /// Botones crudos del joystick, ya normalizados a `bool`.
    pub buttons: Vec<bool>,
    /// Ejes crudos del joystick en el rango que reporte el sistema.
    pub axes: Vec<f32>,
    /// Hats crudos; cada byte es la máscara de GLFW (`GLFW_HAT_*`).
    pub hats: Vec<u8>,
    /// Estado normalizado por GLFW cuando el dispositivo es un gamepad.
    pub gamepad: Option<GamepadState>,
}

/// Capa de ventana, entrada, reloj y OpenGL básico del motor de Odeug.
///
/// `Engine` posee la ventana GLFW y su contexto OpenGL. También carga los
/// punteros de funciones OpenGL que utiliza el crate `gl`. Mantén vivo el motor
/// mientras haya recursos GPU y destruye esos recursos antes que el motor.
///
/// El motor no posee el estado del juego, los assets, el renderer ni el bucle de
/// aplicación. Esos sistemas se componen alrededor de esta capa de plataforma.
/// GLFW y OpenGL deben usarse en el hilo donde se creó el contexto.
pub struct Engine {
    // GLFW exige destruir las ventanas antes de llamar a glfwTerminate.
    window: PWindow,
    events: GlfwReceiver<(f64, WindowEvent)>,
    glfw: Glfw,
    last_frame: Instant,
    fps_window_start: Instant,
    fps_frames: u32,
    frames_per_second: u32,
    windowed_rect: Option<(i32, i32, i32, i32)>,
    joystick_events: Arc<Mutex<Vec<(JoystickId, JoystickEvent)>>>,
}

impl Engine {
    /// Crea una ventana e inicializa la capa de plataforma OpenGL.
    ///
    /// Solicita un contexto OpenGL Core 3.3, compatibilidad forward y MSAA 4x.
    /// Centra la ventana en el monitor principal, activa depth test, face
    /// culling, blending y MSAA, comienza con VSync y ajusta el viewport
    /// al tamaño inicial del framebuffer. Habilita eventos de teclado, botones
    /// y rueda del ratón, texto, cursor, foco, refresco y tamaño del framebuffer.
    ///
    /// # Errores
    ///
    /// Devuelve un error si GLFW no puede inicializarse o crear la ventana.
    pub fn new(title: &str, width: u32, height: u32) -> Result<Self, String> {
        // Mantiene los hats de mandos antiguos como botones además de exponerlos
        // por `get_hats`, igual que el resto de GLFW para compatibilidad.
        glfw::init_hint(glfw::InitHint::JoystickHatButtons(true));
        let mut glfw = glfw::init(glfw::fail_on_errors)
            .map_err(|error| format!("No se pudo inicializar GLFW: {error}"))?;

        // El callback de GLFW es global y usa un `FnMut` local al hilo. Se
        // reenvía a una cola compartida para que el bucle de juego pueda
        // procesar conexiones y desconexiones sin bloquearse en el callback.
        let joystick_events: Arc<Mutex<Vec<(JoystickId, JoystickEvent)>>> =
            Arc::new(Mutex::new(Vec::new()));
        {
            let sink = Arc::clone(&joystick_events);
            glfw.set_joystick_callback(move |id, event| {
                if let Ok(mut events) = sink.lock() {
                    events.push((id, event));
                }
            });
        }

        glfw.window_hint(WindowHint::ContextVersion(3, 3));
        glfw.window_hint(WindowHint::OpenGlProfile(glfw::OpenGlProfileHint::Core));
        glfw.window_hint(WindowHint::OpenGlForwardCompat(true));
        glfw.window_hint(WindowHint::Samples(Some(4)));

        let (mut window, events) = glfw
            .create_window(width, height, title, WindowMode::Windowed)
            .ok_or_else(|| "No se pudo crear la ventana GLFW".to_owned())?;

        window.make_current();
        window.set_key_polling(true);
        window.set_char_polling(true);
        window.set_mouse_button_polling(true);
        window.set_scroll_polling(true);
        window.set_cursor_pos_polling(true);
        window.set_focus_polling(true);
        window.set_framebuffer_size_polling(true);
        window.set_refresh_polling(true);
        glfw.with_primary_monitor(|_, monitor| {
            if let Some(monitor) = monitor {
                if let Some(mode) = monitor.get_video_mode() {
                    let (monitor_x, monitor_y) = monitor.get_pos();
                    window.set_pos(
                        monitor_x + (mode.width as i32 - width as i32) / 2,
                        monitor_y + (mode.height as i32 - height as i32) / 2,
                    );
                }
            }
        });
        glfw.set_swap_interval(glfw::SwapInterval::Sync(1));

        // GLFW solo puede resolver las funciones OpenGL después de activar el contexto.
        gl::load_with(|name| {
            glfw.get_proc_address_raw(name)
                .map_or(ptr::null(), |function| {
                    function as *const () as *const c_void
                })
        });

        let (framebuffer_width, framebuffer_height) = window.get_framebuffer_size();
        unsafe {
            gl::Viewport(0, 0, framebuffer_width, framebuffer_height);
            gl::Enable(gl::DEPTH_TEST);
            gl::Enable(gl::CULL_FACE);
            gl::Enable(gl::BLEND);
            gl::BlendFunc(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
            gl::Enable(gl::MULTISAMPLE);
        }

        let now = Instant::now();
        Ok(Self {
            window,
            events,
            glfw,
            last_frame: now,
            fps_window_start: now,
            fps_frames: 0,
            frames_per_second: 0,
            windowed_rect: None,
            joystick_events,
        })
    }

    /// Procesa GLFW una vez y devuelve todos los eventos recibidos desde el sondeo anterior.
    ///
    /// Cada tupla contiene el tiempo del evento en segundos y el evento.
    pub fn poll_events(&mut self) -> Vec<(f64, WindowEvent)> {
        self.glfw.poll_events();
        glfw::flush_messages(&self.events).collect()
    }

    /// Devuelve y vacía los eventos de conexión/desconexión de mandos.
    ///
    /// El callback se registra en [`Engine::new`] y acumula los eventos hasta
    /// que el bucle de juego los consume. Cada elemento indica la ranura GLFW y
    /// si el dispositivo se ha conectado o desconectado. Llamar a este método
    /// después de [`Engine::poll_events`] garantiza que la cola incluye los
    /// cambios del frame actual.
    pub fn poll_joystick_events(&mut self) -> Vec<(JoystickId, JoystickEvent)> {
        match self.joystick_events.lock() {
            Ok(mut events) => std::mem::take(&mut *events),
            Err(poisoned) => std::mem::take(&mut *poisoned.into_inner()),
        }
    }

    /// Sondea todas las ranuras de joystick y devuelve las que están conectadas.
    ///
    /// No altera el estado del juego: entrega nombres, GUID, botones, ejes,
    /// hats y, cuando GLFW reconoce el dispositivo como gamepad, el estado
    /// normalizado. `gamepad` es `None` para mandos genéricos sin mapping, que
    /// deben interpretarse con `buttons` y `axes`. El orden coincide con las
    /// ranuras GLFW (`Joystick1` primero).
    pub fn poll_joysticks(&self) -> Vec<JoystickSnapshot> {
        let mut snapshots = Vec::new();
        for raw in 0..=15 {
            let Some(id) = JoystickId::from_i32(raw) else {
                continue;
            };
            let joystick = self.glfw.get_joystick(id);
            if !joystick.is_present() {
                continue;
            }
            let is_gamepad = joystick.is_gamepad();
            let gamepad = is_gamepad.then(|| joystick.get_gamepad_state()).flatten();
            snapshots.push(JoystickSnapshot {
                id,
                name: joystick
                    .get_name()
                    .unwrap_or_else(|| "Unknown joystick".to_owned()),
                guid: joystick.get_guid(),
                is_gamepad,
                gamepad_name: joystick.get_gamepad_name(),
                buttons: joystick
                    .get_buttons()
                    .into_iter()
                    .map(|value| value != 0)
                    .collect(),
                axes: joystick.get_axes(),
                hats: joystick
                    .get_hats()
                    .into_iter()
                    .map(|hat| hat.bits() as u8)
                    .collect(),
                gamepad,
            });
        }
        snapshots
    }

    /// Indica si GLFW ha marcado la ventana para cerrar.
    pub fn should_close(&self) -> bool {
        self.window.should_close()
    }

    /// Marca la ventana para cerrarse después del frame actual.
    pub fn request_close(&mut self) {
        self.window.set_should_close(true);
    }

    /// Ajusta el viewport al tamaño del framebuffer desde el origen `(0, 0)`.
    ///
    /// En pantallas HiDPI, usa las dimensiones del framebuffer y no el tamaño lógico.
    pub fn resize_viewport(&mut self, width: i32, height: i32) {
        self.set_viewport(0, 0, width, height);
    }

    /// Ajusta el viewport OpenGL en píxeles físicos del framebuffer.
    pub fn set_viewport(&mut self, x: i32, y: i32, width: i32, height: i32) {
        unsafe { gl::Viewport(x, y, width, height) };
    }

    /// Indica si `key` sigue pulsada.
    pub fn is_key_down(&self, key: Key) -> bool {
        self.window.get_key(key) == Action::Press
    }

    /// Indica si `button` del ratón sigue pulsado.
    pub fn is_mouse_button_down(&self, button: MouseButton) -> bool {
        self.window.get_mouse_button(button) == Action::Press
    }

    /// Captura y oculta el cursor para controlar una cámara en primera persona.
    ///
    /// Usa `false` al mostrar un menú o devolver el cursor al sistema operativo.
    pub fn set_cursor_captured(&mut self, captured: bool) {
        let mode = if captured {
            CursorMode::Disabled
        } else {
            CursorMode::Normal
        };
        self.window.set_cursor_mode(mode);
    }

    /// Devuelve la posición del cursor relativa a la esquina superior izquierda de la ventana.
    pub fn cursor_position(&self) -> (f64, f64) {
        self.window.get_cursor_pos()
    }

    /// Devuelve el tamaño lógico de la ventana en coordenadas de pantalla.
    pub fn window_size(&self) -> (i32, i32) {
        self.window.get_size()
    }

    /// Devuelve el tamaño del framebuffer en píxeles físicos.
    ///
    /// Puede diferir de [`Self::window_size`] en pantallas HiDPI.
    pub fn framebuffer_size(&self) -> (i32, i32) {
        self.window.get_framebuffer_size()
    }

    /// Solicita un nuevo tamaño lógico de ventana en coordenadas de pantalla.
    pub fn set_window_size(&mut self, width: i32, height: i32) {
        self.window.set_size(width, height);
    }

    /// Indica si la ventana está asociada a un monitor en modo pantalla completa.
    pub fn is_fullscreen(&self) -> bool {
        self.window
            .with_window_mode(|mode| matches!(mode, WindowMode::FullScreen(_)))
    }

    /// Cambia entre ventana y pantalla completa en el monitor principal.
    ///
    /// Al entrar guarda posición y tamaño de ventana; al salir los restaura y
    /// recalcula el viewport con las dimensiones físicas actuales.
    ///
    /// # Errores
    ///
    /// Devuelve un error si no hay monitor principal o no se puede leer su modo.
    pub fn set_fullscreen(&mut self, fullscreen: bool) -> Result<(), String> {
        if self.is_fullscreen() == fullscreen {
            return Ok(());
        }
        if fullscreen {
            let rect = (100, 100, 1280, 720);
            self.windowed_rect = Some(rect);
            let window = &mut self.window;
            self.glfw.with_primary_monitor(|_, monitor| {
                let monitor =
                    monitor.ok_or_else(|| "No hay monitor principal disponible".to_owned())?;
                let mode = monitor
                    .get_video_mode()
                    .ok_or_else(|| "No se pudo consultar la resolución del monitor".to_owned())?;
                window.set_monitor(
                    WindowMode::FullScreen(monitor),
                    0,
                    0,
                    mode.width,
                    mode.height,
                    Some(mode.refresh_rate),
                );
                Ok::<(), String>(())
            })?;
            self.windowed_rect = Some(rect);
        } else {
            let (x, y, width, height) = self.windowed_rect.unwrap_or((100, 100, 1280, 720));
            self.window.set_monitor(
                WindowMode::Windowed,
                x,
                y,
                width.max(1) as u32,
                height.max(1) as u32,
                None,
            );
            self.window.set_size(width.max(1), height.max(1));
        }
        let (width, height) = self.framebuffer_size();
        self.resize_viewport(width, height);
        Ok(())
    }

    /// Invierte el modo de ventana actual.
    pub fn toggle_fullscreen(&mut self) -> Result<(), String> {
        self.set_fullscreen(!self.is_fullscreen())
    }

    /// Actualiza el título de la ventana.
    pub fn set_title(&mut self, title: &str) {
        self.window.set_title(title);
    }

    /// Devuelve el reloj monotónico de GLFW en segundos desde su inicialización.
    pub fn time_seconds(&self) -> f64 {
        self.glfw.get_time()
    }

    /// Devuelve la última medición de FPS completa, actualizada aproximadamente cada segundo.
    pub fn frames_per_second(&self) -> u32 {
        self.frames_per_second
    }

    /// Devuelve los segundos transcurridos desde la llamada anterior, con máximo de 0,1 s.
    ///
    /// El límite evita que una pausa o el depurador avance la simulación de golpe.
    /// Usa un acumulador de paso fijo aparte si necesitas ticks deterministas.
    pub fn delta_seconds(&mut self) -> f32 {
        let now = Instant::now();
        let delta = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;
        delta.min(0.1)
    }

    /// Activa VSync (`true`) o lo desactiva (`false`) para el contexto actual.
    pub fn set_vsync(&mut self, enabled: bool) {
        let interval = if enabled {
            SwapInterval::Sync(1)
        } else {
            SwapInterval::None
        };
        self.glfw.set_swap_interval(interval);
    }

    /// Activa o desactiva depth test.
    pub fn set_depth_test(&mut self, enabled: bool) {
        set_gl_capability(gl::DEPTH_TEST, enabled);
    }

    /// Activa o desactiva el descarte de caras traseras.
    pub fn set_face_culling(&mut self, enabled: bool) {
        set_gl_capability(gl::CULL_FACE, enabled);
    }

    /// Activa blending alfa estándar o desactiva blending.
    pub fn set_alpha_blending(&mut self, enabled: bool) {
        unsafe {
            if enabled {
                gl::Enable(gl::BLEND);
                gl::BlendFunc(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
            } else {
                gl::Disable(gl::BLEND);
            }
        }
    }

    /// Lee una cadena del driver, como `gl::VERSION` o `gl::RENDERER`.
    ///
    /// Devuelve `None` si el driver devuelve un puntero nulo.
    pub fn gl_string(&self, name: u32) -> Option<String> {
        let value = unsafe { gl::GetString(name) };
        if value.is_null() {
            return None;
        }
        Some(
            unsafe { CStr::from_ptr(value.cast()) }
                .to_string_lossy()
                .into_owned(),
        )
    }

    /// Establece el color de limpieza y limpia los buffers de color y profundidad.
    pub fn clear(&mut self, color: [f32; 4]) {
        unsafe {
            gl::ClearColor(color[0], color[1], color[2], color[3]);
            gl::Clear(gl::COLOR_BUFFER_BIT | gl::DEPTH_BUFFER_BIT);
        }
    }

    /// Intercambia los buffers frontal y trasero de la ventana.
    pub fn present(&mut self) {
        self.window.swap_buffers();
        self.fps_frames = self.fps_frames.saturating_add(1);
        let now = Instant::now();
        let elapsed = now.duration_since(self.fps_window_start).as_secs_f64();
        if elapsed >= 1.0 {
            self.frames_per_second = (self.fps_frames as f64 / elapsed).round() as u32;
            self.fps_frames = 0;
            self.fps_window_start = now;
        }
    }
}

fn set_gl_capability(capability: u32, enabled: bool) {
    unsafe {
        if enabled {
            gl::Enable(capability);
        } else {
            gl::Disable(capability);
        }
    }
}
