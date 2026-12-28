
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

    let mut valid_texture_keys = HashMap::new();

    for layer in &graph.layer_stack.layers {
        for channel in [
            "base_color",
            "normal",
            "roughness",
            "metallic",
            "ao",
            "emissive",
            "height",
        ] {
            valid_texture_keys.insert(
                layer.texture_parameter_key(channel),
                (),
            );
        }
    }

    for (key, slot) in &instance.texture_overrides {
        if key.trim().is_empty() {
            report("Texture override has an empty parameter key".to_owned());
            continue;
        }

        if !valid_texture_keys.contains_key(key) {
            report(format!(
                "Unknown texture parameter key '{}' in Material Instance '{}'",
                key,
                instance.name
            ));
        }

        if slot.label.trim().is_empty() {
            report(format!(
                "Texture override '{}' has an empty label",
                key
            ));
        }

        if slot.fallback_tint.iter().any(|component| !component.is_finite()) {
            report(format!(
                "Texture override '{}' contains a non-finite fallback tint",
                key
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
#[path = "instance_validation_tests.rs"]
mod instance_validation_tests;
