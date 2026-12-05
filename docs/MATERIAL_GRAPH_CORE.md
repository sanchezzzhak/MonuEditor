# Material Graph Core

The material graph core lives in `monu_engine::materials`.

## Graph construction

`MaterialGraphAsset::empty(name)` creates a graph with one Material Output node.
`add_node(position, kind)` adds a node and allocates globally unique node/pin IDs
within that graph.

`try_connect(from_node, output_index, to_node, input_index)` is the checked
connection API. It returns `GraphConnectionError` when a node/pin is missing or
the pin types cannot be connected. A successful connection replaces any existing
link to the target input, preserving the existing single-input behavior.

`connect(...)` remains as a compatibility wrapper for existing preset/editor
code. It ignores invalid connection attempts; new code should prefer
`try_connect(...)`.

## Validation

`MaterialGraphAsset::validate()` performs non-mutating validation and returns
`GraphDiagnostic` entries. It checks node/pin ID uniqueness, Output node count,
link endpoints and ownership, pin directions, supported type conversions,
multiple incoming links, cycles, and numeric parameter ranges.

`is_valid()` is a convenience check for callers that only need a boolean.
The editor can use the full diagnostics to display actionable errors; compiler
integration is intentionally a later step in the material refactor.

## Compatibility

The serialized graph structs and existing `connect` call sites remain intact.
No version field or migration was added in this first step, avoiding an
unnecessary serialized-format change before the graph schema is settled.
