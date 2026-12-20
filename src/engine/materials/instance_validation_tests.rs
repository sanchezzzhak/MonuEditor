use super::*;
use std::collections::HashMap;

fn test_graph() -> MaterialGraphAsset {
    let mut graph = MaterialGraphAsset::empty("TestMaterial");

    graph.add_node(
        [100.0, 100.0],
        MaterialNodeKind::ScalarParam {
            name: "Roughness".into(),
            default: 0.5,
            min: 0.0,
            max: 1.0,
        },
    );

    graph.add_node(
        [200.0, 100.0],
        MaterialNodeKind::VectorParam {
            name: "Tint".into(),
            default: [1.0, 1.0, 1.0],
        },
    );

    graph
}

fn test_instance() -> MaterialInstanceAsset {
    MaterialInstanceAsset {
        name: "TestInstance".into(),
        parent_graph: "TestMaterial".into(),
        scalar_overrides: HashMap::new(),
        vector_overrides: HashMap::new(),
        textures: Vec::new(),
    }
}

#[test]
fn valid_instance_has_no_diagnostics() {
    let graph = test_graph();
    let mut instance = test_instance();

    instance.scalar_overrides.insert("Roughness".into(), 0.8);
    instance.vector_overrides.insert(
        "Tint".into(),
        [0.5, 0.7, 1.0],
    );

    assert!(
        validate_material_instance(&instance, &graph).is_empty()
    );
}

#[test]
fn rejects_scalar_outside_range() {
    let graph = test_graph();
    let mut instance = test_instance();

    instance.scalar_overrides.insert("Roughness".into(), 2.0);

    let diagnostics = validate_material_instance(&instance, &graph);

    assert!(!diagnostics.is_empty());
}

#[test]
fn rejects_unknown_parameter() {
    let graph = test_graph();
    let mut instance = test_instance();

    instance.scalar_overrides.insert("Unknown".into(), 0.5);

    let diagnostics = validate_material_instance(&instance, &graph);

    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.message.contains("Unknown scalar parameter")
    }));
}

#[test]
fn rejects_wrong_parameter_type() {
    let graph = test_graph();
    let mut instance = test_instance();

    instance.scalar_overrides.insert("Tint".into(), 0.5);

    let diagnostics = validate_material_instance(&instance, &graph);

    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.message.contains("not a Scalar parameter")
    }));
}

#[test]
fn rejects_non_finite_vector_values() {
    let graph = test_graph();
    let mut instance = test_instance();

    instance.vector_overrides.insert(
        "Tint".into(),
        [1.0, f32::NAN, 1.0],
    );

    let diagnostics = validate_material_instance(&instance, &graph);

    assert!(!diagnostics.is_empty());
}


#[test]
fn resolves_default_values_without_overrides() {
    let graph = test_graph();
    let instance = test_instance();

    let resolved = resolve_material_instance(&instance, &graph)
        .expect("Instance should resolve");

    assert_eq!(resolved.scalars.get("Roughness"), Some(&0.5));
    assert_eq!(
        resolved.vectors.get("Tint"),
        Some(&[1.0, 1.0, 1.0])
    );
}

#[test]
fn instance_overrides_default_values() {
    let graph = test_graph();
    let mut instance = test_instance();

    instance.scalar_overrides.insert("Roughness".into(), 0.8);
    instance.vector_overrides.insert(
        "Tint".into(),
        [0.2, 0.4, 0.6],
    );

    let resolved = resolve_material_instance(&instance, &graph)
        .expect("Instance should resolve");

    assert_eq!(resolved.scalars.get("Roughness"), Some(&0.8));
    assert_eq!(
        resolved.vectors.get("Tint"),
        Some(&[0.2, 0.4, 0.6])
    );
}

#[test]
fn resolving_instance_does_not_modify_parent_graph() {
    let graph = test_graph();
    let original_node_count = graph.nodes.len();
    let mut instance = test_instance();

    instance.scalar_overrides.insert("Roughness".into(), 0.8);

    let _resolved = resolve_material_instance(&instance, &graph)
        .expect("Instance should resolve");

    assert_eq!(graph.nodes.len(), original_node_count);

    let roughness = graph.nodes.iter().find(|node| {
        matches!(
            &node.kind,
            MaterialNodeKind::ScalarParam { name, .. }
            if name == "Roughness"
        )
    }).unwrap();

    if let MaterialNodeKind::ScalarParam { default, .. } = &roughness.kind {
        assert_eq!(*default, 0.5);
    } else {
        panic!("Expected ScalarParam");
    }
}
