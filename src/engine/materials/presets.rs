use super::graph::*;

impl MaterialGraphAsset {
    pub fn empty(name: impl Into<String>) -> Self {
        let mut g = Self {
            name: name.into(),
            domain: MaterialDomain::Surface,
            nodes: Vec::new(),
            links: Vec::new(),
            next_id: 1,
            layer_stack: MaterialLayerStack::default(),
        };
        g.add_node([560.0, 140.0], MaterialNodeKind::Output);
        g
    }

    fn alloc_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn pin(&mut self, name: &str, vt: PinValueType, is_output: bool) -> NodePin {
        NodePin {
            id: self.alloc_id(),
            name: name.into(),
            value_type: vt,
            is_output,
        }
    }

    pub fn add_node(&mut self, pos: [f32; 2], kind: MaterialNodeKind) -> NodeId {
        let id = self.alloc_id();
        let (title, inputs, outputs) = match &kind {
            MaterialNodeKind::LayerMask { layer_name } => (
                format!("PaintMask: {layer_name}"),
                vec![],
                vec![self.pin("Weight", PinValueType::Float, true)],
            ),
            MaterialNodeKind::Output => (
                "Material Output".into(),
                vec![
                    self.pin("BaseColor", PinValueType::Vec3, false),
                    self.pin("Roughness", PinValueType::Float, false),
                    self.pin("Metallic", PinValueType::Float, false),
                    self.pin("Emissive", PinValueType::Vec3, false),
                    self.pin("Normal", PinValueType::Vec3, false),
                    self.pin("AmbientOcclusion", PinValueType::Float, false),
                    self.pin("WorldPositionOffset", PinValueType::Vec3, false),
                    self.pin("MaterialAttributes", PinValueType::MaterialAttributes, false),
                ],
                vec![],
            ),
            MaterialNodeKind::ConstFloat(_) => (
                "Constant".into(),
                vec![],
                vec![self.pin("Value", PinValueType::Float, true)],
            ),
            MaterialNodeKind::ConstVec3(_) => (
                "Constant3Vector".into(),
                vec![],
                vec![self.pin("RGB", PinValueType::Vec3, true)],
            ),
            MaterialNodeKind::ScalarParam { name, .. } => (
                format!("Param: {name}"),
                vec![],
                vec![self.pin("Value", PinValueType::Float, true)],
            ),
            MaterialNodeKind::VectorParam { name, .. } => (
                format!("Color: {name}"),
                vec![],
                vec![self.pin("RGB", PinValueType::Vec3, true)],
            ),
            MaterialNodeKind::TextureSlotParam { name, .. } => (
                format!("TexSlot: {name}"),
                vec![],
                vec![self.pin("Texture", PinValueType::TextureSlot, true)],
            ),
            MaterialNodeKind::WorldPosition => (
                "WorldPosition".into(),
                vec![],
                vec![self.pin("XYZ", PinValueType::Vec3, true)],
            ),
            MaterialNodeKind::WorldGrid { .. } => (
                "World Grid".into(),
                vec![],
                vec![self.pin("RGB", PinValueType::Vec3, true)],
            ),
            MaterialNodeKind::WorldNormal => (
                "WorldNormal".into(),
                vec![],
                vec![self.pin("Normal", PinValueType::Vec3, true)],
            ),
            MaterialNodeKind::UvCoord => (
                "TexCoord".into(),
                vec![],
                vec![self.pin("UV", PinValueType::Vec2, true)],
            ),
            MaterialNodeKind::VertexColor => (
                "VertexColor".into(),
                vec![],
                vec![self.pin("RGB", PinValueType::Vec3, true)],
            ),
            MaterialNodeKind::Texture2DSample { .. } => (
                "Texture2D Sample".into(),
                vec![
                    self.pin("Texture", PinValueType::TextureSlot, false),
                    self.pin("UV", PinValueType::Vec2, false),
                ],
                vec![self.pin("RGB", PinValueType::Vec3, true)],
            ),
            MaterialNodeKind::TriplanarSample { .. } => (
                "Triplanar Layer".into(),
                vec![
                    self.pin("Texture", PinValueType::TextureSlot, false),
                    self.pin("Scale", PinValueType::Float, false),
                ],
                vec![self.pin("RGB", PinValueType::Vec3, true)],
            ),
            MaterialNodeKind::Add | MaterialNodeKind::Multiply => (
                if matches!(kind, MaterialNodeKind::Add) { "Add" } else { "Multiply" }.into(),
                vec![
                    self.pin("A", PinValueType::Vec3, false),
                    self.pin("B", PinValueType::Vec3, false),
                ],
                vec![self.pin("Result", PinValueType::Vec3, true)],
            ),
            MaterialNodeKind::Lerp => (
                "Lerp".into(),
                vec![
                    self.pin("Base (A)", PinValueType::Vec3, false),
                    self.pin("Top (B)", PinValueType::Vec3, false),
                    self.pin("Alpha", PinValueType::Float, false),
                ],
                vec![
                    self.pin("Out", PinValueType::Vec3, true),
                ],
            ),

            MaterialNodeKind::LayerBlend => (
                "LayerBlend".into(),
                vec![
                    self.pin("Base (A)", PinValueType::MaterialAttributes, false),
                    self.pin("Top (B)", PinValueType::MaterialAttributes, false),
                    self.pin("Alpha", PinValueType::Float, false),
                ],
                vec![
                    self.pin("Out", PinValueType::MaterialAttributes, true),
                ],
            ),
            MaterialNodeKind::Smoothstep { .. } => (
                "Smoothstep".into(),
                vec![self.pin("Value", PinValueType::Float, false)],
                vec![self.pin("Out", PinValueType::Float, true)],
            ),
            MaterialNodeKind::SlopeMask => (
                "SlopeMask (0..1)".into(),
                vec![],
                vec![self.pin("Slope", PinValueType::Float, true)],
            ),
            MaterialNodeKind::MakeMaterialAttributes => (
                "Make Material Attributes".into(),
                vec![
                    self.pin("Base Color", PinValueType::Vec3, false),
                    self.pin("Normal", PinValueType::Vec3, false),
                    self.pin("Roughness", PinValueType::Float, false),
                    self.pin("Metallic", PinValueType::Float, false),
                    self.pin("AO", PinValueType::Float, false),
                    self.pin("Emissive", PinValueType::Vec3, false),
                    self.pin("Height", PinValueType::Float, false),
                ],
                vec![
                    self.pin("Attributes", PinValueType::MaterialAttributes, true),
                ],
            ),

            MaterialNodeKind::BreakMaterialAttributes => (
                "Break Material Attributes".into(),
                vec![
                    self.pin("Attributes", PinValueType::MaterialAttributes, false),
                ],
                vec![
                    self.pin("Base Color", PinValueType::Vec3, true),
                    self.pin("Normal", PinValueType::Vec3, true),
                    self.pin("Roughness", PinValueType::Float, true),
                    self.pin("Metallic", PinValueType::Float, true),
                    self.pin("AO", PinValueType::Float, true),
                    self.pin("Emissive", PinValueType::Vec3, true),
                    self.pin("Height", PinValueType::Float, true),
                ],
            ),
            MaterialNodeKind::HeightMask { .. } => (
                "HeightMask".into(),
                vec![],
                vec![self.pin("Mask", PinValueType::Float, true)],
            ),
        };

        self.nodes.push(MaterialNode { id, title, pos, kind, inputs, outputs });
        id
    }

    /// Безопасное соединение пинов по индексам.
    ///
    /// Индексы используются для удобства работы с пресетами.
    /// Внутри соединение выполняется по уникальным PinId.
    pub fn try_connect_by_index(
        &mut self,
        from_node: NodeId,
        out_idx: usize,
        to_node: NodeId,
        in_idx: usize,
    ) -> Result<(), GraphConnectError> {
        let source_pin = self
            .nodes
            .iter()
            .find(|node| node.id == from_node)
            .ok_or(GraphConnectError::MissingSourceNode)?
            .outputs
            .get(out_idx)
            .ok_or(GraphConnectError::MissingSourcePin)?
            .id;

        let target_pin = self
            .nodes
            .iter()
            .find(|node| node.id == to_node)
            .ok_or(GraphConnectError::MissingTargetNode)?
            .inputs
            .get(in_idx)
            .ok_or(GraphConnectError::MissingTargetPin)?
            .id;

        self.try_connect(
            from_node,
            source_pin,
            to_node,
            target_pin,
        )
    }

    /// Совместимый интерфейс для старых пресетов.
    ///
    /// Новые участки кода должны использовать try_connect_by_index(),
    /// чтобы получать информацию об ошибках.
    pub fn connect(
        &mut self,
        from_node: NodeId,
        out_idx: usize,
        to_node: NodeId,
        in_idx: usize,
    ) {
        if let Err(error) =
            self.try_connect_by_index(from_node, out_idx, to_node, in_idx)
        {
            log::warn!(
                "Material graph '{}': connection rejected: {:?}",
                self.name,
                error
            );
        }
    }

    /// Базовый серый материал Terrain для Solid-режима.
    pub fn preset_terrain_solid() -> Self {
        let mut g = Self::empty("M_Terrain_Solid");
        let out = g.nodes[0].id;

        let grid = g.add_node(
            [120.0, 80.0],
            MaterialNodeKind::WorldGrid {
                cell_size: 10.0,
                line_width: 0.015,
                base_color: [0.55, 0.55, 0.55],
                line_color: [0.28, 0.28, 0.28],
            },
        );

        let roughness = g.add_node(
            [120.0, 210.0],
            MaterialNodeKind::ScalarParam {
                name: "Roughness".into(),
                default: 0.9,
                min: 0.05,
                max: 1.0,
            },
        );

        g.connect(grid, 0, out, 0);
        g.connect(roughness, 0, out, 1);

        g
    }

    /// Пресет 1: Базовый PBR-материал для мешей
    pub fn preset_default_pbr() -> Self {
        let mut g = Self::empty("M_DefaultPbr");
        let out = g.nodes[0].id;
        let col = g.add_node([120.0, 80.0], MaterialNodeKind::VectorParam {
            name: "BaseTint".into(),
            default: [0.1, 0.8, 0.2],
        });
        let rough = g.add_node([120.0, 210.0], MaterialNodeKind::ScalarParam {
            name: "Roughness".into(),
            default: 0.75,
            min: 0.05,
            max: 1.0,
        });
        g.connect(col, 0, out, 0);
        g.connect(rough, 0, out, 1);
        g
    }

    /// Пресет 2: OpenWorld Auto-Landscape (4 Auto-Layers + 2 Paint Layers)
    pub fn preset_openworld_triplanar() -> Self {
        let mut g = Self::empty("M_OpenWorldLandscape");
        g.domain = MaterialDomain::Terrain;

        let out = g.nodes[0].id;
        g.nodes[0].pos = [540.0, 160.0];

        let rough = g.add_node(
            [180.0, 160.0],
            MaterialNodeKind::ScalarParam {
                name: "Roughness".into(),
                default: 0.88,
                min: 0.05,
                max: 1.0,
            },
        );
        g.connect(rough, 0, out, 1);

        let add_terrain_layer = |g: &mut Self,
            name: &str,
            auto_layer: bool,
            triplanar: bool,
            uv_scale: f32,
            tint: [f32; 3],
            masks: Vec<LayerMask>| {
                let id = g
                    .layer_stack
                    .add_layer_with_limit(name, Some(MAX_MATERIAL_LAYERS))
                    .expect("Failed to create terrain layer");
                if let Some(layer) = g.layer_stack.get_layer_mut(id) {
                    layer.auto_layer = auto_layer;
                    layer.paintable = true;
                    layer.triplanar = triplanar;
                    layer.triplanar_sharpness = 4.0;
                    layer.uv_scale = [uv_scale, uv_scale];
                    layer.macro_variation = true;
                    layer.macro_uv_scale = uv_scale * 0.15;
                    layer.macro_distance = 120.0;
                    layer.masks = masks;
                    layer.textures.base_color = Some(LayerTextureSlot {
                        label: format!("{name} Albedo"),
                        path: None,
                        fallback_tint: tint,
                    });
                }
            };

        // 1-4: Auto-Layers (работают сами по высоте и уклону)
        add_terrain_layer(&mut g, "MF_Grass", true, false, 0.12, [0.28, 0.46, 0.20], vec![]);

        add_terrain_layer(
            &mut g,
            "MF_Rock",
            true,
            true,
            0.08,
            [0.44, 0.42, 0.40],
            vec![LayerMask {
                source: LayerMaskSource::Slope { min: 0.22, max: 0.48 },
                strength: 1.0,
                contrast: 1.0,
                inverted: false,
                combine_mode: MaskCombineMode::Multiply,
                curve: MaskCurve::default(),
            }],
        );

        add_terrain_layer(
            &mut g,
            "MF_Snow",
            true,
            false,
            0.10,
            [0.90, 0.93, 0.97],
            vec![LayerMask {
                source: LayerMaskSource::Height { min: 75.0, max: 135.0 },
                strength: 1.0,
                contrast: 1.0,
                inverted: false,
                combine_mode: MaskCombineMode::Multiply,
                curve: MaskCurve::default(),
            }],
        );

        add_terrain_layer(
            &mut g,
            "MF_Sand",
            true,
            false,
            0.14,
            [0.76, 0.68, 0.48],
            vec![LayerMask {
                source: LayerMaskSource::Height { min: -5.0, max: 6.0 },
                strength: 1.0,
                contrast: 1.0,
                inverted: true,
                combine_mode: MaskCombineMode::Multiply,
                curve: MaskCurve::default(),
            }],
        );

        // 5-6: Paint Layers (только для ручной покраски кистью поверх авто-рельефа)
        add_terrain_layer(&mut g, "MF_Mud", false, false, 0.15, [0.26, 0.20, 0.14], vec![]);
        add_terrain_layer(&mut g, "MF_DirtPath", false, false, 0.18, [0.48, 0.39, 0.28], vec![]);

        g
    }

}
