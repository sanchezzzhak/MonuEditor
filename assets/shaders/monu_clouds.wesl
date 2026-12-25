import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::prepass::utils::prepass_depth;
import bevy_pbr::render::view_transformations::position_ndc_to_world;
import bevy_pbr::render::mesh_view_bindings::view;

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
    horizon_and_gaps: vec4<f32>,
    profile_and_grain: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
    var<uniform> u_cloud: CloudUniforms;

@group(constants::MATERIAL_BIND_GROUP) @binding(1)
    var noise_3d_tex: texture_3d<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(2)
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

// Выбор карты высот (профиля) облачного слоя
fn eval_height_profile(h_frac: f32, c_type: f32, tower_height: f32) -> f32 {
    let mode = u32(u_cloud.profile_and_grain.x + 0.5);
    let h = h_frac / max(tower_height, 0.25);
    if (h > 1.0) {
        return 0.0;
    }

    let stratus = smoothstep(0.02, 0.14, h) * (1.0 - smoothstep(0.22, 0.45, h));
    let cumulus = smoothstep(0.0, 0.15, h) * (1.0 - smoothstep(0.45, 0.92, h));
    let anvil_flare = mix(0.82, 1.25, smoothstep(0.55, 0.90, h));
    let cumulonimbus = smoothstep(0.0, 0.12, h) * (1.0 - smoothstep(0.75, 1.0, h)) * anvil_flare;

    if (mode == 1u) {
        return cumulus;
    } else if (mode == 2u) {
        return cumulonimbus;
    } else if (mode == 3u) {
        return stratus;
    }

    if (c_type < 0.5) {
        return mix(stratus, cumulus, c_type * 2.0);
    } else {
        return mix(cumulus, cumulonimbus, (c_type - 0.5) * 2.0);
    }
}

fn sample_cloud_density(pos: vec3<f32>, h_frac: f32) -> f32 {
    let base_type = u_cloud.algo_params.x;
    let seed_off = u_cloud.algo_params.y;
    let reg_scale = max(u_cloud.algo_params.z, 0.02);
    let softness = clamp(u_cloud.algo_params.w, 0.05, 1.0);

    let gap_streaks = clamp(u_cloud.horizon_and_gaps.z, 0.0, 1.0);
    let gap_contrast = clamp(u_cloud.horizon_and_gaps.w, 0.0, 1.0);
    let grain_scale = max(u_cloud.profile_and_grain.y, 0.2);
    let grain_opacity = clamp(u_cloud.profile_and_grain.z, 0.05, 1.0);

    let drifted = pos - u_cloud.wind_and_time.xyz + vec3<f32>(seed_off * 4500.0, 0.0, seed_off * 3100.0);

    // 1. Макро-карта областей + полосы/прогалы (Cloud Streets: гряда - прогал - гряда)
    let macro_uvw = vec3<f32>(drifted.x, 0.0, drifted.z) * (u_cloud.shape_params.x * reg_scale);
    let macro_n = textureSampleLevel(noise_3d_tex, noise_3d_sampler, macro_uvw, 0.0);
    let blob_mask = macro_n.r * 0.7 + macro_n.g * 0.3;

    // Волновые гряды с искривлением, создающие выраженные прогалы чистого неба
    let warp_s = (macro_n.b - 0.5) * 2.2;
    let street_coord = (drifted.x * 0.65 + drifted.z * 0.76) * (u_cloud.shape_params.x * reg_scale * 2.4) + warp_s;
    let street_wave = 0.5 + 0.5 * sin(street_coord * 6.283185);
    let combined_macro = mix(blob_mask, blob_mask * 0.45 + street_wave * 0.55, gap_streaks);

    let low_edge = mix(0.15, 0.42, gap_contrast);
    let high_edge = mix(0.90, 0.68, gap_contrast);
    let macro_cov = smoothstep(low_edge, high_edge, combined_macro);

    let local_coverage = clamp(u_cloud.layer_params.z * (0.25 + 1.15 * macro_cov), 0.0, 0.98);
    if (local_coverage <= 0.03) {
        return 0.0;
    }

    let local_type = clamp(base_type + (macro_n.b - 0.5) * 0.65, 0.0, 1.0);
    let tower_h = mix(0.45, 1.0, macro_cov);
    let grad = eval_height_profile(h_frac, local_type, tower_h);
    if (grad <= 0.001) {
        return 0.0;
    }

    // 2. Вихревое закручивание (Domain Warp)
    let curl_amp = u_cloud.shape_params.w;
    let time_t = u_cloud.wind_and_time.w * 0.45;
    let warp_vec = vec3<f32>(
        sin(time_t + drifted.z * 0.0012 + drifted.y * 0.0018),
        cos(time_t * 0.8 + drifted.x * 0.0014) * 0.45,
        cos(time_t * 1.1 + drifted.x * 0.0012 - drifted.y * 0.0018)
    ) * (curl_amp * 240.0);

    let base_uvw = (drifted + warp_vec) * u_cloud.shape_params.x;
    let mip_blur = softness * 1.4;
    let base_sample = textureSampleLevel(noise_3d_tex, noise_3d_sampler, base_uvw, mip_blur);
    let billow = mix(base_sample.r, base_sample.g, 0.35);
    let shape = billow * grad;

    let threshold = 1.0 - local_coverage;
    let soft_band = mix(0.14, 0.52, softness);
    if (shape < threshold - soft_band * 0.35) {
        return 0.0;
    }

    // 3. Мелкое полупрозрачное зерно по краям с вращением октав
    let m3 = mat3x3<f32>(
        0.00,  0.80,  0.60,
        -0.80,  0.36, -0.48,
        -0.60, -0.48,  0.64
    );
    let detail_uvw = (m3 * (drifted + warp_vec * 1.4)) * (u_cloud.shape_params.y * grain_scale);
    let detail_sample = textureSampleLevel(noise_3d_tex, noise_3d_sampler, detail_uvw, mip_blur * 0.6);
    let detail_fbm = detail_sample.g * 0.55 + detail_sample.b * 0.30 + detail_sample.a * 0.15;

    let edge_factor = 1.0 - smoothstep(threshold, threshold + soft_band + 0.18, shape);
    let detail_mod = mix(detail_fbm, 1.0 - detail_fbm, saturate(h_frac * 2.2));
    // let eroded = shape - (1.0 - detail_mod) * u_cloud.shape_params.z * 0.52 * edge_factor;
    let eroded = shape - (1.0 - detail_mod) * u_cloud.shape_params.z * 0.18 * edge_factor;

    let raw_density = smoothstep(threshold - soft_band * 0.25, min(threshold + soft_band, 1.0), eroded);
    // Мягкая прозрачность зернистых краёв (внутри облако плотное, на мелких краях воздушное)
    let grain_alpha = mix(grain_opacity, 1.0, smoothstep(0.15, 0.65, raw_density));
    return raw_density * grain_alpha * u_cloud.layer_params.w;
}

fn sample_cirrus(origin: vec3<f32>, dir: vec3<f32>, alt_top: f32, sun_dir: vec3<f32>, sun_col: vec3<f32>) -> vec4<f32> {
    let cov = u_cloud.sun_dir_cirrus.w;
    if (cov <= 0.01 || dir.y <= 0.015) {
        return vec4<f32>(0.0);
    }
    let cirrus_y = alt_top + 2800.0;
    let t = (cirrus_y - origin.y) / dir.y;
    let max_d = max(u_cloud.horizon_and_gaps.x * 1.5, 45000.0);
    if (t <= 0.0 || t > max_d) {
        return vec4<f32>(0.0);
    }

    let seed_off = u_cloud.algo_params.y;
    let hit = origin + dir * t - u_cloud.wind_and_time.xyz * 0.45 + vec3<f32>(seed_off * 8000.0, 0.0, 0.0);

    let wave = vec2<f32>(
        sin(hit.z * 0.00014 + u_cloud.wind_and_time.w * 0.04) * 1400.0,
        cos(hit.x * 0.00012 - u_cloud.wind_and_time.w * 0.03) * 1400.0
    );

    let uvw1 = vec3<f32>((hit.x + wave.x) * 0.000035, 0.25, (hit.z + wave.y) * 0.00011);
    let n1 = textureSampleLevel(noise_3d_tex, noise_3d_sampler, uvw1, 0.5);
    let layer1 = smoothstep(1.0 - cov * 0.80, 1.0, n1.r * 0.65 + n1.g * 0.35);

    let rot_xz = vec2<f32>(hit.x * 0.7 - hit.z * 0.7, hit.x * 0.7 + hit.z * 0.7);
    let uvw2 = vec3<f32>(rot_xz.x * 0.00008, 0.75, rot_xz.y * 0.00008);
    let n2 = textureSampleLevel(noise_3d_tex, noise_3d_sampler, uvw2, 0.5);
    let layer2 = smoothstep(1.05 - cov * 0.75, 1.0, n2.b * 0.6 + n2.a * 0.4) * 0.65;

    let combined = clamp(layer1 + layer2 * (1.0 - layer1 * 0.5), 0.0, 1.0);
    let horizon_mask = smoothstep(0.015, 0.22, dir.y) * (1.0 - smoothstep(max_d * 0.6, max_d, t));
    let alpha = combined * 0.48 * horizon_mask;

    let lit = mix(u_cloud.sky_zenith_stars.xyz * 0.9, sun_col * 1.2, saturate(sun_dir.y * 1.5 + 0.45));
    return vec4<f32>(lit, alpha);
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let origin = u_cloud.camera_pos.xyz;
    let ray_dir = normalize(mesh.world_position.xyz - origin);

    let max_dist = clamp(u_cloud.horizon_and_gaps.x, 8000.0, 90000.0);
    let sky_fog_inf = clamp(u_cloud.horizon_and_gaps.y, 0.0, 1.0);

    var scene_dist = max_dist * 1.25;
    @if(DEPTH_PREPASS) {
        let depth = prepass_depth(mesh.position, 0u);
        if (depth > 0.00001) {
            let ndc_x = (mesh.position.x / view.viewport.z) * 2.0 - 1.0;
            let ndc_y = 1.0 - (mesh.position.y / view.viewport.w) * 2.0;
            let world_hit = position_ndc_to_world(vec3<f32>(ndc_x, ndc_y, depth));
            scene_dist = min(scene_dist, distance(origin, world_hit));
        }
    }

    let alt_min = u_cloud.layer_params.x;
    let thickness = max(u_cloud.layer_params.y, 10.0);
    let alt_max = alt_min + thickness;

    let sun_dir = normalize(u_cloud.sun_dir_cirrus.xyz);
    let sun_col = u_cloud.sun_color_intensity.xyz * u_cloud.sun_color_intensity.w;
    let day_lift = saturate(sun_dir.y + 0.35);

    let sky_ambient = mix(
        vec3<f32>(0.06, 0.08, 0.13),
        max(u_cloud.sky_zenith_stars.xyz, vec3<f32>(0.42, 0.56, 0.78)),
        day_lift
    );
    let ground_bounce = mix(
        vec3<f32>(0.04, 0.05, 0.08),
        vec3<f32>(0.48, 0.54, 0.64),
        day_lift
    );

    // Цвет атмосферного тумана у горизонта (в который плавно уходят дальние облака)
    let horizon_fog_col = mix(
        vec3<f32>(0.03, 0.04, 0.07),
        vec3<f32>(0.68, 0.80, 0.94),
        day_lift
    ) + sun_col * (0.18 * pow(saturate(dot(ray_dir, sun_dir)), 4.0));

    let haze_strength = clamp(u_cloud.quality_params.w, 0.0, 1.0);
    let haze_color = mix(
        sky_ambient * 1.1,
        sun_col * 0.85 + sky_ambient * 0.35,
        saturate(dot(ray_dir, sun_dir) * 0.5 + 0.5)
    );

    var t_start = 0.0;
    var t_end = 0.0;
    if (abs(ray_dir.y) > 0.0001) {
        let t0 = (alt_min - origin.y) / ray_dir.y;
        let t1 = (alt_max - origin.y) / ray_dir.y;
        t_start = max(min(t0, t1), 0.0);
        t_end = max(t0, t1);
    } else if (origin.y >= alt_min && origin.y <= alt_max) {
        t_start = 0.0;
        t_end = max_dist;
    }

    if (t_start >= max_dist) {
        discard;
    }

    // Ограничиваем длину прохода внутри облачного слоя, чтобы сохранить высокий FPS при взгляде на горизонт
    let max_ray_march = min(max_dist * 0.45, 22000.0);
    t_end = min(t_end, min(t_start + max_ray_march, min(max_dist, scene_dist)));

    var transmittance = 1.0;
    var accumulated = vec3<f32>(0.0);

    if (t_end > t_start) {
        let horizon_factor = saturate(abs(ray_dir.y) * 4.0);
        let base_steps = clamp(u_cloud.quality_params.x, 12.0, 56.0);
        let steps = u32(mix(base_steps * 0.72, base_steps, horizon_factor));
        let total_dist = t_end - t_start;
        let base_step = total_dist / f32(steps);
        // let jitter = soft_blue_dither(mesh.position.xy);
        let jitter = 0.5;
        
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
            let step_len = base_step * mix(0.70, 1.45, dist_ratio);
            let pos = origin + ray_dir * t;
            let h_frac = clamp((pos.y - alt_min) / thickness, 0.0, 1.0);

            let density = sample_cloud_density(pos, h_frac);
            if (density > 0.001) {
                t += step_len * 0.75;
                let sigma = density * u_cloud.optics_params.x * 0.0032;
                let sample_trans = exp(-sigma * step_len);

                let sun_step = thickness * 0.075;
                let pos_sun = pos + sun_dir * sun_step;
                let h_sun = clamp((pos_sun.y - alt_min) / thickness, 0.0, 1.0);
                let den_sun = sample_cloud_density(pos_sun, h_sun);
                let dif = clamp((density - den_sun) / 0.45, 0.0, 1.0);
                let self_shadow = exp(-den_sun * u_cloud.optics_params.x * 1.6);
                let multi = mix(0.25, 1.0, self_shadow) * (0.45 + 0.55 * u_cloud.optics_params.w);
                let light_energy = mix(0.25, 1.35, dif) * multi;

                let powder = 1.0 - exp(-sigma * step_len * 2.5);
                let scatter_boost = mix(1.0, 0.75 + 0.9 * powder, u_cloud.optics_params.y);

                let bounce = mix(ground_bounce, sky_ambient, smoothstep(0.0, 0.75, h_frac));
                let ambient_term = bounce * mix(0.68, 1.15, smoothstep(0.0, 0.85, h_frac));
                var lit = ambient_term
                + sun_col * light_energy * (0.35 + phase * 1.45) * scatter_boost;

                let dist_haze = smoothstep(max_dist * 0.12, max_dist * 0.85, t) * haze_strength * 0.75;
                lit = mix(lit, haze_color, dist_haze);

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
                t += step_len * 2.2;
            }
        }
    }

    if (scene_dist > max_dist * 0.9 && transmittance > 0.05) {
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

    var final_color = accumulated / max(alpha, 0.001);

    // Атмосферный FOG неба: плавное слияние дальних облаков с цветом горизонта
    let sky_fog_factor = smoothstep(max_dist * 0.30, max_dist * 0.96, t_start) * sky_fog_inf;
    final_color = mix(final_color, horizon_fog_col, sky_fog_factor);

    // Плавное растворение у самого края max_distance без резкой ступеньки
    let horizon_fade = 1.0 - smoothstep(max_dist * 0.72, max_dist, t_start);
    let final_alpha = alpha * horizon_fade;

    return vec4<f32>(final_color, final_alpha);
}
