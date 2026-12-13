use crate::core::models::DockPrefs;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DockEdge {
    Bottom = 0,
    Top = 1,
    Left = 2,
    Right = 3,
}

pub(crate) fn parse_edge(value: &str) -> DockEdge {
    match value {
        "top" => DockEdge::Top,
        "left" => DockEdge::Left,
        "right" => DockEdge::Right,
        _ => DockEdge::Bottom,
    }
}

pub(crate) fn edge_from(code: u8) -> DockEdge {
    match code {
        1 => DockEdge::Top,
        2 => DockEdge::Left,
        3 => DockEdge::Right,
        _ => DockEdge::Bottom,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolsPlace {
    Right,
    Left,
    Above,
    Below,
}

pub(crate) fn parse_place(value: &str) -> ToolsPlace {
    match value {
        "left" => ToolsPlace::Left,
        "above" => ToolsPlace::Above,
        "below" => ToolsPlace::Below,
        _ => ToolsPlace::Right,
    }
}

/// Панель нагрузки ПК стоит слева от тулбара приложений (или сверху для бокового тулбара),
/// не перекрываясь с панелью значков.
pub(crate) fn sensors_place(edge: DockEdge, tools: ToolsPlace) -> ToolsPlace {
    match edge {
        DockEdge::Left | DockEdge::Right => {
            if tools == ToolsPlace::Above {
                ToolsPlace::Below
            } else {
                ToolsPlace::Above
            }
        }
        DockEdge::Bottom | DockEdge::Top => {
            if tools == ToolsPlace::Left {
                ToolsPlace::Right
            } else {
                ToolsPlace::Left
            }
        }
    }
}

pub(crate) fn dock_visible(taskbar_shown: bool, enabled: bool) -> bool {
    !taskbar_shown && enabled
}

pub(crate) fn prefer_saved_height(saved: u32, measured: f64) -> f64 {
    let saved = saved as f64;
    if saved.is_finite() && saved >= 1.0 {
        saved
    } else if measured.is_finite() && measured >= 1.0 {
        measured
    } else {
        1.0
    }
}

pub(crate) fn bar_place(_label: &str, prefs: &DockPrefs) -> (DockEdge, bool) {
    (parse_edge(&prefs.apps_edge), false)
}

/// Верх спрятанного окна. `peek == 0` — верх совпадает с нижним краем экрана.
pub(crate) fn dock_peek_y(rest_y: i32, height: i32, margin_px: i32, peek: i32) -> i32 {
    let peek = peek.clamp(0, height.max(0));
    rest_y + height + margin_px - peek
}

pub(crate) fn dock_peek_px(logical: u32, scale: f64) -> i32 {
    let scale = if scale.is_finite() {
        scale.max(0.5)
    } else {
        1.0
    };
    (logical as f64 * scale).round().max(0.0) as i32
}

/// Высота и верх окна при постоянной высоте `rest_h` (без ресайза WebView2 при анимации).
pub(crate) fn dock_applied_box(
    rest_y: i32,
    rest_h: i32,
    margin_px: i32,
    peek_px: i32,
    auto_hide: bool,
    revealed: bool,
) -> (i32, i32) {
    let h = rest_h.max(1);
    if auto_hide && !revealed {
        let peek = peek_px.clamp(0, h);
        if peek == 0 {
            (rest_y.saturating_add(h).saturating_add(margin_px.max(0)).saturating_add(4), h)
        } else {
            (dock_peek_y(rest_y, h, margin_px, peek), h)
        }
    } else {
        (rest_y, h)
    }
}

pub(crate) fn dock_ease(t: f64) -> f64 {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        1.0
    };
    1.0 - (1.0 - t).powi(3)
}

/// Show Desktop увозит обычное окно в (-32000, -32000). Тулбар там не стоит.
pub(crate) fn dock_iconic_park(x: i32, y: i32) -> bool {
    x <= -32000 || y <= -32000
}

/// Точка внутри прямоугольника `(x, y, w, h)`.
pub(crate) fn point_in_rect(x: i32, y: i32, rect: (i32, i32, i32, i32)) -> bool {
    let (rx, ry, rw, rh) = rect;
    rw > 0
        && rh > 0
        && x >= rx
        && x < rx.saturating_add(rw)
        && y >= ry
        && y < ry.saturating_add(rh)
}

/// Объединённый отрезок всех частей тулбара вдоль его края монитора `(start, len)`.
pub(crate) fn dock_edge_span(
    edge: DockEdge,
    mon_x: i32,
    mon_y: i32,
    mon_w: i32,
    mon_h: i32,
    rects: &[(i32, i32, i32, i32)],
) -> Option<(i32, i32)> {
    let vertical = matches!(edge, DockEdge::Left | DockEdge::Right);
    let mon_start = if vertical { mon_y } else { mon_x };
    let mon_span = if vertical { mon_h } else { mon_w };
    if mon_span <= 0 {
        return None;
    }
    let mon_end = mon_start.saturating_add(mon_span);
    let mut min_start = i32::MAX;
    let mut max_end = i32::MIN;
    for &(rx, ry, rw, rh) in rects {
        if rw <= 0 || rh <= 0 {
            continue;
        }
        let (s, l) = if vertical { (ry, rh) } else { (rx, rw) };
        let e = s.saturating_add(l);
        if s < min_start {
            min_start = s;
        }
        if e > max_end {
            max_end = e;
        }
    }
    if min_start == i32::MAX {
        return None;
    }
    let start = min_start.clamp(mon_start, mon_end);
    let end = max_end.clamp(mon_start, mon_end);
    (end > start).then_some((start, end - start))
}

/// Прямоугольник зоны открытия у края монитора по месту тулбара.
#[allow(clippy::too_many_arguments)]
pub(crate) fn dock_reveal_rect(
    mon_x: i32,
    mon_y: i32,
    mon_w: i32,
    mon_h: i32,
    edge: DockEdge,
    span_start: i32,
    span_len: i32,
    zone_px: i32,
    width_pct: u32,
) -> (i32, i32, i32, i32) {
    let vertical = matches!(edge, DockEdge::Left | DockEdge::Right);
    let mon_w = mon_w.max(1);
    let mon_h = mon_h.max(1);
    let (mon_start, mon_span, mon_cross) = if vertical {
        (mon_y, mon_h, mon_w)
    } else {
        (mon_x, mon_w, mon_h)
    };
    let depth = zone_px.clamp(1, mon_cross);
    let base_len = span_len.clamp(1, mon_span);
    let pct = width_pct.clamp(10, 500) as f64 / 100.0;
    let len = ((base_len as f64) * pct)
        .round()
        .clamp(1.0, mon_span as f64) as i32;
    let center = span_start as f64 + (base_len as f64) / 2.0;
    let max_start = mon_start.saturating_add(mon_span - len);
    let along = ((center - (len as f64) / 2.0).round() as i32).clamp(mon_start, max_start);
    match edge {
        DockEdge::Bottom => (along, mon_y.saturating_add(mon_h - depth), len, depth),
        DockEdge::Top => (along, mon_y, len, depth),
        DockEdge::Left => (mon_x, along, depth, len),
        DockEdge::Right => (mon_x.saturating_add(mon_w - depth), along, depth, len),
    }
}

/// Значки рядом с панелью приложений, не у края экрана.
pub(crate) fn dock_beside(
    apps: (i32, i32, i32, i32),
    tools: (i32, i32),
    place: ToolsPlace,
    gap: i32,
) -> (i32, i32) {
    let (ax, ay, aw, ah) = apps;
    let (tw, th) = tools;
    let gap = gap.max(0);
    match place {
        ToolsPlace::Right => (ax.saturating_add(aw).saturating_add(gap), ay + (ah - th) / 2),
        ToolsPlace::Left => (ax.saturating_sub(tw).saturating_sub(gap), ay + (ah - th) / 2),
        ToolsPlace::Above => (ax + (aw - tw) / 2, ay.saturating_sub(th).saturating_sub(gap)),
        ToolsPlace::Below => (ax + (aw - tw) / 2, ay.saturating_add(ah).saturating_add(gap)),
    }
}

pub(crate) fn dock_margin_px(
    margin: u32,
    scale: f64,
    edge: DockEdge,
    mon_w: u32,
    mon_h: u32,
    w: i32,
    h: i32,
) -> i32 {
    let scale = if scale.is_finite() {
        scale.max(0.5)
    } else {
        1.0
    };
    let cross = match edge {
        DockEdge::Left | DockEdge::Right => mon_w.max(1) as f64,
        _ => mon_h.max(1) as f64,
    };
    let thick = match edge {
        DockEdge::Left | DockEdge::Right => w.max(1) as f64,
        _ => h.max(1) as f64,
    };
    (margin as f64 * scale)
        .round()
        .clamp(0.0, (cross - thick).max(0.0)) as i32
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn dock_bounds(
    origin_x: i32,
    origin_y: i32,
    mon_w: u32,
    mon_h: u32,
    scale: f64,
    logical_w: f64,
    logical_h: f64,
    margin: u32,
    edge: DockEdge,
    end: bool,
) -> (i32, i32, i32, i32, f64) {
    let scale = if scale.is_finite() {
        scale.max(0.5)
    } else {
        1.0
    };
    let logical_w = if logical_w.is_finite() {
        logical_w.max(1.0)
    } else {
        1.0
    };
    let logical_h = if logical_h.is_finite() {
        logical_h.max(1.0)
    } else {
        1.0
    };
    let mon_w = mon_w.max(1) as f64;
    let mon_h = mon_h.max(1) as f64;
    let vertical = matches!(edge, DockEdge::Left | DockEdge::Right);
    let span = if vertical { mon_h } else { mon_w };
    let cross = if vertical { mon_w } else { mon_h };
    let pad = (8.0 * scale).min((span - 1.0).max(0.0));
    let long = (logical_w * scale)
        .round()
        .clamp(1.0, (span - pad).max(1.0));
    let thick = (logical_h * scale).round().clamp(1.0, cross.max(1.0));
    let (width, height) = if vertical {
        (thick, long)
    } else {
        (long, thick)
    };
    let margin_px = (margin as f64 * scale)
        .round()
        .clamp(0.0, (cross - thick).max(0.0));
    let along = if end {
        span - long - margin_px
    } else {
        (span - long) / 2.0
    };
    let (x, y) = match edge {
        DockEdge::Bottom => (
            origin_x as f64 + along,
            origin_y as f64 + mon_h - thick - margin_px,
        ),
        DockEdge::Top => (origin_x as f64 + along, origin_y as f64 + margin_px),
        DockEdge::Left => (origin_x as f64 + margin_px, origin_y as f64 + along),
        DockEdge::Right => (
            origin_x as f64 + mon_w - thick - margin_px,
            origin_y as f64 + along,
        ),
    };
    (
        x.round() as i32,
        y.round() as i32,
        width.round() as i32,
        height.round() as i32,
        long / scale,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn dock_applied_rect(
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    edge: DockEdge,
    margin_px: i32,
    peek_px: i32,
    auto_hide: bool,
    revealed: bool,
) -> (i32, i32, i32, i32) {
    if edge == DockEdge::Bottom {
        let (ay, ah) = dock_applied_box(y, h, margin_px, peek_px, auto_hide, revealed);
        return (x, ay, w.max(1), ah);
    }
    let w = w.max(1);
    let h = h.max(1);
    let margin = margin_px.max(0);
    if auto_hide && !revealed {
        let peek = peek_px.clamp(
            0,
            match edge {
                DockEdge::Left | DockEdge::Right => w,
                _ => h,
            },
        );
        if peek == 0 {
            return match edge {
                DockEdge::Top => (x, y.saturating_sub(margin).saturating_sub(h).saturating_sub(4), w, h),
                DockEdge::Left => (x.saturating_sub(margin).saturating_sub(w).saturating_sub(4), y, w, h),
                DockEdge::Right => (x.saturating_add(w).saturating_add(margin).saturating_add(4), y, w, h),
                DockEdge::Bottom => (x, y, w, h),
            };
        }
        return match edge {
            DockEdge::Top => (x, y.saturating_sub(margin).saturating_sub(h).saturating_add(peek), w, h),
            DockEdge::Left => (x.saturating_sub(margin).saturating_sub(w).saturating_add(peek), y, w, h),
            DockEdge::Right => (x.saturating_add(w).saturating_add(margin).saturating_sub(peek), y, w, h),
            DockEdge::Bottom => (x, y, w, h),
        };
    }
    (x, y, w, h)
}

#[cfg(test)]
mod tests {
    use super::{
        dock_applied_box, dock_beside, dock_bounds, dock_ease, dock_edge_span, dock_iconic_park,
        dock_peek_y, dock_reveal_rect, dock_visible, point_in_rect, prefer_saved_height, DockEdge,
        ToolsPlace,
    };

    #[test]
    fn custom_bar_waits_until_windows_bar_is_hidden() {
        assert!(!dock_visible(true, true));
        assert!(dock_visible(false, true));
        assert!(!dock_visible(false, false));
    }

    #[test]
    fn dock_sits_on_the_bottom_center() {
        let (x, y, w, h, logical) =
            dock_bounds(0, 0, 1920, 1080, 1.0, 720.0, 52.0, 8, DockEdge::Bottom, false);
        assert_eq!((x, y, w, h), (600, 1020, 720, 52));
        assert_eq!(logical, 720.0);
        assert_eq!(x + w / 2, 1920 / 2);
        assert_eq!(y + h + 8, 1080);
        assert!(y > 1080 / 2);
        assert_eq!(dock_peek_y(y, h, 8, 3), 1077);
        assert_eq!(dock_peek_y(y, h, 8, 3) + 3, 1080);
        assert_eq!(dock_peek_y(y, h, 8, 0), 1080);
    }

    #[test]
    fn tools_end_on_the_right_and_a_side_bar_stands_up() {
        let (x, y, w, h, _) =
            dock_bounds(0, 0, 1920, 1080, 1.0, 280.0, 52.0, 8, DockEdge::Bottom, true);
        assert_eq!((x, y, w, h), (1632, 1020, 280, 52));
        let (x, y, w, h, _) =
            dock_bounds(0, 0, 1920, 1080, 1.0, 400.0, 52.0, 8, DockEdge::Left, false);
        assert_eq!((x, w, h), (8, 52, 400));
        assert_eq!(y + h / 2, 540);
        let (x, y, _, _, _) =
            dock_bounds(0, 0, 1920, 1080, 1.0, 720.0, 52.0, 8, DockEdge::Top, false);
        assert_eq!(y, 8);
        assert_eq!(x + 720 / 2, 960);
        let apps = (600, 1020, 720, 52);
        assert_eq!(dock_beside(apps, (180, 52), ToolsPlace::Right, 8), (1328, 1020));
        assert_eq!(dock_beside(apps, (180, 52), ToolsPlace::Left, 8), (412, 1020));
        assert_eq!(dock_beside(apps, (180, 40), ToolsPlace::Above, 8), (870, 972));
        assert_eq!(dock_beside(apps, (180, 40), ToolsPlace::Below, 8), (870, 1080));
    }

    #[test]
    fn hidden_dock_is_a_strip_and_a_plain_dock_has_no_extra_band() {
        let (y, h) = dock_applied_box(1020, 52, 8, 4, true, false);
        assert_eq!((y, h), (1076, 52));
        let (hidden_y, hidden_h) = dock_applied_box(1020, 52, 8, 0, true, false);
        assert_eq!((hidden_y, hidden_h), (1084, 52));
        assert!(hidden_y > 1080);
        assert_eq!(dock_applied_box(1020, 52, 8, 4, true, true), (1020, 52));
        assert_eq!(dock_applied_box(1020, 52, 8, 4, false, true), (1020, 52));
    }

    #[test]
    fn reveal_zone_stays_at_toolbar_place_and_scales_with_width_pct() {
        let apps = (600, 1020, 720, 52);
        let tools = (1328, 1020, 280, 52);
        let (span_x, span_w) =
            dock_edge_span(DockEdge::Bottom, 0, 0, 1920, 1080, &[apps, tools]).expect("span");
        assert_eq!((span_x, span_w), (600, 1008));

        let rect_100 = dock_reveal_rect(0, 0, 1920, 1080, DockEdge::Bottom, span_x, span_w, 32, 100);
        assert_eq!(rect_100, (600, 1048, 1008, 32));
        // Outside toolbar span at bottom edge must NOT open the dock.
        assert!(!point_in_rect(400, 1070, rect_100));
        assert!(!point_in_rect(1750, 1070, rect_100));
        // Inside apps, inside gap between bars, and inside tools must open.
        assert!(point_in_rect(700, 1070, rect_100));
        assert!(point_in_rect(1324, 1070, rect_100));
        assert!(point_in_rect(1500, 1070, rect_100));
        // Above reveal zone height is outside.
        assert!(!point_in_rect(900, 1040, rect_100));

        // 50% shrinks symmetrically around toolbar center (600 + 504 = 1104).
        let rect_50 = dock_reveal_rect(0, 0, 1920, 1080, DockEdge::Bottom, span_x, span_w, 32, 50);
        assert_eq!(rect_50, (852, 1048, 504, 32));

        // 150% expands around center (1512px -> 348..1860).
        let rect_150 = dock_reveal_rect(0, 0, 1920, 1080, DockEdge::Bottom, span_x, span_w, 32, 150);
        assert_eq!(rect_150, (348, 1048, 1512, 32));

        // 300% caps at full monitor width.
        let rect_300 = dock_reveal_rect(0, 0, 1920, 1080, DockEdge::Bottom, span_x, span_w, 32, 300);
        assert_eq!(rect_300, (0, 1048, 1920, 32));
    }

    #[test]
    fn reveal_zone_supports_all_edges_and_negative_monitor_origin() {
        assert_eq!(
            dock_reveal_rect(0, 0, 1920, 1080, DockEdge::Top, 600, 720, 24, 100),
            (600, 0, 720, 24)
        );
        assert_eq!(
            dock_reveal_rect(0, 0, 1920, 1080, DockEdge::Left, 340, 400, 28, 100),
            (0, 340, 28, 400)
        );
        assert_eq!(
            dock_reveal_rect(0, 0, 1920, 1080, DockEdge::Right, 340, 400, 28, 100),
            (1892, 340, 28, 400)
        );

        let left_mon = (-1920, 0, 1920, 1080);
        let span = dock_edge_span(
            DockEdge::Bottom,
            left_mon.0,
            left_mon.1,
            left_mon.2,
            left_mon.3,
            &[(-1320, 1020, 720, 52)],
        )
        .expect("left mon span");
        assert_eq!(span, (-1320, 720));
        let rect = dock_reveal_rect(
            left_mon.0,
            left_mon.1,
            left_mon.2,
            left_mon.3,
            DockEdge::Bottom,
            span.0,
            span.1,
            32,
            100,
        );
        assert_eq!(rect, (-1320, 1048, 720, 32));
        assert!(point_in_rect(-1000, 1060, rect));
        assert!(!point_in_rect(-1800, 1060, rect));
    }

    #[test]
    fn saved_height_wins_over_a_stale_measure() {
        assert_eq!(prefer_saved_height(70, 52.0), 70.0);
        assert_eq!(prefer_saved_height(0, 48.0), 48.0);
        assert_eq!(prefer_saved_height(0, f64::NAN), 1.0);
    }

    #[test]
    fn show_desktop_park_is_not_where_the_dock_sits() {
        assert!(dock_iconic_park(-32000, -32000));
        assert!(dock_iconic_park(-32000, 1020));
        assert!(!dock_iconic_park(600, 1020));
        assert!(!dock_iconic_park(0, 1076));
    }

    #[test]
    fn dock_slide_eases_out() {
        assert_eq!(dock_ease(0.0), 0.0);
        assert_eq!(dock_ease(1.0), 1.0);
        assert!(dock_ease(0.5) > 0.5);
        assert_eq!(dock_ease(f64::NAN), 1.0);
    }

    #[test]
    fn dock_uses_monitor_scale_not_window_scale() {
        let (x, y, w, h, _) =
            dock_bounds(0, 0, 2560, 1440, 1.5, 720.0, 52.0, 8, DockEdge::Bottom, false);
        assert_eq!((x, y, w, h), (740, 1350, 1080, 78));
    }

    #[test]
    fn dock_stays_on_a_monitor_left_of_the_origin() {
        let (x, y, w, h, _) =
            dock_bounds(-1920, 0, 1920, 1080, 1.0, 720.0, 52.0, 8, DockEdge::Bottom, false);
        assert_eq!((x, y, w, h), (-1320, 1020, 720, 52));
    }

    #[test]
    fn sensors_pill_sits_opposite_tools_on_the_left() {
        assert_eq!(
            super::sensors_place(DockEdge::Bottom, ToolsPlace::Right),
            ToolsPlace::Left
        );
        assert_eq!(
            super::sensors_place(DockEdge::Bottom, ToolsPlace::Left),
            ToolsPlace::Right
        );
        assert_eq!(
            super::sensors_place(DockEdge::Left, ToolsPlace::Below),
            ToolsPlace::Above
        );
        assert_eq!(
            super::sensors_place(DockEdge::Right, ToolsPlace::Above),
            ToolsPlace::Below
        );
    }

    #[test]
    fn wide_dock_is_capped_and_still_centered() {
        let (x, y, w, h, logical) =
            dock_bounds(0, 0, 800, 600, 1.0, 4000.0, 52.0, 8, DockEdge::Bottom, false);
        assert_eq!((x, y, w, h), (4, 540, 792, 52));
        assert!((logical - 792.0).abs() < 0.01);
    }
}
