use super::*;
use std::collections::HashMap;

fn make_instance(
    name: &str,
    graph: &MaterialGraphAsset,
    roughness: f32,
    tint: [f32; 3],
    texture_tint: [f32; 3],
) -> MaterialInstanceAsset {
    MaterialInstanceAsset {
        name: name.to_owned(),
        parent_graph: graph.name.clone(),
        scalar_overrides: HashMap::from([("Roughness".to_owned(), roughness)]),
        vector_overrides: HashMap::from([("BaseTint".to_owned(), tint)]),
        textures: vec![LayerTextureSlot {
            label: "Albedo".to_owned(),
            path: None,
            fallback_tint: texture_tint,
        }],
    }
}

#[test]
fn instance_parameter_changes_do_not_recompile_parent_graph() {
    let graph = MaterialGraphAsset::preset_default_pbr();
    let compiled = try_compile_graph_to_wgsl_with_index(&graph, 0)
        .expect("default PBR graph should compile");

    let cached_source = compiled.wgsl_source.clone();
    let cached_function = compiled.wgsl_function.clone();
    let cached_scalar_slots = compiled.scalar_slots.clone();
    let cached_vector_slots = compiled.vector_slots.clone();

    let first = make_instance(
        "MI_First",
        &graph,
        0.2,
        [1.0, 0.2, 0.2],
        [0.8, 0.8, 0.8],
    );
    let second = make_instance(
        "MI_Second",
        &graph,
        0.9,
        [0.2, 0.4, 1.0],
        [0.2, 0.3, 0.9],
    );

    let first_resolved =
        resolve_material_instance(&first, &graph).expect("first instance should resolve");
    let second_resolved =
        resolve_material_instance(&second, &graph).expect("second instance should resolve");

    let first_uniforms = build_instance_uniforms(&first, &compiled, &first_resolved, 0);
    let second_uniforms = build_instance_uniforms(&second, &compiled, &second_resolved, 0);

    assert_ne!(first_uniforms.scalars, second_uniforms.scalars);
    assert_ne!(first_uniforms.vectors, second_uniforms.vectors);

    // Параметры принадлежат Instance. WGSL и таблицы слотов базового графа
    // остаются неизменными — перекомпиляция для overrides не требуется.
    assert_eq!(compiled.wgsl_source, cached_source);
    assert_eq!(compiled.wgsl_function, cached_function);
    assert_eq!(compiled.scalar_slots, cached_scalar_slots);
    assert_eq!(compiled.vector_slots, cached_vector_slots);
}

#[test]
fn instances_of_same_graph_keep_independent_parameters_and_texture_data() {
    let graph = MaterialGraphAsset::preset_default_pbr();
    let compiled = try_compile_graph_to_wgsl_with_index(&graph, 4)
        .expect("default PBR graph should compile");

    let grass = make_instance(
        "MI_Grass",
        &graph,
        0.35,
        [0.2, 0.8, 0.25],
        [0.2, 0.7, 0.15],
    );
    let rock = make_instance(
        "MI_Rock",
        &graph,
        0.82,
        [0.55, 0.52, 0.48],
        [0.5, 0.48, 0.45],
    );

    let grass_resolved =
        resolve_material_instance(&grass, &graph).expect("grass instance should resolve");
    let rock_resolved =
        resolve_material_instance(&rock, &graph).expect("rock instance should resolve");

    let grass_uniforms = build_instance_uniforms(&grass, &compiled, &grass_resolved, 4);
    let rock_uniforms = build_instance_uniforms(&rock, &compiled, &rock_resolved, 4);

    assert_eq!(grass_uniforms.graph_index, 4);
    assert_eq!(rock_uniforms.graph_index, 4);
    assert_ne!(grass_uniforms.scalars, rock_uniforms.scalars);
    assert_ne!(grass_uniforms.vectors, rock_uniforms.vectors);

    let grass_pixels = build_instance_texture_data(&grass.textures, 1, 2);
    let rock_pixels = build_instance_texture_data(&rock.textures, 1, 2);

    assert_ne!(grass_pixels, rock_pixels);
    assert_eq!(grass_pixels.len(), 2 * 4);
    assert_eq!(rock_pixels.len(), 2 * 4);
}

#[test]
fn multiple_graphs_compile_to_separate_functions_with_stable_indices() {
    let pbr_graph = MaterialGraphAsset::preset_default_pbr();
    let landscape_graph = MaterialGraphAsset::preset_openworld_triplanar();

    let pbr = try_compile_graph_to_wgsl_with_index(&pbr_graph, 2)
        .expect("PBR graph should compile");
    let landscape = try_compile_graph_to_wgsl_with_index(&landscape_graph, 7)
        .expect("landscape graph should compile");

    let mut cache = CompiledMaterialCache::default();
    cache.graph_indices.insert(pbr_graph.name.clone(), 2);
    cache.graph_indices.insert(landscape_graph.name.clone(), 7);
    cache.next_graph_index = 8;
    cache.compiled.insert(pbr_graph.name.clone(), pbr.clone());
    cache.compiled.insert(landscape_graph.name.clone(), landscape.clone());

    let functions = vec![
        (2, pbr.wgsl_function.clone()),
        (7, landscape.wgsl_function.clone()),
    ];
    let shader = assemble_material_shader(&functions);

    assert!(shader.contains("evaluate_graph_2"));
    assert!(shader.contains("evaluate_graph_7"));
    assert!(shader.contains("if (u_params.graph_index == 7u)"));
    assert!(shader.contains("evaluate_graph_7(input)"));
    assert_eq!(cache.graph_indices.get(&pbr_graph.name), Some(&2));
    assert_eq!(cache.graph_indices.get(&landscape_graph.name), Some(&7));
    assert_eq!(cache.next_graph_index, 8);

    // Повторная компиляция существующего графа должна использовать его индекс,
    // а не занимать следующий свободный.
    let recompiled = try_compile_graph_to_wgsl_with_index(
        &pbr_graph,
        *cache.graph_indices.get(&pbr_graph.name).unwrap(),
    )
    .expect("updated PBR graph should compile with its existing index");

    assert!(recompiled.wgsl_function.contains("evaluate_graph_2"));
    assert_eq!(cache.next_graph_index, 8);
}

#[test]
fn loaded_texture_is_not_multiplied_by_fallback_tint_and_stale_results_are_rejected() {
    let path = std::env::temp_dir().join(format!(
        "monu_runtime_texture_test_{}.png",
        std::process::id()
    ));

    let source_pixel = image::Rgba([180, 120, 60, 255]);
    let source = image::RgbaImage::from_pixel(1, 1, source_pixel);
    source.save(&path).expect("temporary test texture should be saved");

    let slots = vec![LayerTextureSlot {
        label: "Loaded".to_owned(),
        path: Some(path.clone()),
        // Это значение является fallback, оно не должно окрашивать
        // уже загруженную исходную текстуру.
        fallback_tint: [0.1, 0.2, 0.3],
    }];

    let pixels = build_instance_texture_data(&slots, 1, 1);
    let _ = std::fs::remove_file(&path);

    assert_eq!(pixels, vec![180, 120, 60, 255]);

    let current = vec![LayerTextureSlot {
        label: "New".to_owned(),
        path: None,
        fallback_tint: [0.4, 0.5, 0.6],
    }];
    let old = slots;

    assert!(texture_result_is_current(&current, &current, &current));
    assert!(!texture_result_is_current(&old, &current, &old));
    assert!(!texture_result_is_current(&current, &current, &old));
}
