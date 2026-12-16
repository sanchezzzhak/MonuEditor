
use super::TerrainHeightmap;
use super::TerrainId;
use bevy::prelude::*;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const HEADER_MAGIC_V1: &[u8; 8] = b"MONUTER1";
const HEADER_MAGIC_V2: &[u8; 8] = b"MONUTER2";
const HEADER_SIZE: usize = 24;

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

#[cfg(windows)]
#[link(name = "Kernel32")]
unsafe extern "system" {
    fn MoveFileExW(
        existing_file: *const u16,
        new_file: *const u16,
        flags: u32,
    ) -> i32;
}

fn replace_file(temp_path: &Path, target_path: &Path) -> Result<(), String> {
    #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;

            const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
            const MOVEFILE_WRITE_THROUGH: u32 = 0x8;

            let from: Vec<u16> = temp_path
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();

            let to: Vec<u16> = target_path
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();

            let result = unsafe {
                MoveFileExW(
                    from.as_ptr(),
                    to.as_ptr(),
                    MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
                )
            };

            if result == 0 {
                return Err(format!(
                    "Ошибка замены файла Terrain: {}",
                    std::io::Error::last_os_error()
                ));
            }

            Ok(())
        }

    #[cfg(not(windows))]
        {
            fs::rename(temp_path, target_path)
            .map_err(|e| format!("Ошибка замены файла Terrain: {e}"))
        }
}

pub fn terrain_directory(base_dir: &Path, terrain_id: TerrainId) -> PathBuf {
    base_dir.join(format!("Terrain_{:016x}", terrain_id.0))
}

fn encode_heightmap(hm: &TerrainHeightmap) -> Result<Vec<u8>, String> {
    hm.validate()?;
    let res = hm.resolution;

    if res < 2 {
        return Err("Некорректное разрешение Heightmap".into());
    }

    if !hm.max_height.is_finite() || hm.max_height < 0.0 {
        return Err("Некорректная максимальная высота Terrain".into());
    }

    let res_u32 = u32::try_from(res)
        .map_err(|_| "Разрешение Heightmap превышает допустимый размер")?;

    let count = res
        .checked_mul(res)
        .ok_or("Переполнение размера Heightmap")?;

    let count_u32 = u32::try_from(count)
        .map_err(|_| "Количество вершин превышает допустимый размер")?;

    if hm.heights.len() != count {
        return Err("Количество высот не соответствует разрешению Heightmap".into());
    }

    if hm.heights.iter().any(|height| !height.is_finite()) {
        return Err("Heightmap содержит невалидные высоты".into());
    }

    let cells_count = (res - 1)
        .checked_mul(res - 1)
        .ok_or("Переполнение размера маски вырезов")?;

    if hm.holes.len() != cells_count {
        return Err("Размер маски вырезов не соответствует Heightmap".into());
    }

    if hm.holes.iter().any(|&value| value > 2) {
        return Err("Маска вырезов содержит неизвестные значения".into());
    }

    let holes_len = u32::try_from(hm.holes.len())
        .map_err(|_| "Размер маски вырезов превышает допустимый")?;

    if !hm.layer_weights.is_empty() && hm.layer_weights.len() != count {
        return Err("Количество весов слоёв не соответствует Heightmap".into());
    }

    let weights_bytes = hm.layer_weights
        .len()
        .checked_mul(4)
        .ok_or("Переполнение размера весов слоёв")?;

    let weights_len = u32::try_from(weights_bytes)
        .map_err(|_| "Размер весов слоёв превышает допустимый")?;

    let heights_bytes = count
        .checked_mul(4)
        .ok_or("Переполнение размера высот")?;

    let capacity = HEADER_SIZE
        .checked_add(heights_bytes)
        .and_then(|v| v.checked_add(4 + hm.holes.len()))
        .and_then(|v| v.checked_add(4 + weights_bytes))
        .ok_or("Переполнение размера файла Terrain")?;

    let mut bytes = Vec::new();

    bytes.try_reserve_exact(capacity)
        .map_err(|e| format!("Не удалось выделить память для файла Terrain: {e}"))?;

    // Заголовок MONUTER2.
    bytes.extend_from_slice(HEADER_MAGIC_V2);
    bytes.extend_from_slice(&res_u32.to_le_bytes());
    bytes.extend_from_slice(&hm.max_height.to_le_bytes());
    bytes.extend_from_slice(&count_u32.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());

    // Высоты.
    for &height in &hm.heights {
        bytes.extend_from_slice(&height.to_le_bytes());
    }

    // Маска вырезов.
    bytes.extend_from_slice(&holes_len.to_le_bytes());
    bytes.extend_from_slice(&hm.holes);

    // Веса четырёх слоёв на каждой вершине.
    bytes.extend_from_slice(&weights_len.to_le_bytes());

    for weights in &hm.layer_weights {
        bytes.extend_from_slice(weights);
    }

    Ok(bytes)
}


pub fn save_heightmap_binary(
    terrain_dir: &Path,
    coord: IVec2,
    hm: &TerrainHeightmap,
) -> Result<(), String> {
    fs::create_dir_all(terrain_dir)
        .map_err(|e| format!("Ошибка создания папки Terrain: {e}"))?;

    let file_path = terrain_dir.join(format!(
        "chunk_{}_{}.bin",
        coord.x,
        coord.y
    ));

    save_heightmap_to_path(&file_path, hm)
}

pub fn save_heightmap_to_path(
    file_path: &Path,
    hm: &TerrainHeightmap,
) -> Result<(), String> {
    let parent = file_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));

    fs::create_dir_all(parent)
        .map_err(|e| format!("Ошибка создания папки: {e}"))?;

    let bytes = encode_heightmap(hm)?;

    let file_name = file_path
        .file_name()
        .unwrap_or_else(|| std::ffi::OsStr::new("terrain"));

    // Создаём уникальный временный файл в той же папке.
    let (temp_path, mut file) = loop {
        let id = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);

        let mut temp_name = file_name.to_os_string();
        temp_name.push(format!(
            ".{}.{}.tmp",
            std::process::id(),
            id
        ));

        let temp_path = parent.join(temp_name);

        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
            {
                Ok(file) => break (temp_path, file),

                Err(error)
                    if error.kind() == std::io::ErrorKind::AlreadyExists =>
                    {
                        continue;
                    }

                Err(error) => {
                    return Err(format!(
                        "Ошибка создания временного файла: {error}"
                    ));
                }
            }
    };

    let write_result = (|| -> Result<(), String> {
        file.write_all(&bytes)
            .map_err(|e| format!("Ошибка записи временного файла: {e}"))?;

        file.sync_all()
            .map_err(|e| format!("Ошибка синхронизации временного файла: {e}"))?;

        drop(file);

        replace_file(&temp_path, file_path)?;

        Ok(())
    })();

    if write_result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }

    write_result
}

pub fn load_all_heightmaps(
    terrain_dir: &Path,
    size_meters: f32,
) -> Result<Vec<(IVec2, TerrainHeightmap)>, String> {
    load_heightmaps_from_dir(terrain_dir, size_meters)
}


pub fn load_heightmap_binary(
    path: &Path,
    size_meters: f32,
) -> Result<TerrainHeightmap, String> {
    let bytes = fs::read(path)
        .map_err(|e| format!("Ошибка чтения: {e}"))?;

    if bytes.len() < HEADER_SIZE {
        return Err("Файл Terrain слишком короткий".into());
    }

    if !size_meters.is_finite() || size_meters <= 0.0 {
        return Err("Некорректный размер Terrain".into());
    }

    let magic = &bytes[0..8];

    let version = if magic == HEADER_MAGIC_V1 {
        1
    } else if magic == HEADER_MAGIC_V2 {
        2
    } else {
        return Err("Неверный формат файла чанка".into());
    };

    let res = u32::from_le_bytes(
        bytes[8..12].try_into().unwrap()
    ) as usize;

    if res < 2 {
        return Err("Некорректное разрешение Heightmap".into());
    }

    let max_height = f32::from_le_bytes(
        bytes[12..16].try_into().unwrap()
    );

    if !max_height.is_finite() || max_height < 0.0 {
        return Err("Некорректная максимальная высота Terrain".into());
    }

    let count = res
        .checked_mul(res)
        .ok_or("Переполнение размера Heightmap")?;

    let saved_count = u32::from_le_bytes(
        bytes[16..20].try_into().unwrap()
    ) as usize;

    if saved_count != count {
        return Err("Количество высот в файле не соответствует разрешению".into());
    }

    let heights_size = count
        .checked_mul(4)
        .ok_or("Переполнение размера высот")?;

    let mut offset = HEADER_SIZE;

    let heights_end = offset
        .checked_add(heights_size)
        .ok_or("Переполнение смещения высот")?;

    if heights_end > bytes.len() {
        return Err("Повреждён буфер высот".into());
    }

    let mut heights = Vec::new();
    heights.try_reserve_exact(count)
        .map_err(|e| format!("Не удалось выделить память для высот: {e}"))?;

    for chunk in bytes[offset..heights_end].chunks_exact(4) {
        let value = f32::from_le_bytes(
            chunk.try_into().unwrap()
        );

        if !value.is_finite() {
            return Err("Heightmap содержит невалидные высоты".into());
        }

        heights.push(value);
    }

    offset = heights_end;

    let cells_count = (res - 1)
        .checked_mul(res - 1)
        .ok_or("Переполнение размера маски вырезов")?;

    let mut holes = Vec::new();
    holes.try_reserve_exact(cells_count)
        .map_err(|e| format!("Не удалось выделить память для маски вырезов: {e}"))?;
    holes.resize(cells_count, 0);

    let mut layer_weights = Vec::new();
    layer_weights.try_reserve_exact(count)
        .map_err(|e| format!("Не удалось выделить память для весов слоёв: {e}"))?;
    layer_weights.resize(count, [255, 0, 0, 0]);

    // MONUTER1 допускает отсутствие маски вырезов.
    // MONUTER2 обязан содержать её размер.
    if version == 2 || offset < bytes.len() {
        let marker_end = offset
            .checked_add(4)
            .ok_or("Переполнение смещения маски вырезов")?;

        if marker_end > bytes.len() {
            return Err("Повреждён размер маски вырезов".into());
        }

        let holes_len = u32::from_le_bytes(
            bytes[offset..marker_end].try_into().unwrap()
        ) as usize;

        offset = marker_end;

        if holes_len > cells_count {
            return Err("Размер маски вырезов превышает допустимый".into());
        }

        let holes_end = offset
            .checked_add(holes_len)
            .ok_or("Переполнение размера маски вырезов")?;

        if holes_end > bytes.len() {
            return Err("Повреждена маска вырезов".into());
        }

        let holes_data = &bytes[offset..holes_end];

        if holes_data.iter().any(|&value| value > 2) {
            return Err("Маска вырезов содержит неизвестные значения".into());
        }

        holes[..holes_len].copy_from_slice(holes_data);
        offset = holes_end;
    }

    if version == 2 {
        let marker_end = offset
            .checked_add(4)
            .ok_or("Переполнение смещения весов слоёв")?;

        if marker_end > bytes.len() {
            return Err("В файле отсутствует размер весов слоёв".into());
        }

        let weights_len = u32::from_le_bytes(
            bytes[offset..marker_end].try_into().unwrap()
        ) as usize;

        offset = marker_end;

        if weights_len == 0 {
            layer_weights.clear();
        } else {
            let expected_len = count
                .checked_mul(4)
                .ok_or("Переполнение размера весов слоёв")?;

            if weights_len != expected_len {
                return Err("Некорректный размер весов слоёв".into());
            }

            let weights_end = offset
                .checked_add(weights_len)
                .ok_or("Переполнение размера весов слоёв")?;

            if weights_end > bytes.len() {
                return Err("Повреждены веса слоёв".into());
            }

            layer_weights.clear();

            for chunk in bytes[offset..weights_end].chunks_exact(4) {
                layer_weights.push([
                    chunk[0],
                    chunk[1],
                    chunk[2],
                    chunk[3],
                ]);
            }

            offset = weights_end;
        }
    }

    if offset != bytes.len() {
        return Err("Файл Terrain содержит лишние или неизвестные данные".into());
    }

    let heightmap = TerrainHeightmap {
        resolution: res,
        size_meters,
        max_height,
        heights,
        holes,
        layer_weights,
    };

    heightmap.validate()?;

    Ok(heightmap)
}



pub fn load_heightmaps_from_dir(
    dir: &Path,
    size_meters: f32,
) -> Result<Vec<(IVec2, TerrainHeightmap)>, String> {
    use std::collections::HashSet;

    let entries = fs::read_dir(dir)
        .map_err(|e| format!("Папка не найдена: {e}"))?;

    let mut chunk_files = Vec::new();
    let mut seen_coords = HashSet::new();

    for entry in entries {
        let entry = entry.map_err(|e| {
            format!("Ошибка чтения записи папки Terrain: {e}")
        })?;

        let file_type = entry.file_type().map_err(|e| {
            format!("Ошибка определения типа файла Terrain: {e}")
        })?;

        if !file_type.is_file() {
            continue;
        }

        let path = entry.path();

        if path.extension().and_then(|s| s.to_str()) != Some("bin") {
            continue;
        }

        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };

        // Посторонние BIN-файлы не относятся к Terrain.
        let Some(coords_part) = stem.strip_prefix("chunk_") else {
            continue;
        };

        let (x_str, z_str) = coords_part
            .split_once('_')
            .ok_or_else(|| {
                format!("Некорректное имя чанка Terrain: {path:?}")
            })?;

        let coord = IVec2::new(
            x_str.parse::<i32>().map_err(|_| {
                format!("Некорректная координата X чанка: {path:?}")
            })?,
            z_str.parse::<i32>().map_err(|_| {
                format!("Некорректная координата Z чанка: {path:?}")
            })?,
        );

        // Запрещаем повторяющиеся координаты.
        if !seen_coords.insert(coord) {
            return Err(format!(
                "Обнаружены два файла Terrain с одинаковыми координатами {coord:?}"
            ));
        }

        chunk_files.push((coord, path));
    }

    chunk_files.sort_by_key(|(coord, _)| (coord.x, coord.y));

    let mut result = Vec::with_capacity(chunk_files.len());

    for (coord, path) in chunk_files {
        let heightmap = load_heightmap_binary(&path, size_meters)
            .map_err(|e| {
                format!(
                    "Ошибка загрузки чанка {coord:?} ({path:?}): {e}"
                )
            })?;

        result.push((coord, heightmap));
    }

    Ok(result)
}

fn parse_chunk_coord(path: &Path) -> Option<IVec2> {
    if path.extension()?.to_str()? != "bin" {
        return None;
    }

    let stem = path.file_stem()?.to_str()?;
    let coords = stem.strip_prefix("chunk_")?;
    let (x, z) = coords.split_once('_')?;

    Some(IVec2::new(
        x.parse().ok()?,
        z.parse().ok()?,
    ))
}

pub fn delete_heightmaps_in_area(
    terrain_dir: &Path,
    area_coord: IVec2,
    area_size_chunks: i32,
) -> Result<usize, String> {
    if area_size_chunks <= 0 {
        return Err("Размер области должен быть больше нуля".into());
    }

    delete_heightmaps_matching(terrain_dir, |coord| {
        IVec2::new(
            coord.x.div_euclid(area_size_chunks),
            coord.y.div_euclid(area_size_chunks),
        ) == area_coord
    })
}

pub fn delete_all_heightmaps(
    terrain_dir: &Path,
) -> Result<usize, String> {
    delete_heightmaps_matching(terrain_dir, |_| true)
}


fn delete_heightmaps_matching(
    terrain_dir: &Path,
    mut predicate: impl FnMut(IVec2) -> bool,
) -> Result<usize, String> {
    let entries = match fs::read_dir(terrain_dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok(0);
        }
        Err(err) => {
            return Err(format!(
                "Не удалось прочитать папку Terrain {terrain_dir:?}: {err}"
            ));
        }
    };

    let mut files_to_delete = Vec::new();

    // Сначала собираем список, затем удаляем.
    // Это не позволяет частично удалить данные из-за ошибки чтения папки.
    for entry in entries {
        let entry = entry.map_err(|err| {
            format!("Ошибка чтения записи папки Terrain: {err}")
        })?;

        let file_type = entry.file_type().map_err(|err| {
            format!("Ошибка определения типа файла Terrain: {err}")
        })?;

        if !file_type.is_file() {
            continue;
        }

        let path = entry.path();

        let Some(coord) = parse_chunk_coord(&path) else {
            continue;
        };

        if predicate(coord) {
            files_to_delete.push(path);
        }
    }

    let mut deleted = 0;

    for path in files_to_delete {
        fs::remove_file(&path).map_err(|err| {
            format!("Не удалось удалить файл {path:?}: {err}")
        })?;

        deleted += 1;
    }

    Ok(deleted)
}
