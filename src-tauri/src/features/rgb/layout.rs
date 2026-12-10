use std::borrow::Cow;

use crate::features::rgb::model::{
    RgbDevice, RgbLedNode, RgbPlacement, RgbTopology, CANVAS_H, CANVAS_W, FRAME_H, FRAME_W,
};

pub fn generate_topology_nodes(
    count: u16,
    topology: RgbTopology,
    cols: Option<u16>,
    rows: Option<u16>,
) -> Vec<RgbLedNode> {
    if count == 0 {
        return Vec::new();
    }
    match topology {
        RgbTopology::Linear => (0..count)
            .map(|i| {
                let lx = if count == 1 {
                    0.5
                } else {
                    i as f32 / (count - 1) as f32
                };
                RgbLedNode {
                    index: i,
                    name: format!("LED {}", i + 1),
                    lx,
                    ly: 0.5,
                }
            })
            .collect(),
        RgbTopology::Ring => (0..count)
            .map(|i| {
                let angle = -std::f32::consts::FRAC_PI_2
                    + (i as f32 / count as f32) * std::f32::consts::TAU;
                RgbLedNode {
                    index: i,
                    name: format!("Ring LED {}", i + 1),
                    lx: 0.5 + 0.42 * angle.cos(),
                    ly: 0.5 + 0.42 * angle.sin(),
                }
            })
            .collect(),
        RgbTopology::Matrix => {
            let c = cols
                .filter(|&v| v > 0)
                .unwrap_or_else(|| (count as f32).sqrt().ceil().max(1.0) as u16);
            let r = rows
                .filter(|&v| v > 0)
                .unwrap_or_else(|| count.div_ceil(c).max(1));
            (0..count)
                .map(|i| {
                    let row = i / c;
                    let col = i % c;
                    let lx = if c <= 1 {
                        0.5
                    } else {
                        col as f32 / (c - 1) as f32
                    };
                    let ly = if r <= 1 {
                        0.5
                    } else {
                        (row.min(r - 1)) as f32 / (r - 1) as f32
                    };
                    RgbLedNode {
                        index: i,
                        name: format!("Zone {}:{}", row + 1, col + 1),
                        lx,
                        ly,
                    }
                })
                .collect()
        }
    }
}

pub fn led_canvas_point(node: &RgbLedNode, placement: &RgbPlacement) -> (f32, f32) {
    let mut nx = if node.lx.is_finite() { node.lx } else { 0.5 } - 0.5;
    let mut ny = if node.ly.is_finite() { node.ly } else { 0.5 } - 0.5;
    if placement.flip_x {
        nx = -nx;
    }
    if placement.flip_y {
        ny = -ny;
    }
    let scale = if placement.scale.is_finite() {
        placement.scale.clamp(0.25, 3.0)
    } else {
        1.0
    };
    let sx = nx * placement.width.max(1.0) * scale;
    let sy = ny * placement.height.max(1.0) * scale;
    let rad = if placement.rotation_deg.is_finite() {
        placement.rotation_deg.to_radians()
    } else {
        0.0
    };
    let (sin_a, cos_a) = rad.sin_cos();
    let rx = sx * cos_a - sy * sin_a;
    let ry = sx * sin_a + sy * cos_a;
    let px = if placement.x.is_finite() {
        placement.x
    } else {
        CANVAS_W * 0.5
    };
    let py = if placement.y.is_finite() {
        placement.y
    } else {
        CANVAS_H * 0.5
    };
    (px + rx, py + ry)
}

pub fn sample_frame_bilinear(
    frame: &[[u8; 3]],
    frame_w: usize,
    frame_h: usize,
    cx: f32,
    cy: f32,
) -> [u8; 3] {
    if frame.is_empty() || frame_w == 0 || frame_h == 0 || frame.len() < frame_w * frame_h {
        return [0, 0, 0];
    }
    let x_clamped = if cx.is_finite() {
        cx.clamp(0.0, CANVAS_W)
    } else {
        0.0
    };
    let y_clamped = if cy.is_finite() {
        cy.clamp(0.0, CANVAS_H)
    } else {
        0.0
    };

    let fx = (x_clamped / CANVAS_W) * (frame_w.saturating_sub(1) as f32);
    let fy = (y_clamped / CANVAS_H) * (frame_h.saturating_sub(1) as f32);

    let x0 = (fx.floor() as usize).min(frame_w - 1);
    let y0 = (fy.floor() as usize).min(frame_h - 1);
    let x1 = (x0 + 1).min(frame_w - 1);
    let y1 = (y0 + 1).min(frame_h - 1);

    let tx = (fx - x0 as f32).clamp(0.0, 1.0);
    let ty = (fy - y0 as f32).clamp(0.0, 1.0);

    let c00 = frame[y0 * frame_w + x0];
    let c10 = frame[y0 * frame_w + x1];
    let c01 = frame[y1 * frame_w + x0];
    let c11 = frame[y1 * frame_w + x1];

    let mut out = [0u8; 3];
    for ch in 0..3 {
        let top = c00[ch] as f32 * (1.0 - tx) + c10[ch] as f32 * tx;
        let bot = c01[ch] as f32 * (1.0 - tx) + c11[ch] as f32 * tx;
        let val = top * (1.0 - ty) + bot * ty;
        out[ch] = val.round().clamp(0.0, 255.0) as u8;
    }
    out
}

pub fn sample_device_leds(
    frame: &[[u8; 3]],
    device: &RgbDevice,
    placement: &RgbPlacement,
    master_brightness: u8,
) -> Vec<[u8; 3]> {
    let led_count = device.leds.len();
    if led_count == 0 {
        return Vec::new();
    }
    let scale_num = (master_brightness.min(100) as u32) * (placement.brightness.min(100) as u32);
    if !placement.enabled || scale_num == 0 {
        return vec![[0, 0, 0]; led_count];
    }

    let nodes: Cow<'_, [RgbLedNode]> = match placement.topology_override {
        Some(topo) if topo != device.topology => Cow::Owned(generate_topology_nodes(
            led_count as u16,
            topo,
            device.matrix_cols,
            device.matrix_rows,
        )),
        _ => Cow::Borrowed(&device.leds),
    };

    let mut out = Vec::with_capacity(nodes.len());
    for node in nodes.iter() {
        let (cx, cy) = led_canvas_point(node, placement);
        let raw = sample_frame_bilinear(frame, FRAME_W, FRAME_H, cx, cy);
        out.push([
            ((raw[0] as u32 * scale_num + 5_000) / 10_000) as u8,
            ((raw[1] as u32 * scale_num + 5_000) / 10_000) as u8,
            ((raw[2] as u32 * scale_num + 5_000) / 10_000) as u8,
        ]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::rgb::model::{RgbPlacement, RgbTopology, RgbTransportKind};

    #[test]
    fn ring_topology_places_leds_on_unit_circle_inside_box() {
        let nodes = generate_topology_nodes(4, RgbTopology::Ring, None, None);
        assert_eq!(nodes.len(), 4);
        assert!((nodes[0].lx - 0.5).abs() < 1e-3);
        assert!(nodes[0].ly < 0.15);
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
        assert!(y0 > y1);

        let frame = vec![[200, 100, 50]; 80 * 50];
        let c = sample_frame_bilinear(&frame, 80, 50, -500.0, f32::NAN);
        assert_eq!(c, [200, 100, 50]);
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

        let dev = RgbDevice {
            id: "dev".into(),
            name: "Dev".into(),
            vendor: "Test".into(),
            device_type: "ledstrip".into(),
            transport: RgbTransportKind::Virtual,
            topology: RgbTopology::Linear,
            matrix_cols: None,
            matrix_rows: None,
            has_direct_mode: true,
            leds: generate_topology_nodes(2, RgbTopology::Linear, None, None),
            zones: Vec::new(),
        };
        let placement = RgbPlacement {
            device_id: "dev".into(),
            x: 160.0,
            y: 100.0,
            width: 100.0,
            height: 20.0,
            scale: 1.0,
            rotation_deg: 0.0,
            flip_x: false,
            flip_y: false,
            enabled: true,
            brightness: 50,
            topology_override: None,
        };
        let full = vec![[200, 100, 40]; FRAME_W * FRAME_H];
        let sampled = sample_device_leds(&full, &dev, &placement, 50);
        assert_eq!(sampled.len(), 2);
        assert_eq!(sampled[0], [50, 25, 10]);
    }

    #[test]
    fn matrix_topology_handles_u16_max_without_overflow() {
        let nodes = generate_topology_nodes(u16::MAX, RgbTopology::Matrix, None, None);
        assert_eq!(nodes.len(), u16::MAX as usize);
        assert!(nodes.last().unwrap().lx.is_finite());
        assert!(nodes.last().unwrap().ly.is_finite());
    }
}
