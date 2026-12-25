use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

fn test_path(name: &str) -> std::path::PathBuf {
    let id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();

    std::env::temp_dir().join(format!(
        "monu_material_{}_{}.mmat",
        name, id
    ))
}

#[test]
fn material_graph_save_load_roundtrip() {
    let path = test_path("roundtrip");

    let graph = MaterialGraphAsset::empty("StorageTest");

    save_material_graph(&path, &graph)
        .expect("Material Graph should save");

    let loaded = load_material_graph(&path)
        .expect("Material Graph should load");

    assert_eq!(graph.name, loaded.name);
    assert_eq!(graph.nodes.len(), loaded.nodes.len());
    assert_eq!(graph.links.len(), loaded.links.len());

    fs::remove_file(path).ok();
}

#[test]
fn material_graph_rejects_unsupported_version() {
    let path = test_path("version");

    let document = MaterialGraphDocument {
        format_version: MATERIAL_GRAPH_FORMAT_VERSION + 1,
        asset: MaterialGraphAsset::empty("VersionTest"),
    };

    let serialized = ron::to_string(&document).unwrap();
    fs::write(&path, serialized).unwrap();

    let result = load_material_graph(&path);

    assert!(result.is_err());

    fs::remove_file(path).ok();
}

#[test]
fn material_instance_save_load_roundtrip() {
    use std::collections::HashMap;

    let path = test_path("instance_roundtrip")
        .with_extension("mmi");

    let instance = MaterialInstanceAsset {
        name: "MI_Test".into(),
        parent_graph: "M_Test".into(),
        scalar_overrides: HashMap::from([
            ("Roughness".into(), 0.65),
        ]),
        vector_overrides: HashMap::from([
            ("Tint".into(), [0.2, 0.4, 0.8]),
        ]),
        textures: Vec::new(),
    };

    save_material_instance(&path, &instance)
        .expect("Instance should save");

    let loaded = load_material_instance(&path)
        .expect("Instance should load");

    assert_eq!(loaded.name, instance.name);
    assert_eq!(loaded.parent_graph, instance.parent_graph);
    assert_eq!(loaded.scalar_overrides, instance.scalar_overrides);
    assert_eq!(loaded.vector_overrides, instance.vector_overrides);

    fs::remove_file(path).ok();
}

#[test]
fn material_instance_rejects_unsupported_version() {
    let path = test_path("instance_version")
        .with_extension("mmi");

    let instance = MaterialInstanceAsset {
        name: "MI_VersionTest".into(),
        parent_graph: "M_Test".into(),
        scalar_overrides: Default::default(),
        vector_overrides: Default::default(),
        textures: Vec::new(),
    };

    let document = MaterialInstanceDocument {
        format_version: MATERIAL_INSTANCE_FORMAT_VERSION + 1,
        asset: instance,
    };

    let serialized = ron::to_string(&document).unwrap();
    fs::write(&path, serialized).unwrap();

    let result = load_material_instance(&path);

    assert!(result.is_err());

    fs::remove_file(path).ok();
}

#[test]
fn material_instance_registration_rejects_invalid_override() {
    let directory = std::env::temp_dir().join(format!(
        "monu_instance_validation_{}",
        SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
    ));

    fs::create_dir_all(&directory).unwrap();

    let mut graph = MaterialGraphAsset::empty("M_Test");

    graph.add_node(
        [100.0, 100.0],
        super::super::graph::MaterialNodeKind::ScalarParam {
            name: "Roughness".into(),
            default: 0.5,
            min: 0.0,
            max: 1.0,
        },
    );

    let instance = MaterialInstanceAsset {
        name: "MI_Invalid".into(),
        parent_graph: "M_Test".into(),
        scalar_overrides: std::collections::HashMap::from([
            ("Roughness".into(), 2.0),
        ]),
        vector_overrides: Default::default(),
        textures: Vec::new(),
    };

    save_material_instance(
        directory.join("MI_Invalid.mmi"),
        &instance,
    )
        .unwrap();

    let mut library = MaterialLibrary::default();
    library.graphs.insert("M_Test".into(), graph);

    let result = load_instances_into_library(&directory, &mut library);

    assert!(result.is_err());
    assert!(!library.instances.contains_key("MI_Invalid"));

    fs::remove_dir_all(directory).ok();
}

#[test]
fn material_graph_directory_finds_nested_assets() {
    let directory = std::env::temp_dir().join(format!(
        "monu_nested_materials_{}",
        SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
    ));

    let nested = directory.join("Terrain").join("Rock");

    fs::create_dir_all(&nested).unwrap();

    let graph = MaterialGraphAsset::empty("M_Rock");

    save_material_graph(
        nested.join("M_Rock.mmat"),
        &graph,
    )
        .unwrap();

    let loaded = load_material_graph_directory(&directory)
        .expect("Nested Material Graph should load");

    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].name, "M_Rock");

    fs::remove_dir_all(directory).ok();
}

#[test]
fn material_instance_directory_finds_nested_assets() {
    use std::collections::HashMap;

    let directory = std::env::temp_dir().join(format!(
        "monu_nested_instances_{}",
        SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
    ));

    let nested = directory.join("Terrain").join("Rock");

    fs::create_dir_all(&nested).unwrap();

    let instance = MaterialInstanceAsset {
        name: "MI_Rock".into(),
        parent_graph: "M_Rock".into(),
        scalar_overrides: HashMap::new(),
        vector_overrides: HashMap::new(),
        textures: Vec::new(),
    };

    save_material_instance(
        nested.join("MI_Rock.mmi"),
        &instance,
    )
        .unwrap();

    let loaded = load_material_instance_directory(&directory)
        .expect("Nested Material Instance should load");

    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].name, "MI_Rock");

    fs::remove_dir_all(directory).ok();
}

#[test]
fn material_graph_registration_rejects_existing_name() {
    let directory = std::env::temp_dir().join(format!(
        "monu_graph_conflict_{}",
        SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
    ));

    fs::create_dir_all(&directory).unwrap();

    let original = MaterialGraphAsset::empty("M_Test");
    let replacement = MaterialGraphAsset::empty("M_Test");

    save_material_graph(
        directory.join("M_Test.mmat"),
        &replacement,
    )
        .unwrap();

    let mut library = MaterialLibrary::default();
    library.graphs.insert("M_Test".into(), original.clone());

    let result = load_materials_into_library(&directory, &mut library);

    assert!(result.is_err());

    // Исходный граф не должен быть заменён.
    assert_eq!(
        library.graphs["M_Test"].name,
        original.name
    );

    fs::remove_dir_all(directory).ok();
}

#[test]
fn material_instance_registration_rejects_existing_name() {
    let directory = std::env::temp_dir().join(format!(
        "monu_instance_conflict_{}",
        SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
    ));

    fs::create_dir_all(&directory).unwrap();

    let graph = MaterialGraphAsset::empty("M_Test");

    let original = MaterialInstanceAsset {
        name: "MI_Test".into(),
        parent_graph: "M_Test".into(),
        scalar_overrides: Default::default(),
        vector_overrides: Default::default(),
        textures: Vec::new(),
    };

    let replacement = MaterialInstanceAsset {
        name: "MI_Test".into(),
        parent_graph: "M_Test".into(),
        scalar_overrides: Default::default(),
        vector_overrides: Default::default(),
        textures: Vec::new(),
    };

    save_material_instance(
        directory.join("MI_Test.mmi"),
        &replacement,
    )
        .unwrap();

    let mut library = MaterialLibrary::default();
    library.graphs.insert("M_Test".into(), graph);
    library.instances.insert("MI_Test".into(), original.clone());

    let result = load_instances_into_library(&directory, &mut library);

    assert!(result.is_err());

    assert_eq!(
        library.instances["MI_Test"].parent_graph,
        original.parent_graph
    );

    fs::remove_dir_all(directory).ok();
}


#[test]
fn paint_mask_storage_roundtrip() {
    let path = test_path("paint_mask")
        .with_extension("mpmask");

    let mask = PaintMask::from_pixels(
        4,
        3,
        vec![
            0, 20, 40, 60,
            80, 100, 120, 140,
            160, 180, 200, 255,
        ],
    ).unwrap();

    save_paint_mask(&path, &mask)
        .expect("Paint Mask should save");

    let loaded = load_paint_mask(&path)
        .expect("Paint Mask should load");

    assert_eq!(loaded, mask);

    fs::remove_file(path).ok();
}

#[test]
fn paint_mask_storage_rejects_invalid_file() {
    let path = test_path("invalid_paint_mask")
        .with_extension("mpmask");

    fs::write(&path, b"INVALID").unwrap();

    assert!(load_paint_mask(&path).is_err());

    fs::remove_file(path).ok();
}

#[test]
fn paint_mask_directory_loads_nested_assets() {
    let directory = std::env::temp_dir().join(format!(
        "monu_paint_masks_{}",
        SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
    ));

    let nested = directory.join("terrain");
    fs::create_dir_all(&nested).unwrap();

    let mask = PaintMask::new(8, 8, 128).unwrap();

    save_paint_mask(
        nested.join("grass.mpmask"),
        &mask,
    ).unwrap();

    let loaded = load_paint_mask_directory(&directory)
        .expect("Paint Mask directory should load");

    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].1, mask);

    fs::remove_dir_all(directory).ok();
}

#[test]
fn paint_mask_library_loads_nested_assets_with_relative_ids() {
    let directory = test_path("paint_library_load")
        .with_extension("");

    let nested = directory.join("Terrain").join("Rock");
    fs::create_dir_all(&nested).unwrap();

    let mask = PaintMask::new(8, 8, 128).unwrap();

    save_paint_mask(
        nested.join("Detail.mpmask"),
        &mask,
    )
        .unwrap();

    let mut library = PaintMaskLibrary::default();

    let loaded = load_paint_masks_into_library(
        &directory,
        &mut library,
    )
        .unwrap();

    assert_eq!(loaded, 1);
    assert!(library.contains("Terrain/Rock/Detail"));
    assert!(!library.is_dirty("Terrain/Rock/Detail"));

    fs::remove_dir_all(directory).ok();
}

#[test]
fn paint_mask_library_sync_saves_modified_mask() {
    let directory = test_path("paint_library_sync")
        .with_extension("");

    let mut library = PaintMaskLibrary::default();

    library.create(
        "Terrain/Grass",
        8,
        8,
        0,
    ).unwrap();

    let synced = sync_paint_mask_library(
        &directory,
        &mut library,
    ).unwrap();

    assert_eq!(synced, 1);
    assert!(!library.is_dirty("Terrain/Grass"));

    let path = directory
        .join("Terrain")
        .join("Grass.mpmask");

    assert!(path.exists());

    let loaded = load_paint_mask(&path).unwrap();

    assert_eq!(loaded.width(), 8);
    assert_eq!(loaded.height(), 8);
    assert!(loaded.pixels().iter().all(|pixel| *pixel == 0));

    fs::remove_dir_all(directory).ok();
}

#[test]
fn paint_mask_library_sync_deletes_removed_mask() {
    let directory = test_path("paint_library_delete")
        .with_extension("");

    let mut library = PaintMaskLibrary::default();

    library.create(
        "Terrain/Rock",
        8,
        8,
        128,
    ).unwrap();

    sync_paint_mask_library(
        &directory,
        &mut library,
    ).unwrap();

    let path = directory
        .join("Terrain")
        .join("Rock.mpmask");

    assert!(path.exists());

    library.remove("Terrain/Rock").unwrap();

    let synced = sync_paint_mask_library(
        &directory,
        &mut library,
    ).unwrap();

    assert_eq!(synced, 1);
    assert!(!path.exists());
    assert!(!library.contains("Terrain/Rock"));

    fs::remove_dir_all(directory).ok();
}

#[test]
fn material_graph_load_rejects_invalid_schema() {
    let path = test_path("invalid_schema");

    let mut graph = MaterialGraphAsset::empty("InvalidSchemaTest");

    let output = graph.nodes
        .iter_mut()
        .find(|node| matches!(
            node.kind,
            super::super::graph::MaterialNodeKind::Output
        ))
        .unwrap();

    output.inputs.pop();

    let document = MaterialGraphDocument {
        format_version: MATERIAL_GRAPH_FORMAT_VERSION,
        asset: graph,
    };

    let serialized = ron::to_string(&document).unwrap();
    fs::write(&path, serialized).unwrap();

    let result = load_material_graph(&path);

    assert!(result.is_err());

    fs::remove_file(path).ok();
}

#[test]
fn material_graph_batch_load_is_atomic_on_invalid_file() {
    let directory = std::env::temp_dir().join(format!(
        "monu_graph_batch_atomic_{}",
        SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
    ));

    fs::create_dir_all(&directory).unwrap();

    // Первый файл — корректный граф.
    let valid_graph = MaterialGraphAsset::empty("M_Valid");

    save_material_graph(
        directory.join("A_Valid.mmat"),
        &valid_graph,
    )
        .unwrap();

    // Второй файл — граф с повреждённой схемой.
    let mut invalid_graph = MaterialGraphAsset::empty("M_Invalid");

    let output = invalid_graph.nodes
        .iter_mut()
        .find(|node| matches!(
            &node.kind,
            super::super::graph::MaterialNodeKind::Output
        ))
        .unwrap();

    output.inputs.pop();

    let invalid_document = MaterialGraphDocument {
        format_version: MATERIAL_GRAPH_FORMAT_VERSION,
        asset: invalid_graph,
    };

    let serialized = ron::to_string(&invalid_document).unwrap();

    fs::write(
        directory.join("Z_Invalid.mmat"),
        serialized,
    )
        .unwrap();

    let mut library = MaterialLibrary::default();

    let result = load_materials_into_library(
        &directory,
        &mut library,
    );

    assert!(result.is_err());

    // Даже корректный первый файл не должен попасть в библиотеку.
    assert!(!library.graphs.contains_key("M_Valid"));
    assert!(!library.graphs.contains_key("M_Invalid"));

    fs::remove_dir_all(directory).ok();
}

#[test]
fn material_graph_batch_load_rejects_duplicate_names() {
    let directory = std::env::temp_dir().join(format!(
        "monu_graph_duplicate_names_{}",
        SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
    ));

    fs::create_dir_all(&directory).unwrap();

    let graph_a = MaterialGraphAsset::empty("M_Duplicate");
    let graph_b = MaterialGraphAsset::empty("M_Duplicate");

    save_material_graph(
        directory.join("A.mmat"),
        &graph_a,
    ).unwrap();

    save_material_graph(
        directory.join("B.mmat"),
        &graph_b,
    ).unwrap();

    let mut library = MaterialLibrary::default();

    let result = load_materials_into_library(
        &directory,
        &mut library,
    );

    assert!(result.is_err());

    // Ни один из дублирующихся графов не должен зарегистрироваться.
    assert!(!library.graphs.contains_key("M_Duplicate"));

    fs::remove_dir_all(directory).ok();
}

#[test]
fn material_graph_repeated_registration_preserves_existing_asset() {
    let directory = std::env::temp_dir().join(format!(
        "monu_graph_repeated_load_{}",
        SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
    ));

    fs::create_dir_all(&directory).unwrap();

    let mut original = MaterialGraphAsset::empty("M_Test");
    original.name = "M_Test".into();

    save_material_graph(
        directory.join("M_Test.mmat"),
        &original,
    ).unwrap();

    let mut library = MaterialLibrary::default();

    let first_load = load_materials_into_library(
        &directory,
        &mut library,
    );

    assert_eq!(first_load.unwrap(), 1);

    let second_load = load_materials_into_library(
        &directory,
        &mut library,
    );

    assert!(second_load.is_err());

    assert_eq!(library.graphs.len(), 1);
    assert!(library.graphs.contains_key("M_Test"));

    fs::remove_dir_all(directory).ok();
}

#[test]
fn material_graph_save_rejects_invalid_schema() {
    let path = test_path("invalid_save");

    let mut graph = MaterialGraphAsset::empty("InvalidSaveTest");

    let output = graph.nodes
        .iter_mut()
        .find(|node| matches!(
            &node.kind,
            super::super::graph::MaterialNodeKind::Output
        ))
        .unwrap();

    output.inputs.pop();

    let result = save_material_graph(&path, &graph);

    assert!(result.is_err());
    assert!(!path.exists());

    fs::remove_file(path).ok();
}
