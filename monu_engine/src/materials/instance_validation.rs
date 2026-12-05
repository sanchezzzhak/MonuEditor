
use std::collections::HashMap;

use super::graph::{
    MaterialGraphAsset,
    MaterialInstanceAsset,
    MaterialNodeKind,
};

/// Одна ошибка проверки Material Instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterialInstanceDiagnostic {
    pub message: String,
}

#[derive(Debug, Clone, Copy)]
enum ParameterInfo {
    Scalar { min: f32, max: f32 },
    Vector,
}

/// Проверяет Material Instance относительно родительского Material Graph.
///
/// Отсутствующие overrides допустимы: используются значения параметров
/// по умолчанию из графа.
pub fn validate_material_instance(
    instance: &MaterialInstanceAsset,
    graph: &MaterialGraphAsset,
) -> Vec<MaterialInstanceDiagnostic> {
    let mut diagnostics = Vec::new();

    let mut report = |message: String| {
        diagnostics.push(MaterialInstanceDiagnostic { message });
    };

    if instance.parent_graph != graph.name {
        report(format!(
            "Material Instance '{}' references graph '{}', but supplied graph is '{}'",
            instance.name,
            instance.parent_graph,
            graph.name
        ));
    }

    // Собираем параметры родительского графа.
    let mut parameters: HashMap<String, ParameterInfo> = HashMap::new();

    for node in &graph.nodes {
        let parameter = match &node.kind {
            MaterialNodeKind::ScalarParam {
                name,
                min,
                max,
                ..
            } => {
                if name.trim().is_empty() {
                    report(format!(
                        "Scalar parameter on node {} has an empty name",
                        node.id
                    ));
                    continue;
                }

                Some((
                    name.clone(),
                    ParameterInfo::Scalar {
                        min: *min,
                        max: *max,
                    },
                ))
            }

            MaterialNodeKind::VectorParam { name, .. } => {
                if name.trim().is_empty() {
                    report(format!(
                        "Vector parameter on node {} has an empty name",
                        node.id
                    ));
                    continue;
                }

                Some((name.clone(), ParameterInfo::Vector))
            }

            _ => None,
        };

        if let Some((name, info)) = parameter {
            if parameters.insert(name.clone(), info).is_some() {
                report(format!(
                    "Duplicate parameter name '{}' in parent graph",
                    name
                ));
            }
        }
    }

    // Проверяем Scalar overrides.
    for (name, value) in &instance.scalar_overrides {
        let Some(info) = parameters.get(name) else {
            report(format!(
                "Unknown scalar parameter '{}' in Material Instance '{}'",
                name,
                instance.name
            ));
            continue;
        };

        let ParameterInfo::Scalar { min, max } = info else {
            report(format!(
                "Parameter '{}' is not a Scalar parameter",
                name
            ));
            continue;
        };

        if !value.is_finite() {
            report(format!(
                "Scalar override '{}' contains a non-finite value",
                name
            ));
            continue;
        }

        if value < min || value > max {
            report(format!(
                "Scalar override '{}' is outside the allowed range [{}, {}]",
                name,
                min,
                max
            ));
        }
    }

    // Проверяем Vector overrides.
    for (name, value) in &instance.vector_overrides {
        let Some(info) = parameters.get(name) else {
            report(format!(
                "Unknown vector parameter '{}' in Material Instance '{}'",
                name,
                instance.name
            ));
            continue;
        };

        if !matches!(info, ParameterInfo::Vector) {
            report(format!(
                "Parameter '{}' is not a Vector parameter",
                name
            ));
            continue;
        }

        if value.iter().any(|component| !component.is_finite()) {
            report(format!(
                "Vector override '{}' contains a non-finite value",
                name
            ));
        }
    }

    // Проверяем цвета-заполнители текстурных слотов.
    for (index, slot) in instance.textures.iter().enumerate() {
        if slot.fallback_tint.iter().any(|component| !component.is_finite()) {
            report(format!(
                "Texture slot {} ('{}') has a non-finite fallback tint",
                index,
                slot.label
            ));
        }
    }

    diagnostics
}


/// Эффективные параметры материала после применения overrides.
///
/// Содержит значения для использования Runtime и Compiler.
/// Сам MaterialGraphAsset при этом не изменяется.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedMaterialParameters {
    pub scalars: HashMap<String, f32>,
    pub vectors: HashMap<String, [f32; 3]>,
}

/// Собирает параметры базового графа и применяет переопределения Instance.
///
/// Если override отсутствует, используется default из графа.
/// При ошибках в графе или Instance возвращает диагностику.
pub fn resolve_material_instance(
    instance: &MaterialInstanceAsset,
    graph: &MaterialGraphAsset,
) -> Result<ResolvedMaterialParameters, Vec<MaterialInstanceDiagnostic>> {
    let mut diagnostics = validate_material_instance(instance, graph);

    // Не применяем Instance к структурно некорректному графу.
    for diagnostic in graph.validate() {
        if diagnostic.severity == super::graph::GraphDiagnosticSeverity::Error {
            diagnostics.push(MaterialInstanceDiagnostic {
                message: format!(
                    "Parent graph error: {}",
                    diagnostic.message
                ),
            });
        }
    }

    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    let mut resolved = ResolvedMaterialParameters {
        scalars: HashMap::new(),
        vectors: HashMap::new(),
    };

    for node in &graph.nodes {
        match &node.kind {
            MaterialNodeKind::ScalarParam {
                name,
                default,
                ..
            } => {
                let value = instance
                    .scalar_overrides
                    .get(name)
                    .copied()
                    .unwrap_or(*default);

                resolved.scalars.insert(name.clone(), value);
            }

            MaterialNodeKind::VectorParam {
                name,
                default,
            } => {
                let value = instance
                    .vector_overrides
                    .get(name)
                    .copied()
                    .unwrap_or(*default);

                resolved.vectors.insert(name.clone(), value);
            }

            _ => {}
        }
    }

    Ok(resolved)
}



#[cfg(test)]
mod tests {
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


}
