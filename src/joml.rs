//! Subconjunto fiel de `org.joml.Matrix4f` usado por la cámara y el cielo.
//!
//! El port necesita que la matriz de vista, la proyección, el producto
//! `projection * view` y la inversa coincidan bit a bit con Java. `glam`
//! calcula el producto con otro orden de suma y usa `f32::sin_cos`, mientras que
//! JOML usa `Math.sin`/`Math.cos` en `double` y multiplica de izquierda a
//! derecha. Este módulo reproduce esas operaciones con la misma precisión y el
//! mismo orden que JOML 1.10.7 configurado con `joml.useMathFma=false`.
//!
//! La representación interna es `m[fila][columna]`, igual que los campos
//! `m00..m33` de JOML. [`Mat4f::to_glam`] adapta el resultado al formato de
//! columnas que espera el renderer.

use glam::{Mat4, Vec3, Vec4};

/// Matriz 4×4 con la misma semántica que `org.joml.Matrix4f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4f {
    /// Elementos indexados como `m[fila][columna]`.
    pub m: [[f32; 4]; 4],
}

impl Mat4f {
    /// Matriz identidad, equivalente a `new Matrix4f()`.
    pub const fn identity() -> Self {
        Self {
            m: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    /// Matriz cero, usada por `perspective` como punto de partida.
    pub const fn zero() -> Self {
        Self { m: [[0.0; 4]; 4] }
    }

    /// Réplica de `Matrix4f.perspective(fovy, aspect, zNear, zFar)`.
    ///
    /// `Math.tan` se evalúa en `f64` sobre el ángulo ya redondeado a `f32` y el
    /// resultado se trunca a `f32`, igual que Java.
    pub fn perspective(fovy: f32, aspect: f32, z_near: f32, z_far: f32) -> Self {
        let mut result = Self::zero();
        let h = ((fovy * 0.5) as f64).tan() as f32;
        result.m[0][0] = 1.0 / (h * aspect);
        result.m[1][1] = 1.0 / h;
        result.m[2][2] = (z_far + z_near) / (z_near - z_far);
        result.m[2][3] = 2.0 * z_far * z_near / (z_near - z_far);
        result.m[3][2] = -1.0;
        result
    }

    /// Réplica de `Matrix4f.rotationX(ang)`.
    ///
    /// Construye una rotación pura en X desde la identidad. A diferencia de
    /// multiplicar por una matriz de rotación, JOML asigna directamente
    /// `m12 = sin` y `m21 = -sin`, lo que conserva el signo de los ceros
    /// (por ejemplo `m21 = -0.0` cuando el ángulo es cero).
    pub fn rotation_x(angle: f32) -> Self {
        let sin = joml_sin(angle);
        let cos = joml_cos_from_sin(sin, angle);
        let mut result = Self::identity();
        result.m[1][1] = cos;
        result.m[2][1] = sin;
        result.m[1][2] = -sin;
        result.m[2][2] = cos;
        result
    }

    /// Réplica de `Matrix4f.rotateX(ang)`.
    ///
    /// JOML calcula `sin` con [`joml_sin`] y el coseno con
    /// [`joml_cos_from_sin`]; no usa `Math.cos`. Esa diferencia cambia, por
    /// ejemplo, `cos(90°)` de `-4.37e-8` a `-0.0` y afecta al signo de los ceros
    /// de la matriz de vista.
    pub fn rotate_x(self, angle: f32) -> Self {
        let sin = joml_sin(angle);
        let cos = joml_cos_from_sin(sin, angle);
        self.rotate_x_cos_sin(cos, sin)
    }

    /// Variante de `rotateX` que recibe coseno y seno ya calculados.
    pub fn rotate_x_cos_sin(self, cos: f32, sin: f32) -> Self {
        let mut result = self;
        for row in 0..4 {
            let column_one = self.m[row][1];
            let column_two = self.m[row][2];
            result.m[row][1] = column_one * cos + column_two * sin;
            result.m[row][2] = column_two * cos - column_one * sin;
        }
        result
    }

    /// Réplica de `Matrix4f.rotationY(ang)`.
    ///
    /// Asigna directamente los cuatro elementos de la rotación, igual que
    /// `rotationX`. La diferencia con [`Mat4f::rotate_y`] son los ceros con
    /// signo cuando el ángulo es `0` o `-0`.
    pub fn rotation_y(angle: f32) -> Self {
        let sin = joml_sin(angle);
        let cos = joml_cos_from_sin(sin, angle);
        let mut result = Self::identity();
        result.m[0][0] = cos;
        result.m[2][0] = -sin;
        result.m[0][2] = sin;
        result.m[2][2] = cos;
        result
    }

    /// Réplica de `Matrix4f.rotateY(ang)`.
    pub fn rotate_y(self, angle: f32) -> Self {
        let sin = joml_sin(angle);
        let cos = joml_cos_from_sin(sin, angle);
        self.rotate_y_cos_sin(cos, sin)
    }

    /// Variante de `rotateY` que recibe coseno y seno ya calculados.
    pub fn rotate_y_cos_sin(self, cos: f32, sin: f32) -> Self {
        let mut result = self;
        for row in 0..4 {
            let column_zero = self.m[row][0];
            let column_two = self.m[row][2];
            result.m[row][0] = column_zero * cos - column_two * sin;
            result.m[row][2] = column_zero * sin + column_two * cos;
        }
        result
    }

    /// Réplica de `Matrix4f.rotationZ(ang)`.
    ///
    /// Asigna directamente los cuatro elementos de la rotación, igual que
    /// `rotationX` y `rotationY`.
    pub fn rotation_z(angle: f32) -> Self {
        let sin = joml_sin(angle);
        let cos = joml_cos_from_sin(sin, angle);
        let mut result = Self::identity();
        result.m[0][0] = cos;
        result.m[1][0] = sin;
        result.m[0][1] = -sin;
        result.m[1][1] = cos;
        result
    }

    /// Réplica de la rama `rotateTranslation` para una rotación en Z.
    ///
    /// JOML detecta que la matriz solo contiene traslación y, en lugar de
    /// multiplicar la rotación existente, reemplaza la parte lineal por
    /// `rotationZ` y vuelve a escribir la traslación. Es la ruta que usa
    /// `applyCameraEffects` después del primer `translate`, y explica los ceros
    /// con signo de la vista.
    pub fn rotate_z_translation(self, angle: f32) -> Self {
        let mut result = Self::rotation_z(angle);
        result.m[0][3] = self.m[0][3];
        result.m[1][3] = self.m[1][3];
        result.m[2][3] = self.m[2][3];
        result
    }

    /// Réplica de `Matrix4f.rotateZ(ang)`.
    ///
    /// JOML delega en `rotateTowardsXY` y actualiza primero las columnas 0 y 1.
    /// La agrupación de cada elemento coincide con `fma(a, b, c) == a*b + c`,
    /// incluido el signo de ceros como `m01 * -sin`.
    pub fn rotate_z(self, angle: f32) -> Self {
        let sin = joml_sin(angle);
        let cos = joml_cos_from_sin(sin, angle);
        let mut result = self;
        for row in 0..4 {
            let column_zero = self.m[row][0];
            let column_one = self.m[row][1];
            result.m[row][0] = joml_fma(column_zero, cos, column_one * sin);
            result.m[row][1] = joml_fma(column_zero, -sin, column_one * cos);
        }
        result
    }

    /// Réplica de `Matrix4f.translation(x, y, z)`.
    ///
    /// JOML usa esta ruta directa cuando la matriz es la identidad. No pasa por
    /// `fma`, así que conserva los signos de los ceros de `x`, `y` y `z`.
    pub fn translation(x: f32, y: f32, z: f32) -> Self {
        let mut result = Self::identity();
        result.m[0][3] = x;
        result.m[1][3] = y;
        result.m[2][3] = z;
        result
    }

    /// Réplica de `Matrix4f.translate(x, y, z)` para matrices no identidad.
    ///
    /// Solo modifica la cuarta columna y agrupa las sumas como JOML:
    /// `m0*x + (m1*y + (m2*z + m3))`, usando [`joml_fma`] sin FMA real.
    pub fn translate(self, x: f32, y: f32, z: f32) -> Self {
        let mut result = self;
        for row in 0..4 {
            result.m[row][3] = joml_fma(
                self.m[row][0],
                x,
                joml_fma(
                    self.m[row][1],
                    y,
                    joml_fma(self.m[row][2], z, self.m[row][3]),
                ),
            );
        }
        result
    }

    /// Réplica de `this.mul(right)`: producto de matrices `this * right`.
    ///
    /// JOML encadena `Math.fma` de derecha a izquierda:
    /// `a0*b0 + (a1*b1 + (a2*b2 + a3*b3))`. Con `joml.useMathFma=false` cada
    /// paso es `a*b + c` en `f32`, pero la agrupación sigue siendo la misma y
    /// afecta al redondeo y al signo de los ceros.
    pub fn mul(self, right: Self) -> Self {
        let mut result = Self::zero();
        for row in 0..4 {
            for column in 0..4 {
                let last = self.m[row][3] * right.m[3][column];
                let third = self.m[row][2] * right.m[2][column] + last;
                let second = self.m[row][1] * right.m[1][column] + third;
                result.m[row][column] = self.m[row][0] * right.m[0][column] + second;
            }
        }
        result
    }

    /// Réplica de `Matrix4f.mulPerspectiveAffine(right)`.
    ///
    /// JOML usa esta ruta rápida cuando `this` es una proyección perspectiva y
    /// `right` es afín, que es el caso de `projection * view` en la cámara.
    /// Aprovecha los ceros de la proyección, de modo que algunos elementos se
    /// obtienen con un único producto en lugar de la suma completa. Eso cambia
    /// el redondeo y el signo de los ceros, por lo que el resultado no coincide
    /// con [`Mat4f::mul`].
    pub fn mul_perspective_affine(self, right: Self) -> Self {
        let mut result = Self::zero();
        for column in 0..3 {
            result.m[0][column] = self.m[0][0] * right.m[0][column];
            result.m[1][column] = self.m[1][1] * right.m[1][column];
            result.m[2][column] = self.m[2][2] * right.m[2][column];
            result.m[3][column] = self.m[3][2] * right.m[2][column];
        }
        result.m[0][3] = self.m[0][0] * right.m[0][3];
        result.m[1][3] = self.m[1][1] * right.m[1][3];
        result.m[2][3] = self.m[2][2] * right.m[2][3] + self.m[2][3];
        result.m[3][3] = self.m[3][2] * right.m[2][3];
        result
    }

    /// Réplica de `Matrix4f.invert()` para el caso genérico.
    ///
    /// JOML calcula la inversa con la expansión por cofactores de
    /// `invertGenericNonThis` y agrupa las sumas con `Math.fma`. Con
    /// `joml.useMathFma=false` cada `fma(a, b, c)` es `a * b + c`, pero la
    /// agrupación anidada se conserva para que el redondeo coincida bit a bit.
    ///
    /// Los nombres locales `j00..j33` corresponden a los campos de JOML; en la
    /// representación de [`Mat4f`] (fila, columna) se cumple
    /// `j_ab == m[b][a]`.
    pub fn invert(self) -> Self {
        let m = self.m;
        let j00 = m[0][0];
        let j01 = m[1][0];
        let j02 = m[2][0];
        let j03 = m[3][0];
        let j10 = m[0][1];
        let j11 = m[1][1];
        let j12 = m[2][1];
        let j13 = m[3][1];
        let j20 = m[0][2];
        let j21 = m[1][2];
        let j22 = m[2][2];
        let j23 = m[3][2];
        let j30 = m[0][3];
        let j31 = m[1][3];
        let j32 = m[2][3];
        let j33 = m[3][3];

        let a = j00 * j11 - j01 * j10;
        let b = j00 * j12 - j02 * j10;
        let c = j00 * j13 - j03 * j10;
        let d = j01 * j12 - j02 * j11;
        let e = j01 * j13 - j03 * j11;
        let f = j02 * j13 - j03 * j12;
        let g = j20 * j31 - j21 * j30;
        let h = j20 * j32 - j22 * j30;
        let i = j20 * j33 - j23 * j30;
        let j = j21 * j32 - j22 * j31;
        let k = j21 * j33 - j23 * j31;
        let l = j22 * j33 - j23 * j32;

        let det = a * l - b * k + c * j + d * i - e * h + f * g;
        let inv_det = 1.0 / det;

        let r00 = joml_fma(j11, l, joml_fma(-j12, k, j13 * j)) * inv_det;
        let r01 = joml_fma(-j01, l, joml_fma(j02, k, -j03 * j)) * inv_det;
        let r02 = joml_fma(j31, f, joml_fma(-j32, e, j33 * d)) * inv_det;
        let r03 = joml_fma(-j21, f, joml_fma(j22, e, -j23 * d)) * inv_det;
        let r10 = joml_fma(-j10, l, joml_fma(j12, i, -j13 * h)) * inv_det;
        let r11 = joml_fma(j00, l, joml_fma(-j02, i, j03 * h)) * inv_det;
        let r12 = joml_fma(-j30, f, joml_fma(j32, c, -j33 * b)) * inv_det;
        let r13 = joml_fma(j20, f, joml_fma(-j22, c, j23 * b)) * inv_det;
        let r20 = joml_fma(j10, k, joml_fma(-j11, i, j13 * g)) * inv_det;
        let r21 = joml_fma(-j00, k, joml_fma(j01, i, -j03 * g)) * inv_det;
        let r22 = joml_fma(j30, e, joml_fma(-j31, c, j33 * a)) * inv_det;
        let r23 = joml_fma(-j20, e, joml_fma(j21, c, -j23 * a)) * inv_det;
        let r30 = joml_fma(-j10, j, joml_fma(j11, h, -j12 * g)) * inv_det;
        let r31 = joml_fma(j00, j, joml_fma(-j01, h, j02 * g)) * inv_det;
        let r32 = joml_fma(-j30, d, joml_fma(j31, b, -j32 * a)) * inv_det;
        let r33 = joml_fma(j20, d, joml_fma(-j21, b, j22 * a)) * inv_det;

        let mut result = Self::zero();
        result.m[0][0] = r00;
        result.m[1][0] = r01;
        result.m[2][0] = r02;
        result.m[3][0] = r03;
        result.m[0][1] = r10;
        result.m[1][1] = r11;
        result.m[2][1] = r12;
        result.m[3][1] = r13;
        result.m[0][2] = r20;
        result.m[1][2] = r21;
        result.m[2][2] = r22;
        result.m[3][2] = r23;
        result.m[0][3] = r30;
        result.m[1][3] = r31;
        result.m[2][3] = r32;
        result.m[3][3] = r33;
        result
    }

    /// Transforma un vector de 4 componentes como `Matrix4f.transform(Vector4f)`.
    pub fn transform_vec4(self, value: Vec4) -> Vec4 {
        Vec4::new(
            self.m[0][0] * value.x
                + self.m[0][1] * value.y
                + self.m[0][2] * value.z
                + self.m[0][3] * value.w,
            self.m[1][0] * value.x
                + self.m[1][1] * value.y
                + self.m[1][2] * value.z
                + self.m[1][3] * value.w,
            self.m[2][0] * value.x
                + self.m[2][1] * value.y
                + self.m[2][2] * value.z
                + self.m[2][3] * value.w,
            self.m[3][0] * value.x
                + self.m[3][1] * value.y
                + self.m[3][2] * value.z
                + self.m[3][3] * value.w,
        )
    }

    /// Primera fila `(m00, m01, m02)` de la vista.
    ///
    /// Java obtiene `camRight` de `view.m00/m10/m20`, que en la representación
    /// `(fila, columna)` de [`Mat4f`] corresponde a la primera fila. El renderer
    /// la normaliza antes de construir los quads del sol, la luna y el eclipse.
    pub fn row_x(self) -> Vec3 {
        Vec3::new(self.m[0][0], self.m[0][1], self.m[0][2])
    }

    /// Segunda fila `(m10, m11, m12)` de la vista.
    ///
    /// Equivale a `view.m01/m11/m21` en Java.
    pub fn row_y(self) -> Vec3 {
        Vec3::new(self.m[1][0], self.m[1][1], self.m[1][2])
    }

    /// Convierte a `glam::Mat4` en orden columna-mayor para OpenGL.
    pub fn to_glam(self) -> Mat4 {
        Mat4::from_cols(
            Vec4::new(self.m[0][0], self.m[1][0], self.m[2][0], self.m[3][0]),
            Vec4::new(self.m[0][1], self.m[1][1], self.m[2][1], self.m[3][1]),
            Vec4::new(self.m[0][2], self.m[1][2], self.m[2][2], self.m[3][2]),
            Vec4::new(self.m[0][3], self.m[1][3], self.m[2][3], self.m[3][3]),
        )
    }
}

/// `org.joml.Math.fma(float, float, float)` con `joml.useMathFma=false`.
fn joml_fma(a: f32, b: f32, c: f32) -> f32 {
    a * b + c
}

/// `org.joml.Math.sin(float)`: `Math.sin` en `double` truncado a `float`.
fn joml_sin(angle: f32) -> f32 {
    (angle as f64).sin() as f32
}

/// `org.joml.Math.cosFromSin(float, float)` con `FASTMATH` desactivado.
///
/// Calcula `sqrt(1 - sin*sin)` y elige el signo según el cuadrante de
/// `angle + π/2`. El resultado coincide con JOML, incluido el `-0.0` de los
/// ángulos rectos.
fn joml_cos_from_sin(sin: f32, angle: f32) -> f32 {
    let root = ((1.0f32 - sin * sin) as f64).sqrt() as f32;
    let mut shifted = angle + std::f32::consts::FRAC_PI_2;
    let turns = (shifted / std::f32::consts::TAU) as i32 as f32;
    shifted -= turns * std::f32::consts::TAU;
    if (shifted as f64) < 0.0 {
        shifted += std::f32::consts::TAU;
    }
    if shifted >= std::f32::consts::PI {
        -root
    } else {
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_keeps_values() {
        let value = Vec4::new(1.0, 2.0, 3.0, 4.0);
        assert_eq!(Mat4f::identity().transform_vec4(value), value);
    }

    #[test]
    fn perspective_matches_known_gl_layout() {
        let matrix = Mat4f::perspective(std::f32::consts::FRAC_PI_2, 1.0, 0.05, 1000.0);
        assert_eq!(matrix.m[0][0], 1.0);
        assert_eq!(matrix.m[1][1], 1.0);
        assert_eq!(matrix.m[3][2], -1.0);
        assert_eq!(matrix.m[3][3], 0.0);
    }
}
