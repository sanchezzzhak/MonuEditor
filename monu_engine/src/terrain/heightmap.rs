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
}

impl TerrainHeightmap {
    pub fn new_flat(resolution: usize, size_meters: f32, max_height: f32) -> Self {
        let res = resolution.max(2);
        Self {
            resolution: res,
            size_meters,
            max_height,
            heights: vec![0.0; res * res],
        }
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
                    return Some(hit);
                }
            }
            prev_pos = pos;
            prev_diff = diff;
        }
        None
    }
    
    fn sample_height_local(&self, lx: f32, lz: f32, half: f32, step: f32) -> f32 {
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

    /// Генерация Bevy Mesh с бесшовными нормалями на стыках чанков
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

                // Бесшовный расчёт нормали с учётом соседних чанков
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

                let slope = 1.0 - n.y;
                let contour = ((py * 0.2).fract().abs() - 0.5).abs() * 2.0;
                let shade = 0.88 + 0.12 * contour;

                let base = if py < -1.5 {
                    [0.76, 0.70, 0.50]
                } else if slope > 0.22 {
                    [0.45, 0.43, 0.41]
                } else if py > self.max_height * 0.55 {
                    [0.92, 0.94, 0.96]
                } else {
                    [0.26, 0.52, 0.24]
                };

                colors.push([base[0] * shade, base[1] * shade, base[2] * shade, 1.0]);
            }
        }

        let mut indices = Vec::with_capacity((res - 1) * (res - 1) * 6);
        for z in 0..(res - 1) {
            for x in 0..(res - 1) {
                let i0 = (z * res + x) as u32;
                let i1 = i0 + 1;
                let i2 = ((z + 1) * res + x) as u32;
                let i3 = i2 + 1;

                indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
            }
        }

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
}
