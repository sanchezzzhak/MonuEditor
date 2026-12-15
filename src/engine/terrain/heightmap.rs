use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// Срезы высот соседних чанков для бесшовного расчёта нормалей на границах
#[derive(Default, Clone)]
pub struct NeighborHeights<'a> {
    /// Предпоследний столбец левого соседа (x = res - 2)
    pub left: Option<&'a [f32]>,
    /// Второй столбец правого соседа (x = 1)
    pub right: Option<&'a [f32]>,
    /// Предпоследняя строка верхнего соседа (z = res - 2)
    pub top: Option<&'a [f32]>,
    /// Вторая строка нижнего соседа (z = 1)
    pub bottom: Option<&'a [f32]>,
}

#[derive(Component, Reflect, Serialize, Deserialize, Debug, Clone)]
#[reflect(Component)]
pub struct TerrainHeightmap {
    pub resolution: usize,
    pub size_meters: f32,
    pub max_height: f32,
    pub heights: Vec<f32>,
    /// Маска вырезанных ячеек: 0 = земля, 1 = прямой вырез (Sharp), 2 = скруглённый вырез (Smooth)
    pub holes: Vec<u8>,
    #[serde(default)]
    pub layer_weights: Vec<[u8; 4]>,
}

impl TerrainHeightmap {

    pub fn validate(&self) -> Result<(), String> {
        let res = self.resolution;

        if res < 2 {
            return Err("Разрешение Heightmap должно быть не меньше 2".into());
        }

        if !self.size_meters.is_finite() || self.size_meters <= 0.0 {
            return Err("Некорректный размер Terrain".into());
        }

        if !self.max_height.is_finite() || self.max_height < 0.0 {
            return Err("Некорректная максимальная высота Terrain".into());
        }

        let count = res
            .checked_mul(res)
            .ok_or("Переполнение размера Heightmap")?;

        let cells_count = (res - 1)
            .checked_mul(res - 1)
            .ok_or("Переполнение размера маски вырезов")?;

        if self.heights.len() != count {
            return Err("Количество высот не соответствует разрешению".into());
        }

        if self.holes.len() != cells_count {
            return Err("Размер маски вырезов не соответствует разрешению".into());
        }

        if !self.layer_weights.is_empty()
            && self.layer_weights.len() != count
        {
            return Err("Количество весов слоёв не соответствует разрешению".into());
        }

        if self.heights.iter().any(|h| {
            !h.is_finite() || h.abs() > self.max_height
        }) {
            return Err("Heightmap содержит некорректные высоты".into());
        }

        if self.holes.iter().any(|&value| value > 2) {
            return Err("Маска вырезов содержит неизвестные значения".into());
        }

        Ok(())
    }

    pub fn new_flat(resolution: usize, size_meters: f32, max_height: f32) -> Self {
        let res = resolution.max(2);
        let cells = (res - 1) * (res - 1);
        let count = res * res;

        Self {
            resolution: res,
            size_meters,
            max_height,
            heights: vec![0.0; count],
            holes: vec![0; cells],
            layer_weights: vec![[255, 0, 0, 0]; count],
        }
    }

    pub fn try_new_flat(
        resolution: usize,
        size_meters: f32,
        max_height: f32,
    ) -> Result<Self, String> {
        let res = resolution.max(2);

        if !size_meters.is_finite() || size_meters <= 0.0 {
            return Err("Некорректный размер Terrain".into());
        }

        if !max_height.is_finite() || max_height < 0.0 {
            return Err("Некорректная максимальная высота Terrain".into());
        }

        let count = res
            .checked_mul(res)
            .ok_or("Переполнение размера Heightmap")?;

        let cells = (res - 1)
            .checked_mul(res - 1)
            .ok_or("Переполнение размера маски вырезов")?;

        let mut heights = Vec::new();
        heights.try_reserve_exact(count)
            .map_err(|e| format!("Не удалось выделить память для высот: {e}"))?;
        heights.resize(count, 0.0);

        let mut holes = Vec::new();
        holes.try_reserve_exact(cells)
            .map_err(|e| format!("Не удалось выделить память для маски вырезов: {e}"))?;
        holes.resize(cells, 0);

        let mut layer_weights = Vec::new();
        layer_weights.try_reserve_exact(count)
            .map_err(|e| format!("Не удалось выделить память для весов слоёв: {e}"))?;
        layer_weights.resize(count, [255, 0, 0, 0]);

        Ok(Self {
            resolution: res,
            size_meters,
            max_height,
            heights,
            holes,
            layer_weights,
        })
    }

    #[inline]
    pub fn idx(&self, x: usize, z: usize) -> usize {
        z * self.resolution + x
    }

    #[inline]
    pub fn get(&self, x: usize, z: usize) -> f32 {
        self.heights[self.idx(x, z)]
    }

    #[inline]
    pub fn set(&mut self, x: usize, z: usize, val: f32) {
        let i = self.idx(x, z);
        self.heights[i] = val.clamp(-self.max_height, self.max_height);
    }

    #[inline]
    pub fn hole_kind(&self, cell_x: usize, cell_z: usize) -> u8 {
        let dim = self.resolution - 1;
        if cell_x >= dim || cell_z >= dim {
            return 0;
        }
        self.holes.get(cell_z * dim + cell_x).copied().unwrap_or(0)
    }

    #[inline]
    pub fn is_hole(&self, cell_x: usize, cell_z: usize) -> bool {
        self.hole_kind(cell_x, cell_z) != 0
    }

    #[inline]
    pub fn set_hole(&mut self, cell_x: usize, cell_z: usize, kind: u8) {
        let dim = self.resolution - 1;
        if cell_x < dim && cell_z < dim {
            let idx = cell_z * dim + cell_x;
            if let Some(slot) = self.holes.get_mut(idx) {
                *slot = kind;
            }
        }
    }
    
    pub fn grid_to_local(&self, x: usize, z: usize) -> Vec2 {
        let step = self.size_meters / (self.resolution - 1) as f32;
        let half = self.size_meters * 0.5;
        Vec2::new(-half + x as f32 * step, -half + z as f32 * step)
    }

    pub fn raycast_local(&self, ray_origin: Vec3, ray_dir: Vec3) -> Option<Vec3> {
        let half = self.size_meters * 0.5;
        let min_b = Vec3::new(-half, -self.max_height - 1.0, -half);
        let max_b = Vec3::new(half, self.max_height + 1.0, half);

        // Быстрое пересечение луча с AABB чанка на любой дистанции (до 100 км)
        let inv_dir = Vec3::new(
            if ray_dir.x.abs() > 1e-6 { 1.0 / ray_dir.x } else { 1e6 },
            if ray_dir.y.abs() > 1e-6 { 1.0 / ray_dir.y } else { 1e6 },
            if ray_dir.z.abs() > 1e-6 { 1.0 / ray_dir.z } else { 1e6 },
        );
        let t1 = (min_b - ray_origin) * inv_dir;
        let t2 = (max_b - ray_origin) * inv_dir;
        let tmin = t1.min(t2).max_element().max(0.0);
        let tmax = t1.max(t2).min_element().min(100_000.0);

        if tmax < tmin {
            return None;
        }

        // Идём по лучу только внутри AABB чанка
        let step = self.size_meters / (self.resolution - 1) as f32;
        let march_step = (step * 0.5).max(0.5);

        let mut t = tmin;
        let mut prev_pos = ray_origin + ray_dir * t;
        let mut prev_diff =
            prev_pos.y - self.sample_height_local(prev_pos.x, prev_pos.z, half, step);

        while t <= tmax + march_step {
            t += march_step;
            let pos = ray_origin + ray_dir * t;
            let h = self.sample_height_local(pos.x, pos.z, half, step);
            let diff = pos.y - h;

            if prev_diff >= 0.0 && diff <= 0.0 {
                let mut a = prev_pos;
                let mut b = pos;
                for _ in 0..6 {
                    let mid = (a + b) * 0.5;
                    let mh = self.sample_height_local(mid.x, mid.z, half, step);
                    if mid.y - mh >= 0.0 {
                        a = mid;
                    } else {
                        b = mid;
                    }
                }
                let hit = (a + b) * 0.5;
                if hit.x.abs() <= half + 0.01 && hit.z.abs() <= half + 0.01 {
                    
                    let cx = (((hit.x + half) / step).floor() as isize)
                        .clamp(0, (self.resolution - 2) as isize) as usize;
                    let cz = (((hit.z + half) / step).floor() as isize)
                        .clamp(0, (self.resolution - 2) as isize) as usize;

                    if !self.is_hole(cx, cz) {
                        return Some(hit);
                    }
                }
            }
            prev_pos = pos;
            prev_diff = diff;
        }
        None
    }
    
    pub fn sample_height_local(&self, lx: f32, lz: f32, half: f32, step: f32) -> f32 {
        let fx = ((lx + half) / step).clamp(0.0, (self.resolution - 1) as f32);
        let fz = ((lz + half) / step).clamp(0.0, (self.resolution - 1) as f32);
        let x0 = fx.floor() as usize;
        let z0 = fz.floor() as usize;
        let x1 = (x0 + 1).min(self.resolution - 1);
        let z1 = (z0 + 1).min(self.resolution - 1);
        let tx = fx - x0 as f32;
        let tz = fz - z0 as f32;

        let h00 = self.get(x0, z0);
        let h10 = self.get(x1, z0);
        let h01 = self.get(x0, z1);
        let h11 = self.get(x1, z1);

        let h0 = h00 + (h10 - h00) * tx;
        let h1 = h01 + (h11 - h01) * tx;
        h0 + (h1 - h0) * tz
    }

    /// Генерация Bevy Mesh с бесшовными нормалями и упаковкой весов слоёв в ATTRIBUTE_COLOR
    pub fn build_mesh(&self, neighbors: &NeighborHeights) -> Mesh {
        let res = self.resolution;
        let vert_count = res * res;
        let step = self.size_meters / (res - 1) as f32;
        let half = self.size_meters * 0.5;

        let mut positions = Vec::with_capacity(vert_count);
        let mut normals = Vec::with_capacity(vert_count);
        let mut uvs = Vec::with_capacity(vert_count);
        let mut colors = Vec::with_capacity(vert_count);

        for z in 0..res {
            for x in 0..res {
                let px = -half + x as f32 * step;
                let pz = -half + z as f32 * step;
                let py = self.get(x, z);
                positions.push([px, py, pz]);
                uvs.push([x as f32 / (res - 1) as f32, z as f32 / (res - 1) as f32]);

                let hl = if x > 0 {
                    self.get(x - 1, z)
                } else {
                    neighbors
                    .left
                    .and_then(|col| col.get(z).copied())
                    .unwrap_or(py)
                };

                let hr = if x + 1 < res {
                    self.get(x + 1, z)
                } else {
                    neighbors
                    .right
                    .and_then(|col| col.get(z).copied())
                    .unwrap_or(py)
                };

                let hd = if z > 0 {
                    self.get(x, z - 1)
                } else {
                    neighbors
                    .top
                    .and_then(|row| row.get(x).copied())
                    .unwrap_or(py)
                };

                let hu = if z + 1 < res {
                    self.get(x, z + 1)
                } else {
                    neighbors
                    .bottom
                    .and_then(|row| row.get(x).copied())
                    .unwrap_or(py)
                };

                let n = Vec3::new(hl - hr, 2.0 * step, hd - hu).normalize_or_zero();
                normals.push(n.to_array());

                let idx = self.idx(x, z);
                if let Some(&[w0, w1, w2, w3]) = self.layer_weights.get(idx) {
                    colors.push([
                        w0 as f32 / 255.0,
                        w1 as f32 / 255.0,
                        w2 as f32 / 255.0,
                        w3 as f32 / 255.0,
                    ]);
                } else {
                    let slope = 1.0 - n.y;
                    let w_rock = ((slope - 0.22) / 0.25).clamp(0.0, 1.0);
                    let w_snow =
                        ((py - self.max_height * 0.5) / 25.0).clamp(0.0, 1.0) * (1.0 - w_rock);
                    let w_sand = (1.0 - ((py + 2.0) / 6.0).clamp(0.0, 1.0)) * (1.0 - w_rock);
                    let w_grass = (1.0 - (w_rock + w_snow + w_sand)).max(0.0);
                    colors.push([w_grass, w_rock, w_snow, w_sand]);
                }
            }
        }

        let indices = self.build_indices_mixed(&mut positions, &mut normals, &mut uvs, &mut colors);

        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        mesh.insert_indices(Indices::U32(indices));
        mesh
    }

    pub fn build_indices_mixed(
        &self,
        positions: &mut Vec<[f32; 3]>,
        normals: &mut Vec<[f32; 3]>,
        uvs: &mut Vec<[f32; 2]>,
        colors: &mut Vec<[f32; 4]>,
    ) -> Vec<u32> {
        let res = self.resolution;

        let is_vertex_smooth_cut = |vx: usize, vz: usize| -> bool {
            let mut cut_neighbors = 0;
            let mut total_neighbors = 0;
            for dz in [0isize, -1] {
                for dx in [0isize, -1] {
                    let cx = vx as isize + dx;
                    let cz = vz as isize + dz;
                    if cx >= 0 && cz >= 0 && (cx as usize) < res - 1 && (cz as usize) < res - 1 {
                        total_neighbors += 1;
                        if self.hole_kind(cx as usize, cz as usize) == 2 {
                            cut_neighbors += 1;
                        }
                    }
                }
            }
            total_neighbors > 0 && cut_neighbors * 2 >= total_neighbors
        };

        let mut edge_midpoints: std::collections::HashMap<(u32, u32), u32> =
            std::collections::HashMap::new();

        let mut get_midpoint = |a: u32,
            b: u32,
            pos: &mut Vec<[f32; 3]>,
            norm: &mut Vec<[f32; 3]>,
            uv: &mut Vec<[f32; 2]>,
            col: &mut Vec<[f32; 4]>|
            -> u32 {
                let key = if a < b { (a, b) } else { (b, a) };
                if let Some(&idx) = edge_midpoints.get(&key) {
                    return idx;
                }
                let pa = pos[a as usize];
                let pb = pos[b as usize];
                let na = norm[a as usize];
                let nb = norm[b as usize];
                let ua = uv[a as usize];
                let ub = uv[b as usize];
                let ca = col[a as usize];
                let cb = col[b as usize];

                let new_idx = pos.len() as u32;
                pos.push([
                    (pa[0] + pb[0]) * 0.5,
                    (pa[1] + pb[1]) * 0.5,
                    (pa[2] + pb[2]) * 0.5,
                ]);
                norm.push(
                    Vec3::new(na[0] + nb[0], na[1] + nb[1], na[2] + nb[2])
                    .normalize_or_zero()
                    .to_array(),
                );
                uv.push([(ua[0] + ub[0]) * 0.5, (ua[1] + ub[1]) * 0.5]);
                col.push([
                    (ca[0] + cb[0]) * 0.5,
                    (ca[1] + cb[1]) * 0.5,
                    (ca[2] + cb[2]) * 0.5,
                    (ca[3] + cb[3]) * 0.5,
                ]);
                edge_midpoints.insert(key, new_idx);
                new_idx
            };

        let mut indices = Vec::with_capacity((res - 1) * (res - 1) * 6);
        for z in 0..(res - 1) {
            for x in 0..(res - 1) {
                // 1. Прямой вырез (kind == 1) — отбрасываем квад с ровным углом 90°
                if self.hole_kind(x, z) == 1 {
                    continue;
                }

                let i0 = (z * res + x) as u32;
                let i1 = i0 + 1;
                let i2 = ((z + 1) * res + x) as u32;
                let i3 = i2 + 1;

                // 2. Скруглённый вырез (kind == 2) — Marching Squares по углам квада
                let b0 = u8::from(!is_vertex_smooth_cut(x, z));
                let b1 = u8::from(!is_vertex_smooth_cut(x + 1, z));
                let b2 = u8::from(!is_vertex_smooth_cut(x, z + 1));
                let b3 = u8::from(!is_vertex_smooth_cut(x + 1, z + 1));
                let mask = b0 | (b1 << 1) | (b2 << 2) | (b3 << 3);

                match mask {
                    0 => {}
                    15 | 6 | 9 => indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]),
                    1 => {
                        let m01 = get_midpoint(i0, i1, positions, normals, uvs, colors);
                        let m02 = get_midpoint(i0, i2, positions, normals, uvs, colors);
                        indices.extend_from_slice(&[i0, m02, m01]);
                    }
                    2 => {
                        let m01 = get_midpoint(i0, i1, positions, normals, uvs, colors);
                        let m13 = get_midpoint(i1, i3, positions, normals, uvs, colors);
                        indices.extend_from_slice(&[i1, m01, m13]);
                    }
                    4 => {
                        let m02 = get_midpoint(i0, i2, positions, normals, uvs, colors);
                        let m23 = get_midpoint(i2, i3, positions, normals, uvs, colors);
                        indices.extend_from_slice(&[i2, m23, m02]);
                    }
                    8 => {
                        let m13 = get_midpoint(i1, i3, positions, normals, uvs, colors);
                        let m23 = get_midpoint(i2, i3, positions, normals, uvs, colors);
                        indices.extend_from_slice(&[i3, m13, m23]);
                    }
                    3 => {
                        let m02 = get_midpoint(i0, i2, positions, normals, uvs, colors);
                        let m13 = get_midpoint(i1, i3, positions, normals, uvs, colors);
                        indices.extend_from_slice(&[i0, m02, i1, i1, m02, m13]);
                    }
                    12 => {
                        let m02 = get_midpoint(i0, i2, positions, normals, uvs, colors);
                        let m13 = get_midpoint(i1, i3, positions, normals, uvs, colors);
                        indices.extend_from_slice(&[m02, i2, m13, m13, i2, i3]);
                    }
                    5 => {
                        let m01 = get_midpoint(i0, i1, positions, normals, uvs, colors);
                        let m23 = get_midpoint(i2, i3, positions, normals, uvs, colors);
                        indices.extend_from_slice(&[i0, i2, m01, m01, i2, m23]);
                    }
                    10 => {
                        let m01 = get_midpoint(i0, i1, positions, normals, uvs, colors);
                        let m23 = get_midpoint(i2, i3, positions, normals, uvs, colors);
                        indices.extend_from_slice(&[m01, m23, i1, i1, m23, i3]);
                    }
                    14 => {
                        let m01 = get_midpoint(i0, i1, positions, normals, uvs, colors);
                        let m02 = get_midpoint(i0, i2, positions, normals, uvs, colors);
                        indices.extend_from_slice(&[m01, m02, i1, i1, m02, i2, i1, i2, i3]);
                    }
                    13 => {
                        let m01 = get_midpoint(i0, i1, positions, normals, uvs, colors);
                        let m13 = get_midpoint(i1, i3, positions, normals, uvs, colors);
                        indices.extend_from_slice(&[i0, i2, m01, m01, i2, m13, m13, i2, i3]);
                    }
                    11 => {
                        let m02 = get_midpoint(i0, i2, positions, normals, uvs, colors);
                        let m23 = get_midpoint(i2, i3, positions, normals, uvs, colors);
                        indices.extend_from_slice(&[i0, m02, i1, i1, m02, m23, i1, m23, i3]);
                    }
                    7 => {
                        let m13 = get_midpoint(i1, i3, positions, normals, uvs, colors);
                        let m23 = get_midpoint(i2, i3, positions, normals, uvs, colors);
                        indices.extend_from_slice(&[i0, i2, i1, i1, i2, m13, m13, i2, m23]);
                    }
                    _ => {}
                }
            }
        }
        indices
    }
}
