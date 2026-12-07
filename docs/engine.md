# Reutilizar `Engine`

`engine::Engine` es la capa de plataforma del proyecto: crea la ventana GLFW, mantiene el contexto OpenGL y ofrece utilidades comunes para entrada, reloj y presentación de frames. Está pensado para poder rodear un juego distinto sin arrastrar el estado de Odeug.

## Qué incluye

- Ventana centrada con OpenGL Core 3.3, compatibilidad forward y MSAA 4x.
- Carga de funciones OpenGL para el crate `gl`.
- Sondeo de eventos de teclado, caracteres, botones y rueda del ratón, cursor, foco, refresco y framebuffer.
- Sondeo de mandos/joysticks y cola de conexión/desconexión (hotplug).
- Pantalla completa en el monitor principal con restauración del tamaño y posición previos.
- Consultas de tamaño, reloj, FPS, VSync, título y modo de ventana.
- Control de viewport, depth test, face culling, blending, clear y swap de buffers.

`Engine` **no** administra escenas, cámara, input bindings, shaders, texturas, chunks ni el bucle de simulación. Esas partes deben vivir en el juego o en módulos reutilizables separados.

## Ciclo de vida

1. Crea `Engine` en el hilo principal. La llamada centra la ventana, activa el contexto y carga las funciones `gl`.
2. Crea los recursos GPU del renderer mientras el `Engine` sigue vivo.
3. En cada frame, procesa eventos, actualiza el juego usando `delta_seconds`, dibuja y llama a `present`.
4. Destruye primero los renderers/texturas/buffers y después `Engine`; el motor destruye la ventana/contexto antes de terminar GLFW.

La implementación actual usa un contexto GLFW y los punteros globales de `gl`; mantén las operaciones GLFW/OpenGL en el mismo hilo y usa una sola ventana `Engine` a la vez.

## Ejemplo de bucle

El proyecto ya depende de `glfw` y `glam`. Al reutilizar la biblioteca desde otro Cargo project, añade `odeug-rust` como dependencia de ruta y `gl` si el renderer va a hacer llamadas OpenGL directamente:

```toml
[dependencies]
odeug-rust = { path = "../ODEUG Rust" }
gl = "0.14"
```

```rust
use odeug_rust::{
    controls::Controls,
    engine::{Engine, Key, WindowEvent},
    input::InputState,
};

fn main() -> Result<(), String> {
    let mut engine = Engine::new("Mi juego", 1280, 720)?;
    let mut input = InputState::default();
    let mut controls = Controls::default();

    while !engine.should_close() {
        input.begin_frame();
        for (_, event) in engine.poll_events() {
            input.handle_event(&event);
            if let WindowEvent::FramebufferSize(width, height) = event {
                if width > 0 && height > 0 {
                    engine.resize_viewport(width, height);
                }
            }
        }

        // Primero eventos de hotplug, después snapshots y por último acciones.
        let joystick_events = engine.poll_joystick_events();
        let joysticks = engine.poll_joysticks();
        controls.update_gamepads(&joysticks, &joystick_events, &input);

        let delta_seconds = engine.delta_seconds();
        let actions = controls.resolve(&input, delta_seconds);
        if input.key_just_pressed(Key::Escape) || actions.back {
            engine.request_close();
        }
        // Actualiza aquí simulación, jugador y cámara con `actions`.

        engine.clear([0.04, 0.06, 0.10, 1.0]);
        // Dibuja aquí la escena con el contexto OpenGL actual.
        engine.present();
    }

    Ok(())
}
```

## API

| Función | Uso |
|---|---|
| `Engine::new(title, width, height)` | Crea la ventana/contexto; devuelve `Result` si GLFW falla. |
| `poll_events()` | Procesa la cola GLFW y devuelve los eventos con timestamp. |
| `poll_joystick_events()` | Vacía la cola de conexión/desconexión de mandos capturada por el callback de GLFW. |
| `poll_joysticks()` | Sondea las ranuras de joystick y devuelve nombre, GUID, botones, ejes, hats y estado de gamepad. |
| `should_close()` / `request_close()` | Consulta o solicita el cierre de la ventana. |
| `delta_seconds()` / `time_seconds()` / `frames_per_second()` | Delta limitado a 0,1 s, reloj monotónico y FPS medidos en ventanas de un segundo. |
| `is_key_down()` / `is_mouse_button_down()` | Consulta estado mantenido directamente en GLFW. |
| `is_fullscreen()` / `set_fullscreen()` / `toggle_fullscreen()` | Consulta, activa o alterna pantalla completa; salir restaura geometría de ventana. |
| `set_cursor_captured()` / `cursor_position()` | Captura el ratón para cámara o devuelve el cursor a la interfaz. |
| `window_size()` / `framebuffer_size()` / `set_window_size()` | Consulta y cambia dimensiones; usa framebuffer para viewport HiDPI. |
| `set_title()` / `set_vsync()` | Cambia título y sincronización vertical. |
| `set_viewport()` / `resize_viewport()` | Cambia el viewport OpenGL. |
| `set_depth_test()` / `set_face_culling()` / `set_alpha_blending()` | Configura estados OpenGL habituales. |
| `gl_string()` | Obtiene información del driver, como `gl::VERSION` y `gl::RENDERER`. |
| `clear()` / `present()` | Limpia color/profundidad y presenta el frame. |

Para entrada por eventos (pulsación/liberación, rueda y delta del cursor), usa `InputState` junto con `poll_events`. `Engine::new` activa el sondeo de scroll de GLFW; sin esa opción GLFW no entrega eventos `WindowEvent::Scroll`. Las consultas directas de `Engine` solo responden si la tecla o botón está mantenido.

## Eventos y entrada

`poll_events()` debe llamarse una vez al principio de cada frame. Devuelve los
eventos acumulados desde la llamada anterior y no vuelve a entregarlos. Además
del sondeo de eventos, `is_key_down` y `is_mouse_button_down` consultan el estado
mantenido de GLFW; para flancos de pulsación usa `InputState`, que conserva los
estados del frame anterior.

La captura del cursor es independiente de los menús: el juego decide cuándo
llamar a `set_cursor_captured(true)` (cámara en primera persona) y cuándo
liberarlo para que el sistema operativo vuelva a mostrar el puntero. Al cambiar
de pantalla o de foco, procesa primero los eventos y después ajusta el modo del
cursor para no perder clics del mismo frame.

Los eventos `FramebufferSize` son la fuente fiable para el viewport. En pantallas
HiDPI el tamaño lógico de la ventana y el framebuffer pueden diferir; usa
`resize_viewport(width, height)` sólo con las dimensiones físicas del framebuffer.

## Mandos y joysticks

`Engine::new` registra un callback de joystick que acumula las conexiones y
desconexiones en una cola segura entre el callback de GLFW y el bucle de juego.
`poll_joystick_events()` devuelve y vacía esa cola; debe llamarse después de
`poll_events()` para incluir los cambios del frame actual. Los eventos indican la
ranura `JoystickId` y si el dispositivo se ha conectado o desconectado, lo que
permite hotplug real sin reiniciar la ventana.

`poll_joysticks()` recorre las dieciséis ranuras de GLFW y devuelve un
`JoystickSnapshot` por cada dispositivo presente:

- `name` y `guid`: identificación reportada por el sistema operativo.
- `is_gamepad` / `gamepad_name`: si GLFW reconoce el dispositivo con un mapping
  estándar.
- `buttons`, `axes` y `hats`: lectura cruda para mandos HID, USB o Bluetooth que
  no tienen mapping.
- `gamepad`: `GamepadState` normalizado (`get_button_state`/`get_axis`) cuando
  existe mapping.

El motor no decide qué botón salta ni qué eje mueve la cámara; eso vive en la
capa de controles del juego (`src/controls.rs`, explicada en
[`docs/controls.md`](controls.md)). El motor sólo entrega lecturas físicas y
eventos. `Engine::new` habilita `JoystickHatButtons` para que las
crucetas antiguas sigan apareciendo también como botones, pero `hats` conserva
la máscara original. GLFW no garantiza mapping para todos los dispositivos: la
capa de controles debe usar la lectura cruda como respaldo y documentar que el
mapeo genérico es heurístico.

## Pantalla completa y VSync

`set_fullscreen(true)` guarda la posición y el tamaño actuales de la ventana,
consulta el modo de vídeo del monitor principal y mueve la ventana a ese monitor
con su resolución y refresco. `set_fullscreen(false)` restaura la geometría
guardada y recalcula el viewport con el framebuffer resultante. Si no hay monitor
principal o no se puede leer su modo, la operación devuelve `Err` y no cambia el
estado.

`toggle_fullscreen()` invierte el modo actual. `is_fullscreen()` consulta el modo
de ventana de GLFW, no una bandera interna, por lo que sigue siendo correcto si el
sistema operativo cambia el modo por su cuenta. VSync se controla aparte con
`set_vsync`; el motor arranca con `SwapInterval::Sync(1)`. Algunos drivers ignoran
la petición o la aplican sólo a la siguiente ventana/contexto.

## Estados OpenGL iniciales

`Engine::new` deja el contexto en un estado utilizable por un renderer 3D:

- viewport ajustado al framebuffer inicial;
- `DEPTH_TEST`, `CULL_FACE`, `BLEND` y `MULTISAMPLE` activados;
- blending alfa con `SRC_ALPHA, ONE_MINUS_SRC_ALPHA`;
- VSync activado;
- funciones OpenGL cargadas con `gl::load_with` después de hacer actual el
  contexto.

El motor no fija la función de profundidad, el orden de caras ni el tamaño de
punto. Si un pase necesita otro estado (por ejemplo, desactivar depth write para
translúcidos), el renderer debe restaurarlo antes de devolver el control.

## FPS y reloj

`time_seconds()` es el reloj monotónico de GLFW. `delta_seconds()` usa
`std::time::Instant`, limita el resultado a 0,1 s y actualiza el instante de
referencia; no debe llamarse dos veces en el mismo frame si el juego espera el
mismo delta.

`frames_per_second()` se actualiza dentro de `present()`: cuenta frames y cada
segundo calcula la media redondeada. Por eso el primer valor puede ser 0 y el
valor sólo cambia después de presentar. No es una medida de simulación, sino de
frames presentados.

## Contexto y límites

- `delta_seconds()` limita cada resultado a 0,1 s. No sustituye a un acumulador de paso fijo si el juego requiere simulación determinista.
- Las dimensiones de ventana son coordenadas lógicas; framebuffer son píxeles físicos y pueden diferir en HiDPI.
- El motor configura depth test, face culling, blending alfa y multisampling al iniciar.
- `frames_per_second()` se actualiza al llamar a `present()` y devuelve la última ventana de medición completa.
- Las funciones `gl` requieren un contexto actual y recursos GPU deben destruirse antes de la ventana.
- El atlas `TextureAtlas` y el renderer de chunks pertenecen al juego Odeug, no a la capa genérica `Engine`.
- La pantalla completa usa siempre el monitor principal; no hay selección de monitor, remapeo de controles ni soporte de varias ventanas.
- `Engine` no implementa `Drop` propio: el orden de declaración de sus campos garantiza que la ventana se destruya antes que GLFW. No muevas esos campos ni mantengas recursos GPU en el juego después de destruir el motor.
