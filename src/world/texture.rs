//! Carga de texturas RGBA independientes del atlas de bloques.
//!
//! `Texture2D` replica `Odeug.loadTexture`: convierte el PNG a RGBA, aplica la
//! máscara de negro a alfa cuando se pide (sol, luna y eclipse) y configura el
//! filtrado y el wrap igual que Java. La textura se libera en [`Drop`], por lo
//! que debe destruirse antes que el contexto OpenGL del [`Engine`].
//!
//! [`Engine`]: crate::engine::Engine

use std::path::Path;

/// Textura 2D cargada en la GPU.
pub struct Texture2D {
    id: u32,
    width: u32,
    height: u32,
}

impl Texture2D {
    /// Carga una textura desde `assets/<name>`.
    ///
    /// * `black_is_transparent` convierte los píxeles `(0, 0, 0)` en alfa cero,
    ///   como `Odeug.applyBlackToAlphaMask`.
    /// * `linear` elige `GL_LINEAR`; en caso contrario usa `GL_NEAREST`.
    ///
    /// El wrap se fija siempre a `GL_CLAMP_TO_EDGE`, igual que el original.
    pub fn load(name: &str, black_is_transparent: bool, linear: bool) -> Result<Self, String> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(name);
        let mut image = image::open(&path)
            .map_err(|error| format!("No se pudo abrir {}: {error}", path.display()))?
            .to_rgba8();
        if black_is_transparent {
            for pixel in image.pixels_mut() {
                if pixel[0] == 0 && pixel[1] == 0 && pixel[2] == 0 {
                    pixel[3] = 0;
                }
            }
        }

        let width = image.width();
        let height = image.height();
        let filter = if linear { gl::LINEAR } else { gl::NEAREST };
        let mut id = 0;
        unsafe {
            gl::GenTextures(1, &mut id);
            gl::BindTexture(gl::TEXTURE_2D, id);
            gl::TexImage2D(
                gl::TEXTURE_2D,
                0,
                gl::RGBA as i32,
                width as i32,
                height as i32,
                0,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                image.as_ptr().cast(),
            );
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, filter as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, filter as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as i32);
            gl::BindTexture(gl::TEXTURE_2D, 0);
        }

        Ok(Self { id, width, height })
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }
}

impl Drop for Texture2D {
    fn drop(&mut self) {
        unsafe { gl::DeleteTextures(1, &self.id) };
    }
}
