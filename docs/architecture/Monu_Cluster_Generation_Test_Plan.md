
# Monu Cluster Generation — Test Plan

**Status:** Approved
**Subsystem:** `monu_mesh_processing`
**Related architecture:** `Monu_Clustered_Mesh.md`, `Monu_Cluster_Generation.md`

## 1. Purpose

This document defines the initial validation and benchmark scope for the Cluster Generation pipeline.

The goal is to catch geometry and topology regressions while keeping the test infrastructure small and practical. The initial approach uses a controlled set of representative models, automated correctness checks, and a separate benchmark run for performance and memory measurements.

This is not a commitment to build a large automated testing framework.

## 2. Representative test categories

The initial test set must cover these four geometry categories:

1. **Simple geometry**
   - Primitives, cubes, planes, and other uncomplicated meshes.
   - Covers basic processing, degenerate input handling, and predictable LOD generation.

2. **Organic geometry**
   - Characters, creatures, and other curved or sculpted forms.
   - Covers preservation of silhouette and surface shape during simplification.

3. **Hard Surface**
   - Mechanical and manufactured objects, sharp edges, bevels, and hard transitions.
   - Covers preservation of important geometric boundaries and shading features.

4. **Architecture**
   - Buildings and complex assembled objects, including meshes with multiple material slots.
   - Covers disconnected parts, material boundaries, and complex spatial layouts.

Terrain is intentionally excluded from this initial set. It will receive a separate test stage because terrain generation, tile boundaries, and terrain-specific LOD have additional requirements.

## 3. Correctness and quality checks

Every representative category uses the same core validation criteria.

### 3.1 Geometric accuracy

- Compare simplified geometry against the source geometry.
- Record the estimated geometric error.
- Verify that the error is finite and valid.
- Verify that cumulative error is monotonic through the generated hierarchy.
- Reject invalid or unexpectedly degraded results.

### 3.2 External boundary topology

- Capture the group's external boundary description before simplification.
- Compare the external boundary topology after simplification.
- Check boundary edges, connectivity, and segment sequence—not only vertex coordinates.
- Reject results that change the required external perimeter.
- This check is mandatory; vertex locking alone is not sufficient.

### 3.3 T-junctions and LOD seams

- Detect T-junctions and incompatible boundary segmentation at cluster and LOD interfaces.
- Check that neighboring clusters can meet without cracks or mismatched edge subdivisions.
- Reject a generated result when a required seam or boundary validation fails.

### 3.4 Materials

- Verify that material slots remain valid.
- Verify that simplification and cluster generation do not merge geometry across protected material boundaries.
- Verify that generated cluster descriptors reference the correct material slot.

### 3.5 UVs and normals

- Check that UV seams are preserved where required.
- Check that normals and other shading attributes remain valid.
- Detect missing, non-finite, or corrupted attribute data.
- Confirm that simplification respects configured attribute and boundary constraints.

### 3.6 LOD hierarchy

- Verify that the generated hierarchy is structurally valid and acyclic.
- Verify parent/child references and cluster/page references.
- Verify that geometric error is monotonic in the required direction through the hierarchy.
- Verify that the replacement cut is valid and does not leave holes or overlapping coverage.
- Verify that a parent representation is available as a fallback while child data is unavailable.

## 4. Performance and resource measurements

Performance measurements are collected separately from correctness tests.

For each representative model and relevant configuration, record:

- Cluster generation time.
- Simplification time.
- Error estimation time.
- Validation time.
- Total pipeline time.
- Peak RAM usage.
- Generated resource size.

Where useful, record input mesh size, triangle count, vertex count, cluster count, and hierarchy depth alongside the measurements so results can be compared meaningfully.

Performance numbers are benchmark observations, not correctness thresholds by default. Thresholds can be introduced later when representative hardware and target workloads are known.

## 5. Determinism and repeatability

For identical input geometry, import settings, and generator settings:

- The pipeline should produce a deterministic result.
- Repeated runs should produce the same hierarchy and equivalent serialized output.
- Any source of intentional nondeterminism must be identified and documented rather than silently accepted.

The prototype should include at least one repeatability check for each representative category.

## 6. Initial test infrastructure

Keep the first implementation deliberately small:

- A compact, version-controlled set of representative test models.
- Automated correctness and structural validation.
- A separate benchmark executable or benchmark mode for time, memory, and output-size measurements.
- Machine-readable benchmark output where practical, so results can be compared between revisions.

Do not build a large test orchestration system at this stage. Expand the infrastructure only when actual prototype work demonstrates a need.

## 7. Acceptance criteria for the prototype

The first Cluster Generation prototype is ready for broader integration when:

1. All four representative categories can pass through the pipeline.
2. Core geometry, material, UV, normal, and hierarchy checks pass.
3. External boundary topology is explicitly compared before and after simplification.
4. T-junction and LOD seam validation is performed and failures are reported.
5. Cumulative geometric error satisfies the hierarchy's monotonicity rule.
6. Repeated runs with identical inputs and settings produce deterministic results.
7. Time, peak RAM, and generated resource size can be measured independently of correctness tests.

A failed validation must produce a clear error or diagnostic identifying the affected model and check. Invalid geometry must not silently enter the generated asset.

## 8. Deferred scope

The following are intentionally deferred:

- Terrain-specific generation and LOD tests.
- Large-scale automated test orchestration.
- Fixed performance budgets before representative hardware and workloads are selected.
- Broad stress testing beyond what is needed to validate the first prototype.

These can be added as the implementation and real workloads provide evidence for their necessity.
