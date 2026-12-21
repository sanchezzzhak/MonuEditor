use bevy::prelude::*;
use image::ImageReader;
use std::path::Path;

/// Универсальная нормализованная 2D-маска (0.0 ..= 1.0) для Heightmap и трафаретов кистей
#[derive(Debug, Clone)]
pub struct GrayscaleGrid {
    pub width: usize,
    pub height: usize,
    pub data: Vec<f32>,
}

#[derive(Resource, Default, Clone)]
pub struct TerrainImportProgress {
    pub active: bool,
    pub progress: f32,
    pub status: String,
}



impl GrayscaleGrid {
    /// Загрузка 8-bit или 16-bit изображения (PNG, JPG) в нормализованный массив 0.0..=1.0
    pub fn from_image_file(path: impl AsRef<Path>) -> Result<Self, String> {
        let img = ImageReader::open(path.as_ref())
            .map_err(|e| format!("Ошибка открытия файла: {e}"))?
            .decode()
            .map_err(|e| format!("Ошибка декодирования изображения: {e}"))?;

        let width = img.width() as usize;
        let height = img.height() as usize;
        if width < 2 || height < 2 {
            return Err("Изображение слишком маленькое (минимум 2x2)".into());
        }

        // Сохраняем 16-битную точность, если исходник 16-bit (важно для плавных гор без лесенок)
        let luma16 = img.to_luma16();
        let data: Vec<f32> = luma16
            .as_raw()
            .iter()
            .map(|&v| v as f32 / 65535.0)
            .collect();

        Ok(Self {
            width,
            height,
            data,
        })
    }

    /// Билинейная интерполяция по нормализованным координатам u, v в [0.0 .. 1.0]
    pub fn sample_bilinear(&self, u: f32, v: f32) -> f32 {
        let u = u.clamp(0.0, 1.0);
        let v = v.clamp(0.0, 1.0);

        let fx = u * (self.width - 1) as f32;
        let fy = v * (self.height - 1) as f32;

        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);

        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;

        let v00 = self.data[y0 * self.width + x0];
        let v10 = self.data[y0 * self.width + x1];
        let v01 = self.data[y1 * self.width + x0];
        let v11 = self.data[y1 * self.width + x1];

        let top = v00 + (v10 - v00) * tx;
        let bot = v01 + (v11 - v01) * tx;
        top + (bot - top) * ty
    }
}

/// Трафарет (Alpha Mask) для скульптинга кистью
#[derive(Debug, Clone)]
pub struct BrushStamp {
    pub name: String,
    pub mask: GrayscaleGrid,
}

impl BrushStamp {
    /// Генерация встроенных пресетов при запуске движка
    pub fn builtin_presets() -> Vec<Self> {
        vec![
            Self::build_preset("Smooth Circle", 64, |nx, ny| {
                let d = (nx * nx + ny * ny).sqrt();
                if d >= 1.0 { 0.0 } else { 0.5 * (1.0 + (d * std::f32::consts::PI).cos()) }
            }),
            Self::build_preset("Mountain Ridge", 64, |nx, ny| {
                let d = (nx * nx + ny * ny).sqrt();
                if d >= 1.0 {
                    return 0.0;
                }
                let falloff = 1.0 - d;
                let ridge = (1.0 - (nx * 1.4 + (ny * 2.5).sin() * 0.35).abs()).clamp(0.0, 1.0);
                ridge.powf(1.5) * falloff
            }),
            Self::build_preset("Volcano Crater", 64, |nx, ny| {
                let d = (nx * nx + ny * ny).sqrt();
                if d >= 1.0 {
                    return 0.0;
                }
                // Кольцевой вал на радиусе 0.55 и углубление в центре
                let rim = (-((d - 0.55) / 0.22).powi(2)).exp();
                let pit = -0.45 * (-((d) / 0.30).powi(2)).exp();
                (rim + pit).clamp(0.0, 1.0)
            }),
            Self::build_preset("Erosion Noise", 64, |nx, ny| {
                let d = (nx * nx + ny * ny).sqrt();
                if d >= 1.0 {
                    return 0.0;
                }
                let falloff = (1.0 - d).powf(1.2);
                let n1 = ((nx * 7.0).sin() * (ny * 7.0).cos() + 1.0) * 0.5;
                let n2 = ((nx * 15.0 + 1.3).cos() * (ny * 13.0 - 0.7).sin() + 1.0) * 0.5;
                (n1 * 0.65 + n2 * 0.35) * falloff
            }),

            Self::build_preset("Procedural Erosion", 128, |nx, ny| {
                let d2 = nx * nx + ny * ny;
                if d2 >= 1.0 {
                    return 0.0;
                }
                let d = d2.sqrt();

                // Базовая форма горы (плавный купол) и её аналитический градиент
                let base_h = 0.5 * (1.0 + (d * std::f32::consts::PI).cos());
                let d_base = if d > 1e-4 {
                    -0.5 * std::f32::consts::PI * (d * std::f32::consts::PI).sin() / d
                } else {
                    0.0
                };
                let mut gx = nx * d_base;
                let mut gy = ny * d_base;

                // Многооктавный фильтр эрозии по направлению склона (идея Clay John / Runevision)
                let mut erosion = 0.0;
                let mut amp = 0.28;
                let mut freq = 6.5;

                for octave in 0..4 {
                    let slope = (gx * gx + gy * gy).sqrt();
                    if slope > 1e-4 {
                        // Единичный вектор вдоль склона
                        let dir_x = gx / slope;
                        let dir_y = gy / slope;

                        // Поворачиваем координаты так, чтобы волны шли вдоль склона (перпендикулярно градиенту)
                        let phase_offset = octave as f32 * 1.7;
                        let u = (-nx * dir_y + ny * dir_x) * freq + phase_offset;
                        let v = (nx * dir_x + ny * dir_y) * (freq * 0.45);

                        // Лёгкая модуляция вдоль склона для разбиения прямых линий на ветви
                        let warp = (v * std::f32::consts::TAU).sin() * 0.35;
                        let angle = (u + warp) * std::f32::consts::TAU;

                        // Хребты (1.0) и овраги (0.0), сглаженные на пологих пиках (fade target)
                        let ridge = 0.5 * (1.0 + angle.cos());
                        let slope_mask = (slope * 1.6).clamp(0.0, 1.0).powf(0.7);
                        let faded_ridge = 1.0 - slope_mask * (1.0 - ridge);

                        erosion += (faded_ridge - 0.5) * amp;

                        // Обновляем градиент для следующей октавы, чтобы мелкие овраги ответвлялись от крупных
                        let d_ridge = -0.5 * angle.sin() * std::f32::consts::TAU * freq * amp * slope_mask;
                        gx += -dir_y * d_ridge;
                        gy += dir_x * d_ridge;
                    }

                    freq *= 2.05;
                    amp *= 0.52;
                }

                let falloff = (1.0 - d).powf(0.6);
                ((base_h + erosion * falloff) * falloff).clamp(0.0, 1.0)
            }),

            Self::build_preset("Canyon", 128, |nx, ny| {
                let d = (nx * nx + ny * ny).sqrt();
                if d >= 1.0 {
                    return 0.0;
                }

                // Извилистое русло каньона вдоль оси Y
                let meander = (ny * 3.2).sin() * 0.22 + (ny * 7.5 + 1.1).cos() * 0.07;
                let dist_to_channel = (nx - meander).abs();

                // Ширина русла слегка гуляет по длине каньона
                let channel_width = 0.22 + 0.05 * (ny * 4.5).cos();
                let wall_slope = 0.26;

                // Профиль разреза: 0.0 на дне русла -> 1.0 на плато по бокам
                let t = ((dist_to_channel - channel_width) / wall_slope).clamp(0.0, 1.0);
                // Плавная S-кривая для обрывистых стен
                let smooth_wall = t * t * (3.0 - 2.0 * t);

                // Слоистые террасы (ступеньки осадочных пород на стенах каньона)
                let terraces = (smooth_wall * 3.0 * std::f32::consts::PI).sin() * 0.045 * (1.0 - (2.0 * t - 1.0).powi(2));

                // Внешнее затухание кисти к нулю на краях круга
                let edge_falloff = 0.5 * (1.0 + (d * std::f32::consts::PI).cos());

                // Инвертируем (1.0 - ...), чтобы в центре было максимальное углубление (при вычитании высоты)
                // или подъем плато (если используете как аддитивный штамп)
                let canyon_cut = (1.0 - (smooth_wall + terraces).clamp(0.0, 1.0)) * edge_falloff;
                canyon_cut.clamp(0.0, 1.0)
            }),

            //  Столовая гора / Плато (Mesa / Plateau)
            Self::build_preset("Mesa Plateau", 128, |nx, ny| {
                let d = (nx * nx + ny * ny).sqrt();
                if d >= 1.0 {
                    return 0.0;
                }
                // Неровный контур плато вместо идеального круга
                let angle = ny.atan2(nx);
                let warp = 0.08 * (angle * 3.0).sin() + 0.04 * (angle * 7.0 + 1.2).cos();
                let r = (d + warp).clamp(0.0, 1.0);

                // Плоский верх до радиуса 0.45, затем крутой обрыв до 0.88
                let t = ((r - 0.45) / 0.43).clamp(0.0, 1.0);
                let base = 1.0 - t * t * (3.0 - 2.0 * t);
                // Лёгкая слоистость породы на склоне
                let strata = (base * 4.0 * std::f32::consts::PI).sin() * 0.03 * (1.0 - (2.0 * t - 1.0).powi(2));
                (base + strata).clamp(0.0, 1.0)
            }),
            // Острые скальные пики (Sharp Peaks / Crags)
            Self::build_preset("Sharp Peaks", 128, |nx, ny| {
                let d = (nx * nx + ny * ny).sqrt();
                if d >= 1.0 {
                    return 0.0;
                }
                let falloff = (1.0 - d).powf(1.4);
                let r1 = 1.0 - (nx * 3.5 + (ny * 2.2).sin() * 0.8).sin().abs();
                let r2 = 1.0 - (ny * 4.0 - (nx * 3.1).cos() * 0.7).sin().abs();
                let r3 = 1.0 - ((nx + ny) * 5.5).sin().abs();
                let crag = (r1 * r2).powf(0.8) * 0.75 + r3.powi(2) * 0.25;
                (crag * falloff).clamp(0.0, 1.0)
            }),
            //  Песчаные дюны / Ветровая рябь (Sand Dunes)
            Self::build_preset("Sand Dunes", 128, |nx, ny| {
                let d = (nx * nx + ny * ny).sqrt();
                if d >= 1.0 {
                    return 0.0;
                }
                let falloff = 0.5 * (1.0 + (d * std::f32::consts::PI).cos());
                let phase = nx * 4.5 + (ny * 2.5).sin() * 0.65;
                // Асимметричная волна (пилообразная со сглаживанием)
                let wave = phase - phase.floor();
                let dune = if wave < 0.75 {
                    wave / 0.75
                } else {
                    1.0 - (wave - 0.75) / 0.25
                };
                (dune.powf(1.3) * falloff).clamp(0.0, 1.0)
            }),
            // Террасы / Рисовые поля (Terraced Steps)
            Self::build_preset("Terraced Steps", 128, |nx, ny| {
                let d = (nx * nx + ny * ny).sqrt();
                if d >= 1.0 {
                    return 0.0;
                }
                let dome = 0.5 * (1.0 + (d * std::f32::consts::PI).cos());
                let steps = 5.0;
                let scaled = dome * steps;
                let floor_val = scaled.floor();
                let frac = scaled - floor_val;
                // Плавный переход на границе ступени, чтобы не было артефактов меша
                let smooth_frac = (frac * 3.0).clamp(0.0, 1.0);
                let smooth_step = smooth_frac * smooth_frac * (3.0 - 2.0 * smooth_frac);
                ((floor_val + smooth_step) / steps).clamp(0.0, 1.0)
            }),    
        ]
    }

    fn build_preset(name: &str, size: usize, f: impl Fn(f32, f32) -> f32) -> Self {
        let mut data = Vec::with_capacity(size * size);
        let half = (size - 1) as f32 * 0.5;
        for y in 0..size {
            for x in 0..size {
                let nx = (x as f32 - half) / half;
                let ny = (y as f32 - half) / half;
                data.push(f(nx, ny).clamp(0.0, 1.0));
            }
        }
        Self {
            name: name.to_string(),
            mask: GrayscaleGrid {
                width: size,
                height: size,
                data,
            },
        }
    }
}
