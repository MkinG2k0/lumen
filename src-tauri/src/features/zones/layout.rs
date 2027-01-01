use std::path::PathBuf;

use serde::Serialize;

use crate::core::models::NormZone;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectI {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl RectI {
    pub fn right(self) -> i32 {
        self.x.saturating_add(self.w)
    }

    pub fn bottom(self) -> i32 {
        self.y.saturating_add(self.h)
    }

    pub fn center_x(self) -> i32 {
        self.x.saturating_add(self.w / 2)
    }

    pub fn center_y(self) -> i32 {
        self.y.saturating_add(self.h / 2)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FancyZonesLayout {
    pub name: String,
    pub zones: Vec<NormZone>,
    pub gap: u32,
}

const GRID_NO_SPACE: &[(f64, f64, f64, f64)] = &[
    (0.0, 0.0, 0.2674, 1.0),
    (0.2674, 0.0, 0.4652, 1.0),
    (0.7326, 0.0, 0.2674, 1.0),
];

const PRIORITY_GRID: &[(f64, f64, f64, f64)] = &[
    (0.0, 0.0, 0.25, 1.0),
    (0.25, 0.0, 0.50, 1.0),
    (0.75, 0.0, 0.25, 1.0),
];

const COLUMNS_2: &[(f64, f64, f64, f64)] = &[(0.0, 0.0, 0.50, 1.0), (0.50, 0.0, 0.50, 1.0)];

const COLUMNS_3: &[(f64, f64, f64, f64)] = &[
    (0.0, 0.0, 1.0 / 3.0, 1.0),
    (1.0 / 3.0, 0.0, 1.0 / 3.0, 1.0),
    (2.0 / 3.0, 0.0, 1.0 / 3.0, 1.0),
];

const MAIN_SIDE: &[(f64, f64, f64, f64)] = &[(0.0, 0.0, 0.65, 1.0), (0.65, 0.0, 0.35, 1.0)];

const MAIN_STACK: &[(f64, f64, f64, f64)] = &[
    (0.0, 0.0, 0.60, 1.0),
    (0.60, 0.0, 0.40, 0.50),
    (0.60, 0.50, 0.40, 0.50),
];

const QUAD: &[(f64, f64, f64, f64)] = &[
    (0.0, 0.0, 0.50, 0.50),
    (0.50, 0.0, 0.50, 0.50),
    (0.0, 0.50, 0.50, 0.50),
    (0.50, 0.50, 0.50, 0.50),
];

const FOCUS: &[(f64, f64, f64, f64)] = &[
    (0.0, 0.0, 0.28, 1.0),
    (0.15, 0.04, 0.70, 0.92),
    (0.72, 0.0, 0.28, 1.0),
];

fn layout_specs(layout_id: &str) -> &'static [(f64, f64, f64, f64)] {
    match layout_id {
        "priority-grid" => PRIORITY_GRID,
        "columns-2" => COLUMNS_2,
        "columns-3" => COLUMNS_3,
        "main-side" => MAIN_SIDE,
        "main-stack" => MAIN_STACK,
        "quad" => QUAD,
        "focus" => FOCUS,
        _ => GRID_NO_SPACE,
    }
}

pub fn compute_zone_rects(
    work: RectI,
    layout_id: &str,
    custom_zones: &[NormZone],
    gap: i32,
    outer_gap: i32,
) -> Vec<RectI> {
    let outer = outer_gap.clamp(-16, 48);
    let gap = gap.clamp(-16, 48);
    let half = gap / 2;
    let rest = gap - half;
    let area_x = work.x + outer;
    let area_y = work.y + outer;
    let area_w = (work.w - outer * 2).max(1) as f64;
    let area_h = (work.h - outer * 2).max(1) as f64;

    let specs: Vec<(f64, f64, f64, f64)> = if layout_id == "custom" && !custom_zones.is_empty() {
        custom_zones
            .iter()
            .map(|z| (z.x, z.y, z.w, z.h))
            .collect()
    } else {
        layout_specs(layout_id).to_vec()
    };

    specs
        .into_iter()
        .map(|(nx, ny, nw, nh)| {
            let raw_left = area_x + (nx * area_w).round() as i32;
            let raw_top = area_y + (ny * area_h).round() as i32;
            let raw_right = area_x + ((nx + nw) * area_w).round() as i32;
            let raw_bottom = area_y + ((ny + nh) * area_h).round() as i32;

            let left = if nx > 0.001 {
                raw_left + half
            } else {
                raw_left
            };
            let top = if ny > 0.001 {
                raw_top + half
            } else {
                raw_top
            };
            let right = if nx + nw < 0.999 {
                raw_right - rest
            } else {
                raw_right
            };
            let bottom = if ny + nh < 0.999 {
                raw_bottom - rest
            } else {
                raw_bottom
            };

            RectI {
                x: left,
                y: top,
                w: (right - left).max(64),
                h: (bottom - top).max(64),
            }
        })
        .collect()
}

pub fn step_index(current: usize, dir: i32, len: usize, wrap: bool) -> usize {
    if len == 0 {
        return 0;
    }
    let current = current.min(len - 1);
    if dir >= 0 {
        if current + 1 < len {
            current + 1
        } else if wrap {
            0
        } else {
            len - 1
        }
    } else if current > 0 {
        current - 1
    } else if wrap {
        len - 1
    } else {
        0
    }
}

pub fn matches_zone(current: RectI, zone: RectI) -> bool {
    const TOL: i32 = 36;
    (current.x - zone.x).abs() <= TOL
        && (current.y - zone.y).abs() <= TOL
        && (current.right() - zone.right()).abs() <= TOL
        && (current.bottom() - zone.bottom()).abs() <= TOL
}

pub fn is_aligned_to_zone(current: RectI, zone: RectI) -> bool {
    const TOL: i32 = 10;
    (current.x - zone.x).abs() <= TOL
        && (current.y - zone.y).abs() <= TOL
        && (current.right() - zone.right()).abs() <= TOL
        && (current.bottom() - zone.bottom()).abs() <= TOL
}

pub fn find_aligned_zone(current: RectI, zones: &[RectI]) -> Option<usize> {
    zones
        .iter()
        .position(|&zone| is_aligned_to_zone(current, zone))
}

fn intersection_area(a: RectI, b: RectI) -> i64 {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = a.right().min(b.right());
    let y1 = a.bottom().min(b.bottom());
    let w = (x1 - x0).max(0) as i64;
    let h = (y1 - y0).max(0) as i64;
    w * h
}

pub fn zone_overlap_match(cand: RectI, zone: RectI) -> bool {
    if matches_zone(cand, zone) {
        return true;
    }
    let cx = cand.center_x();
    let cy = cand.center_y();
    let center_inside =
        cx >= zone.x && cx <= zone.right() && cy >= zone.y && cy <= zone.bottom();
    if !center_inside {
        return false;
    }
    let cand_area = (cand.w.max(1) as i64) * (cand.h.max(1) as i64);
    let inter = intersection_area(cand, zone);
    inter * 100 >= cand_area * 55
}

pub fn find_window_zone(current: RectI, zones: &[RectI]) -> Option<usize> {
    if let Some(idx) = zones.iter().position(|&zone| matches_zone(current, zone)) {
        return Some(idx);
    }
    let cur_area = (current.w.max(1) as i64) * (current.h.max(1) as i64);
    zones
        .iter()
        .enumerate()
        .filter_map(|(idx, &zone)| {
            let inter = intersection_area(current, zone);
            (inter * 100 >= cur_area * 40).then_some((idx, inter))
        })
        .max_by_key(|&(_, inter)| inter)
        .map(|(idx, _)| idx)
}

pub fn cycle_plan(stack: &[isize], fg: isize, dir: i32) -> Option<(Option<(isize, isize)>, isize)> {
    if stack.len() < 2 {
        return None;
    }
    let pos = stack.iter().position(|&h| h == fg).unwrap_or(0);
    if dir >= 0 {
        let next = stack[(pos + 1) % stack.len()];
        let last = *stack.last()?;
        let demote = if fg == last { None } else { Some((fg, last)) };
        Some((demote, next))
    } else {
        let prev = if pos == 0 {
            *stack.last()?
        } else {
            stack[pos - 1]
        };
        Some((None, prev))
    }
}

pub fn zone_at_point(zones: &[RectI], x: i32, y: i32, snap_margin: i32) -> Option<usize> {
    if zones.is_empty() {
        return None;
    }
    if let Some((idx, _)) = zones
        .iter()
        .enumerate()
        .find(|(_, z)| x >= z.x && x < z.x + z.w && y >= z.y && y < z.y + z.h)
    {
        return Some(idx);
    }

    let margin = snap_margin.max(0);
    let mut best: Option<(usize, i32, i32)> = None;
    for (idx, z) in zones.iter().enumerate() {
        let dx = if x < z.x {
            z.x - x
        } else if x >= z.x + z.w {
            x - (z.x + z.w - 1)
        } else {
            0
        };
        let dy = if y < z.y {
            z.y - y
        } else if y >= z.y + z.h {
            y - (z.y + z.h - 1)
        } else {
            0
        };
        let cheb = dx.max(dy);
        if cheb > margin {
            continue;
        }
        let manhattan = dx + dy;
        let replace = match best {
            None => true,
            Some((_, best_cheb, best_man)) => {
                cheb < best_cheb || (cheb == best_cheb && manhattan < best_man)
            }
        };
        if replace {
            best = Some((idx, cheb, manhattan));
        }
    }
    best.map(|(idx, _, _)| idx)
}

pub fn pick_new_window_zone(
    zones: &[RectI],
    remembered: Option<usize>,
    cursor: Option<(i32, i32)>,
) -> Option<usize> {
    if zones.is_empty() {
        return None;
    }
    if let Some(idx) = remembered.filter(|&i| i < zones.len()) {
        return Some(idx);
    }

    let areas: Vec<i64> = zones
        .iter()
        .map(|z| i64::from(z.w.max(0)) * i64::from(z.h.max(0)))
        .collect();
    let max_area = areas.iter().copied().max().unwrap_or(0);
    let threshold = (max_area * 95) / 100;
    let largest: Vec<usize> = areas
        .iter()
        .enumerate()
        .filter(|(_, &a)| a >= threshold)
        .map(|(i, _)| i)
        .collect();

    if largest.len() == 1 {
        return Some(largest[0]);
    }
    if let Some((cx, cy)) = cursor {
        if let Some(idx) = zone_at_point(zones, cx, cy, 0) {
            if largest.contains(&idx) {
                return Some(idx);
            }
        }
    }
    Some(largest.first().copied().unwrap_or(0))
}

/// Выбирает целевую зону для нового окна и признак, нужно ли его перемещать.
/// Возвращает `Some((zone_idx, needs_move))`.
/// Важно: проверка «уже в зоне» использует строгое совпадение (`is_aligned_to_zone`),
/// а не `find_window_zone` (который срабатывает при 40% перекрытии и пропускал бы
/// почти все плавающие окна на раскладках на весь экран).
pub fn resolve_new_window_target(
    current: RectI,
    zones: &[RectI],
    remembered: Option<usize>,
    cursor: Option<(i32, i32)>,
) -> Option<(usize, bool)> {
    if zones.is_empty() {
        return None;
    }
    if let Some(rem) = remembered.filter(|&i| i < zones.len()) {
        let needs_move = !is_aligned_to_zone(current, zones[rem]);
        return Some((rem, needs_move));
    }
    if let Some(existing) = find_aligned_zone(current, zones) {
        return Some((existing, false));
    }
    pick_new_window_zone(zones, None, cursor).map(|idx| (idx, true))
}

pub fn pick_next_zone(
    current: RectI,
    zones: &[RectI],
    dir: i32,
    wrap: bool,
    active_zone: Option<usize>,
) -> Option<usize> {
    if zones.is_empty() {
        return None;
    }
    if let Some(idx) = active_zone.filter(|&i| i < zones.len()) {
        return Some(step_index(idx, dir, zones.len(), wrap));
    }
    if let Some(idx) = zones.iter().position(|&zone| matches_zone(current, zone)) {
        return Some(step_index(idx, dir, zones.len(), wrap));
    }

    let cx = current.center_x();
    let cy = current.center_y();
    if dir >= 0 {
        let candidate = zones
            .iter()
            .enumerate()
            .filter(|(_, z)| z.center_x() > cx + 12)
            .min_by_key(|(_, z)| (z.center_x() - cx, (z.center_y() - cy).abs()))
            .map(|(i, _)| i);
        Some(candidate.unwrap_or_else(|| if wrap { 0 } else { zones.len() - 1 }))
    } else {
        let candidate = zones
            .iter()
            .enumerate()
            .filter(|(_, z)| z.center_x() < cx - 12)
            .min_by_key(|(_, z)| (cx - z.center_x(), (z.center_y() - cy).abs()))
            .map(|(i, _)| i);
        Some(candidate.unwrap_or_else(|| if wrap { zones.len() - 1 } else { 0 }))
    }
}

pub fn ease(kind: &str, t: f64) -> f64 {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        1.0
    };
    match kind {
        "cubic" => 1.0 - (1.0 - t).powi(3),
        "expo" => {
            if t >= 1.0 {
                1.0
            } else {
                1.0 - 2f64.powf(-10.0 * t)
            }
        }
        _ => 1.0 - (1.0 - t).powi(5),
    }
}

pub fn lerp_rect(from: RectI, to: RectI, factor: f64) -> RectI {
    let factor = if factor.is_finite() {
        factor.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let lerp = |a: i32, b: i32| -> i32 { a + ((b - a) as f64 * factor).round() as i32 };
    RectI {
        x: lerp(from.x, to.x),
        y: lerp(from.y, to.y),
        w: lerp(from.w, to.w).max(1),
        h: lerp(from.h, to.h).max(1),
    }
}

fn parse_grid_layout(info: &serde_json::Value) -> Option<(Vec<NormZone>, u32)> {
    let cols: Vec<f64> = info
        .get("columns-percentage")?
        .as_array()?
        .iter()
        .filter_map(|v| v.as_f64())
        .collect();
    let rows: Vec<f64> = info
        .get("rows-percentage")?
        .as_array()?
        .iter()
        .filter_map(|v| v.as_f64())
        .collect();
    let map = info.get("cell-child-map")?.as_array()?;
    if cols.is_empty() || rows.is_empty() || map.len() != rows.len() {
        return None;
    }

    let col_sum: f64 = cols.iter().sum();
    let row_sum: f64 = rows.iter().sum();
    if col_sum <= 0.0 || row_sum <= 0.0 {
        return None;
    }

    let mut col_starts = Vec::with_capacity(cols.len() + 1);
    let mut acc = 0.0;
    col_starts.push(0.0);
    for c in &cols {
        acc += *c / col_sum;
        col_starts.push(acc);
    }
    if let Some(last) = col_starts.last_mut() {
        *last = 1.0;
    }

    let mut row_starts = Vec::with_capacity(rows.len() + 1);
    let mut acc_r = 0.0;
    row_starts.push(0.0);
    for r in &rows {
        acc_r += *r / row_sum;
        row_starts.push(acc_r);
    }
    if let Some(last) = row_starts.last_mut() {
        *last = 1.0;
    }

    let mut bounds: std::collections::BTreeMap<i64, (usize, usize, usize, usize)> =
        std::collections::BTreeMap::new();
    for (r_idx, row_val) in map.iter().enumerate() {
        let cells = row_val.as_array()?;
        for (c_idx, cell) in cells.iter().enumerate() {
            if c_idx >= cols.len() {
                continue;
            }
            let Some(zone_id) = cell.as_i64() else {
                continue;
            };
            if zone_id < 0 {
                continue;
            }
            bounds
                .entry(zone_id)
                .and_modify(|(c0, r0, c1, r1)| {
                    *c0 = (*c0).min(c_idx);
                    *r0 = (*r0).min(r_idx);
                    *c1 = (*c1).max(c_idx);
                    *r1 = (*r1).max(r_idx);
                })
                .or_insert((c_idx, r_idx, c_idx, r_idx));
        }
    }

    let zones: Vec<NormZone> = bounds
        .into_values()
        .filter_map(|(c0, r0, c1, r1)| {
            let x = col_starts[c0];
            let y = row_starts[r0];
            let w = col_starts[c1 + 1] - x;
            let h = row_starts[r1 + 1] - y;
            NormZone { x, y, w, h }.sanitized()
        })
        .take(16)
        .collect();
    if zones.is_empty() {
        return None;
    }

    let show_spacing = info
        .get("show-spacing")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let spacing = info
        .get("spacing")
        .and_then(|v| v.as_i64())
        .unwrap_or(0)
        .clamp(0, 48) as u32;
    let gap = if show_spacing { spacing } else { 0 };
    Some((zones, gap))
}

fn parse_canvas_layout(info: &serde_json::Value) -> Option<(Vec<NormZone>, u32)> {
    let ref_w = info.get("ref-width")?.as_f64()?;
    let ref_h = info.get("ref-height")?.as_f64()?;
    if ref_w <= 1.0 || ref_h <= 1.0 {
        return None;
    }
    let raw_zones = info.get("zones")?.as_array()?;
    let mut zones: Vec<NormZone> = raw_zones
        .iter()
        .filter_map(|item| {
            let x = item.get("X")?.as_f64()? / ref_w;
            let y = item.get("Y")?.as_f64()? / ref_h;
            let w = item.get("width")?.as_f64()? / ref_w;
            let h = item.get("height")?.as_f64()? / ref_h;
            NormZone { x, y, w, h }.sanitized()
        })
        .take(16)
        .collect();
    if zones.is_empty() {
        return None;
    }
    zones.sort_by_key(|z| ((z.x * 1000.0).round() as i32, (z.y * 1000.0).round() as i32));
    Some((zones, 0))
}

pub fn parse_fancyzones_custom_layouts(json_text: &str) -> Result<Vec<FancyZonesLayout>, String> {
    let root: serde_json::Value = serde_json::from_str(json_text)
        .map_err(|err| format!("Не удалось прочитать custom-layouts.json: {err}"))?;
    let items = root
        .get("custom-layouts")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "В custom-layouts.json нет списка custom-layouts".to_string())?;

    let mut out = Vec::new();
    for item in items {
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("FancyZones")
            .trim()
            .chars()
            .take(64)
            .collect::<String>();
        let kind = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let Some(info) = item.get("info") else {
            continue;
        };
        let parsed = match kind {
            "grid" => parse_grid_layout(info),
            "canvas" => parse_canvas_layout(info),
            _ => None,
        };
        if let Some((zones, gap)) = parsed {
            out.push(FancyZonesLayout {
                name: if name.is_empty() {
                    "FancyZones".into()
                } else {
                    name
                },
                zones,
                gap,
            });
        }
    }
    if out.is_empty() {
        return Err("В FancyZones не найдено ни одной пользовательской раскладки".into());
    }
    Ok(out)
}

pub fn load_fancyzones_layouts() -> Result<Vec<FancyZonesLayout>, String> {
    let local = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| "Переменная LOCALAPPDATA не задана".to_string())?;
    let path = PathBuf::from(local)
        .join("Microsoft")
        .join("PowerToys")
        .join("FancyZones")
        .join("custom-layouts.json");
    let text = std::fs::read_to_string(&path).map_err(|err| {
        format!(
            "Не найден файл раскладок FancyZones ({}): {err}",
            path.display()
        )
    })?;
    parse_fancyzones_custom_layouts(&text)
}

#[cfg(test)]
mod tests {
    use super::{
        compute_zone_rects, cycle_plan, ease, find_window_zone, lerp_rect,
        parse_fancyzones_custom_layouts, pick_next_zone, step_index, zone_overlap_match, RectI,
    };
    use crate::core::models::NormZone;

    #[test]
    fn grid_no_space_touches_edges_and_neighbors_with_zero_gaps() {
        let work = RectI {
            x: 0,
            y: 0,
            w: 1920,
            h: 1040,
        };
        let zones = compute_zone_rects(work, "grid-no-space", &[], 0, 0);
        assert_eq!(zones.len(), 3);
        assert_eq!(zones[0].x, 0);
        assert_eq!(zones[0].y, 0);
        assert_eq!(zones[0].bottom(), 1040);
        assert_eq!(zones[1].x, zones[0].right());
        assert_eq!(zones[2].x, zones[1].right());
        assert_eq!(zones[2].right(), 1920);
        assert!(zones[1].w > zones[0].w);
        assert_eq!(zones[0].w, zones[2].w);
    }

    #[test]
    fn zero_outer_gap_keeps_outer_edges_flush_while_spacing_inner_zones() {
        let work = RectI {
            x: 0,
            y: 0,
            w: 1920,
            h: 1040,
        };
        let zones = compute_zone_rects(work, "priority-grid", &[], 12, 0);
        assert_eq!(zones.len(), 3);
        assert_eq!(zones[0].x, 0);
        assert_eq!(zones[0].y, 0);
        assert_eq!(zones[0].bottom(), 1040);
        assert_eq!(zones[1].x - zones[0].right(), 12);
        assert_eq!(zones[2].x - zones[1].right(), 12);
        assert_eq!(zones[2].right(), 1920);
    }

    #[test]
    fn outer_and_inner_gaps_support_odd_gap_on_quad_grid() {
        let work = RectI {
            x: 100,
            y: 50,
            w: 1600,
            h: 900,
        };
        let zones = compute_zone_rects(work, "quad", &[], 11, 11);
        assert_eq!(zones.len(), 4);
        assert_eq!(zones[0].x - work.x, 11);
        assert_eq!(zones[0].y - work.y, 11);
        assert_eq!(zones[1].x - zones[0].right(), 11);
        assert_eq!(zones[2].y - zones[0].bottom(), 11);
        assert_eq!(work.right() - zones[3].right(), 11);
        assert_eq!(work.bottom() - zones[3].bottom(), 11);
    }

    #[test]
    fn negative_gaps_overlap_adjacent_zones_and_outer_edges() {
        let work = RectI {
            x: 0,
            y: 0,
            w: 1920,
            h: 1040,
        };
        let zones = compute_zone_rects(work, "columns-2", &[], -2, -1);
        assert_eq!(zones.len(), 2);
        assert_eq!(zones[0].x, -1);
        assert_eq!(zones[0].y, -1);
        assert_eq!(zones[0].bottom(), 1041);
        assert_eq!(zones[0].right() - zones[1].x, 2);
        assert_eq!(zones[1].right(), 1921);

        let odd = compute_zone_rects(work, "columns-2", &[], -1, 0);
        assert_eq!(odd[0].right() - odd[1].x, 1);
    }

    #[test]
    fn custom_zones_override_presets_when_selected() {
        let work = RectI {
            x: 0,
            y: 0,
            w: 2000,
            h: 1000,
        };
        let custom = vec![
            NormZone {
                x: 0.0,
                y: 0.0,
                w: 0.27,
                h: 1.0,
            },
            NormZone {
                x: 0.27,
                y: 0.0,
                w: 0.46,
                h: 1.0,
            },
            NormZone {
                x: 0.73,
                y: 0.0,
                w: 0.27,
                h: 1.0,
            },
        ];
        let zones = compute_zone_rects(work, "custom", &custom, 0, 0);
        assert_eq!(zones.len(), 3);
        assert_eq!(zones[0].w, 540);
        assert_eq!(zones[1].w, 920);
        assert_eq!(zones[2].w, 540);
    }

    #[test]
    fn parses_fancyzones_grid_and_canvas_custom_layouts() {
        let raw = r#"{
          "custom-layouts": [
            {
              "uuid": "{1}",
              "name": "grid-no-space dev",
              "type": "grid",
              "info": {
                "rows": 1,
                "columns": 3,
                "rows-percentage": [10000],
                "columns-percentage": [2674, 4652, 2674],
                "cell-child-map": [[0, 1, 2]],
                "show-spacing": false,
                "spacing": 16
              }
            },
            {
              "uuid": "{2}",
              "name": "canvas split",
              "type": "canvas",
              "info": {
                "ref-width": 1000,
                "ref-height": 500,
                "zones": [
                  { "X": 500, "Y": 0, "width": 500, "height": 500 },
                  { "X": 0, "Y": 0, "width": 500, "height": 500 }
                ]
              }
            }
          ]
        }"#;
        let parsed = parse_fancyzones_custom_layouts(raw).expect("parse");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].name, "grid-no-space dev");
        assert_eq!(parsed[0].gap, 0);
        assert_eq!(parsed[0].zones.len(), 3);
        assert!((parsed[0].zones[0].w - 0.2674).abs() < 0.001);
        assert!((parsed[0].zones[1].w - 0.4652).abs() < 0.001);
        assert!((parsed[0].zones[2].w - 0.2674).abs() < 0.001);

        assert_eq!(parsed[1].name, "canvas split");
        assert_eq!(parsed[1].zones[0].x, 0.0);
        assert_eq!(parsed[1].zones[1].x, 0.5);
    }

    #[test]
    fn pick_next_zone_handles_snapped_retarget_and_unsnapped() {
        let work = RectI {
            x: 0,
            y: 0,
            w: 1920,
            h: 1040,
        };
        let zones = compute_zone_rects(work, "grid-no-space", &[], 0, 0);

        assert_eq!(pick_next_zone(zones[0], &zones, 1, true, None), Some(1));
        assert_eq!(pick_next_zone(zones[0], &zones, -1, true, None), Some(2));
        assert_eq!(pick_next_zone(zones[0], &zones, -1, false, None), Some(0));
        assert_eq!(pick_next_zone(zones[2], &zones, 1, false, None), Some(2));

        assert_eq!(pick_next_zone(zones[0], &zones, 1, true, Some(1)), Some(2));
        assert_eq!(pick_next_zone(zones[0], &zones, -1, true, Some(2)), Some(1));

        let floating = RectI {
            x: 100,
            y: 120,
            w: 500,
            h: 400,
        };
        assert_eq!(pick_next_zone(floating, &zones, 1, true, None), Some(1));
        assert_eq!(pick_next_zone(floating, &zones, -1, true, None), Some(0));

        assert_eq!(step_index(0, -1, 3, true), 2);
        assert_eq!(step_index(2, 1, 3, true), 0);
    }

    #[test]
    fn ease_and_lerp_rect_behave_smoothly() {
        for kind in ["quint", "cubic", "expo"] {
            assert_eq!(ease(kind, 0.0), 0.0);
            assert_eq!(ease(kind, 1.0), 1.0);
            assert_eq!(ease(kind, f64::NAN), 1.0);
            assert!(ease(kind, 0.5) > 0.5);
        }

        let from = RectI {
            x: 0,
            y: 100,
            w: 400,
            h: 600,
        };
        let to = RectI {
            x: 500,
            y: 0,
            w: 900,
            h: 1000,
        };
        assert_eq!(lerp_rect(from, to, 0.0), from);
        assert_eq!(lerp_rect(from, to, 1.0), to);
        assert_eq!(
            lerp_rect(from, to, 0.5),
            RectI {
                x: 250,
                y: 50,
                w: 650,
                h: 800
            }
        );
    }

    #[test]
    fn zone_overlap_find_and_cycle_plan_work_for_two_and_three_windows() {
        let work = RectI {
            x: 0,
            y: 0,
            w: 1920,
            h: 1040,
        };
        let zones = compute_zone_rects(work, "grid-no-space", &[], 0, 0);
        assert!(zone_overlap_match(zones[1], zones[1]));
        let slightly_smaller = RectI {
            x: zones[1].x + 12,
            y: zones[1].y + 8,
            w: zones[1].w - 24,
            h: zones[1].h - 16,
        };
        assert!(zone_overlap_match(slightly_smaller, zones[1]));
        assert!(!zone_overlap_match(zones[0], zones[1]));
        assert_eq!(find_window_zone(slightly_smaller, &zones), Some(1));

        // 2 windows toggle A <-> B
        assert_eq!(cycle_plan(&[1, 2], 1, 1), Some((Some((1, 2)), 2)));
        assert_eq!(cycle_plan(&[2, 1], 2, 1), Some((Some((2, 1)), 1)));
        assert_eq!(cycle_plan(&[1, 2], 1, -1), Some((None, 2)));

        // 3 windows forward A -> B -> C -> A and reverse A <- B <- C <- A
        assert_eq!(cycle_plan(&[10, 20, 30], 10, 1), Some((Some((10, 30)), 20)));
        assert_eq!(cycle_plan(&[20, 30, 10], 20, 1), Some((Some((20, 10)), 30)));
        assert_eq!(cycle_plan(&[30, 10, 20], 30, 1), Some((Some((30, 20)), 10)));
        assert_eq!(cycle_plan(&[10, 20, 30], 10, -1), Some((None, 30)));
        assert_eq!(cycle_plan(&[30, 10, 20], 30, -1), Some((None, 20)));
        assert_eq!(cycle_plan(&[20, 30, 10], 20, -1), Some((None, 10)));
    }

    #[test]
    fn zone_at_point_hits_exact_zone_and_bridges_small_gaps() {
        let work = RectI {
            x: 0,
            y: 0,
            w: 1920,
            h: 1040,
        };
        let zones = compute_zone_rects(work, "columns-2", &[], 12, 16);
        assert_eq!(super::zone_at_point(&[], 100, 100, 8), None);
        assert_eq!(super::zone_at_point(&zones, zones[0].x + 20, 200, 8), Some(0));
        assert_eq!(super::zone_at_point(&zones, zones[1].x + 20, 200, 8), Some(1));

        // Gap midpoint is 960; zones[0] ends at 954 and zones[1] starts at 966 (6px from both).
        let mid = (zones[0].x + zones[0].w + zones[1].x) / 2;
        assert!(super::zone_at_point(&zones, mid, 200, 12).is_some());
        // Outside snap margin near outer edge
        assert_eq!(super::zone_at_point(&zones, 1, 200, 8), None);
    }

    #[test]
    fn pick_new_window_zone_prefers_remembered_else_largest_else_cursor() {
        let work = RectI {
            x: 0,
            y: 0,
            w: 1920,
            h: 1040,
        };
        assert_eq!(super::pick_new_window_zone(&[], None, None), None);

        // grid-no-space has wide center zone (index 1).
        let grid = compute_zone_rects(work, "grid-no-space", &[], 0, 0);
        assert_eq!(super::pick_new_window_zone(&grid, Some(0), None), Some(0));
        assert_eq!(super::pick_new_window_zone(&grid, Some(99), Some((50, 50))), Some(1));
        assert_eq!(super::pick_new_window_zone(&grid, None, Some((50, 50))), Some(1));

        // columns-2 has equal-sized zones -> uses cursor if inside, else 0.
        let cols = compute_zone_rects(work, "columns-2", &[], 0, 0);
        assert_eq!(super::pick_new_window_zone(&cols, None, Some((1500, 300))), Some(1));
        assert_eq!(super::pick_new_window_zone(&cols, None, Some((200, 300))), Some(0));
        assert_eq!(super::pick_new_window_zone(&cols, None, None), Some(0));
    }

    #[test]
    fn resolve_new_window_target_snaps_floating_cascaded_and_maximized_windows() {
        let work = RectI {
            x: 0,
            y: 0,
            w: 5120,
            h: 1440,
        };
        let grid = compute_zone_rects(work, "grid-no-space", &[], -1, -1);

        // Floating window fully inside center zone (find_window_zone would return Some(1),
        // but resolve_new_window_target MUST still move it to fill the zone!).
        let floating = RectI {
            x: 1900,
            y: 250,
            w: 1200,
            h: 800,
        };
        assert_eq!(find_window_zone(floating, &grid), Some(1));
        assert_eq!(
            super::resolve_new_window_target(floating, &grid, None, None),
            Some((1, true))
        );
        assert_eq!(
            super::resolve_new_window_target(floating, &grid, Some(0), None),
            Some((0, true))
        );

        // Cascaded (+26, +26) window from zone 0 must still be snapped cleanly.
        let cascaded = RectI {
            x: grid[0].x + 26,
            y: grid[0].y + 26,
            w: grid[0].w,
            h: grid[0].h,
        };
        assert_eq!(
            super::resolve_new_window_target(cascaded, &grid, Some(0), None),
            Some((0, true))
        );
        assert_eq!(
            super::resolve_new_window_target(cascaded, &grid, None, None),
            Some((1, true))
        );

        // Full-screen maximized window must be moved to target zone.
        assert_eq!(
            super::resolve_new_window_target(work, &grid, None, None),
            Some((1, true))
        );
        assert_eq!(
            super::resolve_new_window_target(work, &grid, Some(2), None),
            Some((2, true))
        );

        // Window already tightly aligned to zone 2 with no remembered zone stays in zone 2.
        assert_eq!(
            super::resolve_new_window_target(grid[2], &grid, None, None),
            Some((2, false))
        );

        // Window aligned to zone 1 when app is remembered in zone 0 moves to zone 0.
        assert_eq!(
            super::resolve_new_window_target(grid[1], &grid, Some(0), None),
            Some((0, true))
        );

        // Window already tightly aligned to its remembered zone needs no move.
        let nearly = RectI {
            x: grid[0].x + 2,
            y: grid[0].y + 1,
            w: grid[0].w - 3,
            h: grid[0].h - 2,
        };
        assert_eq!(
            super::resolve_new_window_target(nearly, &grid, Some(0), None),
            Some((0, false))
        );
    }
}
