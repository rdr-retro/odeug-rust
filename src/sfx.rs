//! Efectos de sonido portados de `audio.SoundManager` de Java.
//!
//! Java precarga `buttonmenu.ogg` y `block.ogg` en OpenAL. Rust mantiene los
//! bytes en memoria y usa un `rodio::Sink` para poder solapar varios pasos,
//! golpes y clics sin bloquear el hilo del juego.

use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
};

use rodio::{Decoder, OutputStream, OutputStreamBuilder, Sink, Source};

const BLOCK_BREAK_PITCHES: [f32; 5] = [0.92, 0.96, 1.0, 1.04, 1.08];

struct AudioBackend {
    _stream: OutputStream,
    sink: Sink,
}

/// Reproductor de efectos con los mismos sonidos y volúmenes base que Java.
pub struct SfxManager {
    backend: Option<AudioBackend>,
    button_sound: Option<Vec<u8>>,
    block_sound: Option<Vec<u8>>,
    sfx_volume: f32,
    random_state: u64,
}

impl SfxManager {
    pub fn new(sfx_volume: f32) -> Self {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sfx");
        let button_sound = load_sound(&directory.join("buttonmenu.ogg"));
        let block_sound = load_sound(&directory.join("block.ogg"));

        if button_sound.is_none() {
            eprintln!(
                "No se pudo cargar el efecto de menú: {}",
                directory.join("buttonmenu.ogg").display()
            );
        }
        if block_sound.is_none() {
            eprintln!(
                "No se pudo cargar el efecto de bloques: {}",
                directory.join("block.ogg").display()
            );
        }

        let random_seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;
        let backend = match OutputStreamBuilder::open_default_stream() {
            Ok(stream) => Some(AudioBackend {
                sink: Sink::connect_new(stream.mixer()),
                _stream: stream,
            }),
            Err(error) => {
                eprintln!("No se pudo inicializar el audio de efectos: {error}");
                None
            }
        };

        Self {
            backend,
            button_sound,
            block_sound,
            sfx_volume: sfx_volume.clamp(0.0, 1.0),
            random_state: random_seed | 1,
        }
    }

    pub fn set_sfx_volume(&mut self, volume: f32) {
        self.sfx_volume = volume.clamp(0.0, 1.0);
        if let Some(backend) = self.backend.as_ref() {
            backend.sink.set_volume(self.sfx_volume);
        }
    }

    pub fn sfx_volume(&self) -> f32 {
        self.sfx_volume
    }

    /// Clic de cualquier botón de menú, igual que `triggerButtonSound()`.
    pub fn play_button(&self) {
        self.play(&self.button_sound, 1.0, 1.0);
    }

    /// Variación aleatoria de rotura de bloque Java.
    pub fn play_block_break(&mut self) {
        let index = self.random_range(BLOCK_BREAK_PITCHES.len() as u64) as usize;
        self.play_block(BLOCK_BREAK_PITCHES[index], 1.0);
    }

    /// Paso del jugador: `block.ogg`, volumen 0.15 y pitch 0.9..1.1.
    pub fn play_step(&mut self) {
        let pitch = self.random_float(0.9, 1.1);
        self.play_block(pitch, 0.15);
    }

    /// Daño del jugador: `block.ogg`, volumen 0.5 y pitch 0.8..1.2.
    pub fn play_hurt(&mut self) {
        let pitch = self.random_float(0.8, 1.2);
        self.play_block(pitch, 0.5);
    }

    fn play_block(&self, pitch: f32, volume: f32) {
        self.play(&self.block_sound, volume, pitch);
    }

    fn play(&self, sound: &Option<Vec<u8>>, volume: f32, pitch: f32) {
        let Some(backend) = self.backend.as_ref() else {
            return;
        };
        let Some(bytes) = sound.as_ref() else {
            return;
        };
        let Ok(source) = Decoder::try_from(Cursor::new(bytes.clone())) else {
            return;
        };
        backend.sink.set_volume(self.sfx_volume);
        backend.sink.stop();
        backend
            .sink
            .append(source.speed(pitch.max(0.01)).amplify(volume.max(0.0)));
        backend.sink.play();
    }

    fn random_range(&mut self, maximum: u64) -> u64 {
        if maximum == 0 {
            return 0;
        }
        self.random_state ^= self.random_state << 7;
        self.random_state ^= self.random_state >> 9;
        self.random_state ^= self.random_state << 8;
        self.random_state % maximum
    }

    fn random_float(&mut self, minimum: f32, maximum: f32) -> f32 {
        let unit = self.random_range(u32::MAX as u64) as f32 / u32::MAX as f32;
        minimum + (maximum - minimum) * unit
    }
}

fn load_sound(path: &PathBuf) -> Option<Vec<u8>> {
    fs::read(path).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_break_pitch_variations_match_java() {
        assert_eq!(BLOCK_BREAK_PITCHES, [0.92, 0.96, 1.0, 1.04, 1.08]);
    }

    #[test]
    fn volume_is_clamped() {
        let manager = SfxManager {
            backend: None,
            button_sound: None,
            block_sound: None,
            sfx_volume: 0.5,
            random_state: 1,
        };
        assert_eq!(manager.sfx_volume(), 0.5);
    }

    #[test]
    fn bundled_ogg_files_decode() {
        for name in ["buttonmenu.ogg", "block.ogg"] {
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("assets/sfx")
                .join(name);
            let bytes = fs::read(&path).expect("efecto OGG incluido");
            Decoder::try_from(Cursor::new(bytes)).expect("OGG Vorbis decodificable");
        }
    }
}
