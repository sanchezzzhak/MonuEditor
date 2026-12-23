use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_ELEMENT_ID: AtomicU64 = AtomicU64::new(1);

/// Постоянный идентификатор структурного элемента растения.
///
/// Не является AssetId: AssetId идентифицирует файл в Asset Registry,
/// а PlantElementId сохраняет идентичность ствола, ветви или узла
/// между повторными генерациями и сохранениями.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlantElementId(pub u128);

impl PlantElementId {
    pub fn new() -> Self {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();

        let sequence = NEXT_ELEMENT_ID.fetch_add(1, Ordering::Relaxed) as u128;
        Self(timestamp ^ (sequence << 64) ^ sequence)
    }

    pub const fn from_u128(value: u128) -> Self {
        Self(value)
    }

    pub const fn as_u128(self) -> u128 {
        self.0
    }
}

impl Default for PlantElementId {
    fn default() -> Self {
        Self::new()
    }
}

impl Serialize for PlantElementId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&format!("{:032x}", self.0))
    }
}

impl<'de> Deserialize<'de> for PlantElementId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        u128::from_str_radix(value.trim_start_matches("0x"), 16)
            .map(Self)
            .map_err(serde::de::Error::custom)
    }
}
