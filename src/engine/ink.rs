use eframe::egui::{Color32, Mesh, Pos2};

use crate::model::{PenType, Point, Stroke, StrokeStyle};

#[derive(Debug, Clone)]
pub struct StrokeRibbon {
    pub left: Vec<[f32; 2]>,
    pub right: Vec<[f32; 2]>,
    pub outline: Vec<[f32; 2]>,
    pub start_cap: Vec<[f32; 2]>,
    pub end_cap: Vec<[f32; 2]>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BBox {
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
}

struct PenPhysics {
    size_scale: f32,
    thinning: f32,
    streamline: f32,
    start_taper: f32,
    end_taper: f32,
    chisel_angle: Option<f32>,
}

fn pen_physics(pen: PenType) -> PenPhysics {
    match pen {
        PenType::Ballpoint => PenPhysics {
            size_scale: 1.0,
            thinning: 0.15,
            streamline: 0.38,
            start_taper: 0.0,
            end_taper: 0.0,
            chisel_angle: None,
        },
        PenType::Fountain => PenPhysics {
            size_scale: 1.15,
            thinning: 0.65,
            streamline: 0.50,
            start_taper: 0.12,
            end_taper: 0.18,
            chisel_angle: None,
        },
        PenType::Calligraphy => PenPhysics {
            size_scale: 1.35,
            thinning: 0.25,
            streamline: 0.35,
            start_taper: 0.05,
            end_taper: 0.08,
            chisel_angle: Some(std::f32::consts::FRAC_PI_4),
        },
        PenType::Brush => PenPhysics {
            size_scale: 1.65,
            thinning: 0.85,
            streamline: 0.58,
            start_taper: 0.16,
            end_taper: 0.24,
            chisel_angle: None,
        },
        PenType::Highlighter => PenPhysics {
            size_scale: 2.6,
            thinning: 0.0,
            streamline: 0.70,
            start_taper: 0.0,
            end_taper: 0.0,
            chisel_angle: None,
        },
        _ => PenPhysics {
            size_scale: 1.0,
            thinning: 0.1,
            streamline: 0.4,
            start_taper: 0.0,
            end_taper: 0.0,
            chisel_angle: None,
        },
    }
}

fn smooth_points(points: &[Point], streamline: f32) -> Vec<Point> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let t = (1.0 - streamline).clamp(0.15, 0.95);
    let mut out = Vec::with_capacity(points.len());
    out.push(points[0]);
    for p in &points[1..points.len() - 1] {
        let prev = *out.last().unwrap();
        out.push(Point {
            x: prev.x + (p.x - prev.x) * t,
            y: prev.y + (p.y - prev.y) * t,
            pressure: prev.pressure + (p.pressure - prev.pressure) * t,
            time_ms: p.time_ms,
        });
    }
    out.push(*points.last().unwrap());
    out
}

fn half_circle_cap(center: [f32; 2], dir: [f32; 2], radius: f32, is_start: bool) -> Vec<[f32; 2]> {
    let base_angle = dir[1].atan2(dir[0]) + if is_start { std::f32::consts::PI } else { 0.0 };
    let steps = 8;
    let mut cap = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = base_angle - std::f32::consts::FRAC_PI_2
            + (i as f32 / steps as f32) * std::f32::consts::PI;
        cap.push([
            center[0] + a.cos() * radius,
            center[1] + a.sin() * radius,
        ]);
    }
    cap
}

/// Generate a left/right ribbon + closed outline from pressure-sensitive input points.
pub fn build_stroke_ribbon(points: &[Point], style: &StrokeStyle) -> StrokeRibbon {
    if points.is_empty() {
        return StrokeRibbon {
            left: Vec::new(),
            right: Vec::new(),
            outline: Vec::new(),
            start_cap: Vec::new(),
            end_cap: Vec::new(),
        };
    }

    let phys = pen_physics(style.pen_type);
    let base_radius = (style.size * phys.size_scale * 0.5).max(0.5);

    if points.len() == 1 {
        let p = points[0];
        let r = base_radius * (0.5 + 0.5 * p.pressure);
        let steps = 16;
        let mut outline = Vec::with_capacity(steps);
        for i in 0..steps {
            let a = (i as f32 / steps as f32) * std::f32::consts::TAU;
            outline.push([p.x + a.cos() * r, p.y + a.sin() * r]);
        }
        return StrokeRibbon {
            left: Vec::new(),
            right: Vec::new(),
            outline: outline.clone(),
            start_cap: outline,
            end_cap: Vec::new(),
        };
    }

    let smoothed = smooth_points(points, phys.streamline);
    let n = smoothed.len();

    // Cumulative arc length for smooth start/end tapering
    let mut cum_len = vec![0.0_f32; n];
    for i in 1..n {
        let dx = smoothed[i].x - smoothed[i - 1].x;
        let dy = smoothed[i].y - smoothed[i - 1].y;
        cum_len[i] = cum_len[i - 1] + (dx * dx + dy * dy).sqrt();
    }
    let total_len = cum_len[n - 1].max(0.001);

    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    let mut dirs = Vec::with_capacity(n);
    let mut radii = Vec::with_capacity(n);

    for i in 0..n {
        let prev = if i > 0 { smoothed[i - 1] } else { smoothed[i] };
        let next = if i + 1 < n { smoothed[i + 1] } else { smoothed[i] };
        let mut dx = next.x - prev.x;
        let mut dy = next.y - prev.y;
        let len = (dx * dx + dy * dy).sqrt();
        if len > 1e-4 {
            dx /= len;
            dy /= len;
        } else if let Some(&last_dir) = dirs.last() {
            let d: [f32; 2] = last_dir;
            dx = d[0];
            dy = d[1];
        } else {
            dx = 1.0;
            dy = 0.0;
        }
        dirs.push([dx, dy]);

        let p = smoothed[i].pressure.clamp(0.08, 1.0);
        let mut r = base_radius * (1.0 - phys.thinning * (0.65 - p)).clamp(0.22, 1.65);

        if let Some(chisel) = phys.chisel_angle {
            let stroke_angle = dy.atan2(dx);
            let factor = 0.45 + 0.75 * (stroke_angle - chisel).sin().abs();
            r *= factor;
        }

        let frac = cum_len[i] / total_len;
        if phys.start_taper > 0.0 && frac < phys.start_taper {
            let k = (frac / phys.start_taper).clamp(0.2, 1.0);
            r *= k;
        }
        if phys.end_taper > 0.0 && (1.0 - frac) < phys.end_taper {
            let k = ((1.0 - frac) / phys.end_taper).clamp(0.15, 1.0);
            r *= k;
        }

        radii.push(r.max(0.35));
        let nx = -dy;
        let ny = dx;
        left.push([smoothed[i].x + nx * r, smoothed[i].y + ny * r]);
        right.push([smoothed[i].x - nx * r, smoothed[i].y - ny * r]);
    }

    let start_cap = if style.pen_type == PenType::Highlighter {
        Vec::new()
    } else {
        half_circle_cap([smoothed[0].x, smoothed[0].y], dirs[0], radii[0], true)
    };
    let end_cap = if style.pen_type == PenType::Highlighter {
        Vec::new()
    } else {
        half_circle_cap(
            [smoothed[n - 1].x, smoothed[n - 1].y],
            dirs[n - 1],
            radii[n - 1],
            false,
        )
    };

    let mut outline = Vec::with_capacity(left.len() + right.len() + start_cap.len() + end_cap.len());
    outline.extend_from_slice(&left);
    outline.extend_from_slice(&end_cap);
    for p in right.iter().rev() {
        outline.push(*p);
    }
    outline.extend_from_slice(&start_cap);

    StrokeRibbon {
        left,
        right,
        outline,
        start_cap,
        end_cap,
    }
}

/// Convert a StrokeRibbon into an egui Mesh (triangle strip + rounded cap fans) for fast native GPU rendering.
pub fn ribbon_to_egui_mesh(
    ribbon: &StrokeRibbon,
    color: Color32,
    origin: Pos2,
    zoom: f32,
) -> Mesh {
    let mut mesh = Mesh::default();

    let to_pos = |pt: [f32; 2]| -> Pos2 { Pos2::new(origin.x + pt[0] * zoom, origin.y + pt[1] * zoom) };

    if ribbon.left.is_empty() && ribbon.outline.len() >= 3 {
        // Single-point circle fan
        let mut cx = 0.0_f32;
        let mut cy = 0.0_f32;
        for pt in &ribbon.outline {
            cx += pt[0];
            cy += pt[1];
        }
        cx /= ribbon.outline.len() as f32;
        cy /= ribbon.outline.len() as f32;
        let center_idx = mesh.vertices.len() as u32;
        mesh.colored_vertex(to_pos([cx, cy]), color);
        for pt in &ribbon.outline {
            mesh.colored_vertex(to_pos(*pt), color);
        }
        let m = ribbon.outline.len() as u32;
        for i in 0..m {
            let next = (i + 1) % m;
            mesh.add_triangle(center_idx, center_idx + 1 + i, center_idx + 1 + next);
        }
        return mesh;
    }

    if ribbon.left.len() >= 2 && ribbon.left.len() == ribbon.right.len() {
        let base = mesh.vertices.len() as u32;
        for i in 0..ribbon.left.len() {
            mesh.colored_vertex(to_pos(ribbon.left[i]), color);
            mesh.colored_vertex(to_pos(ribbon.right[i]), color);
        }
        for i in 0..(ribbon.left.len() as u32 - 1) {
            let i0 = base + i * 2;
            let i1 = i0 + 1;
            let i2 = i0 + 2;
            let i3 = i0 + 3;
            mesh.add_triangle(i0, i1, i2);
            mesh.add_triangle(i1, i3, i2);
        }
    }

    let add_fan = |mesh: &mut Mesh, pts: &[[f32; 2]]| {
        if pts.len() < 3 {
            return;
        }
        let mut cx = 0.0_f32;
        let mut cy = 0.0_f32;
        for p in pts {
            cx += p[0];
            cy += p[1];
        }
        cx /= pts.len() as f32;
        cy /= pts.len() as f32;
        let c_idx = mesh.vertices.len() as u32;
        mesh.colored_vertex(to_pos([cx, cy]), color);
        for p in pts {
            mesh.colored_vertex(to_pos(*p), color);
        }
        for i in 0..(pts.len() as u32 - 1) {
            mesh.add_triangle(c_idx, c_idx + 1 + i, c_idx + 2 + i);
        }
    };

    add_fan(&mut mesh, &ribbon.start_cap);
    add_fan(&mut mesh, &ribbon.end_cap);

    mesh
}

pub fn stroke_color_with_opacity(style: &StrokeStyle, layer_opacity: f32) -> Color32 {
    let base_alpha = (style.color[3] as f32 / 255.0) * style.opacity * layer_opacity;
    let pen_alpha = if style.pen_type == PenType::Highlighter {
        (base_alpha * 0.36).clamp(0.05, 0.55)
    } else {
        base_alpha.clamp(0.02, 1.0)
    };
    Color32::from_rgba_unmultiplied(
        style.color[0],
        style.color[1],
        style.color[2],
        (pen_alpha * 255.0).round() as u8,
    )
}

pub fn stroke_to_svg_path(outline: &[[f32; 2]]) -> String {
    if outline.is_empty() {
        return String::new();
    }
    if outline.len() == 1 {
        let [x, y] = outline[0];
        return format!("M {x:.2} {y:.2} m -1,0 a 1,1 0 1,0 2,0 a 1,1 0 1,0 -2,0");
    }
    use std::fmt::Write;
    let mut d = String::with_capacity(outline.len() * 20);
    let _ = write!(d, "M {:.2} {:.2}", outline[0][0], outline[0][1]);
    for pt in &outline[1..] {
        let _ = write!(d, " L {:.2} {:.2}", pt[0], pt[1]);
    }
    d.push_str(" Z");
    d
}

pub fn stroke_bounding_box(stroke: &Stroke) -> Option<BBox> {
    if stroke.points.is_empty() {
        return None;
    }
    let pad = stroke.style.size;
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for p in &stroke.points {
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }
    Some(BBox {
        min_x: min_x - pad,
        min_y: min_y - pad,
        max_x: max_x + pad,
        max_y: max_y + pad,
    })
}

fn dist_point_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let len_sq = abx * abx + aby * aby;
    if len_sq <= 1e-6 {
        return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
    }
    let t = (((px - ax) * abx + (py - ay) * aby) / len_sq).clamp(0.0, 1.0);
    let proj_x = ax + t * abx;
    let proj_y = ay + t * aby;
    ((px - proj_x).powi(2) + (py - proj_y).powi(2)).sqrt()
}

/// Segment-accurate hit test so fast stylus strokes are still reliably erased.
pub fn is_point_near_stroke(x: f32, y: f32, stroke: &Stroke, radius: f32) -> bool {
    if stroke.points.is_empty() {
        return false;
    }
    let threshold = radius + stroke.style.size * 0.6;
    if let Some(bbox) = stroke_bounding_box(stroke) {
        if x < bbox.min_x - radius
            || x > bbox.max_x + radius
            || y < bbox.min_y - radius
            || y > bbox.max_y + radius
        {
            return false;
        }
    }
    if stroke.points.len() == 1 {
        let p = stroke.points[0];
        return ((x - p.x).powi(2) + (y - p.y).powi(2)).sqrt() <= threshold;
    }
    for win in stroke.points.windows(2) {
        if dist_point_to_segment(x, y, win[0].x, win[0].y, win[1].x, win[1].y) <= threshold {
            return true;
        }
    }
    false
}

/// Segment-level Standard Eraser: splits a stroke where points fall within the eraser circle,
/// returning `None` if untouched or `Some(fragments)` containing the surviving stroke runs.
pub fn erase_stroke_segments(stroke: &Stroke, x: f32, y: f32, radius: f32) -> Option<Vec<Stroke>> {
    if !is_point_near_stroke(x, y, stroke, radius) {
        return None;
    }
    let threshold = radius + stroke.style.size * 0.55;
    let mut fragments: Vec<Stroke> = Vec::new();
    let mut cur: Vec<Point> = Vec::new();

    for (idx, &pt) in stroke.points.iter().enumerate() {
        let d_pt = ((pt.x - x).powi(2) + (pt.y - y).powi(2)).sqrt();
        let seg_cut = if idx > 0 {
            let prev = stroke.points[idx - 1];
            dist_point_to_segment(x, y, prev.x, prev.y, pt.x, pt.y) <= threshold
        } else {
            false
        };

        if d_pt <= threshold {
            if cur.len() >= 2 {
                fragments.push(Stroke {
                    id: uuid::Uuid::new_v4().to_string(),
                    layer_id: stroke.layer_id.clone(),
                    points: std::mem::take(&mut cur),
                    style: stroke.style.clone(),
                    created_at: stroke.created_at,
                });
            } else {
                cur.clear();
            }
        } else {
            if seg_cut && cur.len() >= 2 {
                fragments.push(Stroke {
                    id: uuid::Uuid::new_v4().to_string(),
                    layer_id: stroke.layer_id.clone(),
                    points: std::mem::take(&mut cur),
                    style: stroke.style.clone(),
                    created_at: stroke.created_at,
                });
            } else if seg_cut {
                cur.clear();
            }
            cur.push(pt);
        }
    }

    if cur.len() >= 2 {
        fragments.push(Stroke {
            id: uuid::Uuid::new_v4().to_string(),
            layer_id: stroke.layer_id.clone(),
            points: cur,
            style: stroke.style.clone(),
            created_at: stroke.created_at,
        });
    }

    Some(fragments)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_points() -> Vec<Point> {
        (0..15)
            .map(|i| Point::new(i as f32 * 10.0, (i as f32 * 0.4).sin() * 12.0 + 50.0, 0.2 + (i as f32 / 20.0), i as u64 * 16))
            .collect()
    }

    #[test]
    fn generates_ribbons_for_all_ink_pens() {
        let pts = sample_points();
        for pen in [
            PenType::Ballpoint,
            PenType::Fountain,
            PenType::Calligraphy,
            PenType::Brush,
            PenType::Highlighter,
        ] {
            let style = StrokeStyle {
                pen_type: pen,
                color: [15, 23, 42, 255],
                size: 4.0,
                opacity: 1.0,
            };
            let ribbon = build_stroke_ribbon(&pts, &style);
            assert!(!ribbon.outline.is_empty(), "{pen:?} outline should not be empty");
            let mesh = ribbon_to_egui_mesh(&ribbon, Color32::BLACK, Pos2::ZERO, 1.0);
            assert!(!mesh.indices.is_empty(), "{pen:?} mesh should have triangles");
            let svg = stroke_to_svg_path(&ribbon.outline);
            assert!(svg.starts_with('M') && svg.ends_with('Z'));
        }
    }

    #[test]
    fn segment_eraser_hits_fast_sparse_stroke() {
        let stroke = Stroke::new(
            "layer-2",
            vec![Point::new(0.0, 0.0, 0.5, 0), Point::new(200.0, 0.0, 0.5, 10)],
            StrokeStyle::default(),
        );
        // Midpoint is far from both endpoints (100px away) yet directly on the segment
        assert!(is_point_near_stroke(100.0, 2.0, &stroke, 8.0));
        assert!(!is_point_near_stroke(100.0, 40.0, &stroke, 8.0));
    }

    #[test]
    fn standard_segment_eraser_splits_stroke_in_middle() {
        let pts: Vec<Point> = (0..=10)
            .map(|i| Point::new(i as f32 * 20.0, 100.0, 0.6, i as u64 * 10))
            .collect();
        let s = Stroke::new("layer-2", pts, StrokeStyle::default());
        assert!(erase_stroke_segments(&s, 500.0, 500.0, 14.0).is_none());

        let frags =
            erase_stroke_segments(&s, 100.0, 100.0, 18.0).expect("middle hit splits stroke");
        assert_eq!(frags.len(), 2);
        assert!(frags[0].points.last().unwrap().x < 100.0);
        assert!(frags[1].points.first().unwrap().x > 100.0);
    }
}
