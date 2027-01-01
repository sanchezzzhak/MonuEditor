use anyhow::{bail, Context, Result};
use bevy::render::render_resource::TextureFormat;
use std::fs;
use std::path::Path;

const MTEX_MAGIC: &[u8; 8] = b"MONUTEX1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompressedArrayFormat {
    /// Albedo RGB + Height A (16 байт на блок 4x4, сжатие 4:1)
    Bc3Srgb = 1,
    /// Normal RG (16 байт на блок 4x4, сжатие 4:1 от RGBA8)
    Bc5Unorm = 2,
    /// ORM: Roughness, AO, Metallic (8 байт на блок 4x4, сжатие 8:1)
    Bc1Unorm = 3,
}

impl CompressedArrayFormat {
    pub fn to_bevy_format(self) -> TextureFormat {
        match self {
            Self::Bc3Srgb => TextureFormat::Bc3RgbaUnormSrgb,
            Self::Bc5Unorm => TextureFormat::Bc5RgUnorm,
            Self::Bc1Unorm => TextureFormat::Bc1RgbaUnorm,
        }
    }

    pub fn block_bytes(self) -> usize {
        match self {
            Self::Bc1Unorm => 8,
            Self::Bc3Srgb | Self::Bc5Unorm => 16,
        }
    }

    fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::Bc3Srgb),
            2 => Some(Self::Bc5Unorm),
            3 => Some(Self::Bc1Unorm),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CompressedChannelArray {
    pub data: Vec<u8>,
    pub size: u32,
    pub mip_levels: u32,
    pub format: CompressedArrayFormat,
}

/// Сжимает готовую мип-цепочку RGBA8 в формат BC1 / BC3 / BC5.
/// Раскладка `rgba_mips`: для каждого mip уровня 0..mip_levels идут подряд `layer_count` слоёв.
pub fn compress_mip_chain(
    rgba_mips: &[u8],
    base_size: u32,
    mip_levels: u32,
    layer_count: u32,
    format: CompressedArrayFormat,
) -> CompressedChannelArray {
    let block_size = format.block_bytes();
    let mut total_out = 0usize;

    for mip in 0..mip_levels {
        let s = (base_size >> mip).max(1) as usize;
        let blocks_per_side = s.div_ceil(4);
        total_out += blocks_per_side * blocks_per_side * block_size * layer_count as usize;
    }

    let mut out = Vec::with_capacity(total_out);
    let mut src_offset = 0usize;

    for mip in 0..mip_levels {
        let s = (base_size >> mip).max(1) as usize;
        let slice_bytes = s * s * 4;

        for _layer in 0..layer_count {
            let slice = &rgba_mips[src_offset..src_offset + slice_bytes];
            src_offset += slice_bytes;
            compress_slice_into(slice, s, format, &mut out);
        }
    }

    CompressedChannelArray {
        data: out,
        size: base_size,
        mip_levels,
        format,
    }
}

fn compress_slice_into(
    rgba: &[u8],
    size: usize,
    format: CompressedArrayFormat,
    out: &mut Vec<u8>,
) {
    let blocks = size.div_ceil(4);
    let mut block = [[0u8; 4]; 16];

    for by in 0..blocks {
        for bx in 0..blocks {
            for py in 0..4 {
                let sy = (by * 4 + py).min(size - 1);
                for px in 0..4 {
                    let sx = (bx * 4 + px).min(size - 1);
                    let idx = (sy * size + sx) * 4;
                    block[py * 4 + px] = [
                        rgba[idx],
                        rgba[idx + 1],
                        rgba[idx + 2],
                        rgba[idx + 3],
                    ];
                }
            }

            match format {
                CompressedArrayFormat::Bc1Unorm => {
                    out.extend_from_slice(&encode_bc1_block(&block));
                }
                CompressedArrayFormat::Bc3Srgb => {
                    let alphas: [u8; 16] = std::array::from_fn(|i| block[i][3]);
                    out.extend_from_slice(&encode_bc4_alpha_block(&alphas));
                    out.extend_from_slice(&encode_bc1_block(&block));
                }
                CompressedArrayFormat::Bc5Unorm => {
                    let reds: [u8; 16] = std::array::from_fn(|i| block[i][0]);
                    let greens: [u8; 16] = std::array::from_fn(|i| block[i][1]);
                    out.extend_from_slice(&encode_bc4_alpha_block(&reds));
                    out.extend_from_slice(&encode_bc4_alpha_block(&greens));
                }
            }
        }
    }
}

/// Быстрое сжатие 1 канала 4x4 в 8-байтный блок BC4 (используется в BC3 Alpha и BC5 RG).
fn encode_bc4_alpha_block(vals: &[u8; 16]) -> [u8; 8] {
    let mut min_v = 255u8;
    let mut max_v = 0u8;
    for &v in vals {
        min_v = min_v.min(v);
        max_v = max_v.max(v);
    }

    let mut out = [0u8; 8];
    out[0] = max_v;
    out[1] = min_v;

    if max_v == min_v {
        return out;
    }

    let span = (max_v - min_v) as u32;
    let mut bits: u64 = 0;

    for (i, &v) in vals.iter().enumerate() {
        // 8-уровневая интерполяция BC4 (max_v > min_v):
        // 0 -> max, 1 -> min, 2..=7 -> промежуточные значения
        let dist = (max_v - v) as u32;
        let step = ((dist * 7 + span / 2) / span).min(7);
        let code: u64 = match step {
            0 => 0,
            7 => 1,
            s => (s + 1) as u64,
        };
        bits |= code << (i * 3);
    }

    let bit_bytes = bits.to_le_bytes();
    out[2..8].copy_from_slice(&bit_bytes[0..6]);
    out
}

/// Быстрое сжатие цвета 4x4 в 8-байтный блок BC1 (RGB565 + 2-битные индексы).
fn encode_bc1_block(block: &[[u8; 4]; 16]) -> [u8; 8] {
    let mut min_rgb = [255u8; 3];
    let mut max_rgb = [0u8; 3];

    for px in block {
        for c in 0..3 {
            min_rgb[c] = min_rgb[c].min(px[c]);
            max_rgb[c] = max_rgb[c].max(px[c]);
        }
    }

    // Лёгкое сужение bounding box (inset) уменьшает ошибку квантования на градиентах
    for c in 0..3 {
        let inset = (max_rgb[c] - min_rgb[c]) >> 4;
        min_rgb[c] = min_rgb[c].saturating_add(inset);
        max_rgb[c] = max_rgb[c].saturating_sub(inset);
    }

    let mut c0 = pack_rgb565(max_rgb);
    let mut c1 = pack_rgb565(min_rgb);

    if c0 < c1 {
        std::mem::swap(&mut c0, &mut c1);
        std::mem::swap(&mut max_rgb, &mut min_rgb);
    }

    let mut out = [0u8; 8];
    out[0..2].copy_from_slice(&c0.to_le_bytes());
    out[2..4].copy_from_slice(&c1.to_le_bytes());

    if c0 == c1 {
        return out;
    }

    let rgb0 = unpack_rgb565(c0);
    let rgb1 = unpack_rgb565(c1);
    let palette = [
        rgb0,
        rgb1,
        [
            ((2 * rgb0[0] as u32 + rgb1[0] as u32) / 3) as u8,
            ((2 * rgb0[1] as u32 + rgb1[1] as u32) / 3) as u8,
            ((2 * rgb0[2] as u32 + rgb1[2] as u32) / 3) as u8,
        ],
        [
            ((rgb0[0] as u32 + 2 * rgb1[0] as u32) / 3) as u8,
            ((rgb0[1] as u32 + 2 * rgb1[1] as u32) / 3) as u8,
            ((rgb0[2] as u32 + 2 * rgb1[2] as u32) / 3) as u8,
        ],
    ];

    let mut indices: u32 = 0;
    for (i, px) in block.iter().enumerate() {
        let mut best_idx = 0u32;
        let mut best_err = u32::MAX;
        for (pi, pal) in palette.iter().enumerate() {
            let dr = px[0] as i32 - pal[0] as i32;
            let dg = px[1] as i32 - pal[1] as i32;
            let db = px[2] as i32 - pal[2] as i32;
            let err = (dr * dr + dg * dg + db * db) as u32;
            if err < best_err {
                best_err = err;
                best_idx = pi as u32;
            }
        }
        indices |= best_idx << (i * 2);
    }

    out[4..8].copy_from_slice(&indices.to_le_bytes());
    out
}

#[inline]
fn pack_rgb565(rgb: [u8; 3]) -> u16 {
    let r = (rgb[0] as u16 >> 3) & 0x1F;
    let g = (rgb[1] as u16 >> 2) & 0x3F;
    let b = (rgb[2] as u16 >> 3) & 0x1F;
    (r << 11) | (g << 5) | b
}

#[inline]
fn unpack_rgb565(c: u16) -> [u8; 3] {
    let r5 = ((c >> 11) & 0x1F) as u8;
    let g6 = ((c >> 5) & 0x3F) as u8;
    let b5 = (c & 0x1F) as u8;
    [
        (r5 << 3) | (r5 >> 2),
        (g6 << 2) | (g6 >> 4),
        (b5 << 3) | (b5 >> 2),
    ]
}

/// Сохраняет 3 сжатых массива (Albedo+Height, Normal, ORM) в единый бинарный кэш `.mtex`.
pub fn save_compressed_material_cache(
    path: &Path,
    hash: u64,
    layer_count: u32,
    albedo: &CompressedChannelArray,
    normal: &CompressedChannelArray,
    orm: &CompressedChannelArray,
) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).context("Не удалось создать папку кэша текстур")?;
    }

    let mut bytes = Vec::with_capacity(64 + albedo.data.len() + normal.data.len() + orm.data.len());
    bytes.extend_from_slice(MTEX_MAGIC);
    bytes.extend_from_slice(&hash.to_le_bytes());
    bytes.extend_from_slice(&layer_count.to_le_bytes());

    for arr in [albedo, normal, orm] {
        bytes.push(arr.format as u8);
        bytes.extend_from_slice(&arr.size.to_le_bytes());
        bytes.extend_from_slice(&arr.mip_levels.to_le_bytes());
        bytes.extend_from_slice(&(arr.data.len() as u64).to_le_bytes());
        bytes.extend_from_slice(&arr.data);
    }

    fs::write(path, bytes).with_context(|| format!("Ошибка записи кэша {}", path.display()))
}

/// Загружает 3 сжатых массива из кэша `.mtex`, если хэш совпадает.
pub fn load_compressed_material_cache(
    path: &Path,
    expected_hash: u64,
) -> Option<(u32, CompressedChannelArray, CompressedChannelArray, CompressedChannelArray)> {
    let bytes = fs::read(path).ok()?;
    if bytes.len() < 20 || &bytes[0..8] != MTEX_MAGIC {
        return None;
    }

    let hash = u64::from_le_bytes(bytes[8..16].try_into().ok()?);
    if hash != expected_hash {
        return None;
    }

    let layer_count = u32::from_le_bytes(bytes[16..20].try_into().ok()?);
    let mut offset = 20usize;
    let mut arrays = Vec::with_capacity(3);

    for _ in 0..3 {
        if bytes.len() < offset + 17 {
            return None;
        }
        let format = CompressedArrayFormat::from_u8(bytes[offset])?;
        let size = u32::from_le_bytes(bytes[offset + 1..offset + 5].try_into().ok()?);
        let mip_levels = u32::from_le_bytes(bytes[offset + 5..offset + 9].try_into().ok()?);
        let len = u64::from_le_bytes(bytes[offset + 9..offset + 17].try_into().ok()?) as usize;
        offset += 17;
        if bytes.len() < offset + len {
            return None;
        }
        let data = bytes[offset..offset + len].to_vec();
        offset += len;
        arrays.push(CompressedChannelArray {
            data,
            size,
            mip_levels,
            format,
        });
    }
    let orm = arrays.pop()?;
    let normal = arrays.pop()?;
    let albedo = arrays.pop()?;
    Some((layer_count, albedo, normal, orm))
}
