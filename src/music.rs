//! Reproductor de música ambiental portado de `audio.SoundManager` de Java.
//!
//! La versión Java usa OpenAL para decodificar MP3/OGG. Rust usa `rodio` con
//! Symphonia para decodificar MP3 y CPAL para enviar el audio al dispositivo;
//! la reproducción es asíncrona y no bloquea el renderizado ni la física.

use std::{
    fs,
    fs::File,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use rodio::{Decoder, OutputStream, OutputStreamBuilder, Sink};

const MENU_TRACKS: &[&str] = &[
    "HoliznaCC0 - Beginning 6.mp3",
    "Komiku - Rosa's Theme.mp3",
    "HoliznaCC0 - Credit Cards.mp3",
    "Koi-discovery - Les origines reversibles.mp3",
    "Art Flower - Art Flower - Lonely Journey.mp3",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MusicState {
    Menu,
    Game,
}

#[derive(Clone, Debug)]
struct CurrentTrack {
    path: PathBuf,
}

struct AudioBackend {
    _stream: OutputStream,
    sink: Sink,
}

/// Controlador de música de fondo con las mismas transiciones que Java.
pub struct MusicManager {
    all_tracks: Vec<PathBuf>,
    menu_tracks: Vec<PathBuf>,
    current: Option<CurrentTrack>,
    last_played: Option<PathBuf>,
    state: Option<MusicState>,
    next_play_at: Option<Instant>,
    delay_pending: bool,
    music_volume: f32,
    random_state: u64,
    backend: Option<AudioBackend>,
}

impl MusicManager {
    /// Escanea `assets/music` y prepara los pools de menú y juego.
    pub fn new(music_volume: f32) -> Self {
        let music_directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/music");
        let mut all_tracks = Vec::new();
        if let Ok(entries) = fs::read_dir(&music_directory) {
            for entry in entries.flatten() {
                let path = entry.path();
                let supported = path
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("mp3"));
                if supported {
                    all_tracks.push(path);
                }
            }
        } else {
            eprintln!(
                "No se pudo abrir la carpeta de música: {}",
                music_directory.display()
            );
        }
        all_tracks.sort_by(|left, right| left.to_string_lossy().cmp(&right.to_string_lossy()));

        let menu_tracks = all_tracks
            .iter()
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| MENU_TRACKS.contains(&name))
            })
            .cloned()
            .collect();

        let random_seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;
        let backend = match OutputStreamBuilder::open_default_stream() {
            Ok(stream) => {
                let sink = Sink::connect_new(stream.mixer());
                Some(AudioBackend {
                    _stream: stream,
                    sink,
                })
            }
            Err(error) => {
                eprintln!("No se pudo inicializar el audio: {error}");
                None
            }
        };
        let manager = Self {
            all_tracks,
            menu_tracks,
            current: None,
            last_played: None,
            state: None,
            next_play_at: None,
            delay_pending: false,
            music_volume: music_volume.clamp(0.0, 1.0),
            random_state: random_seed | 1,
            backend,
        };
        if manager.all_tracks.is_empty() {
            eprintln!(
                "No se encontraron pistas MP3 en {}",
                music_directory.display()
            );
        }
        manager
    }

    /// Actualiza el estado de reproducción una vez por frame.
    ///
    /// El menú inicia música inmediatamente; al cambiar de estado se detiene
    /// la pista anterior. En el juego se conserva la pista activa y, cuando
    /// termina, se espera entre 3:30 y 6:30 como en `SoundManager.java`.
    pub fn update(&mut self, is_in_menu: bool, is_splash: bool, now: Instant) {
        if self.backend.is_none() {
            return;
        }
        let state = if is_in_menu {
            MusicState::Menu
        } else {
            MusicState::Game
        };

        if self.state.is_none() {
            self.state = Some(state);
            if state == MusicState::Menu {
                self.play_next();
            }
        } else if self.state != Some(state) {
            self.stop_current();
            self.state = Some(state);
            self.delay_pending = true;
            self.next_play_at = None;
        }

        if self.current.is_some() && !self.is_playing() {
            self.stop_current();
            self.delay_pending = true;
        }

        if self.current.is_some() {
            return;
        }

        match state {
            MusicState::Menu => {
                if is_splash {
                    self.next_play_at = None;
                    self.delay_pending = false;
                    self.play_next();
                    return;
                }
                self.update_delayed_play(now, 0, 6_000);
            }
            MusicState::Game => {
                self.update_delayed_play(now, 210_000, 390_000);
            }
        }
    }

    /// Cambia el volumen de la pista actual y lo conserva para la siguiente.
    pub fn set_music_volume(&mut self, volume: f32) {
        self.music_volume = volume.clamp(0.0, 1.0);
        if let Some(backend) = self.backend.as_ref() {
            backend.sink.set_volume(self.music_volume);
        }
    }

    pub fn music_volume(&self) -> f32 {
        self.music_volume
    }

    fn update_delayed_play(&mut self, now: Instant, minimum_ms: u64, maximum_ms: u64) {
        if !self.delay_pending {
            return;
        }
        if self.next_play_at.is_none() {
            let delay = self.random_range(minimum_ms, maximum_ms);
            self.next_play_at = Some(now + Duration::from_millis(delay));
            self.delay_pending = false;
            return;
        }
        if now >= self.next_play_at.unwrap_or(now) {
            self.next_play_at = None;
            self.play_next();
        }
    }

    fn play_next(&mut self) {
        let pool = match self.state {
            Some(MusicState::Menu) => self.menu_tracks.clone(),
            Some(MusicState::Game) => self.all_tracks.clone(),
            None => return,
        };
        if pool.is_empty() {
            return;
        }

        let candidates: Vec<PathBuf> = pool
            .iter()
            .filter(|path| self.last_played.as_ref() != Some(*path) || pool.len() == 1)
            .cloned()
            .collect();
        let index = self.random_range(0, candidates.len() as u64) as usize;
        let Some(path) = candidates.get(index).cloned() else {
            return;
        };

        if self.play_path(&path) {
            eprintln!("Reproduciendo música: {}", path.display());
            self.last_played = Some(path.clone());
            self.current = Some(CurrentTrack { path });
            self.delay_pending = true;
            self.next_play_at = None;
        }
    }

    fn stop_current(&mut self) {
        if let Some(track) = self.current.take() {
            if let Some(backend) = self.backend.as_ref() {
                backend.sink.stop();
            }
            let _ = track.path;
        }
    }

    fn is_playing(&self) -> bool {
        self.backend
            .as_ref()
            .is_some_and(|backend| !backend.sink.empty())
    }

    fn play_path(&self, path: &Path) -> bool {
        let Some(backend) = self.backend.as_ref() else {
            return false;
        };
        let Ok(file) = File::open(path) else {
            eprintln!("No se pudo abrir la pista: {}", path.display());
            return false;
        };
        let Ok(source) = Decoder::try_from(file) else {
            eprintln!("No se pudo decodificar la pista: {}", path.display());
            return false;
        };
        backend.sink.set_volume(self.music_volume);
        backend.sink.append(source);
        backend.sink.play();
        true
    }

    fn random_range(&mut self, minimum: u64, maximum: u64) -> u64 {
        if maximum <= minimum {
            return minimum;
        }
        self.random_state ^= self.random_state << 7;
        self.random_state ^= self.random_state >> 9;
        self.random_state ^= self.random_state << 8;
        minimum + self.random_state % (maximum - minimum)
    }
}

impl Drop for MusicManager {
    fn drop(&mut self) {
        self.stop_current();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_range_stays_within_bounds() {
        let mut manager = MusicManager {
            all_tracks: Vec::new(),
            menu_tracks: Vec::new(),
            current: None,
            last_played: None,
            state: None,
            next_play_at: None,
            delay_pending: false,
            music_volume: 0.5,
            random_state: 1,
            backend: None,
        };
        for _ in 0..100 {
            assert!((10..20).contains(&manager.random_range(10, 20)));
        }
    }
}
