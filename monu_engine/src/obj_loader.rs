use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// Загружает Wavefront .OBJ файл с диска и собирает Bevy Mesh
pub fn load_obj_mesh(path: &Path) -> Result<Mesh, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("Ошибка чтения OBJ {path:?}: {e}"))?;

    let mut raw_pos: Vec<[f32; 3]> = Vec::new();
    let mut raw_uv: Vec<[f32; 2]> = Vec::new();
    let mut raw_norm: Vec<[f32; 3]> = Vec::new();

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut vert_cache: HashMap<(i32, i32, i32), u32> = HashMap::new();
    let mut has_explicit_normals = false;

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("v") => {
                let x = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let y = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let z = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                raw_pos.push([x, y, z]);
            }
            Some("vt") => {
                let u = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let v = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                raw_uv.push([u, 1.0 - v]);
            }
            Some("vn") => {
                let nx = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let ny = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1.0);
                let nz = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                raw_norm.push([nx, ny, nz]);
            }
            Some("f") => {
                let face_tokens: Vec<&str> = parts.collect();
                if face_tokens.len() < 3 {
                    continue;
                }
                let mut face_indices = Vec::with_capacity(face_tokens.len());
                for tok in face_tokens {
                    let mut comps = tok.split('/');
                    let vi = parse_obj_idx(comps.next(), raw_pos.len());
                    let ti = parse_obj_idx(comps.next(), raw_uv.len());
                    let ni = parse_obj_idx(comps.next(), raw_norm.len());

                    if vi < 0 || (vi as usize) >= raw_pos.len() {
                        continue;
                    }
                    let key = (vi, ti, ni);
                    let idx = if let Some(&cached) = vert_cache.get(&key) {
                        cached
                    } else {
                        let new_idx = positions.len() as u32;
                        positions.push(raw_pos[vi as usize]);
                        uvs.push(if ti >= 0 && (ti as usize) < raw_uv.len() {
                            raw_uv[ti as usize]
                        } else {
                            [0.0, 0.0]
                        });
                        if ni >= 0 && (ni as usize) < raw_norm.len() {
                            normals.push(raw_norm[ni as usize]);
                            has_explicit_normals = true;
                        } else {
                            normals.push([0.0, 0.0, 0.0]);
                        }
                        vert_cache.insert(key, new_idx);
                        new_idx
                    };
                    face_indices.push(idx);
                }
                for i in 1..(face_indices.len().saturating_sub(1)) {
                    indices.extend_from_slice(&[face_indices[0], face_indices[i], face_indices[i + 1]]);
                }
            }
            _ => {}
        }
    }

    if positions.is_empty() || indices.is_empty() {
        return Err("OBJ файл не содержит геометрии".into());
    }

    if !has_explicit_normals {
        for tri in indices.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            let p0 = Vec3::from(positions[i0]);
            let p1 = Vec3::from(positions[i1]);
            let p2 = Vec3::from(positions[i2]);
            let fn_vec = (p1 - p0).cross(p2 - p0);
            for idx in [i0, i1, i2] {
                normals[idx][0] += fn_vec.x;
                normals[idx][1] += fn_vec.y;
                normals[idx][2] += fn_vec.z;
            }
        }
        for n in &mut normals {
            *n = Vec3::from(*n).normalize_or(Vec3::Y).to_array();
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    Ok(mesh)
}

fn parse_obj_idx(tok: Option<&str>, len: usize) -> i32 {
    let Some(s) = tok.filter(|s| !s.is_empty()) else {
        return -1;
    };
    let Ok(val) = s.parse::<i32>() else {
        return -1;
    };
    if val > 0 {
        val - 1
    } else if val < 0 {
        len as i32 + val
    } else {
        -1
    }
}
