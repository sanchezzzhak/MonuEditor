# Monu Mesh Processing — Architecture

**Status:** Approved
**Crate:** `monu_mesh_processing`
**Workspace:** Monu Cargo Workspace
**Subsystem:** Asset Pipeline / Cluster Generation

## 1. Назначение

`monu_mesh_processing` — независимый Rust crate для обработки геометрии, генерации кластеров и построения LOD-иерархии.

Crate является частью Cargo Workspace Monu, но не зависит от:

- Bevy ECS;
- Bevy Renderer;
- Editor;
- Runtime;
- состояния игровых миров и сцен.

Основная задача — предоставить независимую инфраструктуру обработки геометрии, которую могут использовать Asset Pipeline, CLI-сборщик и инструменты Editor через соответствующие уровни интеграции.

## 2. Основные архитектурные правила

1. Внутренние структуры Monu не зависят от форматов сторонних библиотек.
2. Все вычислительные backend подключаются через интерфейсы Monu.
3. `meshoptimizer-rs` является первым прототипным backend.
4. Сторонняя библиотека подключается через Cargo feature.
5. Построение DAG и LOD контролируется самим Monu.
6. Проверка внешнего периметра и T-junctions обязательна.
7. Результат, не прошедший валидацию, не передаётся в Asset Pipeline.
8. Формат ресурсов Monu не должен зависеть от выбранного backend.

## 3. Структура Cargo Workspace

```text
Monu/
│
├── Cargo.toml
│
├── crates/
│   ├── monu_engine/
│   ├── monu_editor/
│   ├── monu_game/
│   │
│   └── monu_mesh_processing/
│       ├── Cargo.toml
│       │
│       ├── src/
│       │   ├── lib.rs
│       │   │
│       │   ├── input/
│       │   │   ├── mod.rs
│       │   │   ├── mesh_input.rs
│       │   │   └── attributes.rs
│       │   │
│       │   ├── cluster/
│       │   │   ├── mod.rs
│       │   │   ├── clusterizer.rs
│       │   │   ├── partitioner.rs
│       │   │   ├── partition.rs
│       │   │   └── boundaries.rs
│       │   │
│       │   ├── simplify/
│       │   │   ├── mod.rs
│       │   │   ├── simplifier.rs
│       │   │   └── constraints.rs
│       │   │
│       │   ├── hierarchy/
│       │   │   ├── mod.rs
│       │   │   ├── dag.rs
│       │   │   ├── builder.rs
│       │   │   └── lod.rs
│       │   │
│       │   ├── error_estimation/
│       │   │   ├── mod.rs
│       │   │   ├── estimator.rs
│       │   │   └── geometric_error.rs
│       │   │
│       │   ├── validation/
│       │   │   ├── mod.rs
│       │   │   ├── mesh_validator.rs
│       │   │   ├── boundary_validator.rs
│       │   │   ├── lod_validator.rs
│       │   │   └── material_validator.rs
│       │   │
│       │   ├── backend/
│       │   │   ├── mod.rs
│       │   │   └── meshoptimizer_rs/
│       │   │       ├── mod.rs
│       │   │       ├── clusterizer.rs
│       │   │       ├── partitioner.rs
│       │   │       └── simplifier.rs
│       │   │
│       │   └── pipeline/
│       │       ├── mod.rs
│       │       ├── generator.rs
│       │       └── settings.rs
│       │
│       └── tests/
│           ├── geometry/
│           ├── boundaries/
│           ├── hierarchy/
│           └── determinism/
```

Структура может расширяться по мере реализации, но разделение ответственности должно сохраняться.

## 4. Cargo Features

`meshoptimizer-rs` не должен быть обязательной зависимостью публичного API Monu.

Предполагаемая конфигурация:

```toml
[features]
default = []
meshoptimizer-rs = ["dep:meshoptimizer-rs"]

[dependencies]
meshoptimizer-rs = {
    version = "...",
    optional = true
}
```

Версия и точное имя зависимости проверяются по актуальному Cargo registry и API выбранной версии перед добавлением в проект.

Внутри crate:

```rust
#[cfg(feature = "meshoptimizer-rs")]
pub mod meshoptimizer_rs;
```

При отключённой feature основной crate должен собираться без этой библиотеки.

## 5. Четыре сменных интерфейса

Все интерфейсы принадлежат Monu, а не стороннему backend.

### 5.1 MeshClusterizer

Отвечает за первичное разбиение исходной геометрии на кластеры.

```rust
pub trait MeshClusterizer {
  fn clusterize(
    &self,
    input: &MeshProcessingInput,
    settings: &ClusterSettings,
  ) -> Result<ClusterBuild, ClusterError>;
}
```

### 5.2 ClusterPartitioner

Отвечает за группировку соседних кластеров перед упрощением и построением родительских кластеров.

```rust
pub trait ClusterPartitioner {
  fn partition(
    &self,
    clusters: &ClusterSet,
    settings: &PartitionSettings,
  ) -> Result<ClusterGroups, PartitionError>;
}
```

Алгоритм группировки должен быть сменным. Реализация может учитывать пространственную близость, общие вершины, Material Slot и другие ограничения.

### 5.3 MeshSimplifier

Отвечает за упрощение геометрии с учётом ограничений.

```rust
pub trait MeshSimplifier {
  fn simplify(
    &self,
    input: &GroupMesh,
    constraints: &SimplifyConstraints,
  ) -> Result<SimplifiedMesh, SimplifyError>;
}
```

### 5.4 GeometryErrorEstimator

Отвечает за оценку геометрической ошибки.

```rust
pub trait GeometryErrorEstimator {
  fn estimate(
    &self,
    source: &GroupMesh,
    simplified: &SimplifiedMesh,
  ) -> Result<GeometricError, ErrorEstimateError>;
}
```

Локальная и накопленная ошибки хранятся отдельно. Runtime впоследствии использует накопленную ошибку для оценки SSE.

## 6. Схема зависимостей интерфейсов

```mermaid
flowchart TD
    A[Monu Mesh Processing API]
    B[MeshClusterizer]
    C[ClusterPartitioner]
    D[MeshSimplifier]
    E[GeometryErrorEstimator]

    F[meshoptimizer-rs Backend]
    G[Alternative Backend]

    A --> B
    A --> C
    A --> D
    A --> E

    F -. implements .-> B
    F -. implements .-> C
    F -. implements .-> D

    G -. implements .-> B
    G -. implements .-> C
    G -. implements .-> D

    A --> E
```

`GeometryErrorEstimator` также остаётся сменным. Его реализация может быть собственной или предоставляться другим backend.

## 7. Последовательность Cluster Generation

```mermaid
flowchart TD
    A[Mesh Input]
    B[Initial Clusterization]
    C[Boundary Capture]
    D[Cluster Partitioning]
    E[Group Mesh]
    F[Simplify]
    G{Group too large?}
    H[Split]
    I[Create Parent Cluster]
    J[Estimate Geometric Error]
    K[Build DAG]
    L[Validate Hierarchy]
    M{Validation passed?}
    N[Clustered Mesh Output]
    X[Return Diagnostic Error]

    A --> B
    B --> C
    C --> D
    D --> E
    E --> F
    F --> G
    G -- Yes --> H
    H --> I
    G -- No --> I
    I --> J
    J --> K
    K --> L
    L --> M
    M -- Yes --> N
    M -- No --> X
```

Monu контролирует весь процесс `Group → Simplify → Split`, включая создание DAG и проверку монотонности Geometric Error.

## 8. Обязанности модулей

| Модуль | Ответственность |
|---|---|
| `input` | Исходная геометрия, индексы и атрибуты |
| `cluster` | Кластеры, группировка, границы |
| `simplify` | Упрощение и ограничения |
| `hierarchy` | DAG, Parent/Child, LOD |
| `error_estimation` | Геометрическая ошибка |
| `validation` | Проверка результата |
| `backend` | Сторонние вычислительные реализации |
| `pipeline` | Координация генерации |

## 9. Обязательная валидация

`MeshClusterValidator` должен проверять:

- целостность геометрии;
- корректность индексов и атрибутов;
- сохранение Material Slots;
- корректность UV и нормалей;
- валидность DAG;
- ссылки на страницы и кластеры;
- монотонность накопленной Geometric Error;
- корректность replacement cut;
- сохранение внешнего периметра.

### Проверка границ

До упрощения сохраняется описание внешнего периметра группы.

После упрощения сравниваются:

- граничные рёбра;
- связность;
- последовательность сегментов;
- совместимость с соседними кластерами.

`VertexFlags::LOCK` фиксирует координаты граничных вершин, но не гарантирует сохранение топологии периметра.

### Проверка T-junctions

Проверка T-junctions обязательна на стыках кластеров и уровней детализации.

При обнаружении несовместимой сегментации, разрывов или T-junctions результат отклоняется.

## 10. Интеграция с Monu

```mermaid
flowchart TD
    A[Editor Import UI]
    B[CLI Asset Builder]
    C[Asset Pipeline]
    D[monu_mesh_processing]
    E[Backend]
    F[Clustered Mesh Resource]
    G[Asset Database]
    H[Runtime Asset Loading]

    A --> C
    B --> C
    C --> D
    D --> E
    E --> D
    D --> F
    F --> G
    G --> H
```

`monu_mesh_processing` не должен самостоятельно управлять файлами проекта, импортом ассетов или состоянием Editor.

Asset Pipeline отвечает за вызов генерации, сохранение результата и регистрацию зависимостей.

Runtime получает уже подготовленные ресурсы и не зависит от `meshoptimizer-rs`.

## 11. Тестирование

Тесты запускаются независимо от Editor и полного Engine:

```bash
cargo test -p monu_mesh_processing
```

Для первой версии используются четыре категории моделей:

1. Simple Geometry.
2. Organic Geometry.
3. Hard Surface.
4. Architecture.

Проверяются геометрическая точность, периметр, T-junctions, материалы, UV, нормали, LOD, детерминированность.

Бенчмарки отдельно измеряют время генерации, пиковую RAM и размер результата.

Terrain тестируется отдельно на следующем этапе.

## 12. Критерии готовности

Первоначальная реализация считается готовой к интеграции, когда:

1. Crate собирается независимо от Bevy и Editor.
2. Backend подключается через Cargo feature.
3. Все четыре интерфейса определены на стороне Monu.
4. Можно выполнить полный прототипный конвейер.
5. DAG и LOD строятся средствами Monu.
6. Обязательная проверка границ и T-junctions работает.
7. Результат проходит автоматическую валидацию.
8. Тесты и бенчмарки запускаются независимо от полного Engine.

---

**Итоговое решение:** `monu_mesh_processing` — отдельный crate Cargo Workspace, независимый от Bevy ECS, Renderer и Editor. `meshoptimizer-rs` — сменный прототипный backend. Алгоритмы группировки, упрощения, оценки ошибки, построения иерархии и валидации остаются под архитектурным контролем Monu.
