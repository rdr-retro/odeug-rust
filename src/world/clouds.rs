//! Nubes volumétricas estilo PS2 con ray-marching simplificado.
//!
//! Reemplaza el sistema de voxels por nubes procedurales suaves,
//! con ruido 3D multi-octava, iluminación solar/lunar y animación.

/// Altura base de la capa de nubes
pub const CLOUD_BASE_HEIGHT: f32 = 120.0;
/// Grosor vertical de la capa de nubes
pub const CLOUD_LAYER_THICKNESS: f32 = 40.0;
/// Radio horizontal de cobertura alrededor de la cámara
/// (mantenido por compatibilidad, ya no usado: las nubes son infinitas).
#[allow(dead_code)]
pub const CLOUD_COVERAGE_RADIUS: f32 = 800.0;
/// Velocidad de deriva de las nubes
pub const CLOUD_DRIFT_SPEED: f32 = 0.3;

/// Estado de animación de las nubes
#[derive(Clone, Copy, Debug, Default)]
pub struct CloudState {
    time: f32,
    coverage: f32,
    target_coverage: f32,
}

impl CloudState {
    pub fn new() -> Self {
        Self {
            time: 0.0,
            coverage: 0.5,
            target_coverage: 0.5,
        }
    }

    pub fn update(&mut self, dt: f32, rain_strength: f32) {
        self.time += dt * CLOUD_DRIFT_SPEED;
        // Base coverage of 0.4, increased by rain up to 1.0
        self.target_coverage = (0.4 + rain_strength * 0.6).clamp(0.0, 1.0);
        self.coverage += (self.target_coverage - self.coverage) * dt * 0.5;
    }

    pub fn time(&self) -> f32 {
        self.time
    }

    pub fn coverage(&self) -> f32 {
        self.coverage
    }
}

/// Vértices para un quad de pantalla completa (para ray-marching de nubes)
pub fn cloud_screen_quad_vertices() -> Vec<f32> {
    // Posición (NDC) + UV
    vec![
        -1.0, -1.0, 0.0, 1.0, 0.0, 0.0, 1.0, -1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0,
        1.0, -1.0, -1.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0, -1.0, 1.0, 0.0, 1.0,
        0.0, 1.0,
    ]
}

/// Shaders para nubes volumétricas estilo PS2
pub const CLOUD_VERTEX_SHADER: &str = r#"#version 330 core
layout (location = 0) in vec3 aPosition;
layout (location = 1) in vec2 aUv;
out vec2 vUv;
out vec3 vRayDir;
uniform mat4 uInvViewProjection;
uniform vec3 uCameraPos;
void main() {
    vUv = aUv;
    // Use far plane (z=1.0) for full-screen quad to get proper ray direction
    vec4 clipPos = vec4(aPosition.xy, 1.0, 1.0);
    vec4 worldPos = uInvViewProjection * clipPos;
    worldPos.xyz /= worldPos.w;
    vRayDir = normalize(worldPos.xyz - uCameraPos);
    gl_Position = vec4(aPosition, 1.0);
}
"#;

pub const CLOUD_FRAGMENT_SHADER: &str = r#"#version 330 core
in vec2 vUv;
in vec3 vRayDir;
uniform mat4 uInvViewProjection;
uniform vec3 uCameraPos;
uniform vec3 uSunDir;
uniform vec3 uMoonDir;
uniform float uTime;
uniform float uCoverage;
uniform float uDaylight;
uniform vec3 uCloudColor;
uniform vec3 uAmbientColor;
uniform float uCloudBaseHeight;
uniform float uCloudLayerThickness;
uniform mat4 uViewProjection;
out vec4 FragColor;

float hash(vec3 p) {
    return fract(sin(dot(p, vec3(127.1, 311.7, 74.7))) * 43758.5453123);
}

float noise3d(vec3 p) {
    vec3 i = floor(p);
    vec3 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = mix(hash(i), hash(i + vec3(1,0,0)), f.x);
    float b = mix(hash(i + vec3(0,1,0)), hash(i + vec3(1,1,0)), f.x);
    float c = mix(hash(i + vec3(0,0,1)), hash(i + vec3(1,0,1)), f.x);
    float d = mix(hash(i + vec3(0,1,1)), hash(i + vec3(1,1,1)), f.x);
    float e = mix(a, b, f.y);
    float f_ = mix(c, d, f.y);
    return mix(e, f_, f.z);
}

float fbm(vec3 p) {
    float value = 0.0;
    float amplitude = 0.5;
    for (int i = 0; i < 3; i++) {
        value += amplitude * noise3d(p);
        p *= 2.0;
        amplitude *= 0.5;
    }
    return value;
}

// Ruido de detalle simplificado para erosión de bordes
float detail_noise(vec3 p) {
    return abs(noise3d(p * 2.0)) * 0.5;
}

// Densidad de nube en un punto
float cloud_density(vec3 pos, float coverage) {
    // Coordenadas locales de nube
    vec3 p = pos * 0.003;
    p.y *= 1.5; // Estirar verticalmente
    
    // Deriva temporal
    p.x += uTime * 0.03;
    p.z += uTime * 0.02;
    p.y += uTime * 0.005;
    
    // Forma base con fBm
    float density = fbm(p);
    
    // Erosión de bordes para aspecto natural
    float erosion = detail_noise(p * 3.0) * 0.3;
    density -= erosion;
    
    // Capa vertical - más denso en el centro
    float layer = 1.0 - abs(pos.y - uCloudBaseHeight - uCloudLayerThickness * 0.5) / (uCloudLayerThickness * 0.5);
    layer = smoothstep(0.0, 1.0, layer);
    density *= layer;
    
    // Cobertura global
    density *= coverage;
    
    // Suavizar transiciones
    density = smoothstep(0.08, 0.45, density);
    
    return clamp(density, 0.0, 1.0);
}

// Iluminación simple: sun + moon + ambient
vec3 cloud_lighting(float density, float daylight, vec3 ray_dir) {
    if (density <= 0.0) return vec3(0.0);
    
    // Dirección hacia el sol/luna
    vec3 light_dir = mix(uMoonDir, uSunDir, daylight);
    vec3 light_color = mix(vec3(0.6, 0.55, 0.5), vec3(1.0, 0.95, 0.85), daylight);
    
    // Fase simplificada - scatter forward
    float cos_angle = max(dot(-ray_dir, normalize(light_dir)), 0.0);
    float phase = 1.0 + 0.5 * cos_angle;
    
    // Atenuación por densidad (auto-sombreado)
    float shadow = exp(-density * 2.0);
    
    vec3 color = uCloudColor * light_color * phase * shadow;
    color += uAmbientColor * density * 0.3;
    
    return color;
}

void main() {
    // Ray origin and direction from vertex shader
    vec3 ray_origin = uCameraPos;
    vec3 ray_dir = vRayDir;
    
    // Intersección con caja de nubes
    float cloud_min_y = uCloudBaseHeight;
    float cloud_max_y = uCloudBaseHeight + uCloudLayerThickness;
    
    float t1 = (cloud_min_y - ray_origin.y) / ray_dir.y;
    float t2 = (cloud_max_y - ray_origin.y) / ray_dir.y;
    float t_near = min(t1, t2);
    float t_far = max(t1, t2);
    
    // Ray marching
    t_near = max(t_near, 0.0);
    if (t_near >= t_far) {
        discard;
    }
    
    const int MAX_STEPS = 64;
    float step_size = (t_far - t_near) / float(MAX_STEPS);
    float t = t_near;
    
    vec3 accumulated_color = vec3(0.0);
    float accumulated_alpha = 0.0;
    float first_hit_depth = -1.0;
    
    for (int i = 0; i < MAX_STEPS; i++) {
        vec3 pos = ray_origin + ray_dir * t;
        float density = cloud_density(pos, uCoverage);
        
        if (density > 0.01) {
            if (first_hit_depth < 0.0) {
                first_hit_depth = t;
            }
            vec3 light = cloud_lighting(density, uDaylight, ray_dir);
            
            float alpha = density * step_size * 0.35;
            alpha = min(alpha, 1.0 - accumulated_alpha);
            
            accumulated_color += light * alpha;
            accumulated_alpha += alpha;
            
            if (accumulated_alpha > 0.98) break;
        }
        
        t += step_size;
        if (t >= t_far) break;
    }
    
    // Fade por distancia horizontal
    vec3 far_pos = ray_origin + ray_dir * t_far;
    accumulated_color *= 1.0;
    accumulated_alpha *= 1.0;
    
    if (accumulated_alpha < 0.005) {
        discard;
    }
    
    // Write actual depth for proper depth testing
    float hit_depth = first_hit_depth > 0.0 ? first_hit_depth : t_far;
    vec4 clip_pos = uViewProjection * vec4(ray_origin + ray_dir * hit_depth, 1.0);
    gl_FragDepth = clip_pos.z / clip_pos.w * 0.5 + 0.5;
    
    FragColor = vec4(accumulated_color, accumulated_alpha);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_state_updates_coverage() {
        let mut state = CloudState::new();
        state.update(1.0, 1.0);
        assert!(state.coverage() > 0.5);
    }

    #[test]
    fn screen_quad_has_correct_vertices() {
        let vertices = cloud_screen_quad_vertices();
        assert_eq!(vertices.len(), 6 * 6); // 6 vertices, 6 floats each
    }
}
