# ODEUG Rust

Reescritura en Rust del juego voxel Odeug.

## Estado

`src/engine.rs` empieza a reemplazar la capa de ventana y OpenGL que actualmente proporciona LWJGL. `src/input.rs` acumula el estado de entrada por frame. El port sigue en fase de prototipo.

## Base técnica inicial

- `glfw`: ventana, eventos de texto/teclado/ratón, fullscreen y contexto OpenGL.
- `gl`: bindings OpenGL para conservar inicialmente el renderizador y los shaders GLSL.
- `glam`: contenedor de matrices para subirlas a OpenGL; las rutas JOML de vista/proyección viven en `src/joml.rs`.

`Engine` crea y centra una ventana 1024×576 con contexto OpenGL Core 3.3, carga los punteros OpenGL mediante GLFW, procesa eventos de texto, teclado, ratón y rueda, y configura depth test, culling, blending alfa, MSAA y VSync. F11 alterna pantalla completa y restaura la geometría de ventana al salir. El título muestra los FPS medidos en intervalos de un segundo. El menú principal abre selección/creación de mundos; la lista escanea `worlds/*.odeug`, ordena por última modificación, permite elegir, jugar, crear y borrar partidas, y se refresca al volver al título. Escape o el botón Start del mando abren/cierran la pausa; B/Circle queda para volver y cancelar. El dashboard de pausa tiene cuatro pestañas: Game, Options, Video e Input; la antigua pestaña World fue eliminada. Options ajusta el FOV, Video ajusta VSync, resolución y nubes, e Input reúne sensibilidad de ratón/cámara, inversión de ejes, reasignación de teclas/botones/ejes, zona muerta, umbral de gatillo, layout de mando y restauración de valores por defecto en seis páginas. La resolución recorre presets con clic en la mitad izquierda/derecha y el botón de nubes cicla `OFF → Fast → Fancy → OFF`. El formulario permite elegir nombre, semilla y tipo (`Flat World` o `Normal World`; el valor por defecto es normal). La semilla vacía se genera aleatoriamente; el texto se interpreta como entero o mediante el mismo hash FNV-1a de Java. `config/client.properties`, junto a `worlds`, guarda `fovDegrees`, `showClouds` y `use3DClouds` con las mismas claves que Java y conserva las demás claves del archivo. `config/input.json` guarda las asignaciones y preferencias de entrada; si falta o está corrupto, se usan los valores por defecto. Los chunks se guardan en un archivo versionado bajo la carpeta de datos del usuario (`ODEUG_DATA_DIR` permite cambiarla); un sidecar `*.world.json` conserva nombre, semilla, tipo, generador, ruta de configuración procedural y spawn. El inventario de pantallas y controles pendientes está en [`docs/menus.md`](docs/menus.md).

El jugador tiene movimiento terrestre con WASD, ratón, salto con Espacio, sprint con Ctrl y vuelo creativo tipo Minecraft: doble toque de Espacio lo activa o desactiva, Espacio asciende, Shift desciende y el sprint duplica la velocidad, con una velocidad base moderada (unos 7.5 bloques/s) para que no resulte incontrolable. Las teclas 1–9/0 y la rueda seleccionan las diez ranuras; el clic izquierdo, el gatillo derecho o X/Cuadrado rompen y el clic derecho, los gatillos/hombros o Y/Triángulo colocan el bloque seleccionado. Los mandos se leen con GLFW: mapping estándar cuando existe (Xbox, DualShock/DualSense, Switch Pro) y botones/ejes crudos como respaldo para HID genéricos. El stick izquierdo mueve de forma analógica, el derecho gira la cámara, A/Cross salta y confirma, B/Circle vuelve, la cruceta navega menús y los gatillos son analógicos con umbral configurable. X/Cuadrado usa, Y/Triángulo y los hombros ejecutan la acción secundaria, L3 corre y Start/Options pausa. En Switch Pro se respeta la etiqueta impresa: `A` (derecha) salta/acepta y `B` (abajo) vuelve, sin el intercambio posicional de GLFW. El hotplug se procesa con el callback de GLFW; con varios mandos se activa el que tenga movimiento reciente y el dispositivo activo decide las etiquetas contextuales del menú. El detalle de la capa universal de entradas está en [`docs/controls.md`](docs/controls.md). Los mundos planos y procedurales se generan por streaming alrededor del jugador en anillos Chebyshev, con presupuesto de chunks por frame y descarga con histéresis; los límites de chunk ocultan las caras compartidas y solo se remallan los chunks afectados. Las texturas viven como PNG individuales en `assets/textures`; `assets/blocks.json`, `assets/font/font.json`, `assets/block_menu.json` y `assets/hotbar.json` conservan las coordenadas de los atlas originales.

En los mundos NoBoxel no hay bloques ni hotbar: `src/world/no_boxel_plane.rs` mantiene un terreno de césped infinito dividido en chunks de 16 unidades que se cargan y descargan alrededor del jugador. Las alturas esculpidas viven en una rejilla dispersa de paso 0.25 y cada chunk se malla con dos niveles de detalle: 1.0 por defecto y 0.25 en cuanto el pincel lo toca, de modo que la geometría extra aparece solo donde se esculpe, al estilo dyntopo de Blender. El clic derecho (acción `Place`) añade una cúpula esférica y, mantenido, repite el trazo; el clic izquierdo (`Use`) cava con el mismo pincel y también repite mientras se mantiene pulsado. Shift + rueda del ratón agranda o reduce el radio del pincel entre 0.5 y 16 unidades. El raycast de interacción recorre la superficie real, el círculo del pincel sigue el relieve y el jugador se ajusta a la altura esculpida bajo sus pies.

La interfaz Rust ya incluye splash, título con recursos originales, selector/creación inicial, pausa con Game/Options/Video/Input y opciones básicas. El render incluye un cielo atmosférico físico (Rayleigh/Mie/ozono) y nubes volumétricas con ruido Perlin-Worley, portados de SmartCore a OpenGL 3.3, además de sol/luna/eclipse con los cálculos de Java. Aún no reproduce todos los paneles y comportamientos Java; el estado detallado y los pendientes están en [`docs/menus.md`](docs/menus.md) y el plan de terminación en [`PLAN_RUST.md`](PLAN_RUST.md).

La guía para reutilizar `Engine` en otros proyectos está en [`docs/engine.md`](docs/engine.md).

El estado y los controles de los menús Rust están en [`docs/menus.md`](docs/menus.md).

El formato provisional de guardado está descrito en [`docs/world_format.md`](docs/world_format.md).

El audio y la carga de recursos se decidirán al portar esos sistemas, después de comprobar sus formatos y comportamiento en el juego actual.

## Texturas

Las hojas originales (`texture.png`, `block_menu.png`, `hotbar.png`,
`font/font.png` y `fire.gif`) se conservan como fuente, pero el juego carga los
recortes individuales:

- `assets/textures/blocks/`: una imagen por entrada de `blocks.json`. El atlas
  de chunks se recompone en memoria manteniendo las mismas UV.
- `assets/textures/fire/`: los 12 frames de fuego ya escalados y con alfa.
- `assets/textures/font/`: un PNG por glifo (`ascii_033.png`, etc.).
- `assets/textures/block_menu/`: el fondo `panel.png` y los iconos
  `item_XX.png`/`hotbar_XX.png`.
- `assets/textures/hotbar/`: `slot_XX.png`, `selector.png`, `hotbar_base.png` y
  `face.png`. La hotbar todavía se dibuja por código, así que estas piezas
  quedan extraídas pero no se cargan en tiempo de ejecución.

Para regenerar todos los recortes después de cambiar una hoja original:

```sh
cargo run --example split_textures
```

Las pruebas `split_*` comprueban que los PNG individuales reproducen los atlas
originales y los frames de fuego de referencia de Java.

## Ejecutar

Con Cargo directamente:

```sh
cargo run
```

En Windows, el lanzador `run.ps1` compila y ejecuta el juego desde la carpeta
del proyecto y reenvía sus argumentos a Cargo:

```powershell
.\run.ps1
.\run.ps1 --release
.\run.ps1 -- --opcion-del-juego
```

Si PowerShell bloquea el script por la política de ejecución:

```powershell
powershell -ExecutionPolicy Bypass -File .\run.ps1
```

En macOS/Linux se mantiene `./run.sh`.

### Distribución portable

El binario resuelve la carpeta `assets/` en tiempo de ejecución: primero usa la
que está junto al ejecutable, después la del directorio padre (por si el `.exe`
va en `bin/`) y, si no existen, cae a la raíz del proyecto para desarrollo con
`cargo run`. La variable de entorno `ODEUG_ASSETS_DIR` permite forzar otra
carpeta de recursos, por ejemplo:

```powershell
$env:ODEUG_ASSETS_DIR = "D:\Odeug\assets"
.\odeug-rust.exe
```

Por eso una release puede descomprimirse en cualquier ruta: no contiene rutas
absolutas de la máquina que la compiló.

## Referencia

El inventario de llamadas LWJGL está en [`docs/lwjgl_inventory.md`](docs/lwjgl_inventory.md).
