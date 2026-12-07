//! Port de `world.generation.procedural.ProceduralNoise`.
//!
//! Todas las operaciones enteras usan aritmética de 64 bits con envolvente,
//! igual que `long` en Java.

pub struct ProceduralNoise;

impl ProceduralNoise {
    pub fn mix_seed(seed: i64, salt: &str) -> i64 {
        let mut value = seed ^ 0x9E37_79B9_7F4A_7C15u64 as i64;
        for unit in salt.encode_utf16() {
            value ^= unit as i64;
            value = value.wrapping_mul(0xBF58_476D_1CE4_E5B9u64 as i64);
            value ^= ((value as u64) >> 27) as i64;
        }
        value
    }

    pub fn white2d(seed: i64, x: i32, z: i32) -> f64 {
        let salt = format!("{x}:{z}");
        Self::white_from_mixed(Self::mix_seed(seed, &salt))
    }

    pub fn value2d(seed: i64, x: f64, z: f64) -> f64 {
        let x0 = fast_floor(x);
        let z0 = fast_floor(z);
        let x1 = x0.wrapping_add(1);
        let z1 = z0.wrapping_add(1);

        let tx = fade(x - x0 as f64);
        let tz = fade(z - z0 as f64);

        let n00 = Self::white2d(seed, x0, z0);
        let n10 = Self::white2d(seed, x1, z0);
        let n01 = Self::white2d(seed, x0, z1);
        let n11 = Self::white2d(seed, x1, z1);

        let nx0 = lerp(n00, n10, tx);
        let nx1 = lerp(n01, n11, tx);
        lerp(nx0, nx1, tz)
    }

    pub fn value3d(seed: i64, x: f64, y: f64, z: f64) -> f64 {
        let x0 = fast_floor(x);
        let y0 = fast_floor(y);
        let z0 = fast_floor(z);
        let x1 = x0.wrapping_add(1);
        let y1 = y0.wrapping_add(1);
        let z1 = z0.wrapping_add(1);

        let tx = fade(x - x0 as f64);
        let ty = fade(y - y0 as f64);
        let tz = fade(z - z0 as f64);

        let n000 = Self::white3d(seed, x0, y0, z0);
        let n100 = Self::white3d(seed, x1, y0, z0);
        let n010 = Self::white3d(seed, x0, y1, z0);
        let n110 = Self::white3d(seed, x1, y1, z0);
        let n001 = Self::white3d(seed, x0, y0, z1);
        let n101 = Self::white3d(seed, x1, y0, z1);
        let n011 = Self::white3d(seed, x0, y1, z1);
        let n111 = Self::white3d(seed, x1, y1, z1);

        let x00 = lerp(n000, n100, tx);
        let x10 = lerp(n010, n110, tx);
        let x01 = lerp(n001, n101, tx);
        let x11 = lerp(n011, n111, tx);
        let y0v = lerp(x00, x10, ty);
        let y1v = lerp(x01, x11, ty);
        lerp(y0v, y1v, tz)
    }

    pub fn fbm2d(
        seed: i64,
        x: f64,
        z: f64,
        octaves: i32,
        persistence: f64,
        lacunarity: f64,
    ) -> f64 {
        let mut amplitude = 1.0;
        let mut frequency = 1.0;
        let mut total = 0.0;
        let mut normalization = 0.0;
        for i in 0..octaves {
            total += Self::value2d(
                seed.wrapping_add((i as i64).wrapping_mul(131)),
                x * frequency,
                z * frequency,
            ) * amplitude;
            normalization += amplitude;
            amplitude *= persistence;
            frequency *= lacunarity;
        }
        if normalization == 0.0 {
            0.0
        } else {
            total / normalization
        }
    }

    pub fn ridged2d(seed: i64, x: f64, z: f64, octaves: i32) -> f64 {
        let mut amplitude = 1.0;
        let mut frequency = 1.0;
        let mut total = 0.0;
        let mut normalization = 0.0;
        for i in 0..octaves {
            let sample = Self::value2d(
                seed.wrapping_add((i as i64).wrapping_mul(97)),
                x * frequency,
                z * frequency,
            );
            total += (1.0 - sample.abs()) * amplitude;
            normalization += amplitude;
            amplitude *= 0.5;
            frequency *= 2.0;
        }
        if normalization == 0.0 {
            0.0
        } else {
            (total / normalization) * 2.0 - 1.0
        }
    }

    fn white3d(seed: i64, x: i32, y: i32, z: i32) -> f64 {
        let salt = format!("{x}:{y}:{z}");
        Self::white_from_mixed(Self::mix_seed(seed, &salt))
    }

    fn white_from_mixed(mut mixed: i64) -> f64 {
        mixed ^= ((mixed as u64) >> 30) as i64;
        mixed = mixed.wrapping_mul(0xBF58_476D_1CE4_E5B9u64 as i64);
        mixed ^= ((mixed as u64) >> 27) as i64;
        mixed = mixed.wrapping_mul(0x94D0_49BB_1331_11EBu64 as i64);
        mixed ^= ((mixed as u64) >> 31) as i64;
        ((mixed & 0xFFFF_FFFF) as f64 / 0xFFFF_FFFFu32 as f64) * 2.0 - 1.0
    }
}

/// `(int) value` con la semántica de Java: trunca hacia cero, satura y NaN → 0.
fn java_double_to_int(value: f64) -> i32 {
    if value.is_nan() {
        return 0;
    }
    if value >= i32::MAX as f64 {
        return i32::MAX;
    }
    if value <= i32::MIN as f64 {
        return i32::MIN;
    }
    value.trunc() as i32
}

fn fast_floor(value: f64) -> i32 {
    let int_value = java_double_to_int(value);
    if value < int_value as f64 {
        int_value.wrapping_sub(1)
    } else {
        int_value
    }
}

fn fade(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn white_noise_is_deterministic_and_normalized() {
        for &(x, z) in &[(0, 0), (1, -1), (123, 456), (-100000, 100000)] {
            let value = ProceduralNoise::white2d(12345, x, z);
            assert_eq!(value, ProceduralNoise::white2d(12345, x, z));
            assert!((-1.0..=1.0).contains(&value));
        }
        assert_ne!(
            ProceduralNoise::white2d(1, 2, 3),
            ProceduralNoise::white2d(2, 2, 3)
        );
    }

    #[test]
    fn value_noise_matches_corner_interpolation() {
        let exact = ProceduralNoise::value2d(7, 3.0, -2.0);
        assert_eq!(ProceduralNoise::white2d(7, 3, -2), exact);
        let inside = ProceduralNoise::value2d(7, 3.5, -1.5);
        assert!((-1.0..=1.0).contains(&inside));
    }

    #[test]
    fn fast_floor_and_saturation_match_java_cast() {
        assert_eq!(3, fast_floor(3.9));
        assert_eq!(-4, fast_floor(-3.1));
        assert_eq!(0, fast_floor(f64::NAN));
        assert_eq!(i32::MAX, fast_floor(f64::INFINITY));
        assert_eq!(i32::MAX, fast_floor(f64::NEG_INFINITY));
        assert_eq!(i32::MIN, java_double_to_int(f64::NEG_INFINITY));
    }
}
