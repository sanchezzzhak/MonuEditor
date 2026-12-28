
import bevy_pbr::render::forward_io::VertexOutput;

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> grid_params: vec4<f32>;

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let cell_size = max(grid_params.x, 0.001);
    let line_width = max(grid_params.y, 0.0001);

    let grid_uv = mesh.world_position.xz / cell_size;
    let cell = abs(fract(grid_uv - vec2<f32>(0.5)) - vec2<f32>(0.5));
    let derivative = max(fwidth(grid_uv), vec2<f32>(0.00001));

    let distance_to_line = min(
        cell.x / derivative.x,
        cell.y / derivative.y
    );

    let line = 1.0 - smoothstep(
        line_width,
        line_width + 1.0,
        distance_to_line
    );

    let base_color = vec3<f32>(0.55, 0.55, 0.55);
    let line_color = vec3<f32>(0.28, 0.28, 0.28);

    let color = mix(base_color, line_color, line);

    return vec4<f32>(color, 1.0);
}
