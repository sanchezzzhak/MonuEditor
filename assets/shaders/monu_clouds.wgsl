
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

fn hash31(p: vec3<f32>) -> f32 {
    return fract(sin(dot(p, vec3<f32>(127.1, 311.7, 74.7))) * 43758.5453);
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);

    let n000 = hash31(i + vec3<f32>(0.0, 0.0, 0.0));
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

    return mix(
        mix(x00, x10, u.y),
        mix(x01, x11, u.y),
        u.z
    );
}

fn fbm(p: vec3<f32>) -> f32 {
    var value = 0.0;
    var amplitude = 0.5;
    var pos = p;

    for (var i = 0; i < 3; i++) {
        value += noise3(pos) * amplitude;
        pos *= 2.03;
        amplitude *= 0.5;
    }

    return value;
}

fn cloud_density(position: vec3<f32>) -> f32 {
    let center = vec3<f32>(
        cloud_bounds.x,
        cloud_bounds.y,
        cloud_bounds.z
    );

    let local = position - center;

    let shape = fbm(local * cloud_shape.z);
    let detail = noise3(local * cloud_shape.w);

    let coverage = clamp(cloud_shape.x, 0.01, 0.99);
    let threshold = 1.0 - coverage;

    let weather_shape = shape + (detail - 0.5) * 0.2;

    let edge_width = mix(0.22, 0.42, cloud_shape.x);

    let edge = max(fwidth(weather_shape), 0.015);
    let smooth_width = max(edge_width, edge * 1.5);

    let density = smoothstep(
        threshold - smooth_width * 0.35,
        min(threshold + smooth_width, 1.0),
        weather_shape
    );

    return density * cloud_shape.y;
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let origin = camera_position.xyz;
    let entry = mesh.world_position.xyz;

    let direction = normalize(entry - origin);

    let half_extent = vec3<f32>(50000.0, 0.0, 50000.0);

    let box_min = vec3<f32>(
        cloud_bounds.x - half_extent.x,
        cloud_bounds.y,
        cloud_bounds.z - half_extent.z
    );

    let box_max = vec3<f32>(
        cloud_bounds.x + half_extent.x,
        cloud_bounds.y + cloud_bounds.w,
        cloud_bounds.z + half_extent.z
    );

    let safe_direction = select(
        vec3<f32>(0.00001),
        direction,
        abs(direction) > vec3<f32>(0.00001)
    );

    let inverse_direction = 1.0 / safe_direction;

    let t1 = (box_min - origin) * inverse_direction;
    let t2 = (box_max - origin) * inverse_direction;

    let t_near = max(
        max(min(t1.x, t2.x), min(t1.y, t2.y)),
        min(t1.z, t2.z)
    );

    let t_far = min(
        min(max(t1.x, t2.x), max(t1.y, t2.y)),
        max(t1.z, t2.z)
    );

    if (t_far <= max(t_near, 0.0)) {
        discard;
    }

    let start = max(t_near, 0.0);
    let ray_length = t_far - start;

    let steps = clamp(u32(cloud_quality.x), 16u, 48u);
    let step_length = ray_length / f32(steps);

    var transmittance = 1.0;
    var accumulated = vec3<f32>(0.0);

    let wind_offset = vec3<f32>(
        cloud_optics.z * cloud_optics.w,
        0.0,
        cloud_optics.z * cloud_optics.w * 0.25
    );

    for (var i = 0u; i < steps; i = i + 1u) {
        let t = start + (f32(i) + 0.5) * step_length;
        let position = origin + direction * t - wind_offset;

        let density = cloud_density(position);

        let absorption = density * cloud_optics.x * step_length * 0.001;
        let sample_transmittance = exp(-absorption);

        let light = vec3<f32>(1.0, 0.96, 0.9);

        accumulated += light *
            (transmittance * (1.0 - sample_transmittance));

        transmittance *= sample_transmittance;

        if (transmittance < 0.01) {
            break;
        }
    }

    let alpha = 1.0 - transmittance;

    if (alpha < 0.005) {
        discard;
    }

    let color = accumulated / max(alpha, 0.001);

    return vec4<f32>(color, alpha);
}
