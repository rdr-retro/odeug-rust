# Instrucciones para agentes

## Documentación obligatoria del engine

- Cada cambio en `src/engine.rs` debe incluir la documentación correspondiente en el mismo cambio. No dejes métodos públicos, tipos, eventos, estados de OpenGL ni cambios de comportamiento sin explicar.
- Mantén los comentarios Rustdoc (`///` y `//!`) en español y actualizados junto al código. Documenta el propósito, parámetros, resultado, efectos secundarios y restricciones relevantes de la API pública.
- Actualiza `docs/engine.md` cuando cambien la inicialización, el ciclo de vida de la ventana/contexto, el bucle de frames, entrada, eventos, configuración OpenGL, gestión de recursos o las instrucciones para integrar/reutilizar `Engine`.
- Los ejemplos de integración deben reflejar la API actual y dejar claro el orden de inicialización, uso y liberación de recursos dependientes del contexto OpenGL.
- Si una modificación del engine afecta a cómo se ejecuta o configura el proyecto, actualiza también `README.md`.
- Antes de terminar, revisa que el código y la documentación describan el mismo comportamiento. No marques trabajo de documentación como completado si solo cambiaste comentarios genéricos.

Estas reglas se aplican a `src/engine.rs`, `docs/engine.md` y a cualquier código que amplíe la API reutilizable del engine.
