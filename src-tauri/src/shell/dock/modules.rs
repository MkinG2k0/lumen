//! Управление отдельными (`standalone`) нативными окнами модулей тулбара (`dock-mod-<id>`)
//! и расчёт геометрии привязок для модулей тулбара и меню «Пуск».

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use serde::Deserialize;
use tauri::{AppHandle, Emitter, Manager};

use super::layout::{edge_from, parse_edge, DockEdge};
use super::win32::hide_dock_window;
use super::{placed_get, placed_remove, Placed, APPS_LABEL, TOOLS_LABEL};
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

/// Все элементы тулбара и «Пуска» рендерятся нативно (`native_bar` / `start_menu::native`),
/// поэтому старые WebView-окна модулей (`dock-mod-*`) больше не создаются.
pub(crate) fn sync_toolbar_modules(app: &AppHandle, _prefs: &WindowPrefs, _show: bool) {
    destroy_all_modules(app);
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
