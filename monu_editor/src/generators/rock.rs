use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RockPreset {
    Boulder,   // Округлый валун
    Cliff,     // Высокая слоистая скала
    SharpRock, // Острый осколок с выраженными сколами
    FlatSlab,  // Плоская каменная плита / уступ
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RockParams {
    pub seed: u32,
    pub preset: RockPreset,
    pub subdivisions: u32,     // 1..=4
    pub scale: Vec3,           // Размеры X, Y, Z в метрах
    pub voronoi_strength: f32, // Сила плоских сколов (0.0..=1.0)
    pub voronoi_cells: usize,  // Количество плоскостей скола (6..=32)
    pub noise_strength: f32,   // Мелкая неровность поверхности (0.0..=0.5)
    pub noise_frequency: f32,  // Частота шума
    pub flat_bottom: f32,      // Срез основания (0.0..=0.8)
}

impl Default for RockParams {
    fn default() -> Self {
        Self {
            seed: 42,
            preset: RockPreset::Boulder,
            subdivisions: 3,
            scale: Vec3::new(3.0, 2.2, 2.8),
            voronoi_strength: 0.45,
            voronoi_cells: 14,
            noise_strength: 0.14,
            noise_frequency: 1.8,
            flat_bottom: 0.35,
        }
    }
}

impl RockParams {
    pub fn apply_preset(&mut self, preset: RockPreset) {
        self.preset = preset;
        match preset {
            RockPreset::Boulder => {
                self.scale = Vec3::new(3.0, 2.2, 2.8);
                self.voronoi_strength = 0.40;
                self.voronoi_cells = 14;
                self.noise_strength = 0.15;
                self.flat_bottom = 0.35;
            }
            RockPreset::Cliff => {
                self.scale = Vec3::new(4.5, 8.5, 4.0);
                self.voronoi_strength = 0.65;
                self.voronoi_cells = 20;
                self.noise_strength = 0.22;
                self.flat_bottom = 0.50;
            }
            RockPreset::SharpRock => {
                self.scale = Vec3::new(2.2, 3.0, 2.0);
                self.voronoi_strength = 0.80;
                self.voronoi_cells = 10;
                self.noise_strength = 0.08;
                self.flat_bottom = 0.25;
            }
            RockPreset::FlatSlab => {
                self.scale = Vec3::new(4.5, 1.1, 3.8);
                self.voronoi_strength = 0.55;
                self.voronoi_cells = 16;
                self.noise_strength = 0.12;
                self.flat_bottom = 0.60;
            }
        }
    }
}

/// Генерирует 3D-меш камня/скалы по заданным параметрам
pub fn generate_rock_mesh(params: &RockParams) -> Mesh {
    let (mut positions, indices) = build_icosphere(params.subdivisions.clamp(1, 4));

    // Генерируем псевдослучайные плоскости сколов (Voronoi / Half-space planes)
    let planes = generate_cut_planes(params.seed, params.voronoi_cells.clamp(4, 40));

    for pos in &mut positions {
        let dir = pos.normalize_or_zero();
        let mut p = dir;

        // Сколы плоскими гранями (отсечение по полупространствам)
        if params.voronoi_strength > 0.001 {
            for &(plane_n, plane_d) in &planes {
                let dist = p.dot(plane_n);
                if dist > plane_d {
                    let excess = dist - plane_d;
                    p -= plane_n * (excess * params.voronoi_strength);
                }
            }
        }

        // Органический 3D-шум
        let n_val = fbm_3d(p * params.noise_frequency, params.seed);
        p += dir * (n_val * params.noise_strength);

        // Уплощение нижней части, чтобы камень устойчиво стоял на земле
        if params.flat_bottom > 0.001 {
            let min_y = -1.0 + params.flat_bottom;
            if p.y < min_y {
                p.y = min_y + (p.y - min_y) * 0.15;
            }
        }

        // Применяем итоговый масштаб по осям X, Y, Z
        *pos = p * params.scale;
    }

    // Считаем честные граничные/сглаженные нормали и вершинные цвета породы
    let mut normals = vec![Vec3::ZERO; positions.len()];
    for tri in indices.chunks_exact(3) {
        let i0 = tri[0] as usize;
        let i1 = tri[1] as usize;
        let i2 = tri[2] as usize;
        let e1 = positions[i1] - positions[i0];
        let e2 = positions[i2] - positions[i0];
        let fn_vec = e1.cross(e2);
        normals[i0] += fn_vec;
        normals[i1] += fn_vec;
        normals[i2] += fn_vec;
    }

    let mut pos_arr = Vec::with_capacity(positions.len());
    let mut norm_arr = Vec::with_capacity(positions.len());
    let mut uv_arr = Vec::with_capacity(positions.len());
    let mut col_arr = Vec::with_capacity(positions.len());

    for (i, &p) in positions.iter().enumerate() {
        let n = normals[i].normalize_or_zero();
        pos_arr.push(p.to_array());
        norm_arr.push(n.to_array());

        // Сферические / трипланарные UV-координаты
        let u = 0.5 + p.z.atan2(p.x) / std::f32::consts::TAU;
        let v = 0.5 - (p.y / params.scale.y.max(0.01)).clamp(-1.0, 1.0) * 0.5;
        uv_arr.push([u, v]);

        // Оттенок камня с лёгким затемнением внизу и осветлением на верхних гранях
        let top_light = (n.y * 0.5 + 0.5).clamp(0.0, 1.0);
        let shade = 0.36 + 0.22 * top_light;
        col_arr.push([shade, shade * 0.98, shade * 0.95, 1.0]);
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos_arr);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, norm_arr);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv_arr);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, col_arr);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// Экспортирует сгенерированный меш камня/скалы в стандартный формат Wavefront .OBJ
pub fn export_rock_to_obj(params: &RockParams, path: &Path) -> Result<(), String> {
    let mesh = generate_rock_mesh(params);

    let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return Err("Отсутствуют вершины меша".into());
        };
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(normals)) =
        mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            return Err("Отсутствуют нормали меша".into());
        };
    let Some(bevy::mesh::VertexAttributeValues::Float32x2(uvs)) =
        mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            return Err("Отсутствуют UV-координаты".into());
        };
    let Some(Indices::U32(indices)) = mesh.indices() else {
        return Err("Отсутствуют индексы треугольников".into());
    };

    let mut out = String::with_capacity(positions.len() * 64 + indices.len() * 16);
    out.push_str("# MonuEngine Rock Generator OBJ Export\n");
    out.push_str("o GeneratedRock\n");

    for p in positions {
        out.push_str(&format!("v {:.5} {:.5} {:.5}\n", p[0], p[1], p[2]));
    }
    for uv in uvs {
        out.push_str(&format!("vt {:.5} {:.5}\n", uv[0], uv[1]));
    }
    for n in normals {
        out.push_str(&format!("vn {:.5} {:.5} {:.5}\n", n[0], n[1], n[2]));
    }

    for tri in indices.chunks_exact(3) {
        let a = tri[0] + 1;
        let b = tri[1] + 1;
        let c = tri[2] + 1;
        out.push_str(&format!("f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}\n"));
    }

    fs::write(path, out).map_err(|e| format!("Ошибка записи OBJ: {e}"))
}

fn generate_cut_planes(seed: u32, count: usize) -> Vec<(Vec3, f32)> {
    let mut planes = Vec::with_capacity(count);
    for i in 0..count {
        let idx = i as u32;
        let h1 = hash_u32(seed.wrapping_add(idx.wrapping_mul(747796405)));
        let h2 = hash_u32(seed.wrapping_add(idx.wrapping_mul(2891336453)));
        let h3 = hash_u32(seed.wrapping_add(idx.wrapping_mul(1181783497)));


        let u = (h1 as f32) / (u32::MAX as f32);
        let v = (h2 as f32) / (u32::MAX as f32);
        let theta = u * std::f32::consts::TAU;
        let phi = (2.0 * v - 1.0).acos();

        let n = Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin())
            .normalize_or_zero();
        let dist = 0.55 + ((h3 as f32) / (u32::MAX as f32)) * 0.35;
        planes.push((n, dist));
    }
    planes
}

fn build_icosphere(subdivisions: u32) -> (Vec<Vec3>, Vec<u32>) {
    let t = (1.0 + 5.0_f32.sqrt()) * 0.5;
    let mut verts = vec![
        Vec3::new(-1.0, t, 0.0).normalize(),
        Vec3::new(1.0, t, 0.0).normalize(),
        Vec3::new(-1.0, -t, 0.0).normalize(),
        Vec3::new(1.0, -t, 0.0).normalize(),
        Vec3::new(0.0, -1.0, t).normalize(),
        Vec3::new(0.0, 1.0, t).normalize(),
        Vec3::new(0.0, -1.0, -t).normalize(),
        Vec3::new(0.0, 1.0, -t).normalize(),
        Vec3::new(t, 0.0, -1.0).normalize(),
        Vec3::new(t, 0.0, 1.0).normalize(),
        Vec3::new(-t, 0.0, -1.0).normalize(),
        Vec3::new(-t, 0.0, 1.0).normalize(),
    ];

    let mut indices: Vec<u32> = vec![
        0, 11, 5, 0, 5, 1, 0, 1, 7, 0, 7, 10, 0, 10, 11,
        1, 5, 9, 5, 11, 4, 11, 10, 2, 10, 7, 6, 7, 1, 8,
        3, 9, 4, 3, 4, 2, 3, 2, 6, 3, 6, 8, 3, 8, 9,
        4, 9, 5, 2, 4, 11, 6, 2, 10, 8, 6, 7, 9, 8, 1,
    ];

    for _ in 0..subdivisions {
        let mut mid_cache: HashMap<(u32, u32), u32> = HashMap::new();
        let mut next_indices = Vec::with_capacity(indices.len() * 4);

        let mut get_mid = |a: u32, b: u32, v: &mut Vec<Vec3>| -> u32 {
            let key = if a < b { (a, b) } else { (b, a) };
            if let Some(&idx) = mid_cache.get(&key) {
                return idx;
            }
            let mid = (v[a as usize] + v[b as usize]).normalize();
            let idx = v.len() as u32;
            v.push(mid);
            mid_cache.insert(key, idx);
            idx
        };

        for tri in indices.chunks_exact(3) {
            let a = tri[0];
            let b = tri[1];
            let c = tri[2];
            let ab = get_mid(a, b, &mut verts);
            let bc = get_mid(b, c, &mut verts);
            let ca = get_mid(c, a, &mut verts);

            next_indices.extend_from_slice(&[a, ab, ca, b, bc, ab, c, ca, bc, ab, bc, ca]);
        }
        indices = next_indices;
    }

    (verts, indices)
}

fn fbm_3d(p: Vec3, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    for oct in 0..3 {
        sum += amp * value_noise_3d(p * freq, seed.wrapping_add(oct * 1013));
        freq *= 2.05;
        amp *= 0.5;
    }
    sum * 2.0 - 1.0
}

fn value_noise_3d(p: Vec3, seed: u32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let u = f * f * (Vec3::splat(3.0) - 2.0 * f);

    let ix = i.x as i32;
    let iy = i.y as i32;
    let iz = i.z as i32;

    let n000 = hash_3d(ix, iy, iz, seed);
    let n100 = hash_3d(ix + 1, iy, iz, seed);
    let n010 = hash_3d(ix, iy + 1, iz, seed);
    let n110 = hash_3d(ix + 1, iy + 1, iz, seed);
    let n001 = hash_3d(ix, iy, iz + 1, seed);
    let n101 = hash_3d(ix + 1, iy, iz + 1, seed);
    let n011 = hash_3d(ix, iy + 1, iz + 1, seed);
    let n111 = hash_3d(ix + 1, iy + 1, iz + 1, seed);

    let nx00 = n000 + (n100 - n000) * u.x;
    let nx10 = n010 + (n110 - n010) * u.x;
    let nx01 = n001 + (n101 - n001) * u.x;
    let nx11 = n011 + (n111 - n011) * u.x;

    let nxy0 = nx00 + (nx10 - nx00) * u.y;
    let nxy1 = nx01 + (nx11 - nx01) * u.y;

    nxy0 + (nxy1 - nxy0) * u.z
}

#[inline]
fn hash_3d(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let h = (x as u32).wrapping_mul(374761393)
        ^ (y as u32).wrapping_mul(668265263)
        ^ (z as u32).wrapping_mul(2147483647)
        ^ seed.wrapping_mul(1664525);
    (hash_u32(h) as f32) / (u32::MAX as f32)
}

#[inline]
fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^= x >> 16;
    x
}

