
use monu::engine::materials::{
    MaterialGraphAsset,
    MaterialInstanceAsset,
    MaterialLibrary,
};
use monu::engine::materials::storage::{
    load_instances_into_library,
    save_material_instance,
};

use std::fs;
use std::path::{Path, PathBuf};

fn main() -> anyhow::Result<()> {
    let root = PathBuf::from("target/monu_stage6h");

    if root.exists() {
        fs::remove_dir_all(&root)?;
    }

    fs::create_dir_all(&root)?;

    println!("[Stage 6H] Starting Storage validation tests.");

    test_corrupted_file(&root)?;
    test_missing_parent_graph(&root)?;
    test_invalid_parameter(&root)?;
    test_duplicate_names(&root)?;
    test_existing_name_collision(&root)?;
    test_atomic_batch_loading(&root)?;

    println!();
    println!("[Stage 6H] ALL TESTS PASSED.");
    println!("[Stage 6H] Storage validation is successful.");

    Ok(())
}

fn create_library() -> MaterialLibrary {
    let mut library = MaterialLibrary::default();

    let graph = MaterialGraphAsset::preset_default_pbr();

    library.graphs.insert(graph.name.clone(), graph);

    library
}

fn create_instance(name: &str) -> MaterialInstanceAsset {
    let mut instance = MaterialInstanceAsset {
        name: name.into(),
        parent_graph: "M_DefaultPbr".into(),
        scalar_overrides: Default::default(),
        vector_overrides: Default::default(),
        textures: Vec::new(),
    };

    instance
        .vector_overrides
        .insert("BaseTint".into(), [1.0, 0.1, 0.1]);

    instance
        .scalar_overrides
        .insert("Roughness".into(), 0.5);

    instance
}

fn save(
    directory: &Path,
    filename: &str,
    instance: &MaterialInstanceAsset,
) -> anyhow::Result<()> {
    save_material_instance(
        directory.join(filename),
        instance,
    )?;

    Ok(())
}

fn assert_failed_without_changes(
    directory: &Path,
    library: &mut MaterialLibrary,
    test_name: &str,
) -> anyhow::Result<()> {
    let result = load_instances_into_library(directory, library);

    if result.is_ok() {
        anyhow::bail!(
            "[Stage 6H] FAIL: {} unexpectedly succeeded.",
            test_name
        );
    }

    if !library.instances.is_empty() {
        anyhow::bail!(
            "[Stage 6H] FAIL: {} partially modified the library.",
            test_name
        );
    }

    println!(
        "[Stage 6H] PASS: {} rejected without modifying library.",
        test_name
    );

    Ok(())
}

// Тест 1: повреждённый RON-файл.
fn test_corrupted_file(root: &Path) -> anyhow::Result<()> {
    let directory = root.join("01_corrupted");
    fs::create_dir_all(&directory)?;

    fs::write(
        directory.join("Broken.mmi"),
        "this is not a valid RON document",
    )?;

    let mut library = create_library();

    assert_failed_without_changes(
        &directory,
        &mut library,
        "Corrupted file",
    )
}

// Тест 2: ссылка на отсутствующий Material Graph.
fn test_missing_parent_graph(root: &Path) -> anyhow::Result<()> {
    let directory = root.join("02_missing_graph");
    fs::create_dir_all(&directory)?;

    let mut instance = create_instance("MI_MissingGraph");
    instance.parent_graph = "M_GraphThatDoesNotExist".into();

    save(&directory, "MissingGraph.mmi", &instance)?;

    let mut library = create_library();

    assert_failed_without_changes(
        &directory,
        &mut library,
        "Missing parent graph",
    )
}

// Тест 3: недопустимое значение параметра.
fn test_invalid_parameter(root: &Path) -> anyhow::Result<()> {
    let directory = root.join("03_invalid_parameter");
    fs::create_dir_all(&directory)?;

    let mut instance = create_instance("MI_InvalidRoughness");

    // Допустимый диапазон Roughness: 0.05..=1.0.
    instance
        .scalar_overrides
        .insert("Roughness".into(), 5.0);

    save(&directory, "InvalidRoughness.mmi", &instance)?;

    let mut library = create_library();

    assert_failed_without_changes(
        &directory,
        &mut library,
        "Invalid parameter",
    )
}

// Тест 4: два файла с одинаковым внутренним именем.
fn test_duplicate_names(root: &Path) -> anyhow::Result<()> {
    let directory = root.join("04_duplicate_names");
    fs::create_dir_all(&directory)?;

    let first = create_instance("MI_Duplicate");
    let second = create_instance("MI_Duplicate");

    save(&directory, "First.mmi", &first)?;
    save(&directory, "Second.mmi", &second)?;

    let mut library = create_library();

    assert_failed_without_changes(
        &directory,
        &mut library,
        "Duplicate names",
    )
}

// Тест 5: имя уже занято в MaterialLibrary.
fn test_existing_name_collision(root: &Path) -> anyhow::Result<()> {
    let directory = root.join("05_existing_name");
    fs::create_dir_all(&directory)?;

    let instance = create_instance("MI_AlreadyRegistered");

    save(&directory, "AlreadyRegistered.mmi", &instance)?;

    let mut library = create_library();

    library.instances.insert(
        instance.name.clone(),
        instance.clone(),
    );

    let result = load_instances_into_library(&directory, &mut library);

    if result.is_ok() {
        anyhow::bail!(
            "[Stage 6H] FAIL: existing name collision was accepted."
        );
    }

    if library.instances.len() != 1 {
        anyhow::bail!(
            "[Stage 6H] FAIL: existing library entry was modified."
        );
    }

    println!(
        "[Stage 6H] PASS: Existing name collision rejected."
    );

    Ok(())
}

// Тест 6: корректный файл рядом с некорректным.
// Ни один из них не должен попасть в библиотеку.
fn test_atomic_batch_loading(root: &Path) -> anyhow::Result<()> {
    let directory = root.join("06_atomic_batch");
    fs::create_dir_all(&directory)?;

    let valid = create_instance("MI_ValidInBatch");

    save(&directory, "01_Valid.mmi", &valid)?;

    let mut invalid = create_instance("MI_InvalidInBatch");
    invalid.parent_graph = "M_MissingGraph".into();

    save(&directory, "02_Invalid.mmi", &invalid)?;

    let mut library = create_library();

    assert_failed_without_changes(
        &directory,
        &mut library,
        "Atomic batch loading",
    )
}
