import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_view_bindings::view;

struct SkyUniforms {
    sun_dir_time: vec4<f32>,
    moon_dir_phase: vec4<f32>,
    sun_color_power: vec4<f32>,
    zenith_and_stars: vec4<f32>,
    horizon_and_overcast: vec4<f32>,
    quality_and_anim: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> u_sky: SkyUniforms;

fn hash31(p: vec3<f32>) -> f32 {
    var p3 = fract(p * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

// Звёздное поле на небесной сфере с лёгким мерцанием
fn compute_stars(dir: vec3<f32>, night_factor: f32, intensity: f32, time: f32) -> vec3<f32> {
    if (night_factor <= 0.01 || intensity <= 0.01 || dir.y <= 0.02) {
        return vec3<f32>(0.0);
    }
    let grid = dir * 240.0;
    let id = floor(grid);
    let f = fract(grid) - 0.5;
    let rnd = hash31(id);

    if (rnd > 0.965) {
        let dist = length(f);
        let core = smoothstep(0.35, 0.02, dist);
        let twinkle = 0.72 + 0.28 * sin(time * (2.0 + rnd * 5.0) + rnd * 62.8);
        let star_tint = mix(vec3<f32>(0.75, 0.85, 1.0), vec3<f32>(1.0, 0.92, 0.80), fract(rnd * 17.3));
        let horizon_fade = smoothstep(0.02, 0.28, dir.y);
        return star_tint * (core * twinkle * night_factor * intensity * horizon_fade * 2.2);
    }
    return vec3<f32>(0.0);
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let dir = normalize(mesh.world_position.xyz - view.world_position.xyz);
    let sun_dir = normalize(u_sky.sun_dir_time.xyz);
    let moon_dir = normalize(u_sky.moon_dir_phase.xyz);
    let moon_phase = u_sky.moon_dir_phase.w;
    let sun_col = u_sky.sun_color_power.xyz;
    let sun_power = u_sky.sun_color_power.w;
    let zenith_tint = u_sky.zenith_and_stars.xyz;
    let star_intensity = u_sky.zenith_and_stars.w;
    let horizon_tint = u_sky.horizon_and_overcast.xyz;
    let overcast = u_sky.horizon_and_overcast.w;
    let quality = u_sky.quality_and_anim.x;
    let time = u_sky.quality_and_anim.y;

    let sun_elev = sun_dir.y;
    let day_factor = smoothstep(-0.10, 0.25, sun_elev);
    let sunset_factor = pow(clamp(1.0 - abs(sun_elev) / 0.26, 0.0, 1.0), 1.6);
    let night_factor = smoothstep(0.05, -0.22, sun_elev);

    // 1. Базовый градиент атмосферы (Rayleigh: зенит -> горизонт)
    let up_curve = pow(saturate(dir.y), 0.55);
    let day_sky = mix(horizon_tint, zenith_tint, up_curve);
    let night_sky = mix(vec3<f32>(0.015, 0.025, 0.048), vec3<f32>(0.004, 0.008, 0.020), up_curve);
    var sky = mix(night_sky, day_sky, day_factor);

    // Закатное свечение у горизонта
    let sun_cos = dot(dir, sun_dir);
    let sunset_glow = pow(saturate(sun_cos * 0.5 + 0.5), 3.0) * (1.0 - saturate(abs(dir.y) * 2.5));
    sky += vec3<f32>(1.0, 0.42, 0.14) * (sunset_factor * sunset_glow * 0.85);

    // Смягчение неба при пасмурной погоде / шторме
    let storm_col = mix(vec3<f32>(0.04, 0.05, 0.07), vec3<f32>(0.34, 0.38, 0.44), day_factor);
    sky = mix(sky, storm_col, overcast * 0.72);

    // 2. Солнечный ореол (Mie scattering из XtlfDn) и диск Солнца
    if (sun_power > 0.01) {
        let mie_halo = pow(saturate(sun_cos), 12.0) * 0.35 + pow(saturate(sun_cos), 96.0) * 1.1;
        sky += sun_col * (mie_halo * sun_power * (1.0 - overcast * 0.85));

        let sun_disc = smoothstep(0.99935, 0.99975, sun_cos);
        sky += sun_col * (sun_disc * 18.0 * sun_power * (1.0 - overcast * 0.9));
    }

   // 3. Звёзды и диск Луны с фазами (на Medium/High качестве)
   if (quality > 0.2) {
       let stars = compute_stars(dir, night_factor * (1.0 - overcast), star_intensity, time);
       let moon_cos = dot(dir, moon_dir);

       // Плавный ореол без резкой границы (на 0.98 затухает в 0)
       let halo_t = smoothstep(0.975, 1.0, moon_cos);
       let moon_halo = pow(halo_t, 4.0) * 0.28 * night_factor * (1.0 - overcast * 0.7);

       let moon_disc = smoothstep(0.99945, 0.99972, moon_cos);
       // Звёзды не просвечивают сквозь тёмный диск Луны
       sky += stars * (1.0 - moon_disc);
       sky += vec3<f32>(0.42, 0.58, 0.88) * moon_halo;

       if (moon_disc > 0.001) {
           let m_right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), moon_dir));
           let m_up = cross(moon_dir, m_right);
           let delta = dir - moon_dir;
           let lx = dot(delta, m_right) / 0.028;
           let ly = dot(delta, m_up) / 0.028;

           // Лёгкие лунные моря (пятна на поверхности)
           let maria = 0.85 + 0.15 * sin(lx * 4.5 + ly * 3.2) * cos(ly * 5.0 - lx * 2.1);

           // Сферический расчёт фазы Луны (терминатор)
           let r2 = clamp(lx * lx + ly * ly, 0.0, 1.0);
           let lz = sqrt(max(1.0 - r2, 0.0));

           let phase_ang = (moon_phase - 0.5) * 3.14159265 * 2.0;
           let sun_local = vec3<f32>(sin(phase_ang), 0.0, cos(phase_ang));
           let ndotl = dot(vec3<f32>(lx, ly, lz), sun_local);
           let lit_mask = smoothstep(-0.06, 0.16, ndotl);

            // let phase_ang = (moon_phase - 0.5) * 3.14159265 * 2.0;
            // let sun_local = vec3<f32>(-sin(phase_ang), 0.0, -cos(phase_ang));
            // let ndotl = dot(vec3<f32>(lx, ly, lz), sun_local);
            // let lit_mask = smoothstep(-0.06, 0.16, ndotl);


           let moon_surface = mix(0.03, 1.0, lit_mask) * maria;
           sky += vec3<f32>(0.88, 0.93, 1.0) * (moon_disc * moon_surface * 2.2 * (1.0 - overcast * 0.85));
       }
   }

    // Мягкое затемнение ниже линии горизонта
    let below_horizon = smoothstep(0.02, -0.15, dir.y);
    sky = mix(sky, sky * 0.35, below_horizon);

    return vec4<f32>(sky, 1.0);
}
