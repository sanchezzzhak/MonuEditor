use bevy::prelude::*;
use monu_engine::materials::{
    AssignedMaterial,
    CompiledMaterialCache,
    GraphMaterial,
    LayerTextureSlot,
    MaterialGraphAsset,
    MaterialInstanceAsset,
    MaterialLibrary,
    MaterialNodeKind,
    UniversalMaterialPlugin,
};
use std::collections::HashMap;

#[derive(Resource, Default)]
struct SmokeState {
    prepared: bool,
    phase: u8,
    original_shader_function: Option<String>,
    original_next_graph_index: u32,
    original_graph_index: u32,
    original_texture_handle: Option<Handle<Image>>,
    updated_texture_slots: Option<Vec<LayerTextureSlot>>,
}

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins(UniversalMaterialPlugin)
        .init_resource::<SmokeState>()
        .add_systems(Startup, setup_scene)
        // PostUpdate runs after the material runtime's Update systems.
        .add_systems(PostUpdate, drive_runtime_test)
        .run();
}

fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut standard_materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 2.5, 7.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    commands.spawn((
        PointLight {
            intensity: 1_800_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(3.0, 5.0, 4.0),
    ));

    let cube = meshes.add(Cuboid::new(1.4, 1.4, 1.4));
    let placeholder = standard_materials.add(StandardMaterial {
        base_color: Color::WHITE,
        ..default()
    });

    commands.spawn((
        Mesh3d(cube.clone()),
        MeshMaterial3d(placeholder.clone()),
        Transform::from_xyz(-1.25, 0.0, 0.0),
        AssignedMaterial {
            instance_name: "MI_DefaultPbr".into(),
        },
    ));

    commands.spawn((
        Mesh3d(cube),
        MeshMaterial3d(placeholder),
        Transform::from_xyz(1.25, 0.0, 0.0),
        AssignedMaterial {
            instance_name: "MI_RuntimeSmoke_Green".into(),
        },
    ));
}

fn drive_runtime_test(
    mut state: ResMut<SmokeState>,
    mut library: ResMut<MaterialLibrary>,
    cache: Res<CompiledMaterialCache>,
    materials: Res<Assets<GraphMaterial>>,
) {
    // Wait until UniversalMaterialPlugin has populated its built-in library.
    if !state.prepared {
        let Some(graph) = library.graphs.get_mut("M_DefaultPbr") else {
            return;
        };

        // The stock preset exposes BaseTint and Roughness. Add Metallic before
        // the first compile so all three values are true graph parameters.
        let output_id = graph
            .nodes
            .iter()
            .find(|node| matches!(&node.kind, MaterialNodeKind::Output))
            .map(|node| node.id)
            .expect("M_DefaultPbr must contain an Output node");

        let metallic_id = graph.add_node(
            [120.0, 340.0],
            MaterialNodeKind::ScalarParam {
                name: "Metallic".into(),
                default: 0.0,
                min: 0.0,
                max: 1.0,
            },
        );

        graph
            .try_connect_by_index(metallic_id, 0, output_id, 2)
            .expect("Could not connect Metallic to the Output node");

        let first = library
            .instances
            .get_mut("MI_DefaultPbr")
            .expect("Built-in MI_DefaultPbr instance is missing");
        first.vector_overrides.insert("BaseTint".into(), [0.92, 0.12, 0.10]);
        first.scalar_overrides.insert("Roughness".into(), 0.20);
        first.scalar_overrides.insert("Metallic".into(), 0.15);

        let second_textures = first.textures.clone();
        let mut second_textures = second_textures;
        if let Some(slot) = second_textures.first_mut() {
            slot.label = "GreenInstanceTexture".into();
            slot.fallback_tint = [0.12, 0.85, 0.18];
        }

        library.instances.insert(
            "MI_RuntimeSmoke_Green".into(),
            MaterialInstanceAsset {
                name: "MI_RuntimeSmoke_Green".into(),
                parent_graph: "M_DefaultPbr".into(),
                scalar_overrides: HashMap::from([
                    ("Roughness".into(), 0.82),
                    ("Metallic".into(), 0.88),
                ]),
                vector_overrides: HashMap::from([
                    ("BaseTint".into(), [0.10, 0.85, 0.18]),
                ]),
                textures: second_textures,
            },
        );

        // Replace the queued preset compile with the modified graph.
        library.dirty_graphs.retain(|name| name != "M_DefaultPbr");
        library.dirty_graphs.push("M_DefaultPbr".into());
        library.dirty_instances.retain(|name| {
            name != "MI_DefaultPbr" && name != "MI_RuntimeSmoke_Green"
        });
        library.dirty_instances.push("MI_DefaultPbr".into());
        library.dirty_instances.push("MI_RuntimeSmoke_Green".into());

        state.prepared = true;
        info!("[Monu Instance Smoke] Prepared one parent graph and two independent instances.");
        return;
    }

    // Wait until the graph, both GPU materials, and both initial texture arrays exist.
    if state.phase == 0 {
        let (Some(compiled), Some(&graph_index)) = (
            cache.compiled.get("M_DefaultPbr"),
            cache.graph_indices.get("M_DefaultPbr"),
        ) else {
            return;
        };

        let (Some(first_handle), Some(second_handle)) = (
            cache.instance_handles.get("MI_DefaultPbr"),
            cache.instance_handles.get("MI_RuntimeSmoke_Green"),
        ) else {
            return;
        };

        if !cache.instance_texture_slots.contains_key("MI_DefaultPbr")
            || !cache.instance_texture_slots.contains_key("MI_RuntimeSmoke_Green")
        {
            return;
        }

        if materials.get(first_handle).is_none() || materials.get(second_handle).is_none() {
            return;
        }

        let Some(texture_handle) = cache.instance_texture_handles.get("MI_DefaultPbr") else {
            return;
        };

        state.original_shader_function = Some(compiled.wgsl_function.clone());
        state.original_next_graph_index = cache.next_graph_index;
        state.original_graph_index = graph_index;
        state.original_texture_handle = Some(texture_handle.clone());

        // Change only the first instance: no graph edits and no dirty_graphs entry.
        let Some(first) = library.instances.get_mut("MI_DefaultPbr") else {
            return;
        };
        first.vector_overrides.insert("BaseTint".into(), [0.10, 0.20, 0.96]);
        first.scalar_overrides.insert("Roughness".into(), 0.64);
        first.scalar_overrides.insert("Metallic".into(), 0.46);

        let mut changed_textures = first.textures.clone();
        if let Some(slot) = changed_textures.first_mut() {
            slot.fallback_tint = [0.10, 0.25, 0.95];
        }
        first.textures = changed_textures.clone();
        state.updated_texture_slots = Some(changed_textures);

        library.dirty_instances.retain(|name| name != "MI_DefaultPbr");
        library.dirty_instances.push("MI_DefaultPbr".into());

        info!("[Monu Instance Smoke] Updated MI_DefaultPbr parameters and texture slots; parent graph was not marked dirty.");
        state.phase = 1;
        return;
    }

    // Verify the new values reached the live GPU material and its texture array.
    if state.phase == 1 {
        let Some(first_handle) = cache.instance_handles.get("MI_DefaultPbr") else {
            return;
        };
        let Some(second_handle) = cache.instance_handles.get("MI_RuntimeSmoke_Green") else {
            return;
        };
        let (Some(first_material), Some(second_material)) =
            (materials.get(first_handle), materials.get(second_handle))
        else {
            return;
        };
        let Some(compiled) = cache.compiled.get("M_DefaultPbr") else {
            return;
        };

        let first_uniforms = first_material.extension.uniforms;
        let second_uniforms = second_material.extension.uniforms;

        let roughness_slot = compiled.scalar_slots["Roughness"];
        let metallic_slot = compiled.scalar_slots["Metallic"];
        let tint_slot = compiled.vector_slots["BaseTint"];

        let first_values_ok =
            close(first_uniforms.scalars[roughness_slot / 4][roughness_slot % 4], 0.64)
            && close(first_uniforms.scalars[metallic_slot / 4][metallic_slot % 4], 0.46)
            && close(first_uniforms.vectors[tint_slot].x, 0.10)
            && close(first_uniforms.vectors[tint_slot].y, 0.20)
            && close(first_uniforms.vectors[tint_slot].z, 0.96);

        // The second instance must retain its original values.
        let second_values_ok =
            close(second_uniforms.scalars[roughness_slot / 4][roughness_slot % 4], 0.82)
            && close(second_uniforms.scalars[metallic_slot / 4][metallic_slot % 4], 0.88)
            && close(second_uniforms.vectors[tint_slot].x, 0.10)
            && close(second_uniforms.vectors[tint_slot].y, 0.85)
            && close(second_uniforms.vectors[tint_slot].z, 0.18);

        let texture_updated = state
            .updated_texture_slots
            .as_ref()
            .is_some_and(|expected| {
                cache.instance_texture_slots.get("MI_DefaultPbr") == Some(expected)
            });

        let texture_handle_changed = match (
            state.original_texture_handle.as_ref(),
            cache.instance_texture_handles.get("MI_DefaultPbr"),
        ) {
            (Some(before), Some(after)) => before != after,
            _ => false,
        };

        let graph_unchanged = cache
            .compiled
            .get("M_DefaultPbr")
            .is_some_and(|now| {
                Some(now.wgsl_function.as_str())
                    == state.original_shader_function.as_deref()
            })
            && cache.next_graph_index == state.original_next_graph_index
            && cache.graph_indices.get("M_DefaultPbr").copied()
                == Some(state.original_graph_index)
            && library.dirty_graphs.is_empty();

        if !(first_values_ok && second_values_ok && texture_updated && texture_handle_changed && graph_unchanged) {
            return;
        }

        info!("[Monu Instance Smoke] PASS: BaseTint, Roughness and Metallic updated independently.");
        info!("[Monu Instance Smoke] PASS: second instance retained its own parameter values.");
        info!("[Monu Instance Smoke] PASS: texture array was rebuilt for the changed instance.");
        info!("[Monu Instance Smoke] PASS: parent graph WGSL/index stayed unchanged; no graph recompilation was requested.");
        info!("[Monu Instance Smoke] Both cubes should remain visible with independent material instances.");
        state.phase = 2;
    }
}

fn close(actual: f32, expected: f32) -> bool {
    (actual - expected).abs() <= 0.0001
}
