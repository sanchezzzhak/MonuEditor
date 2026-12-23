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
                // Извилистое русло вдоль оси Y (не затухает сверху и снизу)
                let meander = (ny * 2.8).sin() * 0.25 + (ny * 6.5 + 0.8).cos() * 0.08;
                let dist_to_channel = (nx - meander).abs();

                // Узкое плоское дно (0.14) и очень крутые стены (0.12)
                let bottom_half_width = 0.14 + 0.03 * (ny * 4.0).cos();
                let wall_width = 0.12;

                // 0.0 = на дне каньона, 1.0 = на верхнем плато
                let t = ((dist_to_channel - bottom_half_width) / wall_width).clamp(0.0, 1.0);
                // Жёсткий S-профиль для отвесных скал
                let wall = t * t * (3.0 - 2.0 * t);

                // Чёткая ступенька (терраса) посередине обрыва
                let terrace = (wall * 2.0 * std::f32::consts::PI).sin() * 0.08 * (1.0 - (2.0 * t - 1.0).powi(2));

                // Плавное затухание только на самых краях штампа (от 0.85 до 1.0), чтобы не было швов
                let edge_x = 1.0 - ((nx.abs() - 0.82) / 0.18).clamp(0.0, 1.0);
                let edge_y = 1.0 - ((ny.abs() - 0.82) / 0.18).clamp(0.0, 1.0);
                let soft_box = (edge_x * edge_y).powf(0.5);

                // Инвертируем: 1.0 = глубоко вырезаем дно, 0.0 = не трогаем плато вокруг
                let cut = (1.0 - (wall + terrace).clamp(0.0, 1.0)) * soft_box;
                cut.clamp(0.0, 1.0)
            }),

            //  Столовая гора / Плато (Mesa / Plateau)
            Self::build_preset("Mesa", 128, |nx, ny| {
                let angle = ny.atan2(nx);
                // Рваный многоугольный контур скалы
                let noise_r = 0.12 * (angle * 3.0).sin() + 0.07 * (angle * 5.0 + 1.4).cos() + 0.04 * (angle * 11.0).sin();
                let d = (nx * nx + ny * ny).sqrt() + noise_r;
                if d >= 0.95 {
                    return 0.0;
                }
                // До 0.55 — абсолютно плоский стол (1.0), с 0.55 до 0.90 — крутой обрыв
                let t = ((d - 0.55) / 0.35).clamp(0.0, 1.0);
                let cliff = 1.0 - t * t * (3.0 - 2.0 * t);
                // Две чёткие геологические полки на склоне
                let shelf = (cliff * 4.0 * std::f32::consts::PI).sin() * 0.06 * (1.0 - (2.0 * t - 1.0).powi(2));
                (cliff + shelf).clamp(0.0, 1.0)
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
                // Затухание только на самом краю (0.75..1.0), центр плоский
                let mask = 1.0 - ((d - 0.72) / 0.28).clamp(0.0, 1.0);
                let smooth_mask = mask * mask * (3.0 - 2.0 * mask);

                // Изогнутые гребни барханов
                let curve = (ny * 2.2).cos() * 0.45;
                let phase = (nx + curve) * 3.0;
                let f = phase - phase.floor();
                // Острый гребень на 0.8: пологий подъём (0..0.8), резкий обрыв (0.8..1.0)
                let dune = if f < 0.8 { f / 0.8 } else { (1.0 - f) / 0.2 };
                (dune.powf(1.5) * smooth_mask).clamp(0.0, 1.0)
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

            // Карстовый провал / Обвал (Sinkhole)
            Self::build_preset("Sinkhole", 128, |nx, ny| {
                let angle = ny.atan2(nx);
                let rim_noise = 0.08 * (angle * 4.0).sin() + 0.05 * (angle * 7.0 + 1.1).cos();
                let d = (nx * nx + ny * ny).sqrt() + rim_noise;
                if d >= 0.95 {
                    return 0.0;
                }
                // Резкий обрыв на радиусе 0.5..0.75 и плоское дно в центре
                let t = ((d - 0.45) / 0.30).clamp(0.0, 1.0);
                let pit = 1.0 - t * t * (3.0 - 2.0 * t);
                let rubble = ((nx * 18.0).sin() * (ny * 18.0).cos() * 0.04) * (1.0 - t);
                (pit + rubble).clamp(0.0, 1.0)
            }),

            // Ледниковый цирк / Подкова (Glacial Cirque)
            Self::build_preset("Glacial Cirque", 128, |nx, ny| {
                let d = (nx * nx + ny * ny).sqrt();
                if d >= 1.0 {
                    return 0.0;
                }
                // Подкова, открытая в сторону +Y
                let horseshoe = ((nx * 1.15).powi(2) + (ny + 0.15).powi(2)).sqrt();
                let ridge = (-((horseshoe - 0.58) / 0.22).powi(2)).exp();
                let opening = (1.0 - ((ny - 0.2) / 0.7).clamp(0.0, 1.0)).powf(1.3);
                let falloff = 1.0 - d.powi(3);
                (ridge * opening * falloff).clamp(0.0, 1.0)
            }),

            // Валуны / Каменная россыпь (Boulder Field)
            Self::build_preset("Boulder Field", 128, |nx, ny| {
                let d = (nx * nx + ny * ny).sqrt();
                if d >= 1.0 {
                    return 0.0;
                }
                let falloff = (1.0 - d).powf(0.8);
                let gx = nx * 4.5;
                let gy = ny * 4.5;
                let ix = gx.floor();
                let iy = gy.floor();
                let fx = gx - ix;
                let fy = gy - iy;
                let mut min_dist = 2.0f32;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let cx = ix + dx as f32;
                        let cy = iy + dy as f32;
                        let h1 = ((cx * 127.1 + cy * 311.7).sin() * 43758.545).fract();
                        let h2 = ((cx * 269.5 + cy * 183.3).sin() * 43758.545).fract();
                        let dist = ((fx - dx as f32 - h1).powi(2) + (fy - dy as f32 - h2).powi(2)).sqrt();
                        min_dist = min_dist.min(dist);
                    }
                }
                let rock = (1.0 - (min_dist / 0.55).clamp(0.0, 1.0)).powf(0.65);
                (rock * falloff).clamp(0.0, 1.0)
            }),

            // Тектонический разлом / Сдвиг (Fault Line)
            Self::build_preset("Fault Line", 128, |nx, ny| {
                let edge_x = 1.0 - ((nx.abs() - 0.80) / 0.20).clamp(0.0, 1.0);
                let edge_y = 1.0 - ((ny.abs() - 0.80) / 0.20).clamp(0.0, 1.0);
                let soft_box = (edge_x * edge_y).powf(0.6);

                let fault_x = (ny * 3.2).sin() * 0.14 + (ny * 8.5 + 0.6).cos() * 0.04;
                // Слева от линии разлома — высокое плато (1.0), справа — низменность (0.2)
                let t = ((nx - fault_x + 0.08) / 0.16).clamp(0.0, 1.0);
                let step = 1.0 - t * t * (3.0 - 2.0 * t);
                ((0.2 + 0.8 * step) * soft_box).clamp(0.0, 1.0)
            }),

            // Кольцевой атолл / Лагуна (Island Atoll)
            Self::build_preset("Island Atoll", 128, |nx, ny| {
                let angle = ny.atan2(nx);
                let warp = 0.09 * (angle * 3.0 + 0.5).sin() + 0.05 * (angle * 6.0).cos();
                let d = (nx * nx + ny * ny).sqrt() + warp;
                if d >= 0.98 {
                    return 0.0;
                }
                let ring = (-((d - 0.62) / 0.16).powi(2)).exp();
                // Небольшие проливы в кольце
                let channel = (0.75 + 0.25 * (angle * 2.0 + 0.8).cos()).clamp(0.35, 1.0);
                (ring * channel).clamp(0.0, 1.0)
            }),

            // Ударный лунный кратер с центральной горкой и лучами выброса (Lunar Crater)
            Self::build_preset("Lunar Crater", 128, |nx, ny| {
                let d2 = nx * nx + ny * ny;
                if d2 >= 1.0 {
                    return 0.0;
                }
                let d = d2.sqrt();
                let angle = ny.atan2(nx);

                // Лёгкая неровность вала
                let rim_wobble = 0.03 * (angle * 5.0).sin() + 0.02 * (angle * 11.0 + 0.7).cos();
                let r = (d + rim_wobble).max(0.0);

                // Базовый уровень грунта (0.35), чтобы чаша уходила ниже уровня земли, а вал — выше
                let base_level = 0.35;

                // Чаша кратера (внутри r < 0.52)
                let bowl_t = (r / 0.52).clamp(0.0, 1.0);
                let bowl = -0.35 * (1.0 - bowl_t * bowl_t);

                // Острый кольцевой вал на радиусе ~0.55 с пологим внешним склоном
                let rim = 0.62 * (-((r - 0.55) / 0.11).powi(2)).exp();

                // Центральная горка на дне (r < 0.16)
                let central_peak = 0.22 * (-((r / 0.11).powi(2))).exp();

                // Радиальные лучи выброса породы за пределами вала (r > 0.55)
                let rays = if r > 0.52 {
                    let ray_pattern = (0.5 + 0.5 * (angle * 14.0 + (r * 6.0).sin() * 0.4).cos()).powf(3.0);
                    let ray_fade = ((r - 0.52) / 0.15).clamp(0.0, 1.0) * (1.0 - ((r - 0.55) / 0.45).clamp(0.0, 1.0));
                    0.10 * ray_pattern * ray_fade
                } else {
                    0.0
                };

                // Плавное сведение к 0 на самой границе кисти (0.8..1.0)
                let edge = 1.0 - ((d - 0.78) / 0.22).clamp(0.0, 1.0);
                let smooth_edge = edge * edge * (3.0 - 2.0 * edge);

                ((base_level + bowl + rim + central_peak + rays) * smooth_edge).clamp(0.0, 1.0)
            }),

            // Широкий ступенчатый каньон (Grand Canyon)
            Self::build_preset("Grand Canyon", 128, |nx, ny| {
                let meander = (ny * 2.1).sin() * 0.16 + (ny * 5.2 + 0.4).cos() * 0.05;
                let dist = (nx - meander).abs();

                let bottom_w = 0.24 + 0.04 * (ny * 3.5).sin();
                let wall_w = 0.34;
                let t = ((dist - bottom_w) / wall_w).clamp(0.0, 1.0);

                // 3 выраженные геологические ступени на склонах
                let steps = 3.0;
                let scaled = t * steps;
                let floor_v = scaled.floor();
                let frac = scaled - floor_v;
                let smooth_frac = (frac * 2.5).clamp(0.0, 1.0);
                let terraced = (floor_v + smooth_frac * smooth_frac * (3.0 - 2.0 * smooth_frac)) / steps;

                let edge_x = 1.0 - ((nx.abs() - 0.85) / 0.15).clamp(0.0, 1.0);
                let edge_y = 1.0 - ((ny.abs() - 0.85) / 0.15).clamp(0.0, 1.0);
                let soft_box = (edge_x * edge_y).powf(0.5);

                ((1.0 - terraced) * soft_box).clamp(0.0, 1.0)
            }),

            // Узкий щелевой каньон (Slot Canyon)
            Self::build_preset("Slot Canyon", 128, |nx, ny| {
                let meander = (ny * 4.5).sin() * 0.22 + (ny * 9.0 + 1.2).cos() * 0.07;
                let dist = (nx - meander).abs();

                // Очень узкое дно (0.04) и отвесные стены (0.07)
                let t = ((dist - 0.04) / 0.07).clamp(0.0, 1.0);
                let wall = t * t * (3.0 - 2.0 * t);

                let edge_x = 1.0 - ((nx.abs() - 0.82) / 0.18).clamp(0.0, 1.0);
                let edge_y = 1.0 - ((ny.abs() - 0.85) / 0.15).clamp(0.0, 1.0);
                let soft_box = (edge_x * edge_y).powf(0.5);

                ((1.0 - wall) * soft_box).clamp(0.0, 1.0)
            }),

            // Y-образное разветвление каньона (Canyon Fork)
            Self::build_preset("Canyon Fork", 128, |nx, ny| {
                // Основное русло снизу (ny < 0) раздваивается на два рукава при ny > 0
                let branch_offset = if ny > -0.1 {
                    ((ny + 0.1) * 0.55).clamp(0.0, 0.55)
                } else {
                    0.0
                };
                let wiggle = (ny * 4.0).sin() * 0.06;
                let d_left = (nx + branch_offset - wiggle).abs();
                let d_right = (nx - branch_offset - wiggle).abs();
                let dist = d_left.min(d_right);

                let t = ((dist - 0.10) / 0.13).clamp(0.0, 1.0);
                let wall = t * t * (3.0 - 2.0 * t);

                let edge_x = 1.0 - ((nx.abs() - 0.84) / 0.16).clamp(0.0, 1.0);
                let edge_y = 1.0 - ((ny.abs() - 0.84) / 0.16).clamp(0.0, 1.0);
                let soft_box = (edge_x * edge_y).powf(0.5);

                ((1.0 - wall) * soft_box).clamp(0.0, 1.0)
            }),

            // Речное ущелье с поймой и руслом (River Gorge)
            Self::build_preset("River Gorge", 128, |nx, ny| {
                let meander = (ny * 2.5).sin() * 0.18;
                let dist = (nx - meander).abs();

                // Глубокое русло по центру + широкая пологая пойма + внешние склоны
                let channel = (1.0 - ((dist - 0.08) / 0.08).clamp(0.0, 1.0)).powi(2) * 0.45;
                let valley = (1.0 - ((dist - 0.32) / 0.30).clamp(0.0, 1.0)).powf(1.5) * 0.55;

                let edge_x = 1.0 - ((nx.abs() - 0.85) / 0.15).clamp(0.0, 1.0);
                let edge_y = 1.0 - ((ny.abs() - 0.85) / 0.15).clamp(0.0, 1.0);
                let soft_box = (edge_x * edge_y).powf(0.5);

                ((channel + valley) * soft_box).clamp(0.0, 1.0)
            }),
            // Скальные останцы / Долина Монументов (Monument Buttes)
            Self::build_preset("Monument Buttes", 128, |nx, ny| {
                let d = (nx * nx + ny * ny).sqrt();
                if d >= 1.0 {
                    return 0.0;
                }
                // Три башни разного размера и высоты
                let towers = [
                    (-0.32f32, -0.18f32, 0.24f32, 1.00f32),
                    (0.30, -0.22, 0.19, 0.85),
                    (0.05, 0.32, 0.26, 0.92),
                ];
                let mut h = 0.0f32;
                for (tx, ty, rad, height) in towers {
                    let ang = (ny - ty).atan2(nx - tx);
                    let warp = 0.04 * (ang * 4.0).sin() + 0.025 * (ang * 7.0).cos();
                    let dist = ((nx - tx).powi(2) + (ny - ty).powi(2)).sqrt() + warp;
                    // Пологая осыпь у подножия + резкий обрыв + плоская вершина
                    let scree = (1.0 - (dist / (rad * 1.65)).clamp(0.0, 1.0)).powf(2.0) * 0.28;
                    let t = ((dist - rad * 0.65) / (rad * 0.35)).clamp(0.0, 1.0);
                    let mesa = (1.0 - t * t * (3.0 - 2.0 * t)) * 0.72;
                    h = h.max((scree + mesa) * height);
                }
                let edge = 1.0 - ((d - 0.82) / 0.18).clamp(0.0, 1.0);
                (h * edge).clamp(0.0, 1.0)
            }),

            // Веерная дельта / Конус выноса (Alluvial Fan)
            Self::build_preset("Alluvial Fan", 128, |nx, ny| {
                // Узкое горлышко при ny = -0.8, расширяется веером к ny = +0.8
                let progress = ((ny + 0.85) / 1.7).clamp(0.0, 1.0);
                let fan_half_width = 0.12 + progress * 0.72;
                if nx.abs() > fan_half_width || ny.abs() > 0.92 {
                    return 0.0;
                }
                let norm_x = nx / fan_half_width.max(0.01);
                let fan_profile = (1.0 - norm_x.powi(2)).max(0.0).powf(0.8);
                // Расходящиеся рукава русел внутри веера
                let streams = (0.5 + 0.5 * (norm_x * 14.0 + (progress * 5.0).sin() * 1.2).cos()).powf(1.5);
                let length_fade = (progress * 4.0).clamp(0.0, 1.0) * (1.0 - ((progress - 0.72) / 0.28).clamp(0.0, 1.0));
                (fan_profile * (0.65 + 0.35 * streams) * length_fade).clamp(0.0, 1.0)
            }),

            // Древний земляной вал и ров (Ancient Rampart)
            Self::build_preset("Ancient Rampart", 128, |nx, ny| {
                let d = (nx * nx + ny * ny).sqrt();
                if d >= 1.0 {
                    return 0.0;
                }
                let angle = ny.atan2(nx);
                let erosion = 0.82 + 0.18 * (angle * 3.0 + 0.4).sin() * (angle * 7.0).cos();
                // Пролом (вход) в валу с одной стороны
                let gate = 1.0 - 0.65 * (-((angle).powi(2)) / 0.12).exp();

                let base = 0.30;
                let ditch = -0.25 * (-((d - 0.66) / 0.08).powi(2)).exp();
                let wall = 0.65 * (-((d - 0.50) / 0.09).powi(2)).exp() * erosion * gate;

                let edge = 1.0 - ((d - 0.80) / 0.20).clamp(0.0, 1.0);
                let smooth_edge = edge * edge * (3.0 - 2.0 * edge);
                ((base + ditch + wall) * smooth_edge).clamp(0.0, 1.0)
            }),

            // Бэдленды / Острые глинистые хребты (Badlands)
            Self::build_preset("Badlands", 128, |nx, ny| {
                let d = (nx * nx + ny * ny).sqrt();
                if d >= 1.0 {
                    return 0.0;
                }
                let falloff = (1.0 - d).powf(0.9);
                let w1 = (nx * 4.2 + (ny * 3.1).sin() * 0.65).sin().abs();
                let w2 = (ny * 4.8 - (nx * 3.7).cos() * 0.60).sin().abs();
                let w3 = ((nx - ny) * 6.5 + (nx * 5.0).sin() * 0.4).cos().abs();
                // Острые гребни (1 - abs(sin)) перемножаются для создания лабиринта промоин
                let ridges = (1.0 - w1).powf(0.7) * 0.5 + (1.0 - w2).powf(0.7) * 0.35 + (1.0 - w3) * 0.15;
                (ridges * falloff).clamp(0.0, 1.0)
            }),

            // Квадратный котлован с пологим въездом с одной стороны (Square Pit)
            Self::build_preset("Square Pit", 128, |nx, ny| {
                // По бокам (±X) и сзади (-Y) — крутой откос (ширина стенки 0.14)
                let side_d = nx.abs().max((-ny).max(0.0));
                if side_d >= 0.88 {
                    return 0.0;
                }
                let side_t = ((side_d - 0.72) / 0.14).clamp(0.0, 1.0);
                let side_wall = 1.0 - side_t * side_t * (3.0 - 2.0 * side_t);

                // Со стороны +Y (въезд/пандус) — плавный длинный наклон от 0.25 до 0.90
                let ramp = if ny > 0.25 {
                    let ramp_t = ((ny - 0.25) / 0.65).clamp(0.0, 1.0);
                    1.0 - ramp_t * ramp_t * (3.0 - 2.0 * ramp_t)
                } else {
                    1.0
                };

                (side_wall * ramp).clamp(0.0, 1.0)
            }),
            // Котловина озера Байкал (Baikal Basin)
            Self::build_preset("Baikal Basin", 128, |nx, ny| {
                if ny.abs() >= 0.92 {
                    return 0.0;
                }
                // Характерный серповидный изгиб Байкала по оси Y
                let spine_x = 0.22 * ny * ny - 0.08 + 0.04 * (ny * 3.5).sin();

                // Сужение на северном и южном концах
                let len_profile = (1.0 - (ny / 0.90).powi(2)).max(0.0).powf(0.45);
                let half_width = 0.24 * len_profile;
                if half_width <= 0.005 {
                    return 0.0;
                }

                let dx = nx - spine_x;

                // Асимметрия берегов: западный (dx < 0) — крутой обрыв, восточный (dx > 0) — пологий
                let norm_d = if dx < 0.0 {
                    (-dx) / (half_width * 0.72)
                } else {
                    dx / (half_width * 1.28)
                };

                if norm_d >= 1.15 {
                    return 0.0;
                }

                // Глубокая плоская котловина (до 0.55) и крутой подводный уступ
                let t = ((norm_d - 0.52) / 0.55).clamp(0.0, 1.0);
                let basin = 1.0 - t * t * (3.0 - 2.0 * t);

                // Остров Ольхон у западного берега в средней части (ny ~ -0.05..0.18)
                let olkhon_dx = (dx + half_width * 0.28) / 0.045;
                let olkhon_dy = (ny - 0.06) / 0.14;
                let olkhon_d = (olkhon_dx * olkhon_dx + olkhon_dy * olkhon_dy).sqrt();
                let olkhon = if olkhon_d < 1.0 {
                    0.55 * (1.0 - olkhon_d * olkhon_d)
                } else {
                    0.0
                };

                ((basin - olkhon).max(0.0) * len_profile.powf(0.3)).clamp(0.0, 1.0)
            }),

            // Мягкие волнистые холмы с органичными хребтами (Rolling Hills)
            Self::build_preset("Rolling Hills", 128, |nx, ny| {
                let d2 = nx * nx + ny * ny;
                if d2 >= 1.0 {
                    return 0.0;
                }
                let d = d2.sqrt();

                // Плавное радиальное затухание от центра к краям
                let falloff = (1.0 - d * d).powf(1.8);

                // Несколько смещённых округлых возвышенностей + мягкое искривление координат (domain warp)
                let wx = nx + 0.18 * (ny * 2.6 + 0.4).sin() + 0.08 * (nx * 4.5).cos();
                let wy = ny + 0.18 * (nx * 2.4 - 0.7).cos() + 0.08 * (ny * 4.8).sin();

                let hill_a = (-(((wx + 0.22) * 1.65).powi(2) + ((wy + 0.15) * 1.85).powi(2))).exp();
                let hill_b = 0.82 * (-(((wx - 0.26) * 1.9).powi(2) + ((wy - 0.18) * 1.7).powi(2))).exp();
                let hill_c = 0.65 * (-(((wx - 0.05) * 2.1).powi(2) + ((wy + 0.32) * 2.2).powi(2))).exp();

                // Лёгкая складчатость склонов (FBM-волны)
                let detail = 0.12 * (wx * 5.5 + wy * 3.2).sin() * (wy * 5.0 - wx * 2.8).cos()
                + 0.05 * (wx * 11.0 - wy * 9.5).cos();

                let h = (hill_a + hill_b + hill_c) * 0.75 + detail * falloff;
                (h * falloff).clamp(0.0, 1.0)
            }),

            // Разветвлённый горный массив как на Stamp 001 (Dendritic Mountain)
            Self::build_preset("Dendritic Mountain", 128, |nx, ny| {
                let d2 = nx * nx + ny * ny;
                if d2 >= 1.0 {
                    return 0.0;
                }
                let d = d2.sqrt();

                // Два главных смещённых центра масс (правый-верхний пик и левый-нижний дуговой хребет)
                let peak1 = (-(((nx - 0.16) * 2.2).powi(2) + ((ny + 0.14) * 2.0).powi(2))).exp();
                let peak2 = 0.88 * (-(((nx + 0.18) * 2.1).powi(2) + ((ny - 0.16) * 2.3).powi(2))).exp();
                let saddle = 0.55 * (-((nx * 2.4).powi(2) + (ny * 2.4).powi(2))).exp();
                let macro_shape = (peak1.max(peak2) + saddle * 0.35).min(1.15);

                // Ridged Multifractal FBM (6 октав) для острых ветвящихся отрогов
                let mut ridge_sum = 0.0f32;
                let mut amp = 0.55f32;
                let mut weight = 1.0f32;
                let mut px = nx * 2.4 + 1.3;
                let mut py = ny * 2.4 - 0.8;

                for _ in 0..6 {
                    // Псевдослучайный градиентный/тригонометрический шум с вращением октав
                    let n1 = (px * 1.7 + (py * 1.3).sin() * 1.4).sin();
                    let n2 = (py * 1.9 - (px * 1.5).cos() * 1.4).cos();
                    let raw = (n1 + n2) * 0.5;

                    // Инвертированный модуль даёт острый гребень (1.0 на линии нуля)
                    let mut signal = 1.0 - raw.abs();
                    signal = signal * signal * weight;
                    weight = (signal * 1.8).clamp(0.0, 1.0);

                    ridge_sum += signal * amp;

                    // Поворот на ~37° + удвоение частоты для ветвления отрогов
                    let next_x = (px * 0.798 - py * 0.602) * 2.05 + 0.43;
                    let next_y = (px * 0.602 + py * 0.798) * 2.05 - 0.29;
                    px = next_x;
                    py = next_y;
                    amp *= 0.50;
                }

                // Мягкое радиальное затухание к краям, чтобы штамп растворялся без границ
                let edge = (1.0 - d).powf(1.65);
                let combined = macro_shape * (0.42 + 0.68 * ridge_sum) * edge;
                combined.clamp(0.0, 1.0)
            }),
            
            // Обширное плато с разломом и эродированными обрывами (Fractured Plateau)
            Self::build_preset("Fractured Plateau", 128, |nx, ny| {
                let d2 = nx * nx + ny * ny;
                if d2 >= 1.0 {
                    return 0.0;
                }
                let d = d2.sqrt();

                // Многооктавный FBM для рваной береговой / обрывной линии и микрорельефа
                let mut fbm = 0.0f32;
                let mut amp = 0.5f32;
                let mut px = nx * 3.4 - 0.5;
                let mut py = ny * 3.4 + 0.9;
                for _ in 0..5 {
                    let n = (px * 1.65 + (py * 1.35).sin() * 1.35).sin()
                    * (py * 1.75 - (px * 1.45).cos() * 1.35).cos();
                    fbm += n * amp;
                    let rx = (px * 0.80 - py * 0.60) * 2.08 + 0.37;
                    let ry = (px * 0.60 + py * 0.80) * 2.08 - 0.51;
                    px = rx;
                    py = ry;
                    amp *= 0.5;
                }

                // 1. Основной контур плато (широкое по X, вытянутое, с рваным обрывом)
                let plateau_dist = ((nx * 1.12).powi(2) + (ny * 1.42).powi(2)).sqrt() + fbm * 0.24;
                let cliff_t = ((plateau_dist - 0.54) / 0.14).clamp(0.0, 1.0);
                let plateau_mask = 1.0 - cliff_t * cliff_t * (3.0 - 2.0 * cliff_t);

                // 2. Узкий разлом / ущелье, делящее плато на левую (меньшую) и правую части
                let fault_line = nx + 0.24 - (ny * 2.8).sin() * 0.10 + fbm * 0.06;
                let fault_t = (fault_line.abs() / 0.075).clamp(0.0, 1.0);
                let fault_cut = fault_t * fault_t * (3.0 - 2.0 * fault_t);

                // 3. Складки и осыпи у подножия обрывов + ровный верх плато
                let lowland = 0.18 + (1.0 - fbm.abs()).powf(2.0) * 0.14 * (1.0 - plateau_mask);
                let highland = (0.58 + fbm * 0.08) * fault_cut + 0.18 * (1.0 - fault_cut);
                let terrain = lowland * (1.0 - plateau_mask) + highland * plateau_mask;

                // Плавное затухание только на самой внешней границе круга кисти
                let edge = 1.0 - ((d - 0.82) / 0.18).clamp(0.0, 1.0);
                let smooth_edge = edge * edge * (3.0 - 2.0 * edge);

                (terrain * smooth_edge).clamp(0.0, 1.0)
            }),

            // Двухъярусный горный уступ с плато и высокой вершиной (Stepped Massif)
            Self::build_preset("Stepped Massif", 128, |nx, ny| {
                let d2 = nx * nx + ny * ny;
                if d2 >= 1.0 {
                    return 0.0;
                }

                // Многооктавный FBM-шум для рваного, естественно эродированного контура
                let mut fbm = 0.0f32;
                let mut amp = 0.5f32;
                let mut px = nx * 3.1 + 0.7;
                let mut py = ny * 3.1 - 1.2;
                for _ in 0..5 {
                    let n = (px * 1.6 + (py * 1.4).sin() * 1.3).sin()
                    * (py * 1.8 - (px * 1.5).cos() * 1.3).cos();
                    fbm += n * amp;
                    let rx = (px * 0.80 - py * 0.60) * 2.05 + 0.31;
                    let ry = (px * 0.60 + py * 0.80) * 2.05 - 0.47;
                    px = rx;
                    py = ry;
                    amp *= 0.5;
                }

                // 1. Нижний широкий ярус — вытянутое по диагонали плато (юго-запад -> северо-восток)
                let u_diag = (nx + ny) * 0.707;
                let v_diag = (nx - ny) * 0.707;
                let base_dist = ((v_diag * 1.35).powi(2) + (u_diag * 0.88).powi(2)).sqrt() + fbm * 0.22;
                let lower_t = ((base_dist - 0.46) / 0.26).clamp(0.0, 1.0);
                let lower_terrace = (1.0 - lower_t * lower_t * (3.0 - 2.0 * lower_t)) * 0.56;

                // 2. Верхний ярус — яркая скальная вершина в правой-верхней части
                let summit_dist = (((nx - 0.16) * 2.1).powi(2) + ((ny + 0.22) * 2.1).powi(2)).sqrt()
                + fbm * 0.20;
                let upper_t = ((summit_dist - 0.12) / 0.36).clamp(0.0, 1.0);
                let upper_peak = (1.0 - upper_t * upper_t * (3.0 - 2.0 * upper_t)) * 0.46;

                // Мелкие скальные гребни на верхней вершине
                let crest = (1.0 - fbm.abs()).powf(1.5) * upper_peak * 0.35;

                // Мягкое затухание у границы круга кисти
                let edge = 1.0 - ((d2.sqrt() - 0.80) / 0.20).clamp(0.0, 1.0);
                let smooth_edge = edge * edge * (3.0 - 2.0 * edge);

                ((lower_terrace + upper_peak + crest) * smooth_edge).clamp(0.0, 1.0)
            }),

            // Асимметричный эродированный хребет с пологим шлейфом (Eroded Escarpment)
            Self::build_preset("Eroded Escarpment", 128, |nx, ny| {
                // Мягкая прямоугольная маска (как на картинке, без обрезки по кругу)
                let box_x = 1.0 - ((nx.abs() - 0.56) / 0.24).clamp(0.0, 1.0);
                let box_y = 1.0 - ((ny.abs() - 0.56) / 0.24).clamp(0.0, 1.0);
                let soft_box = (box_x * box_x * (3.0 - 2.0 * box_x))
                * (box_y * box_y * (3.0 - 2.0 * box_y));
                if soft_box <= 0.001 {
                    return 0.0;
                }

                // Высокочастотный эрозионный шум для радиальных промоин по краям хребта
                let mut ridge_noise = 0.0f32;
                let mut amp = 0.5f32;
                let mut px = nx * 4.2 + 0.6;
                let mut py = ny * 4.2 - 0.4;
                for _ in 0..5 {
                    let n = (px * 1.8 + (py * 1.5).sin() * 1.4).sin()
                    * (py * 1.7 - (px * 1.6).cos() * 1.4).cos();
                    ridge_noise += (1.0 - n.abs()) * amp;
                    let rx = (px * 0.80 - py * 0.60) * 2.1 + 0.41;
                    let ry = (px * 0.60 + py * 0.80) * 2.1 - 0.33;
                    px = rx;
                    py = ry;
                    amp *= 0.52;
                }

                // 1. Главный вертикальный хребет слева (nx ≈ -0.16)
                let spine_x = nx + 0.16 - (ny * 2.5).sin() * 0.04;
                let main_ridge = (-((spine_x * 4.2).powi(2) + (ny * 1.75).powi(2))).exp();
                let main_cliff = (main_ridge * 1.45 - (1.0 - ridge_noise) * 0.28).clamp(0.0, 1.0);

                // 2. Пологий широкий шлейф/плато в правую сторону (nx > -0.1)
                let apron_t = ((nx + 0.20) / 0.80).clamp(0.0, 1.0);
                let apron_falloff = 1.0 - ((nx - 0.35) / 0.45).clamp(0.0, 1.0);
                let apron = (0.48 * apron_t.powf(0.4) * apron_falloff)
                * (0.75 + 0.35 * ridge_noise);

                let height = main_cliff.max(apron);
                (height * soft_box).clamp(0.0, 1.0)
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
