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
    /// Проверяет структуру и значения нормализованной сетки.
    pub fn validate(&self) -> Result<(), String> {
        if self.width < 2 || self.height < 2 {
            return Err("Размер GrayscaleGrid должен быть не меньше 2x2".into());
        }

        let expected_len = self.width
            .checked_mul(self.height)
            .ok_or("Переполнение размера GrayscaleGrid")?;

        if self.data.len() != expected_len {
            return Err("Количество элементов GrayscaleGrid не соответствует размерам".into());
        }

        if self.data.iter().any(|v| !v.is_finite() || !(0.0..=1.0).contains(v)) {
            return Err("GrayscaleGrid содержит значения вне диапазона 0.0..=1.0".into());
        }

        Ok(())
    }

    /// Загрузка 8-bit или 16-bit изображения в нормализованный массив 0.0..=1.0.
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

        let expected_len = width
            .checked_mul(height)
            .ok_or("Переполнение размера изображения")?;

        let luma16 = img.to_luma16();
        let raw = luma16.as_raw();

        if raw.len() != expected_len {
            return Err("Размер декодированного изображения некорректен".into());
        }

        let data: Vec<f32> = raw
            .iter()
            .map(|&v| v as f32 / 65535.0)
            .collect();

        let grid = Self {
            width,
            height,
            data,
        };

        grid.validate()?;
        Ok(grid)
    }

    /// Билинейная интерполяция по нормализованным координатам u, v в [0.0..=1.0].
    /// При некорректной сетке возвращает 0.0.
    pub fn sample_bilinear(&self, u: f32, v: f32) -> f32 {
        let Some(expected_len) = self.width.checked_mul(self.height) else {
            return 0.0;
        };

        if self.width < 2
            || self.height < 2
            || self.data.len() != expected_len
        {
            return 0.0;
        }

        let u = if u.is_finite() { u.clamp(0.0, 1.0) } else { 0.0 };
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };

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
