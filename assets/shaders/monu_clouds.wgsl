
#import bevy_pbr::forward_io::VertexOutput

@group(#{MATERIAL_BIND_GROUP}) @binding(0)
var<uniform> camera_position: vec4<f32>;

@group(#{MATERIAL_BIND_GROUP}) @binding(1)
var<uniform> cloud_bounds: vec4<f32>;

@group(#{MATERIAL_BIND_GROUP}) @binding(2)
var<uniform> cloud_shape: vec4<f32>;

@group(#{MATERIAL_BIND_GROUP}) @binding(3)
var<uniform> cloud_optics: vec4<f32>;

@group(#{MATERIAL_BIND_GROUP}) @binding(4)
var<uniform> cloud_quality: vec4<f32>;

// Быстрый 3D-хэш без дорогого sin()
fn hash31(p: vec3<f32>) -> f32 {
    var p3 = fract(p * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);

    let n000 = hash31(i);
    let n100 = hash31(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = hash31(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = hash31(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = hash31(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = hash31(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = hash31(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = hash31(i + vec3<f32>(1.0, 1.0, 1.0));

    let x00 = mix(n000, n100, u.x);
    let x10 = mix(n010, n110, u.x);
    let x01 = mix(n001, n101, u.x);
    let x11 = mix(n011, n111, u.x);

    return mix(mix(x00, x10, u.y), mix(x01, x11, u.y), u.z);
}

fn fbm_base(p: vec3<f32>) -> f32 {
    var value = noise3(p) * 0.65;
    value += noise3(p * 2.07 + vec3<f32>(13.1, 7.4, 5.2)) * 0.35;
    return value;
}

fn height_gradient(h_frac: f32) -> f32 {
    // Плоское основание облака снизу и округлые шапки сверху
    let bottom = smoothstep(0.0, 0.16, h_frac);
    let top = 1.0 - smoothstep(0.55, 1.0, h_frac);
    return bottom * top;
}

fn sample_cloud(position: vec3<f32>, h_frac: f32) -> f32 {
    let grad = height_gradient(h_frac);
    if (grad <= 0.001) {
        return 0.0;
    }

    let shape = fbm_base(position * cloud_shape.z) * grad;
    let coverage = clamp(cloud_shape.x, 0.01, 0.99);
    let threshold = 1.0 - coverage;

    // Ранний выход для пустого пространства (экономит вычисление деталей)
    if (shape < threshold - 0.12) {
        return 0.0;
    }

    let detail = noise3(position * cloud_shape.w);
    let eroded = shape - (1.0 - detail) * cloud_quality.w * 0.35;
    let density = smoothstep(threshold, min(threshold + 0.25, 1.0), eroded);

    return density * cloud_shape.y;
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let origin = camera_position.xyz;
    let entry = mesh.world_position.xyz;
    let direction = normalize(entry - origin);

    let box_min = vec3<f32>(cloud_bounds.x - 25000.0, cloud_bounds.y, cloud_bounds.z - 25000.0);
    let box_max = vec3<f32>(cloud_bounds.x + 25000.0, cloud_bounds.y + cloud_bounds.w, cloud_bounds.z + 25000.0);

    let safe_dir = select(vec3<f32>(0.00001), direction, abs(direction) > vec3<f32>(0.00001));
    let inv_dir = 1.0 / safe_dir;

    let t1 = (box_min - origin) * inv_dir;
    let t2 = (box_max - origin) * inv_dir;

    let t_near = max(max(min(t1.x, t2.x), min(t1.y, t2.y)), min(t1.z, t2.z));
    var t_far = min(min(max(t1.x, t2.x), max(t1.y, t2.y)), max(t1.z, t2.z));

    let start = max(t_near, 0.0);
    // Ограничиваем дальность луча 16 км, чтобы горизонт не съедал FPS
    t_far = min(t_far, start + 16000.0);

    if (t_far <= start) {
        discard;
    }

    // Статический screen-space дизеринг без временного мерцания
    let jitter = hash31(vec3<f32>(floor(mesh.position.xy), 0.0));
    let steps = clamp(u32(cloud_quality.x), 12u, 24u);
    let step_length = (t_far - start) / f32(steps);

    var transmittance = 1.0;
    var accumulated = vec3<f32>(0.0);

    // Плавный и заметный дрейф облаков по ветру
    let wind_cycle = fract(cloud_optics.w * 0.0005) * 24000.0;
    let wind_offset = vec3<f32>(
        cloud_optics.z * wind_cycle,
        0.0,
        cloud_optics.z * wind_cycle * 0.25
    );

    let shadow_color = vec3<f32>(0.52, 0.60, 0.74);
    let sun_color = vec3<f32>(1.0, 0.97, 0.92);

    for (var i = 0u; i < steps; i = i + 1u) {
        let t = start + (f32(i) + jitter) * step_length;
        let world_pos = origin + direction * t;
        let h_frac = clamp((world_pos.y - cloud_bounds.y) / max(cloud_bounds.w, 1.0), 0.0, 1.0);

        let density = sample_cloud(world_pos - wind_offset, h_frac);
        if (density > 0.001) {
            let absorption = density * cloud_optics.x * step_length * 0.0018;
            let sample_trans = exp(-absorption);

            // Вертикальное затенение + просветы по краям (powder effect)
            let powder = 1.0 - exp(-absorption * 2.5);
            let light = mix(shadow_color, sun_color, clamp(h_frac * 0.85 + 0.15, 0.0, 1.0))
                * mix(1.0, 0.75 + 0.45 * powder, cloud_optics.y);

            accumulated += light * (transmittance * (1.0 - sample_trans));
            transmittance *= sample_trans;

            if (transmittance < 0.02) {
                break;
            }
        }
    }

    let alpha = 1.0 - transmittance;
    if (alpha < 0.005) {
        discard;
    }

    // Мягкое растворение облаков у самого горизонта
    let horizon_fade = 1.0 - smoothstep(8000.0, 16000.0, start);
    let final_alpha = alpha * horizon_fade;
    let color = accumulated / max(alpha, 0.001);

    return vec4<f32>(color, final_alpha);
}
