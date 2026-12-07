//! Capa central de acciones para teclado, ratón y mandos.
//!
//! `InputState` sigue siendo la lectura física de teclado y ratón. Este módulo
//! la combina con los snapshots de GLFW para producir [`ActionState`], que es lo
//! único que consumen el jugador y los menús. Así se evita que la física o la
//! navegación dependan de teclas concretas y se puede reasignar cada acción sin
//! duplicar el sistema de entrada.
//!
//! Los mandos se interpretan de dos formas:
//!
//! - Si GLFW los reconoce como gamepad, se usa su mapping normalizado.
//! - Si no, se usan los índices crudos habituales (0 = botón inferior,
//!   1 = derecho, 2 = izquierdo, 3 = superior, etc.).
//!
//! La lectura cruda cubre mandos USB/Bluetooth/HID genéricos; el mapping cubre
//! Xbox 360/One/Series, DualShock 3/4, DualSense/Edge, Switch Pro y cualquier
//! dispositivo que GLFW tenga en su base de datos.

use std::collections::BTreeMap;

use glfw::{Action, Key, MouseButton};

use crate::engine::{GamepadAxis, GamepadButton, JoystickSnapshot};
use crate::input::InputState;

/// Acciones abstractas que el jugador y los menús pueden consultar.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum InputAction {
    MoveForward,
    MoveBack,
    MoveLeft,
    MoveRight,
    Jump,
    Sneak,
    Sprint,
    Use,
    Place,
    MenuUp,
    MenuDown,
    MenuLeft,
    MenuRight,
    Confirm,
    Back,
    Pause,
}

/// Todas las acciones, en el orden estable que usan persistencia y pruebas.
pub const ALL_ACTIONS: [InputAction; 16] = [
    InputAction::MoveForward,
    InputAction::MoveBack,
    InputAction::MoveLeft,
    InputAction::MoveRight,
    InputAction::Jump,
    InputAction::Sneak,
    InputAction::Sprint,
    InputAction::Use,
    InputAction::Place,
    InputAction::MenuUp,
    InputAction::MenuDown,
    InputAction::MenuLeft,
    InputAction::MenuRight,
    InputAction::Confirm,
    InputAction::Back,
    InputAction::Pause,
];

impl InputAction {
    /// Identificador estable para archivos de configuración y pruebas.
    pub fn id(self) -> &'static str {
        match self {
            Self::MoveForward => "move_forward",
            Self::MoveBack => "move_back",
            Self::MoveLeft => "move_left",
            Self::MoveRight => "move_right",
            Self::Jump => "jump",
            Self::Sneak => "sneak",
            Self::Sprint => "sprint",
            Self::Use => "use",
            Self::Place => "place",
            Self::MenuUp => "menu_up",
            Self::MenuDown => "menu_down",
            Self::MenuLeft => "menu_left",
            Self::MenuRight => "menu_right",
            Self::Confirm => "confirm",
            Self::Back => "back",
            Self::Pause => "pause",
        }
    }

    /// Nombre corto que se muestra en la pestaña `Input`.
    pub fn label(self) -> &'static str {
        match self {
            Self::MoveForward => "Forward",
            Self::MoveBack => "Back",
            Self::MoveLeft => "Left",
            Self::MoveRight => "Right",
            Self::Jump => "Jump",
            Self::Sneak => "Sneak",
            Self::Sprint => "Sprint",
            Self::Use => "Use",
            Self::Place => "Place",
            Self::MenuUp => "Menu Up",
            Self::MenuDown => "Menu Down",
            Self::MenuLeft => "Menu Left",
            Self::MenuRight => "Menu Right",
            Self::Confirm => "Confirm",
            Self::Back => "Back",
            Self::Pause => "Pause",
        }
    }

    /// Reconstruye una acción desde [`InputAction::id`].
    pub fn from_id(id: &str) -> Option<Self> {
        ALL_ACTIONS.into_iter().find(|action| action.id() == id)
    }
}

/// Botón lógico independiente de la etiqueta del fabricante.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum PadButton {
    A,
    B,
    X,
    Y,
    LeftBumper,
    RightBumper,
    Back,
    Start,
    Guide,
    LeftThumb,
    RightThumb,
    DpadUp,
    DpadRight,
    DpadDown,
    DpadLeft,
}

/// Todos los botones lógicos en el orden del mapping estándar de GLFW.
pub const ALL_PAD_BUTTONS: [PadButton; 15] = [
    PadButton::A,
    PadButton::B,
    PadButton::X,
    PadButton::Y,
    PadButton::LeftBumper,
    PadButton::RightBumper,
    PadButton::Back,
    PadButton::Start,
    PadButton::Guide,
    PadButton::LeftThumb,
    PadButton::RightThumb,
    PadButton::DpadUp,
    PadButton::DpadRight,
    PadButton::DpadDown,
    PadButton::DpadLeft,
];

impl PadButton {
    /// Índice estable dentro de [`ALL_PAD_BUTTONS`].
    pub fn index(self) -> usize {
        self as usize
    }

    /// Reconstruye un botón desde su índice.
    pub fn from_index(index: usize) -> Option<Self> {
        ALL_PAD_BUTTONS.get(index).copied()
    }

    /// Convierte el botón normalizado de GLFW al botón lógico del juego.
    ///
    /// GLFW numera por posición (A = inferior), pero Nintendo imprime A en el
    /// derecho y B en el inferior. Para que A salte y acepte en todos los
    /// mandos, en Nintendo se intercambian A/B y X/Y según la etiqueta impresa.
    pub fn from_gamepad_button(button: GamepadButton, family: GamepadFamily) -> Self {
        match (family, button) {
            (GamepadFamily::Nintendo, GamepadButton::ButtonA) => Self::B,
            (GamepadFamily::Nintendo, GamepadButton::ButtonB) => Self::A,
            (GamepadFamily::Nintendo, GamepadButton::ButtonX) => Self::Y,
            (GamepadFamily::Nintendo, GamepadButton::ButtonY) => Self::X,
            _ => match button {
                GamepadButton::ButtonA => Self::A,
                GamepadButton::ButtonB => Self::B,
                GamepadButton::ButtonX => Self::X,
                GamepadButton::ButtonY => Self::Y,
                GamepadButton::ButtonLeftBumper => Self::LeftBumper,
                GamepadButton::ButtonRightBumper => Self::RightBumper,
                GamepadButton::ButtonBack => Self::Back,
                GamepadButton::ButtonStart => Self::Start,
                GamepadButton::ButtonGuide => Self::Guide,
                GamepadButton::ButtonLeftThumb => Self::LeftThumb,
                GamepadButton::ButtonRightThumb => Self::RightThumb,
                GamepadButton::ButtonDpadUp => Self::DpadUp,
                GamepadButton::ButtonDpadRight => Self::DpadRight,
                GamepadButton::ButtonDpadDown => Self::DpadDown,
                GamepadButton::ButtonDpadLeft => Self::DpadLeft,
            },
        }
    }

    /// Botón de GLFW que corresponde a este botón lógico en una familia.
    pub fn gamepad_button(self, family: GamepadFamily) -> GamepadButton {
        match (family, self) {
            (GamepadFamily::Nintendo, Self::A) => GamepadButton::ButtonB,
            (GamepadFamily::Nintendo, Self::B) => GamepadButton::ButtonA,
            (GamepadFamily::Nintendo, Self::X) => GamepadButton::ButtonY,
            (GamepadFamily::Nintendo, Self::Y) => GamepadButton::ButtonX,
            _ => match self {
                Self::A => GamepadButton::ButtonA,
                Self::B => GamepadButton::ButtonB,
                Self::X => GamepadButton::ButtonX,
                Self::Y => GamepadButton::ButtonY,
                Self::LeftBumper => GamepadButton::ButtonLeftBumper,
                Self::RightBumper => GamepadButton::ButtonRightBumper,
                Self::Back => GamepadButton::ButtonBack,
                Self::Start => GamepadButton::ButtonStart,
                Self::Guide => GamepadButton::ButtonGuide,
                Self::LeftThumb => GamepadButton::ButtonLeftThumb,
                Self::RightThumb => GamepadButton::ButtonRightThumb,
                Self::DpadUp => GamepadButton::ButtonDpadUp,
                Self::DpadRight => GamepadButton::ButtonDpadRight,
                Self::DpadDown => GamepadButton::ButtonDpadDown,
                Self::DpadLeft => GamepadButton::ButtonDpadLeft,
            },
        }
    }

    /// Índice de la lectura cruda que corresponde a este botón lógico.
    ///
    /// Los números que muestran las utilidades de Windows son 1-based, pero
    /// `buttons` es 0-based. En un mando Switch el HID reporta
    /// `Y=0, B=1, A=2, X=3, L=4, R=5, ZL=6, ZR=7, Minus=8, Plus=9, L3=10,
    /// R3=11, Home=12`. En el resto se usa el orden posicional estándar
    /// `A=0, B=1, X=2, Y=3, LB=4, RB=5, Back=6, Start=7, Guide=8, L3=9, R3=10`.
    pub fn raw_index(self, family: GamepadFamily) -> Option<usize> {
        match family {
            GamepadFamily::Nintendo => match self {
                Self::Y => Some(0),
                Self::B => Some(1),
                Self::A => Some(2),
                Self::X => Some(3),
                Self::LeftBumper => Some(4),
                Self::RightBumper => Some(5),
                Self::Back => Some(8),
                Self::Start => Some(9),
                Self::LeftThumb => Some(10),
                Self::RightThumb => Some(11),
                Self::Guide => Some(12),
                _ => None,
            },
            _ => match self {
                Self::A => Some(0),
                Self::B => Some(1),
                Self::X => Some(2),
                Self::Y => Some(3),
                Self::LeftBumper => Some(4),
                Self::RightBumper => Some(5),
                Self::Back => Some(6),
                Self::Start => Some(7),
                Self::Guide => Some(8),
                Self::LeftThumb => Some(9),
                Self::RightThumb => Some(10),
                _ => None,
            },
        }
    }

    /// Etiqueta según la familia activa (Xbox, PlayStation, Nintendo o genérica).
    pub fn label(self, family: GamepadFamily) -> &'static str {
        match (family, self) {
            (GamepadFamily::PlayStation, Self::A) => "Cross",
            (GamepadFamily::PlayStation, Self::B) => "Circle",
            (GamepadFamily::PlayStation, Self::X) => "Square",
            (GamepadFamily::PlayStation, Self::Y) => "Triangle",
            (GamepadFamily::PlayStation, Self::LeftBumper) => "L1",
            (GamepadFamily::PlayStation, Self::RightBumper) => "R1",
            (GamepadFamily::Nintendo, Self::LeftBumper) => "L",
            (GamepadFamily::Nintendo, Self::RightBumper) => "R",
            (_, Self::A) => "A",
            (_, Self::B) => "B",
            (_, Self::X) => "X",
            (_, Self::Y) => "Y",
            (_, Self::LeftBumper) => "LB",
            (_, Self::RightBumper) => "RB",
            (_, Self::Back) => "Back",
            (_, Self::Start) => "Start",
            (_, Self::Guide) => "Guide",
            (_, Self::LeftThumb) => "L3",
            (_, Self::RightThumb) => "R3",
            (_, Self::DpadUp) => "D-Pad Up",
            (_, Self::DpadRight) => "D-Pad Right",
            (_, Self::DpadDown) => "D-Pad Down",
            (_, Self::DpadLeft) => "D-Pad Left",
        }
    }
}

/// Eje lógico de mando.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum PadAxis {
    LeftX,
    LeftY,
    RightX,
    RightY,
    LeftTrigger,
    RightTrigger,
}

/// Todos los ejes en el orden del mapping estándar de GLFW.
pub const ALL_PAD_AXES: [PadAxis; 6] = [
    PadAxis::LeftX,
    PadAxis::LeftY,
    PadAxis::RightX,
    PadAxis::RightY,
    PadAxis::LeftTrigger,
    PadAxis::RightTrigger,
];

impl PadAxis {
    /// Índice estable dentro de [`ALL_PAD_AXES`].
    pub fn index(self) -> usize {
        self as usize
    }

    /// Reconstruye un eje desde su índice.
    pub fn from_index(index: usize) -> Option<Self> {
        ALL_PAD_AXES.get(index).copied()
    }

    /// Convierte el eje normalizado de GLFW al eje lógico del juego.
    pub fn from_gamepad_axis(axis: GamepadAxis) -> Self {
        match axis {
            GamepadAxis::AxisLeftX => Self::LeftX,
            GamepadAxis::AxisLeftY => Self::LeftY,
            GamepadAxis::AxisRightX => Self::RightX,
            GamepadAxis::AxisRightY => Self::RightY,
            GamepadAxis::AxisLeftTrigger => Self::LeftTrigger,
            GamepadAxis::AxisRightTrigger => Self::RightTrigger,
        }
    }

    /// `true` para los gatillos analógicos.
    pub fn is_trigger(self) -> bool {
        matches!(self, Self::LeftTrigger | Self::RightTrigger)
    }

    /// Etiqueta que se muestra al reasignar un eje.
    pub fn label(self) -> &'static str {
        match self {
            Self::LeftX => "Left Stick X",
            Self::LeftY => "Left Stick Y",
            Self::RightX => "Right Stick X",
            Self::RightY => "Right Stick Y",
            Self::LeftTrigger => "Left Trigger",
            Self::RightTrigger => "Right Trigger",
        }
    }
}

/// Familia de mando usada para etiquetas y pistas contextuales.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Default)]
pub enum GamepadFamily {
    Xbox,
    PlayStation,
    Nintendo,
    #[default]
    Generic,
}

impl GamepadFamily {
    /// Detecta la familia a partir del nombre y del GUID del dispositivo.
    pub fn detect(name: &str, guid: Option<&str>) -> Self {
        let lowercase = name.to_ascii_lowercase();
        if lowercase.contains("xbox")
            || lowercase.contains("xinput")
            || lowercase.contains("microsoft")
        {
            return Self::Xbox;
        }
        if lowercase.contains("dualsense")
            || lowercase.contains("dualshock")
            || lowercase.contains("playstation")
            || lowercase.contains("sony")
            || lowercase.contains("ps3")
            || lowercase.contains("ps4")
            || lowercase.contains("ps5")
        {
            return Self::PlayStation;
        }
        if lowercase.contains("nintendo")
            || lowercase.contains("switch")
            || lowercase.contains("joy-con")
            || lowercase.contains("joycon")
            || lowercase.contains("pro controller")
            || lowercase.contains("8bitdo")
        {
            return Self::Nintendo;
        }
        // Algunos backends de Linux/Windows reportan solo el GUID del fabricante.
        // GLFW serializa el vendor en little-endian: 0x045e -> `5e04`,
        // 0x054c -> `4c05` y 0x057e -> `7e05`. Se aceptan ambas formas por si
        // el backend entrega el GUID en orden de bytes natural.
        if let Some(guid) = guid {
            let guid = guid.to_ascii_lowercase();
            if guid.starts_with("030000005e040000")
                || guid.contains("5e04")
                || guid.contains("045e")
                || guid.contains("xinput")
            {
                return Self::Xbox;
            }
            if guid.contains("4c05") || guid.contains("054c") {
                return Self::PlayStation;
            }
            if guid.contains("7e05") || guid.contains("057e") {
                return Self::Nintendo;
            }
        }
        Self::Generic
    }

    /// Etiqueta corta para el estado de la pestaña `Input`.
    pub fn label(self) -> &'static str {
        match self {
            Self::Xbox => "Xbox",
            Self::PlayStation => "PlayStation",
            Self::Nintendo => "Nintendo",
            Self::Generic => "Generic",
        }
    }
}

/// Dispositivo que ha producido la última entrada significativa.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Default)]
pub enum ActiveDevice {
    #[default]
    KeyboardMouse,
    Gamepad(GamepadFamily),
}

impl ActiveDevice {
    /// Texto de la pista contextual que se muestra en el menú.
    pub fn label(self) -> &'static str {
        match self {
            Self::KeyboardMouse => "Keyboard + Mouse",
            Self::Gamepad(GamepadFamily::Xbox) => "Xbox Controller",
            Self::Gamepad(GamepadFamily::PlayStation) => "PlayStation Controller",
            Self::Gamepad(GamepadFamily::Nintendo) => "Nintendo Controller",
            Self::Gamepad(GamepadFamily::Generic) => "Generic Gamepad",
        }
    }

    /// Familia de mando activa, si la última entrada vino de un mando.
    pub fn family(self) -> GamepadFamily {
        match self {
            Self::KeyboardMouse => GamepadFamily::Generic,
            Self::Gamepad(family) => family,
        }
    }
}

/// Origen físico de una acción.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum InputSource {
    Key(Key),
    Mouse(MouseButton),
    PadButton(PadButton),
    PadAxis { axis: PadAxis, positive: bool },
}

impl InputSource {
    /// Persiste el origen en una cadena estable.
    pub fn to_id(self) -> String {
        match self {
            Self::Key(key) => format!("key:{}", key as i32),
            Self::Mouse(button) => format!("mouse:{}", button as i32),
            Self::PadButton(button) => format!("pad:{}", button.index()),
            Self::PadAxis { axis, positive } => {
                format!("axis:{}:{}", axis.index(), if positive { "+" } else { "-" })
            }
        }
    }

    /// Reconstruye un origen desde [`InputSource::to_id`].
    pub fn from_id(id: &str) -> Option<Self> {
        if let Some(code) = id.strip_prefix("key:") {
            return code
                .parse::<i32>()
                .ok()
                .and_then(key_from_code)
                .map(Self::Key);
        }
        if let Some(code) = id.strip_prefix("mouse:") {
            return code
                .parse::<i32>()
                .ok()
                .and_then(MouseButton::from_i32)
                .map(Self::Mouse);
        }
        if let Some(index) = id.strip_prefix("pad:") {
            return index
                .parse::<usize>()
                .ok()
                .and_then(PadButton::from_index)
                .map(Self::PadButton);
        }
        if let Some(rest) = id.strip_prefix("axis:") {
            let (index, sign) = rest.split_once(':')?;
            let axis = index.parse::<usize>().ok().and_then(PadAxis::from_index)?;
            let positive = match sign {
                "+" => true,
                "-" => false,
                _ => return None,
            };
            return Some(Self::PadAxis { axis, positive });
        }
        None
    }

    /// Etiqueta legible según el dispositivo activo.
    pub fn label(self, device: ActiveDevice) -> &'static str {
        let family = device.family();
        match self {
            Self::Key(key) => key_label(key),
            Self::Mouse(MouseButton::Button1) => "Mouse Left",
            Self::Mouse(MouseButton::Button2) => "Mouse Right",
            Self::Mouse(MouseButton::Button3) => "Mouse Middle",
            Self::Mouse(_) => "Mouse Button",
            Self::PadButton(button) => button.label(family),
            Self::PadAxis { axis, positive } => match (axis, positive) {
                (PadAxis::LeftX, true) => "Left Stick Right",
                (PadAxis::LeftX, false) => "Left Stick Left",
                (PadAxis::LeftY, true) => "Left Stick Down",
                (PadAxis::LeftY, false) => "Left Stick Up",
                (PadAxis::RightX, true) => "Right Stick Right",
                (PadAxis::RightX, false) => "Right Stick Left",
                (PadAxis::RightY, true) => "Right Stick Down",
                (PadAxis::RightY, false) => "Right Stick Up",
                (PadAxis::LeftTrigger, _) => "Left Trigger",
                (PadAxis::RightTrigger, _) => "Right Trigger",
            },
        }
    }
}

/// Conjunto de orígenes asignados a cada acción.
#[derive(Clone, Debug, PartialEq)]
pub struct ActionBindings {
    map: BTreeMap<InputAction, Vec<InputSource>>,
}

impl Default for ActionBindings {
    fn default() -> Self {
        let mut map = BTreeMap::new();
        let mut add = |action: InputAction, sources: &[InputSource]| {
            map.insert(action, sources.to_vec());
        };
        let k = InputSource::Key;
        let m = InputSource::Mouse;
        let b = InputSource::PadButton;
        let a = |axis: PadAxis, positive: bool| InputSource::PadAxis { axis, positive };
        add(
            InputAction::MoveForward,
            &[k(Key::W), a(PadAxis::LeftY, false)],
        );
        add(InputAction::MoveBack, &[k(Key::S), a(PadAxis::LeftY, true)]);
        add(
            InputAction::MoveLeft,
            &[k(Key::A), a(PadAxis::LeftX, false)],
        );
        add(
            InputAction::MoveRight,
            &[k(Key::D), a(PadAxis::LeftX, true)],
        );
        add(InputAction::Jump, &[k(Key::Space), b(PadButton::A)]);
        add(InputAction::Sneak, &[k(Key::LeftShift)]);
        add(
            InputAction::Sprint,
            &[k(Key::LeftControl), b(PadButton::LeftThumb)],
        );
        add(
            InputAction::Use,
            &[
                m(MouseButton::Button1),
                a(PadAxis::RightTrigger, true),
                b(PadButton::X),
            ],
        );
        add(
            InputAction::Place,
            &[
                m(MouseButton::Button2),
                a(PadAxis::LeftTrigger, true),
                b(PadButton::Y),
                b(PadButton::LeftBumper),
                b(PadButton::RightBumper),
            ],
        );
        add(
            InputAction::MenuUp,
            &[k(Key::Up), b(PadButton::DpadUp), a(PadAxis::LeftY, false)],
        );
        add(
            InputAction::MenuDown,
            &[
                k(Key::Down),
                b(PadButton::DpadDown),
                a(PadAxis::LeftY, true),
            ],
        );
        add(
            InputAction::MenuLeft,
            &[
                k(Key::Left),
                b(PadButton::DpadLeft),
                a(PadAxis::LeftX, false),
            ],
        );
        add(
            InputAction::MenuRight,
            &[
                k(Key::Right),
                b(PadButton::DpadRight),
                a(PadAxis::LeftX, true),
            ],
        );
        add(InputAction::Confirm, &[k(Key::Enter), b(PadButton::A)]);
        add(InputAction::Back, &[b(PadButton::B)]);
        // Start abre y cierra la pausa en todos los mandos con mapping estándar
        // (Xbox, PlayStation, Switch y la mayoría de HID compatibles). Escape
        // hace lo mismo en teclado, igual que `Odeug` de Java.
        add(InputAction::Pause, &[k(Key::Escape), b(PadButton::Start)]);
        Self { map }
    }
}

impl ActionBindings {
    /// Orígenes asignados a una acción.
    pub fn sources(&self, action: InputAction) -> &[InputSource] {
        self.map.get(&action).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Sustituye el origen de la misma clase (tecla, ratón, botón o eje).
    ///
    /// Mantener las clases separadas permite que una acción tenga a la vez una
    /// tecla y un eje de mando sin que reasignar una borre la otra.
    pub fn assign(&mut self, action: InputAction, source: InputSource) {
        let sources = self.map.entry(action).or_default();
        sources.retain(|existing| !same_source_class(*existing, source));
        sources.push(source);
    }

    /// Restaura una acción concreta a sus valores por defecto.
    pub fn reset_action(&mut self, action: InputAction) {
        let defaults = Self::default();
        self.map.insert(
            action,
            defaults.map.get(&action).cloned().unwrap_or_default(),
        );
    }

    /// Restaura todas las acciones.
    pub fn reset_all(&mut self) {
        *self = Self::default();
    }

    /// Primer origen que corresponde al dispositivo activo.
    pub fn primary_for(&self, action: InputAction, device: ActiveDevice) -> Option<InputSource> {
        let wanted_gamepad = matches!(device, ActiveDevice::Gamepad(_));
        self.sources(action).iter().copied().find(|source| {
            matches!(
                (wanted_gamepad, source),
                (false, InputSource::Key(_))
                    | (false, InputSource::Mouse(_))
                    | (true, InputSource::PadButton(_))
                    | (true, InputSource::PadAxis { .. })
            )
        })
    }

    /// Texto del origen principal para la pestaña `Input`.
    pub fn primary_label(&self, action: InputAction, device: ActiveDevice) -> &'static str {
        self.primary_for(action, device)
            .map(|source| source.label(device))
            .unwrap_or("Unbound")
    }
}

fn same_source_class(left: InputSource, right: InputSource) -> bool {
    matches!(
        (left, right),
        (InputSource::Key(_), InputSource::Key(_))
            | (InputSource::Mouse(_), InputSource::Mouse(_))
            | (InputSource::PadButton(_), InputSource::PadButton(_))
            | (InputSource::PadAxis { .. }, InputSource::PadAxis { .. })
    )
}

/// Preferencias de la pestaña `Input`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InputSettings {
    /// Sensibilidad del ratón en el rango 0..1, como `Player.mouseSensitivity`.
    pub mouse_sensitivity: f32,
    /// Velocidad del stick derecho en el rango 0..1.
    pub camera_sensitivity: f32,
    /// Invierte el eje horizontal de la cámara.
    pub invert_x: bool,
    /// Invierte el eje vertical de la cámara.
    pub invert_y: bool,
    /// Zona muerta radial de los sticks (0..0.95).
    pub deadzone: f32,
    /// Umbral normalizado de los gatillos analógicos.
    pub trigger_threshold: f32,
    /// Fuerza las etiquetas de una familia cuando la detección no es fiable.
    pub layout_override: Option<GamepadFamily>,
}

impl Default for InputSettings {
    fn default() -> Self {
        Self {
            mouse_sensitivity: 0.5,
            camera_sensitivity: 0.5,
            invert_x: false,
            invert_y: false,
            deadzone: 0.15,
            trigger_threshold: 0.45,
            layout_override: None,
        }
    }
}

impl InputSettings {
    /// Normaliza valores cargados de disco.
    pub fn sanitized(mut self) -> Self {
        self.mouse_sensitivity = self.mouse_sensitivity.clamp(0.0, 1.0);
        self.camera_sensitivity = self.camera_sensitivity.clamp(0.0, 1.0);
        self.deadzone = self.deadzone.clamp(0.0, 0.95);
        self.trigger_threshold = self.trigger_threshold.clamp(0.05, 0.95);
        self
    }

    /// Avanza una sensibilidad en pasos de 0,02 sin salir de 0..1.
    pub fn step_sensitivity(value: f32, increase: bool) -> f32 {
        (value + if increase { 0.02 } else { -0.02 }).clamp(0.0, 1.0)
    }

    /// Avanza la zona muerta en pasos de 0,01 sin salir de 0..0,95.
    pub fn step_deadzone(value: f32, increase: bool) -> f32 {
        (value + if increase { 0.01 } else { -0.01 }).clamp(0.0, 0.95)
    }

    /// Avanza el umbral de gatillo en pasos de 0,02 sin salir de 0,05..0,95.
    pub fn step_trigger_threshold(value: f32, increase: bool) -> f32 {
        (value + if increase { 0.02 } else { -0.02 }).clamp(0.05, 0.95)
    }
}

/// Configuración completa de entrada.
#[derive(Clone, Debug, PartialEq)]
pub struct InputConfig {
    /// Preferencias numéricas y booleanas.
    pub settings: InputSettings,
    /// Asignaciones de acciones.
    pub bindings: ActionBindings,
}

impl Default for InputConfig {
    fn default() -> Self {
        Self {
            settings: InputSettings::default(),
            bindings: ActionBindings::default(),
        }
    }
}

impl InputConfig {
    /// Carga la configuración desde un archivo JSON.
    ///
    /// Un archivo ausente o ilegible devuelve los valores por defecto, igual
    /// que el resto de ajustes del cliente: nunca impide arrancar el juego.
    pub fn load(path: &std::path::Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|contents| Self::from_json(&contents))
            .unwrap_or_default()
    }

    /// Guarda la configuración como JSON legible.
    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("No se pudo crear {}: {error}", parent.display()))?;
        }
        std::fs::write(path, self.to_json())
            .map_err(|error| format!("No se pudo escribir {}: {error}", path.display()))
    }

    /// Serializa con claves estables y sin depender de `serde_derive`.
    pub fn to_json(&self) -> String {
        let mut bindings = serde_json::Map::new();
        for action in ALL_ACTIONS {
            let sources: Vec<String> = self
                .bindings
                .sources(action)
                .iter()
                .map(|source| source.to_id())
                .collect();
            bindings.insert(
                action.id().to_owned(),
                serde_json::Value::Array(
                    sources.into_iter().map(serde_json::Value::String).collect(),
                ),
            );
        }
        let layout = match self.settings.layout_override {
            Some(GamepadFamily::Xbox) => "xbox",
            Some(GamepadFamily::PlayStation) => "playstation",
            Some(GamepadFamily::Nintendo) => "nintendo",
            Some(GamepadFamily::Generic) => "generic",
            None => "auto",
        };
        let value = serde_json::json!({
            "version": 1,
            "mouse_sensitivity": self.settings.mouse_sensitivity,
            "camera_sensitivity": self.settings.camera_sensitivity,
            "invert_x": self.settings.invert_x,
            "invert_y": self.settings.invert_y,
            "deadzone": self.settings.deadzone,
            "trigger_threshold": self.settings.trigger_threshold,
            "layout": layout,
            "bindings": bindings,
        });
        format!("{value:#}")
    }

    /// Lee el formato de [`InputConfig::to_json`].
    pub fn from_json(contents: &str) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_str(contents).ok()?;
        let mut config = Self::default();
        let number = |key: &str, fallback: f32| {
            value
                .get(key)
                .and_then(serde_json::Value::as_f64)
                .map(|value| value as f32)
                .unwrap_or(fallback)
        };
        config.settings.mouse_sensitivity = number("mouse_sensitivity", 0.5);
        config.settings.camera_sensitivity = number("camera_sensitivity", 0.5);
        config.settings.deadzone = number("deadzone", 0.15);
        config.settings.trigger_threshold = number("trigger_threshold", 0.45);
        config.settings.invert_x = value
            .get("invert_x")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        config.settings.invert_y = value
            .get("invert_y")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        config.settings.layout_override = match value
            .get("layout")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("auto")
        {
            "xbox" => Some(GamepadFamily::Xbox),
            "playstation" => Some(GamepadFamily::PlayStation),
            "nintendo" => Some(GamepadFamily::Nintendo),
            "generic" => Some(GamepadFamily::Generic),
            _ => None,
        };
        config.settings = config.settings.sanitized();

        if let Some(bindings) = value.get("bindings").and_then(serde_json::Value::as_object) {
            for action in ALL_ACTIONS {
                let Some(entries) = bindings
                    .get(action.id())
                    .and_then(serde_json::Value::as_array)
                else {
                    continue;
                };
                let sources: Vec<InputSource> = entries
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .filter_map(InputSource::from_id)
                    .collect();
                if !sources.is_empty() {
                    config.bindings.map.insert(action, sources);
                }
            }
        }
        Some(config)
    }
}

/// Lectura normalizada del mando activo.
#[derive(Clone, Debug)]
pub struct GamepadReading {
    /// `true` si hay un mando conectado y seleccionado.
    pub connected: bool,
    /// Ranura GLFW ocupada.
    pub slot: Option<usize>,
    /// Nombre del dispositivo.
    pub name: String,
    /// Familia detectada o forzada por la configuración.
    pub family: GamepadFamily,
    /// `true` si se usa el mapping estándar de GLFW.
    pub mapped: bool,
    /// Botones lógicos.
    pub buttons: [bool; 15],
    /// Ejes lógicos normalizados.
    pub axes: [f32; 6],
}

impl Default for GamepadReading {
    fn default() -> Self {
        Self {
            connected: false,
            slot: None,
            name: String::new(),
            family: GamepadFamily::Generic,
            mapped: false,
            buttons: [false; 15],
            axes: [0.0; 6],
        }
    }
}

impl GamepadReading {
    /// Construye la lectura desde un snapshot de GLFW.
    pub fn from_snapshot(snapshot: &JoystickSnapshot, settings: &InputSettings) -> Self {
        let family = settings
            .layout_override
            .unwrap_or_else(|| GamepadFamily::detect(&snapshot.name, snapshot.guid.as_deref()));
        let mut reading = Self {
            connected: true,
            slot: Some(snapshot.id as i32 as usize),
            name: snapshot
                .gamepad_name
                .clone()
                .unwrap_or_else(|| snapshot.name.clone()),
            family,
            mapped: snapshot.gamepad.is_some(),
            ..Self::default()
        };
        if let Some(state) = snapshot.gamepad {
            for button in ALL_PAD_BUTTONS {
                reading.buttons[button.index()] =
                    state.get_button_state(button.gamepad_button(family)) == Action::Press;
            }
            for axis in ALL_PAD_AXES {
                let glfw_axis = match axis {
                    PadAxis::LeftX => GamepadAxis::AxisLeftX,
                    PadAxis::LeftY => GamepadAxis::AxisLeftY,
                    PadAxis::RightX => GamepadAxis::AxisRightX,
                    PadAxis::RightY => GamepadAxis::AxisRightY,
                    PadAxis::LeftTrigger => GamepadAxis::AxisLeftTrigger,
                    PadAxis::RightTrigger => GamepadAxis::AxisRightTrigger,
                };
                reading.axes[axis.index()] = state.get_axis(glfw_axis);
            }
        } else {
            for button in ALL_PAD_BUTTONS {
                if matches!(
                    button,
                    PadButton::DpadUp
                        | PadButton::DpadRight
                        | PadButton::DpadDown
                        | PadButton::DpadLeft
                ) {
                    continue;
                }
                let Some(index) = button.raw_index(family) else {
                    continue;
                };
                reading.buttons[button.index()] =
                    snapshot.buttons.get(index).copied().unwrap_or(false);
            }
            // Los hats crudos cubren mandos antiguos y algunos HID que no
            // exponen la cruceta como botones.
            if let Some(hat) = snapshot.hats.first().copied() {
                reading.buttons[PadButton::DpadUp.index()] = hat & 0x01 != 0;
                reading.buttons[PadButton::DpadRight.index()] = hat & 0x02 != 0;
                reading.buttons[PadButton::DpadDown.index()] = hat & 0x04 != 0;
                reading.buttons[PadButton::DpadLeft.index()] = hat & 0x08 != 0;
            }
            // En Switch los gatillos ZL/ZR llegan como botones 6/7 (0-based).
            // En otros mandos esos índices son Back/Start, así que no se
            // reinterpretan como gatillos.
            let (l2_button, r2_button) = if family == GamepadFamily::Nintendo {
                (Some(6), Some(7))
            } else {
                (None, None)
            };
            let l2 = l2_button
                .and_then(|index| snapshot.buttons.get(index).copied())
                .unwrap_or(false);
            let r2 = r2_button
                .and_then(|index| snapshot.buttons.get(index).copied())
                .unwrap_or(false);
            for axis in ALL_PAD_AXES {
                let raw = snapshot.axes.get(axis.index()).copied().unwrap_or(0.0);
                reading.axes[axis.index()] = match axis {
                    PadAxis::LeftTrigger => raw.max(if l2 { 1.0 } else { 0.0 }),
                    PadAxis::RightTrigger => raw.max(if r2 { 1.0 } else { 0.0 }),
                    _ => raw,
                };
            }
        }
        reading
    }

    /// Estado de un botón lógico.
    pub fn button(&self, button: PadButton) -> bool {
        self.buttons[button.index()]
    }

    /// Lectura cruda de un eje lógico.
    pub fn raw_axis(&self, axis: PadAxis) -> f32 {
        self.axes[axis.index()]
    }

    /// Intensidad de actividad para elegir el mando principal.
    ///
    /// Cuenta botones pulsados, sticks después de la zona muerta y gatillos
    /// después del umbral. Sumar los ejes crudos daría actividad permanente a
    /// los gatillos de GLFW en reposo (`-1`), así que aquí se normalizan antes.
    pub fn activity(&self, settings: &InputSettings) -> f32 {
        let buttons = self.buttons.iter().filter(|pressed| **pressed).count() as f32;
        let (left_x, left_y) = self.stick(PadAxis::LeftX, PadAxis::LeftY, settings);
        let (right_x, right_y) = self.stick(PadAxis::RightX, PadAxis::RightY, settings);
        let triggers = self.trigger(PadAxis::LeftTrigger, settings)
            + self.trigger(PadAxis::RightTrigger, settings);
        buttons + left_x.abs() + left_y.abs() + right_x.abs() + right_y.abs() + triggers
    }

    /// `true` si un botón, stick o gatillo normalizado supera el umbral.
    pub fn has_activity(&self, settings: &InputSettings) -> bool {
        self.activity(settings) > 0.0
    }

    /// Aplica la zona muerta radial a un stick y devuelve sus dos ejes.
    pub fn stick(&self, x_axis: PadAxis, y_axis: PadAxis, settings: &InputSettings) -> (f32, f32) {
        apply_radial_deadzone(
            self.raw_axis(x_axis),
            self.raw_axis(y_axis),
            settings.deadzone,
        )
    }

    /// Aplica el umbral y la escala del gatillo.
    pub fn trigger(&self, axis: PadAxis, settings: &InputSettings) -> f32 {
        apply_trigger(self.raw_axis(axis), settings.trigger_threshold)
    }
}

/// Resultado de combinar la entrada física con los bindings.
#[derive(Clone, Copy, Debug, Default)]
pub struct ActionState {
    /// Avance en el rango -1..1. Positivo hacia delante.
    pub forward: f32,
    /// Desplazamiento lateral en el rango -1..1. Positivo hacia la derecha.
    pub strafe: f32,
    /// Delta de cámara en píxeles equivalentes, ya invertido si procede.
    pub look: (f32, f32),
    /// Salto mantenido.
    pub jump: bool,
    /// Agachado mantenido.
    pub sneak: bool,
    /// Correr mantenido.
    pub sprint: bool,
    /// Uso/ataque mantenido.
    pub use_action: bool,
    /// Flanco de subida de uso/ataque, para no romper bloques cada frame.
    pub use_just: bool,
    /// Colocar/secundario mantenido.
    pub place_action: bool,
    /// Flanco de subida de colocar/secundario.
    pub place_just: bool,
    /// Navegación de menú por flanco.
    pub menu_up: bool,
    /// Navegación de menú por flanco.
    pub menu_down: bool,
    /// Navegación de menú por flanco.
    pub menu_left: bool,
    /// Navegación de menú por flanco.
    pub menu_right: bool,
    /// Confirmación por flanco.
    pub confirm: bool,
    /// Cancelación/atrás por flanco (botón B/Circle del mando).
    pub back: bool,
    /// Abrir/cerrar la pausa por flanco (botón Start del mando).
    pub pause: bool,
}

impl ActionState {
    /// Compatibilidad con pruebas y llamadas antiguas: traduce las teclas
    /// históricas a las mismas acciones sin pasar por bindings.
    pub fn from_legacy_keys(input: &InputState) -> Self {
        let axis = |positive: bool, negative: bool| (positive as i32 - negative as i32) as f32;
        Self {
            forward: axis(input.is_key_down(Key::W), input.is_key_down(Key::S)),
            strafe: axis(input.is_key_down(Key::D), input.is_key_down(Key::A)),
            jump: input.is_key_down(Key::Space),
            sneak: input.is_key_down(Key::LeftShift),
            sprint: input.is_key_down(Key::LeftControl),
            ..Self::default()
        }
    }
}

/// Estado completo del sistema de controles.
pub struct Controls {
    /// Configuración persistente.
    pub config: InputConfig,
    /// Dispositivo que ha producido la última entrada.
    pub active_device: ActiveDevice,
    /// Lectura del mando seleccionado.
    pub gamepad: GamepadReading,
    /// Acción que está esperando una nueva asignación.
    pub capture: Option<InputAction>,
    /// Última conexión o desconexión observada, para diagnóstico/pruebas.
    pub last_hotplug: Option<String>,
    active_slot: Option<usize>,
    previous_buttons: [bool; 15],
    previous_axes: [f32; 6],
}

impl Default for Controls {
    fn default() -> Self {
        Self::new(InputConfig::default())
    }
}

impl Controls {
    /// Crea el sistema a partir de una configuración cargada.
    pub fn new(config: InputConfig) -> Self {
        let mut controls = Self {
            active_device: ActiveDevice::KeyboardMouse,
            config: InputConfig {
                settings: config.settings.sanitized(),
                bindings: config.bindings,
            },
            gamepad: GamepadReading::default(),
            capture: None,
            last_hotplug: None,
            active_slot: None,
            previous_buttons: [false; 15],
            previous_axes: [0.0; 6],
        };
        controls.config.settings = controls.config.settings.sanitized();
        controls
    }

    /// Sensibilidad de ratón de la configuración.
    pub fn mouse_sensitivity(&self) -> f32 {
        self.config.settings.mouse_sensitivity
    }

    /// Actualiza sensibilidad de ratón y devuelve el valor aplicado.
    pub fn set_mouse_sensitivity(&mut self, value: f32) -> f32 {
        self.config.settings.mouse_sensitivity = value.clamp(0.0, 1.0);
        self.config.settings.mouse_sensitivity
    }

    /// Indica si hay un mando conectado.
    pub fn gamepad_connected(&self) -> bool {
        self.gamepad.connected
    }

    /// Empieza a capturar una nueva asignación para `action`.
    pub fn begin_capture(&mut self, action: InputAction) {
        self.capture = Some(action);
    }

    /// Cancela la captura pendiente.
    pub fn cancel_capture(&mut self) {
        self.capture = None;
    }

    /// Aplica los snapshots y eventos de GLFW.
    ///
    /// `input` se usa únicamente para detectar actividad reciente de teclado o
    /// ratón y decidir el dispositivo activo. Las conexiones y desconexiones se
    /// procesan antes de elegir el mando principal para que el hotplug sea
    /// visible en el mismo frame. Una conexión no fija el mando por orden de
    /// llegada: se elige el que tenga mayor actividad normalizada y un mando
    /// inactivo no desplaza al teclado. Los gatillos en reposo (`-1`) no cuentan
    /// como actividad.
    pub fn update_gamepads(
        &mut self,
        snapshots: &[JoystickSnapshot],
        events: &[(glfw::JoystickId, glfw::JoystickEvent)],
        input: &InputState,
    ) {
        let settings = self.config.settings;
        for (id, event) in events {
            let slot = *id as i32 as usize;
            match event {
                glfw::JoystickEvent::Connected => {
                    self.last_hotplug = Some(format!("connected:{slot}"));
                }
                glfw::JoystickEvent::Disconnected => {
                    self.last_hotplug = Some(format!("disconnected:{slot}"));
                    if self.active_slot == Some(slot) {
                        self.active_slot = None;
                        self.gamepad = GamepadReading::default();
                        self.active_device = ActiveDevice::KeyboardMouse;
                    }
                }
            }
        }

        let readings: Vec<(usize, GamepadReading)> = snapshots
            .iter()
            .map(|snapshot| {
                (
                    snapshot.id as i32 as usize,
                    GamepadReading::from_snapshot(snapshot, &settings),
                )
            })
            .collect();

        if let Some(slot) = self.active_slot
            && !readings.iter().any(|(candidate, _)| *candidate == slot)
        {
            self.active_slot = None;
            self.gamepad = GamepadReading::default();
            self.active_device = ActiveDevice::KeyboardMouse;
        }

        let best = readings.iter().max_by(|left, right| {
            left.1
                .activity(&settings)
                .total_cmp(&right.1.activity(&settings))
        });
        if self.active_slot.is_none() {
            self.active_slot = best.map(|(slot, _)| *slot);
        } else if let Some((slot, reading)) = best {
            let current_activity = readings
                .iter()
                .find(|(candidate, _)| Some(*candidate) == self.active_slot)
                .map(|(_, reading)| reading.activity(&settings))
                .unwrap_or(0.0);
            let best_activity = reading.activity(&settings);
            if reading.has_activity(&settings) && best_activity > current_activity + 0.25 {
                self.active_slot = Some(*slot);
            }
        }

        let previous = self.gamepad.clone();
        let Some((_, reading)) = readings
            .iter()
            .find(|(slot, _)| Some(*slot) == self.active_slot)
        else {
            self.previous_buttons = previous.buttons;
            self.previous_axes = previous.axes;
            self.gamepad = GamepadReading::default();
            return;
        };
        self.gamepad = reading.clone();
        self.previous_buttons = previous.buttons;
        self.previous_axes = previous.axes;

        let keyboard_activity = input.any_key_just_pressed()
            || input.any_mouse_button_just_pressed()
            || input.cursor_delta() != (0.0, 0.0);
        if keyboard_activity {
            self.active_device = ActiveDevice::KeyboardMouse;
        } else if self.gamepad.connected && self.gamepad.has_activity(&settings) {
            self.active_device = ActiveDevice::Gamepad(self.gamepad.family);
        }
    }

    /// Familia del mando activo.
    pub fn active_family(&self) -> GamepadFamily {
        self.gamepad.family
    }

    /// Resuelve el estado de acciones para este frame.
    ///
    /// `dt` se usa para convertir la deflexión del stick derecho en píxeles
    /// equivalentes de cámara. La física del jugador no depende de `dt`; el
    /// movimiento analógico se entrega como un eje normalizado.
    pub fn resolve(&self, input: &InputState, dt: f32) -> ActionState {
        let settings = &self.config.settings;
        let forward = (self.action_strength(InputAction::MoveForward, input)
            - self.action_strength(InputAction::MoveBack, input))
        .clamp(-1.0, 1.0);
        let strafe = (self.action_strength(InputAction::MoveRight, input)
            - self.action_strength(InputAction::MoveLeft, input))
        .clamp(-1.0, 1.0);

        let (right_x, right_y) = self
            .gamepad
            .stick(PadAxis::RightX, PadAxis::RightY, settings);
        let pixels_per_second = 400.0 * settings.camera_sensitivity;
        let (mouse_dx, mouse_dy) = input.cursor_delta();
        let invert_x = if settings.invert_x { -1.0 } else { 1.0 };
        let invert_y = if settings.invert_y { -1.0 } else { 1.0 };
        let look = (
            (mouse_dx as f32 + right_x * pixels_per_second * dt) * invert_x,
            (mouse_dy as f32 + right_y * pixels_per_second * dt) * invert_y,
        );

        ActionState {
            forward,
            strafe,
            look,
            jump: self.action_down(InputAction::Jump, input),
            sneak: self.action_down(InputAction::Sneak, input),
            sprint: self.action_down(InputAction::Sprint, input),
            use_action: self.action_down(InputAction::Use, input),
            use_just: self.action_just_down(InputAction::Use, input),
            place_action: self.action_down(InputAction::Place, input),
            place_just: self.action_just_down(InputAction::Place, input),
            menu_up: self.action_just_down(InputAction::MenuUp, input),
            menu_down: self.action_just_down(InputAction::MenuDown, input),
            menu_left: self.action_just_down(InputAction::MenuLeft, input),
            menu_right: self.action_just_down(InputAction::MenuRight, input),
            confirm: self.action_just_down(InputAction::Confirm, input),
            back: self.action_just_down(InputAction::Back, input),
            pause: self.action_just_down(InputAction::Pause, input),
        }
    }

    /// Intensidad de una acción: 1 para teclas/botones, valor analógico para ejes.
    pub fn action_strength(&self, action: InputAction, input: &InputState) -> f32 {
        let settings = &self.config.settings;
        self.config
            .bindings
            .sources(action)
            .iter()
            .map(|source| self.source_strength(*source, input, settings))
            .fold(0.0, f32::max)
            .clamp(0.0, 1.0)
    }

    /// `true` si la acción supera el umbral de pulsación.
    pub fn action_down(&self, action: InputAction, input: &InputState) -> bool {
        self.action_strength(action, input) >= 0.5
    }

    /// Flanco de subida de una acción, para navegación de menús.
    pub fn action_just_down(&self, action: InputAction, input: &InputState) -> bool {
        let settings = &self.config.settings;
        self.config
            .bindings
            .sources(action)
            .iter()
            .any(|source| self.source_just_down(*source, input, settings))
    }

    /// Captura un origen nuevo para `self.capture`.
    ///
    /// Se llama después de `update_gamepads`, de modo que los flancos del mando
    /// comparan con la lectura del frame anterior. Escape cancela la captura y
    /// no se asigna, igual que en la mayoría de menús de controles.
    pub fn take_captured_source(&mut self, input: &InputState) -> Option<InputSource> {
        if self.capture.is_none() {
            return None;
        }
        if input.key_just_pressed(Key::Escape) {
            self.capture = None;
            return None;
        }
        if let Some(key) = input.keys_just_pressed().next() {
            return Some(InputSource::Key(key));
        }
        if let Some(button) = input.mouse_buttons_just_pressed().next() {
            return Some(InputSource::Mouse(button));
        }
        for button in ALL_PAD_BUTTONS {
            if self.gamepad.button(button) && !self.previous_buttons[button.index()] {
                return Some(InputSource::PadButton(button));
            }
        }
        for axis in ALL_PAD_AXES {
            let value = self.gamepad.raw_axis(axis);
            let previous = self.previous_axes[axis.index()];
            if value.abs() > 0.65 && previous.abs() <= 0.5 {
                return Some(InputSource::PadAxis {
                    axis,
                    positive: value > 0.0,
                });
            }
        }
        None
    }

    fn source_strength(
        &self,
        source: InputSource,
        input: &InputState,
        settings: &InputSettings,
    ) -> f32 {
        match source {
            InputSource::Key(key) => input.is_key_down(key) as u8 as f32,
            InputSource::Mouse(button) => input.is_mouse_button_down(button) as u8 as f32,
            InputSource::PadButton(button) => self.gamepad.button(button) as u8 as f32,
            InputSource::PadAxis { axis, positive } => {
                let value = self.axis_value(axis, settings);
                if positive {
                    value.max(0.0)
                } else {
                    (-value).max(0.0)
                }
            }
        }
    }

    fn source_just_down(
        &self,
        source: InputSource,
        input: &InputState,
        settings: &InputSettings,
    ) -> bool {
        match source {
            InputSource::Key(key) => input.key_just_pressed(key),
            InputSource::Mouse(button) => input.mouse_button_just_pressed(button),
            InputSource::PadButton(button) => {
                self.gamepad.button(button) && !self.previous_buttons[button.index()]
            }
            InputSource::PadAxis { axis, positive } => {
                let value = self.axis_value(axis, settings);
                let previous =
                    previous_axis_value(self.previous_axes[axis.index()], axis, settings);
                let current = if positive {
                    value.max(0.0)
                } else {
                    (-value).max(0.0)
                };
                let previous = if positive {
                    previous.max(0.0)
                } else {
                    (-previous).max(0.0)
                };
                current >= 0.65 && previous < 0.65
            }
        }
    }

    fn axis_value(&self, axis: PadAxis, settings: &InputSettings) -> f32 {
        if axis.is_trigger() {
            self.gamepad.trigger(axis, settings)
        } else {
            let (x, y) = match axis {
                PadAxis::LeftX | PadAxis::LeftY => {
                    self.gamepad.stick(PadAxis::LeftX, PadAxis::LeftY, settings)
                }
                PadAxis::RightX | PadAxis::RightY => {
                    self.gamepad
                        .stick(PadAxis::RightX, PadAxis::RightY, settings)
                }
                _ => (0.0, 0.0),
            };
            match axis {
                PadAxis::LeftX | PadAxis::RightX => x,
                PadAxis::LeftY | PadAxis::RightY => y,
                _ => 0.0,
            }
        }
    }
}

fn previous_axis_value(raw: f32, axis: PadAxis, settings: &InputSettings) -> f32 {
    if axis.is_trigger() {
        apply_trigger(raw, settings.trigger_threshold)
    } else if raw.abs() <= settings.deadzone {
        0.0
    } else {
        raw
    }
}

fn apply_radial_deadzone(x: f32, y: f32, deadzone: f32) -> (f32, f32) {
    let deadzone = deadzone.clamp(0.0, 0.95);
    let magnitude = (x * x + y * y).sqrt();
    if magnitude <= deadzone || magnitude <= f32::EPSILON {
        return (0.0, 0.0);
    }
    let normalized = ((magnitude - deadzone) / (1.0 - deadzone)).min(1.0);
    let scale = normalized / magnitude;
    (x * scale, y * scale)
}

fn apply_trigger(raw: f32, threshold: f32) -> f32 {
    // GLFW entrega los gatillos en -1..1 con -1 en reposo. Algunos mandos HID
    // genéricos entregan 0..1; se aceptan ambos sin cambiar el signo del eje.
    let normalized = if raw < 0.0 { (raw + 1.0) * 0.5 } else { raw };
    let threshold = threshold.clamp(0.05, 0.95);
    if normalized <= threshold {
        0.0
    } else {
        ((normalized - threshold) / (1.0 - threshold)).clamp(0.0, 1.0)
    }
}

/// Lista completa de claves de GLFW, usada para serializar por código.
pub const ALL_KEYS: &[Key] = &[
    Key::Space,
    Key::Apostrophe,
    Key::Comma,
    Key::Minus,
    Key::Period,
    Key::Slash,
    Key::Num0,
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
    Key::Semicolon,
    Key::Equal,
    Key::A,
    Key::B,
    Key::C,
    Key::D,
    Key::E,
    Key::F,
    Key::G,
    Key::H,
    Key::I,
    Key::J,
    Key::K,
    Key::L,
    Key::M,
    Key::N,
    Key::O,
    Key::P,
    Key::Q,
    Key::R,
    Key::S,
    Key::T,
    Key::U,
    Key::V,
    Key::W,
    Key::X,
    Key::Y,
    Key::Z,
    Key::LeftBracket,
    Key::Backslash,
    Key::RightBracket,
    Key::GraveAccent,
    Key::World1,
    Key::World2,
    Key::Escape,
    Key::Enter,
    Key::Tab,
    Key::Backspace,
    Key::Insert,
    Key::Delete,
    Key::Right,
    Key::Left,
    Key::Down,
    Key::Up,
    Key::PageUp,
    Key::PageDown,
    Key::Home,
    Key::End,
    Key::CapsLock,
    Key::ScrollLock,
    Key::NumLock,
    Key::PrintScreen,
    Key::Pause,
    Key::F1,
    Key::F2,
    Key::F3,
    Key::F4,
    Key::F5,
    Key::F6,
    Key::F7,
    Key::F8,
    Key::F9,
    Key::F10,
    Key::F11,
    Key::F12,
    Key::F13,
    Key::F14,
    Key::F15,
    Key::F16,
    Key::F17,
    Key::F18,
    Key::F19,
    Key::F20,
    Key::F21,
    Key::F22,
    Key::F23,
    Key::F24,
    Key::F25,
    Key::Kp0,
    Key::Kp1,
    Key::Kp2,
    Key::Kp3,
    Key::Kp4,
    Key::Kp5,
    Key::Kp6,
    Key::Kp7,
    Key::Kp8,
    Key::Kp9,
    Key::KpDecimal,
    Key::KpDivide,
    Key::KpMultiply,
    Key::KpSubtract,
    Key::KpAdd,
    Key::KpEnter,
    Key::KpEqual,
    Key::LeftShift,
    Key::LeftControl,
    Key::LeftAlt,
    Key::LeftSuper,
    Key::RightShift,
    Key::RightControl,
    Key::RightAlt,
    Key::RightSuper,
    Key::Menu,
];

/// Reconstrue una tecla desde el código `Key as i32`.
pub fn key_from_code(code: i32) -> Option<Key> {
    ALL_KEYS.iter().copied().find(|key| *key as i32 == code)
}

/// Etiqueta legible de una tecla.
pub fn key_label(key: Key) -> &'static str {
    match key {
        Key::Space => "Space",
        Key::Apostrophe => "'",
        Key::Comma => ",",
        Key::Minus => "-",
        Key::Period => ".",
        Key::Slash => "/",
        Key::Num0 => "0",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        Key::Semicolon => ";",
        Key::Equal => "=",
        Key::A => "A",
        Key::B => "B",
        Key::C => "C",
        Key::D => "D",
        Key::E => "E",
        Key::F => "F",
        Key::G => "G",
        Key::H => "H",
        Key::I => "I",
        Key::J => "J",
        Key::K => "K",
        Key::L => "L",
        Key::M => "M",
        Key::N => "N",
        Key::O => "O",
        Key::P => "P",
        Key::Q => "Q",
        Key::R => "R",
        Key::S => "S",
        Key::T => "T",
        Key::U => "U",
        Key::V => "V",
        Key::W => "W",
        Key::X => "X",
        Key::Y => "Y",
        Key::Z => "Z",
        Key::LeftBracket => "[",
        Key::Backslash => "\\",
        Key::RightBracket => "]",
        Key::GraveAccent => "`",
        Key::Escape => "Esc",
        Key::Enter => "Enter",
        Key::Tab => "Tab",
        Key::Backspace => "Backspace",
        Key::Insert => "Insert",
        Key::Delete => "Delete",
        Key::Right => "Right",
        Key::Left => "Left",
        Key::Down => "Down",
        Key::Up => "Up",
        Key::PageUp => "Page Up",
        Key::PageDown => "Page Down",
        Key::Home => "Home",
        Key::End => "End",
        Key::CapsLock => "Caps Lock",
        Key::ScrollLock => "Scroll Lock",
        Key::NumLock => "Num Lock",
        Key::PrintScreen => "Print Screen",
        Key::Pause => "Pause",
        Key::F1 => "F1",
        Key::F2 => "F2",
        Key::F3 => "F3",
        Key::F4 => "F4",
        Key::F5 => "F5",
        Key::F6 => "F6",
        Key::F7 => "F7",
        Key::F8 => "F8",
        Key::F9 => "F9",
        Key::F10 => "F10",
        Key::F11 => "F11",
        Key::F12 => "F12",
        Key::Kp0 => "Numpad 0",
        Key::Kp1 => "Numpad 1",
        Key::Kp2 => "Numpad 2",
        Key::Kp3 => "Numpad 3",
        Key::Kp4 => "Numpad 4",
        Key::Kp5 => "Numpad 5",
        Key::Kp6 => "Numpad 6",
        Key::Kp7 => "Numpad 7",
        Key::Kp8 => "Numpad 8",
        Key::Kp9 => "Numpad 9",
        Key::KpDecimal => "Numpad .",
        Key::KpDivide => "Numpad /",
        Key::KpMultiply => "Numpad *",
        Key::KpSubtract => "Numpad -",
        Key::KpAdd => "Numpad +",
        Key::KpEnter => "Numpad Enter",
        Key::KpEqual => "Numpad =",
        Key::LeftShift => "Left Shift",
        Key::LeftControl => "Left Ctrl",
        Key::LeftAlt => "Left Alt",
        Key::LeftSuper => "Left Super",
        Key::RightShift => "Right Shift",
        Key::RightControl => "Right Ctrl",
        Key::RightAlt => "Right Alt",
        Key::RightSuper => "Right Super",
        Key::Menu => "Menu",
        _ => "Key",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading_with_axes(axes: [f32; 6]) -> GamepadReading {
        GamepadReading {
            connected: true,
            slot: Some(0),
            name: "Test Pad".to_owned(),
            family: GamepadFamily::Xbox,
            mapped: true,
            buttons: [false; 15],
            axes,
        }
    }

    fn idle_snapshot(id: glfw::JoystickId, name: &str) -> JoystickSnapshot {
        JoystickSnapshot {
            id,
            name: name.to_owned(),
            guid: None,
            is_gamepad: false,
            gamepad_name: None,
            buttons: vec![false; 15],
            // Stick centrados y gatillos de GLFW en reposo.
            axes: vec![0.0, 0.0, 0.0, 0.0, -1.0, -1.0],
            hats: vec![0],
            gamepad: None,
        }
    }

    #[test]
    fn radial_deadzone_removes_drift_and_rescales() {
        assert_eq!(apply_radial_deadzone(0.1, -0.1, 0.15), (0.0, 0.0));
        let (x, y) = apply_radial_deadzone(0.575, 0.575, 0.15);
        assert!(x > 0.5 && x <= 1.0);
        assert!(y > 0.5 && y <= 1.0);
        let (x, _) = apply_radial_deadzone(1.0, 0.0, 0.15);
        assert!((x - 1.0).abs() < 1e-6);
    }

    #[test]
    fn progressive_stick_moves_forward_with_left_y_negative() {
        let mut controls = Controls::default();
        controls.gamepad = reading_with_axes([0.0, -0.6, 0.0, 0.0, -1.0, -1.0]);
        let state = controls.resolve(&InputState::default(), 0.05);
        assert!(state.forward > 0.4 && state.forward < 0.8);
        assert_eq!(state.strafe, 0.0);
    }

    #[test]
    fn keyboard_wasd_resolve_to_movement_actions() {
        let mut input = InputState::default();
        input.begin_frame();
        input.handle_event(&glfw::WindowEvent::Key(
            Key::W,
            0,
            Action::Press,
            glfw::Modifiers::empty(),
        ));
        input.handle_event(&glfw::WindowEvent::Key(
            Key::D,
            0,
            Action::Press,
            glfw::Modifiers::empty(),
        ));

        let state = Controls::default().resolve(&input, 0.0);
        assert_eq!(state.forward, 1.0);
        assert_eq!(state.strafe, 1.0);

        // begin_frame limpia los flancos, pero no las teclas mantenidas.
        input.begin_frame();
        let state = Controls::default().resolve(&input, 0.0);
        assert_eq!(state.forward, 1.0);
        assert_eq!(state.strafe, 1.0);
    }

    #[test]
    fn trigger_uses_threshold_and_full_range() {
        assert_eq!(apply_trigger(-1.0, 0.45), 0.0);
        assert_eq!(apply_trigger(0.0, 0.45), 0.0);
        assert!((apply_trigger(1.0, 0.45) - 1.0).abs() < 1e-6);
        assert!(apply_trigger(0.7, 0.45) > 0.4);
    }

    #[test]
    fn inverted_axes_flip_mouse_and_stick() {
        let mut controls = Controls::default();
        controls.config.settings.invert_x = true;
        controls.config.settings.invert_y = true;
        controls.gamepad = reading_with_axes([0.0, 0.0, 1.0, 1.0, -1.0, -1.0]);
        let mut input = InputState::default();
        input.handle_event(&glfw::WindowEvent::CursorPos(10.0, 10.0));
        input.begin_frame();
        input.handle_event(&glfw::WindowEvent::CursorPos(12.0, 14.0));
        let state = controls.resolve(&input, 0.05);
        assert!(state.look.0 < 0.0);
        assert!(state.look.1 < 0.0);
    }

    #[test]
    fn rebinding_keeps_other_device_class() {
        let mut bindings = ActionBindings::default();
        bindings.assign(InputAction::Jump, InputSource::Key(Key::Q));
        assert!(
            bindings
                .sources(InputAction::Jump)
                .contains(&InputSource::Key(Key::Q))
        );
        assert!(
            bindings
                .sources(InputAction::Jump)
                .contains(&InputSource::PadButton(PadButton::A))
        );
    }

    #[test]
    fn config_round_trip_preserves_bindings_and_settings() {
        let mut config = InputConfig::default();
        config.settings.mouse_sensitivity = 0.72;
        config.settings.camera_sensitivity = 0.33;
        config.settings.deadzone = 0.22;
        config.settings.invert_y = true;
        config
            .bindings
            .assign(InputAction::Jump, InputSource::Key(Key::Q));
        let loaded = InputConfig::from_json(&config.to_json()).expect("json");
        assert_eq!(loaded, config);
        assert_eq!(loaded.settings.mouse_sensitivity, 0.72);
        assert_eq!(loaded.settings.deadzone, 0.22);
        assert!(loaded.settings.invert_y);
    }

    #[test]
    fn action_ids_round_trip() {
        for action in ALL_ACTIONS {
            assert_eq!(InputAction::from_id(action.id()), Some(action));
        }
    }

    #[test]
    fn family_detection_is_case_insensitive() {
        assert_eq!(
            GamepadFamily::detect("Microsoft X-Box One pad", None),
            GamepadFamily::Xbox
        );
        assert_eq!(
            GamepadFamily::detect("Sony DualSense Wireless Controller", None),
            GamepadFamily::PlayStation
        );
        assert_eq!(
            GamepadFamily::detect("Nintendo Switch Pro Controller", None),
            GamepadFamily::Nintendo
        );
        assert_eq!(
            GamepadFamily::detect("USB Gamepad", None),
            GamepadFamily::Generic
        );
    }

    #[test]
    fn hotplug_switches_and_restores_keyboard() {
        let mut controls = Controls::default();
        let snapshot = JoystickSnapshot {
            id: glfw::JoystickId::Joystick1,
            name: "Xbox Wireless Controller".to_owned(),
            guid: None,
            is_gamepad: true,
            gamepad_name: Some("Xbox Wireless Controller".to_owned()),
            buttons: vec![false; 15],
            axes: vec![0.0, 0.0, 0.0, 0.0, -1.0, -1.0],
            hats: vec![0],
            gamepad: None,
        };
        controls.update_gamepads(
            std::slice::from_ref(&snapshot),
            &[(glfw::JoystickId::Joystick1, glfw::JoystickEvent::Connected)],
            &InputState::default(),
        );
        assert!(controls.gamepad_connected());
        assert_eq!(controls.active_family(), GamepadFamily::Xbox);
        controls.update_gamepads(
            &[],
            &[(
                glfw::JoystickId::Joystick1,
                glfw::JoystickEvent::Disconnected,
            )],
            &InputState::default(),
        );
        assert!(!controls.gamepad_connected());
        assert_eq!(controls.active_device, ActiveDevice::KeyboardMouse);
    }

    #[test]
    fn active_device_follows_last_input() {
        let mut controls = Controls::default();
        let mut snapshot = JoystickSnapshot {
            id: glfw::JoystickId::Joystick1,
            name: "Xbox Wireless Controller".to_owned(),
            guid: None,
            is_gamepad: true,
            gamepad_name: Some("Xbox Wireless Controller".to_owned()),
            buttons: vec![false; 15],
            axes: vec![0.0, 0.0, 0.0, 0.0, -1.0, -1.0],
            hats: vec![0],
            gamepad: None,
        };
        snapshot.buttons[PadButton::A
            .raw_index(GamepadFamily::Generic)
            .expect("raw A")] = true;
        controls.update_gamepads(
            std::slice::from_ref(&snapshot),
            &[(glfw::JoystickId::Joystick1, glfw::JoystickEvent::Connected)],
            &InputState::default(),
        );
        assert!(matches!(
            controls.active_device,
            ActiveDevice::Gamepad(GamepadFamily::Xbox)
        ));

        let mut input = InputState::default();
        input.begin_frame();
        input.handle_event(&glfw::WindowEvent::Key(
            Key::W,
            0,
            Action::Press,
            glfw::Modifiers::empty(),
        ));
        controls.update_gamepads(std::slice::from_ref(&snapshot), &[], &input);
        assert_eq!(controls.active_device, ActiveDevice::KeyboardMouse);
    }

    #[test]
    fn capture_reads_a_pressed_key() {
        let mut controls = Controls::default();
        controls.begin_capture(InputAction::Jump);
        let mut input = InputState::default();
        input.begin_frame();
        input.handle_event(&glfw::WindowEvent::Key(
            Key::Q,
            0,
            Action::Press,
            glfw::Modifiers::empty(),
        ));
        assert_eq!(
            controls.take_captured_source(&input),
            Some(InputSource::Key(Key::Q))
        );
    }

    #[test]
    fn nintendo_raw_numbers_match_windows_one_based_report() {
        // Lo que muestra la utilidad de Windows es 1-based; `buttons` es
        // 0-based. Este es el orden del HID de Switch.
        assert_eq!(PadButton::Y.raw_index(GamepadFamily::Nintendo), Some(0)); // 1
        assert_eq!(PadButton::B.raw_index(GamepadFamily::Nintendo), Some(1)); // 2
        assert_eq!(PadButton::A.raw_index(GamepadFamily::Nintendo), Some(2)); // 3
        assert_eq!(PadButton::X.raw_index(GamepadFamily::Nintendo), Some(3)); // 4
        assert_eq!(
            PadButton::LeftBumper.raw_index(GamepadFamily::Nintendo),
            Some(4)
        ); // 5
        assert_eq!(
            PadButton::RightBumper.raw_index(GamepadFamily::Nintendo),
            Some(5)
        ); // 6
        assert_eq!(PadButton::Back.raw_index(GamepadFamily::Nintendo), Some(8)); // 9
        assert_eq!(PadButton::Start.raw_index(GamepadFamily::Nintendo), Some(9)); // 10
    }

    #[test]
    fn nintendo_raw_snapshot_maps_faces_triggers_and_start() {
        let settings = InputSettings::default();
        let mut snapshot = idle_snapshot(glfw::JoystickId::Joystick1, "Nintendo Switch Pro");
        // Números 1..10 de la utilidad de Windows menos uno.
        for index in 0..=9 {
            snapshot.buttons[index] = true;
        }
        let reading = GamepadReading::from_snapshot(&snapshot, &settings);
        assert_eq!(reading.family, GamepadFamily::Nintendo);
        assert!(reading.button(PadButton::Y));
        assert!(reading.button(PadButton::B));
        assert!(reading.button(PadButton::A));
        assert!(reading.button(PadButton::X));
        assert!(reading.button(PadButton::LeftBumper));
        assert!(reading.button(PadButton::RightBumper));
        assert!(reading.button(PadButton::Back));
        assert!(reading.button(PadButton::Start));
        assert_eq!(reading.raw_axis(PadAxis::LeftTrigger), 1.0);
        assert_eq!(reading.raw_axis(PadAxis::RightTrigger), 1.0);

        let mut controls = Controls::default();
        controls.gamepad = reading;
        let state = controls.resolve(&InputState::default(), 0.016);
        assert!(state.pause);
        assert!(state.jump);
        assert!(state.confirm);
        assert!(state.back);
        assert!(state.place_action);
        assert!(state.use_action);
    }

    #[test]
    fn generic_raw_start_is_not_a_trigger() {
        let settings = InputSettings::default();
        let mut snapshot = idle_snapshot(glfw::JoystickId::Joystick1, "USB Gamepad");
        // 0-based posicional: 7 = Start.
        snapshot.buttons[7] = true;
        let reading = GamepadReading::from_snapshot(&snapshot, &settings);
        assert_eq!(reading.family, GamepadFamily::Generic);
        assert!(reading.button(PadButton::Start));
        assert!(!reading.button(PadButton::Back));
        assert_eq!(reading.raw_axis(PadAxis::LeftTrigger), 0.0);
        assert_eq!(reading.raw_axis(PadAxis::RightTrigger), 0.0);

        let mut controls = Controls::default();
        controls.gamepad = reading;
        let state = controls.resolve(&InputState::default(), 0.016);
        assert!(state.pause);
        assert!(!state.place_action);
        assert!(!state.use_action);
    }

    #[test]
    fn mapped_nintendo_buttons_follow_printed_labels() {
        assert_eq!(
            PadButton::A.gamepad_button(GamepadFamily::Nintendo),
            GamepadButton::ButtonB
        );
        assert_eq!(
            PadButton::from_gamepad_button(GamepadButton::ButtonB, GamepadFamily::Nintendo),
            PadButton::A
        );
        assert_eq!(
            PadButton::A.gamepad_button(GamepadFamily::Xbox),
            GamepadButton::ButtonA
        );
        assert_eq!(PadButton::A.label(GamepadFamily::Nintendo), "A");
        assert_eq!(PadButton::B.label(GamepadFamily::Nintendo), "B");
        assert_eq!(PadButton::X.label(GamepadFamily::Nintendo), "X");
        assert_eq!(PadButton::Y.label(GamepadFamily::Nintendo), "Y");
    }

    #[test]
    fn start_button_emits_pause_and_b_remains_back() {
        let bindings = ActionBindings::default();
        assert_eq!(
            bindings.sources(InputAction::Pause),
            &[
                InputSource::Key(Key::Escape),
                InputSource::PadButton(PadButton::Start)
            ]
        );

        let mut controls = Controls::default();
        let mut reading = reading_with_axes([0.0, 0.0, 0.0, 0.0, -1.0, -1.0]);
        reading.buttons[PadButton::Start.index()] = true;
        controls.gamepad = reading;
        let state = controls.resolve(&InputState::default(), 0.016);
        assert!(state.pause);
        assert!(!state.back);

        let mut controls = Controls::default();
        let mut reading = reading_with_axes([0.0, 0.0, 0.0, 0.0, -1.0, -1.0]);
        reading.buttons[PadButton::B.index()] = true;
        controls.gamepad = reading;
        let state = controls.resolve(&InputState::default(), 0.016);
        assert!(state.back);
        assert!(!state.pause);
    }

    #[test]
    fn gamepad_buttons_execute_only_their_defined_action() {
        // Contrato visible para el jugador: cada botón hace exactamente una
        // cosa en partida, sin duplicados accidentales.
        let resolve_button = |button: PadButton| {
            let mut controls = Controls::default();
            let mut reading = reading_with_axes([0.0, 0.0, 0.0, 0.0, -1.0, -1.0]);
            reading.buttons[button.index()] = true;
            controls.gamepad = reading;
            controls.resolve(&InputState::default(), 0.016)
        };
        // (botón, salto, sprint, uso, colocar, atrás, pausa)
        let expectations = [
            (PadButton::A, true, false, false, false, false, false),
            (PadButton::B, false, false, false, false, true, false),
            (PadButton::X, false, false, true, false, false, false),
            (PadButton::Y, false, false, false, true, false, false),
            (
                PadButton::LeftBumper,
                false,
                false,
                false,
                true,
                false,
                false,
            ),
            (
                PadButton::RightBumper,
                false,
                false,
                false,
                true,
                false,
                false,
            ),
            (
                PadButton::LeftThumb,
                false,
                true,
                false,
                false,
                false,
                false,
            ),
            (PadButton::Start, false, false, false, false, false, true),
            // R3/centrar cámara aún no tiene acción implementada en el port;
            // no debe disparar ninguna otra.
            (
                PadButton::RightThumb,
                false,
                false,
                false,
                false,
                false,
                false,
            ),
        ];
        for (button, jump, sprint, use_action, place_action, back, pause) in expectations {
            let state = resolve_button(button);
            assert_eq!(state.jump, jump, "{button:?} jump");
            assert_eq!(state.sprint, sprint, "{button:?} sprint");
            assert_eq!(state.use_action, use_action, "{button:?} use");
            assert_eq!(state.place_action, place_action, "{button:?} place");
            assert_eq!(state.back, back, "{button:?} back");
            assert_eq!(state.pause, pause, "{button:?} pause");
        }

        // Los gatillos son ejes, no botones: L2 coloca y R2 usa.
        let mut controls = Controls::default();
        controls.gamepad = reading_with_axes([0.0, 0.0, 0.0, 0.0, 1.0, -1.0]);
        let state = controls.resolve(&InputState::default(), 0.016);
        assert!(state.place_action);
        assert!(!state.use_action);

        let mut controls = Controls::default();
        controls.gamepad = reading_with_axes([0.0, 0.0, 0.0, 0.0, -1.0, 1.0]);
        let state = controls.resolve(&InputState::default(), 0.016);
        assert!(state.use_action);
        assert!(!state.place_action);
    }

    #[test]
    fn analog_trigger_activates_use_and_its_edge() {
        let mut controls = Controls::default();
        controls.gamepad = reading_with_axes([0.0, 0.0, 0.0, 0.0, -1.0, 1.0]);
        let state = controls.resolve(&InputState::default(), 0.05);
        assert!(state.use_action);
        assert!(state.use_just);
        assert!(!state.place_action);
    }

    #[test]
    fn menu_navigation_works_with_keyboard_and_gamepad() {
        let mut keyboard = InputState::default();
        keyboard.begin_frame();
        keyboard.handle_event(&glfw::WindowEvent::Key(
            Key::Down,
            0,
            Action::Press,
            glfw::Modifiers::empty(),
        ));
        assert!(Controls::default().resolve(&keyboard, 0.016).menu_down);

        let snapshot = JoystickSnapshot {
            id: glfw::JoystickId::Joystick1,
            name: "USB Gamepad".to_owned(),
            guid: None,
            is_gamepad: false,
            gamepad_name: None,
            buttons: vec![false; 15],
            axes: vec![0.0; 6],
            hats: vec![0x04], // GLFW_HAT_DOWN
            gamepad: None,
        };
        let mut controls = Controls::default();
        controls.update_gamepads(
            std::slice::from_ref(&snapshot),
            &[(glfw::JoystickId::Joystick1, glfw::JoystickEvent::Connected)],
            &InputState::default(),
        );
        assert!(controls.gamepad.button(PadButton::DpadDown));
        assert!(controls.resolve(&InputState::default(), 0.016).menu_down);
    }

    #[test]
    fn resting_triggers_do_not_count_as_activity() {
        let controls = Controls::default();
        let reading = GamepadReading::from_snapshot(
            &idle_snapshot(glfw::JoystickId::Joystick1, "DualSense Wireless Controller"),
            &controls.config.settings,
        );
        assert_eq!(reading.family, GamepadFamily::PlayStation);
        assert!(!reading.has_activity(&controls.config.settings));
        assert_eq!(reading.activity(&controls.config.settings), 0.0);
    }

    #[test]
    fn most_active_gamepad_becomes_primary() {
        let mut controls = Controls::default();
        let xbox = idle_snapshot(glfw::JoystickId::Joystick1, "Xbox Wireless Controller");
        let mut playstation = idle_snapshot(glfw::JoystickId::Joystick2, "DualShock 4 Wireless");
        playstation.buttons[PadButton::A
            .raw_index(GamepadFamily::Generic)
            .expect("raw A")] = true;
        controls.update_gamepads(
            &[xbox.clone(), playstation.clone()],
            &[
                (glfw::JoystickId::Joystick1, glfw::JoystickEvent::Connected),
                (glfw::JoystickId::Joystick2, glfw::JoystickEvent::Connected),
            ],
            &InputState::default(),
        );
        assert_eq!(controls.active_family(), GamepadFamily::PlayStation);
        assert_eq!(
            controls.active_device,
            ActiveDevice::Gamepad(GamepadFamily::PlayStation)
        );

        let mut xbox_active = xbox;
        xbox_active.axes[PadAxis::LeftY.index()] = -0.9;
        controls.update_gamepads(
            &[
                xbox_active,
                idle_snapshot(glfw::JoystickId::Joystick2, "DualShock 4 Wireless"),
            ],
            &[],
            &InputState::default(),
        );
        assert_eq!(controls.active_family(), GamepadFamily::Xbox);
    }

    #[test]
    fn capture_reads_gamepad_button_and_axis() {
        let mut controls = Controls::default();
        let mut snapshot = idle_snapshot(glfw::JoystickId::Joystick1, "Xbox Wireless Controller");
        snapshot.buttons[PadButton::A
            .raw_index(GamepadFamily::Generic)
            .expect("raw A")] = true;
        controls.update_gamepads(
            std::slice::from_ref(&snapshot),
            &[(glfw::JoystickId::Joystick1, glfw::JoystickEvent::Connected)],
            &InputState::default(),
        );
        controls.begin_capture(InputAction::Jump);
        assert_eq!(
            controls.take_captured_source(&InputState::default()),
            Some(InputSource::PadButton(PadButton::A))
        );

        controls.update_gamepads(
            std::slice::from_ref(&idle_snapshot(
                glfw::JoystickId::Joystick1,
                "Xbox Wireless Controller",
            )),
            &[],
            &InputState::default(),
        );
        controls.begin_capture(InputAction::MoveForward);
        let mut tilted = idle_snapshot(glfw::JoystickId::Joystick1, "Xbox Wireless Controller");
        tilted.axes[PadAxis::LeftY.index()] = 0.9;
        controls.update_gamepads(std::slice::from_ref(&tilted), &[], &InputState::default());
        assert_eq!(
            controls.take_captured_source(&InputState::default()),
            Some(InputSource::PadAxis {
                axis: PadAxis::LeftY,
                positive: true,
            })
        );
    }

    #[test]
    fn escape_cancels_capture() {
        let mut controls = Controls::default();
        controls.begin_capture(InputAction::Jump);
        let mut input = InputState::default();
        input.begin_frame();
        input.handle_event(&glfw::WindowEvent::Key(
            Key::Escape,
            0,
            Action::Press,
            glfw::Modifiers::empty(),
        ));
        assert_eq!(controls.take_captured_source(&input), None);
        assert!(controls.capture.is_none());
    }

    #[test]
    fn layout_override_changes_labels_and_persists() {
        let mut controls = Controls::default();
        controls.config.settings.layout_override = Some(GamepadFamily::PlayStation);
        let mut snapshot = idle_snapshot(glfw::JoystickId::Joystick1, "Xbox Wireless Controller");
        snapshot.buttons[PadButton::A
            .raw_index(GamepadFamily::Generic)
            .expect("raw A")] = true;
        controls.update_gamepads(
            std::slice::from_ref(&snapshot),
            &[(glfw::JoystickId::Joystick1, glfw::JoystickEvent::Connected)],
            &InputState::default(),
        );
        assert_eq!(controls.active_family(), GamepadFamily::PlayStation);
        assert_eq!(
            controls
                .config
                .bindings
                .primary_label(InputAction::Jump, controls.active_device),
            "Cross"
        );
        let loaded = InputConfig::from_json(&controls.config.to_json()).expect("json");
        assert_eq!(
            loaded.settings.layout_override,
            Some(GamepadFamily::PlayStation)
        );
    }
}
