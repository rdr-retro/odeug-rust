# Guardado provisional de mundos

El formato actual sirve para probar continuidad del prototipo y no pretende ser compatible con los saves Java.

## Estructura binaria

Todos los enteros son little-endian.

| Campo | Tamaño | Descripción |
|---|---:|---|
| Magic | 8 bytes | `ODEUGRS2` identifica formato y versión 2. |
| Cantidad de chunks | 4 bytes | Número de registros que siguen. |
| Coordenada X | 4 bytes | Coordenada de chunk, con signo. |
| Coordenada Y | 4 bytes | Coordenada de chunk vertical, con signo. |
| Coordenada Z | 4 bytes | Coordenada de chunk, con signo. |
| Bloques | 4096 bytes | IDs `u8` en orden `x + y·16 + z·256`. |
| Checksum | 8 bytes | FNV-1a de todos los bytes anteriores. |

Los chunks se escriben en orden de coordenadas. Al cargar se comprueban magic, versión implícita, cantidad y longitud, duplicados y checksum. El límite de lectura es 16 384 chunks.

El cargador sigue aceptando el formato v1 (`ODEUGRS1`), que guardaba solo `X` y `Z`; esos chunks se interpretan como `cy = 0`. El guardado escribe siempre v2 con las tres coordenadas, de modo que las ediciones por encima y por debajo del origen sobreviven a la recarga.

## Ubicación y escritura

La aplicación guarda en una carpeta `worlds` bajo la ruta de datos de usuario de macOS, Windows o Linux. `ODEUG_DATA_DIR` permite indicar una raíz alternativa; el juego crea dentro la carpeta `worlds`. Se escribe un temporal en la misma carpeta y se renombra al destino. Los cambios de bloques se guardan inmediatamente y se vuelve a guardar al cerrar.

## Metadatos de partida

Junto a cada `<mundo>.odeug` se escribe `<mundo>.world.json`. Conserva el nombre
visible, la semilla resuelta, el tipo de mundo (`FLAT` u `NO_BOXEL`), el
`generator_id`, la ruta relativa de la configuración procedural embebida y el
spawn sugerido. `FLAT` usa una superficie de césped constante sin relieve
procedural; `NO_BOXEL` es el mundo normal con colinas y montañas generadas a
partir de la semilla. Los mundos normales guardan además una copia de la
configuración Legacy en `<mundo>.procedural.json`; si falta, la carga recurre a
la plantilla global y después a los valores por defecto. Un guardado sin sidecar
se interpreta como mundo normal heredado con spawn `(8.5, 6.0, 8.5)`.

El formato todavía no guarda posición/estado del jugador, tiempo ni la
configuración completa del generador dentro del archivo binario. No debe usarse
como sustituto del formato Java ni como contrato estable entre versiones.

## Conjunto de archivos de una partida

Una partida Rust es el conjunto formado por `<mundo>.odeug` y sus sidecars
`<mundo>.world.json`, `<mundo>.procedural.json` (solo procedurales) e
`<mundo>.inventory.json`. El selector de mundos escanea los `*.odeug` de la
carpeta `worlds`, reconstruye el nombre visible desde el sidecar (o desde el
nombre de archivo con `_` convertidos en espacios si falta), ordena por fecha de
modificación descendente y calcula el tamaño sumando todos los archivos del
conjunto.

Borrar una partida elimina exactamente esos archivos, no la carpeta completa:
otros guardados y archivos ajenos de `worlds/` permanecen intactos. La lista se
vuelve a escanear al entrar en el selector, al volver de crear un mundo y
después de borrar. Como el formato Rust no guarda `last_saved_at`, la fecha que
muestra el selector es la modificación más reciente de los archivos del
conjunto; Java usa primero ese campo y solo recurre al sistema de archivos como
respaldo.
