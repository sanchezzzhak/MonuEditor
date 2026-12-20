use super::*;
use crate::engine::materials::graph::{MaterialGraphAsset, MaterialNodeKind};
use crate::engine::materials::ir::MaterialGraphIR;

#[test]
fn generates_wgsl_for_constant_material() {
    let mut graph = MaterialGraphAsset::empty("WgslTest");
    let color = graph.add_node(
        [0.0, 0.0],
        MaterialNodeKind::ConstVec3([0.8, 0.3, 0.1]),
    );

    let color_pin = graph.nodes.iter()
        .find(|node| node.id == color)
        .unwrap()
        .outputs[0].id;
    let output = graph.nodes[0].id;
    let output_pin = graph.nodes[0].inputs[0].id;

    graph.try_connect(color, color_pin, output, output_pin).unwrap();

    let ir = MaterialGraphIR::from_graph(&graph).unwrap();
    let wgsl = WgslGenerator::generate(&ir)
        .expect("WGSL generation should succeed");

    assert!(wgsl.contains("struct MonuMaterialInput"));
    assert!(wgsl.contains("struct MonuMaterialParameters"));
    assert!(wgsl.contains("struct MonuMaterialOutput"));
    assert!(wgsl.contains("monu_evaluate_material"));
    assert!(wgsl.contains("vec3<f32>(0.8, 0.3, 0.1)"));
}

#[test]
fn rejects_unsupported_texture_nodes() {
    let mut graph = MaterialGraphAsset::empty("Unsupported");
    let texture_node = graph.add_node(
        [100.0, 100.0],
        MaterialNodeKind::Texture2DSample { uv_scale: 1.0 },
    );
    let output_node = graph.nodes.iter()
        .find(|node| matches!(node.kind, MaterialNodeKind::Output))
        .unwrap();
    let texture_output = graph.nodes.iter()
        .find(|node| node.id == texture_node)
        .unwrap()
        .outputs[0].id;
    let base_color_input = output_node.inputs[0].id;

    graph.try_connect(
        texture_node,
        texture_output,
        output_node.id,
        base_color_input,
    ).unwrap();

    let ir = MaterialGraphIR::from_graph(&graph).unwrap();
    let result = WgslGenerator::generate(&ir);

    assert!(matches!(
        result,
        Err(WgslGenerationError::UnsupportedNode {
            kind: "Texture2DSample",
            ..
        })
    ));
}

#[test]
fn generates_uniform_parameter_references() {
    let mut graph = MaterialGraphAsset::empty("ParameterTest");
    let color = graph.add_node(
        [100.0, 100.0],
        MaterialNodeKind::VectorParam {
            name: "Tint".into(),
            default: [1.0, 0.5, 0.25],
        },
    );
    let roughness = graph.add_node(
        [100.0, 200.0],
        MaterialNodeKind::ScalarParam {
            name: "Roughness".into(),
            default: 0.5,
            min: 0.0,
            max: 1.0,
        },
    );

    let color_pin = graph.nodes.iter()
        .find(|node| node.id == color)
        .unwrap()
        .outputs[0].id;
    let roughness_pin = graph.nodes.iter()
        .find(|node| node.id == roughness)
        .unwrap()
        .outputs[0].id;
    let output = graph.nodes.iter()
        .find(|node| matches!(node.kind, MaterialNodeKind::Output))
        .unwrap();
    let output_id = output.id;
    let base_color_pin = output.inputs[0].id;
    let roughness_output_pin = output.inputs[1].id;

    graph.try_connect(color, color_pin, output_id, base_color_pin).unwrap();
    graph.try_connect(
        roughness,
        roughness_pin,
        output_id,
        roughness_output_pin,
    ).unwrap();

    let ir = MaterialGraphIR::from_graph(&graph).unwrap();
    let generated = WgslGenerator::generate_with_layout(&ir)
        .expect("WGSL generation should succeed");

    assert!(generated.source.contains("params.vectors[0].xyz"));
    assert!(generated.source.contains("params.scalars[0][0]"));
    assert_eq!(generated.parameters.vector_slots.get("Tint"), Some(&0));
    assert_eq!(generated.parameters.scalar_slots.get("Roughness"), Some(&0));
}

