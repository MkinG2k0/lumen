# Дизайн-система Lumen: Apple Widgets (OLED Telemetry)

Эта спецификация фиксирует визуальный язык, архитектуру токенов и UX-паттерны, внедрённые в Lumen на основе референсов кастомных виджетов Apple Watch / iOS.

## Референсы

- [apple-widgets-01.jpg](./references/apple-widgets-01.jpg) — дуги, погодные/световые капсулы (`Desk Lamp 80%`), спарклайны и бары тренировок
- [apple-widgets-02.jpg](./references/apple-widgets-02.jpg) — кольцевые прогрессы, вертикальные гистограммы, барометр, дневная полоса (`DAYLIGHT`)
- [apple-widgets-03.jpg](./references/apple-widgets-03.jpg) — кривая заката/дня (`Sunset / Last Light`), капсулы заряда (`AirPods Pro 80% / 20% / 10%`), двойные дуги
- [apple-widgets-04.jpg](./references/apple-widgets-04.jpg) — слайдеры ламп (`Accent Lamp 64%`), зоны пульса, ночные/водные столбики, посадочные талоны

---

## 1. Философия и визуальные принципы

1. **Glanceable Telemetry (мгновенная считываемость)**
   - Крупные табличные цифры (`font-mono tabular-nums`), минимум текстового шума, верхнерегистровые микро-заголовки (`10px`, `font-semibold uppercase tracking-[0.08em] text-faint`).
2. **Минимум градиентов — чистые OLED-поверхности**
   - В теме `apple-widgets` фон окна `#000000`, карточки `.aw-widget` — плоский `#0b0b0e` с `1px` обводкой `rgba(255, 255, 255, 0.085)` и тонким верхним бликом `inset 0 1px 0 rgba(255, 255, 255, 0.04)`.
   - Внутренние подблоки `.aw-subcard` — `#141418` со скруглением `14px` (`rounded-xl` / `rounded-[14px]`).
   - Полосы прогресса (PWM, RAM, VRAM, диски, батарея) — **сплошной** цвет сигнала; градиенты используются только там, где они несут смысл спектра (температура, мощность) или лёгкой заливки под графиком (`opacity 0.16–0.18`).
3. **Разделение раскладки и расцветки**
   - Компоновка виджетов едина для всех тем, а цветность полностью определяется темой.
   - В монохромных темах (`graphite`, `chalk`) и одноакцентных (`midnight`, `ember`, `moss`, `plum`, `windows`) все 5 сигналов дублируют базовый `--color-signal`, сохраняя строгий минимализм.

---

## 2. Глобальная 5-сигнальная система токенов

Реализовано в `src/app/styles.css`, `src/shared/lib/theme.ts` и `src/pages/settings/theme-section.tsx`:

| Токен | Роль в UI | Значение в `apple-widgets` | Значение в `graphite` |
| --- | --- | --- | --- |
| `--color-signal` | Главный акцент (CPU, активные тумблеры, зарядка, ↑ отдача, следующий намаз) | `#30d158` | `#ffffff` |
| `--color-signal-2` | Вторичный акцент (RAM, ↓ скачивание, частоты, наушники/медиа) | `#64d2ff` | `#ffffff` |
| `--color-signal-3` | Третичный акцент (GPU, напряжения, Bluetooth, клавиатуры) | `#bf5af2` | `#ffffff` |
| `--color-signal-4` | Четвёртый акцент (VRAM, загрузка/PWM-датчики, режим «Тишина», ночь) | `#5e5ce6` | `#ffffff` |
| `--color-signal-5` | Пятый акцент (Диски, мощность, температуры, кривые вентиляторов, солнечный цикл) | `#ff9f0a` | `#ffffff` |
| `--color-mid` | Среднее/предупреждение (нагрев ≥ 68–70°C, нагрузка ≥ 72%, калибровка, заряд ≤ 30%) | `#ff9f0a` | `#fbbf24` |
| `--color-warn` | Критический статус (нагрев ≥ 85°C, нагрузка ≥ 90%, заряд ≤ 15%) | `#ff453a` | `#f87171` |
| `--aw-track` | Фон треков прогресса и колец | `rgba(255, 255, 255, 0.08)` | `rgba(255, 255, 255, 0.09)` |
| `--aw-grid` | Пунктирная сетка графиков | `rgba(255, 255, 255, 0.055)` | `rgba(255, 255, 255, 0.06)` |

### Кастомные темы и конфиг
- В `CustomThemeColors` (`src/shared/lib/theme.ts`) поля `signal2`–`signal5`, `mid` и `warn` опциональны (если не заданы, наследуются от `signal` / дефолтов).
- В конструкторе тем (`Настройки → Тема → своя тема`) базовый режим показывает только 4 цвета (`фон`, `текст`, `линия`, `акцент`), а **«продвинутый режим · сигналы и статусы»** раскрывает `сигнал 2–5`, `mid` и `warn`.
- Кастомные темы сохраняются в `lumen.customThemes` и попадают в экспорт/импорт профиля (`src/pages/settings/config-bundle.ts`).

---

## 3. Паттерны компонентов

1. **Контейнеры**:
   - Карточка-виджет: `.aw-widget rounded-[18px] border border-line bg-surface p-3`
   - Внутренний блок/плитка: `.aw-subcard rounded-xl border border-line/70 bg-raised px-2.5 py-2`
2. **Сегментные переключатели (Segmented Control)**:
   - Внешний контейнер: `rounded-xl bg-panel p-0.5`
   - Активная кнопка (`aria-pressed="true"`): `bg-raised text-ink`
3. **Дуговые кольца (`RingGauge`, `PrayerRing`, `BatteryRing`)**:
   - Открытая дуга `270°` (`rotate(135)`, `strokeDasharray = 0.75 * C`), скруглённые концы (`strokeLinecap="round"`).
   - В центре — крупная табличная цифра и подпись (`CPU`, `GPU`, `осталось`, `⚡`).
4. **Графики (`Sparkline`, `TileSparkline`, `DetailSparkline`, `SolarDayArc`, `CurveCard`)**:
   - Для SVG с `preserveAspectRatio="none"` **никогда** не рисовать `<circle>` внутри SVG (он сплющивается по горизонтали). Финальную/активную точку рендерить как HTML `<span>` с `rounded-full` и `box-shadow` в `relative`-обёртке с точными координатами SVG.
   - Вертикальные пунктирные засечки через `var(--aw-grid)` с `vectorEffect="non-scaling-stroke"`.
5. **Спектральные пилюли (`SpectrumPill`)**:
   - Компактная карточка `aw-subcard` со значением, цветной точкой и позицией маркера на горизонтальной шкале.

---

## 4. Статус переработки экранов

### Переведены на дизайн-систему
- **Нагрузка** (`src/features/load/view.tsx`, `widgets.tsx`, `history.ts`) — кольца CPU/GPU, живые спарклайны с историей, спектральные пилюли, ядра, RAM/VRAM/Сеть/Диски.
- **Датчики** (`src/features/sensors/view.tsx`, `widgets.tsx`) — семантические цвета по типу датчика, `TileSparkline`, `DetailSparkline`, шкалы `min–max`.
- **Время намаза** (`src/features/prayer/view.tsx`, `widgets.tsx`) — `PrayerRing`, суточная астрономическая кривая `SolarDayArc`, расписание дня.
- **Вентиляторы** (`src/features/fans/view.tsx`) — активные тумблеры на `--color-signal`, полосы PWM, плитки RPM, превью кривых с круглой точкой.
- **Устройства и мыши** (`src/features/devices/view.tsx`, `detail.tsx`, `mouse-stage.tsx`) — капсулы заряда (включая AirPods `L / R / кейс`), сцена MX Master 4 / G304, сегментные табы.
- **Телефон** (`src/features/phone/view.tsx`) — `BatteryRing`, быстрые действия, поднятая бенто-сетка телеметрии 2×2, галерея и файлы на ПК.
- **Подсветка** (`src/features/rgb/view.tsx`, `canvas-stage.tsx`) — шапка с яркостью, 2D-холст, инспектор устройств, OpenRGB/WLED без жёстких Tailwind-цветов.

### Следующие кандидаты
- **ИБП** (`src/features/ups/`)
- **Аудио** (`src/features/audio/`) и **Медиа** (`src/features/media/`)
- **Оверлей / HUD** (`src/features/hud/`)
- **Буфер** (`src/features/clipboard/`), **Заметки** (`src/features/notes/`), **Климат** (`src/features/climate/`)
