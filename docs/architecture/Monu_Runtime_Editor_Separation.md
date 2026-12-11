
# Разделение Runtime и Editor в Monu

**Статус:** проект архитектурного рефакторинга
**Рабочая ветка:** `architecture`
**Путь:** `docs/architecture/Monu_Runtime_Editor_Separation.md`

## 1. Цель рефакторинга

Подготовить `monu_engine` к независимому развитию Runtime.

Для этого необходимо убрать из его обязательной сборки редакторские инструменты и разделить системы, которые сейчас одновременно обслуживают игровой запуск и авторскую работу над проектом.

Рефакторинг не должен сводиться к механическому перемещению файлов. Главная задача — установить устойчивые границы ответственности и API между тремя частями проекта:

- **Engine Runtime** — выполнение игры и общие механизмы движка.
- **Editor** — создание, просмотр и изменение проекта.
- **Game** — игровая логика и конфигурация самостоятельной игры.

Существующие рабочие функции должны сохраняться. Перенос выполняется небольшими проверяемыми этапами.

## 2. Основные архитектурные правила

1. `monu_engine` не зависит от `monu_editor` или `monu_game`.
2. `monu_editor` и `monu_game` независимо подключают Runtime Engine.
3. Runtime не требует редакторских камер, выделения, Gizmos, Undo/Redo или Viewport Interaction.
4. Engine предоставляет механизмы выполнения и API, но не решает, какое редакторское окно или игровую сцену запускать.
5. Редакторские инструменты могут обращаться к Runtime API, но Runtime не должен знать об их существовании.
6. Системы, используемые обеими сторонами, остаются в Engine либо в отдельном общем модуле — в зависимости от их ответственности.
7. Нельзя переносить целые подсистемы без анализа: Terrain, Materials, Assets, Project и Prefab содержат как Runtime-, так и Authoring-функции.
8. Нельзя менять формат сохранения и поведение существующих проектов без отдельного согласования.
9. Сначала фиксируется граница и проверяются зависимости, затем выполняется перенос.
10. Не следует добавлять новые абстракции и crate без конкретной необходимости.

## 3. Целевая схема зависимостей

```mermaid
flowchart TD
    ENGINE["monu_engine<br/>Runtime API и плагины"]
    EDITOR["monu_editor<br/>Приложение редактора"]
    GAME["monu_game<br/>Игровое приложение"]

    EDITOR -->|"подключает"| ENGINE
    GAME -->|"подключает"| ENGINE

    EDITOR --> TOOLS["Инструменты редактора"]
    EDITOR --> AUTHOR["Работа с проектом"]
    GAME --> LOGIC["Игровая логика"]

    ENGINE --> ECS["ECS / World"]
    ENGINE --> RENDER["Рендеринг"]
    ENGINE --> PHYS["Collision / Physics"]
    ENGINE --> ASSETS["Загрузка ресурсов Runtime"]
    ENGINE --> TERRAIN["Terrain Runtime"]
    ENGINE --> MATERIALS["Material Runtime"]
    ENGINE --> STREAM["World Streaming / big_space"]

    TOOLS --> ENGINE
    AUTHOR --> ENGINE
    LOGIC --> ENGINE
```

Стрелки обозначают направление зависимости: приложение подключает Engine, а не наоборот.

Editor Tools и Project Authoring могут использовать API Engine, но не должны становиться обязательными частями игрового Runtime.

### 3.1. Состав приложений

```mermaid
flowchart TB
    subgraph EDITOR_APP["monu_editor"]
        EAPP["Приложение редактора"]
        ECAM["Камера редактора"]
        ESEL["Выделение объектов"]
        EGIZ["Gizmos"]
        EHIST["Undo / Redo"]
        EINT["Взаимодействие с Viewport"]
        EAUTH["Работа с проектом и ресурсами"]

        EAPP --> ECAM
        EAPP --> ESEL
        EAPP --> EGIZ
        EAPP --> EHIST
        EAPP --> EINT
        EAPP --> EAUTH
    end

    subgraph GAME_APP["monu_game"]
        GAPP["Игровое приложение"]
        GINPUT["Игровой ввод"]
        GCAM["Игровая камера"]
        GLOGIC["Игровая логика"]

        GAPP --> GINPUT
        GAPP --> GCAM
        GAPP --> GLOGIC
    end

    subgraph RUNTIME["monu_engine"]
        RPLUGIN["Набор Runtime-плагинов"]
        WORLD["World / ECS / big_space"]
        ASSET["Доступ к Runtime-ресурсам"]
        RENDER["Рендерер"]
        PHYS["Collision / Physics"]
        STREAM["World Streaming"]

        RPLUGIN --> WORLD
        RPLUGIN --> ASSET
        RPLUGIN --> RENDER
        RPLUGIN --> PHYS
        RPLUGIN --> STREAM
    end

    EAPP --> RPLUGIN
    GAPP --> RPLUGIN
```

Камера редактора и игровая камера — разные системы управления.

Общие низкоуровневые возможности камеры и рендеринга могут оставаться в Engine, если они действительно нужны Runtime.

## 4. Предварительная классификация существующих модулей

Классификация основана на просмотре исходников ветки `architecture`. Это архитектурное направление, а не утверждение, что перенос уже выполнен.

Перед изменением каждого модуля необходимо проверить все его вызовы, типы и сериализацию.

| Модуль / область | Решение | Причина и оговорки |
|---|---|---|
| `camera.rs` | Перенести редакторскую часть в Editor | FlyCamera и управление WASD/мышью обслуживают Editor Viewport. Общие компоненты камеры оценить отдельно. |
| `commands.rs` | Перенести в Editor | Команды создания, удаления, скрытия и изменения объектов относятся к авторскому редактированию. Не путать с игровыми командами и событиями. |
| `selection.rs` | Перенести в Editor | Выделение и рамки объектов — состояние редактора. |
| `gizmos.rs` | Перенести в Editor | Сетка и визуальные инструменты Viewport не должны подключаться в Game Runtime. |
| `interaction.rs` | Перенести в Editor | 3D-курсор и взаимодействие с Viewport — редакторские инструменты. |
| `history.rs` | Перенести в Editor | Undo/Redo редакторских операций не является обязательной частью Runtime. |
| `app.rs` | Разделить | Сейчас `MonuApp::new(AppConfig)` формирует общую сборку плагинов для Game и Editor. Сборка Runtime и конфигурация конкретного приложения должны стать независимыми. |
| `project.rs` | Разделить | В одном модуле смешаны Project Descriptor/Paths, сохранение уровня, команды проекта и World Streaming. Потоковая загрузка мира нужна Runtime; авторское управление проектом — Editor. |
| `world.rs` | Оставить в Engine и очистить | Базовые компоненты мира и `SceneState` могут быть общими. `TransientEditorEntity` — редакторская метка, её расположение и влияние на Runtime нужно пересмотреть. `tag_fallback` требует проверки на универсальность. |
| `terrain/` | Разделить по назначению | Terrain Runtime, данные, чанки и отображение нужны игре. Sculpt/Paint/Cut, импорт heightmap, авторские команды и инструменты — Editor. |
| `materials/` | Разделить по назначению | Компиляция и применение материалов, GPU Runtime остаются в Engine. Редактирование графов и авторские операции над ресурсами нужно отделить. |
| `assets.rs` | Разделить по назначению | `AssetId`, Runtime-доступ и разрешение ресурсов — Engine. Импорт файлов, сканирование Content, sidecar и редакторские операции реестра нужно отделить от Runtime API. |
| `prefab.rs` | Разделить по назначению | Формат и Runtime-инстанцирование Prefab могут быть общими. Редактирование документа и Prefab Workspace относятся к Editor. |
| `settings/` | Разделить | Настройки мира и окружения, нужные при выполнении, остаются доступны Runtime. UI, редакторское состояние и команды изменения настроек — Editor. |
| `generators/` | Проверить каждый генератор | Генерация может быть Runtime-функцией игры либо инструментом подготовки ассета. Не переносить весь каталог автоматически. |
| `tasks.rs` | Предварительно оставить | Общий механизм фоновых задач может использоваться обеими сторонами. Проверить, нет ли в нём редакторской семантики. |

## 5. Первая выявленная проблема: общая сборка плагинов

В проверенном `monu_engine/src/app.rs` метод `MonuApp::new(mode)` подключает общие плагины, среди которых:

- `EditorCommandsPlugin`;
- `EditorCameraPlugin`;
- `EditorSelectionPlugin`;
- `EditorHistoryPlugin`;
- `ViewportInteractionPlugin`.

Эти плагины добавляются до ветвления по `AppConfig::Game` / `AppConfig::Editor`.

Поэтому даже Game-конфигурация получает редакторские системы.

`EditorGizmosPlugin` подключается только в Editor-ветке, но остальные перечисленные плагины подключаются до ветвления.

### 5.1. Текущее поведение

```mermaid
flowchart TD
    NEW["MonuApp::new(mode)"]
    COMMON["Общие DefaultPlugins + BigSpace"]
    SHARED["Общий набор Engine Plugins"]
    EDITOR["Editor Plugins"]
    BRANCH{"AppConfig"}
    GAME["spawn_default_level"]
    EDITOR_SCENE["spawn_editor_scene"]

    NEW --> COMMON --> SHARED --> EDITOR --> BRANCH
    BRANCH -->|"Game"| GAME
    BRANCH -->|"Editor"| EDITOR_SCENE
```

### 5.2. Целевое поведение

```mermaid
flowchart TD
    RUNTIME["Набор Runtime-плагинов"]
    APP{"Кто создаёт приложение?"}
    EDITOR_APP["Приложение Editor"]
    GAME_APP["Приложение Game"]
    EDITOR_TOOLS["Плагины инструментов Editor"]
    GAME_FEATURES["Игровые плагины и логика"]

    APP --> EDITOR_APP
    APP --> GAME_APP

    EDITOR_APP --> RUNTIME
    GAME_APP --> RUNTIME

    EDITOR_APP --> EDITOR_TOOLS
    GAME_APP --> GAME_FEATURES
```

Runtime Plugin Set не подключает Editor Tools.

Editor и Game самостоятельно добавляют свои системы поверх общего Runtime.

## 6. Важные границы подсистем

### 6.1. Project и World Streaming

Сейчас `ProjectPersistencePlugin` в `project.rs` инициализирует:

- `WorldStreamState`;
- `ProjectPaths`;
- `ActiveLevel`;
- `AssetStorage`;
- `AssetRegistry`.

Также он регистрирует `ProjectCommand` и системы обработки команд проекта, синхронизации реестра и World Streaming.

Это смешение необходимо устранить.

Предлагаемое разделение:

```mermaid
flowchart LR
    subgraph AUTHORING["Project Authoring — Editor"]
        PM["Project Manager"]
        SAVE["Сохранение и загрузка проекта"]
        REG["Content / Asset Registry UI"]

        PM --> SAVE
        PM --> REG
    end

    subgraph RUNTIME["Engine Runtime"]
        LOAD["Runtime World Loader"]
        STREAM["World Streaming"]
        WORLD["World / ECS"]

        LOAD --> WORLD
        STREAM --> WORLD
    end

    SAVE -->|"данные уровня"| LOAD
    REG -->|"AssetId и ссылки ресурсов"| LOAD
```

Это схема ответственности, а не окончательный формат API.

Необходимо отдельно решить, какие структуры Project Descriptor и Level Document являются общими форматами данных, а какие ресурсы и команды существуют только в Editor.

### 6.2. Terrain

Terrain должен работать в самостоятельной игре. Нельзя переносить всю подсистему в Editor.

Предварительная граница:

**Engine Runtime:**
- Terrain-компоненты и данные;
- чанки;
- загрузка и выгрузка;
- геометрия и материал для отображения;
- Runtime-доступ к height data.

**Editor Authoring:**
- Sculpt, Paint и Cut как инструменты редактирования;
- импорт heightmap;
- выбор и настройка генератора;
- редакторские команды;
- визуальные контролы.

**Asset / Build Pipeline:**
- подготовка и сохранение импортированных или сгенерированных данных.

Нужно проверить текущие `TerrainPlugin`, `TerrainCommand`, `TerrainManagerCommand`, `TerrainBrush`, `TerrainPaintBrush`, `TerrainCutTool`, importer и storage.

Часть команд может быть внутренней командой Runtime, часть — только инструментом Editor.

### 6.3. Materials

**Engine Runtime:**
- скомпилированные шейдеры;
- GPU-ресурсы;
- применение Material и Material Instance;
- обновление Runtime-параметров.

**Authoring:**
- редактируемый Material Graph;
- Material Library;
- операции сохранения и импорта графов и инстансов.

**Editor:**
- графовый интерфейс;
- Preview;
- Details;
- Content Browser.

Game не должна требовать открытия редактора графов для использования заранее подготовленного материала.

### 6.4. Assets

Цель — разделить создание и импорт ресурсов от их использования.

- Runtime получает ресурс по стабильному `AssetId` через Runtime API.
- Editor управляет исходными файлами, импортом, настройками импорта и переимпортом.
- Asset / Build Pipeline подготавливает Runtime-ресурсы.
- Runtime не зависит от Content Browser, диалогов выбора файлов или редакторских путей.

Это направление согласуется с отдельной архитектурой Asset Pipeline, но конкретный бинарный формат в рамках данного документа не утверждается.

### 6.5. Prefab

Формат Prefab и его Runtime-инстанцирование должны быть доступны игре.

Редакторское редактирование Prefab, инструменты Stage, выделение, история и авторские команды должны принадлежать Editor.

Нельзя делать Runtime зависимым от Prefab Workspace.

## 7. Этапы выполнения и критерии готовности

### Этап 0. Зафиксировать исходное состояние

- Сохранить текущий HEAD и рабочее состояние ветки `architecture`.
- Проверить корневой `Cargo.toml` и manifests всех трёх пакетов.
- Составить карту импортов, зависимостей плагинов и точек запуска.
- Зафиксировать существующие рабочие сценарии и команды проверки.

**Готово, когда:** есть проверяемая карта зависимостей и перечень тестовых сценариев до изменений.

### Этап 1. Разделить сборку Runtime и приложений

- Выделить Runtime Plugin Set в `monu_engine`.
- Убрать Editor Plugins из общего набора.
- Перенести создание Editor Scene и Editor Camera в `monu_editor`.
- Перенести создание игровой стартовой сцены и конфигурацию Game в `monu_game`.
- Не менять функциональность Editor Tools на этом шаге, кроме необходимого для переноса точки подключения.

**Готово, когда:** Game запускается без Editor Camera, Editor Commands, Selection, History, Gizmos и Viewport Interaction; Editor по-прежнему запускается со всеми прежними инструментами.

### Этап 2. Вынести Editor Tools

- Перенести Editor Camera, Commands, Selection, Gizmos, History и Viewport Interaction в `monu_editor`.
- Удалить редакторские зависимости из Engine только после переноса всех потребителей.
- Оставить в Engine общие типы и сервисы, если на них есть реальные Runtime-потребители.

**Готово, когда:** `monu_engine` не содержит редакторской логики и не требует редакторских модулей Bevy только ради Editor.

### Этап 3. Разделить Project Authoring и Runtime World Loading

- Отделить Project Manager и авторские операции от Runtime-загрузчика.
- Выделить World Streaming в Runtime API.
- Сохранить текущую сериализацию и поведение загрузки существующих уровней.
- Проверить `big_space` и потоковую загрузку чанков.

**Готово, когда:** Game загружает игровой мир без Project Authoring UI и систем.

### Этап 4. Разделить Terrain и Materials

- Отделить Runtime-потребление от Authoring-инструментов.
- Сохранить существующую генерацию, данные и совместимость файлов.
- Проверить игру без подключённого редактора Terrain и Material.

**Готово, когда:** самостоятельная Game использует подготовленные Terrain и Materials без Editor Tools.

### Этап 5. Разделить Asset Authoring и Runtime Asset Access

- Отделить импорт и переимпорт, Content Registry UI от Runtime API.
- Сохранить GLB/GLTF загрузку и существующие `AssetId` ссылки.
- Затем переходить к реализации согласованного Asset Pipeline и бинарных форматов.

**Готово, когда:** Runtime загружает необходимые ресурсы по AssetId, не подключая редакторский импорт.

### Этап 6. Интеграционная проверка

Проверить отдельно:

1. Запуск `monu_game` без `monu_editor`.
2. Запуск Editor.
3. Play In Editor с отдельным Runtime World / Session.
4. Остановку PIE без изменения авторского состояния.
5. Открытие и сохранение существующего проекта.
6. GLB/GLTF и сохранение `scene_index`.
7. Terrain, Heightmap и чанки.
8. Minimap.
9. Material Graph и Material Instance.
10. Prefab.
11. `big_space` и World Streaming.

## 8. Ограничения: чего не делаем сейчас

- Не переписываем Engine целиком.
- Не меняем ECS-основу и не вводим новую архитектуру поверх Bevy без необходимости.
- Не создаём отдельный crate для каждой подсистемы.
- Не меняем одновременно формат ресурсов, сериализацию уровней и архитектуру запуска.
- Не удаляем `bevy_window`, `bevy_winit` или `bevy_gizmos` до проверки реальных зависимостей и состава Runtime-приложения.
- Не ломаем существующие GLB/GLTF, Terrain, Heightmap, Minimap, Materials и Prefab.
- Не меняем ветку `dev`; работа ведётся в `architecture`.

## 9. Первые технические проверки перед изменением кода

Перед первым патчем необходимо проверить актуальные файлы и точные зависимости:

- корневой `Cargo.toml`;
- `monu_engine/Cargo.toml`;
- `monu_editor/Cargo.toml`;
- `monu_game/Cargo.toml`;
- `monu_engine/src/app.rs`;
- точки входа `monu_editor` и `monu_game`;
- все места, где создаются `MonuApp`, `AppConfig`, `EditorCameraPlugin`, `ProjectPersistencePlugin`;
- все импорты переносимых модулей из Engine.

После этого составить небольшой первый патч только для разделения состава плагинов и создания сцен.

Не совмещать его с переносом всех Editor-модулей.

## 10. Итоговая целевая модель

```mermaid
flowchart TB
    subgraph ENGINE["monu_engine — независимый Runtime"]
        CORE["Runtime Core"]
        ECS["ECS / World / big_space"]
        RENDER["Рендеринг"]
        PHYS["Collision / Physics"]
        ASSET["Runtime Asset API"]
        TERRAIN["Terrain Runtime"]
        MATERIAL["Material Runtime"]
        STREAM["World Streaming"]

        CORE --> ECS
        CORE --> RENDER
        CORE --> PHYS
        CORE --> ASSET
        CORE --> TERRAIN
        CORE --> MATERIAL
        CORE --> STREAM
    end

    subgraph EDITOR["monu_editor — приложение разработки"]
        EDIT["Editor App"]
        TOOLS["Камера / Selection / Gizmos"]
        HISTORY["Commands / Undo / Redo"]
        AUTHOR["Project / Asset / Terrain / Material Authoring"]

        EDIT --> TOOLS
        EDIT --> HISTORY
        EDIT --> AUTHOR
    end

    subgraph GAME["monu_game — игровое приложение"]
        GAMEAPP["Game App"]
        GAMEPLAY["Gameplay / Input / Game Camera"]

        GAMEAPP --> GAMEPLAY
    end

    EDIT --> CORE
    GAMEAPP --> CORE
```

## 11. Критерий успеха рефакторинга

`monu_engine` можно использовать как Runtime без редакторского приложения и его инструментов.

Editor и Game остаются самостоятельными приложениями, подключающими общий Engine.

При этом существующие пользовательские сценарии и данные проектов продолжают работать.
