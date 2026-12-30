use tauri::{Manager, WebviewWindow};

use crate::core::models::WindowPrefs;
use crate::core::state::{guard, AppState};

pub(crate) const DEFAULT_W: f64 = 540.0;
pub(crate) const DEFAULT_H: f64 = 800.0;
pub(crate) const MIN_W: f64 = 420.0;
pub(crate) const MIN_H: f64 = 520.0;
pub(crate) const MAX_W: f64 = 1200.0;
pub(crate) const MAX_H: f64 = 1200.0;
/// Компактный буфер как Win+V — отдельное окно, не main.
pub(crate) const CLIP_W: f64 = 360.0;
pub(crate) const CLIP_H: f64 = 480.0;
pub(crate) const CLIP_MIN_W: f64 = 320.0;
pub(crate) const CLIP_MIN_H: f64 = 360.0;
pub(crate) const CLIP_MAX_W: f64 = 960.0;
pub(crate) const CLIP_MAX_H: f64 = 900.0;
pub(crate) const AUDIO_W: f64 = 380.0;
pub(crate) const AUDIO_H: f64 = 480.0;
/// Вертикальный центр шапки аудио-попапа (pt-2.5 + 26px/2 ≈ 23px).
pub(crate) const AUDIO_HEADER_OFFSET: f64 = 23.0;
pub(crate) const INPUT_GAP: f64 = 10.0;

pub fn clamp_size(width: f64, height: f64) -> (f64, f64) {
    (width.clamp(MIN_W, MAX_W), height.clamp(MIN_H, MAX_H))
}

pub fn clamp_clipboard_size(width: f64, height: f64) -> (f64, f64) {
    (
        width.clamp(CLIP_MIN_W, CLIP_MAX_W),
        height.clamp(CLIP_MIN_H, CLIP_MAX_H),
    )
}

pub fn prefs_size(prefs: &WindowPrefs) -> (f64, f64) {
    clamp_size(prefs.w.unwrap_or(DEFAULT_W), prefs.h.unwrap_or(DEFAULT_H))
}

pub fn clipboard_prefs_size(prefs: &WindowPrefs) -> (f64, f64) {
    clamp_clipboard_size(
        prefs.clipboard_w.unwrap_or(CLIP_W),
        prefs.clipboard_h.unwrap_or(CLIP_H),
    )
}

/// Куда ставить main при `open` — без HWND, чтобы фиксировать контракт тестами.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenPlace {
    /// Закреплённое: вернуть сохранённые x/y.
    Restore,
    /// Центр сверху монитора под курсором.
    Place,
    /// Уже видно без закрепа: только размер.
    SizeOnly,
    /// Закреплённое и уже видно: не трогать.
    Leave,
}

/// Компактное окно буфера (Alt+V) — рядом с полем или заголовком под курсором.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipPlace {
    NearAnchor,
    NearCursor,
}

pub fn decide_open_place(pinned: bool, visible: bool, covers: bool, has_saved: bool) -> OpenPlace {
    if pinned {
        if !visible || covers {
            if has_saved {
                OpenPlace::Restore
            } else {
                OpenPlace::Place
            }
        } else {
            OpenPlace::Leave
        }
    } else if !visible || covers {
        OpenPlace::Place
    } else {
        OpenPlace::SizeOnly
    }
}

pub fn decide_clipboard_place(has_anchor: bool) -> ClipPlace {
    if has_anchor {
        ClipPlace::NearAnchor
    } else {
        ClipPlace::NearCursor
    }
}

pub fn dismiss_armed(pinned: bool, close_outside: bool, _mode: &str) -> bool {
    !pinned && close_outside
}

pub fn clamp_in_monitor(
    mon_left: f64,
    mon_top: f64,
    mon_width: f64,
    mon_height: f64,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> (f64, f64) {
    let right = mon_left + mon_width;
    let bottom = mon_top + mon_height;
    (
        x.clamp(mon_left, (right - width).max(mon_left)),
        y.clamp(mon_top, (bottom - height).max(mon_top)),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn place_in_bounds(
    area_left: f64,
    area_top: f64,
    area_width: f64,
    area_height: f64,
    width: f64,
    height: f64,
    position: &str,
    margin: f64,
) -> (f64, f64) {
    let m = margin.max(0.0);
    let area_right = area_left + area_width;
    let area_bottom = area_top + area_height;
    let x = match position {
        "top-left" | "center-left" | "bottom-left" => area_left + m,
        "top-right" | "center-right" | "bottom-right" => area_right - width - m,
        _ => area_left + (area_width - width) / 2.0,
    };
    let y = match position {
        "center-left" | "center" | "center-right" => area_top + (area_height - height) / 2.0,
        "bottom-left" | "bottom-center" | "bottom-right" => area_bottom - height - m,
        _ => area_top + m,
    };
    clamp_in_monitor(
        area_left,
        area_top,
        area_width,
        area_height,
        x,
        y,
        width,
        height,
    )
}

/// Окно у левого края поля: снизу, иначе сверху.
#[allow(clippy::too_many_arguments)]
pub fn near_field(
    mon_left: f64,
    mon_top: f64,
    mon_width: f64,
    mon_height: f64,
    field_left: f64,
    field_top: f64,
    _field_right: f64,
    field_bottom: f64,
    width: f64,
    height: f64,
) -> (f64, f64) {
    let mon_right = mon_left + mon_width;
    let mon_bottom = mon_top + mon_height;
    let mut x = field_left;
    let above = field_top - height - INPUT_GAP;
    let below = field_bottom + INPUT_GAP;
    let mut y = if below + height <= mon_bottom {
        below
    } else if above >= mon_top {
        above
    } else {
        below.min((mon_bottom - height).max(mon_top))
    };
    x = x.clamp(mon_left, (mon_right - width).max(mon_left));
    y = y.clamp(mon_top, (mon_bottom - height).max(mon_top));
    (x, y)
}

/// Центр окна на курсоре. Вылезло за рабочую область — сдвиг к ближайшему краю, целиком внутри.
#[allow(clippy::too_many_arguments)]
pub fn center_on_cursor(
    area_left: f64,
    area_top: f64,
    area_right: f64,
    area_bottom: f64,
    cursor_x: f64,
    cursor_y: f64,
    width: f64,
    height: f64,
) -> (f64, f64) {
    clamp_in_monitor(
        area_left,
        area_top,
        area_right - area_left,
        area_bottom - area_top,
        cursor_x - width / 2.0,
        cursor_y - height / 2.0,
        width,
        height,
    )
}

/// Заголовок окна на курсоре (по горизонтали — по центру, по вертикали — смещение `header_offset`).
/// Если курсор у нижнего/бокового края экрана, окно сдвигается внутрь рабочей области целиком.
#[allow(clippy::too_many_arguments)]
pub fn header_on_cursor(
    area_left: f64,
    area_top: f64,
    area_right: f64,
    area_bottom: f64,
    cursor_x: f64,
    cursor_y: f64,
    width: f64,
    height: f64,
    header_offset: f64,
) -> (f64, f64) {
    clamp_in_monitor(
        area_left,
        area_top,
        area_right - area_left,
        area_bottom - area_top,
        cursor_x - width / 2.0,
        cursor_y - header_offset,
        width,
        height,
    )
}

/// Заголовок «Буфер обмена» под курсором, с учётом границ рабочей области.
#[allow(clippy::too_many_arguments)]
pub fn clipboard_title_on_cursor(
    mon_left: f64,
    mon_top: f64,
    mon_width: f64,
    mon_height: f64,
    cursor_x: f64,
    cursor_y: f64,
    width: f64,
    height: f64,
) -> (f64, f64) {
    // Inside the title text, relative to the visible card rather than its shadow.
    let title_x = 42.0;
    let title_y = 22.0;
    clamp_in_monitor(
        mon_left,
        mon_top,
        mon_width,
        mon_height,
        cursor_x - title_x,
        cursor_y - title_y,
        width,
        height,
    )
}

pub fn window_fixed_size(window: &WebviewWindow) -> (f64, f64) {
    if window.label() == "clipboard" {
        return window
            .app_handle()
            .try_state::<AppState>()
            .map(|state| clipboard_prefs_size(&guard(&state.prefs)))
            .unwrap_or((CLIP_W, CLIP_H));
    }
    if window.label() == "audio" {
        return (AUDIO_W, AUDIO_H);
    }
    window
        .app_handle()
        .try_state::<AppState>()
        .map(|state| prefs_size(&guard(&state.prefs)))
        .unwrap_or((DEFAULT_W, DEFAULT_H))
}

#[cfg(test)]
mod tests {
    use super::{
        center_on_cursor, clamp_in_monitor, clamp_size, clipboard_title_on_cursor,
        decide_clipboard_place, decide_open_place, dismiss_armed, header_on_cursor, near_field,
        place_in_bounds, prefs_size, ClipPlace, OpenPlace, AUDIO_HEADER_OFFSET, CLIP_H, CLIP_W,
        DEFAULT_H, DEFAULT_W, INPUT_GAP, MAX_H, MAX_W, MIN_H, MIN_W,
    };
    use crate::core::models::WindowPrefs;

    #[test]
    fn size_clamps_to_bounds() {
        assert_eq!(clamp_size(100.0, 100.0), (MIN_W, MIN_H));
        assert_eq!(clamp_size(9000.0, 9000.0), (MAX_W, MAX_H));
        assert_eq!(clamp_size(500.0, 700.0), (500.0, 700.0));
    }

    #[test]
    fn prefs_size_uses_defaults() {
        assert_eq!(prefs_size(&WindowPrefs::default()), (DEFAULT_W, DEFAULT_H));
        let mut prefs = WindowPrefs::default();
        prefs.w = Some(800.0);
        prefs.h = Some(900.0);
        assert_eq!(prefs_size(&prefs), (800.0, 900.0));
    }

    #[test]
    fn clipboard_window_is_compact() {
        assert!(CLIP_W < DEFAULT_W);
        assert!(CLIP_H < DEFAULT_H);
        assert!(CLIP_W <= 420.0);
    }

    #[test]
    fn unpinned_hidden_home_always_places() {
        assert_eq!(
            decide_open_place(false, false, false, true),
            OpenPlace::Place
        );
        assert_eq!(
            decide_open_place(false, false, false, false),
            OpenPlace::Place
        );
    }

    #[test]
    fn unpinned_visible_keeps_size_only() {
        assert_eq!(
            decide_open_place(false, true, false, true),
            OpenPlace::SizeOnly
        );
    }

    #[test]
    fn unpinned_covers_monitor_places() {
        assert_eq!(
            decide_open_place(false, true, true, false),
            OpenPlace::Place
        );
    }

    #[test]
    fn pinned_hidden_restores_or_places() {
        assert_eq!(
            decide_open_place(true, false, false, true),
            OpenPlace::Restore
        );
        assert_eq!(
            decide_open_place(true, false, false, false),
            OpenPlace::Place
        );
    }

    #[test]
    fn pinned_visible_leaves() {
        assert_eq!(decide_open_place(true, true, false, true), OpenPlace::Leave);
    }

    #[test]
    fn clipboard_popup_prefers_anchor_else_cursor() {
        assert_eq!(decide_clipboard_place(true), ClipPlace::NearAnchor);
        assert_eq!(decide_clipboard_place(false), ClipPlace::NearCursor);
    }

    #[test]
    fn audio_popup_centers_on_cursor() {
        let (x, y) = center_on_cursor(0.0, 0.0, 1920.0, 1080.0, 960.0, 540.0, 380.0, 480.0);
        assert!((x - 770.0).abs() < 0.01);
        assert!((y - 300.0).abs() < 0.01);
    }

    #[test]
    fn audio_popup_slides_to_the_nearest_edge() {
        let (x, y) = center_on_cursor(0.0, 0.0, 1920.0, 1080.0, 10.0, 8.0, 380.0, 480.0);
        assert!((x - 0.0).abs() < 0.01);
        assert!((y - 0.0).abs() < 0.01);
        let (x, y) = center_on_cursor(0.0, 0.0, 1920.0, 1080.0, 1900.0, 1050.0, 380.0, 480.0);
        assert!((x - 1540.0).abs() < 0.01);
        assert!((y - 600.0).abs() < 0.01);
    }

    #[test]
    fn audio_popup_stays_on_its_monitor() {
        let (x, y) = center_on_cursor(1920.0, -200.0, 3840.0, 880.0, 1930.0, -180.0, 380.0, 480.0);
        assert!((x - 1920.0).abs() < 0.01);
        assert!((y + 200.0).abs() < 0.01);
    }

    #[test]
    fn header_on_cursor_places_title_under_cursor_and_clamps_bottom() {
        // Обычная позиция: курсор на заголовке (y = cursor_y - AUDIO_HEADER_OFFSET).
        let (x, y) = header_on_cursor(
            0.0,
            0.0,
            1920.0,
            1040.0,
            960.0,
            300.0,
            380.0,
            480.0,
            AUDIO_HEADER_OFFSET,
        );
        assert!((x - 770.0).abs() < 0.01);
        assert!((y - (300.0 - AUDIO_HEADER_OFFSET)).abs() < 0.01);

        // Курсор в нижней части экрана: окно полностью остаётся в пределах рабочей области.
        let (x, y) = header_on_cursor(
            0.0,
            0.0,
            1920.0,
            1040.0,
            960.0,
            980.0,
            380.0,
            480.0,
            AUDIO_HEADER_OFFSET,
        );
        assert!((x - 770.0).abs() < 0.01);
        assert!((y - (1040.0 - 480.0)).abs() < 0.01);

        // Курсор у самого верхнего левого края: не вылезает в минус.
        let (x, y) = header_on_cursor(
            0.0,
            0.0,
            1920.0,
            1040.0,
            10.0,
            8.0,
            380.0,
            480.0,
            AUDIO_HEADER_OFFSET,
        );
        assert!((x - 0.0).abs() < 0.01);
        assert!((y - 0.0).abs() < 0.01);
    }

    #[test]
    fn clipboard_puts_its_title_under_the_cursor() {
        let (x, y) = clipboard_title_on_cursor(
            -1280.0, -200.0, 1280.0, 1000.0, -950.0, 80.0, CLIP_W, CLIP_H,
        );
        assert_eq!((-950.0 - x, 80.0 - y), (42.0, 22.0));
    }

    #[test]
    fn clipboard_stays_in_the_work_area_at_the_edges() {
        let (x, y) = clipboard_title_on_cursor(
            0.0, 0.0, 1920.0, 1040.0, 1910.0, 1000.0, CLIP_W, CLIP_H,
        );
        assert_eq!((x + CLIP_W, y + CLIP_H), (1920.0, 1040.0));
        let (x, y) = clipboard_title_on_cursor(
            0.0, 0.0, 1920.0, 1040.0, 8.0, 4.0, CLIP_W, CLIP_H,
        );
        assert_eq!((x, y), (0.0, 0.0));
    }

    #[test]
    fn dismiss_rules() {
        assert!(!dismiss_armed(true, true, "home"));
        assert!(!dismiss_armed(false, false, "home"));
        assert!(dismiss_armed(false, true, "home"));
        // Буфер в main — как остальные режимы: только close_outside.
        assert!(!dismiss_armed(false, false, "clipboard"));
        assert!(dismiss_armed(false, true, "clipboard"));
        assert!(!dismiss_armed(true, false, "clipboard"));
    }

    #[test]
    fn center_top_is_monitor_middle() {
        let (x, y) = place_in_bounds(0.0, 0.0, 1920.0, 1080.0, 460.0, 640.0, "top-center", 16.0);
        assert!((x - (1920.0 - 460.0) / 2.0).abs() < 0.01);
        assert!((y - 16.0).abs() < 0.01);
    }

    #[test]
    fn center_top_clamps_on_small_monitor() {
        let (x, y) = place_in_bounds(100.0, 50.0, 400.0, 500.0, 460.0, 640.0, "top-center", 16.0);
        assert!((x - 100.0).abs() < 0.01);
        assert!((y - 50.0).abs() < 0.01);
    }

    #[test]
    fn clamp_keeps_point_on_screen() {
        let (x, y) = clamp_in_monitor(0.0, 0.0, 1000.0, 800.0, -50.0, -20.0, 460.0, 640.0);
        assert_eq!((x, y), (0.0, 0.0));
        let (x, y) = clamp_in_monitor(0.0, 0.0, 1000.0, 800.0, 900.0, 700.0, 460.0, 640.0);
        assert!((x - 540.0).abs() < 0.01);
        assert!((y - 160.0).abs() < 0.01);
    }

    #[test]
    fn near_field_starts_at_input_and_prefers_below() {
        let (x, y) = near_field(
            0.0, 0.0, 1920.0, 1080.0, 800.0, 40.0, 1400.0, 80.0, 360.0, 480.0,
        );
        assert!((x - 800.0).abs() < 0.01);
        assert!((y - (80.0 + INPUT_GAP)).abs() < 0.01);
    }

    #[test]
    fn near_field_goes_above_when_no_room_below() {
        let (x, y) = near_field(
            0.0, 0.0, 1920.0, 1080.0, 800.0, 700.0, 1000.0, 740.0, 460.0, 640.0,
        );
        assert!((x - 800.0).abs() < 0.01);
        assert!((y - (700.0 - 640.0 - INPUT_GAP)).abs() < 0.01);
    }

    #[test]
    fn place_in_bounds_handles_all_anchors_and_margin() {
        let cases = [
            ("top-left", 24.0, 24.0),
            ("top-center", (1920.0 - 460.0) / 2.0, 24.0),
            ("top-right", 1920.0 - 460.0 - 24.0, 24.0),
            ("center-left", 24.0, (1040.0 - 640.0) / 2.0),
            ("center", (1920.0 - 460.0) / 2.0, (1040.0 - 640.0) / 2.0),
            (
                "center-right",
                1920.0 - 460.0 - 24.0,
                (1040.0 - 640.0) / 2.0,
            ),
            ("bottom-left", 24.0, 1040.0 - 640.0 - 24.0),
            (
                "bottom-center",
                (1920.0 - 460.0) / 2.0,
                1040.0 - 640.0 - 24.0,
            ),
            ("bottom-right", 1920.0 - 460.0 - 24.0, 1040.0 - 640.0 - 24.0),
        ];
        for (position, expected_x, expected_y) in cases {
            let (x, y) = place_in_bounds(0.0, 0.0, 1920.0, 1040.0, 460.0, 640.0, position, 24.0);
            assert!((x - expected_x).abs() < 0.01, "{position} x: {x}");
            assert!((y - expected_y).abs() < 0.01, "{position} y: {y}");
        }
    }

    #[test]
    fn place_in_bounds_respects_origin_and_clamps_small_monitor() {
        let (x, y) = place_in_bounds(
            1920.0,
            100.0,
            1280.0,
            720.0,
            460.0,
            640.0,
            "bottom-right",
            16.0,
        );
        assert!((x - (1920.0 + 1280.0 - 460.0 - 16.0)).abs() < 0.01);
        assert!((y - (100.0 + 720.0 - 640.0 - 16.0)).abs() < 0.01);

        let (x, y) = place_in_bounds(50.0, 40.0, 300.0, 400.0, 460.0, 640.0, "bottom-right", 24.0);
        assert!((x - 50.0).abs() < 0.01);
        assert!((y - 40.0).abs() < 0.01);
    }
}
