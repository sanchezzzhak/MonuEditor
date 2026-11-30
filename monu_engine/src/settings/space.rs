use bevy::math::DVec3;
use bevy::prelude::*;
use big_space::prelude::CellCoord;
use serde::{Deserialize, Serialize};

/// Настройки большого пространства и плавающего центра координат
#[derive(Reflect, Serialize, Deserialize, Debug, Clone)]
pub struct WorldSpaceSettings {
    pub cell_edge_length: f32,
    pub switching_threshold: f32,
    pub world_grid_size: [u32; 2],
    pub streaming_radius: u32,
}

impl Default for WorldSpaceSettings {
    fn default() -> Self {
        Self {
            cell_edge_length: 1000.0,
            switching_threshold: 500.0,
            world_grid_size: [14, 14],
            streaming_radius: 3,
        }
    }
}

impl WorldSpaceSettings {
    /// Общая площадь мира в км²
    pub fn total_area_km2(&self) -> f32 {
        let width_km = (self.world_grid_size[0] as f32 * self.cell_edge_length) / 1000.0;
        let depth_km = (self.world_grid_size[1] as f32 * self.cell_edge_length) / 1000.0;
        width_km * depth_km
    }

    /// Переводит (CellCoord + локальное смещение) в глобальные мировые координаты (f64)
    pub fn to_world_pos(&self, cell: CellCoord, local: Vec3) -> DVec3 {
        let edge = self.cell_edge_length as f64;
        DVec3::new(
            cell.x as f64 * edge + local.x as f64,
            cell.y as f64 * edge + local.y as f64,
            cell.z as f64 * edge + local.z as f64,
        )
    }

    /// Разбивает глобальные мировые координаты (f64) на ячейку чанка и локальный Vec3
    pub fn from_world_pos(&self, world_pos: DVec3) -> (CellCoord, Vec3) {
        let edge = self.cell_edge_length as f64;
        let cx = (world_pos.x / edge).round() as i64;
        let cy = (world_pos.y / edge).round() as i64;
        let cz = (world_pos.z / edge).round() as i64;

        let local = Vec3::new(
            (world_pos.x - cx as f64 * edge) as f32,
            (world_pos.y - cy as f64 * edge) as f32,
            (world_pos.z - cz as f64 * edge) as f32,
        );
        (CellCoord::new(cx, cy, cz), local)
    }
}
