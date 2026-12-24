#import bevy_pbr::{
forward_io::VertexOutput,
    prepass_utils::prepass_depth,
    view_transformations::position_ndc_to_world,
    mesh_view_bindings::view,
    }

    struct CloudUniforms {
        camera_pos: vec4<f32>,
        layer_params: vec4<f32>,
        shape_params: vec4<f32>,
        wind_and_time: vec4<f32>,
        optics_params: vec4<f32>,
        sun_dir_cirrus: vec4<f32>,
        sun_color_intensity: vec4<f32>,
        sky_zenith_stars: vec4<f32>,
        lightning_data: vec4<f32>,
        quality_params: vec4<f32>,
        algo_params: vec4<f32>,
    };

@group(#{MATERIAL_BIND_GROUP}) @binding(0)
    var<uniform> u_cloud: CloudUniforms;

@group(#{MATERIAL_BIND_GROUP}) @binding(1)
    var noise_3d_tex: texture_3d<f32>;

@group(#{MATERIAL_BIND_GROUP}) @binding(2)
    var noise_3d_sampler: sampler;

fn soft_blue_dither(pixel: vec2<f32>) -> f32 {
    let p = floor(pixel);
    let ign = fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
    let h = fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
    return mix(ign, h, 0.35);
}

fn hg_phase(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * cos_theta, 0.001);
    return (1.0 - g2) / (4.0 * 3.14159265 * pow(denom, 1.5));
}

fn dual_lobe_phase(cos_theta: f32, silver: f32) -> f32 {
    let forward = hg_phase(cos_theta, 0.76);
    let back = hg_phase(cos_theta, -0.32);
    return mix(back, forward, 0.30 + 0.60 * silver);
}

fn cumulus_profile(h_frac: f32, tower_height: f32) -> f32 {
    let h = h_frac / max(tower_height, 0.25);
    if (h > 1.0) {
        return 0.0;
    }
    let bottom = smoothstep(0.0, 0.14, h);
    let top = 1.0 - smoothstep(0.45, 1.0, h);
    let anvil = mix(0.85, 1.15, smoothstep(0.35, 0.85, h));
    return bottom * top * anvil;
}

fn sample_cloud_density(pos: vec3<f32>, h_frac: f32) -> f32 {
    let seed_off = u_cloud.algo_params.y;
    let reg_scale = max(u_cloud.algo_params.z, 0.02);
    let drifted = pos - u_cloud.wind_and_time.xyz + vec3<f32>(seed_off * 4500.0, 0.0, seed_off * 3100.0);

    // Макро-карта областей и промежутков между облаками
    let macro_uvw = vec3<f32>(drifted.x, 0.0, drifted.z) * (u_cloud.shape_params.x * reg_scale);
    let macro_n = textureSampleLevel(noise_3d_tex, noise_3d_sampler, macro_uvw, 0.0);
    let macro_cov = smoothstep(0.18, 0.88, macro_n.r * 0.7 + macro_n.g * 0.3);

    let local_coverage = clamp(u_cloud.layer_params.z * (0.45 + 0.95 * macro_cov), 0.0, 0.98);
    if (local_coverage <= 0.04) {
        return 0.0;
    }

    let tower_h = mix(0.45, 1.0, macro_cov);
    let grad = cumulus_profile(h_frac, tower_h);
    if (grad <= 0.001) {
        return 0.0;
    }

    let base_uvw = drifted * u_cloud.shape_params.x;
    let base_sample = textureSampleLevel(noise_3d_tex, noise_3d_sampler, base_uvw, 0.0);
    let billow = mix(base_sample.r, base_sample.g, 0.35);
    let shape = billow * grad;

    let threshold = 1.0 - local_coverage;
    if (shape < threshold - 0.06) {
        return 0.0;
    }

    let curl_shift = vec3<f32>(
        sin(u_cloud.wind_and_time.w * 0.22 + pos.y * 0.0018),
        u_cloud.wind_and_time.w * 0.035,
        cos(u_cloud.wind_and_time.w * 0.19 + pos.x * 0.0018)
    ) * u_cloud.shape_params.w;

    let detail_uvw = drifted * u_cloud.shape_params.y + curl_shift;
    let detail_sample = textureSampleLevel(noise_3d_tex, noise_3d_sampler, detail_uvw, 0.0);
    let detail_fbm = detail_sample.g * 0.6 + detail_sample.b * 0.28 + detail_sample.a * 0.12;

    let edge_factor = 1.0 - smoothstep(threshold, threshold + 0.35, shape);
    let detail_mod = mix(detail_fbm, 1.0 - detail_fbm, saturate(h_frac * 2.2));
    let eroded = shape - (1.0 - detail_mod) * u_cloud.shape_params.z * 0.48 * edge_factor;

    let density = smoothstep(threshold, min(threshold + 0.22, 1.0), eroded);
    return density * u_cloud.layer_params.w;
}

fn march_light(pos: vec3<f32>, sun_dir: vec3<f32>, alt_min: f32, thickness: f32) -> f32 {
    let steps = u32(clamp(u_cloud.quality_params.y, 1.0, 3.0));
    let step_len = thickness * 0.14 / f32(steps);
    let seed_off = u_cloud.algo_params.y;
    var optical_depth = 0.0;

    for (var i = 0u; i < steps; i = i + 1u) {
        let sample_pos = pos + sun_dir * (f32(i) + 0.5) * step_len;
        let h = clamp((sample_pos.y - alt_min) / max(thickness, 1.0), 0.0, 1.0);
        if (h >= 1.0 || h <= 0.0) {
            break;
        }
        let drifted = sample_pos - u_cloud.wind_and_time.xyz + vec3<f32>(seed_off * 4500.0, 0.0, seed_off * 3100.0);
        let base_s = textureSampleLevel(noise_3d_tex, noise_3d_sampler, drifted * u_cloud.shape_params.x, 0.0);
        let grad = cumulus_profile(h, 0.85);
        let thresh = 1.0 - clamp(u_cloud.layer_params.z, 0.01, 0.99);
        let d = max(base_s.r * grad - thresh, 0.0) * u_cloud.layer_params.w;
        optical_depth += d * step_len;
    }

    let ext = u_cloud.optics_params.x * 0.0024;
    let primary = exp(-optical_depth * ext);
    let multi = exp(-optical_depth * ext * 0.28) * u_cloud.optics_params.w * 0.65;
    return primary + multi;
}

fn sample_cirrus(origin: vec3<f32>, dir: vec3<f32>, alt_top: f32, sun_dir: vec3<f32>, sun_col: vec3<f32>) -> vec4<f32> {
    let cov = u_cloud.sun_dir_cirrus.w;
    if (cov <= 0.01 || dir.y <= 0.02) {
        return vec4<f32>(0.0);
    }
    let cirrus_y = alt_top + 2800.0;
    let t = (cirrus_y - origin.y) / dir.y;
    if (t <= 0.0 || t > 45000.0) {
        return vec4<f32>(0.0);
    }
    let hit = origin + dir * t - u_cloud.wind_and_time.xyz * 0.45;
    let uvw = vec3<f32>(hit.x * 0.000045, 0.35, hit.z * 0.00009);
    let n = textureSampleLevel(noise_3d_tex, noise_3d_sampler, uvw, 0.0);
    let streaks = n.r * 0.65 + n.b * 0.35;
    let alpha = smoothstep(1.0 - cov * 0.75, 1.0, streaks) * 0.38 * smoothstep(0.02, 0.25, dir.y);
    let lit = mix(u_cloud.sky_zenith_stars.xyz * 0.85, sun_col * 1.15, saturate(sun_dir.y * 1.5 + 0.45));
    return vec4<f32>(lit, alpha);
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let origin = u_cloud.camera_pos.xyz;
    let ray_dir = normalize(mesh.world_position.xyz - origin);

    var scene_dist = 18000.0;
    #ifdef DEPTH_PREPASS
    let depth = prepass_depth(mesh.position, 0u);
    if (depth > 0.00001) {
        let ndc_x = (mesh.position.x / view.viewport.z) * 2.0 - 1.0;
        let ndc_y = 1.0 - (mesh.position.y / view.viewport.w) * 2.0;
        let world_hit = position_ndc_to_world(vec3<f32>(ndc_x, ndc_y, depth));
        scene_dist = min(scene_dist, distance(origin, world_hit));
    }
    #endif

    let alt_min = u_cloud.layer_params.x;
    let thickness = max(u_cloud.layer_params.y, 10.0);
    let alt_max = alt_min + thickness;

    let sun_dir = normalize(u_cloud.sun_dir_cirrus.xyz);
    let sun_col = u_cloud.sun_color_intensity.xyz * u_cloud.sun_color_intensity.w;
    let sky_ambient = u_cloud.sky_zenith_stars.xyz * (0.45 + 0.55 * saturate(sun_dir.y + 0.3));

    var t_start = 0.0;
    var t_end = 0.0;
    if (abs(ray_dir.y) > 0.0001) {
        let t0 = (alt_min - origin.y) / ray_dir.y;
        let t1 = (alt_max - origin.y) / ray_dir.y;
        t_start = max(min(t0, t1), 0.0);
        t_end = max(t0, t1);
    } else if (origin.y >= alt_min && origin.y <= alt_max) {
        t_start = 0.0;
        t_end = 10000.0;
    }

    t_end = min(t_end, min(t_start + 10000.0, scene_dist));

    var transmittance = 1.0;
    var accumulated = vec3<f32>(0.0);

    if (t_end > t_start) {
        let horizon_factor = saturate(abs(ray_dir.y) * 4.0);
        let base_steps = clamp(u_cloud.quality_params.x, 12.0, 52.0);
        let steps = u32(mix(base_steps * 0.7, base_steps, horizon_factor));
        let total_dist = t_end - t_start;
        let base_step = total_dist / f32(steps);
        let jitter = soft_blue_dither(mesh.position.xy);

        let cos_theta = dot(ray_dir, sun_dir);
        let phase = dual_lobe_phase(cos_theta, u_cloud.optics_params.z);

        let lightning_pos = u_cloud.lightning_data.xyz;
        let lightning_flash = u_cloud.lightning_data.w;

        var t = t_start + jitter * base_step;
        for (var i = 0u; i < steps; i = i + 1u) {
            if (t >= t_end) {
                break;
            }
            let dist_ratio = (t - t_start) / max(total_dist, 1.0);
            let step_len = base_step * mix(0.75, 1.35, dist_ratio);
            let pos = origin + ray_dir * t;
            let h_frac = clamp((pos.y - alt_min) / thickness, 0.0, 1.0);

            let density = sample_cloud_density(pos, h_frac);
            if (density > 0.001) {
                t += step_len;
                let sigma = density * u_cloud.optics_params.x * 0.0024;
                let sample_trans = exp(-sigma * step_len);

                let light_energy = march_light(pos, sun_dir, alt_min, thickness);
                let powder = 1.0 - exp(-sigma * step_len * 2.5);
                let scatter_boost = mix(1.0, 0.75 + 0.9 * powder, u_cloud.optics_params.y);

                let height_ambient = mix(0.28, 1.15, smoothstep(0.0, 0.85, h_frac));
                var lit = sky_ambient * height_ambient
                + sun_col * light_energy * (0.35 + phase * 1.55) * scatter_boost;

                if (lightning_flash > 0.001) {
                    let dist_l = distance(pos, lightning_pos);
                    let atten = 1.0 / (1.0 + (dist_l * 0.00035) * (dist_l * 0.00035));
                    lit += vec3<f32>(0.65, 0.80, 1.0) * (lightning_flash * atten * 4.5);
                }

                let near_fade = smoothstep(0.0, 35.0, t);
                let effective_trans = mix(1.0, sample_trans, near_fade);

                accumulated += lit * (transmittance * (1.0 - effective_trans));
                transmittance *= effective_trans;

                if (transmittance < 0.015) {
                    break;
                }
            } else {
                t += step_len * 2.0;
            }
        }
    }

    if (scene_dist > 16000.0 && transmittance > 0.05) {
        let cirrus = sample_cirrus(origin, ray_dir, alt_max, sun_dir, sun_col);
        if (cirrus.a > 0.001) {
            accumulated += cirrus.rgb * (transmittance * cirrus.a);
            transmittance *= (1.0 - cirrus.a);
        }
    }

    let alpha = 1.0 - transmittance;
    if (alpha < 0.004) {
        discard;
    }

    let horizon_fade = 1.0 - smoothstep(7000.0, 14000.0, t_start);
    let final_alpha = alpha * horizon_fade;
    let final_color = accumulated / max(alpha, 0.001);

    return vec4<f32>(final_color, final_alpha);
}

