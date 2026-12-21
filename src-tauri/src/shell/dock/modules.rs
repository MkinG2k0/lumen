//! Управление отдельными (`standalone`) нативными окнами модулей тулбара (`dock-mod-<id>`)
//! и расчёт геометрии привязок для модулей тулбара и меню «Пуск».

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::{Mutex, OnceLock};

use serde::Deserialize;
use tauri::{window::Color, AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use super::layout::{dock_applied_rect, dock_margin_px, dock_peek_px, edge_from, parse_edge, DockEdge};
use super::win32::{
    apply_bounds, dock_monitor, follow_apps, hide_dock_window, show_placed, strip_popup_chrome,
};
use super::{
    hwnd_labels, placed_get, placed_remove, placed_set, Bounds, Placed, APPS_LABEL, REVEALED,
    SHOWN, TOOLS_LABEL,
};
use crate::core::models::{DockPrefs, WindowPrefs};
use crate::core::state::{guard, AppState};

pub(crate) const MOD_PREFIX: &str = "dock-mod-";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ParsedToolsPanel {
    pub anchor: ParsedAnchor,
    #[serde(default)]
    pub merge_notch: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ParsedShellLayout {
    #[serde(default)]
    pub blocks: Vec<ParsedShellBlock>,
    #[serde(default)]
    pub tools_panel: Option<ParsedToolsPanel>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ParsedShellBlock {
    pub id: String,
    pub kind: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_toolbar")]
    pub when_visible: String,
    pub placement: ParsedPlacement,
    #[serde(default)]
    pub settings: serde_json::Value,
}

impl ParsedShellBlock {
    pub(crate) fn merge_notch(&self) -> bool {
        self.settings
            .get("mergeNotch")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }
}

fn default_toolbar() -> String {
    "toolbar".to_string()
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub(crate) enum ParsedPlacement {
    Inline {
        #[allow(dead_code)]
        container: String,
        #[allow(dead_code)]
        order: i32,
    },
    Standalone {
        anchor: ParsedAnchor,
        width: f64,
        height: f64,
        #[serde(default, rename = "autoSize")]
        auto_size: bool,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum ParsedAnchor {
    Screen {
        target: String, // "screen"
        edge: String,
        x: f64,
        y: f64,
    },
    Relative {
        target: String,
        side: String,
        align: String,
        gap: f64,
        offset: f64,
    },
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LogicalRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

fn measured_map() -> &'static Mutex<HashMap<String, (f64, f64)>> {
    static MAP: OnceLock<Mutex<HashMap<String, (f64, f64)>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn active_labels() -> &'static Mutex<HashSet<String>> {
    static SET: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    SET.get_or_init(|| Mutex::new(HashSet::new()))
}

pub(crate) fn module_label(block_id: &str) -> String {
    let safe: String = block_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    format!("{MOD_PREFIX}{safe}")
}

pub(crate) fn parse_layout(value: &Option<serde_json::Value>) -> Option<ParsedShellLayout> {
    let raw = value.as_ref()?;
    serde_json::from_value::<ParsedShellLayout>(raw.clone()).ok()
}

pub(crate) fn feature_enabled_for_kind(prefs: &WindowPrefs, kind: &str) -> bool {
    match kind {
        "sensors" => prefs.features.on("sensors"),
        "prayer" => prefs.features.on("prayer"),
        "weather" => prefs.features.on("weather"),
        "ups" => prefs.features.on("ups"),
        "phone" => prefs.features.on("phone"),
        "media" => prefs.features.on("media"),
        _ => true,
    }
}

fn resolve_anchor_rect(
    anchor: &ParsedAnchor,
    w: f64,
    h: f64,
    resolved: &HashMap<String, LogicalRect>,
    screen_w: f64,
    screen_h: f64,
    margin: f64,
    merge_notch: bool,
) -> LogicalRect {
    match anchor {
        ParsedAnchor::Screen { target, edge, x, y } if target == "screen" => {
            let mut rx = *x;
            let mut ry = *y;
            match edge.as_str() {
                "left" => rx = margin,
                "right" => rx = screen_w - margin - w,
                "top" => ry = margin,
                "bottom" => ry = screen_h - margin - h,
                _ => {}
            }
            LogicalRect {
                x: rx.clamp(0.0, (screen_w - w).max(0.0)),
                y: ry.clamp(0.0, (screen_h - h).max(0.0)),
                w,
                h,
            }
        }
        ParsedAnchor::Relative {
            target,
            side,
            align,
            gap,
            offset,
        } => {
            let Some(tr) = resolved.get(target).or_else(|| resolved.get("apps")).copied() else {
                return LogicalRect {
                    x: margin,
                    y: margin,
                    w,
                    h,
                };
            };
            let eff_gap = if merge_notch { 0.0 } else { *gap };
            let (x, y) = if side == "left" || side == "right" {
                let x = if side == "left" {
                    tr.x - eff_gap - w
                } else {
                    tr.x + tr.w + eff_gap
                };
                let y = match align.as_str() {
                    "start" => tr.y + offset,
                    "end" => tr.y + tr.h - h + offset,
                    _ => tr.y + ((tr.h - h) / 2.0).round() + offset,
                };
                (x, y)
            } else {
                let y = if side == "top" {
                    tr.y - eff_gap - h
                } else {
                    tr.y + tr.h + eff_gap
                };
                let x = match align.as_str() {
                    "start" => tr.x + offset,
                    "end" => tr.x + tr.w - w + offset,
                    _ => tr.x + ((tr.w - w) / 2.0).round() + offset,
                };
                (x, y)
            };
            LogicalRect {
                x: x.clamp(0.0, (screen_w - w).max(0.0)),
                y: y.clamp(0.0, (screen_h - h).max(0.0)),
                w,
                h,
            }
        }
        _ => LogicalRect {
            x: margin,
            y: margin,
            w,
            h,
        },
    }
}

/// Resolves standalone blocks for a given visibility (`"toolbar"` or `"start-menu"`).
pub(crate) fn resolve_standalone_rects(
    layout: &ParsedShellLayout,
    prefs: &WindowPrefs,
    visibility: &str,
    base_rects: HashMap<String, LogicalRect>,
    screen_w: f64,
    screen_h: f64,
) -> Vec<(ParsedShellBlock, LogicalRect)> {
    let mut resolved = base_rects;
    let measured = measured_map()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();

    let blocks: Vec<ParsedShellBlock> = layout
        .blocks
        .iter()
        .filter(|b| {
            b.enabled
                && b.when_visible == visibility
                && matches!(b.placement, ParsedPlacement::Standalone { .. })
                && feature_enabled_for_kind(prefs, &b.kind)
        })
        .cloned()
        .collect();

    let by_id: HashMap<String, ParsedShellBlock> =
        blocks.iter().map(|b| (b.id.clone(), b.clone())).collect();
    let mut visiting = HashSet::new();

    fn resolve_one(
        block: &ParsedShellBlock,
        by_id: &HashMap<String, ParsedShellBlock>,
        resolved: &mut HashMap<String, LogicalRect>,
        visiting: &mut HashSet<String>,
        measured: &HashMap<String, (f64, f64)>,
        dock: &DockPrefs,
        screen_w: f64,
        screen_h: f64,
    ) {
        if resolved.contains_key(&block.id) {
            return;
        }
        let ParsedPlacement::Standalone {
            anchor,
            width,
            height,
            auto_size,
        } = &block.placement
        else {
            return;
        };

        let (w, h) = if *auto_size {
            if let Some((mw, mh)) = measured.get(&block.id) {
                (mw.max(40.0), mh.max(32.0))
            } else {
                let default_h = if block.kind == "phone" || block.kind == "media" || block.kind == "calendar" {
                    *height
                } else {
                    dock.height as f64
                };
                (width.max(40.0), default_h.max(32.0))
            }
        } else {
            (width.max(40.0), height.max(32.0))
        };

        if !visiting.insert(block.id.clone()) {
            resolved.insert(
                block.id.clone(),
                LogicalRect {
                    x: dock.margin as f64,
                    y: dock.margin as f64,
                    w,
                    h,
                },
            );
            return;
        }

        if let ParsedAnchor::Relative { target, .. } = anchor {
            if !resolved.contains_key(target) {
                if let Some(dep) = by_id.get(target) {
                    resolve_one(
                        dep, by_id, resolved, visiting, measured, dock, screen_w, screen_h,
                    );
                }
            }
        }

        let rect = resolve_anchor_rect(
            anchor,
            w,
            h,
            resolved,
            screen_w,
            screen_h,
            dock.effective_margin() as f64,
            dock.is_notch() && block.merge_notch(),
        );
        resolved.insert(block.id.clone(), rect);
        visiting.remove(&block.id);
    }

    for b in &blocks {
        resolve_one(
            b,
            &by_id,
            &mut resolved,
            &mut visiting,
            &measured,
            &prefs.dock,
            screen_w,
            screen_h,
        );
    }

    blocks
        .into_iter()
        .filter_map(|b| resolved.get(&b.id).copied().map(|r| (b, r)))
        .collect()
}

pub(crate) fn all_active_module_labels() -> Vec<String> {
    active_labels()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .cloned()
        .collect()
}

/// Returns true when a standalone toolbar module sits along the dock's screen edge
/// so it should slide in lockstep with the toolbar via `slide_dock` rather than fading in place.
pub(crate) fn module_slides_with_dock(slot: &Placed, apps: Option<&Placed>) -> bool {
    let edge = edge_from(slot.edge);
    let (apps_thick, max_gap, mod_thick, gap_to_edge) = match edge {
        DockEdge::Bottom => {
            let at = apps.map(|a| a.rest_h).unwrap_or(slot.rest_h).max(1);
            let gap = (slot.mon_y + slot.mon_h) - (slot.rest_y + slot.rest_h);
            (at, (slot.margin_px.max(0) + at).max(24), slot.rest_h, gap)
        }
        DockEdge::Top => {
            let at = apps.map(|a| a.rest_h).unwrap_or(slot.rest_h).max(1);
            let gap = slot.rest_y - slot.mon_y;
            (at, (slot.margin_px.max(0) + at).max(24), slot.rest_h, gap)
        }
        DockEdge::Left => {
            let at = apps.map(|a| a.rest_w).unwrap_or(slot.rest_w).max(1);
            let gap = slot.rest_x - slot.mon_x;
            (at, (slot.margin_px.max(0) + at).max(24), slot.rest_w, gap)
        }
        DockEdge::Right => {
            let at = apps.map(|a| a.rest_w).unwrap_or(slot.rest_w).max(1);
            let gap = (slot.mon_x + slot.mon_w) - (slot.rest_x + slot.rest_w);
            (at, (slot.margin_px.max(0) + at).max(24), slot.rest_w, gap)
        }
    };
    gap_to_edge <= max_gap && mod_thick <= apps_thick.saturating_mul(2).saturating_add(24)
}

pub(crate) fn destroy_all_modules(app: &AppHandle) {
    let labels: Vec<String> = {
        let mut active = active_labels().lock().unwrap_or_else(|e| e.into_inner());
        active.drain().collect()
    };
    for label in labels {
        placed_remove(&label);
        if let Some(win) = app.get_webview_window(&label) {
            hide_dock_window(&win);
            let _ = win.destroy();
        }
    }
}

pub(crate) fn hide_all_modules(app: &AppHandle) {
    let labels: Vec<String> = {
        let mut active = active_labels().lock().unwrap_or_else(|e| e.into_inner());
        active.drain().collect()
    };
    for label in labels {
        placed_remove(&label);
        if let Some(win) = app.get_webview_window(&label) {
            hide_dock_window(&win);
        }
    }
}

fn ensure_module_window(
    app: &AppHandle,
    block_id: &str,
    label: &str,
) -> Option<(tauri::WebviewWindow, bool)> {
    if let Some(existing) = app.get_webview_window(label) {
        return Some((existing, false));
    }
    let url = format!("index.html?dock-module={block_id}");
    let win = WebviewWindowBuilder::new(app, label, WebviewUrl::App(url.into()))
        .title("Lumen Module")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focusable(false)
        .visible(false)
        .inner_size(200.0, 52.0)
        .build()
        .ok()?;
    let _ = win.set_background_color(Some(Color(0, 0, 0, 0)));
    if let Ok(foreign) = win.hwnd() {
        strip_popup_chrome(windows::Win32::Foundation::HWND(foreign.0), true);
    }
    Some((win, true))
}

pub(crate) fn compute_tools_panel_px(
    tp: &ParsedToolsPanel,
    w: i32,
    h: i32,
    mon_x: i32,
    mon_y: i32,
    mon_w: i32,
    mon_h: i32,
    scale: f64,
    prefs: &DockPrefs,
    resolved: &HashMap<String, LogicalRect>,
) -> (i32, i32, i32, i32) {
    let screen_w = mon_w as f64 / scale;
    let screen_h = mon_h as f64 / scale;
    let rect = resolve_anchor_rect(
        &tp.anchor,
        w as f64 / scale,
        h as f64 / scale,
        resolved,
        screen_w,
        screen_h,
        prefs.effective_margin() as f64,
        prefs.is_notch() && tp.merge_notch,
    );
    let mut rest_x = mon_x + (rect.x * scale).round() as i32;
    let mut rest_y = mon_y + (rect.y * scale).round() as i32;
    let mut rest_w = w.max(1);
    let mut rest_h = h.max(1);
    if prefs.is_notch() && tp.merge_notch {
        if let ParsedAnchor::Relative { target, side, .. } = &tp.anchor {
            let target_slot = match target.as_str() {
                "apps" => placed_get(APPS_LABEL),
                "tools" => None,
                other => placed_get(&module_label(other)),
            };
            if let Some(t) = target_slot {
                match side.as_str() {
                    "left" => {
                        rest_y = t.rest_y;
                        rest_h = t.rest_h;
                        rest_x = t.rest_x - rest_w + 1;
                    }
                    "right" => {
                        rest_y = t.rest_y;
                        rest_h = t.rest_h;
                        rest_x = t.rest_x + t.rest_w - 1;
                    }
                    "top" => {
                        rest_x = t.rest_x;
                        rest_w = t.rest_w;
                        rest_y = t.rest_y - rest_h + 1;
                    }
                    "bottom" => {
                        rest_x = t.rest_x;
                        rest_w = t.rest_w;
                        rest_y = t.rest_y + t.rest_h - 1;
                    }
                    _ => {}
                }
            }
        }
    }
    (rest_x, rest_y, rest_w, rest_h)
}

pub(crate) fn resolve_tools_panel_standalone_px(
    tp: &ParsedToolsPanel,
    w: i32,
    h: i32,
    mon_x: i32,
    mon_y: i32,
    mon_w: i32,
    mon_h: i32,
    scale: f64,
    prefs: &DockPrefs,
    apps: Option<&Placed>,
) -> (i32, i32, i32, i32) {
    let mut resolved = HashMap::new();
    if let Some(a) = apps {
        resolved.insert(
            "apps".to_string(),
            LogicalRect {
                x: (a.rest_x - mon_x) as f64 / scale,
                y: (a.rest_y - mon_y) as f64 / scale,
                w: a.rest_w as f64 / scale,
                h: a.rest_h as f64 / scale,
            },
        );
    }
    if let ParsedAnchor::Relative { target, .. } = &tp.anchor {
        if target != "apps" && target != "tools" && target != "start-menu" {
            if let Some(slot) = placed_get(&module_label(target)) {
                resolved.insert(
                    target.clone(),
                    LogicalRect {
                        x: (slot.rest_x - mon_x) as f64 / scale,
                        y: (slot.rest_y - mon_y) as f64 / scale,
                        w: slot.rest_w as f64 / scale,
                        h: slot.rest_h as f64 / scale,
                    },
                );
            }
        }
    }
    compute_tools_panel_px(tp, w, h, mon_x, mon_y, mon_w, mon_h, scale, prefs, &resolved)
}

/// Synchronizes all standalone `whenVisible == "toolbar"` module windows (`dock-mod-*`).
pub(crate) fn sync_toolbar_modules(app: &AppHandle, prefs: &WindowPrefs, show: bool) {
    let Some(layout) = parse_layout(&prefs.shell_layout) else {
        destroy_all_modules(app);
        return;
    };
    if !show {
        if super::editor::is_open() {
            hide_all_modules(app);
        } else {
            destroy_all_modules(app);
        }
        return;
    }

    let (mon_x, mon_y, mon_w, mon_h, scale, apps_placed, tools_placed) =
        if let Some(apps) = placed_get(APPS_LABEL) {
            (
                apps.mon_x,
                apps.mon_y,
                apps.mon_w,
                apps.mon_h,
                apps.scale.max(0.5),
                Some(apps),
                placed_get(TOOLS_LABEL),
            )
        } else if let Some(win) = app
            .get_webview_window(APPS_LABEL)
            .or_else(|| app.get_webview_window("main"))
        {
            if let Some(mon) = dock_monitor(&win, &prefs.dock.monitor) {
                let pos = mon.position();
                let size = mon.size();
                (
                    pos.x,
                    pos.y,
                    size.width.max(1) as i32,
                    size.height.max(1) as i32,
                    mon.scale_factor().max(0.5),
                    None,
                    None,
                )
            } else {
                hide_all_modules(app);
                return;
            }
        } else {
            hide_all_modules(app);
            return;
        };

    let screen_w = mon_w as f64 / scale;
    let screen_h = mon_h as f64 / scale;

    let mut base = HashMap::new();
    if let Some(a) = apps_placed {
        base.insert(
            "apps".to_string(),
            LogicalRect {
                x: (a.rest_x - mon_x) as f64 / scale,
                y: (a.rest_y - mon_y) as f64 / scale,
                w: a.rest_w as f64 / scale,
                h: a.rest_h as f64 / scale,
            },
        );
    }
    if let Some(t) = tools_placed {
        base.insert(
            "tools".to_string(),
            LogicalRect {
                x: (t.rest_x - mon_x) as f64 / scale,
                y: (t.rest_y - mon_y) as f64 / scale,
                w: t.rest_w as f64 / scale,
                h: t.rest_h as f64 / scale,
            },
        );
    }
    // Всегда добавляем базовый прямоугольник «Пуска», чтобы привязанные к нему модули не теряли якорь
    let sm_w = prefs.start_menu.width as f64;
    let sm_h = prefs.start_menu.height as f64;
    let sm_gap = (prefs.start_menu.margin as f64).max(4.0);
    let sm_x = if prefs.start_menu.align == "start" {
        base.get("apps")
            .map(|a| a.x)
            .unwrap_or(((screen_w - sm_w) / 2.0).round())
    } else {
        ((screen_w - sm_w) / 2.0).round()
    };
    let sm_y = base
        .get("apps")
        .map(|a| (a.y - sm_gap - sm_h).max(8.0))
        .unwrap_or(((screen_h - sm_h) / 2.0).round());
    base.insert(
        "start-menu".to_string(),
        LogicalRect {
            x: sm_x.clamp(8.0, (screen_w - sm_w - 8.0).max(8.0)),
            y: sm_y.clamp(8.0, (screen_h - sm_h - 8.0).max(8.0)),
            w: sm_w,
            h: sm_h,
        },
    );

    let resolved = resolve_standalone_rects(&layout, prefs, "toolbar", base.clone(), screen_w, screen_h);
    let mut resolved_map = base;
    for (block, rect) in &resolved {
        resolved_map.insert(block.id.clone(), *rect);
    }
    let mut keep_labels = HashSet::new();
    let edge = apps_placed
        .map(|a| edge_from(a.edge))
        .unwrap_or_else(|| parse_edge(&prefs.dock.apps_edge));
    let revealed = !prefs.dock.auto_hide || REVEALED.load(Ordering::SeqCst);
    let span = mon_h.max(mon_w).max(1) as f64;
    let zone_px = (prefs.dock.reveal_zone as f64 * scale)
        .round()
        .clamp(1.0, span) as i32;

    for (block, raw_rect) in resolved {
        let clamped_w = raw_rect.w.min((screen_w - 16.0).max(60.0));
        let clamped_h = raw_rect.h.min((screen_h - 16.0).max(36.0));
        let rect = LogicalRect {
            x: raw_rect.x.clamp(0.0, (screen_w - clamped_w).max(0.0)),
            y: raw_rect.y.clamp(0.0, (screen_h - clamped_h).max(0.0)),
            w: clamped_w,
            h: clamped_h,
        };
        let label = module_label(&block.id);
        keep_labels.insert(label.clone());
        let Some((win, created)) = ensure_module_window(app, &block.id, &label) else {
            continue;
        };
        if let Ok(foreign) = win.hwnd() {
            hwnd_labels()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(foreign.0 as isize, label.clone());
        }
        let mut rest_x = mon_x + (rect.x * scale).round() as i32;
        let mut rest_y = mon_y + (rect.y * scale).round() as i32;
        let mut rest_w = (rect.w * scale).round().max(1.0) as i32;
        let mut rest_h = (rect.h * scale).round().max(1.0) as i32;
        let eff_margin = prefs.dock.effective_margin();
        let is_notch = prefs.dock.is_notch();
        if is_notch && block.merge_notch() {
            if let ParsedPlacement::Standalone {
                anchor: ParsedAnchor::Relative { target, side, .. },
                ..
            } = &block.placement
            {
                let target_slot = match target.as_str() {
                    "apps" => apps_placed,
                    "tools" => tools_placed,
                    other => placed_get(&module_label(other)),
                };
                if let Some(t) = target_slot {
                    match side.as_str() {
                        "left" => {
                            rest_y = t.rest_y;
                            rest_h = t.rest_h;
                            rest_x = t.rest_x - rest_w + 1;
                        }
                        "right" => {
                            rest_y = t.rest_y;
                            rest_h = t.rest_h;
                            rest_x = t.rest_x + t.rest_w - 1;
                        }
                        "top" => {
                            rest_x = t.rest_x;
                            rest_w = t.rest_w;
                            rest_y = t.rest_y - rest_h + 1;
                        }
                        "bottom" => {
                            rest_x = t.rest_x;
                            rest_w = t.rest_w;
                            rest_y = t.rest_y + t.rest_h - 1;
                        }
                        _ => {}
                    }
                }
            }
        }
        let margin_px = dock_margin_px(
            eff_margin,
            scale,
            edge,
            mon_w as u32,
            mon_h as u32,
            rest_w,
            rest_h,
        );
        let base_peek_px = if is_notch {
            0
        } else {
            apps_placed
                .map(|a| a.peek_px)
                .unwrap_or_else(|| dock_peek_px(prefs.dock.peek, scale))
        };
        let mut placed = Placed {
            scale,
            logical_w: rect.w,
            logical_h: rect.h,
            rest_x,
            rest_y,
            rest_w,
            rest_h,
            margin_px,
            peek_px: base_peek_px,
            mon_x,
            mon_y,
            mon_w,
            mon_h,
            zone_px,
            zone_width_pct: prefs.dock.reveal_width.clamp(10, 500),
            edge: edge as u8,
            bounds: Bounds {
                x: rest_x,
                y: rest_y,
                w: rest_w,
                h: rest_h,
            },
        };
        let slides = module_slides_with_dock(&placed, apps_placed.as_ref());
        if slides && !is_notch {
            let (ax, ay, aw, ah) = if let Some(apps) = apps_placed {
                follow_apps(
                    &apps,
                    (rest_x, rest_y, rest_w, rest_h),
                    prefs.dock.auto_hide,
                    revealed,
                )
            } else {
                dock_applied_rect(
                    rest_x,
                    rest_y,
                    rest_w,
                    rest_h,
                    edge,
                    margin_px,
                    base_peek_px,
                    prefs.dock.auto_hide,
                    revealed,
                )
            };
            placed.bounds = Bounds {
                x: ax,
                y: ay,
                w: aw,
                h: ah,
            };
        } else if !slides {
            placed.peek_px = 0;
        }
        placed_set(&label, placed);
        apply_bounds(&win, placed.bounds);
        let visible_now = win.is_visible().unwrap_or(false);
        if created || !visible_now {
            let _ = app.emit_to(
                &label,
                "dock-modules-reveal",
                serde_json::json!({ "open": slides || revealed, "ms": 0 }),
            );
            if slides && is_notch {
                let _ = app.emit_to(
                    &label,
                    "dock-notch-reveal",
                    serde_json::json!({ "open": revealed, "ms": 0 }),
                );
            }
        }
        if SHOWN.load(Ordering::SeqCst) && !super::editor::is_open() {
            show_placed(app, &win);
        }
    }

    let mut active = active_labels().lock().unwrap_or_else(|e| e.into_inner());
    let stale: Vec<String> = active.difference(&keep_labels).cloned().collect();
    for label in stale {
        placed_remove(&label);
        if let Some(win) = app.get_webview_window(&label) {
            hide_dock_window(&win);
            let _ = win.destroy();
        }
        active.remove(&label);
    }
    for label in keep_labels {
        active.insert(label);
    }
    drop(active);

    if let Some(tp) = &layout.tools_panel {
        if let (Some(mut tools_slot), Some(tools_win)) =
            (placed_get(TOOLS_LABEL), app.get_webview_window(TOOLS_LABEL))
        {
            let (rx, ry, rw, rh) = compute_tools_panel_px(
                tp,
                tools_slot.rest_w,
                tools_slot.rest_h,
                mon_x,
                mon_y,
                mon_w,
                mon_h,
                scale,
                &prefs.dock,
                &resolved_map,
            );
            let changed = tools_slot.rest_x != rx
                || tools_slot.rest_y != ry
                || tools_slot.rest_w != rw
                || tools_slot.rest_h != rh;
            tools_slot.rest_x = rx;
            tools_slot.rest_y = ry;
            tools_slot.rest_w = rw;
            tools_slot.rest_h = rh;
            let slides = module_slides_with_dock(&tools_slot, apps_placed.as_ref());
            let (ax, ay, aw, ah) = if prefs.dock.is_notch() || !slides {
                (rx, ry, rw.max(1), rh.max(1))
            } else if let Some(apps) = apps_placed {
                follow_apps(&apps, (rx, ry, rw, rh), prefs.dock.auto_hide, revealed)
            } else {
                dock_applied_rect(
                    rx,
                    ry,
                    rw,
                    rh,
                    edge,
                    tools_slot.margin_px,
                    tools_slot.peek_px,
                    prefs.dock.auto_hide,
                    revealed,
                )
            };
            let bounds_changed = tools_slot.bounds.x != ax
                || tools_slot.bounds.y != ay
                || tools_slot.bounds.w != aw
                || tools_slot.bounds.h != ah;
            tools_slot.bounds = Bounds {
                x: ax,
                y: ay,
                w: aw,
                h: ah,
            };
            if changed || bounds_changed {
                placed_set(TOOLS_LABEL, tools_slot);
                apply_bounds(&tools_win, tools_slot.bounds);
            }
        }
    }

    emit_explicit_notch_joins(app, &layout, prefs);
}

pub(crate) fn emit_explicit_notch_joins(
    app: &AppHandle,
    layout: &ParsedShellLayout,
    prefs: &WindowPrefs,
) {
    let mut joins: HashMap<String, (bool, bool)> = HashMap::new();
    joins.insert(APPS_LABEL.to_string(), (false, false));
    joins.insert(TOOLS_LABEL.to_string(), (false, false));
    for mlabel in all_active_module_labels() {
        joins.insert(mlabel, (false, false));
    }

    if prefs.dock.is_notch() {
        let edge = parse_edge(&prefs.dock.apps_edge);
        let vertical = matches!(edge, DockEdge::Left | DockEdge::Right);
        for block in &layout.blocks {
            if !block.enabled
                || block.when_visible != "toolbar"
                || !block.merge_notch()
                || !feature_enabled_for_kind(prefs, &block.kind)
            {
                continue;
            }
            let ParsedPlacement::Standalone {
                anchor: ParsedAnchor::Relative { target, side, .. },
                ..
            } = &block.placement
            else {
                continue;
            };
            let self_label = module_label(&block.id);
            let target_label = match target.as_str() {
                "apps" => APPS_LABEL.to_string(),
                "tools" => TOOLS_LABEL.to_string(),
                other => module_label(other),
            };
            let is_before = if vertical {
                side == "top"
            } else {
                side == "left"
            };
            let is_after = if vertical {
                side == "bottom"
            } else {
                side == "right"
            };
            if is_before {
                joins.entry(self_label).or_insert((false, false)).1 = true;
                joins.entry(target_label).or_insert((false, false)).0 = true;
            } else if is_after {
                joins.entry(self_label).or_insert((false, false)).0 = true;
                joins.entry(target_label).or_insert((false, false)).1 = true;
            }
        }
        if let Some(tp) = &layout.tools_panel {
            if tp.merge_notch {
                if let ParsedAnchor::Relative { target, side, .. } = &tp.anchor {
                    let target_label = match target.as_str() {
                        "apps" => APPS_LABEL.to_string(),
                        "tools" => TOOLS_LABEL.to_string(),
                        other => module_label(other),
                    };
                    if target_label != TOOLS_LABEL {
                        let is_before = if vertical {
                            side == "top"
                        } else {
                            side == "left"
                        };
                        let is_after = if vertical {
                            side == "bottom"
                        } else {
                            side == "right"
                        };
                        if is_before {
                            joins.entry(TOOLS_LABEL.to_string()).or_insert((false, false)).1 = true;
                            joins.entry(target_label).or_insert((false, false)).0 = true;
                        } else if is_after {
                            joins.entry(TOOLS_LABEL.to_string()).or_insert((false, false)).0 = true;
                            joins.entry(target_label).or_insert((false, false)).1 = true;
                        }
                    }
                }
            }
        }
    }

    for (label, (join_start, join_end)) in joins {
        if app.get_webview_window(&label).is_some() {
            let _ = app.emit_to(
                &label,
                "dock-notch-join",
                serde_json::json!({ "joinStart": join_start, "joinEnd": join_end }),
            );
        }
    }
}

#[tauri::command]
pub async fn dock_module_place(
    app: AppHandle,
    block_id: String,
    width: f64,
    height: f64,
) -> Result<(), String> {
    if !width.is_finite() || !height.is_finite() || width < 10.0 || height < 10.0 {
        return Ok(());
    }
    {
        let mut map = measured_map().lock().unwrap_or_else(|e| e.into_inner());
        let prev = map.get(&block_id).copied();
        if let Some((pw, ph)) = prev {
            if (pw - width).abs() < 1.0 && (ph - height).abs() < 1.0 {
                return Ok(());
            }
        }
        map.insert(block_id, (width, height));
    }
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || {
        let state = handle.state::<AppState>();
        let prefs = guard(&state.prefs).clone();
        let show = super::layout::dock_visible(
            crate::shell::effective_taskbar_shown(&prefs),
            prefs.dock.enabled,
        ) && !super::editor::is_open();
        sync_toolbar_modules(&handle, &prefs, show);
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::module_slides_with_dock;
    use crate::shell::dock::layout::DockEdge;
    use crate::shell::dock::{Bounds, Placed};

    fn placed(x: i32, y: i32, w: i32, h: i32, edge: DockEdge) -> Placed {
        Placed {
            scale: 1.0,
            logical_w: w as f64,
            logical_h: h as f64,
            rest_x: x,
            rest_y: y,
            rest_w: w,
            rest_h: h,
            margin_px: 10,
            peek_px: 0,
            mon_x: 0,
            mon_y: 0,
            mon_w: 1920,
            mon_h: 1080,
            zone_px: 32,
            zone_width_pct: 100,
            edge: edge as u8,
            bounds: Bounds { x, y, w, h },
        }
    }

    #[test]
    fn sensors_beside_bottom_dock_slides_with_dock() {
        let apps = placed(700, 1018, 520, 52, DockEdge::Bottom);
        let sensors = placed(280, 1018, 410, 52, DockEdge::Bottom);
        assert!(module_slides_with_dock(&sensors, Some(&apps)));
    }

    #[test]
    fn floating_module_far_from_edge_fades_instead_of_sliding() {
        let apps = placed(700, 1018, 520, 52, DockEdge::Bottom);
        let floating = placed(100, 120, 410, 52, DockEdge::Bottom);
        assert!(!module_slides_with_dock(&floating, Some(&apps)));
    }

    #[test]
    fn tall_card_at_bottom_edge_fades_instead_of_sliding() {
        let apps = placed(700, 1018, 520, 52, DockEdge::Bottom);
        let card = placed(100, 860, 310, 210, DockEdge::Bottom);
        assert!(!module_slides_with_dock(&card, Some(&apps)));
    }

    #[test]
    fn side_dock_companion_slides_with_dock() {
        let apps = placed(10, 300, 52, 480, DockEdge::Left);
        let sensors = placed(10, 120, 52, 170, DockEdge::Left);
        assert!(module_slides_with_dock(&sensors, Some(&apps)));
    }
}
