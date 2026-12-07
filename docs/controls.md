# Sistema universal de controles

La entrada física y las acciones del juego están separadas. `InputState` sigue
siendo la lectura de teclado y ratón, `engine::Engine` entrega snapshots y
eventos de joystick de GLFW, y `controls::Controls` produce un único
`ActionState`. El jugador y los menús consumen ese estado; no consultan teclas ni
botones concretos salvo las compatibilidades explícitas de las pruebas Java.

## Capas y responsabilidades

| Módulo | Responsabilidad |
|---|---|
| `src/engine.rs` | Ventana, GLFW, callback de hotplug y lectura cruda/normalizada de mandos. No decide qué botón hace qué. |
| `src/input.rs` | Estado acumulado por frame de teclado, ratón, rueda y flancos de pulsación. |
| `src/controls.rs` | Bindings, zonas muertas, gatillos, inversión, detección de dispositivo, captura de reasignación y persistencia. |
| `src/player.rs` | Consume `ActionState` para movimiento, cámara, salto, agachado y sprint. |
| `src/main.rs` | Orden del frame, menú `Input`, paginación y guardado automático. |
| `src/ui.rs` | Dibujo de seis filas y detección de clics con bounds compartidos. |

## Orden dentro de cada frame

1. `input.begin_frame()` limpia flancos y delta del cursor.
2. `engine.poll_events()` y `input.handle_event(...)` procesan teclado/ratón.
3. `engine.poll_joystick_events()` y `engine.poll_joysticks()` entregan el hotplug
   y el estado físico de los mandos.
4. `controls.update_gamepads(...)` elige el mando activo y actualiza los flancos
   de botones/ejes.
5. Si hay una reasignación pendiente, `take_captured_source(...)` consume la
   entrada; mientras captura, las acciones del frame son `ActionState::default()`
   para que un clic o pulsación no mueva al personaje ni active otra fila.
6. `controls.resolve(&input, dt)` combina teclado, ratón, botones y ejes.
7. El jugador y los menús leen sólo las acciones resultantes.

`dt` se usa únicamente para convertir la deflexión del stick derecho en píxeles
equivalentes de cámara. El movimiento analógico se entrega como un eje
normalizado `-1..1` y la física conserva el orden `f32`/`f64` de Java. La
sensibilidad de ratón persistida se copia a `Player`, que aplica después el
factor histórico `0.05 + mouse_sensitivity * 0.45`.

## Acciones predeterminadas

| Acción | Teclado/ratón | Mando |
|---|---|---|
| Move Forward / Back / Left / Right | W/S/A/D | Stick izquierdo (Y negativo = delante) |
| Jump | Espacio | A / Cross |
| Sneak | Mayús izquierda | Sin botón asignado |
| Sprint | Ctrl izquierdo | Stick izquierdo pulsado (L3) |
| Use (interactuar/romper) | Clic izquierdo | X / Cuadrado y gatillo derecho (RT/R2) |
| Place (secundario/colocar) | Clic derecho | Y / Triángulo, L1/LB, R1/RB y gatillo izquierdo (LT/L2) |
| Menu Up / Down / Left / Right | Flechas | Cruceta o stick izquierdo |
| Confirm | Enter | A / Cross |
| Back | Sin tecla | B / Circle |
| Pause | Escape (atajo global fijo) | Start / Options |

Cada botón de partida dispara una sola acción: `A`/Cross salta, `B`/Circle
vuelve, `X`/Cuadrado usa, `Y`/Triángulo y los cuatro hombros/gatillos ejecutan la
acción secundaria, `L3` corre y `Start`/Options pausa. `A`/Cross también
confirma en menús, pero el salto y la confirmación se consumen en pantallas
distintas. `R3`/`RS` no tiene aún una acción de «centrar cámara» en el port y no
dispara ninguna otra acción; `F5` sigue alternando la vista en tercera persona
como en Java.

Una acción puede tener simultáneamente un origen de teclado/ratón y otro de
mando. `assign` sustituye sólo el origen de la misma clase, por lo que
reasignar `Jump` con `Q` no borra el botón A del mando. `Back` sólo cancela y
vuelve atrás; la pausa se abre y se cierra con `Pause` (Start) o Escape.

## Mandos

- Si GLFW tiene mapping, se leen `GamepadButton`/`GamepadAxis` normalizados.
  Esto cubre Xbox 360/One/Series, DualShock 3/4, DualSense/Edge, Switch Pro y
  cualquier dispositivo presente en la base de datos de GLFW.
- Sin mapping se usan `buttons`, `axes` y `hats` crudos. Las utilidades de
  Windows numeran desde 1, pero la lectura interna es 0-based:
  - Switch: `Y=0 (1)`, `B=1 (2)`, `A=2 (3)`, `X=3 (4)`, `L=4 (5)`, `R=5 (6)`,
    `ZL=6 (7)`, `ZR=7 (8)`, `Minus/Select=8 (9)`, `Plus/Start=9 (10)`,
    `L3=10`, `R3=11`, `Home=12`.
  - Posicional estándar (Xbox/genérico): `A=0`, `B=1`, `X=2`, `Y=3`, `LB=4`,
    `RB=5`, `Back=6`, `Start=7`, `Guide=8`, `L3=9`, `R3=10`.
  La cruceta se lee de `hats`. En Switch, `ZL`/`ZR` se convierten además en eje
  de gatillo a fondo; en los demás, `7`/`8` no se reinterpretan porque son
  `Start`/`Guide`. Si un clon de Switch se detecta como `Generic`, basta poner
  `Layout: Nintendo` en la página `Gamepad` para aplicar el orden Switch.
- La familia (`Xbox`, `PlayStation`, `Nintendo`, `Generic`) se detecta por nombre
  y GUID y cambia las etiquetas (`A`, `Cross`, `Circle`, `L1`, etc.). En Nintendo
  los botones lógicos siguen la etiqueta impresa: `A` (derecho) salta y acepta,
  `B` (inferior) vuelve y agacha, y `X`/`Y` también respetan su posición impresa.
  Sin ese ajuste, GLFW entregaría el botón inferior como `A`, que en Switch es
  `B`. `Layout` puede forzar la familia cuando el backend no distingue modelos;
  afecta a etiquetas y al intercambio de botones, no a los ejes de GLFW.
- Los sticks aplican zona muerta radial con reescalado, de modo que la zona
  muerta elimina deriva sin crear un salto al cruzarla. Los gatillos aceptan
  rangos `-1..1` y `0..1`, normalizan `-1` a reposo y escalan desde el umbral.
- Los gatillos en reposo de GLFW (`-1`) **no** cuentan como actividad. Si hay
  varios mandos, se elige el que tenga mayor actividad normalizada; uno inactivo
  no desplaza al teclado ni al mando que se estaba usando.
- El hotplug llega por el callback de GLFW y se consume en el mismo frame. Al
  desconectar el mando activo se vuelve a teclado/ratón sin reiniciar la ventana.

## Pestaña `Input`

El panel mantiene la geometría de Java y muestra seis filas: cabecera de estado,
cuatro controles y `Done`. Los lados izquierdo/derecho de la cabecera cambian de
página; las flechas y la cruceta también navegan por acciones de menú.

| Página | Contenido |
|---|---|
| 0 · Mouse & Camera | Sensibilidad de ratón, sensibilidad de cámara, Invert X, Invert Y. |
| 1 · Movement | Reasignación de Forward, Back, Left, Right. |
| 2 · Actions | Reasignación de Jump, Sneak, Sprint, Use. |
| 3 · Gamepad | Reasignación de Place, Deadzone, Trigger Threshold, Layout. |
| 4 · Menu | Reasignación de Confirm, Back, Menu Up, Menu Down. |
| 5 · Menu & System | Reasignación de Menu Left, Menu Right, Pause y Restore Defaults. |

Al pulsar una fila de reasignación, la siguiente tecla, botón de ratón, botón de
mando o deflexión de eje significativa se asigna a esa acción. Escape cancela.
Los cambios se guardan de inmediato en `config/input.json`, independiente de
`config/client.properties`. Un archivo ausente, corrupto o con valores fuera de
rango se sustituye por los valores por defecto sin impedir el arranque.

## Archivos modificados

- `src/engine.rs`, `docs/engine.md`: callback de joystick, snapshots y orden de
  sondeo.
- `src/input.rs`: iteradores de flancos de teclado y ratón.
- `src/controls.rs`: capa de acciones, bindings, mandos, persistencia y pruebas.
- `src/player.rs`: consumidores de `ActionState` sin alterar la física Java.
- `src/main.rs`, `src/ui.rs`: integración, páginas de `Input` y captura segura.
- `tools/input_e2e.ps1`: verificación en ventana real.
- `README.md`, `docs/menus.md`, `MIGRATION_STATUS.md`: estado y limitaciones.

## Verificación y límites

Las pruebas unitarias cubren movimiento teclado/mando, progresión analógica,
zona muerta y deriva, gatillos y flancos, inversión de cámara, captura de tecla,
botón y eje, cancelación con Escape, Start como pausa sin que B la active,
mapeo de Nintendo por etiqueta impresa, orden crudo 0-based (`A`=2, `B`=1,
`Start`=9 en Switch; `Start`=7 en posicional), exclusividad de cada botón de
partida, hotplug, varios mandos, cambio de dispositivo, navegación de menús con
ambos dispositivos y round-trip de JSON.
`tools/input_e2e.ps1` abre el juego en ventana, captura las seis páginas,
comprueba que sus regiones de contenido son distintas, reasigna `move_forward`
a `Q`, relanza con el mismo directorio y confirma que el binding sobrevive a una
nueva escritura de la configuración. Con `-CheckPauseMenu` recorre además todas
las tarjetas y botones del dashboard: reanudar, Options, FOV, escala GUI, Done,
pestañas Game/Options/Video/Input, VSync, nubes, resolución y volver al título,
comprobando las transiciones y los valores persistidos.

No se ha probado hardware de mando real en este entorno: las pruebas usan
snapshots simulados. El mapping crudo de HID usa el orden declarado arriba, pero
sigue siendo una convención: un mando con otra numeración puede necesitar
reasignación, y no hay calibración por dispositivo, force feedback ni
giroscopio. `ALL_KEYS` serializa códigos de variante y no pretende ser
exhaustiva con las variantes `_` de GLFW.
