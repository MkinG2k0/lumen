# RGB-подсветка ПК (SignalRGB-style) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Реализовать в Lumen нативную фичу «Подсветка» (`rgb`) по модели SignalRGB — интерактивный 2D-холст раскладки устройств, реалтайм-движок из 6 пространственных/реактивных эффектов в Rust и управление железом через OpenRGB SDK, WLED UDP и встроенный виртуальный стенд.

**Architecture:** Фоновый поток в Rust (`src-tauri/src/features/rgb/`) рендерит кадр эффекта `80×50` RGB на `30 FPS`, билинейно сэмплирует координаты каждого светодиода с 2D-холста (`320×200`) и рассылает цвета в подключённые контроллеры OpenRGB (`TCP 6742`, режим `Direct`) и WLED (`UDP 21324`, `DRGB`/`DNRGB`). Фронтенд (`src/features/rgb/`, строго на утилитах Tailwind) получает сжатый поток превью `"rgb-frame"` только пока открыт экран фичи, позволяя перетаскивать, вращать и масштабировать устройства прямо поверх живого шейдера.

**Tech Stack:** Tauri 2, Rust (`std::net`, `serde`, `sysinfo`, `xcap`, `base64`), React 19, TypeScript, Tailwind CSS, Vitest.

**Spec:** `docs/superpowers/specs/2026-12-10-rgb-lighting-design.md`

## Global Constraints

- Весь UI пишется строго на утилитах Tailwind в `className` (правило `.cursor/rules/tailwind-only.mdc`); запрещено добавлять компонентные классы в CSS и использовать `bg-hover` (использовать `bg-[var(--color-hover)]` и `bg-[var(--color-hover-strong)]`).
- Браузерная проверка выполняется только на `http://127.0.0.1:1450` в окне `600×900` (порт `1420` не трогать); при `desktop() === false` экран полностью работоспособен на моках и клиентском рендере холста.
- При выключении фичи `rgb`, выключении `masterEnabled` или вызове `shell::shutdown_all(app)` рендер-поток и сэмплер экрана останавливаются, а при `blackoutOnExit == true` перед закрытием сокетов отправляется чёрный кадр `[0, 0, 0]`.
- Новые внешние крейты в `src-tauri/Cargo.toml` не добавляются — используются уже подключённые `serde`, `serde_json`, `sysinfo`, `xcap`, `base64`, `tauri` и `std::net`.
- Конфигурация хранится в `<app_data_dir>/rgb.json` с валидацией и клэмпингом всех числовых полей; сторонние конфликтующие процессы никогда не завершаются автоматически.

## Review Focus

1. **Битый или неполный бинарный пакет `ControllerData` от OpenRGB (усечённый буфер, 0 диодов, некорректный UTF-8, отсутствие режима `Direct`)** — парсер обязан вернуть `Err(...)` без `panic!`/выхода за границы среза, а устройство без `Direct` помечается `hasDirectMode: false` и не спамится пакетами `UpdateLEDs`. *(Тест в Task 4)*
2. **Экстремальные параметры трансформации на холсте (`scale <= 0`, `NaN`/`Infinity`, отрицательные координаты, выход диодов за границы `320×200`)** — нормализация и билинейный сэмплер обязаны клэмпить координаты к краям буфера `80×50` без паники и `NaN`. *(Тесты в Task 1 и Task 2)*
3. **Лента WLED длиннее 490 светодиодов (лимит одного UDP-пакета `DRGB`)** — транспорт обязан автоматически переключаться на чанки протокола `DNRGB` (`mode = 4`, стартовый индекс `u16 BE`, по 489 диодов в пакете), чтобы не обрезать хвост ленты. *(Тест в Task 4)*
4. **Отсутствие телеметрии температур (`cpu_temp: None`, `gpu_temp: None`) или недоступность монитора для `xcap` в эффектах `thermal_pulse` и `screen_ambilight`** — эффекты обязаны плавно деградировать к базовой холодной/градиентной палитре вместо чёрного экрана или паники. *(Тест в Task 3)*
5. **Утечка IPC-стрима `"rgb-frame"` после закрытия окна в трей** — эмиссия `"rgb-frame"` идёт только пока с последнего `rgb_preview_heartbeat` прошло менее `3000 мс`; без heartbeat поток продолжает слать цвета только на железо, а при `masterEnabled == false` или выключенной фиче уходит в ожидание на `Condvar`/таймере. *(Тест в Task 5)*

---

## File Structure

### Новые файлы (Rust backend)
- `src-tauri/src/features/rgb/mod.rs` — `RgbState`, Tauri-команды, фоновый цикл рендера/стриминга, `spawn` и `shutdown`.
- `src-tauri/src/features/rgb/model.rs` — DTO и структуры `rgb.json`, нормализация конфига, генератор виртуального стенда ПК.
- `src-tauri/src/features/rgb/layout.rs` — расчёт локальных координат LED (`linear`, `ring`, `matrix`), 2D-аффинная трансформация на холст `320×200` и билинейное сэмплирование буфера `80×50`.
- `src-tauri/src/features/rgb/effects.rs` — рендер 6 эффектов в буфер `80×50` + неблокирующий фоновый кэш кадра экрана через `xcap`.
- `src-tauri/src/features/rgb/openrgb.rs` — бинарный TCP-протокол OpenRGB SDK (`ORGB`), парсинг устройств/матриц, перевод в `Direct`, отправка `UpdateLEDs` и поиск/запуск `OpenRGB.exe --server`.
- `src-tauri/src/features/rgb/wled.rs` — формирование и отправка UDP-пакетов `DRGB` / `DNRGB`.
- `src-tauri/src/features/rgb/conflicts.rs` — детектор конфликтующих RGB-сервисов через `sysinfo`.

### Новые файлы (Frontend)
- `src/features/rgb/index.ts` — публичный реэкспорт `RgbScreen`.
- `src/features/rgb/model.ts` — геометрия диодов на клиенте, декодирование base64-кадров, клиентское превью эффектов для браузерного режима и пресеты палитр.
- `src/features/rgb/model.test.ts` — юнит-тесты клиентской геометрии, декодирования кадров и браузерного шейдера.
- `src/features/rgb/canvas-stage.tsx` — интерактивный 2D-холст (`<canvas>` + drag/rotate/scale карточек устройств с живыми точками LED).
- `src/features/rgb/view.tsx` — основной UI: шапка мастера/яркости/конфликтов, холст, вкладки «Эффекты» и «Устройства» (OpenRGB + WLED + виртуальный стенд).
- `src/features/rgb/screen.tsx` — связка с `api.rgb*`, подписка на `"rgb-frame"` / `"rgb-state"` и heartbeat превью.

### Изменяемые файлы (интеграция фичи в Lumen)
- `features.json` — добавление записи `"id": "rgb"` (категория `"hardware"`, хоткей `"rgb.open"`).
- `src-tauri/src/features/mod.rs` — подключение `pub mod rgb;`.
- `src-tauri/src/lib.rs` — регистрация `rgb::new_state(&root)`, `("rgb", rgb::spawn)` и `rgb::rgb_*` команд в `invoke_handler`.
- `src-tauri/src/shell/mod.rs` — вызов `crate::features::rgb::shutdown(app);` в `shutdown_all`.
- `src-tauri/src/shell/hotkeys.rs` — добавление `"rgb.open"` в `ACTIONS`.
- `src-tauri/src/shell/window/lifecycle.rs` — добавление `"rgb"` в `is_known_mode`.
- `src/shared/model/types.ts` — добавление `"rgb"` в `MODES` и TS-типов `Rgb*`.
- `src/shared/lib/hotkeys.ts` — добавление `"rgb.open"` в `HotkeyActionId`, `DEFAULT_HOTKEYS`, `ACTION_LABELS`.
- `src/entities/feature/nav.ts` — добавление `{ id: "rgb", label: "Подсветка" }` в `NAV`.
- `src/entities/feature/features.test.ts` — добавление `"rgb"` в список `modes`.
- `src/shared/ui/icons.tsx` — добавление иконки `"rgb"` в `featurePaths` и `modePaths`.
- `src/pages/home/home-view.tsx` — добавление команды `{ title: "Подсветка", hint: "2D-холст, эффекты и OpenRGB", mode: "rgb" }`.
- `src/shared/api/mocks.ts` и `src/shared/api/features.ts` — добавление `sampleRgbLive` и методов `rgbSnapshot`, `rgbSaveConfig`, `rgbSetMaster`, `rgbRescan`, `rgbLaunchOpenRgb`, `rgbPreviewHeartbeat`.
- `src/app/main-routes.tsx` — ленивый роут `RgbScreen` и вкладка `rgb: <RgbTab />`.

---

### Task 1: Регистрация фичи `rgb` в каталоге и контракт конфигурации (`model.rs` + `types.ts`)

**Files:**
- Modify: `features.json`
- Create: `src-tauri/src/features/rgb/model.rs`
- Create: `src-tauri/src/features/rgb/mod.rs`
- Modify: `src-tauri/src/features/mod.rs`
- Modify: `src-tauri/src/shell/hotkeys.rs`
- Modify: `src-tauri/src/shell/window/lifecycle.rs`
- Modify: `src/shared/model/types.ts`
- Modify: `src/shared/lib/hotkeys.ts`
- Modify: `src/entities/feature/nav.ts`
- Modify: `src/entities/feature/features.test.ts`

**Interfaces:**
- Consumes: `features.json` каталог из `crate::core::catalog` и `@entities/feature`.
- Produces:
  - Константы `CANVAS_W: f32 = 320.0`, `CANVAS_H: f32 = 200.0`, `FRAME_W: usize = 80`, `FRAME_H: usize = 50`.
  - Rust & TS структуры (`camelCase` в JSON): `RgbConfig`, `RgbPlacement`, `RgbEffectParams`, `RgbEffectKind`, `RgbTopology`, `RgbTransportKind`, `RgbTempSource`, `OpenRgbLink`, `WledEndpoint`, `RgbLedNode`, `RgbDevice`, `RgbConflictApp`, `RgbLiveSnapshot`, `RgbFrameEvent`.
  - `RgbConfig::normalized(self) -> RgbConfig` и `virtual_rig_devices() -> (Vec<RgbDevice>, BTreeMap<String, RgbPlacement>)`.

- [ ] **Step 1: Написать падающие тесты каталога (TS) и нормализации модели (Rust)**

В `src/entities/feature/features.test.ts` добавить `"rgb"` в массив `modes` и проверку:
```ts
expect(features.rgb).toBe(true);
expect(modeAllowed("rgb", features)).toBe(true);
```

В `src-tauri/src/features/rgb/model.rs` добавить `#[cfg(test)] mod tests`:
```rust
#[test]
fn normalizes_out_of_range_and_nan_fields() {
    let mut cfg = RgbConfig::default();
    cfg.master_brightness = 250;
    cfg.fps = 2;
    cfg.active_effect.speed = -5.0;
    cfg.active_effect.scale = f32::NAN;
    cfg.placements.insert(
        "dev1".into(),
        RgbPlacement {
            device_id: "dev1".into(),
            x: -40.0,
            y: 999.0,
            width: 2.0,
            height: 500.0,
            scale: 0.0,
            rotation_deg: -90.0,
            flip_x: false,
            flip_y: false,
            enabled: true,
            brightness: 180,
            topology_override: None,
        },
    );
    let norm = cfg.normalized();
    assert_eq!(norm.master_brightness, 100);
    assert_eq!(norm.fps, 10);
    assert_eq!(norm.active_effect.speed, 0.1);
    assert_eq!(norm.active_effect.scale, 1.0);
    let p = &norm.placements["dev1"];
    assert_eq!(p.x, 0.0);
    assert_eq!(p.y, 200.0);
    assert_eq!(p.width, 12.0);
    assert_eq!(p.height, 200.0);
    assert_eq!(p.scale, 0.25);
    assert_eq!(p.rotation_deg, 270.0);
    assert_eq!(p.brightness, 100);
}

#[test]
fn virtual_rig_builds_non_empty_devices_with_default_placements() {
    let (devices, placements) = virtual_rig_devices();
    assert!(devices.len() >= 5);
    for dev in &devices {
        assert!(!dev.leds.is_empty());
        assert!(placements.contains_key(&dev.id));
    }
}
```

- [ ] **Step 2: Запустить тесты и убедиться, что они падают**

Run: `npx vitest run src/entities/feature/features.test.ts`
Expected: FAIL (`features.rgb` is `undefined`).

- [ ] **Step 3: Добавить запись `rgb` в `features.json`, хоткеи, `MODES`, `NAV` и реализовать `rgb/model.rs`**

В `features.json` рядом с `"fans"` добавить:
```json
{
  "id": "rgb",
  "label": "Подсветка",
  "summary": "Единый 2D-холст подсветки ПК в стиле SignalRGB, реактивные эффекты и мост к OpenRGB / WLED.",
  "category": "hardware",
  "tier": "default",
  "runtime": "builtin",
  "default": true,
  "mode": "rgb",
  "background": "poll",
  "hotkeys": [{ "id": "rgb.open", "kind": "mode" }],
  "requires": [],
  "optionalRequires": ["load", "sensors"],
  "provides": ["hardware.rgb@1"],
  "contributes": [],
  "requirements": ["Опционально: OpenRGB SDK Server (порт 6742) или контроллер WLED"],
  "publicSettings": []
}
```
Добавить `"rgb"` в `MODES` (`src/shared/model/types.ts`), `NAV` (`src/entities/feature/nav.ts`), `is_known_mode` (`src-tauri/src/shell/window/lifecycle.rs`), а `"rgb.open"` — в `src/shared/lib/hotkeys.ts` и `src-tauri/src/shell/hotkeys.rs`. В `src-tauri/src/features/rgb/model.rs` объявить все структуры `Rgb*`, `RgbConfig::normalized(self) -> Self` (с обработкой `!val.is_finite()` возвратом к дефолту и `rem_euclid(360.0)` для углов) и `virtual_rig_devices()` (2× 16-LED ARGB Ring кулера, 2× 8-LED планки DDR5, 1× 24-LED ARGB-лента корпуса, 1× 18-зонная TKL клавиатура, 1× 4-зонная мышь).

- [ ] **Step 4: Проверить прохождение тестов TS и Rust**

Run: `npx vitest run src/entities/feature/features.test.ts src/shared/lib/hotkeys.test.ts`
Expected: PASS

Run: `cargo test --manifest-path src-tauri/Cargo.toml features::rgb::model::tests`
Expected: PASS

- [ ] **Step 5: Закоммитить**

```bash
git add features.json src-tauri/src/features/mod.rs src-tauri/src/features/rgb/mod.rs src-tauri/src/features/rgb/model.rs src-tauri/src/shell/hotkeys.rs src-tauri/src/shell/window/lifecycle.rs src/shared/model/types.ts src/shared/lib/hotkeys.ts src/entities/feature/nav.ts src/entities/feature/features.test.ts
git commit -m "feat(rgb): register rgb feature catalog entry and data models"
```

---

### Task 2: Геометрия 2D-холста, топологии диодов и билинейный сэмплер (`rgb/layout.rs`)

**Files:**
- Create: `src-tauri/src/features/rgb/layout.rs`
- Modify: `src-tauri/src/features/rgb/mod.rs`

**Interfaces:**
- Consumes: `CANVAS_W`, `CANVAS_H`, `FRAME_W`, `FRAME_H`, `RgbDevice`, `RgbLedNode`, `RgbPlacement`, `RgbTopology` из `rgb::model`.
- Produces:
  - `pub fn generate_topology_nodes(count: u16, topology: RgbTopology, cols: Option<u16>, rows: Option<u16>) -> Vec<RgbLedNode>`
  - `pub fn led_canvas_point(node: &RgbLedNode, placement: &RgbPlacement) -> (f32, f32)`
  - `pub fn sample_frame_bilinear(frame: &[[u8; 3]], frame_w: usize, frame_h: usize, cx: f32, cy: f32) -> [u8; 3]`
  - `pub fn sample_device_leds(frame: &[[u8; 3]], device: &RgbDevice, placement: &RgbPlacement, master_brightness: u8) -> Vec<[u8; 3]>`

- [ ] **Step 1: Написать падающие юнит-тесты геометрии и сэмплера**

В `src-tauri/src/features/rgb/layout.rs`:
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::rgb::model::{RgbPlacement, RgbTopology, CANVAS_H, CANVAS_W};

    #[test]
    fn ring_topology_places_leds_on_unit_circle_inside_box() {
        let nodes = generate_topology_nodes(4, RgbTopology::Ring, None, None);
        assert_eq!(nodes.len(), 4);
        // Верхняя точка (угол -90°): lx ≈ 0.5, ly < 0.15
        assert!((nodes[0].lx - 0.5).abs() < 1e-3);
        assert!(nodes[0].ly < 0.15);
        // Правая точка (0°): lx > 0.85, ly ≈ 0.5
        assert!(nodes[1].lx > 0.85);
        assert!((nodes[1].ly - 0.5).abs() < 1e-3);
    }

    #[test]
    fn rotation_flip_and_out_of_bounds_clamp_safely() {
        let nodes = generate_topology_nodes(2, RgbTopology::Linear, None, None);
        let p = RgbPlacement {
            device_id: "strip".into(),
            x: 160.0,
            y: 100.0,
            width: 100.0,
            height: 20.0,
            scale: 1.0,
            rotation_deg: 90.0,
            flip_x: true,
            flip_y: false,
            enabled: true,
            brightness: 100,
            topology_override: None,
        };
        let (x0, y0) = led_canvas_point(&nodes[0], &p);
        let (x1, y1) = led_canvas_point(&nodes[1], &p);
        assert!((x0 - x1).abs() < 1e-3);
        assert!(y0 > y1); // flip_x до поворота на 90° меняет порядок вдоль вертикали

        // Экстремальный вылет за холст не паникует при сэмплинге
        let frame = vec![[200, 100, 50]; 80 * 50];
        let c = sample_frame_bilinear(&frame, 80, 50, -500.0, f32::NAN);
        assert_eq!(c, [200, 100, 50]);
        assert!(CANVAS_W > 0.0 && CANVAS_H > 0.0);
    }

    #[test]
    fn bilinear_interpolates_midpoint_and_applies_brightness() {
        let frame = vec![
            [0, 0, 0],
            [200, 100, 0],
            [0, 0, 0],
            [200, 100, 0],
        ];
        let mid = sample_frame_bilinear(&frame, 2, 2, 160.0, 100.0);
        assert!((mid[0] as i32 - 100).abs() <= 1);
        assert!((mid[1] as i32 - 50).abs() <= 1);
    }
}
```

- [ ] **Step 2: Запустить тест и убедиться, что он не компилируется / падает**

Run: `cargo test --manifest-path src-tauri/Cargo.toml features::rgb::layout::tests`
Expected: FAIL (модуль/функции ещё не реализованы).

- [ ] **Step 3: Реализовать `rgb/layout.rs`**

Реализовать:
- `generate_topology_nodes`:
  - `Linear`: при `count == 1` `(0.5, 0.5)`, иначе `(i as f32 / (count - 1) as f32, 0.5)`.
  - `Ring`: радиус `0.42` вокруг `(0.5, 0.5)`, старт с `-FRAC_PI_2`.
  - `Matrix`: сетка `cols × rows` (если не заданы — `cols = (count as f32).sqrt().ceil() as u16`).
- `led_canvas_point`: центрирует `(lx - 0.5, ly - 0.5)`, применяет `flip_x`/`flip_y`, умножает на `(width * scale, height * scale)`, поворачивает на `rotation_deg.to_radians()` и прибавляет центр `(placement.x, placement.y)`.
- `sample_frame_bilinear`: заменяет `!cx.is_finite()` на `0.0`, клэмпит `cx ∈ [0.0, CANVAS_W]`, `cy ∈ [0.0, CANVAS_H]`, переводит в индекс буфера `(0..frame_w-1, 0..frame_h-1)` и интерполирует 4 соседних пикселя.
- `sample_device_leds`: если `!placement.enabled || master_brightness == 0 || placement.brightness == 0`, возвращает `vec![[0, 0, 0]; leds.len()]`; если задан `topology_override`, пересчитывает узлы под него; масштабирует яркость коэффициентом `(master_brightness as u32 * placement.brightness as u32) / 10_000`.

- [ ] **Step 4: Запустить тесты и убедиться, что они проходят**

Run: `cargo test --manifest-path src-tauri/Cargo.toml features::rgb::layout::tests`
Expected: PASS

- [ ] **Step 5: Закоммитить**

```bash
git add src-tauri/src/features/rgb/layout.rs src-tauri/src/features/rgb/mod.rs
git commit -m "feat(rgb): add 2D spatial layout transforms and bilinear LED sampler"
```

---

### Task 3: Движок эффектов в Rust (6 эффектов + сэмплер экрана Ambilight)

**Files:**
- Create: `src-tauri/src/features/rgb/effects.rs`
- Modify: `src-tauri/src/features/rgb/mod.rs`

**Interfaces:**
- Consumes: `FRAME_W`, `FRAME_H`, `RgbEffectKind`, `RgbEffectParams` из `rgb::model`.
- Produces:
  - `pub struct EffectTelemetry { pub temp_c: Option<f32>, pub load_pct: f32, pub screen_frame: Option<Vec<[u8; 3]>> }`
  - `pub struct EffectEngine` с методом `pub fn render(&mut self, time_secs: f32, dt_secs: f32, params: &RgbEffectParams, telemetry: &EffectTelemetry, out: &mut [[u8; 3]])`
  - `pub struct ScreenSampler` с методами `pub fn new() -> Self`, `pub fn set_active(&self, active: bool)`, `pub fn latest_frame(&self) -> Option<Vec<[u8; 3]>>`, `pub fn shutdown(&self)`

- [ ] **Step 1: Написать падающие юнит-тесты для всех 6 эффектов и деградации без телеметрии**

В `src-tauri/src/features/rgb/effects.rs`:
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::rgb::model::{RgbEffectKind, RgbEffectParams, FRAME_H, FRAME_W};

    #[test]
    fn procedural_effects_produce_non_black_varied_frames() {
        let mut engine = EffectEngine::new();
        let mut buf = vec![[0u8; 3]; FRAME_W * FRAME_H];
        let tele = EffectTelemetry { temp_c: None, load_pct: 0.0, screen_frame: None };

        for kind in [
            RgbEffectKind::RainbowWave,
            RgbEffectKind::AuroraPlasma,
            RgbEffectKind::GradientStatic,
            RgbEffectKind::MeteorRain,
        ] {
            let mut params = RgbEffectParams::default();
            params.kind = kind;
            engine.render(1.25, 0.033, &params, &tele, &mut buf);
            let non_black = buf.iter().filter(|p| **p != [0, 0, 0]).count();
            assert!(non_black > 50, "{kind:?} rendered mostly black");
        }
    }

    #[test]
    fn thermal_pulse_shifts_from_cool_to_hot_and_handles_missing_temp() {
        let mut engine = EffectEngine::new();
        let mut cold_buf = vec![[0u8; 3]; FRAME_W * FRAME_H];
        let mut hot_buf = vec![[0u8; 3]; FRAME_W * FRAME_H];
        let mut params = RgbEffectParams::default();
        params.kind = RgbEffectKind::ThermalPulse;

        // Без датчика температуры — спокойный холодный оттенок без паники
        engine.render(0.5, 0.033, &params, &EffectTelemetry { temp_c: None, load_pct: 10.0, screen_frame: None }, &mut cold_buf);
        // При 88°C доминирует красный канал
        engine.render(0.5, 0.033, &params, &EffectTelemetry { temp_c: Some(88.0), load_pct: 95.0, screen_frame: None }, &mut hot_buf);

        let avg_b_cold: u64 = cold_buf.iter().map(|p| p[2] as u64).sum();
        let avg_r_cold: u64 = cold_buf.iter().map(|p| p[0] as u64).sum();
        let avg_r_hot: u64 = hot_buf.iter().map(|p| p[0] as u64).sum();
        let avg_b_hot: u64 = hot_buf.iter().map(|p| p[2] as u64).sum();

        assert!(avg_b_cold > avg_r_cold);
        assert!(avg_r_hot > avg_b_hot);
    }

    #[test]
    fn screen_ambilight_smooths_and_boosts_screen_or_falls_back() {
        let mut engine = EffectEngine::new();
        let mut buf = vec![[0u8; 3]; FRAME_W * FRAME_H];
        let mut params = RgbEffectParams::default();
        params.kind = RgbEffectKind::ScreenAmbilight;
        params.smoothing = 0.5;
        params.saturation_boost = 1.4;

        // Без кадра экрана — мягкий градиентный fallback, не [0,0,0]
        engine.render(1.0, 0.033, &params, &EffectTelemetry { temp_c: None, load_pct: 0.0, screen_frame: None }, &mut buf);
        assert!(buf.iter().any(|p| *p != [0, 0, 0]));

        // С кадром экрана — EMA плавно приближает буфер к новому кадру
        let src = vec![[200, 40, 40]; FRAME_W * FRAME_H];
        engine.render(1.033, 0.033, &params, &EffectTelemetry { temp_c: None, load_pct: 0.0, screen_frame: Some(src) }, &mut buf);
        assert!(buf[0][0] > buf[0][1]);
    }
}
```

- [ ] **Step 2: Запустить тесты и убедиться, что они падают**

Run: `cargo test --manifest-path src-tauri/Cargo.toml features::rgb::effects::tests`
Expected: FAIL

- [ ] **Step 3: Реализовать 6 эффектов и неблокирующий `ScreenSampler` в `rgb/effects.rs`**

Реализовать:
- `RainbowWave`: комбинация проекции вдоль `angle_deg` и радиального расстояния от центра холста → `hsv_to_rgb((hue + time * speed * 0.25).fract(), 0.95, 1.0)`.
- `AuroraPlasma`: сумма трёх синусоид `sin(nx * scale * 4.0 + t) + sin(ny * scale * 3.0 - t * 0.7) + sin((nx + ny) * scale * 3.5 + t * 0.5)`, отображённая через трёхточечный градиент `primary_color → secondary_color → accent_color`.
- `GradientStatic`: пространственный линейный градиент под углом `angle_deg` между `primary_color` и `secondary_color`.
- `MeteorRain`: детерминированный набор из 14 комет с разными X-дорожками, скоростями и экспоненциально затухающими хвостами цвета `primary_color`/`secondary_color` поверх тёмной подложки (`8%` `accent_color`).
- `ThermalPulse`: маппинг `temp_c.unwrap_or(38.0)` на шкалу `35°C (голубой [0, 190, 255]) → 65°C (изумрудно-янтарный [255, 180, 30]) → 85°C+ (алый [255, 35, 35])` с радиальной пульсацией от центра частотой `0.8 + load_pct / 35.0`.
- `ScreenAmbilight`: если `screen_frame` присутствует, усиливает насыщенность в HSV на `saturation_boost` и смешивает с предыдущим буфером `EffectEngine::prev_ambilight` по коэффициенту `smoothing`; если `None` — рендерит `GradientStatic`.
- `ScreenSampler`: отдельный ленивый поток с `AtomicBool` (`active` и `stop`), который просыпается только при `active == true` (~15 FPS), захватывает основной монитор через `xcap::Monitor::all()`, даунсэмплит box-фильтром до `80×50` и кладёт в `Mutex<Option<Vec<[u8; 3]>>>`. При `active == false` поток спит без опроса GPU/DWM.

- [ ] **Step 4: Запустить тесты и убедиться, что они проходят**

Run: `cargo test --manifest-path src-tauri/Cargo.toml features::rgb::effects::tests`
Expected: PASS

- [ ] **Step 5: Закоммитить**

```bash
git add src-tauri/src/features/rgb/effects.rs src-tauri/src/features/rgb/mod.rs
git commit -m "feat(rgb): implement 6 spatial and reactive RGB effects with screen sampler"
```

---

### Task 4: Транспорты железа — OpenRGB SDK TCP, WLED UDP (`DRGB`/`DNRGB`) и детектор конфликтов

**Files:**
- Create: `src-tauri/src/features/rgb/openrgb.rs`
- Create: `src-tauri/src/features/rgb/wled.rs`
- Create: `src-tauri/src/features/rgb/conflicts.rs`
- Modify: `src-tauri/src/features/rgb/mod.rs`

**Interfaces:**
- Consumes: `RgbDevice`, `RgbLedNode`, `RgbTopology`, `RgbTransportKind`, `RgbConflictApp`, `OpenRgbLink`, `WledEndpoint` из `rgb::model`.
- Produces:
  - `openrgb::OpenRgbClient` (`connect(host: &str, port: u16) -> Result<Self, String>`, `enumerate_devices(&mut self) -> Result<Vec<RgbDevice>, String>`, `update_device_leds(&mut self, controller_idx: u32, leds: &[[u8; 3]]) -> Result<(), String>`, `protocol_version(&self) -> u32`)
  - `openrgb::parse_controller_data(controller_idx: u32, protocol_ver: u32, payload: &[u8]) -> Result<(RgbDevice, Option<i32>), String>` (чистый парсер пакета `ControllerData` + индекс режима `"Direct"`)
  - `openrgb::find_openrgb_exe(custom: Option<&str>) -> Option<PathBuf>` и `openrgb::spawn_openrgb_server(exe: &Path, port: u16) -> Result<(), String>`
  - `wled::encode_wled_packets(leds: &[[u8; 3]], timeout_secs: u8) -> Vec<Vec<u8>>` и `wled::WledSender`
  - `conflicts::detect_rgb_conflicts_from_names<S: AsRef<str>>(names: &[S]) -> Vec<RgbConflictApp>` и `conflicts::detect_rgb_conflicts() -> Vec<RgbConflictApp>`

- [ ] **Step 1: Написать падающие юнит-тесты бинарного протокола OpenRGB, чанкинга WLED (>490 LED) и конфликтов**

В `openrgb.rs`, `wled.rs` и `conflicts.rs`:
```rust
// openrgb.rs
#[test]
fn rejects_truncated_controller_packet_without_panic() {
    let bad = vec![0u8; 10];
    assert!(parse_controller_data(0, 3, &bad).is_err());
}

#[test]
fn encodes_header_and_update_leds_payload_matching_orgb_spec() {
    let pkt = build_update_leds_packet(2, &[[255, 128, 64], [10, 20, 30]]);
    assert_eq!(&pkt[0..4], b"ORGB");
    assert_eq!(u32::from_le_bytes(pkt[4..8].try_into().unwrap()), 2);
    assert_eq!(u32::from_le_bytes(pkt[8..12].try_into().unwrap()), 1050);
    // payload: data_size (u32 LE = 4 + 2 + 8 = 14), num_colors (u16 LE = 2), 2 × RGBX (0x00BBGGRR в LE = [R, G, B, 0])
    assert_eq!(&pkt[22..26], &[255, 128, 64, 0]);
    assert_eq!(&pkt[26..30], &[10, 20, 30, 0]);
}

// wled.rs
#[test]
fn uses_drgb_under_490_leds_and_chunks_dnrgb_over_490() {
    let short = vec![[1, 2, 3]; 60];
    let pkts = encode_wled_packets(&short, 2);
    assert_eq!(pkts.len(), 1);
    assert_eq!(pkts[0][0], 2); // DRGB
    assert_eq!(pkts[0].len(), 2 + 60 * 3);

    let long = vec![[9, 8, 7]; 600];
    let chunked = encode_wled_packets(&long, 2);
    assert_eq!(chunked.len(), 2);
    assert_eq!(chunked[0][0], 4); // DNRGB
    assert_eq!(u16::from_be_bytes([chunked[0][2], chunked[0][3]]), 0);
    assert_eq!(u16::from_be_bytes([chunked[1][2], chunked[1][3]]), 489);
}

// conflicts.rs
#[test]
fn detects_signalrgb_icue_and_aura_case_insensitively() {
    let found = detect_rgb_conflicts_from_names(&["SignalRgb.exe", "LightingService.exe", "explorer.exe"]);
    let ids: Vec<&str> = found.iter().map(|c| c.id.as_str()).collect();
    assert!(ids.contains(&"signalrgb"));
    assert!(ids.contains(&"armoury_crate"));
}
```

- [ ] **Step 2: Запустить тесты и убедиться, что они падают**

Run: `cargo test --manifest-path src-tauri/Cargo.toml features::rgb::`
Expected: FAIL

- [ ] **Step 3: Реализовать `openrgb.rs`, `wled.rs` и `conflicts.rs`**

Детали протоколов, которые необходимо зафиксировать точно по спецификации:
- **OpenRGB SDK (`openrgb.rs`):**
  - Заголовок 16 байт: `b"ORGB"`, `device_idx: u32 LE`, `pkt_id: u32 LE`, `pkt_size: u32 LE`. Таймаут `connect_timeout` = `400 мс`, `read/write_timeout` = `600 мс`, максимальный `pkt_size` ограничен `8 * 1024 * 1024` для защиты от некорректных пакетов.
  - Рукопожатие: отправить `SET_CLIENT_NAME (50)` (`"Lumen\0"`), затем `REQUEST_PROTOCOL_VERSION (40)` с версией `4u32`, прочитать согласованную `ver.min(4)`.
  - `CursorReader<'a>` с безопасными `read_u8`, `read_u16`, `read_i32`, `read_u32`, `read_string` (`u16 len` + `String::from_utf8_lossy`, проверка `remaining >= len`), возвращающий `Err("truncated packet")` при любой нехватке байт.
  - Парсинг `ControllerData` с учётом полей версий `v1..v4` (в `v3+` `mode_flags` расширены, в `v1+` читаются `modes`, `zones` + опциональная `matrix_map`, `leds`, `colors`). Если у зоны есть `matrix_map`, строить `RgbLedNode` по реальным координатам ячеек матрицы; если тип устройства `Cooler`/`Fan` — топология `Ring`; иначе `Linear`. Если найден режим с именем `"Direct"` (без учёта регистра), один раз отправить `RGBCONTROLLER_UPDATEMODE (1101)` для активации прямого стриминга.
- **WLED (`wled.rs`):**
  - При `leds.len() <= 490`: один пакет `DRGB` (`[2, timeout_secs, r0, g0, b0, ...]`).
  - При `leds.len() > 490`: чанки по `489` диодов в формате `DNRGB` (`[4, timeout_secs, start_hi, start_lo, r0, g0, b0, ...]`).
- **Конфликты (`conflicts.rs`):**
  - Группы: `signalrgb` (`signalrgb.exe`, `signalrgbcore.exe`), `armoury_crate` (`lightingservice.exe`, `armourycrate.service.exe`), `mystic_light` (`mystic_light_service.exe`, `ledkeeper2.exe`), `icue` (`icue.exe`), `razer_synapse` (`razer synapse 3.exe`, `rzsdkservice.exe`), `lconnect` (`l-connect 3.exe`), `lghub` (`lghub_agent.exe`).

- [ ] **Step 4: Запустить тесты и убедиться, что они проходят**

Run: `cargo test --manifest-path src-tauri/Cargo.toml features::rgb::`
Expected: PASS

- [ ] **Step 5: Закоммитить**

```bash
git add src-tauri/src/features/rgb/openrgb.rs src-tauri/src/features/rgb/wled.rs src-tauri/src/features/rgb/conflicts.rs src-tauri/src/features/rgb/mod.rs
git commit -m "feat(rgb): implement OpenRGB SDK client, WLED UDP sender, and conflict detector"
```

---

### Task 5: Рантайм Rust (`rgb/mod.rs`), фоновый цикл 30 FPS, Tauri-команды и `shutdown_all`

**Files:**
- Modify: `src-tauri/src/features/rgb/mod.rs`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src-tauri/src/shell/mod.rs`

**Interfaces:**
- Consumes: `rgb::model`, `rgb::layout`, `rgb::effects`, `rgb::openrgb`, `rgb::wled`, `rgb::conflicts`, `StatsState`, `HwMonState`, `AppState`, `crate::core::catalog`.
- Produces:
  - `pub struct RgbState` + `pub fn new_state(root: &Path) -> RgbState`
  - `pub fn spawn(app: AppHandle)` и `pub fn shutdown(app: &AppHandle)`
  - Tauri commands:
    - `rgb_snapshot(app: AppHandle, state: State<'_, RgbState>) -> Result<RgbLiveSnapshot, String>`
    - `rgb_save_config(app: AppHandle, app_state: State<'_, AppState>, state: State<'_, RgbState>, config: RgbConfig) -> Result<RgbLiveSnapshot, String>`
    - `rgb_set_master(app: AppHandle, app_state: State<'_, AppState>, state: State<'_, RgbState>, enabled: bool) -> Result<RgbLiveSnapshot, String>`
    - `rgb_rescan(app: AppHandle, state: State<'_, RgbState>) -> Result<RgbLiveSnapshot, String>`
    - `rgb_launch_openrgb(app: AppHandle, state: State<'_, RgbState>) -> Result<RgbLiveSnapshot, String>`
    - `rgb_preview_heartbeat(state: State<'_, RgbState>) -> Result<(), String>`

- [ ] **Step 1: Написать падающие юнит-тесты жизненного цикла превью-стрима, сохранения `rgb.json` и blackout-кадра**

В `src-tauri/src/features/rgb/mod.rs`:
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn preview_is_active_only_within_heartbeat_ttl() {
        let now = Instant::now();
        assert!(!is_preview_active(None, now));
        assert!(is_preview_active(Some(now - Duration::from_millis(1500)), now));
        assert!(!is_preview_active(Some(now - Duration::from_millis(3500)), now));
    }

    #[test]
    fn roundtrips_config_to_disk_with_auto_placements() {
        let dir = std::env::temp_dir().join(format!("lumen-rgb-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let mut cfg = RgbConfig::default();
        cfg.master_brightness = 72;
        save_config_file(&dir, &cfg).unwrap();
        let loaded = load_config_file(&dir);
        assert_eq!(loaded.master_brightness, 72);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
```

- [ ] **Step 2: Запустить тесты и убедиться, что они падают**

Run: `cargo test --manifest-path src-tauri/Cargo.toml features::rgb::tests`
Expected: FAIL

- [ ] **Step 3: Реализовать `RgbState`, цикл `30 FPS`, команды и хук `shutdown_all`**

Ключевые детали реализации в `rgb/mod.rs`:
- Цикл потока проверяет `stop_flag: AtomicBool` и `catalog::enabled(&app, "rgb")`.
- Если фича выключена или `!cfg.master_enabled`: выключает `ScreenSampler::set_active(false)`, при переходе из `active -> inactive` один раз шлёт чёрный кадр `[0, 0, 0]` во все активные физические устройства (гашение подсветки по мастер-тумблеру) и ждёт на `Condvar::wait_timeout(..., Duration::from_millis(500))` (`0%` CPU).
- Если активна: включает `ScreenSampler` только когда `cfg.active_effect.kind == RgbEffectKind::ScreenAmbilight`, берёт `cpu_temp`/`gpu_temp`/`cpu` из `StatsState` (с fallback на `HwMonState`), рендерит буфер `80×50`, сэмплирует устройства, отправляет изменённые буферы в `OpenRgbClient` и `WledSender`.
- Если `is_preview_active(last_heartbeat, Instant::now())` (`TTL = 3000 мс`), не чаще `20 FPS` эмитит `"rgb-frame"` с `RgbFrameEvent` (base64 буфера `80×50×3` и `device_leds`).
- Раз в `5 секунд` обновляет список `conflicts` и при `openrgb.enabled && !openrgb_connected` делает лёгкую попытку переподключения.
- Для каждого вновь обнаруженного устройства OpenRGB или WLED, которого ещё нет в `cfg.placements`, автоматически раскладывает карточку на свободной позиции холста.
- В `shutdown(app)`: ставит `stop_flag = true`, будит `Condvar`, останавливает `ScreenSampler`, и если `cfg.blackout_on_exit` — отправляет `[0, 0, 0]` перед закрытием соединений.
- Зарегистрировать `rgb::new_state(&root)`, `("rgb", rgb::spawn)` и все 6 команд в `src-tauri/src/lib.rs`, а `crate::features::rgb::shutdown(app);` — в `src-tauri/src/shell/mod.rs`.

- [ ] **Step 4: Проверить сборку и тесты Rust всего крейта**

Run: `cargo test --manifest-path src-tauri/Cargo.toml`
Expected: PASS (все существующие и новые Rust-тесты зелёные).

- [ ] **Step 5: Закоммитить**

```bash
git add src-tauri/src/features/rgb/mod.rs src-tauri/src/lib.rs src-tauri/src/shell/mod.rs
git commit -m "feat(rgb): wire 30fps Rust render loop, Tauri commands, and clean shutdown"
```

---

### Task 6: Клиентская модель холста, API-клиент и браузерные моки (`src/features/rgb/model.ts`, `src/shared/api/*`)

**Files:**
- Create: `src/features/rgb/model.ts`
- Create: `src/features/rgb/model.test.ts`
- Modify: `src/shared/api/mocks.ts`
- Modify: `src/shared/api/features.ts`

**Interfaces:**
- Consumes: `Rgb*` типы из `@shared/model/types`, `call` и `desktop` из `@shared/api/client`.
- Produces:
  - В `featuresApi` (`@shared/api`): `rgbSnapshot()`, `rgbSaveConfig(config)`, `rgbSetMaster(enabled)`, `rgbRescan()`, `rgbLaunchOpenRgb()`, `rgbPreviewHeartbeat()`.
  - В `src/shared/api/mocks.ts`: `sampleRgbLive: RgbLiveSnapshot`.
  - В `src/features/rgb/model.ts`:
    - `CANVAS_W = 320`, `CANVAS_H = 200`, `FRAME_W = 80`, `FRAME_H = 50`
    - `EFFECT_CATALOG: { id: RgbEffectKind; label: string; subtitle: string; reactive?: "screen" | "temp" }[]`
    - `PALETTE_PRESETS: { id: string; label: string; colors: [[number, number, number], [number, number, number], [number, number, number]] }[]`
    - `decodeRgbBytes(b64: string): Uint8Array`
    - `ledCanvasPoint(node: RgbLedNode, placement: RgbPlacement): { x: number; y: number }`
    - `renderPreviewFrameJs(timeSecs: number, params: RgbEffectParams, tempC: number | null, outRgba: Uint8ClampedArray): void` (для живого `600×900` браузерного превью на `127.0.0.1:1450`, когда `desktop() === false`)
    - `sampleFrameAt(rgba: Uint8ClampedArray, cx: number, cy: number, brightnessScale: number): [number, number, number]`

- [ ] **Step 1: Написать падающие Vitest-тесты клиентской модели и декодирования base64-кадров**

В `src/features/rgb/model.test.ts`:
```ts
import { describe, expect, it } from "vitest";
import {
  CANVAS_H,
  CANVAS_W,
  FRAME_H,
  FRAME_W,
  decodeRgbBytes,
  ledCanvasPoint,
  renderPreviewFrameJs,
  sampleFrameAt,
} from "./model";

describe("rgb client model", () => {
  it("decodes base64 RGB triples accurately", () => {
    // 2 пикселя: [255, 0, 128] и [10, 20, 30]
    const raw = Uint8Array.from([255, 0, 128, 10, 20, 30]);
    const b64 = btoa(String.fromCharCode(...raw));
    expect(Array.from(decodeRgbBytes(b64))).toEqual([255, 0, 128, 10, 20, 30]);
  });

  it("maps rotated and clamped LED coordinates onto canvas", () => {
    const pt = ledCanvasPoint(
      { index: 0, name: "LED 1", lx: 1, ly: 0.5 },
      {
        deviceId: "fan1",
        x: 160,
        y: 100,
        width: 80,
        height: 40,
        scale: 1,
        rotationDeg: 90,
        flipX: false,
        flipY: false,
        enabled: true,
        brightness: 100,
        topologyOverride: null,
      },
    );
    expect(pt.x).toBeCloseTo(160, 2);
    expect(pt.y).toBeCloseTo(140, 2);
    expect(pt.x).toBeLessThanOrEqual(CANVAS_W);
    expect(pt.y).toBeLessThanOrEqual(CANVAS_H);
  });

  it("renders non-empty RGBA preview buffer in browser mode for every effect", () => {
    const rgba = new Uint8ClampedArray(FRAME_W * FRAME_H * 4);
    renderPreviewFrameJs(
      1.5,
      {
        kind: "aurora_plasma",
        speed: 1,
        scale: 1,
        angleDeg: 45,
        primaryColor: [0, 229, 255],
        secondaryColor: [168, 85, 247],
        accentColor: [244, 63, 94],
        tempSource: "max",
        saturationBoost: 1.3,
        smoothing: 0.65,
      },
      54,
      rgba,
    );
    const [r, g, b] = sampleFrameAt(rgba, 120, 80, 1);
    expect(r + g + b).toBeGreaterThan(0);
    expect(rgba[3]).toBe(255);
  });
});
```

- [ ] **Step 2: Запустить Vitest и убедиться, что тест падает**

Run: `npx vitest run src/features/rgb/model.test.ts`
Expected: FAIL

- [ ] **Step 3: Реализовать `src/features/rgb/model.ts`, моки `sampleRgbLive` и методы `featuresApi`**

В `src/shared/api/mocks.ts` добавить реалистичный `sampleRgbLive` с виртуальным стендом из 6 устройств ПК, аккуратно расставленных по холсту `320×200`. В `src/shared/api/features.ts` добавить методы `rgbSnapshot`, `rgbSaveConfig` (в браузерном режиме мутирует и возвращает обновлённый мок-снапшот, чтобы все контролы в `http://127.0.0.1:1450` интерактивно сохраняли состояние), `rgbSetMaster`, `rgbRescan`, `rgbLaunchOpenRgb`, `rgbPreviewHeartbeat`.

- [ ] **Step 4: Запустить Vitest и убедиться, что тесты проходят**

Run: `npx vitest run src/features/rgb/model.test.ts`
Expected: PASS

- [ ] **Step 5: Закоммитить**

```bash
git add src/features/rgb/model.ts src/features/rgb/model.test.ts src/shared/api/mocks.ts src/shared/api/features.ts
git commit -m "feat(rgb): add frontend spatial math, browser shader preview, and API client"
```

---

### Task 7: Интерактивный 2D-холст, экран «Подсветка» (Tailwind-only), роутинг и проверка `npm run check`

**Files:**
- Create: `src/features/rgb/canvas-stage.tsx`
- Create: `src/features/rgb/view.tsx`
- Create: `src/features/rgb/screen.tsx`
- Create: `src/features/rgb/index.ts`
- Modify: `src/shared/ui/icons.tsx`
- Modify: `src/pages/home/home-view.tsx`
- Modify: `src/app/main-routes.tsx`

**Interfaces:**
- Consumes: `featuresApi` (`@shared/api`), `sampleRgbLive` (`@shared/api/mocks`), `src/features/rgb/model.ts`, `notify` (`@shared/notifications`).
- Produces:
  - `RgbScreen` (`@features/rgb`), подключённый в `MainRoutes` по пути `/main/rgb`, команду на главной странице и SVG-иконку призмы/свечения в `icons.tsx`.

- [ ] **Step 1: Реализовать интерактивный 2D-холст `src/features/rgb/canvas-stage.tsx` (строго Tailwind)**

Компонент рендерит:
- Контейнер с соотношением `16:10` (`aspect-[16/10] w-full relative overflow-hidden rounded-xl border border-line bg-black/80 select-none`).
- `<canvas width={80} height={50} className="h-full w-full object-cover opacity-85" />` — рисует приходящий из `"rgb-frame"` буфер `rgb_b64` (а при `desktop() === false` — `requestAnimationFrame` с `renderPreviewFrameJs`, останавливаемый при `!masterEnabled`).
- Поверх холста — интерактивные рамки устройств (`RgbDevice` + `RgbPlacement`) с `onPointerDown` / `onPointerMove` / `onPointerUp` (`setPointerCapture`) для плавного перетаскивания по сетке `320×200`, отображением названия устройства и точек каждого светодиода (`RgbLedNode`) с их реальным сэмплированным цветом и лёгким `boxShadow` свечением.
- Компактный инспектор выбранного на холсте устройства: поворот `+90°`, слайдер масштаба (`0.4×..2.5×`), отражение `X`/`Y`, индивидуальная яркость (`0..100%`), выбор топологии (`Авто / Линия / Кольцо / Матрица`) и тумблер отключения устройства.

- [ ] **Step 2: Реализовать `view.tsx`, `screen.tsx`, `index.ts` и подключить роут, главную и иконку**

- В `src/features/rgb/view.tsx` (только утилиты Tailwind, без единого кастомного класса в CSS):
  - **Шапка:** мастер-тумблер «Подсветка», слайдер общей яркости `0–100%`, бейдж статуса (`OpenRGB · N устр.`, `Виртуальный стенд` или кнопка «Запустить OpenRGB» если `openrgbExeFound && !openrgbConnected`), кнопка «Пересканировать».
  - **Баннер конфликтов** (если `live.conflicts.length > 0`): спокойное предупреждение со списком запущенных RGB-программ, которые могут перехватывать подсветку.
  - **Секция 2D-холста:** `RgbCanvasStage`.
  - **Переключатель вкладок «Эффекты» / «Устройства»:**
    - Вкладка **«Эффекты»**: сетка карточек 6 эффектов (`Спиральная радуга`, `Кибер-плазма`, `Ambilight (Экран)`, `Термо-пульс ПК`, `Метеоры`, `Градиент`), быстрые пресеты палитр (Киберпанк, Аврора, Закат, Лёд, Лава) и настройки активного эффекта (`Скорость`, `Масштаб`, `Угол`, `Цвета 1/2/3`, выбор датчика `CPU / GPU / Макс` для `thermal_pulse`, `Насыщенность` и `Сглаживание` для `screen_ambilight`).
    - Вкладка **«Устройства»**: список всех устройств с числом LED и транспортом, переключатель «Виртуальный стенд ПК», блок настройки подключения OpenRGB (`host`, `port`, тумблер) и форма добавления/удаления сетевых контроллеров WLED (`Имя`, `IP-адрес`, `Порт 21324`, `Кол-во LED`).
- В `src/features/rgb/screen.tsx`: начальная загрузка `api.rgbSnapshot()`, подписка на `"rgb-frame"` и `"rgb-state"`, `setInterval` на `1500 мс` для `api.rgbPreviewHeartbeat()` пока компонент смонтирован и `document.visibilityState === "visible"`, плюс debounce `120 мс` на `rgbSaveConfig` при движении ползунков и перетаскивании по холсту.
- Подключить иконку `"rgb"` в `src/shared/ui/icons.tsx`, карточку на главной в `src/pages/home/home-view.tsx` и роут в `src/app/main-routes.tsx`.

- [ ] **Step 3: Запустить полную проверку проекта (`npm run check`)**

Run: `npm run check`
Expected: PASS (`tsc --noEmit`, все Vitest-тесты и все `cargo test` проходят без ошибок и предупреждений).

- [ ] **Step 4: Визуально проверить UI в браузерном превью `http://127.0.0.1:1450` (600×900)**

Поднять Vite на порту `1450` (если не запущен): `pnpm exec vite --port 1450 --strictPort --host 127.0.0.1`, открыть `http://127.0.0.1:1450/#/main/rgb` с размером вьюпорта `600×900` (`innerWidth === 600 && innerHeight === 900`), убедиться в работе живого шейдера на холсте, перетаскивания устройств, переключения всех 6 эффектов и добавления WLED-ленты без горизонтального скролла.

- [ ] **Step 5: Закоммитить**

```bash
git add src/features/rgb src/shared/ui/icons.tsx src/pages/home/home-view.tsx src/app/main-routes.tsx
git commit -m "feat(rgb): build SignalRGB-style 2D canvas UI, effect controls, and routing"
```
