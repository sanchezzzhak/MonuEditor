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

    /// Пресет 2: OpenWorld Triplanar с N-слоями (читает веса кисти PaintMask из вершин)
    pub fn preset_openworld_triplanar() -> Self {
        let mut g = Self::empty("M_OpenWorldLandscape");
        g.domain = MaterialDomain::Terrain;

        let out = g.nodes[0].id;
        g.nodes[0].pos = [1080.0, 180.0];

        // Реальные слои Terrain Material.
        let grass_id = g.layer_stack
            .add_layer_with_limit("Layer0_Grass", Some(MAX_MATERIAL_LAYERS))
            .expect("Failed to create Grass material layer");

        let rock_id = g.layer_stack
            .add_layer_with_limit("Layer1_Rock", Some(MAX_MATERIAL_LAYERS))
            .expect("Failed to create Rock material layer");

        if let Some(layer) = g.layer_stack.get_layer_mut(grass_id) {
            layer.paintable = false;
            layer.triplanar = true;
            layer.triplanar_sharpness = 4.0;
            layer.textures.base_color = Some(LayerTextureSlot {
                label: "Grass Base Color".into(),
                path: None,
                fallback_tint: [0.30, 0.48, 0.22],
            });
        }

        if let Some(layer) = g.layer_stack.get_layer_mut(rock_id) {
            layer.paintable = true;
            layer.triplanar = true;
            layer.triplanar_sharpness = 4.0;
            layer.textures.base_color = Some(LayerTextureSlot {
                label: "Rock Base Color".into(),
                path: None,
                fallback_tint: [0.44, 0.42, 0.40],
            });
        }

        // Grass.
        let t0 = g.add_node(
            [40.0, 40.0],
            MaterialNodeKind::TextureSlotParam {
                name: "Layer0_Grass".into(),
            },
        );

        let s0 = g.add_node(
            [40.0, 130.0],
            MaterialNodeKind::ScalarParam {
                name: "GrassScale".into(),
                default: 0.12,
                min: 0.01,
                max: 2.0,
            },
        );

        let tri0 = g.add_node(
            [260.0, 70.0],
            MaterialNodeKind::TriplanarSample {
                sharpness: 4.0,
            },
        );

        let attrs0 = g.add_node(
            [490.0, 40.0],
            MaterialNodeKind::MakeMaterialAttributes,
        );

        // Rock.
        let t1 = g.add_node(
            [40.0, 250.0],
            MaterialNodeKind::TextureSlotParam {
                name: "Layer1_Rock".into(),
            },
        );

        let s1 = g.add_node(
            [40.0, 340.0],
            MaterialNodeKind::ScalarParam {
                name: "RockScale".into(),
                default: 0.08,
                min: 0.01,
                max: 2.0,
            },
        );

        let tri1 = g.add_node(
            [260.0, 280.0],
            MaterialNodeKind::TriplanarSample {
                sharpness: 4.0,
            },
        );

        let attrs1 = g.add_node(
            [490.0, 250.0],
            MaterialNodeKind::MakeMaterialAttributes,
        );

        // Paint mask.
        let mask1 = g.add_node(
            [260.0, 450.0],
            MaterialNodeKind::LayerMask {
                layer_name: "Layer1_Rock".into(),
            },
        );

        // Full Material Attributes blend.
        let blend = g.add_node(
            [760.0, 160.0],
            MaterialNodeKind::LayerBlend,
        );

        let rough = g.add_node(
            [760.0, 380.0],
            MaterialNodeKind::ScalarParam {
                name: "Roughness".into(),
                default: 0.88,
                min: 0.05,
                max: 1.0,
            },
        );

        // Grass texture -> Triplanar -> Material Attributes.
        g.connect(t0, 0, tri0, 0);
        g.connect(s0, 0, tri0, 1);
        g.connect(tri0, 0, attrs0, 0);

        // Rock texture -> Triplanar -> Material Attributes.
        g.connect(t1, 0, tri1, 0);
        g.connect(s1, 0, tri1, 1);
        g.connect(tri1, 0, attrs1, 0);

        // Layer blending uses MaterialAttributes, not Vec3.
        g.connect(attrs0, 0, blend, 0);
        g.connect(attrs1, 0, blend, 1);
        g.connect(mask1, 0, blend, 2);

        // Output pin 7 is MaterialAttributes.
        g.connect(blend, 0, out, 7);

        // Individual output properties remain available.
        g.connect(rough, 0, out, 1);

        g
    }
}
