use std::collections::{HashMap, HashSet};
use bevy::prelude::Resource;
use super::graph::{
    PaintBlendMode,
    PaintStroke,
    PaintStrokePoint,
};

const PAINT_MASK_MAGIC: &[u8; 4] = b"MNPM";
const PAINT_MASK_FORMAT_VERSION: u16 = 1;
const PAINT_MASK_HEADER_SIZE: usize = 14;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaintMaskError {
    ZeroDimensions,
    InvalidPixelDataLength {
        expected: usize,
        actual: usize,
    },
    InvalidStroke,
    InvalidFileHeader,
    UnsupportedFileVersion(u16),
    InvalidFileLength {
        expected: usize,
        actual: usize,
    },
}

impl std::fmt::Display for PaintMaskError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidFileHeader => {
                write!(f, "Invalid paint mask file header")
            }
            Self::UnsupportedFileVersion(version) => {
                write!(f, "Unsupported paint mask version: {version}")
            }
            Self::InvalidFileLength { expected, actual } => {
                write!(
                    f,
                    "Invalid paint mask file length: expected {expected}, got {actual}"
                )
            }
            Self::ZeroDimensions => {
                write!(f, "Paint mask dimensions must be greater than zero")
            }
            Self::InvalidPixelDataLength { expected, actual } => {
                write!(
                    f,
                    "Invalid pixel data length: expected {expected}, got {actual}"
                )
            }
            Self::InvalidStroke => {
                write!(f, "Paint stroke contains invalid data")
            }
        }
    }
}

impl std::error::Error for PaintMaskError {}

/// Grayscale-маска для ручной покраски слоёв.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaintMask {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl PaintMask {
    pub fn new(
        width: u32,
        height: u32,
        fill: u8,
    ) -> Result<Self, PaintMaskError> {
        if width == 0 || height == 0 {
            return Err(PaintMaskError::ZeroDimensions);
        }

        let len = (width as usize)
            .checked_mul(height as usize)
            .ok_or(PaintMaskError::ZeroDimensions)?;

        Ok(Self {
            width,
            height,
            pixels: vec![fill; len],
        })
    }

    pub fn from_pixels(
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    ) -> Result<Self, PaintMaskError> {
        if width == 0 || height == 0 {
            return Err(PaintMaskError::ZeroDimensions);
        }

        let expected = (width as usize)
            .checked_mul(height as usize)
            .ok_or(PaintMaskError::ZeroDimensions)?;

        if pixels.len() != expected {
            return Err(PaintMaskError::InvalidPixelDataLength {
                expected,
                actual: pixels.len(),
            });
        }

        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    pub fn get_pixel(&self, x: u32, y: u32) -> Option<u8> {
        if x >= self.width || y >= self.height {
            return None;
        }

        Some(self.pixels[(y * self.width + x) as usize])
    }

    pub fn set_pixel(&mut self, x: u32, y: u32, value: u8) -> bool {
        if x >= self.width || y >= self.height {
            return false;
        }

        let index = (y * self.width + x) as usize;
        self.pixels[index] = value;
        true
    }

    /// Применяет один законченный мазок к маске.
    pub fn apply_stroke(
        &mut self,
        stroke: &PaintStroke,
    ) -> Result<(), PaintMaskError> {
        if !stroke.is_valid() {
            return Err(PaintMaskError::InvalidStroke);
        }

        let first = stroke.points[0];
        self.apply_stamp(first, stroke);

        if stroke.points.len() == 1 {
            return Ok(());
        }

        let spacing_px =
            (stroke.settings.radius
             * self.width.min(self.height) as f32
             * stroke.settings.spacing)
            .max(0.5);

        for pair in stroke.points.windows(2) {
            let from = pair[0];
            let to = pair[1];

            let from_x = from.uv[0] * (self.width - 1) as f32;
            let from_y = from.uv[1] * (self.height - 1) as f32;

            let to_x = to.uv[0] * (self.width - 1) as f32;
            let to_y = to.uv[1] * (self.height - 1) as f32;

            let dx = to_x - from_x;
            let dy = to_y - from_y;
            let distance = (dx * dx + dy * dy).sqrt();

            let steps = (distance / spacing_px).ceil().max(1.0) as usize;

            for step in 1..=steps {
                let t = step as f32 / steps as f32;

                let point = PaintStrokePoint {
                    uv: [
                        from.uv[0] + (to.uv[0] - from.uv[0]) * t,
                        from.uv[1] + (to.uv[1] - from.uv[1]) * t,
                    ],
                    pressure: from.pressure
                    + (to.pressure - from.pressure) * t,
                };

                self.apply_stamp(point, stroke);
            }
        }

        Ok(())
    }

    fn apply_stamp(
        &mut self,
        point: PaintStrokePoint,
        stroke: &PaintStroke,
    ) {
        let width = self.width as f32;
        let height = self.height as f32;

        let center_x = point.uv[0] * (width - 1.0);
        let center_y = point.uv[1] * (height - 1.0);

        let radius =
            stroke.settings.radius * self.width.min(self.height) as f32;

        let inner_radius = radius * stroke.settings.hardness;

        let min_x = (center_x - radius).floor().max(0.0) as u32;
        let max_x = (center_x + radius)
            .ceil()
            .min(width - 1.0) as u32;

        let min_y = (center_y - radius).floor().max(0.0) as u32;
        let max_y = (center_y + radius)
            .ceil()
            .min(height - 1.0) as u32;

        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let dx = x as f32 - center_x;
                let dy = y as f32 - center_y;
                let distance = (dx * dx + dy * dy).sqrt();

                if distance > radius {
                    continue;
                }

                let edge = if distance <= inner_radius {
                    1.0
                } else {
                    let fade_width = radius - inner_radius;

                    if fade_width <= f32::EPSILON {
                        0.0
                    } else {
                        1.0 - (distance - inner_radius) / fade_width
                    }
                };

                let coverage = edge
                    * point.pressure
                    * stroke.settings.opacity
                    * stroke.settings.flow;

                if coverage <= 0.0 {
                    continue;
                }

                let index = (y * self.width + x) as usize;
                let old = self.pixels[index] as f32;

                let amount = coverage.clamp(0.0, 1.0);

                let result = match stroke.settings.mode {
                    PaintBlendMode::Add => {
                        old + 255.0 * amount
                    }
                    PaintBlendMode::Subtract => {
                        old - 255.0 * amount
                    }
                    PaintBlendMode::Replace => {
                        old + (255.0 - old) * amount
                    }
                };

                self.pixels[index] =
                    result.round().clamp(0.0, 255.0) as u8;
            }
        }
    }


    /// Кодирует маску в бинарный формат MNPM.
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(
            PAINT_MASK_HEADER_SIZE + self.pixels.len()
        );

        bytes.extend_from_slice(PAINT_MASK_MAGIC);
        bytes.extend_from_slice(&PAINT_MASK_FORMAT_VERSION.to_le_bytes());
        bytes.extend_from_slice(&self.width.to_le_bytes());
        bytes.extend_from_slice(&self.height.to_le_bytes());
        bytes.extend_from_slice(&self.pixels);

        bytes
    }

    /// Загружает маску из бинарного формата MNPM.
    pub fn decode(bytes: &[u8]) -> Result<Self, PaintMaskError> {
        if bytes.len() < PAINT_MASK_HEADER_SIZE {
            return Err(PaintMaskError::InvalidFileHeader);
        }

        if &bytes[0..4] != PAINT_MASK_MAGIC {
            return Err(PaintMaskError::InvalidFileHeader);
        }

        let version = u16::from_le_bytes([bytes[4], bytes[5]]);

        if version != PAINT_MASK_FORMAT_VERSION {
            return Err(PaintMaskError::UnsupportedFileVersion(version));
        }

        let width = u32::from_le_bytes(
            bytes[6..10].try_into().unwrap()
        );

        let height = u32::from_le_bytes(
            bytes[10..14].try_into().unwrap()
        );

        let expected_pixels = (width as usize)
            .checked_mul(height as usize)
            .ok_or(PaintMaskError::ZeroDimensions)?;

        let actual_pixels = bytes.len() - PAINT_MASK_HEADER_SIZE;

        if actual_pixels != expected_pixels {
            return Err(PaintMaskError::InvalidFileLength {
                expected: PAINT_MASK_HEADER_SIZE + expected_pixels,
                actual: bytes.len(),
            });
        }

        Self::from_pixels(
            width,
            height,
            bytes[PAINT_MASK_HEADER_SIZE..].to_vec(),
        )
    }


}

/// Идентификатор Paint Mask внутри проекта.
pub type PaintMaskId = String;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaintMaskLibraryError {
    EmptyName,
    DuplicateName(String),
    MissingAsset(String),
    InvalidMask(PaintMaskError),
}

impl std::fmt::Display for PaintMaskLibraryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyName => write!(f, "Paint Mask name cannot be empty"),
            Self::DuplicateName(name) => {
                write!(f, "Paint Mask '{}' is already registered", name)
            }
            Self::MissingAsset(name) => {
                write!(f, "Paint Mask '{}' was not found", name)
            }
            Self::InvalidMask(error) => write!(f, "Invalid Paint Mask: {}", error),
        }
    }
}

impl std::error::Error for PaintMaskLibraryError {}

/// Библиотека Paint Mask.
///
/// Хранит маски по идентификаторам и отслеживает изменённые ассеты.
#[derive(Resource, Debug, Clone, Default)]
pub struct PaintMaskLibrary {
    masks: HashMap<PaintMaskId, PaintMask>,
    dirty: HashSet<PaintMaskId>,
}

impl PaintMaskLibrary {
    /// Создаёт новую маску и регистрирует её.
    pub fn create(
        &mut self,
        id: impl Into<String>,
        width: u32,
        height: u32,
        fill: u8,
    ) -> Result<&PaintMask, PaintMaskLibraryError> {
        let id = id.into();

        if id.trim().is_empty() {
            return Err(PaintMaskLibraryError::EmptyName);
        }

        if self.masks.contains_key(&id) {
            return Err(PaintMaskLibraryError::DuplicateName(id));
        }

        let mask = PaintMask::new(width, height, fill)
            .map_err(PaintMaskLibraryError::InvalidMask)?;

        self.masks.insert(id.clone(), mask);
        self.dirty.insert(id.clone());

        Ok(&self.masks[&id])
    }

    /// Регистрирует маску, загруженную с диска.
    /// Загруженный ассет изначально считается чистым.
    pub fn register_loaded(
        &mut self,
        id: impl Into<String>,
        mask: PaintMask,
    ) -> Result<(), PaintMaskLibraryError> {
        let id = id.into();

        if id.trim().is_empty() {
            return Err(PaintMaskLibraryError::EmptyName);
        }

        if self.masks.contains_key(&id) {
            return Err(PaintMaskLibraryError::DuplicateName(id));
        }

        self.masks.insert(id, mask);
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&PaintMask> {
        self.masks.get(id)
    }

    /// Получение изменяемой маски автоматически помечает её dirty.
    pub fn get_mut(
        &mut self,
        id: &str,
    ) -> Result<&mut PaintMask, PaintMaskLibraryError> {
        if !self.masks.contains_key(id) {
            return Err(PaintMaskLibraryError::MissingAsset(id.to_owned()));
        }

        self.dirty.insert(id.to_owned());

        Ok(self.masks.get_mut(id).unwrap())
    }

    /// Удаляет маску из библиотеки.
    /// Идентификатор остаётся в dirty, чтобы система сохранения
    /// могла определить необходимость удаления файла.
    pub fn remove(
        &mut self,
        id: &str,
    ) -> Result<PaintMask, PaintMaskLibraryError> {
        let mask = self.masks.remove(id)
            .ok_or_else(|| PaintMaskLibraryError::MissingAsset(id.to_owned()))?;

        self.dirty.insert(id.to_owned());

        Ok(mask)
    }

    pub fn contains(&self, id: &str) -> bool {
        self.masks.contains_key(id)
    }

    pub fn len(&self) -> usize {
        self.masks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.masks.is_empty()
    }

    pub fn is_dirty(&self, id: &str) -> bool {
        self.dirty.contains(id)
    }

    /// Возвращает отсортированный список изменённых идентификаторов.
    pub fn dirty_assets(&self) -> Vec<&str> {
        let mut result: Vec<&str> = self.dirty
            .iter()
            .map(String::as_str)
            .collect();

        result.sort_unstable();
        result
    }

    /// Снимает отметку об изменении после успешного сохранения.
    pub fn mark_clean(&mut self, id: &str) {
        self.dirty.remove(id);
    }

    pub fn mark_all_clean(&mut self) {
        self.dirty.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::materials::graph::{
        PaintBrushSettings,
    };

    fn make_stroke(
        uv: [f32; 2],
        mode: PaintBlendMode,
    ) -> PaintStroke {
        let mut settings = PaintBrushSettings::default();
        settings.radius = 0.2;
        settings.hardness = 1.0;
        settings.spacing = 0.2;
        settings.mode = mode;

        PaintStroke {
            settings,
            points: vec![PaintStrokePoint {
                uv,
                pressure: 1.0,
            }],
        }
    }

    #[test]
    fn creates_mask_with_initial_value() {
        let mask = PaintMask::new(16, 8, 128).unwrap();

        assert_eq!(mask.width(), 16);
        assert_eq!(mask.height(), 8);
        assert!(mask.pixels().iter().all(|v| *v == 128));
    }

    #[test]
    fn rejects_zero_dimensions() {
        assert!(PaintMask::new(0, 16, 0).is_err());
        assert!(PaintMask::new(16, 0, 0).is_err());
    }

    #[test]
    fn rejects_invalid_pixel_data_length() {
        let result = PaintMask::from_pixels(4, 4, vec![0; 8]);

        assert!(matches!(
            result,
            Err(PaintMaskError::InvalidPixelDataLength { .. })
        ));
    }

    #[test]
    fn add_paints_mask_white() {
        let mut mask = PaintMask::new(32, 32, 0).unwrap();
        let stroke = make_stroke([0.5, 0.5], PaintBlendMode::Add);

        mask.apply_stroke(&stroke).unwrap();

        assert_eq!(mask.get_pixel(16, 16), Some(255));
    }

    #[test]
    fn subtract_paints_mask_black() {
        let mut mask = PaintMask::new(32, 32, 255).unwrap();
        let stroke = make_stroke([0.5, 0.5], PaintBlendMode::Subtract);

        mask.apply_stroke(&stroke).unwrap();

        assert_eq!(mask.get_pixel(16, 16), Some(0));
    }

    #[test]
    fn replace_moves_value_towards_white() {
        let mut mask = PaintMask::new(32, 32, 0).unwrap();
        let mut stroke = make_stroke([0.5, 0.5], PaintBlendMode::Replace);
        stroke.settings.opacity = 0.5;

        mask.apply_stroke(&stroke).unwrap();

        let value = mask.get_pixel(16, 16).unwrap();
        assert!((126..=129).contains(&value));
    }

    #[test]
    fn soft_brush_has_falloff() {
        let mut mask = PaintMask::new(64, 64, 0).unwrap();
        let mut stroke = make_stroke([0.5, 0.5], PaintBlendMode::Add);
        stroke.settings.hardness = 0.0;

        mask.apply_stroke(&stroke).unwrap();

        let center = mask.get_pixel(32, 32).unwrap();
        let edge = mask.get_pixel(44, 32).unwrap();

        assert!(center > edge);
        assert!(edge > 0);
    }

    #[test]
    fn stroke_is_clipped_to_mask_bounds() {
        let mut mask = PaintMask::new(16, 16, 0).unwrap();
        let stroke = make_stroke([0.0, 0.0], PaintBlendMode::Add);

        assert!(mask.apply_stroke(&stroke).is_ok());
        assert_eq!(mask.get_pixel(0, 0), Some(255));
        assert_eq!(mask.get_pixel(15, 15), Some(0));
    }

    #[test]
    fn stroke_interpolates_between_points() {
        let mut mask = PaintMask::new(64, 16, 0).unwrap();
        let mut stroke = make_stroke([0.1, 0.5], PaintBlendMode::Add);
        stroke.settings.radius = 0.08;
        stroke.points.push(PaintStrokePoint {
            uv: [0.9, 0.5],
            pressure: 1.0,
        });

        mask.apply_stroke(&stroke).unwrap();

        assert_eq!(mask.get_pixel(32, 8), Some(255));
    }

    #[test]
    fn rejects_invalid_stroke() {
        let mut mask = PaintMask::new(16, 16, 0).unwrap();
        let mut stroke = make_stroke([0.5, 0.5], PaintBlendMode::Add);
        stroke.points[0].uv[0] = 2.0;

        assert_eq!(
            mask.apply_stroke(&stroke),
            Err(PaintMaskError::InvalidStroke)
        );
    }


    #[test]
    fn paint_mask_binary_roundtrip() {
        let pixels = vec![0, 64, 128, 255, 10, 20];

        let mask = PaintMask::from_pixels(3, 2, pixels).unwrap();

        let encoded = mask.encode();
        let decoded = PaintMask::decode(&encoded).unwrap();

        assert_eq!(decoded, mask);
    }

    #[test]
    fn paint_mask_binary_contains_correct_header() {
        let mask = PaintMask::new(4, 4, 128).unwrap();
        let encoded = mask.encode();

        assert_eq!(&encoded[0..4], b"MNPM");
        assert_eq!(&encoded[4..6], &1u16.to_le_bytes());
        assert_eq!(&encoded[6..10], &4u32.to_le_bytes());
        assert_eq!(&encoded[10..14], &4u32.to_le_bytes());
    }

    #[test]
    fn paint_mask_binary_rejects_invalid_magic() {
        let mask = PaintMask::new(2, 2, 0).unwrap();
        let mut encoded = mask.encode();

        encoded[0] = b'X';

        assert_eq!(
            PaintMask::decode(&encoded),
            Err(PaintMaskError::InvalidFileHeader)
        );
    }

    #[test]
    fn paint_mask_binary_rejects_unsupported_version() {
        let mask = PaintMask::new(2, 2, 0).unwrap();
        let mut encoded = mask.encode();

        encoded[4..6].copy_from_slice(&99u16.to_le_bytes());

        assert_eq!(
            PaintMask::decode(&encoded),
            Err(PaintMaskError::UnsupportedFileVersion(99))
        );
    }

    #[test]
    fn paint_mask_binary_rejects_truncated_payload() {
        let mask = PaintMask::new(4, 4, 128).unwrap();
        let mut encoded = mask.encode();

        encoded.pop();

        assert!(matches!(
            PaintMask::decode(&encoded),
            Err(PaintMaskError::InvalidFileLength { .. })
        ));
    }

    

}

