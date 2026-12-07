use glam::{Mat4, Vec3, Vec4};

use crate::joml::Mat4f;

/// Valores interpolados que `Odeug.applyCameraEffects` aplica antes de la vista.
///
/// Todos los campos se calculan con `partialTick` en [`crate::player::Player`],
/// igual que los getters de `Player`. Mantenerlos separados de [`Camera`]
/// permite comparar la matriz base contra JOML y, a la vez, reproducir el
/// balanceo, el cabeceo y el efecto de daño del render real.
#[derive(Clone, Copy, Debug, Default)]
pub struct CameraEffects {
    /// `player.getHurtTime() - partialTick`.
    pub hurt_time: f32,
    /// `player.getHurtDir()`. Java nunca asigna `hurtDir`, por lo que el valor
    /// real es siempre `0.0`; se conserva igualmente para reproducir la ruta de
    /// rotación sin simplificarla.
    pub hurt_dir: f32,
    /// `player.getWalkDist(partialTick)`.
    pub walk_dist: f32,
    /// `player.getBob(partialTick)`.
    pub bob: f32,
    /// `player.getTilt(partialTick)`.
    pub tilt: f32,
}

impl CameraEffects {
    /// Construye la matriz que deja `applyCameraEffects` antes de mirar.
    ///
    /// El orden y las rutas de JOML importan: la primera rotación se aplica
    /// sobre la identidad y usa `rotationY`; el resto usa las variantes
    /// internas. La traslación también cambia de ruta si el bloque de daño no
    /// llegó a ejecutarse.
    fn joml_matrix(self) -> Mat4f {
        let mut view = Mat4f::identity();
        let mut has_hurt = false;

        let hurt = self.hurt_time;
        if hurt >= 0.0 {
            has_hurt = true;
            let hurt = hurt / 10.0;
            let hurt = ((hurt * hurt * hurt * hurt) as f64 * std::f64::consts::PI).sin() as f32;
            let hurt_dir = self.hurt_dir;
            view = Mat4f::rotation_y(java_to_radians(-hurt_dir));
            view = view.rotate_z(java_to_radians(-hurt * 14.0));
            view = view.rotate_y(java_to_radians(hurt_dir));
        }

        let b = -self.walk_dist;
        let bob = self.bob;
        let tilt = self.tilt;
        let b_pi = b as f64 * std::f64::consts::PI;
        let sin_b = b_pi.sin() as f32;
        let cos_b = b_pi.cos() as f32;
        let offset_x = sin_b * bob * 0.5;
        let offset_y = -((cos_b * bob).abs());
        let roll = java_to_radians(sin_b * bob * 3.0);
        view = if has_hurt {
            view.translate(offset_x, offset_y, 0.0).rotate_z(roll)
        } else {
            Mat4f::translation(offset_x, offset_y, 0.0).rotate_z_translation(roll)
        };

        let pitch_offset = ((b_pi - 0.2f32 as f64).cos() * bob as f64).abs() as f32 * 5.0;
        view = view.rotate_x(java_to_radians(pitch_offset));
        view.rotate_x(java_to_radians(tilt))
    }
}

/// Cámara perspectiva de primera persona, lista para alimentar el renderer OpenGL.
///
/// La vista y la proyección se construyen con [`Mat4f`], que reproduce las
/// operaciones de `org.joml.Matrix4f`. `glam` solo se usa como contenedor para
/// subir la matriz a OpenGL; el cálculo previo conserva el orden y la precisión
/// de Java para que las columnas de la vista y la inversa coincidan bit a bit.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    position: Vec3,
    yaw_degrees: f32,
    pitch_degrees: f32,
    vertical_fov_degrees: f32,
    near_plane: f32,
    far_plane: f32,
    effects: Option<CameraEffects>,
}

impl Camera {
    const NEAR_PLANE: f32 = 0.05;
    /// FOV con el que arranca `Odeug.currentFov`.
    pub const INITIAL_FOV_DEGREES: f32 = 70.0;
    /// `Odeug.DEFAULT_FOV_DEGREES`, base de `getTargetFovDegrees`.
    pub const DEFAULT_FOV_DEGREES: f32 = 75.0;

    /// Crea una cámara con el FOV por defecto de Odeug (75°).
    pub fn new(position: Vec3, yaw_degrees: f32, pitch_degrees: f32) -> Self {
        Self::with_fov_degrees(
            position,
            yaw_degrees,
            pitch_degrees,
            Self::DEFAULT_FOV_DEGREES,
        )
    }

    /// Crea una cámara con un FOV vertical explícito.
    ///
    /// `vertical_fov_degrees` corresponde al `currentFov` de Java, que empieza
    /// en 70° y se interpola hacia el objetivo del jugador.
    pub fn with_fov_degrees(
        position: Vec3,
        yaw_degrees: f32,
        pitch_degrees: f32,
        vertical_fov_degrees: f32,
    ) -> Self {
        Self {
            position,
            yaw_degrees,
            pitch_degrees: pitch_degrees.clamp(-89.9, 89.9),
            vertical_fov_degrees,
            near_plane: Self::NEAR_PLANE,
            far_plane: 1000.0,
            effects: None,
        }
    }

    /// Añade los efectos de cámara de `Odeug.applyCameraEffects`.
    ///
    /// Sin llamar a este método la cámara mantiene la vista pura que usan los
    /// fixtures de JOML. El jugador llama a esta variante en cada frame para
    /// reproducir el render real.
    pub fn with_effects(mut self, effects: CameraEffects) -> Self {
        self.effects = Some(effects);
        self
    }

    pub fn position(&self) -> Vec3 {
        self.position
    }

    pub fn forward(&self) -> Vec3 {
        // Réplica de `Player.getForwardVector`: los ángulos se convierten a
        // radianes en double y se truncan a float, y la trigonometría se evalúa
        // en double antes de volver a float.
        let rad_yaw = java_to_radians(self.yaw_degrees + 90.0);
        let rad_pitch = java_to_radians(self.pitch_degrees);
        let cos_pitch = java_cos(rad_pitch) as f32;
        // Convención de Player.java: yaw -90° mira hacia -Z y 0° hacia +X.
        Vec3::new(
            (java_sin(rad_yaw) * cos_pitch as f64) as f32,
            -(java_sin(rad_pitch) as f32),
            -(java_cos(rad_yaw) * cos_pitch as f64) as f32,
        )
        .normalize_or_zero()
    }

    /// Reconstruye el rayo del centro de pantalla invirtiendo la misma matriz VP del render.
    pub fn crosshair_ray(&self, aspect_ratio: f32) -> (Vec3, Vec3) {
        // Equivale a `Matrix4f.unprojectRay` con el centro del viewport: se
        // desproyectan los planos cercano y lejano en NDC y se normaliza la
        // dirección resultante.
        let inverse = self.inverse_view_projection(aspect_ratio);
        let unproject = |z| {
            let point = inverse.transform_vec4(Vec4::new(0.0, 0.0, z, 1.0));
            point.truncate() / point.w
        };
        let near = unproject(-1.0);
        let far = unproject(1.0);
        (near, (far - near).normalize_or_zero())
    }

    /// Matriz de vista JOML: `Rx(pitch) * Ry(yaw + 90) * T(-ojo)`.
    pub fn view_matrix(&self) -> Mat4 {
        self.joml_view().to_glam()
    }

    /// Proyección perspectiva JOML con `near = 0.05` y `far = 1000`.
    pub fn projection_matrix(&self, aspect_ratio: f32) -> Mat4 {
        self.joml_projection(aspect_ratio).to_glam()
    }

    /// Producto `projection * view` calculado con el orden de JOML.
    pub fn view_projection(&self, aspect_ratio: f32) -> Mat4 {
        self.joml_view_projection(aspect_ratio).to_glam()
    }

    /// Inversa de la matriz VP calculada con la expansión por cofactores de JOML.
    ///
    /// Se usa para desproyectar el rayo central y para reconstruir las
    /// direcciones del fondo del cielo, igual que `new Matrix4f(vp).invert()`
    /// en Java.
    pub fn inverse_view_projection(&self, aspect_ratio: f32) -> Mat4f {
        self.joml_view_projection(aspect_ratio).invert()
    }

    fn joml_view_projection(&self, aspect_ratio: f32) -> Mat4f {
        // JOML usa `mulPerspectiveAffine` porque la proyección es perspectiva y
        // la vista es afín; el producto genérico no da los mismos bits.
        self.joml_projection(aspect_ratio)
            .mul_perspective_affine(self.joml_view())
    }

    fn joml_projection(&self, aspect_ratio: f32) -> Mat4f {
        let safe_aspect = if aspect_ratio.is_finite() && aspect_ratio > 0.0 {
            aspect_ratio
        } else {
            1.0
        };
        Mat4f::perspective(
            java_to_radians(self.vertical_fov_degrees),
            safe_aspect,
            self.near_plane,
            self.far_plane,
        )
    }

    fn joml_view(&self) -> Mat4f {
        // Java construye la vista sobre una identidad:
        // `rotate(pitch, 1, 0, 0)` usa `rotationX`, luego `rotate(yaw + 90, 0, 1, 0)`
        // multiplica por `rotationY` y `translate` escribe la traslación.
        //
        // Con efectos, `applyCameraEffects` ya dejó la matriz fuera de la
        // identidad, así que la rotación de pitch debe usar `rotateXInternal`
        // (la variante `rotate_x`), no `rotationX` directo.
        let view = match self.effects {
            None => Mat4f::rotation_x(java_to_radians(self.pitch_degrees)),
            Some(effects) => effects
                .joml_matrix()
                .rotate_x(java_to_radians(self.pitch_degrees)),
        };
        view.rotate_y(java_to_radians(self.yaw_degrees + 90.0))
            .translate(-self.position.x, -self.position.y, -self.position.z)
    }

    /// Primera columna de la matriz de vista antes de normalizar.
    ///
    /// Java obtiene `camRight` de `view.m00/m10/m20` y lo normaliza en
    /// `Odeug.renderFrame`; estos métodos exponen esas mismas columnas para que
    /// los renderers de cielo y los quads celestes compartan la orientación.
    pub fn right(&self) -> Vec3 {
        self.joml_view().row_x()
    }

    /// Segunda columna de la matriz de vista antes de normalizar.
    ///
    /// Equivale a `view.m01/m11/m21` en Java. El renderer la normaliza antes de
    /// construir los quads del sol, la luna y el eclipse.
    pub fn up(&self) -> Vec3 {
        self.joml_view().row_y()
    }

    pub fn yaw_degrees(&self) -> f32 {
        self.yaw_degrees
    }

    pub fn pitch_degrees(&self) -> f32 {
        self.pitch_degrees
    }
}

/// `Math.toRadians` de Java: división y multiplicación en double, cast a float.
fn java_to_radians(degrees: f32) -> f32 {
    (degrees as f64 / 180.0 * std::f64::consts::PI) as f32
}

/// `Math.sin` de Java: recibe un float promovido a double y devuelve double.
fn java_sin(value: f32) -> f64 {
    (value as f64).sin()
}

/// `Math.cos` de Java: recibe un float promovido a double y devuelve double.
fn java_cos(value: f32) -> f64 {
    (value as f64).cos()
}
