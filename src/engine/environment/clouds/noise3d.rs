use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::math::DVec3;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};

pub const NOISE_3D_SIZE: u32 = 64;

/// Хранит GPU-текстуру 3D-шума и CPU-буфер для быстрых запросов плотности в игре (драконы в облаках)
#[derive(Resource, Clone)]
pub struct CloudNoise3D {
    pub texture: Handle<Image>,
    pub data: Vec<[u8; 4]>,
    pub size: usize,
}

impl CloudNoise3D {
    pub fn generate(images: &mut Assets<Image>) -> Self {
        let size = NOISE_3D_SIZE as usize;
        let mut data = vec![[0u8; 4]; size * size * size];
        let mut raw_bytes = Vec::with_capacity(size * size * size * 4);

        for z in 0..size {
            for y in 0..size {
                for x in 0..size {
                    let uvw = Vec3::new(x as f32, y as f32, z as f32) / size as f32;

                    // R: Perlin-Worley для основной формы кучевых облаков
                    let perlin = tileable_fbm(uvw, 4.0);
                    let worley_low = 1.0 - tileable_worley(uvw, 4);
                    let shape = remap(perlin, -(1.0 - worley_low) * 0.65, 1.0, 0.0, 1.0);

                    // G, B, A: октавы Worley для кудрявой эрозии краёв
                    let w1 = 1.0 - tileable_worley(uvw, 6);
                    let w2 = 1.0 - tileable_worley(uvw, 12);
                    let w3 = 1.0 - tileable_worley(uvw, 20);

                    let px = [
                        (shape.clamp(0.0, 1.0) * 255.0) as u8,
                        (w1.clamp(0.0, 1.0) * 255.0) as u8,
                        (w2.clamp(0.0, 1.0) * 255.0) as u8,
                        (w3.clamp(0.0, 1.0) * 255.0) as u8,
                    ];
                    data[(z * size + y) * size + x] = px;
                    raw_bytes.extend_from_slice(&px);
                }
            }
        }

        let mut img = Image::new(
            Extent3d {
                width: NOISE_3D_SIZE,
                height: NOISE_3D_SIZE,
                depth_or_array_layers: NOISE_3D_SIZE,
            },
            TextureDimension::D3,
            raw_bytes,
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        img.texture_descriptor.usage |= TextureUsages::TEXTURE_BINDING;
        img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            address_mode_w: ImageAddressMode::Repeat,
            mag_filter: ImageFilterMode::Linear,
            min_filter: ImageFilterMode::Linear,
            mipmap_filter: ImageFilterMode::Linear,
            ..default()
        });

        Self {
            texture: images.add(img),
            data,
            size,
        }
    }

    /// Быстрая трилинейная выборка 3D-шума на CPU (для геймплея драконов и AI)
    pub fn sample_trilinear(&self, uvw: Vec3) -> [f32; 4] {
        let s = self.size as f32;
        let fx = uvw.x.rem_euclid(1.0) * s;
        let fy = uvw.y.rem_euclid(1.0) * s;
        let fz = uvw.z.rem_euclid(1.0) * s;

        let x0 = fx.floor() as usize % self.size;
        let y0 = fy.floor() as usize % self.size;
        let z0 = fz.floor() as usize % self.size;
        let x1 = (x0 + 1) % self.size;
        let y1 = (y0 + 1) % self.size;
        let z1 = (z0 + 1) % self.size;

        let tx = fx - fx.floor();
        let ty = fy - fy.floor();
        let tz = fz - fz.floor();

        let get = |x: usize, y: usize, z: usize| -> [f32; 4] {
            let p = self.data[(z * self.size + y) * self.size + x];
            [
                p[0] as f32 / 255.0,
                p[1] as f32 / 255.0,
                p[2] as f32 / 255.0,
                p[3] as f32 / 255.0,
            ]
        };

        let lerp4 = |a: [f32; 4], b: [f32; 4], t: f32| -> [f32; 4] {
            [
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
                a[3] + (b[3] - a[3]) * t,
            ]
        };

        let c00 = lerp4(get(x0, y0, z0), get(x1, y0, z0), tx);
        let c10 = lerp4(get(x0, y1, z0), get(x1, y1, z0), tx);
        let c01 = lerp4(get(x0, y0, z1), get(x1, y0, z1), tx);
        let c11 = lerp4(get(x0, y1, z1), get(x1, y1, z1), tx);
        lerp4(lerp4(c00, c10, ty), lerp4(c01, c11, ty), tz)
    }

    /// Возвращает точную плотность облака (0.0..=1.0) в мировой точке (соответствует шейдеру)
    pub fn evaluate_density_at(
        &self,
        world_pos: DVec3,
        wind_offset: DVec3,
        altitude: f32,
        thickness: f32,
        coverage: f32,
        density_mult: f32,
        shape_scale: f32,
    ) -> f32 {
        let h_frac = ((world_pos.y as f32 - altitude) / thickness.max(1.0)).clamp(0.0, 1.0);
        if h_frac <= 0.001 || h_frac >= 0.999 {
            return 0.0;
        }
        let bottom = (h_frac / 0.15).clamp(0.0, 1.0);
        let top = 1.0 - ((h_frac - 0.55) / 0.45).clamp(0.0, 1.0);
        let grad = bottom * bottom * (3.0 - 2.0 * bottom) * top * top * (3.0 - 2.0 * top);

        let p = (world_pos - wind_offset) * shape_scale as f64;
        let uvw = Vec3::new(p.x as f32, p.y as f32, p.z as f32);
        let n = self.sample_trilinear(uvw);
        let shape = n[0] * grad;
        let threshold = 1.0 - coverage.clamp(0.01, 0.99);
        if shape <= threshold {
            return 0.0;
        }
        let d = ((shape - threshold) / (1.0 - threshold).max(0.05)).clamp(0.0, 1.0);
        (d * density_mult).clamp(0.0, 1.0)
    }
}

fn remap(val: f32, old_min: f32, old_max: f32, new_min: f32, new_max: f32) -> f32 {
    let t = ((val - old_min) / (old_max - old_min).max(1e-5)).clamp(0.0, 1.0);
    new_min + t * (new_max - new_min)
}

fn hash3(ix: i32, iy: i32, iz: i32, period: i32) -> Vec3 {
    let x = ix.rem_euclid(period) as u32;
    let y = iy.rem_euclid(period) as u32;
    let z = iz.rem_euclid(period) as u32;
    let mut h = x.wrapping_mul(374761393)
        ^ y.wrapping_mul(668265263)
        ^ z.wrapping_mul(2147483647);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    let rx = ((h & 0x3FF) as f32) / 1023.0;
    let ry = (((h >> 10) & 0x3FF) as f32) / 1023.0;
    let rz = (((h >> 20) & 0x3FF) as f32) / 1023.0;
    Vec3::new(rx, ry, rz)
}

fn tileable_worley(uvw: Vec3, cells: i32) -> f32 {
    let p = uvw * cells as f32;
    let cell = p.floor().as_ivec3();
    let frac = p - p.floor();
    let mut min_d2 = 4.0f32;

    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let offset = IVec3::new(dx, dy, dz);
                let nc = cell + offset;
                let jitter = hash3(nc.x, nc.y, nc.z, cells);
                let diff = offset.as_vec3() + jitter - frac;
                min_d2 = min_d2.min(diff.length_squared());
            }
        }
    }
    min_d2.sqrt().clamp(0.0, 1.0)
}

fn tileable_fbm(uvw: Vec3, base_freq: f32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.55;
    let mut freq = base_freq;
    for _ in 0..3 {
        sum += amp * (1.0 - tileable_worley(uvw, freq as i32));
        freq *= 2.0;
        amp *= 0.5;
    }
    sum.clamp(0.0, 1.0)
}
