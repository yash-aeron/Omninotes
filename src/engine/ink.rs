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

fn dist_sq_pts(a: Point, b: Point) -> f32 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    dx * dx + dy * dy
}

fn dedup_points(points: &[Point], min_dist: f32) -> Vec<Point> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let min_sq = min_dist * min_dist;
    let mut out = Vec::with_capacity(points.len());
    out.push(points[0]);
    for &p in &points[1..points.len() - 1] {
        if dist_sq_pts(*out.last().unwrap(), p) >= min_sq {
            out.push(p);
        }
    }
    let last = *points.last().unwrap();
    if dist_sq_pts(*out.last().unwrap(), last) >= 0.04 {
        out.push(last);
    }
    out
}

fn detect_sharp_corners(points: &[Point]) -> Vec<bool> {
    let n = points.len();
    let mut corners = vec![false; n];
    if n < 3 {
        return corners;
    }
    for i in 1..n - 1 {
        let v1x = points[i].x - points[i - 1].x;
        let v1y = points[i].y - points[i - 1].y;
        let v2x = points[i + 1].x - points[i].x;
        let v2y = points[i + 1].y - points[i].y;
        let l1 = (v1x * v1x + v1y * v1y).sqrt();
        let l2 = (v2x * v2x + v2y * v2y).sqrt();
        if l1 > 10.0 && l2 > 10.0 {
            let dot = (v1x * v2x + v1y * v2y) / (l1 * l2);
            if dot < 0.25 {
                corners[i] = true;
            }
        }
    }
    corners
}

fn centripetal_catmull_rom_point(p0: Point, p1: Point, p2: Point, p3: Point, u: f32) -> Point {
    let knot = |a: Point, b: Point| -> f32 {
        let d = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt();
        d.sqrt().max(1e-3)
    };
    let t0 = 0.0_f32;
    let t1 = t0 + knot(p0, p1);
    let t2 = t1 + knot(p1, p2);
    let t3 = t2 + knot(p2, p3);
    let t = t1 + (t2 - t1) * u;

    let lerp_xy = |a: [f32; 2], b: [f32; 2], ta: f32, tb: f32| -> [f32; 2] {
        let denom = (tb - ta).max(1e-4);
        let w = ((t - ta) / denom).clamp(0.0, 1.0);
        [a[0] + (b[0] - a[0]) * w, a[1] + (b[1] - a[1]) * w]
    };

    let a1 = lerp_xy([p0.x, p0.y], [p1.x, p1.y], t0, t1);
    let a2 = lerp_xy([p1.x, p1.y], [p2.x, p2.y], t1, t2);
    let a3 = lerp_xy([p2.x, p2.y], [p3.x, p3.y], t2, t3);
    let b1 = lerp_xy(a1, a2, t0, t2);
    let b2 = lerp_xy(a2, a3, t1, t3);
    let c = lerp_xy(b1, b2, t1, t2);

    Point {
        x: c[0],
        y: c[1],
        pressure: p1.pressure + (p2.pressure - p1.pressure) * u,
        time_ms: p1.time_ms,
    }
}

fn subdivide_catmull_rom(points: &[Point], corners: &[bool]) -> Vec<Point> {
    let n = points.len();
    if n <= 2 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(n * 3);
    out.push(points[0]);
    const MAX_RIBBON_PTS: usize = 8000;

    for i in 0..n - 1 {
        let p1 = points[i];
        let p2 = points[i + 1];
        let seg_len = dist_sq_pts(p1, p2).sqrt();
        if corners[i] || corners[i + 1] || seg_len <= 2.5 || out.len() >= MAX_RIBBON_PTS {
            out.push(p2);
            continue;
        }
        let p0 = if i > 0 {
            points[i - 1]
        } else {
            Point::new(p1.x * 2.0 - p2.x, p1.y * 2.0 - p2.y, p1.pressure, p1.time_ms)
        };
        let p3 = if i + 2 < n {
            points[i + 2]
        } else {
            Point::new(p2.x * 2.0 - p1.x, p2.y * 2.0 - p1.y, p2.pressure, p2.time_ms)
        };
        let steps = ((seg_len / 2.8).ceil() as usize).clamp(2, 6);
        for s in 1..steps {
            let u = s as f32 / steps as f32;
            out.push(centripetal_catmull_rom_point(p0, p1, p2, p3, u));
        }
        out.push(p2);
    }
    out
}

fn smooth_points(points: &[Point], streamline: f32) -> Vec<Point> {
    let clean = dedup_points(points, 0.5);
    let n = clean.len();
    if n <= 2 {
        return clean;
    }
    let corners = detect_sharp_corners(&clean);
    let t = (1.0 - streamline * 0.85).clamp(0.20, 0.95);

    // Zero-lag bidirectional EMA smoothing (forward + backward averaged, preserving endpoints & sharp corners)
    let mut fwd = vec![clean[0]; n];
    for i in 1..n - 1 {
        if corners[i] {
            fwd[i] = clean[i];
        } else {
            let prev = fwd[i - 1];
            let p = clean[i];
            fwd[i] = Point {
                x: prev.x + (p.x - prev.x) * t,
                y: prev.y + (p.y - prev.y) * t,
                pressure: prev.pressure + (p.pressure - prev.pressure) * t,
                time_ms: p.time_ms,
            };
        }
    }
    fwd[n - 1] = clean[n - 1];

    let mut bwd = vec![clean[n - 1]; n];
    for i in (1..n - 1).rev() {
        if corners[i] {
            bwd[i] = clean[i];
        } else {
            let next = bwd[i + 1];
            let p = clean[i];
            bwd[i] = Point {
                x: next.x + (p.x - next.x) * t,
                y: next.y + (p.y - next.y) * t,
                pressure: next.pressure + (p.pressure - next.pressure) * t,
                time_ms: p.time_ms,
            };
        }
    }
    bwd[0] = clean[0];

    let mut blended = Vec::with_capacity(n);
    blended.push(clean[0]);
    for i in 1..n - 1 {
        if corners[i] {
            blended.push(clean[i]);
        } else {
            blended.push(Point {
                x: (fwd[i].x + bwd[i].x) * 0.5,
                y: (fwd[i].y + bwd[i].y) * 0.5,
                pressure: (fwd[i].pressure + bwd[i].pressure) * 0.5,
                time_ms: clean[i].time_ms,
            });
        }
    }
    blended.push(clean[n - 1]);

    subdivide_catmull_rom(&blended, &corners)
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
    }

    if radii.len() >= 3 {
        let raw_r = radii.clone();
        for i in 1..radii.len() - 1 {
            radii[i] = (raw_r[i - 1] * 0.25 + raw_r[i] * 0.5 + raw_r[i + 1] * 0.25).max(0.35);
        }
    }

    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    for i in 0..n {
        let nx = -dirs[i][1];
        let ny = dirs[i][0];
        let r = radii[i];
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

/// Convert a StrokeRibbon into an egui Mesh (triangle strip + rounded cap fans + 1px AA feather) for smooth GPU rendering.
pub fn ribbon_to_egui_mesh(
    ribbon: &StrokeRibbon,
    color: Color32,
    origin: Pos2,
    zoom: f32,
) -> Mesh {
    let mut mesh = Mesh::default();
    let aa_local = (1.0 / zoom.max(0.25)).clamp(0.35, 2.0);
    let edge_col = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 0);

    let to_pos = |pt: [f32; 2]| -> Pos2 { Pos2::new(origin.x + pt[0] * zoom, origin.y + pt[1] * zoom) };

    if ribbon.left.is_empty() && ribbon.outline.len() >= 3 {
        // Single-point circle fan with outer 1px AA ring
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
        let aa_base = mesh.vertices.len() as u32;
        for pt in &ribbon.outline {
            let dx = pt[0] - cx;
            let dy = pt[1] - cy;
            let len = (dx * dx + dy * dy).sqrt().max(1e-4);
            mesh.colored_vertex(to_pos([pt[0] + dx / len * aa_local, pt[1] + dy / len * aa_local]), edge_col);
        }
        for i in 0..m {
            let next = (i + 1) % m;
            mesh.add_triangle(center_idx, center_idx + 1 + i, center_idx + 1 + next);
            mesh.add_triangle(center_idx + 1 + i, aa_base + i, center_idx + 1 + next);
            mesh.add_triangle(aa_base + i, aa_base + next, center_idx + 1 + next);
        }
        return mesh;
    }

    if ribbon.left.len() >= 2 && ribbon.left.len() == ribbon.right.len() {
        let base = mesh.vertices.len() as u32;
        for i in 0..ribbon.left.len() {
            let l = ribbon.left[i];
            let r = ribbon.right[i];
            let dx = l[0] - r[0];
            let dy = l[1] - r[1];
            let len = (dx * dx + dy * dy).sqrt().max(1e-4);
            let ux = dx / len;
            let uy = dy / len;
            mesh.colored_vertex(to_pos(l), color);
            mesh.colored_vertex(to_pos(r), color);
            mesh.colored_vertex(to_pos([l[0] + ux * aa_local, l[1] + uy * aa_local]), edge_col);
            mesh.colored_vertex(to_pos([r[0] - ux * aa_local, r[1] - uy * aa_local]), edge_col);
        }
        for i in 0..(ribbon.left.len() as u32 - 1) {
            let b0 = base + i * 4;
            let b1 = b0 + 4;
            // Solid core: (L0, R0, L1, R1)
            mesh.add_triangle(b0, b0 + 1, b1);
            mesh.add_triangle(b0 + 1, b1 + 1, b1);
            // Left AA feather: (aaL0, L0, aaL1, L1)
            mesh.add_triangle(b0 + 2, b0, b1 + 2);
            mesh.add_triangle(b0, b1, b1 + 2);
            // Right AA feather: (R0, aaR0, R1, aaR1)
            mesh.add_triangle(b0 + 1, b0 + 3, b1 + 1);
            mesh.add_triangle(b0 + 3, b1 + 3, b1 + 1);
        }
    }

    let add_fan = |mesh: &mut Mesh, pts: &[[f32; 2]]| {
        if pts.len() < 3 {
            return;
        }
        let cx = (pts.first().unwrap()[0] + pts.last().unwrap()[0]) * 0.5;
        let cy = (pts.first().unwrap()[1] + pts.last().unwrap()[1]) * 0.5;
        let c_idx = mesh.vertices.len() as u32;
        mesh.colored_vertex(to_pos([cx, cy]), color);
        for p in pts {
            mesh.colored_vertex(to_pos(*p), color);
        }
        let aa_base = mesh.vertices.len() as u32;
        for p in pts {
            let dx = p[0] - cx;
            let dy = p[1] - cy;
            let len = (dx * dx + dy * dy).sqrt().max(1e-4);
            mesh.colored_vertex(to_pos([p[0] + dx / len * aa_local, p[1] + dy / len * aa_local]), edge_col);
        }
        for i in 0..(pts.len() as u32 - 1) {
            mesh.add_triangle(c_idx, c_idx + 1 + i, c_idx + 2 + i);
            mesh.add_triangle(c_idx + 1 + i, aa_base + i, c_idx + 2 + i);
            mesh.add_triangle(aa_base + i, aa_base + i + 1, c_idx + 2 + i);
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

fn orient_2d(ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32) -> f32 {
    (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
}

fn segments_intersect_2d(a: Point, b: Point, c: Point, d: Point) -> bool {
    if a.x.max(b.x) < c.x.min(d.x)
        || c.x.max(d.x) < a.x.min(b.x)
        || a.y.max(b.y) < c.y.min(d.y)
        || c.y.max(d.y) < a.y.min(b.y)
    {
        return false;
    }
    let o1 = orient_2d(a.x, a.y, b.x, b.y, c.x, c.y);
    let o2 = orient_2d(a.x, a.y, b.x, b.y, d.x, d.y);
    let o3 = orient_2d(c.x, c.y, d.x, d.y, a.x, a.y);
    let o4 = orient_2d(c.x, c.y, d.x, d.y, b.x, b.y);
    (o1 * o2 <= 0.0) && (o3 * o4 <= 0.0)
}

fn dist_segment_to_segment(a: Point, b: Point, c: Point, d: Point) -> f32 {
    if segments_intersect_2d(a, b, c, d) {
        return 0.0;
    }
    dist_point_to_segment(a.x, a.y, c.x, c.y, d.x, d.y)
        .min(dist_point_to_segment(b.x, b.y, c.x, c.y, d.x, d.y))
        .min(dist_point_to_segment(c.x, c.y, a.x, a.y, b.x, b.y))
        .min(dist_point_to_segment(d.x, d.y, a.x, a.y, b.x, b.y))
}

fn points_bbox(pts: &[Point]) -> Option<BBox> {
    if pts.is_empty() {
        return None;
    }
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for p in pts {
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }
    Some(BBox {
        min_x,
        min_y,
        max_x,
        max_y,
    })
}

/// Exact segment-to-segment intersection/proximity test between two polylines (for scribble-erase).
pub fn polylines_intersect_or_near(a: &[Point], b: &[Point], radius: f32) -> bool {
    let (Some(ba), Some(bb)) = (points_bbox(a), points_bbox(b)) else {
        return false;
    };
    if ba.max_x + radius < bb.min_x
        || bb.max_x + radius < ba.min_x
        || ba.max_y + radius < bb.min_y
        || bb.max_y + radius < ba.min_y
    {
        return false;
    }
    if a.len() == 1 && b.len() == 1 {
        return dist_sq_pts(a[0], b[0]).sqrt() <= radius;
    }
    if a.len() == 1 {
        return b
            .windows(2)
            .any(|w| dist_point_to_segment(a[0].x, a[0].y, w[0].x, w[0].y, w[1].x, w[1].y) <= radius);
    }
    if b.len() == 1 {
        return a
            .windows(2)
            .any(|w| dist_point_to_segment(b[0].x, b[0].y, w[0].x, w[0].y, w[1].x, w[1].y) <= radius);
    }
    for wa in a.windows(2) {
        let seg_min_x = wa[0].x.min(wa[1].x) - radius;
        let seg_max_x = wa[0].x.max(wa[1].x) + radius;
        let seg_min_y = wa[0].y.min(wa[1].y) - radius;
        let seg_max_y = wa[0].y.max(wa[1].y) + radius;
        if seg_max_x < bb.min_x || seg_min_x > bb.max_x || seg_max_y < bb.min_y || seg_min_y > bb.max_y {
            continue;
        }
        for wb in b.windows(2) {
            if dist_segment_to_segment(wa[0], wa[1], wb[0], wb[1]) <= radius {
                return true;
            }
        }
    }
    false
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

    #[test]
    fn smooth_curve_subdivides_and_emits_aa_fringe() {
        let sparse_curve = vec![
            Point::new(0.0, 0.0, 0.4, 0),
            Point::new(40.0, 35.0, 0.7, 16),
            Point::new(90.0, 10.0, 0.5, 32),
            Point::new(140.0, 45.0, 0.6, 48),
        ];
        let style = StrokeStyle::default();
        let ribbon = build_stroke_ribbon(&sparse_curve, &style);
        assert!(
            ribbon.left.len() > sparse_curve.len() * 3,
            "Catmull-Rom should subdivide sparse smooth curves, got {} pts",
            ribbon.left.len()
        );
        let mesh = ribbon_to_egui_mesh(&ribbon, Color32::BLACK, Pos2::ZERO, 1.0);
        assert!(
            mesh.vertices.iter().any(|v| v.color.a() == 0),
            "Mesh must emit transparent outer AA fringe vertices"
        );
    }

    #[test]
    fn sharp_geometric_corners_stay_crisp() {
        let rect = vec![
            Point::new(0.0, 0.0, 0.6, 0),
            Point::new(100.0, 0.0, 0.6, 0),
            Point::new(100.0, 80.0, 0.6, 0),
            Point::new(0.0, 80.0, 0.6, 0),
            Point::new(0.0, 0.0, 0.6, 0),
        ];
        let smoothed = smooth_points(&rect, 0.55);
        assert!(
            smoothed.iter().any(|p| (p.x - 100.0).abs() < 0.01 && p.y.abs() < 0.01),
            "Sharp 90-degree corners must not be rounded away"
        );
    }

    #[test]
    fn polylines_intersect_catches_crossing_fast_segments() {
        let target = vec![Point::new(0.0, 50.0, 0.6, 0), Point::new(200.0, 50.0, 0.6, 10)];
        let crossing_scribble = vec![
            Point::new(90.0, 0.0, 0.6, 0),
            Point::new(110.0, 100.0, 0.6, 8),
        ];
        assert!(polylines_intersect_or_near(&crossing_scribble, &target, 4.0));
        let far_stroke = vec![Point::new(0.0, 150.0, 0.6, 0), Point::new(200.0, 150.0, 0.6, 10)];
        assert!(!polylines_intersect_or_near(&crossing_scribble, &far_stroke, 10.0));
    }
}
