use super::*;

#[test]
fn paint_stroke_rejects_empty_points() {
    let stroke = PaintStroke {
        settings: PaintBrushSettings::default(),
        points: Vec::new(),
    };

    assert!(!stroke.is_valid());
}

#[test]
fn paint_stroke_rejects_invalid_brush_settings() {
    let mut settings = PaintBrushSettings::default();
    settings.radius = 0.0;

    let stroke = PaintStroke {
        settings,
        points: vec![
            PaintStrokePoint {
                uv: [0.5, 0.5],
                pressure: 1.0,
            },
        ],
    };

    assert!(!stroke.is_valid());
}

#[test]
fn paint_stroke_rejects_invalid_points() {
    let stroke = PaintStroke {
        settings: PaintBrushSettings::default(),
        points: vec![
            PaintStrokePoint {
                uv: [1.5, 0.5],
                pressure: 1.0,
            },
        ],
    };

    assert!(!stroke.is_valid());
}

#[test]
fn layer_stack_rejects_empty_texture_slot_label() {
    let mut layer = test_layer(1, "Grass");

    layer.textures.base_color = Some(LayerTextureSlot {
        label: "  ".into(),
        path: None,
        fallback_tint: [1.0, 1.0, 1.0],
    });

    let mut stack = MaterialLayerStack::default();
    stack.layers.push(layer);

    assert!(stack.validate().iter().any(|diagnostic| {
        diagnostic.code == LayerStackDiagnosticCode::InvalidTextureLabel
    }));
}

#[test]
fn layer_stack_serde_round_trip_preserves_data() {
    let mut stack = MaterialLayerStack::default();

    let grass = stack.add_layer("Grass").unwrap();
    let mut rock = test_layer(100, "Rock");

    rock.triplanar = true;
    rock.uv_scale = [2.0, 3.0];
    rock.masks.push(test_mask(
        LayerMaskSource::Height {
            min: 10.0,
            max: 100.0,
        },
        MaskCombineMode::Max,
    ));

    stack.layers.push(rock);

    let serialized = serde_json::to_string(&stack).unwrap();
    let restored: MaterialLayerStack =
        serde_json::from_str(&serialized).unwrap();

    assert_eq!(restored, stack);
    assert_eq!(restored.get_layer(grass).unwrap().name, "Grass");
    assert!(restored.is_valid());
}

#[test]
fn layer_mask_deserialization_defaults_legacy_fields() {
    let mask = test_mask(
        LayerMaskSource::Paint { texture: None },
        MaskCombineMode::Max,
    );

    let mut value = serde_json::to_value(&mask).unwrap();

    let object = value.as_object_mut().unwrap();
    object.remove("combine_mode");
    object.remove("curve");

    let restored: LayerMask = serde_json::from_value(value).unwrap();

    assert_eq!(restored.combine_mode, MaskCombineMode::Multiply);
    assert_eq!(restored.curve, MaskCurve::default());
    assert!(restored.curve.is_valid());
}


#[test]
fn layer_stack_invalid_operations_do_not_mutate_stack() {
    let mut stack = MaterialLayerStack::default();

    let grass = stack.add_layer("Grass").unwrap();
    let rock = stack.add_layer("Rock").unwrap();
    let snow = stack.add_layer("Snow").unwrap();

    // Удаление несуществующего слоя.
    let before = stack.clone();

    assert_eq!(
        stack.remove_layer(999),
        Err(MaterialLayerStackError::LayerNotFound(999))
    );
    assert_eq!(stack, before);

    // Перемещение несуществующего слоя.
    assert_eq!(
        stack.move_layer(999, 0),
        Err(MaterialLayerStackError::LayerNotFound(999))
    );
    assert_eq!(stack, before);

    // Индекс равен длине стека — недопустим.
    assert_eq!(
        stack.move_layer(grass, stack.layers.len()),
        Err(MaterialLayerStackError::IndexOutOfBounds {
            index: 3,
            len: 3,
        })
    );
    assert_eq!(stack, before);

    // Индекс за пределами стека.
    assert_eq!(
        stack.move_layer(rock, 10),
        Err(MaterialLayerStackError::IndexOutOfBounds {
            index: 10,
            len: 3,
        })
    );
    assert_eq!(stack, before);

    assert!(stack.get_layer(grass).is_some());
    assert!(stack.get_layer(rock).is_some());
    assert!(stack.get_layer(snow).is_some());
}

#[test]
fn add_layer_capacity_error_does_not_mutate_stack() {
    let mut stack = MaterialLayerStack::default();

    for i in 0..MAX_MATERIAL_LAYERS {
        stack.add_layer(format!("Layer {i}")).unwrap();
    }

    let next_id_before = stack.next_id;
    let ids_before: Vec<_> = stack.layers.iter().map(|layer| layer.id).collect();

    assert_eq!(
        stack.add_layer("Extra"),
        Err(MaterialLayerStackError::CapacityReached)
    );

    assert_eq!(stack.next_id, next_id_before);
    assert_eq!(
        stack.layers.iter().map(|layer| layer.id).collect::<Vec<_>>(),
        ids_before
    );
}

#[test]
fn add_layer_handles_id_collision_and_wraparound() {
    let mut stack = MaterialLayerStack {
        layers: vec![
            test_layer(u32::MAX, "Max"),
            test_layer(0, "Zero"),
        ],
        next_id: u32::MAX,
    };

    let added = stack.add_layer("New").unwrap();

    assert_eq!(added, 1);
    assert_eq!(stack.next_id, 2);
    assert!(stack.is_valid());
}

#[test]
fn try_connect_replaces_existing_link_and_preserves_other_inputs() {
    let mut graph = MaterialGraphAsset::empty("ReplaceConnection");

    let source_a = graph.add_node(
        [0.0, 0.0],
        MaterialNodeKind::ConstFloat(1.0),
    );
    let source_b = graph.add_node(
        [0.0, 100.0],
        MaterialNodeKind::ConstFloat(2.0),
    );
    let target = graph.add_node(
        [200.0, 0.0],
        MaterialNodeKind::Add,
    );

    let output = |graph: &MaterialGraphAsset, id: NodeId| {
        graph.nodes.iter()
        .find(|n| n.id == id)
        .unwrap()
        .outputs[0].id
    };

    let input = |graph: &MaterialGraphAsset, id: NodeId, index: usize| {
        graph.nodes.iter()
        .find(|n| n.id == id)
        .unwrap()
        .inputs[index].id
    };

    let source_a_pin = output(&graph, source_a);
    let source_b_pin = output(&graph, source_b);
    let target_input_0 = input(&graph, target, 0);
    let target_input_1 = input(&graph, target, 1);

    // Первоначальные подключения.
    graph.try_connect(
        source_a,
        source_a_pin,
        target,
        target_input_0,
    ).unwrap();

    graph.try_connect(
        source_a,
        source_a_pin,
        target,
        target_input_1,
    ).unwrap();

    // Имитируем повреждённый граф с дублирующей связью.
    graph.links.push(MaterialLink {
        from_node: source_a,
        from_pin: source_a_pin,
        to_node: target,
        to_pin: target_input_0,
    });

    // Новое подключение должно заменить все старые связи этого входа.
    graph.try_connect(
        source_b,
        source_b_pin,
        target,
        target_input_0,
    ).unwrap();

    let input_0_links: Vec<_> = graph.links.iter()
        .filter(|link| {
            link.to_node == target && link.to_pin == target_input_0
        })
        .collect();

    assert_eq!(input_0_links.len(), 1);
    assert_eq!(input_0_links[0].from_node, source_b);
    assert_eq!(input_0_links[0].from_pin, source_b_pin);

    // Подключение второго входа должно сохраниться.
    let input_1_links: Vec<_> = graph.links.iter()
        .filter(|link| {
            link.to_node == target && link.to_pin == target_input_1
        })
        .collect();

    assert_eq!(input_1_links.len(), 1);
    assert_eq!(input_1_links[0].from_node, source_a);

    assert_eq!(graph.links.len(), 2);
}

#[test]
fn try_connect_rejects_ambiguous_pin_ids_without_mutating_links() {
    let mut graph = MaterialGraphAsset::empty("AmbiguousPins");

    let source = graph.add_node([0.0, 0.0], MaterialNodeKind::Add);
    let target = graph.add_node([100.0, 0.0], MaterialNodeKind::Add);

    let source_pin = graph.nodes.iter()
        .find(|n| n.id == source)
        .unwrap()
        .outputs[0].id;

    let target_pin = graph.nodes.iter()
        .find(|n| n.id == target)
        .unwrap()
        .inputs[0].id;

    // Source: один ID одновременно у входа и выхода.
    graph.nodes.iter_mut()
        .find(|n| n.id == source)
        .unwrap()
        .inputs[0].id = source_pin;

    assert_eq!(
        graph.try_connect(source, source_pin, target, target_pin),
        Err(GraphConnectError::AmbiguousPinId(source_pin))
    );

    // Target: один ID одновременно у входа и выхода.
    graph.nodes.iter_mut()
        .find(|n| n.id == source)
        .unwrap()
        .inputs[0].id = u32::MAX;

    graph.nodes.iter_mut()
        .find(|n| n.id == target)
        .unwrap()
        .outputs[0].id = target_pin;

    assert_eq!(
        graph.try_connect(source, source_pin, target, target_pin),
        Err(GraphConnectError::AmbiguousPinId(target_pin))
    );

    assert!(graph.links.is_empty());
}

#[test]
fn try_connect_rejects_missing_and_stale_ids_without_mutating_links() {
    let mut graph = MaterialGraphAsset::empty("StaleIds");

    let source = graph.add_node([0.0, 0.0], MaterialNodeKind::Add);
    let target = graph.add_node([100.0, 0.0], MaterialNodeKind::Add);
    let another_target = graph.add_node([200.0, 0.0], MaterialNodeKind::Add);

    let output = |graph: &MaterialGraphAsset, id| {
        graph.nodes.iter()
        .find(|node| node.id == id)
        .unwrap()
        .outputs[0].id
    };

    let input = |graph: &MaterialGraphAsset, id| {
        graph.nodes.iter()
        .find(|node| node.id == id)
        .unwrap()
        .inputs[0].id
    };

    graph.try_connect(
        source,
        output(&graph, source),
        target,
        input(&graph, target),
    ).unwrap();

    let links_before = graph.links.iter()
        .map(|link| (
            link.from_node,
            link.from_pin,
            link.to_node,
            link.to_pin,
        ))
        .collect::<Vec<_>>();

    assert_eq!(
        graph.try_connect(
            u32::MAX,
            output(&graph, source),
            another_target,
            input(&graph, another_target),
        ),
        Err(GraphConnectError::MissingSourceNode)
    );

    assert_eq!(
        graph.try_connect(
            source,
            output(&graph, source),
            u32::MAX,
            input(&graph, another_target),
        ),
        Err(GraphConnectError::MissingTargetNode)
    );

    assert_eq!(
        graph.try_connect(
            source,
            u32::MAX,
            another_target,
            input(&graph, another_target),
        ),
        Err(GraphConnectError::MissingSourcePin)
    );

    assert_eq!(
        graph.try_connect(
            source,
            output(&graph, source),
            another_target,
            u32::MAX,
        ),
        Err(GraphConnectError::MissingTargetPin)
    );

    let links_after = graph.links.iter()
        .map(|link| (
            link.from_node,
            link.from_pin,
            link.to_node,
            link.to_pin,
        ))
        .collect::<Vec<_>>();

    assert_eq!(links_after, links_before);
}

#[test]
fn try_connect_rejects_pins_with_wrong_direction() {
    let mut graph = MaterialGraphAsset::empty("WrongPinDirection");

    let source = graph.add_node([0.0, 0.0], MaterialNodeKind::Add);
    let target = graph.add_node([100.0, 0.0], MaterialNodeKind::Add);

    let source_input = graph.nodes.iter()
        .find(|n| n.id == source)
        .unwrap()
        .inputs[0].id;

    let target_output = graph.nodes.iter()
        .find(|n| n.id == target)
        .unwrap()
        .outputs[0].id;

    assert_eq!(
        graph.try_connect(source, source_input, target, target_output),
        Err(GraphConnectError::SourcePinIsInput)
    );

    let source_output = graph.nodes.iter()
        .find(|n| n.id == source)
        .unwrap()
        .outputs[0].id;

    assert_eq!(
        graph.try_connect(source, source_output, target, target_output),
        Err(GraphConnectError::TargetPinIsOutput)
    );

    assert!(graph.links.is_empty());
}

#[test]
fn default_presets_are_structurally_valid() {
    assert!(MaterialGraphAsset::preset_default_pbr().is_valid());
    assert!(MaterialGraphAsset::preset_openworld_triplanar().is_valid());
}

#[test]
fn validation_reports_missing_output() {
    let graph = MaterialGraphAsset {
        name: "NoOutput".into(),
        nodes: Vec::new(),
        links: Vec::new(),
        next_id: 1,
        layer_stack: MaterialLayerStack::default(),
    };
    assert!(graph.validate().iter().any(|d| d.code == GraphDiagnosticCode::MissingOutput));
}

#[test]
fn validation_reports_incompatible_link_types() {
    let mut graph = MaterialGraphAsset::empty("BadLink");
    let output = graph.nodes[0].id;
    let uv = graph.add_node([0.0, 0.0], MaterialNodeKind::UvCoord);
    // Output Metallic is Float; UV is Vec2 and has no implicit conversion.
    let from_pin = graph.nodes.iter().find(|node| node.id == uv).unwrap().outputs[0].id;
    let to_pin = graph.nodes.iter().find(|node| node.id == output).unwrap().inputs[2].id;
    graph.links.push(MaterialLink { from_node: uv, from_pin, to_node: output, to_pin });
    assert!(graph.validate().iter().any(|d| d.code == GraphDiagnosticCode::IncompatiblePinTypes));
}

#[test]
fn checked_connection_rejects_incompatible_types() {
    let mut graph = MaterialGraphAsset::empty("CheckedConnection");
    let output = graph.nodes[0].id;
    let uv = graph.add_node([0.0, 0.0], MaterialNodeKind::UvCoord);

    assert!(matches!(
        graph.try_connect_by_index(uv, 0, output, 2),
        Err(GraphConnectError::IncompatibleTypes { .. })
    ));

    assert!(graph.links.is_empty());
}

#[test]
fn validation_reports_cycles() {
    let mut graph = MaterialGraphAsset::empty("Cycle");

    let a = graph.add_node([0.0, 0.0], MaterialNodeKind::Add);
    let b = graph.add_node([100.0, 0.0], MaterialNodeKind::Add);

    let node_a = graph.nodes.iter().find(|node| node.id == a).unwrap();
    let node_b = graph.nodes.iter().find(|node| node.id == b).unwrap();

    let a_output = node_a.outputs[0].id;
    let a_input = node_a.inputs[0].id;

    let b_output = node_b.outputs[0].id;
    let b_input = node_b.inputs[0].id;

    // Намеренно создаём цикл напрямую:
    // обычный try_connect должен такие соединения отклонять.
    graph.links.push(MaterialLink {
        from_node: a,
        from_pin: a_output,
        to_node: b,
        to_pin: b_input,
    });

    graph.links.push(MaterialLink {
        from_node: b,
        from_pin: b_output,
        to_node: a,
        to_pin: a_input,
    });

    assert!(
        graph
        .validate()
        .iter()
        .any(|d| d.code == GraphDiagnosticCode::CycleDetected)
    );
}

#[test]
fn material_graph_ron_roundtrip() {
    // Создаём граф.
    let mut graph = MaterialGraphAsset::empty("TestMaterial");

    let output = graph.nodes[0].id;

    let roughness = graph.add_node(
        [120.0, 210.0],
        MaterialNodeKind::ScalarParam {
            name: "Roughness".into(),
            default: 0.75,
            min: 0.05,
            max: 1.0,
        },
    );

    // Создаём соединение.
    graph.connect(roughness, 0, output, 1);

    // Запоминаем исходное содержимое.
    let original = serde_json::to_value(&graph).unwrap();

    // Сохраняем в RON.
    let serialized = ron::to_string(&graph).unwrap();

    // Загружаем обратно.
    let restored: MaterialGraphAsset =
        ron::from_str(&serialized).unwrap();

    // Сравниваем содержимое.
    let restored_value =
        serde_json::to_value(&restored).unwrap();

    assert_eq!(original, restored_value);
}

#[test]
fn material_graph_json_roundtrip() {
    let graph = MaterialGraphAsset::preset_default_pbr();

    let serialized = serde_json::to_string_pretty(&graph).unwrap();

    let restored: MaterialGraphAsset =
        serde_json::from_str(&serialized).unwrap();

    assert_eq!(
        serde_json::to_value(&graph).unwrap(),
        serde_json::to_value(&restored).unwrap()
    );
}

#[test]
fn try_connect_rejects_cyclic_replacement_without_mutating_links() {
    let mut graph = MaterialGraphAsset::empty("ReplaceConnection");

    let node_a = graph.add_node([0.0, 0.0], MaterialNodeKind::Add);
    let node_b = graph.add_node([100.0, 0.0], MaterialNodeKind::Add);
    let node_c = graph.add_node([200.0, 0.0], MaterialNodeKind::Add);

    let input = |graph: &MaterialGraphAsset, id| {
        graph.nodes.iter()
        .find(|node| node.id == id)
        .unwrap()
        .inputs[0].id
    };

    let output = |graph: &MaterialGraphAsset, id| {
        graph.nodes.iter()
        .find(|node| node.id == id)
        .unwrap()
        .outputs[0].id
    };

    graph.try_connect(
        node_a, output(&graph, node_a),
        node_b, input(&graph, node_b),
    ).unwrap();

    graph.try_connect(
        node_b, output(&graph, node_b),
        node_c, input(&graph, node_c),
    ).unwrap();

    let links_before = graph.links.clone();

    let result = graph.try_connect(
        node_c, output(&graph, node_c),
        node_b, input(&graph, node_b),
    );

    assert_eq!(
        result,
        Err(GraphConnectError::CycleDetected)
    );

    assert_eq!(graph.links.len(), links_before.len());

    for (actual, expected) in graph.links.iter().zip(&links_before) {
        assert_eq!(actual.from_node, expected.from_node);
        assert_eq!(actual.from_pin, expected.from_pin);
        assert_eq!(actual.to_node, expected.to_node);
        assert_eq!(actual.to_pin, expected.to_pin);
    }
}

#[test]
fn try_connect_rejects_cycle_without_mutating_links() {
    let mut graph = MaterialGraphAsset::empty("CycleConnection");

    let node_a = graph.add_node(
        [0.0, 0.0],
        MaterialNodeKind::Add,
    );

    let node_b = graph.add_node(
        [100.0, 0.0],
        MaterialNodeKind::Add,
    );

    let a_output = graph.nodes.iter()
        .find(|n| n.id == node_a)
        .unwrap()
        .outputs[0].id;

    let a_input = graph.nodes.iter()
        .find(|n| n.id == node_a)
        .unwrap()
        .inputs[0].id;

    let b_output = graph.nodes.iter()
        .find(|n| n.id == node_b)
        .unwrap()
        .outputs[0].id;

    let b_input = graph.nodes.iter()
        .find(|n| n.id == node_b)
        .unwrap()
        .inputs[0].id;

    // Первое соединение допустимо.
    graph.try_connect(
        node_a,
        a_output,
        node_b,
        b_input,
    ).unwrap();

    let links_before = graph.links.len();

    // Обратное соединение должно создать цикл.
    let result = graph.try_connect(
        node_b,
        b_output,
        node_a,
        a_input,
    );

    assert_eq!(
        result,
        Err(GraphConnectError::CycleDetected)
    );

    // Неудачная операция не должна менять граф.
    assert_eq!(graph.links.len(), links_before);

    assert!(!graph.validate().iter().any(|d| {
        d.code == GraphDiagnosticCode::CycleDetected
    }));
}

#[test]
fn try_connect_rejects_cycle_through_long_chain() {
    let mut graph = MaterialGraphAsset::empty("LongCycleConnection");

    let node_a = graph.add_node([0.0, 0.0], MaterialNodeKind::Add);
    let node_b = graph.add_node([100.0, 0.0], MaterialNodeKind::Add);
    let node_c = graph.add_node([200.0, 0.0], MaterialNodeKind::Add);
    let node_d = graph.add_node([300.0, 0.0], MaterialNodeKind::Add);

    let get_input = |graph: &MaterialGraphAsset, id| {
        graph.nodes.iter()
        .find(|node| node.id == id)
        .unwrap()
        .inputs[0].id
    };

    let get_output = |graph: &MaterialGraphAsset, id| {
        graph.nodes.iter()
        .find(|node| node.id == id)
        .unwrap()
        .outputs[0].id
    };

    // Создаём цепочку A → B → C → D.
    graph.try_connect(
        node_a, get_output(&graph, node_a),
        node_b, get_input(&graph, node_b),
    ).unwrap();

    graph.try_connect(
        node_b, get_output(&graph, node_b),
        node_c, get_input(&graph, node_c),
    ).unwrap();

    graph.try_connect(
        node_c, get_output(&graph, node_c),
        node_d, get_input(&graph, node_d),
    ).unwrap();

    let links_before = graph.links.len();

    // Попытка D → A замкнёт длинный цикл.
    let result = graph.try_connect(
        node_d, get_output(&graph, node_d),
        node_a, get_input(&graph, node_a),
    );

    assert_eq!(
        result,
        Err(GraphConnectError::CycleDetected)
    );

    assert_eq!(graph.links.len(), links_before);
    assert!(!graph.validate().iter().any(|diagnostic| {
        diagnostic.code == GraphDiagnosticCode::CycleDetected
    }));
}

#[test]
fn try_connect_preserves_links_to_other_nodes_with_duplicate_pin_ids() {
    let mut graph = MaterialGraphAsset::empty("DuplicatePinConnection");

    let node_a = graph.add_node(
        [100.0, 0.0],
        MaterialNodeKind::Add,
    );

    let node_b = graph.add_node(
        [200.0, 0.0],
        MaterialNodeKind::Add,
    );

    let source_a = graph.add_node(
        [0.0, 100.0],
        MaterialNodeKind::ConstVec3([1.0, 0.0, 0.0]),
    );

    let source_b = graph.add_node(
        [0.0, 200.0],
        MaterialNodeKind::ConstVec3([0.0, 1.0, 0.0]),
    );

    let target_pin_a = graph.nodes.iter()
        .find(|n| n.id == node_a)
        .unwrap()
        .inputs[0].id;

    let source_pin_a = graph.nodes.iter()
        .find(|n| n.id == source_a)
        .unwrap()
        .outputs[0].id;

    let source_pin_b = graph.nodes.iter()
        .find(|n| n.id == source_b)
        .unwrap()
        .outputs[0].id;

    graph.nodes.iter_mut()
        .find(|n| n.id == node_b)
        .unwrap()
        .inputs[0].id = target_pin_a;

    graph.links.push(MaterialLink {
        from_node: source_a,
        from_pin: source_pin_a,
        to_node: node_b,
        to_pin: target_pin_a,
    });

    graph.try_connect(
        source_b,
        source_pin_b,
        node_a,
        target_pin_a,
    ).unwrap();

    assert!(graph.links.iter().any(|link| {
        link.from_node == source_a
        && link.to_node == node_b
        && link.to_pin == target_pin_a
    }));

    assert!(graph.links.iter().any(|link| {
        link.from_node == source_b
        && link.to_node == node_a
        && link.to_pin == target_pin_a
    }));

    assert_eq!(graph.links.len(), 2);
}

#[test]
fn try_connect_rejects_ambiguous_source_node_id() {
    let mut graph = MaterialGraphAsset::empty("AmbiguousSource");

    let output = graph.nodes[0].id;

    let first = graph.add_node(
        [100.0, 0.0],
        MaterialNodeKind::ConstFloat(0.5),
    );

    let second = graph.add_node(
        [200.0, 0.0],
        MaterialNodeKind::ConstFloat(0.7),
    );

    let source_pin = graph.nodes
        .iter()
        .find(|node| node.id == first)
        .unwrap()
        .outputs[0]
        .id;

    graph.nodes
        .iter_mut()
        .find(|node| node.id == second)
        .unwrap()
        .id = first;

    let target_pin = graph.nodes
        .iter()
        .find(|node| node.id == output)
        .unwrap()
        .inputs[1]
        .id;

    let result = graph.try_connect(
        first,
        source_pin,
        output,
        target_pin,
    );

    assert_eq!(
        result,
        Err(GraphConnectError::AmbiguousNodeId(first))
    );

    assert!(graph.links.is_empty());
}

fn test_layer(id: MaterialLayerId, name: &str) -> MaterialLayer {
    MaterialLayer {
        id,
        name: name.into(),
        enabled: true,
        paintable: false,
        blend_mode: LayerBlendMode::Normal,
        uv_scale: [1.0, 1.0],
        triplanar: false,
        triplanar_sharpness: 1.0,
        textures: MaterialLayerTextures::default(),
        masks: Vec::new(),
    }
}

#[test]
fn empty_layer_stack_is_valid() {
    let stack = MaterialLayerStack::default();
    assert!(stack.is_valid());
}

#[test]
fn layer_stack_rejects_more_than_32_layers() {
    let mut stack = MaterialLayerStack::default();

    for id in 0..=MAX_MATERIAL_LAYERS as u32 {
        stack.layers.push(test_layer(id, &format!("Layer {id}")));
    }

    assert!(stack.validate().iter().any(|diagnostic| {
        diagnostic.code == LayerStackDiagnosticCode::TooManyLayers
    }));
}

#[test]
fn layer_stack_rejects_duplicate_ids() {
    let mut stack = MaterialLayerStack::default();
    stack.layers.push(test_layer(1, "Grass"));
    stack.layers.push(test_layer(1, "Rock"));

    assert!(stack.validate().iter().any(|diagnostic| {
        diagnostic.code == LayerStackDiagnosticCode::DuplicateLayerId
    }));
}

#[test]
fn layer_stack_rejects_empty_names() {
    let mut stack = MaterialLayerStack::default();
    stack.layers.push(test_layer(1, "  "));

    assert!(stack.validate().iter().any(|diagnostic| {
        diagnostic.code == LayerStackDiagnosticCode::EmptyLayerName
    }));
}

#[test]
fn layer_stack_rejects_invalid_mask_range() {
    let mut layer = test_layer(1, "Rock");

    layer.masks.push(LayerMask {
        source: LayerMaskSource::Height {
            min: 100.0,
            max: 10.0,
        },
        strength: 1.0,
        contrast: 1.0,
        inverted: false,
        combine_mode: MaskCombineMode::Multiply,
        curve: MaskCurve::default(),
    });

    let mut stack = MaterialLayerStack::default();
    stack.layers.push(layer);

    assert!(stack.validate().iter().any(|diagnostic| {
        diagnostic.code == LayerStackDiagnosticCode::InvalidMaskRange
    }));
}

#[test]
fn layer_stack_rejects_invalid_numeric_values() {
    let mut layer = test_layer(1, "Grass");
    layer.uv_scale = [f32::NAN, 1.0];
    layer.triplanar_sharpness = 0.0;

    let mut stack = MaterialLayerStack::default();
    stack.layers.push(layer);

    let diagnostics = stack.validate();

    assert!(diagnostics.iter().any(|d| {
        d.code == LayerStackDiagnosticCode::InvalidUvScale
    }));

    assert!(diagnostics.iter().any(|d| {
        d.code == LayerStackDiagnosticCode::InvalidTriplanarSharpness
    }));
}

#[test]
fn add_layer_assigns_unique_ids() {
    let mut stack = MaterialLayerStack::default();

    let first = stack.add_layer("Grass").unwrap();
    let second = stack.add_layer("Rock").unwrap();

    assert_ne!(first, second);
    assert_eq!(stack.layers.len(), 2);
}

#[test]
fn add_layer_rejects_capacity_overflow() {
    let mut stack = MaterialLayerStack::default();

    for i in 0..MAX_MATERIAL_LAYERS {
        stack.add_layer(format!("Layer {i}")).unwrap();
    }

    assert_eq!(
        stack.add_layer("Extra"),
        Err(MaterialLayerStackError::CapacityReached)
    );
}

#[test]
fn remove_layer_removes_correct_layer() {
    let mut stack = MaterialLayerStack::default();

    let grass = stack.add_layer("Grass").unwrap();
    let rock = stack.add_layer("Rock").unwrap();

    let removed = stack.remove_layer(grass).unwrap();

    assert_eq!(removed.name, "Grass");
    assert!(stack.get_layer(grass).is_none());
    assert!(stack.get_layer(rock).is_some());
}

#[test]
fn move_layer_changes_order() {
    let mut stack = MaterialLayerStack::default();

    let grass = stack.add_layer("Grass").unwrap();
    let rock = stack.add_layer("Rock").unwrap();
    let snow = stack.add_layer("Snow").unwrap();

    stack.move_layer(snow, 0).unwrap();

    assert_eq!(stack.layers[0].id, snow);
    assert_eq!(stack.layers[1].id, grass);
    assert_eq!(stack.layers[2].id, rock);
}

#[test]
fn layer_api_rejects_invalid_operations() {
    let mut stack = MaterialLayerStack::default();

    assert_eq!(
        stack.add_layer("  "),
        Err(MaterialLayerStackError::EmptyName)
    );

    assert_eq!(
        stack.remove_layer(999),
        Err(MaterialLayerStackError::LayerNotFound(999))
    );

    assert_eq!(
        stack.move_layer(999, 0),
        Err(MaterialLayerStackError::LayerNotFound(999))
    );
}

#[test]
fn layer_ids_remain_unique_after_removal() {
    let mut stack = MaterialLayerStack::default();

    let first = stack.add_layer("Grass").unwrap();
    let second = stack.add_layer("Rock").unwrap();

    stack.remove_layer(first).unwrap();

    let third = stack.add_layer("Snow").unwrap();

    assert_ne!(first, second);
    assert_ne!(second, third);
    assert_ne!(first, third);
}


fn test_mask(
    source: LayerMaskSource,
    combine_mode: MaskCombineMode,
) -> LayerMask {
    LayerMask {
        source,
        strength: 1.0,
        contrast: 1.0,
        inverted: false,
        combine_mode,
        curve: MaskCurve::default(),
    }
}

#[test]
fn height_mask_evaluates_range() {
    let mask = test_mask(
        LayerMaskSource::Height {
            min: 0.0,
            max: 10.0,
        },
        MaskCombineMode::Multiply,
    );

    let value = mask.evaluate(LayerMaskInputs {
        height: 5.0,
        ..Default::default()
    });

    assert!((value - 0.5).abs() < 0.0001);
}

#[test]
fn paint_mask_uses_paint_input() {
    let mask = test_mask(
        LayerMaskSource::Paint { texture: None },
        MaskCombineMode::Multiply,
    );

    let value = mask.evaluate(LayerMaskInputs {
        paint: 0.75,
        ..Default::default()
    });

    assert!((value - 0.75).abs() < 0.0001);
}

#[test]
fn mask_strength_zero_disables_influence() {
    let mut mask = test_mask(
        LayerMaskSource::Paint { texture: None },
        MaskCombineMode::Multiply,
    );

    mask.strength = 0.0;

    assert_eq!(
        mask.evaluate(LayerMaskInputs {
            paint: 0.0,
            ..Default::default()
        }),
        1.0
    );
}

#[test]
fn inverted_mask_reverses_result() {
    let mut mask = test_mask(
        LayerMaskSource::Paint { texture: None },
        MaskCombineMode::Multiply,
    );

    mask.inverted = true;

    assert_eq!(
        mask.evaluate(LayerMaskInputs {
            paint: 0.25,
            ..Default::default()
        }),
        0.75
    );
}

#[test]
fn layer_masks_combine_using_multiply() {
    let mut layer = test_layer(1, "Grass");

    layer.masks.push(test_mask(
        LayerMaskSource::Height {
            min: 0.0,
            max: 10.0,
        },
        MaskCombineMode::Multiply,
    ));

    layer.masks.push(test_mask(
        LayerMaskSource::Paint { texture: None },
        MaskCombineMode::Multiply,
    ));

    let result = layer.evaluate_mask(LayerMaskInputs {
        height: 5.0,
        paint: 0.8,
        ..Default::default()
    });

    assert!((result - 0.4).abs() < 0.0001);
}

#[test]
fn layer_masks_combine_using_add() {
    let mut layer = test_layer(1, "Grass");

    layer.masks.push(test_mask(
        LayerMaskSource::Height {
            min: 0.0,
            max: 10.0,
        },
        MaskCombineMode::Multiply,
    ));

    layer.masks.push(test_mask(
        LayerMaskSource::Paint { texture: None },
        MaskCombineMode::Add,
    ));

    let result = layer.evaluate_mask(LayerMaskInputs {
        height: 5.0,
        paint: 0.8,
        ..Default::default()
    });

    assert_eq!(result, 1.0);
}

#[test]
fn try_connect_rejects_cycle_through_alternative_branch() {
    let mut graph = MaterialGraphAsset::empty("BranchCycle");

    let a = graph.add_node([0.0, 0.0], MaterialNodeKind::Add);
    let b = graph.add_node([100.0, 0.0], MaterialNodeKind::Add);
    let c = graph.add_node([100.0, 100.0], MaterialNodeKind::Add);
    let d = graph.add_node([200.0, 0.0], MaterialNodeKind::Add);
    let e = graph.add_node([200.0, 100.0], MaterialNodeKind::Add);

    fn output(graph: &MaterialGraphAsset, id: NodeId) -> PinId {
        graph.nodes.iter()
        .find(|n| n.id == id)
        .unwrap()
        .outputs[0].id
    }

    fn input(graph: &MaterialGraphAsset, id: NodeId, index: usize) -> PinId {
        graph.nodes.iter()
        .find(|n| n.id == id)
        .unwrap()
        .inputs[index].id
    }

    graph.try_connect(a, output(&graph, a), b, input(&graph, b, 0)).unwrap();
    graph.try_connect(a, output(&graph, a), c, input(&graph, c, 0)).unwrap();
    graph.try_connect(b, output(&graph, b), d, input(&graph, d, 0)).unwrap();
    graph.try_connect(c, output(&graph, c), e, input(&graph, e, 0)).unwrap();
    graph.try_connect(e, output(&graph, e), d, input(&graph, d, 1)).unwrap();

    let links_before = graph.links.len();

    let result = graph.try_connect(
        d,
        output(&graph, d),
        a,
        input(&graph, a, 0),
    );

    assert_eq!(result, Err(GraphConnectError::CycleDetected));
    assert_eq!(graph.links.len(), links_before);

    assert!(!graph.validate().iter().any(|diagnostic| {
        diagnostic.code == GraphDiagnosticCode::CycleDetected
    }));
}

#[test]
fn layer_without_masks_has_full_weight() {
    let layer = test_layer(1, "Grass");

    assert_eq!(
        layer.evaluate_mask(LayerMaskInputs::default()),
        1.0
    );
}

#[test]
fn test_mask_curve_default_is_identity() {
    let curve = MaskCurve::default();

    assert!(curve.is_valid());
    assert_eq!(curve.evaluate(0.0), 0.0);
    assert_eq!(curve.evaluate(0.5), 0.5);
    assert_eq!(curve.evaluate(1.0), 1.0);
}

#[test]
fn test_mask_curve_custom_points() {
    let curve = MaskCurve {
        points: vec![
            [0.0, 0.0],
            [0.25, 0.8],
            [1.0, 1.0],
        ],
    };

    assert!(curve.is_valid());
    assert!((curve.evaluate(0.125) - 0.4).abs() < 0.001);
}

#[test]
fn test_mask_curve_rejects_invalid_points() {
    let curve = MaskCurve {
        points: vec![
            [0.0, 0.0],
            [0.7, 0.5],
            [0.5, 0.8],
            [1.0, 1.0],
        ],
    };

    assert!(!curve.is_valid());
}

#[test]
fn test_mask_curve_rejects_missing_endpoints() {
    let curve = MaskCurve {
        points: vec![
            [0.1, 0.0],
            [1.0, 1.0],
        ],
    };

    assert!(!curve.is_valid());
}
#[test]
fn mask_curve_is_applied_before_inversion() {
    let mut mask = test_mask(
        LayerMaskSource::Paint { texture: None },
        MaskCombineMode::Multiply,
    );

    mask.curve = MaskCurve {
        points: vec![
            [0.0, 0.0],
            [0.25, 0.8],
            [1.0, 1.0],
        ],
    };

    mask.inverted = true;

    let result = mask.evaluate(LayerMaskInputs {
        paint: 0.25,
        ..Default::default()
    });

    assert!((result - 0.2).abs() < 0.001);
}


#[test]
fn paint_brush_default_is_valid() {
    assert!(PaintBrushSettings::default().is_valid());
}

#[test]
fn paint_brush_rejects_invalid_radius() {
    let mut settings = PaintBrushSettings::default();
    settings.radius = 0.0;

    assert!(!settings.is_valid());

    settings.radius = f32::NAN;
    assert!(!settings.is_valid());
}

#[test]
fn paint_brush_rejects_invalid_spacing() {
    let mut settings = PaintBrushSettings::default();
    settings.spacing = 0.0;

    assert!(!settings.is_valid());
}

#[test]
fn paint_stroke_accepts_valid_points() {
    let stroke = PaintStroke {
        settings: PaintBrushSettings::default(),
        points: vec![
            PaintStrokePoint {
                uv: [0.2, 0.3],
                pressure: 1.0,
            },
            PaintStrokePoint {
                uv: [0.4, 0.5],
                pressure: 0.7,
            },
        ],
    };

    assert!(stroke.is_valid());
}

#[test]
fn paint_stroke_rejects_invalid_uv() {
    let stroke = PaintStroke {
        settings: PaintBrushSettings::default(),
        points: vec![
            PaintStrokePoint {
                uv: [1.5, 0.5],
                pressure: 1.0,
            },
        ],
    };

    assert!(!stroke.is_valid());
}

#[test]
fn paint_stroke_rejects_empty_points_old() {
    let stroke = PaintStroke {
        settings: PaintBrushSettings::default(),
        points: Vec::new(),
    };

    assert!(!stroke.is_valid());
}

#[test]
fn validation_handles_links_with_duplicate_node_ids() {
    let mut graph = MaterialGraphAsset::empty("DuplicateNodeLink");

    let first_node = graph.nodes[0].id;
    let second_node = graph.add_node(
        [100.0, 0.0],
        MaterialNodeKind::ConstFloat(1.0),
    );

    let second_output_pin = graph.nodes
        .iter()
        .find(|node| node.id == second_node)
        .unwrap()
        .outputs[0]
        .id;

    graph.nodes
        .iter_mut()
        .find(|node| node.id == second_node)
        .unwrap()
        .id = first_node;

    graph.links.push(MaterialLink {
        from_node: first_node,
        from_pin: second_output_pin,
        to_node: first_node,
        to_pin: graph.nodes[0].inputs[0].id,
    });

    let diagnostics = graph.validate();

    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.code == GraphDiagnosticCode::DuplicateNodeId
    }));
}

#[test]
fn validation_reports_duplicate_node_id() {
    let mut graph = MaterialGraphAsset::empty("DuplicateNode");

    let first_node = graph.nodes[0].id;
    let second_node = graph.add_node(
        [100.0, 0.0],
        MaterialNodeKind::ConstFloat(1.0),
    );

    graph.nodes
        .iter_mut()
        .find(|node| node.id == second_node)
        .unwrap()
        .id = first_node;

    let diagnostics = graph.validate();

    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.code == GraphDiagnosticCode::DuplicateNodeId
    }));
}

#[test]
fn validation_reports_duplicate_pin_id_without_overwriting_owner() {
    let mut graph = MaterialGraphAsset::empty("DuplicatePin");

    let first_node = graph.nodes[0].id;
    let second_node = graph.add_node(
        [100.0, 0.0],
        MaterialNodeKind::ConstFloat(1.0),
    );

    let duplicated_pin_id = graph.nodes
        .iter()
        .find(|node| node.id == first_node)
        .unwrap()
        .inputs[0]
        .id;

    graph.nodes
        .iter_mut()
        .find(|node| node.id == second_node)
        .unwrap()
        .outputs[0]
        .id = duplicated_pin_id;

    graph.links.push(MaterialLink {
        from_node: second_node,
        from_pin: duplicated_pin_id,
        to_node: first_node,
        to_pin: duplicated_pin_id,
    });

    let diagnostics = graph.validate();

    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.code == GraphDiagnosticCode::DuplicatePinId
    }));

    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.code == GraphDiagnosticCode::PinOwnerMismatch
    }));
}
