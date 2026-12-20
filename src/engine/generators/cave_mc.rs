use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

/// Компонент воксельного объёма пещеры (в стиле MagicaVoxel)
#[derive(Component, Debug, Clone)]
pub struct CaveVolume {
    pub dims: UVec3,      // Размер сетки в вокселях (например, 48x32x48)
    pub voxel_size: f32,  // Размер одного вокселя в метрах (например, 1.5)
    /// Плотность: > 0.0 = порода, < 0.0 = пустота (пещера)
    pub density: Vec<f32>,
}

impl CaveVolume {
    pub fn new(dims: UVec3, voxel_size: f32) -> Self {
        let total = (dims.x * dims.y * dims.z) as usize;
        Self {
            dims,
            voxel_size,
            density: vec![1.0; total],
        }
    }

    #[inline]
    pub fn idx(&self, x: u32, y: u32, z: u32) -> usize {
        ((y * self.dims.z + z) * self.dims.x + x) as usize
    }

    #[inline]
    pub fn get(&self, x: u32, y: u32, z: u32) -> f32 {
        self.density[self.idx(x, y, z)]
    }

    #[inline]
    pub fn set(&mut self, x: u32, y: u32, z: u32, val: f32) {
        let i = self.idx(x, y, z);
        self.density[i] = val;
    }

    pub fn half_extents(&self) -> Vec3 {
        self.dims.as_vec3() * self.voxel_size * 0.5
    }

    /// Строит гладкий меш пещеры методом Surface Nets (с нормалями, смотрящими внутрь полости)
    pub fn build_mesh(&self) -> Mesh {
        let nx = self.dims.x;
        let ny = self.dims.y;
        let nz = self.dims.z;
        let cell_count = (nx * ny * nz) as usize;

        let mut cell_to_vert = vec![u32::MAX; cell_count];
        let mut positions: Vec<Vec3> = Vec::new();
        let half = self.half_extents();

        // 1. Для каждой активной ячейки (где есть переход знака плотности) вычисляем сглаженную вершину
        const CORNERS: [[u32; 3]; 8] = [
            [ 0, 0, 0 ], [ 1, 0, 0 ], [ 0, 1, 0 ], [ 1, 1, 0 ],
            [ 0, 0, 1 ], [ 1, 0, 1 ], [ 0, 1, 1 ], [ 1, 1, 1 ],
        ];
        const EDGES: [[usize; 2]; 12] = [
            [ 0, 1 ], [ 2, 3 ], [ 4, 5 ], [ 6, 7 ],
            [ 0, 2 ], [ 1, 3 ], [ 4, 6 ], [ 5, 7 ],
            [ 0, 4 ], [ 1, 5 ], [ 2, 6 ], [ 3, 7 ],
        ];


        for y in 0..(ny - 1) {
            for z in 0..(nz - 1) {
                for x in 0..(nx - 1) {
                    let mut vals = [0.0f32; 8];
                    let mut mask = 0u8;
                    for (i, c) in CORNERS.iter().enumerate() {
                        let v = self.get(x + c[0], y + c[1], z + c[2]);
                        vals[i] = v;
                        if v < 0.0 {
                            mask |= 1 << i;
                        }
                    }

                    if mask == 0 || mask == 255 {
                        continue;
                    }

                    // Усредняем точки пересечения изоповерхности на 12 рёбрах куба
                    let mut avg = Vec3::ZERO;
                    let mut cross_count = 0.0f32;
                    for [c0, c1] in EDGES {
                        let v0 = vals[c0];
                        let v1 = vals[c1];
                        if (v0 < 0.0) != (v1 < 0.0) {
                            let t = v0 / (v0 - v1);
                            let p0 = Vec3::new(CORNERS[c0][0] as f32, CORNERS[c0][1] as f32, CORNERS[c0][2] as f32);
                            let p1 = Vec3::new(CORNERS[c1][0] as f32, CORNERS[c1][1] as f32, CORNERS[c1][2] as f32);
                            avg += p0.lerp(p1, t);
                            cross_count += 1.0;
                        }
                    }

                    if cross_count > 0.0 {
                        let grid_pos = Vec3::new(x as f32, y as f32, z as f32) + (avg / cross_count);
                        let world_local = grid_pos * self.voxel_size - half;
                        let v_idx = positions.len() as u32;
                        positions.push(world_local);
                        cell_to_vert[self.idx(x, y, z)] = v_idx;
                    }
                }
            }
        }

        // 2. Соединяем вершины соседних ячеек в квады по 3 осям (X, Y, Z)
        let mut indices: Vec<u32> = Vec::new();
        for y in 1..(ny - 1) {
            for z in 1..(nz - 1) {
                for x in 1..(nx - 1) {
                    let v_curr = cell_to_vert[self.idx(x, y, z)];
                    if v_curr == u32::MAX {
                        continue;
                    }

                    let d0 = self.get(x, y, z);

                    // Ребро вдоль X (между (x,y,z) и (x+1,y,z)) -> квад в плоскости YZ
                    let dx = self.get(x + 1, y, z);
                    if (d0 < 0.0) != (dx < 0.0) {
                        let v1 = cell_to_vert[self.idx(x, y - 1, z)];
                        let v2 = cell_to_vert[self.idx(x, y - 1, z - 1)];
                        let v3 = cell_to_vert[self.idx(x, y, z - 1)];
                        if v1 != u32::MAX && v2 != u32::MAX && v3 != u32::MAX {
                            if d0 < 0.0 {
                                indices.extend_from_slice(&[v_curr, v1, v2, v_curr, v2, v3]);
                            } else {
                                indices.extend_from_slice(&[v_curr, v2, v1, v_curr, v3, v2]);
                            }
                        }
                    }

                    // Ребро вдоль Y -> квад в плоскости XZ
                    let dy = self.get(x, y + 1, z);
                    if (d0 < 0.0) != (dy < 0.0) {
                        let v1 = cell_to_vert[self.idx(x, y, z - 1)];
                        let v2 = cell_to_vert[self.idx(x - 1, y, z - 1)];
                        let v3 = cell_to_vert[self.idx(x - 1, y, z)];
                        if v1 != u32::MAX && v2 != u32::MAX && v3 != u32::MAX {
                            if d0 < 0.0 {
                                indices.extend_from_slice(&[v_curr, v1, v2, v_curr, v2, v3]);
                            } else {
                                indices.extend_from_slice(&[v_curr, v2, v1, v_curr, v3, v2]);
                            }
                        }
                    }

                    // Ребро вдоль Z -> квад в плоскости XY
                    let dz = self.get(x, y, z + 1);
                    if (d0 < 0.0) != (dz < 0.0) {
                        let v1 = cell_to_vert[self.idx(x - 1, y, z)];
                        let v2 = cell_to_vert[self.idx(x - 1, y - 1, z)];
                        let v3 = cell_to_vert[self.idx(x, y - 1, z)];
                        if v1 != u32::MAX && v2 != u32::MAX && v3 != u32::MAX {
                            if d0 < 0.0 {
                                indices.extend_from_slice(&[v_curr, v1, v2, v_curr, v2, v3]);
                            } else {
                                indices.extend_from_slice(&[v_curr, v2, v1, v_curr, v3, v2]);
                            }
                        }
                    }
                }
            }
        }

        // 3. Считаем сглаженные нормали и цветовую градацию (пол / стены / сталактитовый свод)
        let mut normals = vec![Vec3::ZERO; positions.len()];
        for tri in indices.chunks_exact(3) {
            let i0 = tri[0] as usize;
            let i1 = tri[1] as usize;
            let i2 = tri[2] as usize;
            let fn_vec = (positions[i1] - positions[i0]).cross(positions[i2] - positions[i0]);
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
            uv_arr.push([(p.x + p.z) * 0.1, p.y * 0.1]);

            // Пол пещеры (n.y > 0.4) — тёплый грунт/щебень; стены/свод — тёмный сланец
            let c = if n.y > 0.45 {
                [0.34, 0.30, 0.25, 1.0]
            } else if n.y < -0.45 {
                [0.20, 0.21, 0.24, 1.0]
            } else {
                [0.27, 0.27, 0.29, 1.0]
            };
            col_arr.push(c);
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
}
