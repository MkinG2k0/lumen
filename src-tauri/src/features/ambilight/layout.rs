use crate::features::ambilight::model::{AmbilightLayoutConfig, AmbilightZone, StartCorner};

#[derive(Debug, Clone, Copy)]
enum Side {
    Bottom,
    Right,
    Top,
    Left,
}

/// Возвращает итоговые зоны захвата экрана для каждого диода ленты.
/// Если импортированы точные зоны из RambiBox (`custom_zones`), использует их;
/// иначе строит зоны по простой периметральной схеме (стороны + угол старта + направление + пропуск).
pub fn resolve_zones(layout: &AmbilightLayoutConfig) -> Vec<AmbilightZone> {
    if let Some(custom) = &layout.custom_zones {
        if !custom.is_empty() {
            return custom.iter().map(AmbilightZone::normalized).collect();
        }
    }
    build_perimeter_zones(layout)
}

pub fn build_perimeter_zones(layout: &AmbilightLayoutConfig) -> Vec<AmbilightZone> {
    let mut zones = Vec::with_capacity(layout.total_leds());

    // Пропущенные диоды в начале ленты остаются тёмными (enabled = false).
    for _ in 0..layout.skip_start {
        zones.push(AmbilightZone {
            left: 0.0,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
            enabled: false,
        });
    }

    let dh = layout.depth_horizontal.clamp(0.02, 0.4);
    let dv = layout.depth_vertical.clamp(0.02, 0.4);

    // Порядок обхода сторон при взгляде спереди экрана (как в RambiBox).
    // По часовой (clockwise): Bottom(R->L) -> Left(B->T) -> Top(L->R) -> Right(T->B)
    // Против часовой (!clockwise): Right(B->T) -> Top(R->L) -> Left(T->B) -> Bottom(L->R)
    let order: [(Side, bool); 4] = match (layout.start_corner, layout.clockwise) {
        // bool = forward (для Top/Bottom: true = слева направо; для Left/Right: true = сверху вниз)
        (StartCorner::BottomRight, false) => [
            (Side::Right, false),
            (Side::Top, false),
            (Side::Left, true),
            (Side::Bottom, true),
        ],
        (StartCorner::BottomRight, true) => [
            (Side::Bottom, false),
            (Side::Left, false),
            (Side::Top, true),
            (Side::Right, true),
        ],
        (StartCorner::BottomLeft, false) => [
            (Side::Bottom, true),
            (Side::Right, false),
            (Side::Top, false),
            (Side::Left, true),
        ],
        (StartCorner::BottomLeft, true) => [
            (Side::Left, false),
            (Side::Top, true),
            (Side::Right, true),
            (Side::Bottom, false),
        ],
        (StartCorner::TopLeft, false) => [
            (Side::Left, true),
            (Side::Bottom, true),
            (Side::Right, false),
            (Side::Top, false),
        ],
        (StartCorner::TopLeft, true) => [
            (Side::Top, true),
            (Side::Right, true),
            (Side::Bottom, false),
            (Side::Left, false),
        ],
        (StartCorner::TopRight, false) => [
            (Side::Top, false),
            (Side::Left, true),
            (Side::Bottom, true),
            (Side::Right, false),
        ],
        (StartCorner::TopRight, true) => [
            (Side::Right, true),
            (Side::Bottom, false),
            (Side::Left, false),
            (Side::Top, true),
        ],
    };

    for (side, forward) in order {
        let count = match side {
            Side::Bottom => layout.bottom,
            Side::Right => layout.right,
            Side::Top => layout.top,
            Side::Left => layout.left,
        };
        if count == 0 {
            continue;
        }
        let n = count as f32;
        for i in 0..count {
            let idx = if forward { i } else { count - 1 - i } as f32;
            let t0 = idx / n;
            let t1 = (idx + 1.0) / n;
            let zone = match side {
                Side::Top => AmbilightZone {
                    left: t0,
                    top: 0.0,
                    right: t1,
                    bottom: dh,
                    enabled: true,
                },
                Side::Bottom => AmbilightZone {
                    left: t0,
                    top: 1.0 - dh,
                    right: t1,
                    bottom: 1.0,
                    enabled: true,
                },
                Side::Left => AmbilightZone {
                    left: 0.0,
                    top: t0,
                    right: dv,
                    bottom: t1,
                    enabled: true,
                },
                Side::Right => AmbilightZone {
                    left: 1.0 - dv,
                    top: t0,
                    right: 1.0,
                    bottom: t1,
                    enabled: true,
                },
            };
            zones.push(zone.normalized());
        }
    }

    zones
}
