# Inventario LWJGL de Odeug

Fuente revisada: `odeug/src/main/java` y `odeug/build.gradle`.

## APIs usadas por el juego

| Área | Uso actual | Archivos principales | Ruta Rust prevista |
|---|---|---|---|
| Ventana y entrada | GLFW: creación/cierre de ventana, callbacks, teclado, ratón, fullscreen, tamaño, cursor, temporizador y swap buffers | `Odeug.java`, `player/Player.java` | `glfw` |
| Renderizado | OpenGL: shaders GLSL, programas, uniforms, VAO/VBO, texturas, blending, depth/culling, viewport, scissor y draw calls | `Odeug.java`, `world/Chunk.java`, `particles/ParticleManager.java`, `world/clouds/CloudManager.java`, `FontRenderer.java`, `LightingManager.java`, `CelestialRenderer.java`, `PlayerArmRenderer.java` | `gl` (mantener OpenGL al inicio) |
| Decodificación de imagen | STB Image para leer texturas y obtener píxeles/dimensiones; algunos helpers de buffers LWJGL | `Odeug.java`, `OdeugFireAtlasSupport.java` | Elegir crate de imagen al revisar el flujo y formatos |
| Audio | OpenAL para dispositivo/contexto, buffers, fuentes, listener y reproducción | `audio/SoundManager.java`, `audio/Sound.java` | Evaluar `alto`/`openal-sys` para conservar OpenAL; MP3 también usa JLayer, que no es LWJGL |
| Memoria nativa | `BufferUtils`, `MemoryStack`, `MemoryUtil` y `LibCStdlib` para buffers/punteros temporales en OpenGL/audio | `Odeug.java`, renderers, `audio/Sound.java` | `Vec`/slices de Rust y `std::ffi`; aislar FFI en módulos pequeños |

## Herramientas GDK

El source set GDK también contiene utilidades de vista previa que llaman GLFW/OpenGL/STB, por ejemplo `gdk/ShaderGallery.java` y `gdk/EntityPreviewer.java`. Se consideran herramientas auxiliares; no son el primer objetivo del port jugable.

## Dependencias que no son LWJGL

- JOML aporta `Vector2f`, `Vector3f`, `Vector4f`, `Matrix4f` y `FrustumIntersection`; se migrará a `glam`.
- JLayer decodifica MP3 en `audio/Sound.java`; habrá que mantener esa capacidad con otra biblioteca o un decodificador Rust.
- SQLite, Gson y otras dependencias de persistencia/configuración también requerirán equivalentes Rust, pero no forman parte del inventario LWJGL.

## Secuencia de port propuesta

1. Ventana GLFW, ciclo de eventos y contexto OpenGL.
2. Cargador de funciones OpenGL, shaders y triángulo de prueba.
3. Carga de texturas y buffers de vértices.
4. Render de chunks y capas del mundo.
5. Controles/jugador y sistemas de mundo.
6. Audio, persistencia, interfaz y herramientas GDK.
