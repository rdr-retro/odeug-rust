# Estado de la migración Java → Rust

Actualizado: 2026-12-02

## Alcance y criterio

La referencia de ejecución es el proyecto Gradle `../odeug`, con `Odeug` como
punto de entrada. El juego incluye 143 clases Java de producción y 12 clases de
prueba. Las herramientas de autoría bajo `odeug gdk/`, el launcher bajo
`Odeug Launcher/` y la aplicación `dashboard java/` son proyectos separados;
quedan registrados como alcance aplazado, no como migrados. Las clases `gdk.*`
ubicadas dentro de `odeug/src/main/java` también quedan inventariadas, pero no
se consideran parte del bucle de juego hasta comprobar sus puntos de entrada y
uso desde `Odeug`.

No se declara un porcentaje global: todavía no hay una matriz de escenarios
ejecutada en ambos programas. Compilar no demuestra equivalencia.

## Arquitectura Java examinada

- `Odeug.main` procesa `--skin=`, crea `Odeug` y llama a `run`; `run` carga
  preferencias/configuración, crea GLFW/OpenGL, ejecuta `loop` y libera recursos
  en `finally`. El bucle separa actualización fija (`MS_PER_TICK`) y render.
- `player.*` contiene jugador, capacidades, entrada, reglas, hambre, vectores,
  AABB y resultados de raycast.
- `world.*` contiene acceso y chunks, streaming/gestión, generación plana y
  procedural, fluidos, nubes y persistencia versionada con índice SQLite y blobs.
- `lighting.*`, `time.*`, `AtmosphereManager`, `CelestialRenderer`, partículas,
  audio, shaders, fuentes y render de jugador implementan sistemas visuales y
  de simulación conectados al cliente.
- El build usa Java 17 como bytecode, LWJGL 3.3.3 (GLFW/OpenGL/OpenAL/STB), JOML,
  SQLite JDBC, Gson y JLayer. El lanzamiento por defecto es `Odeug`.
- Se localizaron 12 clases de test Java: `IlluminationSettingsControllerTest`,
  `LegacySkyLightCurveTest`, `LightDataPackingTest`, `TimeSystemTest`,
  `LightingSurfaceTest`, `WorldManagerChunkStreamingTest`,
  `WorldManagerPipelineDiagnosticsTest`, `WorldManagerSpawnResolutionTest`,
  `LegacyGenLayerConfigIOTest`, `LegacyGenLayerSamplerTest`,
  `ChunkSerializerTest` y `WorldSaveManagerTest`.
- Baseline Java ejecutado el 3/12/2026 con
  `.\gradlew.bat test "-Dorg.gradle.java.home=C:\\Program Files\\Java\\jdk-26"`
  (el `org.gradle.java.home` de `gradle.properties` apunta a una ruta de macOS):
  `WorldManagerPipelineDiagnosticsTest` no compila porque llama a
  `debugPipelineSummary()`, `debugPipelineLatencySummary()`,
  `debugRecentPipelineEvents(int)`, `debugDuplicateGenerationTakeovers()` y
  `debugSyncLightingOverlaps()`, métodos que no existen en el `WorldManager`
  actual. Excluyendo temporalmente esa clase corren 19 pruebas y falla una:
  `LegacySkyLightCurveTest.keepsNightClearlyDarkerThanDay` espera nivel 2 de
  noche, pero la propia implementación Java devuelve 4
  (`MIN_GLOBAL_SKY_LIGHT = 4.0f`); el test está desactualizado. Las otras 18
  pasan. El port Rust sigue la implementación (`4.0`), no la aserción vieja.
  Todavía no hay un ejecutor comparativo Java/Rust automatizado.

## Clases y funcionalidades analizadas

Análisis inicial de arquitectura y ubicación (no equivale a revisar línea por
línea todas las clases):

| Área Java | Clases examinadas | Estado Rust / diferencia principal |
| --- | --- | --- |
| Arranque y cliente | `Odeug`, `HelloWorld` | `main.rs`, `engine.rs`, `ui.rs`; flujo de menús parcial. El selector de mundos ya escanea, ordena, abre, crea y borra partidas reales; `HelloWorld` es demo autónoma, no juego. |
| Jugador | `Player`, `PlayerAbilities`, `PlayerInput`, `GameRules`, `FoodData`, `AABB`, `HitResult`, `Vec3`, `RaycastResult`, `PlayerModel`, `PlayerPose` | `player.rs`, `camera.rs`, `input.rs`; porta posición/velocidad `double` y ecuaciones de movimiento, colisión, sprint, vuelo y supervivencia por tick. El cotejo `player_movement` compara 1820 ticks con referencia Java en nueve escenarios (plano, angulado, obstáculos, agachado, vuelo, agua, lava, salto esprintando y nieve) y da diferencia cero; faltan estados visuales/sonoros, poses/modelo y serialización equivalente. |
| Mundo/chunks | `WorldManager`, `Chunk`, `BlockAccess`, `ChunkDirtyReason`, `ChunkStreamState`, `ChunkDebugRenderer` | `voxel_world.rs`, `chunk.rs`, `renderer.rs`, `streaming.rs`; Rust mantiene chunks 3D, radios Chebyshev, generación por presupuesto de frame, descarga con histéresis y remallado incremental. Falta concurrencia, estados de guardado/luz y diagnósticos equivalentes. |
| Generación | `ChunkGenerator`, `FlatChunkGenerator`, `WorldType`, `OdeugProceduralChunkGenerator`, `ProceduralNoise`, `BiomeSurfaceRule`, `SurfaceRuleResolver`, `LegacyGenLayerSampler` y `world.generation.procedural.config.*` | `generation/legacy.rs`, `noise.rs`, `surface.rs`, `flat.rs`, `procedural.rs` y `generation_config.rs`; se portaron semillas, flat, procedural Legacy, árboles, estructuras, spawn y configuración JSON con fixture bloque a bloque. |
| Persistencia | `WorldPersistenceService`, `WorldSaveManager`, `WorldBootstrap`, `WorldFolderLayout`, `WorldMetadata`, `ChunkSerializer`, `PlayerSerializer`, `RegionBlobStore`, `SqliteWorldIndex`, snapshots, versiones, errores y codecs de `world.persistence.*` | `VoxelWorld::save/load` tiene formato binario propio y checksum; `world/metadata.rs` guarda un sidecar JSON con nombre, semilla, tipo, generador, config procedural y spawn. `world/browser.rs` lista, ordena y borra el conjunto `.odeug` + sidecars. Incompatible con partidas Java y faltan SQLite/regiones/estados de jugador. |
| Luz | Todas las clases `lighting.*`: motores normal/legacy, propagación, AO, datos, curvas, ajustes y recarga | `lighting.rs` porta constantes, datos empaquetados, curvas legacy, propagación normal/legacy, AO, muestreo de caras/plantas y ajustes de iluminación. `LightingFixture` y `LegacySamplerFixture` comparan contra Java; falta integrar la textura de luz y los pases visuales completos en el renderer. |
| Tiempo/ambiente | Clases `time.*`, `AtmosphereManager`, `CelestialRenderer`, `world.clouds.CloudManager` | `time.rs` porta reloj, configuración, `SplittableRandom`, ciclo celeste y eclipses con fixtures bit a bit. `world/atmosphere.rs` porta `AtmosphereManager` y la parte pura de `LightingManager`; `AtmosphereFixture` compara cielos, niebla, nubes, luz celeste y muestreo vanilla. `world/celestial.rs`, `world/clouds.rs` y `world/sky_renderer.rs` portan geometría, alfas y pases GPU de sol/luna/eclipse y nubes planas/3D, con `celestial_cloud.jsonl` bit a bit. |
| Interacción/UI | `WorldInteractionHandler`, `gui.HotbarGuiRenderer`, `FontRenderer` | `ui.rs` y `main.rs`; paleta/hotbar cableadas, falta cotejo visual y de eventos contra Java. |
| Efectos/sonido | `particles.*`, `audio.*`, `PlayerArmRenderer`, `OdeugFireAtlasSupport`, `OdeugShaderSources`, `LightingManager` | Sin equivalentes funcionales completos Rust. |
| Comandos | `comands.CommandConsole`, `CommandDispatcher` | Sin consola/dispatcher Rust. |
| GDK integrado | clases `gdk.*` de dominio, ejecución, catálogo, serialización, assets y vistas | No portadas; no se ha establecido todavía cuáles son dependencias del juego distribuido y cuáles herramientas. |

### Lectura directa registrada en esta fase

- `Odeug.java`: `main`, `run` e inicialización de ventana; se localizaron loop,
  ticks fijos y actualización de fluidos por búsqueda de referencias.
- `Player.java`: estado y constantes principales, construcción de `PlayerInput`,
  `tick`, sprint/vuelo, `moveRelative`, `travelGrounded/Flying/InFluid`, `move`,
  colisión `AABB` y vectores de vista; el resto de la clase (poses, modelo,
  serialización) aún no se ha analizado método a método. El movimiento
  —incluidos vuelo, agua, lava, salto esprintando, agachado en borde y nieve— se
  contrastó con `tools/ref/PlayerMovementFixture.java`.
- `world.fluid.FluidPhysics`, `FluidInstance` y `FluidType`: cola prioritaria,
  ticks diferidos, propagación vertical/horizontal, niveles codificados en IDs,
  interacción agua/lava y tasas de actualización. Se portó una primera
  implementación; falta cotejo ejecutado y ampliar los casos de frontera.
- `WorldManager`: `getBlock/setBlock`, notificación de cambios a fluidos y
  reglas de capas/culling relevantes. Falta examinar generación, streaming,
  luz y persistencia método a método.
- `VoxelWorld`, `Player` Rust, `build.gradle` y módulos Rust: inspección de la
  arquitectura y de las restricciones ya documentadas.

### Estado por clase de alto nivel

Las clases cuyo comportamiento puro está verificado contra Java son
`time.TimeSystem`/`CelestialCycle`/`EclipseController`/`TimeConfig` mediante
`time.jsonl`, `AtmosphereManager` y las funciones puras de `LightingManager`
mediante `atmosphere.jsonl`, las curvas/datos/propagación de `lighting.*`
mediante `lighting.jsonl` y `legacy_sampler.jsonl`, la cámara/FOV/efectos
mediante `camera.jsonl` y `camera_effects.jsonl`, `CelestialRenderer` con
`CloudManager` mediante `celestial_cloud.jsonl`, la carga de ajustes de
cliente mediante `client_settings.jsonl`, la resolución de semillas mediante
`world_seeds.jsonl` y los chunks procedurales/spawn mediante
`procedural_chunks.jsonl`. Siguen sin equivalencia completa el streaming
concurrente, la persistencia Java, el audio y el resto de la UI.

Archivos Rust con un equivalente parcial implementado: `main.rs` (`Odeug`),
`engine.rs` (ciclo de ventana), `input.rs`, `camera.rs`, `player.rs` (`Player`),
`time.rs`, `lighting.rs`, `world/atmosphere.rs`, `ui.rs`, `world/chunk.rs`
(`Chunk`), `world/voxel_world.rs` (`WorldManager` parcial),
`world/renderer.rs` y `world/texture_atlas.rs`.

Inventario de producción: 143 archivos `.java` en `odeug/src/main/java`.
Inventario de pruebas: 12 archivos `.java` en `odeug/src/test/java`.
La lista exacta puede regenerarse con `find` en esas rutas; las tablas de arriba
son agrupaciones arquitectónicas y no afirman revisión individual completa.

## Módulos Rust existentes

`engine`, `input`, `controls`, `camera`, `client_settings`, `player`, `time`,
`lighting`, `joml`, `generation`, `generation_config`, `ui`,
`world::{atmosphere,block,celestial,chunk,clouds,fluid,metadata,renderer,sky_renderer,
streaming,texture,texture_atlas,voxel_world}` y `main`. El mundo direcciona chunks en `(cx, cy, cz)`
y `VoxelWorld::block_at/edit_block` ya aceptan cualquier `cy`; el streaming genera
columnas con los radios verticales del generador, descarga con histéresis y el
guardado v2 incluye la coordenada Y (el v1 se sigue leyendo). La persistencia
Rust no abre los formatos Java. La búsqueda de `TODO`, `FIXME`, `todo!`,
`unimplemented!` y `stub` en código Rust no detectó marcadores de
implementación; esto no elimina las funcionalidades ausentes descritas aquí.

## Trabajo Rust ejecutado en esta fase

- Se revisaron el `build.gradle`, el punto de entrada y el ciclo de vida de
  `Odeug`, el inventario de clases y la estructura de módulos Rust.
- Se reestructuró `PLAN_RUST.md` en fases con clases de referencia, dependencias,
  pruebas y puertas de salida; el marcador de implementación parcial ya no
  equivale a declarar un módulo portado.
- Se añadió en la iteración anterior `BLOCK_PALETTE` de 32 entradas, dibujo de
  los diez slots, interacciones de ratón e inventario por mundo.
- Se sustituyó el desplazamiento directo aproximado del jugador por aceleración,
  drag y gravedad por tick; se portaron sprint, doble salto/vuelo, agachado,
  colisión por ejes, paso y altura de nieve. Se eliminó el atajo F que no existe
  en el control Java y se actualizó la documentación de controles/inventario.
- Se portaron también hambre/saturación/agotamiento, salud, invulnerabilidad,
  regeneración, starvation, fuego/lava, daño por caída y ticks de jugador durante
  pausa/menús de mundo. Se conservó una peculiaridad Java: con comida cero la
  condición de starvation aún permite daño en Peaceful si salud > 10.
- Se añadieron pruebas Rust de caída/asentamiento, nieve, sprint, doble salto,
  agotamiento, regeneración, starvation y agua/lava. Cubren reglas locales; no
  sustituyen la ejecución Java.
- Se añadieron IDs tipados para todos los bloques Java 6–25, niveles de fluido,
  y `FluidSimulation` con cola de prioridad, propagación, interacciones y
  conexión a cambios de bloque/ticks. La malla ya dibuja niveles de agua/lava,
  superficies a 88% en fuentes, caras laterales y oculta interfaces del mismo
  fluido. Opacos y fluidos ahora van en rangos separados del VBO; el pase fluido
  activa alpha blending y desactiva temporalmente depth-write. Los chunks
  translúcidos se dibujan globalmente de lejos a cerca. Las cuatro plantas
  tienen dos planos cruzados de doble cara y pase cutout con alpha discard;
  las hojas usan cutout/tinte verde y el hielo alpha/tinte azul; `SnowLayer`
  tiene caras de 1/8 de altura y culling básico. Falta afinar culling/tintes/
  luz y cotejarlo visualmente. La culling de caras opacas ahora conserva caras
  contra materiales no oclusores según Java; los shades por cara también se
  igualaron. Agua/lava animan las cinco regiones F1–F5 a 3 FPS
  directamente en shader; agua incluye tinte/alpha y cara inferior sin textura.
  El fuego usa el GIF/layout Java, 12 frames y seis capas con interpolación a
  20 FPS; su decodificado, alfa sintetizado desde el fondo negro, muestreo
  nearest y umbrales cutout/translúcido se cotejan píxel a píxel con
  `OdeugFireAtlasSupport` mediante `tools/ref/FireAlphaFixture.java` y
  `tests/fixtures/fire_frames_java.png`.
- Se portó el generador procedural completo (`generation/procedural.rs`):
  terreno por columnas, cuevas, superficie, árboles, estructuras, mapeo de
  `blockFromName`, bedrock/lava y `suggestSpawnPoint`. `ProceduralChunkFixture`
  generó `procedural_chunks.jsonl` y la prueba compara bloques y spawn contra
  Java. `generation_config.rs` conserva `WorldType`, `FlatChunkGenerator`,
  `LegacyGenLayerConfig` y la IO validada.
- `world/metadata.rs` guarda un sidecar `<mundo>.world.json` con nombre, semilla,
  tipo, `generator_id`, ruta de configuración procedural y spawn. Los guardados
  sin sidecar se interpretan como mundos planos heredados para no invalidarlos.
- `world/streaming.rs` reproduce el orden de columnas de
  `requestChunksAroundPlayer`, el presupuesto de nuevos chunks, el intercalado
  vertical arriba/abajo y la descarga con radio `renderDistance + 3`.
  `main.rs` crea el generador desde los metadatos, aplica semilla y tipo, usa el
  spawn sugerido, genera/descarga chunks por frame y remalla solo los afectados.
- `world/browser.rs` implementa la vista del selector Java sobre el formato de
  archivos plano: escanea `worlds/*.odeug`, reconstruye nombre y detalles
  (`archivo (dd/MM/yy HH:mm, X.XX MB)`), ordena por fecha descendente y borra el
  conjunto de archivos de una partida. `main.rs` refresca la lista al entrar en
  el selector o volver de crear, conserva la entrada seleccionada cuando sigue
  existiendo y usa la ruta elegida para Play. Guarda al volver al título y al
  cerrar la ventana; Rename sigue siendo el marcador de Java.
- `main.rs` incluye una pantalla `Loading` con el mosaico de tierra del título,
  nombre del mundo y puntos suspensivos animados. Se muestra al abrir una
  partida y al crear una nueva; durante ella se carga/crea el guardado, se
  genera el anillo de chunks y después se mallan por lotes (12 mallas/frame).
  El terreno se completa antes de mallar para que cada chunk vea a todos sus
  vecinos y la carga no repita el remallado de 27 chunks por alta.
- Se completó `world/atmosphere.rs` como port de `AtmosphereManager` y de las
  partes puras de `LightingManager`: cielo cenital/medio/horizonte, niebla,
  nubes, color/intensidad de luz celeste, curva legacy, suelo ambiental, color de
  luz de bloque y muestreo vanilla. `tools/ref/AtmosphereFixture.java` serializa
  los bits IEEE-754 de 51 casos (incluidos eclipses y direcciones de cámara) y
  `tests/atmosphere_reference.rs` exige igualdad exacta. `main.rs` usa ahora un
  `TimeSystem` real para que el ambiente pueda oscurecerse durante un eclipse.
- `camera.rs` y `joml.rs` reproducen vista/proyección/VP/inversa de JOML 1.10.7
  con `joml.useMathFma=false`, incluidas las rutas de rotación que usa el render.
  `camera.jsonl` valida la cámara base y `camera_effects.jsonl` valida
  `applyCameraEffects` bit a bit. El port conserva `currentFov` empezando en 70,
  interpolación `0.1f * partialTick`, el FOV base configurable y `hurtDir`
  siempre a cero porque Java nunca lo asigna.
- `world/celestial.rs`, `world/clouds.rs`, `world/texture.rs` y
  `world/sky_renderer.rs` portan `CelestialRenderer` y `CloudManager`:
  geometría, alfas, sol/luna/eclipse, nubes planas y extruidas, orden de pases y
  estado OpenGL. `celestial_cloud.jsonl` compara 8 casos bit a bit.
- `client_settings.rs` lee y escribe `config/client.properties` con las claves
  `fovDegrees`, `showClouds` y `use3DClouds` de Java, conservando las claves
  desconocidas que ya existan. `main.rs` carga el FOV base y el estado de nubes
  al arrancar, los guarda al cambiarlos y al cerrar, y el menú de opciones expone
  el control de FOV. `client_settings.jsonl` compara el parser con `Properties`,
  `Float.parseFloat` y `Boolean.parseBoolean`, incluidas continuaciones, escapes,
  notación hexadecimal y valores especiales.
- El motor Rust ahora centra la ventana, activa eventos de caracteres/rueda/
  refresco, inicializa blending y MSAA, alterna fullscreen con F11/restauración,
  muestra FPS y destruye la ventana antes de terminar GLFW. Las API y su uso
  están documentados en `docs/engine.md`, incluidas las secciones de eventos,
  pantalla completa, estados OpenGL iniciales y reloj/FPS.
- Se añadió `run.ps1`, equivalente PowerShell de `run.sh`: resuelve la carpeta
  del proyecto, reenvía los argumentos a `cargo run` y conserva el código de
  salida. El README documenta su uso y la alternativa con política de ejecución.
- `VoxelWorld` pasó a direccionar chunks como `(cx, cy, cz)`: `block_at` y
  `edit_block` aceptan alturas positivas y negativas, el guardado v2 incluye la
  coordenada Y y el cargador sigue leyendo v1. La generación continúa plana.
- La prueba de `LegacyGenLayerSampler` ahora pasa. Se comprobó que la lógica
  coincide y que la diferencia restante proviene de `Math.sin`, dependiente de
  JDK/plataforma. Los campos de ruido se comparan con tolerancia `1e-9`; el
  pipeline entero y los nombres de bloque se siguen comparando en bits/texto.

- Se separó la entrada física de las acciones: `engine.rs` expone snapshots y
  eventos de joystick de GLFW, `controls.rs` resuelve bindings, ejes con
  deadzone, gatillos, inversión, detección de dispositivo, hotplug, captura de
  reasignación y persistencia en `config/input.json`, y `player.rs`/`main.rs`
  consumen acciones sin duplicar el estado de teclado/ratón. La pestaña `Input`
  pasó a seis páginas para exponer las dieciséis acciones y se verificó en ventana
  real, incluida la recarga del archivo de configuración. Los gatillos en reposo
  ya no cuentan como actividad y, con varios mandos, se elige el que tiene
  movimiento normalizado reciente. El detalle está en `docs/controls.md`.

## Diferencias conocidas y riesgos de compatibilidad

1. Ventana/entrada: falta cotejar en ejecución foco/resize/fullscreen, captura
   de cursor, secuencias de eventos, FPS y persistencia de ajustes Java.
2. Simulación: Rust porta las ecuaciones principales de movimiento y colisión con
   precisión `double`/`float` equivalente, y el fixture `player_movement` las
   compara tick a tick con Java (diferencia máxima `0` en 1820 ticks sobre nueve
   escenarios: plano, angulado, obstáculos, agachado, vuelo, agua, lava, salto
   esprintando y nieve). Faltan capacidades configurables, snapshots, estados
   visuales/sonoros y comparar el resto de `Player.java` (poses, modelo,
   serialización, interacción).
3. Mundo/streaming: Rust reproduce generación procedural, semillas y el orden
   de solicitud/descarga de Java, pero genera en la hebra OpenGL con presupuesto
   fijo por frame; Java reparte generación, luz y malla entre trabajadores. Las
   celdas fuera de chunks se tratan como aire y las ediciones fuera del área
   cargada fallan. Falta cotejar teletransportes, cambios rápidos de centro y
   carga concurrente con fixtures de `WorldManager`.
4. Guardado: formatos, versiones, checksums, atomicidad, datos de jugador y
   errores no son interoperables con Java.
5. Render: el cielo, la niebla, el color de nubes, los cuerpos celestes y las
   nubes planas/3D ya se calculan y se envían al renderer; también existen
   fluidos, plantas, fuego y AO en la malla. Faltan la textura de luz
   normal/legacy, partículas, arm/model, igualar los shaders del renderer
   principal de Java (Rust usa programas propios para cielo, celestes y nubes),
   `showFog`, y cotejo visual de capturas en GPU.
6. Menús/inventario: código portado sin comparación completa de capturas, GUI
   scale, coordenadas ni protocolo de entrada Java. El dashboard de pausa quedó
   reducido a Game/Options/Video/Input: se eliminó la pestaña World y Options ya
   no mezcla controles de vídeo; Video recorre presets de resolución e Input
   reúne ajustes y reasignación de teclado, ratón y mando en seis páginas. El
   selector de mundos ya opera sobre partidas reales; faltan scroll para más de
   cinco, navegación de filas por teclado, iconos `icon.png` y la pantalla de
   renombrado (Java solo imprime un marcador).
7. Audio, consola y varias opciones/ajustes persistentes no tienen port. De
   `client.properties` solo se comparten `fovDegrees`, `showClouds` y
   `use3DClouds`; VSync y resolución siguen siendo estado local. `input.json` es
   propio del port y guarda bindings, sensibilidades, inversión, zona muerta,
   umbral de gatillo y layout de mando. La entrada física se separa de las
   acciones (`controls.rs`); el motor entrega snapshots/eventos de GLFW y el
   jugador/menús consumen acciones. La lectura de mandos sin mapping de GLFW es
   heurística y no se ha probado con hardware real en este entorno.

## Errores corregidos

- En una fase previa se corrigieron nombres de funciones `glam::Mat4` que no
  estaban disponibles con las features activadas (`look_at_rh` y
  `perspective_rh_gl`). No se ha hecho todavía una comparación del resultado
  matricial con JOML.

## Pruebas ejecutadas

| Comando | Resultado | Alcance |
| --- | --- | --- |
| `cargo check` | Correcto, sin warnings | Compilación Rust; no prueba la interacción nativa ni shaders en ventana real. |
| `cargo fmt --all -- --check` | Correcto | Formato Rust. |
| `cargo test --all-targets` | 165 pasaron, 0 fallaron | 135 pruebas internas (mundo, listado de partidas, streaming, metadatos, física, tiempo, atmósfera, cámara, ajustes de cliente, controles, exclusividad de botones de mando, páginas de `Input`, pausa, mapeo por etiqueta de Nintendo, orden crudo 0-based, supervivencia, fluidos, fuego, plantas, culling, guardado, chunks 3D, generadores y textos de creación) y 30 de referencia Java (`atmosphere`, `camera`, `camera_effects`, `celestial_cloud`, `client_settings`, `legacy_sample`, `lighting`, `noise`, `procedural_generation`, `surface`, `time`, `player_movement`, `world_seed`). |
| E2E `tools/input_e2e.ps1 -ResetData -CheckImages` | Correcto | Ventana 1280×720: se abrieron las seis páginas de `Input`, `PAGES_DISTINCT=6/6` en el área de contenido, se reasignó `move_forward` con Q y se conservaron los bindings de mando en `config/input.json`. |
| E2E `tools/input_e2e.ps1 -ResetData -CheckPauseMenu` | Correcto | Recorrió las tres filas de pausa, las cuatro pestañas, FOV, escala GUI, VSync, nubes, resolución y Done de cada pantalla; verificó las transiciones, `PAUSE_MENU_CLICKS OK: 6 botones distintos`, el retorno a `MainMenu` y los valores persistidos. |
| E2E `tools/input_e2e.ps1` con relanza | Correcto | Con el mismo `ODEUG_DATA_DIR`, `move_forward` siguió en `key:81` (Q) y un cambio de `Mouse Sensitivity` se guardó como `0.5199999809265137`. |
| `./gradlew test` desde `../odeug` | Parcial | Baseline ejecutado con `-Dorg.gradle.java.home=C:\Program Files\Java\jdk-26`: 18 pruebas pasan, `LegacySkyLightCurveTest.keepsNightClearlyDarkerThanDay` falla por expectativa desactualizada y `WorldManagerPipelineDiagnosticsTest` no compila por métodos `debug*` ausentes. No se modificó el Java de referencia. |
| Matriz Java/Rust | Parcial | `legacy_sample` compara 315 filas del sampler Legacy; `player_movement` reproduce 1820 ticks de movimiento en nueve escenarios con diferencia máxima `0`; `atmosphere` compara 51 casos con bits IEEE-754 exactos; el resto de referencias compara fixtures puntuales. Falta un ejecutor comparativo general. |

### Nota sobre `LegacyGenLayerSampler` y `Math.sin`

Los fixtures de `legacy_sampler.jsonl` se generaron en macOS/ARM con OpenJDK 25
(Homebrew). El sampler Java calcula ruido con `Math.sin`, cuya implementación
no está fijada por el lenguaje: difiere entre JDK/plataforma (fdlibm, libm del
sistema o un intrinsic). Al ejecutar la misma clase con JDK 26 en Windows, los
bits de los campos derivados de ruido cambian en el rango de `1e-12` relativo,
aunque la lógica coincide. Por eso la prueba compara esos campos con tolerancia
relativa `1e-9` y mantiene comparación bit a bit para el pipeline entero
(bioma, tierra, densidades, niveles de mar) y para los nombres de bloque. La
máxima diferencia observada en la última ejecución fue `8.7e-12`.

## Porcentaje estimado

No hay un porcentaje oficial ni una matriz completa de escenarios. Como
estimación sujeta a revisión, y sin contar los proyectos vecinos, el cliente
Java sin GDK ronda el 45 % de avance; incluyendo las clases GDK integradas baja a
38–40 %. Si se añaden launcher/dashboard y el resto de proyectos vecinos, la
cobertura global ronda 30–35 %, y el trabajo verificado end-to-end con fixtures
se sitúa alrededor de 20–25 %. El recuento de archivos no demuestra equivalencia:
solo cuentan las comparaciones ejecutadas y las diferencias registradas aquí.

## Próximos pasos concretos

1. Corregir o excluir de forma documentada el test Java desactualizado y los
   métodos `debug*` ausentes para poder ejecutar las 12 clases originales.
2. Ampliar la comparación de `Player` a poses, modelo, serialización e
   interacción, y cotejar `PlayerInput`, `AABB` y `WorldInteractionHandler` con
   el código Rust actual.
3. Cotejar streaming, teletransportes y concurrencia con los tests Java de
   `WorldManager`, y decidir si el presupuesto por frame necesita hilos o colas.
4. Continuar las fases y puertas de equivalencia de `PLAN_RUST.md`, registrando
   cada diferencia y su evidencia aquí.
