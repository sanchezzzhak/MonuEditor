use super::*;
use crate::engine::materials::storage::{
    save_material_graph,
    save_material_instance,
};
use crate::engine::materials::graph::{
    MaterialGraphAsset,
    MaterialInstanceAsset,
};
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

fn test_directory() -> PathBuf {
    std::env::temp_dir().join(format!(
        "monu_registry_{}",
        SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
    ))
}

#[test]
fn registry_finds_nested_assets() {
    let root = test_directory();
    let graphs = root.join("Materials");
    let instances = root.join("Instances");

    let graph_dir = graphs.join("Terrain").join("Rock");
    let instance_dir = instances.join("Terrain").join("Rock");

    fs::create_dir_all(&graph_dir).unwrap();
    fs::create_dir_all(&instance_dir).unwrap();

    let graph = MaterialGraphAsset::empty("M_Rock");

    save_material_graph(
        graph_dir.join("M_Rock.mmat"),
        &graph,
    ).unwrap();

    let instance = MaterialInstanceAsset {
        name: "MI_Rock".into(),
        parent_graph: "M_Rock".into(),
        scalar_overrides: Default::default(),
        vector_overrides: Default::default(),
        textures: Vec::new(),
    };

    save_material_instance(
        instance_dir.join("MI_Rock.mmi"),
        &instance,
    ).unwrap();

    let mut registry = MaterialAssetRegistry::default();

    registry.rebuild(&graphs, &instances).unwrap();

    assert_eq!(registry.graph_count(), 1);
    assert_eq!(registry.instance_count(), 1);

    assert!(registry.graph_path("M_Rock").is_some());
    assert!(registry.instance_path("MI_Rock").is_some());

    fs::remove_dir_all(root).ok();
}

#[test]
fn failed_rebuild_preserves_previous_registry() {
    let root = test_directory();
    let graphs = root.join("Materials");
    let instances = root.join("Instances");

    fs::create_dir_all(&graphs).unwrap();
    fs::create_dir_all(&instances).unwrap();

    let graph = MaterialGraphAsset::empty("M_Original");

    save_material_graph(
        graphs.join("M_Original.mmat"),
        &graph,
    ).unwrap();

    let mut registry = MaterialAssetRegistry::default();

    registry.rebuild(&graphs, &instances).unwrap();

    assert!(registry.graph_path("M_Original").is_some());

    // Добавляем второй файл с тем же именем.
    save_material_graph(
        graphs.join("M_Duplicate.mmat"),
        &graph,
    ).unwrap();

    let result = registry.rebuild(&graphs, &instances);

    assert!(result.is_err());

    // Старый индекс должен сохраниться.
    assert_eq!(registry.graph_count(), 1);
    assert!(registry.graph_path("M_Original").is_some());

    fs::remove_dir_all(root).ok();
}

#[test]
fn registry_finds_instances_for_graph() {
    let root = test_directory();
    let graphs = root.join("Materials");
    let instances = root.join("Instances");

    fs::create_dir_all(&graphs).unwrap();
    fs::create_dir_all(&instances).unwrap();

    save_material_graph(
        graphs.join("M_Rock.mmat"),
        &MaterialGraphAsset::empty("M_Rock"),
    ).unwrap();

    for name in ["MI_Rock_B", "MI_Rock_A"] {
        let instance = MaterialInstanceAsset {
            name: name.into(),
            parent_graph: "M_Rock".into(),
            scalar_overrides: Default::default(),
            vector_overrides: Default::default(),
            textures: Vec::new(),
        };

        save_material_instance(
            instances.join(format!("{name}.mmi")),
            &instance,
        ).unwrap();
    }

    let mut registry = MaterialAssetRegistry::default();
    registry.rebuild(&graphs, &instances).unwrap();

    let result = registry.instances_for_graph("M_Rock");

    assert_eq!(result, vec!["MI_Rock_A", "MI_Rock_B"]);

    assert!(registry.instances_for_graph("M_Other").is_empty());

    let error = registry
        .unregister_graph_if_unused("M_Rock")
        .unwrap_err();

    assert_eq!(error.graph_name, "M_Rock");
    assert_eq!(
        error.instance_names,
        vec![
            "MI_Rock_A".to_string(),
            "MI_Rock_B".to_string(),
        ]
    );

    // Граф остался в Registry.
    assert!(registry.graph_path("M_Rock").is_some());

    registry.unregister_instance("MI_Rock_A");
    registry.unregister_instance("MI_Rock_B");

    let removed = registry
        .unregister_graph_if_unused("M_Rock")
        .unwrap();

    assert!(removed.is_some());
    assert!(registry.graph_path("M_Rock").is_none());

    fs::remove_dir_all(root).ok();
}

#[test]
fn registry_detects_missing_parent_graph() {
    let root = test_directory();
    let graphs = root.join("Materials");
    let instances = root.join("Instances");

    fs::create_dir_all(&graphs).unwrap();
    fs::create_dir_all(&instances).unwrap();

    let instance = MaterialInstanceAsset {
        name: "MI_Orphan".into(),
        parent_graph: "M_Missing".into(),
        scalar_overrides: Default::default(),
        vector_overrides: Default::default(),
        textures: Vec::new(),
    };

    save_material_instance(
        instances.join("MI_Orphan.mmi"),
        &instance,
    ).unwrap();

    let mut registry = MaterialAssetRegistry::default();
    registry.rebuild(&graphs, &instances).unwrap();

    let missing = registry.missing_parent_graphs();

    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].instance_name, "MI_Orphan");
    assert_eq!(missing[0].parent_graph, "M_Missing");

    fs::remove_dir_all(root).ok();
}

#[test]
fn registry_plans_graph_rename_with_dependents() {
    let root = test_directory();
    let graphs = root.join("Materials");
    let instances = root.join("Instances");

    fs::create_dir_all(&graphs).unwrap();
    fs::create_dir_all(&instances).unwrap();

    save_material_graph(
        graphs.join("M_Rock.mmat"),
        &MaterialGraphAsset::empty("M_Rock"),
    ).unwrap();

    for name in ["MI_Rock_B", "MI_Rock_A"] {
        let instance = MaterialInstanceAsset {
            name: name.into(),
            parent_graph: "M_Rock".into(),
            scalar_overrides: Default::default(),
            vector_overrides: Default::default(),
            textures: Vec::new(),
        };

        save_material_instance(
            instances.join(format!("{name}.mmi")),
            &instance,
        ).unwrap();
    }

    let mut registry = MaterialAssetRegistry::default();
    registry.rebuild(&graphs, &instances).unwrap();

    let plan = registry
        .plan_graph_rename("M_Rock", "M_Stone")
        .unwrap();

    assert_eq!(plan.old_name, "M_Rock");
    assert_eq!(plan.new_name, "M_Stone");

    assert_eq!(
        plan.graph_path,
        graphs.join("M_Rock.mmat")
    );

    assert_eq!(
        plan.new_graph_path,
        graphs.join("M_Stone.mmat")
    );

    assert_eq!(
        plan.dependent_instances
        .iter()
        .map(|item| item.instance_name.as_str())
        .collect::<Vec<_>>(),
        vec!["MI_Rock_A", "MI_Rock_B"]
    );

    // План не должен изменять Registry.
    assert!(registry.graph_path("M_Rock").is_some());
    assert!(registry.graph_path("M_Stone").is_none());

    // Файлы также остаются на прежних местах.
    assert!(graphs.join("M_Rock.mmat").exists());
    assert!(!graphs.join("M_Stone.mmat").exists());

    fs::remove_dir_all(root).ok();
}

#[test]
fn registry_rejects_graph_rename_to_existing_name() {
    let root = test_directory();
    let graphs = root.join("Materials");
    let instances = root.join("Instances");

    fs::create_dir_all(&graphs).unwrap();
    fs::create_dir_all(&instances).unwrap();

    save_material_graph(
        graphs.join("M_Rock.mmat"),
        &MaterialGraphAsset::empty("M_Rock"),
    ).unwrap();

    save_material_graph(
        graphs.join("M_Stone.mmat"),
        &MaterialGraphAsset::empty("M_Stone"),
    ).unwrap();

    let mut registry = MaterialAssetRegistry::default();
    registry.rebuild(&graphs, &instances).unwrap();

    let result = registry.plan_graph_rename("M_Rock", "M_Stone");

    assert!(result.is_err());

    assert!(registry.graph_path("M_Rock").is_some());
    assert!(registry.graph_path("M_Stone").is_some());

    fs::remove_dir_all(root).ok();
}

#[test]
fn registry_renames_graph_and_updates_dependents() {
    let root = test_directory();
    let graphs = root.join("Materials");
    let instances = root.join("Instances");

    fs::create_dir_all(&graphs).unwrap();
    fs::create_dir_all(&instances).unwrap();

    save_material_graph(
        graphs.join("M_Rock.mmat"),
        &MaterialGraphAsset::empty("M_Rock"),
    ).unwrap();

    for name in ["MI_Rock_A", "MI_Rock_B"] {
        let instance = MaterialInstanceAsset {
            name: name.into(),
            parent_graph: "M_Rock".into(),
            scalar_overrides: Default::default(),
            vector_overrides: Default::default(),
            textures: Vec::new(),
        };

        save_material_instance(
            instances.join(format!("{name}.mmi")),
            &instance,
        ).unwrap();
    }

    let mut registry = MaterialAssetRegistry::default();
    registry.rebuild(&graphs, &instances).unwrap();

    let plan = registry.rename_graph("M_Rock", "M_Stone").unwrap();

    assert_eq!(plan.old_name, "M_Rock");
    assert_eq!(plan.new_name, "M_Stone");

    assert!(registry.graph_path("M_Rock").is_none());
    assert!(registry.graph_path("M_Stone").is_some());

    assert!(!graphs.join("M_Rock.mmat").exists());
    assert!(graphs.join("M_Stone.mmat").exists());

    let graph = load_material_graph(graphs.join("M_Stone.mmat")).unwrap();
    assert_eq!(graph.name, "M_Stone");

    for name in ["MI_Rock_A", "MI_Rock_B"] {
        let instance = load_material_instance(
            instances.join(format!("{name}.mmi"))
        ).unwrap();

        assert_eq!(instance.parent_graph, "M_Stone");
    }

    assert_eq!(
        registry.instances_for_graph("M_Stone"),
        vec!["MI_Rock_A", "MI_Rock_B"]
    );

    assert!(registry.instances_for_graph("M_Rock").is_empty());

    fs::remove_dir_all(root).ok();
}
