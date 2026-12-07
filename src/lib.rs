//! Componentes reutilizables del port de Odeug a Rust.
//!
//! [`engine::Engine`] proporciona ventana GLFW, contexto OpenGL Core 3.3,
//! eventos, reloj de frame y operaciones OpenGL comunes. La guía de integración
//! se encuentra en `docs/engine.md` en la raíz del proyecto.

pub mod camera;
pub mod client_settings;
pub mod controls;
pub mod engine;
pub mod generation;
pub mod generation_config;
pub mod input;
pub mod joml;
pub mod lighting;
pub mod music;
pub mod paths;
pub mod player;
pub mod player_render;
pub mod sfx;
pub mod time;
pub mod ui;
pub mod world;
