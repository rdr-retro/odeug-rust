use std::collections::HashSet;

use glfw::{Action, Key, MouseButton, WindowEvent};

/// Estado de entrada acumulado durante un frame.
#[derive(Default)]
pub struct InputState {
    keys_down: HashSet<Key>,
    keys_pressed: HashSet<Key>,
    keys_released: HashSet<Key>,
    mouse_down: HashSet<MouseButton>,
    mouse_pressed: HashSet<MouseButton>,
    mouse_released: HashSet<MouseButton>,
    cursor_position: Option<(f64, f64)>,
    cursor_delta: (f64, f64),
    scroll_delta_y: f64,
    scroll_remainder_y: f64,
    last_fractional_scroll_time: Option<f64>,
    chars: Vec<char>,
}

impl InputState {
    /// Llamar una vez antes de procesar los eventos de cada frame.
    pub fn begin_frame(&mut self) {
        self.keys_pressed.clear();
        self.keys_released.clear();
        self.mouse_pressed.clear();
        self.mouse_released.clear();
        self.cursor_delta = (0.0, 0.0);
        self.scroll_delta_y = 0.0;
        self.chars.clear();
    }

    pub fn handle_event(&mut self, event: &WindowEvent) {
        match event {
            WindowEvent::Key(key, _, action, _) => {
                self.update_key(*key, *action);
            }
            WindowEvent::MouseButton(button, action, _) => {
                self.update_mouse_button(*button, *action);
            }
            WindowEvent::CursorPos(x, y) => {
                let position = (*x, *y);
                if let Some(previous) = self.cursor_position {
                    self.cursor_delta.0 += position.0 - previous.0;
                    self.cursor_delta.1 += position.1 - previous.1;
                }
                self.cursor_position = Some(position);
            }
            WindowEvent::Scroll(_, y) if y.is_finite() => {
                self.scroll_delta_y = (self.scroll_delta_y + y).clamp(-3.0, 3.0);
            }
            WindowEvent::Focus(false) => self.clear_held_input(),
            WindowEvent::Char(c) => {
                self.chars.push(*c);
            }
            _ => {}
        }
    }

    pub fn is_key_down(&self, key: Key) -> bool {
        self.keys_down.contains(&key)
    }

    /// Fija el estado de una tecla sin pasar por un evento de GLFW.
    ///
    /// Sirve para pruebas deterministas y para controles programáticos; el
    /// bucle normal sigue usando [`InputState::handle_event`].
    pub fn set_key_down(&mut self, key: Key, down: bool) {
        if down {
            self.keys_down.insert(key);
        } else {
            self.keys_down.remove(&key);
        }
    }

    pub fn key_just_pressed(&self, key: Key) -> bool {
        self.keys_pressed.contains(&key)
    }

    pub fn key_just_released(&self, key: Key) -> bool {
        self.keys_released.contains(&key)
    }

    /// Itera las teclas que pasaron de soltadas a pulsadas en este frame.
    ///
    /// La captura de rebinding necesita descubrir una tecla sin conocerla de
    /// antemano; el bucle normal sigue consultando [`InputState::key_just_pressed`].
    pub fn keys_just_pressed(&self) -> impl Iterator<Item = Key> + '_ {
        self.keys_pressed.iter().copied()
    }

    /// `true` si alguna tecla se ha pulsado en este frame.
    pub fn any_key_just_pressed(&self) -> bool {
        !self.keys_pressed.is_empty()
    }

    /// Itera los botones de ratón pulsados en este frame.
    pub fn mouse_buttons_just_pressed(&self) -> impl Iterator<Item = MouseButton> + '_ {
        self.mouse_pressed.iter().copied()
    }

    /// `true` si algún botón de ratón se ha pulsado en este frame.
    pub fn any_mouse_button_just_pressed(&self) -> bool {
        !self.mouse_pressed.is_empty()
    }

    pub fn is_mouse_button_down(&self, button: MouseButton) -> bool {
        self.mouse_down.contains(&button)
    }

    pub fn mouse_button_just_pressed(&self, button: MouseButton) -> bool {
        self.mouse_pressed.contains(&button)
    }

    pub fn mouse_button_just_released(&self, button: MouseButton) -> bool {
        self.mouse_released.contains(&button)
    }

    pub fn cursor_delta(&self) -> (f64, f64) {
        self.cursor_delta
    }

    /// Devuelve la posición actual del cursor en píxeles de pantalla, si se conoce.
    pub fn cursor_position(&self) -> Option<(f64, f64)> {
        self.cursor_position
    }

    /// Devuelve y vacía el delta del cursor acumulado este frame.
    ///
    /// Útil para controles de arrastre donde solo interesa el movimiento
    /// del frame actual, no el acumulado desde el inicio de la sesión.
    pub fn take_cursor_delta(&mut self) -> (f64, f64) {
        let delta = self.cursor_delta;
        self.cursor_delta = (0.0, 0.0);
        delta
    }

    /// Consume pasos de rueda. Los detents enteros se aplican directamente;
    /// los deltas pequeños producen un paso inmediato y luego se limitan a uno
    /// cada 100 ms para cubrir ruedas suaves sin permitir repetición por frame.
    pub fn take_scroll_steps(&mut self, time_seconds: f64) -> i32 {
        self.scroll_remainder_y += self.scroll_delta_y;
        let whole_steps = self.scroll_remainder_y.trunc() as i32;
        if whole_steps != 0 {
            self.scroll_remainder_y = 0.0;
            return whole_steps.clamp(-3, 3);
        }
        if self.scroll_remainder_y.abs() < 0.05 || !time_seconds.is_finite() {
            return 0;
        }
        let ready = self
            .last_fractional_scroll_time
            .is_none_or(|last| time_seconds - last >= 0.1);
        if ready {
            let direction = self.scroll_remainder_y.signum() as i32;
            self.scroll_remainder_y = 0.0;
            self.last_fractional_scroll_time = Some(time_seconds);
            direction
        } else {
            0
        }
    }

    /// Devuelve y vacía los caracteres de texto recibidos este frame.
    ///
    /// Sirve para rellenar campos de texto de la interfaz (nombre de mundo,
    /// semilla, etc.) cuando GLFW entrega eventos `WindowEvent::Char`.
    pub fn take_chars(&mut self) -> Vec<char> {
        std::mem::take(&mut self.chars)
    }

    /// Descarta el delta y la posición anterior del cursor al capturar/liberar la ventana.
    pub fn reset_cursor_tracking(&mut self) {
        self.cursor_position = None;
        self.cursor_delta = (0.0, 0.0);
    }

    fn update_key(&mut self, key: Key, action: Action) {
        match action {
            Action::Press if self.keys_down.insert(key) => {
                self.keys_pressed.insert(key);
            }
            Action::Release if self.keys_down.remove(&key) => {
                self.keys_released.insert(key);
            }
            _ => {}
        }
    }

    fn update_mouse_button(&mut self, button: MouseButton, action: Action) {
        match action {
            Action::Press if self.mouse_down.insert(button) => {
                self.mouse_pressed.insert(button);
            }
            Action::Release if self.mouse_down.remove(&button) => {
                self.mouse_released.insert(button);
            }
            _ => {}
        }
    }

    fn clear_held_input(&mut self) {
        self.keys_down.clear();
        self.mouse_down.clear();
        self.cursor_position = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractional_scroll_moves_immediately_then_is_rate_limited() {
        let mut input = InputState::default();
        input.handle_event(&WindowEvent::Scroll(0.0, 0.1));
        assert_eq!(input.take_scroll_steps(1.0), 1);
        input.begin_frame();
        input.handle_event(&WindowEvent::Scroll(0.0, 0.1));
        assert_eq!(input.take_scroll_steps(1.05), 0);
        input.begin_frame();
        input.handle_event(&WindowEvent::Scroll(0.0, 0.1));
        assert_eq!(input.take_scroll_steps(1.11), 1);
    }

    #[test]
    fn scroll_keeps_reverse_motion_and_limits_device_spikes() {
        let mut input = InputState::default();
        input.handle_event(&WindowEvent::Scroll(0.0, 8.0));
        assert_eq!(input.take_scroll_steps(1.0), 3);
        input.begin_frame();
        input.handle_event(&WindowEvent::Scroll(0.0, -1.0));
        assert_eq!(input.take_scroll_steps(1.01), -1);
    }
}
