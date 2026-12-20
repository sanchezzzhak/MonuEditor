use super::*;
use crate::engine::materials::graph::MaterialNodeKind;

#[test]
fn graph_ir_compiles_valid_graph() {
    let mut graph = MaterialGraphAsset::empty("GraphTest");

    graph.add_node(
        [100.0, 100.0],
        MaterialNodeKind::ConstFloat(0.5),
    );

    let ir = MaterialGraphIR::from_graph(&graph)
        .expect("Graph should compile");

    assert_eq!(ir.name, "GraphTest");
    assert_eq!(ir.version, MATERIAL_IR_VERSION);
    assert_eq!(ir.instructions.len(), graph.nodes.len());
}

#[test]
fn graph_ir_preserves_node_parameters() {
    let mut graph = MaterialGraphAsset::empty("Parameters");

    let node_id = graph.add_node(
        [100.0, 100.0],
        MaterialNodeKind::ScalarParam {
            name: "Roughness".into(),
            default: 0.5,
            min: 0.0,
            max: 1.0,
        },
    );

    let ir = MaterialGraphIR::from_graph(&graph).unwrap();

    let instruction = ir.instructions
        .iter()
        .find(|instruction| instruction.node_id == node_id)
        .unwrap();

    assert!(matches!(
        &instruction.kind,
        IrInstructionKind::ScalarParam {
            name,
            default,
            min,
            max,
        } if name == "Roughness"
        && *default == 0.5
        && *min == 0.0
        && *max == 1.0
    ));
}

#[test]
fn graph_ir_rejects_invalid_graph() {
    let mut graph = MaterialGraphAsset::empty("Invalid");
    graph.nodes.clear();

    assert!(MaterialGraphIR::from_graph(&graph).is_err());
}

#[test]
fn graph_ir_places_dependencies_before_consumers() {
    let mut graph = MaterialGraphAsset::empty("OrderTest");

    let constant = graph.add_node(
        [100.0, 100.0],
        MaterialNodeKind::ConstFloat(0.5),
    );

    let add = graph.add_node(
        [200.0, 100.0],
        MaterialNodeKind::Add,
    );

    let source = graph.nodes.iter()
        .find(|node| node.id == constant)
        .unwrap()
        .outputs[0].id;

    let target = graph.nodes.iter()
        .find(|node| node.id == add)
        .unwrap()
        .inputs[0].id;

    graph.try_connect(constant, source, add, target).unwrap();

    let ir = MaterialGraphIR::from_graph(&graph).unwrap();

    let constant_index = ir.instructions.iter()
        .position(|instruction| instruction.node_id == constant)
        .unwrap();

    let add_index = ir.instructions.iter()
        .position(|instruction| instruction.node_id == add)
        .unwrap();

    assert!(constant_index < add_index);
}



#[test]
fn optimizer_folds_constant_add() {
    let mut graph = MaterialGraphAsset::empty("FoldAdd");

    let a = graph.add_node(
        [0.0, 0.0],
        MaterialNodeKind::ConstVec3([0.25, 0.25, 0.25]),
    );

    let b = graph.add_node(
        [0.0, 100.0],
        MaterialNodeKind::ConstVec3([0.75, 0.75, 0.75]),
    );

    let add = graph.add_node(
        [200.0, 50.0],
        MaterialNodeKind::Add,
    );

    let a_pin = graph.nodes.iter()
        .find(|node| node.id == a)
        .unwrap()
        .outputs[0].id;

    let b_pin = graph.nodes.iter()
        .find(|node| node.id == b)
        .unwrap()
        .outputs[0].id;

    let add_inputs: Vec<_> = graph.nodes.iter()
        .find(|node| node.id == add)
        .unwrap()
        .inputs.iter()
        .map(|pin| pin.id)
        .collect();

    graph.try_connect(a, a_pin, add, add_inputs[0]).unwrap();
    graph.try_connect(b, b_pin, add, add_inputs[1]).unwrap();

    let output = graph.nodes.iter()
        .find(|node| matches!(&node.kind, MaterialNodeKind::Output))
        .unwrap();

    let output_pin = output.inputs[0].id;

    let add_output = graph.nodes.iter()
        .find(|node| node.id == add)
        .unwrap()
        .outputs[0].id;

    graph.try_connect(add, add_output, output.id, output_pin).unwrap();

    let mut ir = MaterialGraphIR::from_graph(&graph).unwrap();

    let stats = ir.optimize();

    assert_eq!(stats.constants_folded, 1);
    assert_eq!(stats.instructions_removed, 2);

    let folded = ir.instructions.iter()
        .find(|instruction| instruction.node_id == add)
        .unwrap();

    assert!(matches!(
        folded.kind,
        IrInstructionKind::ConstVec3(value)
        if value.iter().all(|component| (*component - 1.0).abs() < 0.0001)
    ));

    assert_eq!(ir.instructions.len(), 2);
}

#[test]
fn material_ir_builds_from_empty_stack() {
    let stack = MaterialLayerStack::default();

    let ir = MaterialIR::from_layer_stack("Test", &stack)
        .expect("IR should build");

    assert_eq!(ir.version, MATERIAL_IR_VERSION);
    assert_eq!(ir.name, "Test");
    assert!(ir.layers.is_empty());
}

#[test]
fn material_ir_excludes_disabled_layers() {
    let mut stack = MaterialLayerStack::default();

    let first = stack.add_layer("Grass").unwrap();
    let second = stack.add_layer("Rock").unwrap();

    stack.get_layer_mut(second).unwrap().enabled = false;

    let ir = MaterialIR::from_layer_stack("Terrain", &stack)
        .expect("IR should build");

    assert_eq!(ir.layers.len(), 1);
    assert_eq!(ir.layers[0].id, first);
    assert_eq!(ir.layers[0].name, "Grass");
}

#[test]
fn material_ir_rejects_invalid_stack() {
    let mut stack = MaterialLayerStack::default();

    stack.add_layer("Grass").unwrap();
    stack.get_layer_mut(0).unwrap().uv_scale = [f32::NAN, 1.0];

    let result = MaterialIR::from_layer_stack("Terrain", &stack);

    assert!(result.is_err());
}

#[test]
fn optimizer_removes_unused_instructions() {
    let mut graph = MaterialGraphAsset::empty("DeadCode");

    graph.add_node(
        [100.0, 100.0],
        MaterialNodeKind::ConstFloat(0.5),
    );

    let mut ir = MaterialGraphIR::from_graph(&graph).unwrap();

    let stats = ir.optimize();

    assert_eq!(stats.constants_folded, 0);
    assert_eq!(stats.instructions_removed, 1);
    assert_eq!(ir.instructions.len(), 1);

    assert!(matches!(
        ir.instructions[0].kind,
        IrInstructionKind::Output
    ));
}
