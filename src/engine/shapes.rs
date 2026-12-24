use crate::model::{Point, ShapeKind};

fn dist(a: Point, b: Point) -> f32 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

fn path_length(points: &[Point]) -> f32 {
    points.windows(2).map(|w| dist(w[0], w[1])).sum()
}

fn resample_segment(a: Point, b: Point, steps: usize) -> Vec<Point> {
    let mut out = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        out.push(Point::new(
            a.x + (b.x - a.x) * t,
            a.y + (b.y - a.y) * t,
            0.6,
            a.time_ms,
        ));
    }
    out
}

/// Constrain a shape drag endpoint when `Shift` is held:
/// - `Rectangle`/`Circle`/`Triangle`: equal width and height
/// - `Line`/`Arrow`: snap angle to nearest 15° increment
pub fn constrain_shape_end(kind: ShapeKind, start: Point, end: Point) -> Point {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    match kind {
        ShapeKind::Line | ShapeKind::Arrow => {
            let len = (dx * dx + dy * dy).sqrt();
            if len < 1.0 {
                return end;
            }
            let step = std::f32::consts::PI / 12.0; // 15 deg
            let angle = (dy.atan2(dx) / step).round() * step;
            Point::new(
                start.x + angle.cos() * len,
                start.y + angle.sin() * len,
                end.pressure,
                end.time_ms,
            )
        }
        ShapeKind::Rectangle | ShapeKind::Circle | ShapeKind::Triangle => {
            let d = dx.abs().max(dy.abs());
            let sx = if dx < 0.0 { -1.0 } else { 1.0 };
            let sy = if dy < 0.0 { -1.0 } else { 1.0 };
            Point::new(start.x + sx * d, start.y + sy * d, end.pressure, end.time_ms)
        }
    }
}

pub fn generate_shape_points(kind: ShapeKind, start: Point, end: Point) -> Vec<Point> {
    match kind {
        ShapeKind::Line => resample_segment(start, end, 14),
        ShapeKind::Arrow => {
            let mut pts = resample_segment(start, end, 12);
            let angle = (end.y - start.y).atan2(end.x - start.x);
            let head_len = (dist(start, end) * 0.16).clamp(12.0, 28.0);
            let wing1 = Point::new(
                end.x - head_len * (angle - 0.52).cos(),
                end.y - head_len * (angle - 0.52).sin(),
                0.6,
                end.time_ms,
            );
            let wing2 = Point::new(
                end.x - head_len * (angle + 0.52).cos(),
                end.y - head_len * (angle + 0.52).sin(),
                0.6,
                end.time_ms,
            );
            pts.push(wing1);
            pts.push(end);
            pts.push(wing2);
            pts
        }
        ShapeKind::Rectangle => {
            let min_x = start.x.min(end.x);
            let max_x = start.x.max(end.x);
            let min_y = start.y.min(end.y);
            let max_y = start.y.max(end.y);
            let tl = Point::new(min_x, min_y, 0.6, start.time_ms);
            let tr = Point::new(max_x, min_y, 0.6, start.time_ms);
            let br = Point::new(max_x, max_y, 0.6, start.time_ms);
            let bl = Point::new(min_x, max_y, 0.6, start.time_ms);
            let mut pts = Vec::new();
            pts.extend(resample_segment(tl, tr, 6));
            pts.extend(resample_segment(tr, br, 6));
            pts.extend(resample_segment(br, bl, 6));
            pts.extend(resample_segment(bl, tl, 6));
            pts
        }
        ShapeKind::Circle => {
            let cx = (start.x + end.x) * 0.5;
            let cy = (start.y + end.y) * 0.5;
            let rx = ((end.x - start.x).abs() * 0.5).max(4.0);
            let ry = ((end.y - start.y).abs() * 0.5).max(4.0);
            let steps = 40;
            (0..=steps)
                .map(|i| {
                    let a = (i as f32 / steps as f32) * std::f32::consts::TAU;
                    Point::new(cx + a.cos() * rx, cy + a.sin() * ry, 0.6, start.time_ms)
                })
                .collect()
        }
        ShapeKind::Triangle => {
            let min_x = start.x.min(end.x);
            let max_x = start.x.max(end.x);
            let min_y = start.y.min(end.y);
            let max_y = start.y.max(end.y);
            let top = Point::new((min_x + max_x) * 0.5, min_y, 0.6, start.time_ms);
            let br = Point::new(max_x, max_y, 0.6, start.time_ms);
            let bl = Point::new(min_x, max_y, 0.6, start.time_ms);
            let mut pts = Vec::new();
            pts.extend(resample_segment(top, br, 8));
            pts.extend(resample_segment(br, bl, 8));
            pts.extend(resample_segment(bl, top, 8));
            pts
        }
    }
}

fn count_hysteresis_reversals(vals: &[f32], prominence: f32) -> usize {
    if vals.len() < 3 || prominence <= 1e-3 {
        return 0;
    }
    let mut extrema = 0usize;
    let mut dir: i8 = 0; // +1 increasing, -1 decreasing
    let mut extreme = vals[0];
    for &v in &vals[1..] {
        match dir {
            0 => {
                if v - extreme >= prominence {
                    dir = 1;
                    extreme = v;
                } else if extreme - v >= prominence {
                    dir = -1;
                    extreme = v;
                }
            }
            1 => {
                if v > extreme {
                    extreme = v;
                } else if extreme - v >= prominence {
                    extrema += 1;
                    dir = -1;
                    extreme = v;
                }
            }
            _ => {
                if v < extreme {
                    extreme = v;
                } else if v - extreme >= prominence {
                    extrema += 1;
                    dir = 1;
                    extreme = v;
                }
            }
        }
    }
    extrema
}

/// GoodNotes 6 Scribble-to-Erase gesture detector:
/// Orientation-invariant PCA + hysteresis peak/valley counting so smooth rounded human U-turns
/// at any sampling rate (mouse, stylus, touchpad) reliably trigger erase while normal cursive
/// writing ('m', 'w', 'minimum'), 'Z', 'S', '8', loops, and lines are ignored.
pub fn is_scribble_erase(points: &[Point]) -> bool {
    if points.len() < 10 {
        return false;
    }

    // Subsample only nearly-identical jitter points (< 2px) so smooth U-turns remain intact
    let mut pts = Vec::with_capacity(points.len());
    pts.push(points[0]);
    for &p in &points[1..] {
        if dist(*pts.last().unwrap(), p) >= 2.0 {
            pts.push(p);
        }
    }
    if pts.len() < 8 {
        return false;
    }

    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut mean_x = 0.0_f32;
    let mut mean_y = 0.0_f32;
    for p in &pts {
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
        mean_x += p.x;
        mean_y += p.y;
    }
    let nf = pts.len() as f32;
    mean_x /= nf;
    mean_y /= nf;

    let diag = ((max_x - min_x).powi(2) + (max_y - min_y).powi(2)).sqrt();
    let total_len = path_length(&pts);
    if diag < 22.0 || total_len < diag * 2.5 {
        return false;
    }

    // Principal axis (eigenvector of 2x2 covariance matrix)
    let mut cxx = 0.0_f32;
    let mut cxy = 0.0_f32;
    let mut cyy = 0.0_f32;
    for p in &pts {
        let dx = p.x - mean_x;
        let dy = p.y - mean_y;
        cxx += dx * dx;
        cxy += dx * dy;
        cyy += dy * dy;
    }
    let (ux, uy) = if cxy.abs() <= 1e-6 && (cxx - cyy).abs() <= 1e-6 {
        (1.0_f32, 0.0_f32)
    } else {
        let trace = cxx + cyy;
        let diff = cxx - cyy;
        let disc = (diff * diff + 4.0 * cxy * cxy).sqrt();
        let lambda1 = 0.5 * (trace + disc);
        let ax = lambda1 - cyy;
        let ay = cxy;
        let norm_a = (ax * ax + ay * ay).sqrt();
        if norm_a > 1e-5 {
            (ax / norm_a, ay / norm_a)
        } else {
            let bx = cxy;
            let by = lambda1 - cxx;
            let norm_b = (bx * bx + by * by).sqrt().max(1e-5);
            (bx / norm_b, by / norm_b)
        }
    };
    let vx = -uy;
    let vy = ux;

    let mut u_vals = Vec::with_capacity(pts.len());
    let mut v_vals = Vec::with_capacity(pts.len());
    let mut min_u = f32::INFINITY;
    let mut max_u = f32::NEG_INFINITY;
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    for p in &pts {
        let dx = p.x - mean_x;
        let dy = p.y - mean_y;
        let u = dx * ux + dy * uy;
        let v = dx * vx + dy * vy;
        min_u = min_u.min(u);
        max_u = max_u.max(u);
        min_v = min_v.min(v);
        max_v = max_v.max(v);
        u_vals.push(u);
        v_vals.push(v);
    }

    let span_u = max_u - min_u;
    let span_v = max_v - min_v;
    if span_u < 18.0 {
        return false;
    }

    let prom_u = (span_u * 0.28).max(12.0);
    let rev_u = count_hysteresis_reversals(&u_vals, prom_u);

    let prom_v = (span_v * 0.30).max(12.0);
    let rev_v = count_hysteresis_reversals(&v_vals, prom_v);

    // Either >= 3 back-and-forth reversals along main axis (4+ legs), OR dense >= 6 orthogonal sawtooth turns
    let matched_rev = if rev_u >= 3 {
        rev_u
    } else if rev_v >= 6 && total_len >= diag * 3.6 {
        rev_v
    } else {
        return false;
    };

    let t0 = pts.first().map(|p| p.time_ms).unwrap_or(0);
    let t1 = pts.last().map(|p| p.time_ms).unwrap_or(0);
    if t1 > t0 {
        let ms_per_rev = (t1 - t0) as f32 / matched_rev as f32;
        if ms_per_rev > 900.0 {
            return false;
        }
    }

    true
}

/// Snap endpoints within ~4.5 degrees of horizontal or vertical to exact axis alignment.
pub fn snap_line_axis(start: Point, mut end: Point) -> Point {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let tan_4_5 = 0.0787_f32;
    if dy.abs() < dx.abs() * tan_4_5 {
        end.y = start.y;
    } else if dx.abs() < dy.abs() * tan_4_5 {
        end.x = start.x;
    }
    end
}

/// Uniformly scale a set of points about `center` (used for live post-snap Draw & Hold resize).
pub fn scale_points_about_center(points: &[Point], center: Point, scale: f32) -> Vec<Point> {
    let s = scale.clamp(0.25, 4.0);
    points
        .iter()
        .map(|p| Point {
            x: center.x + (p.x - center.x) * s,
            y: center.y + (p.y - center.y) * s,
            pressure: p.pressure,
            time_ms: p.time_ms,
        })
        .collect()
}

fn perp_dist_to_line(p: Point, a: Point, b: Point) -> f32 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len = (dx * dx + dy * dy).sqrt();
    if len <= 1e-4 {
        return dist(p, a);
    }
    ((dy * p.x - dx * p.y + b.x * a.y - b.y * a.x).abs()) / len
}

fn rdp_simplify(points: &[Point], eps: f32) -> Vec<Point> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let a = points[0];
    let b = *points.last().unwrap();
    let mut max_d = 0.0_f32;
    let mut max_i = 0usize;
    for (i, &p) in points.iter().enumerate().take(points.len() - 1).skip(1) {
        let d = perp_dist_to_line(p, a, b);
        if d > max_d {
            max_d = d;
            max_i = i;
        }
    }
    if max_d > eps {
        let mut left = rdp_simplify(&points[..=max_i], eps);
        let right = rdp_simplify(&points[max_i..], eps);
        left.pop();
        left.extend(right);
        left
    } else {
        vec![a, b]
    }
}

/// Detect clean geometric primitives (Line, Circle/Ellipse, Rectangle, Triangle) from raw freehand ink.
#[cfg(test)]
pub fn recognize_shape(points: &[Point]) -> Option<(ShapeKind, Vec<Point>)> {
    recognize_shape_inner(points, 0.92)
}

/// Generous recognition variant used when the user holds down the stylus at stroke end (Draw & Hold).
pub fn recognize_shape_for_hold(points: &[Point]) -> Option<(ShapeKind, Vec<Point>)> {
    recognize_shape_inner(points, 0.88)
}

fn recognize_shape_inner(points: &[Point], line_straightness: f32) -> Option<(ShapeKind, Vec<Point>)> {
    if points.len() < 8 {
        return None;
    }

    let start = points[0];
    let end = *points.last().unwrap();
    let total_len = path_length(points);
    if total_len < 32.0 {
        return None;
    }
    let direct = dist(start, end);

    // 1. Straight line (with max perpendicular deviation guard + gentle 4.5 deg H/V snap)
    if direct > 28.0 && (direct / total_len) > line_straightness {
        let max_dev = points
            .iter()
            .map(|&p| perp_dist_to_line(p, start, end))
            .fold(0.0_f32, f32::max);
        if max_dev < (direct * 0.09).max(11.0) {
            let snapped_end = snap_line_axis(start, end);
            return Some((
                ShapeKind::Line,
                generate_shape_points(ShapeKind::Line, start, snapped_end),
            ));
        }
    }

    // Bounding box for closed shapes
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for p in points {
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }
    let width = (max_x - min_x).max(1.0);
    let height = (max_y - min_y).max(1.0);
    let diag = (width * width + height * height).sqrt();

    // Tolerance for both slight gap AND slight overshoot at stroke closure
    let head_n = (points.len() / 8).max(2).min(points.len());
    let tail_start = points.len().saturating_sub(head_n);
    let mut min_closure = direct;
    for &a in &points[..head_n] {
        for &b in &points[tail_start..] {
            min_closure = min_closure.min(dist(a, b));
        }
    }

    if min_closure <= (diag * 0.36).max(40.0) {
        let cx = (min_x + max_x) * 0.5;
        let cy = (min_y + max_y) * 0.5;
        let rx = (width * 0.5).max(1.0);
        let ry = (height * 0.5).max(1.0);
        let aspect = (width / height).max(height / width);

        let ellipse_err: f32 = points
            .iter()
            .map(|p| {
                let nx = (p.x - cx) / rx;
                let ny = (p.y - cy) / ry;
                ((nx * nx + ny * ny).sqrt() - 1.0).abs()
            })
            .sum::<f32>()
            / points.len() as f32;

        let mut box_err = 0.0_f32;
        for p in points {
            let d_left = (p.x - min_x).abs();
            let d_right = (max_x - p.x).abs();
            let d_top = (p.y - min_y).abs();
            let d_bottom = (max_y - p.y).abs();
            box_err += d_left.min(d_right).min(d_top).min(d_bottom);
        }
        let mean_box_err = box_err / points.len() as f32;

        // 2. Circle or smooth oval/ellipse
        if ellipse_err < 0.17 && aspect <= 2.3 && rx.min(ry) >= 10.0
            && (ellipse_err < 0.11 || mean_box_err > diag * 0.065)
        {
            let (fit_rx, fit_ry) = if aspect < 1.22 {
                let mean_r = points
                    .iter()
                    .map(|p| ((p.x - cx).powi(2) + (p.y - cy).powi(2)).sqrt())
                    .sum::<f32>()
                    / points.len() as f32;
                (mean_r, mean_r)
            } else {
                (rx, ry)
            };
            let steps = 48;
            let snapped = (0..=steps)
                .map(|i| {
                    let a = (i as f32 / steps as f32) * std::f32::consts::TAU;
                    Point::new(
                        cx + a.cos() * fit_rx,
                        cy + a.sin() * fit_ry,
                        0.6,
                        start.time_ms,
                    )
                })
                .collect();
            return Some((ShapeKind::Circle, snapped));
        }

        // 3. Triangle detection (preserves upright, inverted, or tilted 3-vertex polygon!)
        let top_pts: Vec<f32> = points
            .iter()
            .filter(|p| p.y <= min_y + height * 0.25)
            .map(|p| p.x)
            .collect();
        let bot_pts: Vec<f32> = points
            .iter()
            .filter(|p| p.y >= max_y - height * 0.25)
            .map(|p| p.x)
            .collect();
        if !top_pts.is_empty() && !bot_pts.is_empty() {
            let top_span = top_pts.iter().copied().fold(f32::NEG_INFINITY, f32::max)
                - top_pts.iter().copied().fold(f32::INFINITY, f32::min);
            let bot_span = bot_pts.iter().copied().fold(f32::NEG_INFINITY, f32::max)
                - bot_pts.iter().copied().fold(f32::INFINITY, f32::min);
            let is_upright_tri = top_span < width * 0.45 && bot_span > width * 0.62;
            let is_inverted_tri = bot_span < width * 0.45 && top_span > width * 0.62;
            if is_upright_tri {
                return Some((
                    ShapeKind::Triangle,
                    generate_shape_points(
                        ShapeKind::Triangle,
                        Point::new(min_x, min_y, 0.6, start.time_ms),
                        Point::new(max_x, max_y, 0.6, start.time_ms),
                    ),
                ));
            } else if is_inverted_tri {
                let top_l = Point::new(min_x, min_y, 0.6, start.time_ms);
                let top_r = Point::new(max_x, min_y, 0.6, start.time_ms);
                let apex = Point::new(cx, max_y, 0.6, start.time_ms);
                let mut pts = Vec::new();
                pts.extend(resample_segment(top_l, top_r, 8));
                pts.extend(resample_segment(top_r, apex, 8));
                pts.extend(resample_segment(apex, top_l, 8));
                return Some((ShapeKind::Triangle, pts));
            }
        }

        // General tilted triangle via Ramer-Douglas-Peucker simplification (3 distinct vertices)
        let rdp = rdp_simplify(points, (diag * 0.085).max(8.0));
        if rdp.len() == 4 && dist(rdp[0], rdp[3]) <= (diag * 0.32).max(36.0) {
            let v0 = rdp[0];
            let v1 = rdp[1];
            let v2 = rdp[2];
            let area2 = ((v1.x - v0.x) * (v2.y - v0.y) - (v2.x - v0.x) * (v1.y - v0.y)).abs();
            if area2 > diag * diag * 0.08 {
                let mut pts = Vec::new();
                pts.extend(resample_segment(v0, v1, 8));
                pts.extend(resample_segment(v1, v2, 8));
                pts.extend(resample_segment(v2, v0, 8));
                return Some((ShapeKind::Triangle, pts));
            }
        }

        // 4. Rectangle
        let box_perimeter = 2.0 * (width + height);
        let len_ratio = total_len / box_perimeter.max(1.0);
        if (0.78..=1.35).contains(&len_ratio) && mean_box_err < diag * 0.095 {
            return Some((
                ShapeKind::Rectangle,
                generate_shape_points(
                    ShapeKind::Rectangle,
                    Point::new(min_x, min_y, 0.6, start.time_ms),
                    Point::new(max_x, max_y, 0.6, start.time_ms),
                ),
            ));
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_line_circle_rectangle_triangle() {
        let line: Vec<Point> = (0..16)
            .map(|i| Point::new(10.0 + i as f32 * 10.0, 20.0 + i as f32 * 2.0, 0.5, 0))
            .collect();
        assert_eq!(recognize_shape(&line).map(|(k, _)| k), Some(ShapeKind::Line));

        let circle: Vec<Point> = (0..=40)
            .map(|i| {
                let a = (i as f32 / 40.0) * std::f32::consts::TAU;
                Point::new(200.0 + a.cos() * 60.0, 200.0 + a.sin() * 60.0, 0.5, 0)
            })
            .collect();
        assert_eq!(recognize_shape(&circle).map(|(k, _)| k), Some(ShapeKind::Circle));

        let rect = generate_shape_points(
            ShapeKind::Rectangle,
            Point::new(50.0, 50.0, 0.5, 0),
            Point::new(250.0, 180.0, 0.5, 0),
        );
        assert_eq!(recognize_shape(&rect).map(|(k, _)| k), Some(ShapeKind::Rectangle));

        let tri = generate_shape_points(
            ShapeKind::Triangle,
            Point::new(100.0, 100.0, 0.5, 0),
            Point::new(260.0, 240.0, 0.5, 0),
        );
        assert_eq!(recognize_shape(&tri).map(|(k, _)| k), Some(ShapeKind::Triangle));
    }

    #[test]
    fn scribble_erase_detects_zigzag_and_ignores_normal_strokes() {
        let zigzag: Vec<Point> = (0..12)
            .map(|i| {
                let x = if i % 2 == 0 { 100.0 } else { 180.0 };
                let y = 100.0 + i as f32 * 4.0;
                Point::new(x, y, 0.6, i as u64 * 12)
            })
            .collect();
        assert!(is_scribble_erase(&zigzag));

        let line: Vec<Point> = (0..16)
            .map(|i| Point::new(10.0 + i as f32 * 10.0, 20.0, 0.5, 0))
            .collect();
        assert!(!is_scribble_erase(&line));
    }

    #[test]
    fn ignores_short_or_scribble_strokes() {
        let short = vec![Point::new(0.0, 0.0, 0.5, 0), Point::new(5.0, 5.0, 0.5, 1)];
        assert!(recognize_shape(&short).is_none());

        let scribble: Vec<Point> = (0..25)
            .map(|i| {
                Point::new(
                    (i as f32) * 8.0,
                    100.0 + ((i % 2) as f32 * 45.0) - 20.0,
                    0.5,
                    0,
                )
            })
            .collect();
        assert!(recognize_shape(&scribble).is_none());
    }

    #[test]
    fn scribble_erase_ignores_handwriting_letters_and_loops() {
        // Cursive 'm' / 'w' wave moving forward cleanly (horizontal progression, < 5 sharp >145 deg reversals)
        let letter_m: Vec<Point> = (0..30)
            .map(|i| {
                let x = 20.0 + i as f32 * 4.5;
                let y = 100.0 + ((i as f32 * 0.65).sin()) * 16.0;
                Point::new(x, y, 0.5, i as u64 * 18)
            })
            .collect();
        assert!(!is_scribble_erase(&letter_m), "Cursive 'm' must not trigger scribble erase");

        // Circular loop / figure-8 handwriting
        let loop_8: Vec<Point> = (0..36)
            .map(|i| {
                let t = (i as f32 / 36.0) * std::f32::consts::TAU;
                Point::new(100.0 + t.sin() * 18.0, 100.0 + (t * 2.0).sin() * 14.0, 0.5, i as u64 * 20)
            })
            .collect();
        assert!(!is_scribble_erase(&loop_8), "Figure-8 loop must not trigger scribble erase");

        // Cursive 'minimum' style wave and letter 'Z'
        let cursive_min: Vec<Point> = (0..60)
            .map(|i| {
                let x = 20.0 + i as f32 * 3.0;
                let y = 100.0 + ((i as f32 * 0.5).sin()) * 14.0;
                Point::new(x, y, 0.5, i as u64 * 14)
            })
            .collect();
        assert!(!is_scribble_erase(&cursive_min), "Cursive 'minimum' must not trigger erase");

        let letter_z = vec![
            Point::new(100.0, 100.0, 0.5, 0),
            Point::new(120.0, 100.0, 0.5, 16),
            Point::new(140.0, 100.0, 0.5, 32),
            Point::new(125.0, 120.0, 0.5, 48),
            Point::new(110.0, 135.0, 0.5, 64),
            Point::new(100.0, 145.0, 0.5, 80),
            Point::new(120.0, 145.0, 0.5, 96),
            Point::new(140.0, 145.0, 0.5, 112),
        ];
        assert!(!is_scribble_erase(&letter_z), "Letter 'Z' must not trigger scribble erase");
    }

    #[test]
    fn scribble_erase_handles_smooth_rounded_and_diagonal_human_scribbles() {
        // High-rate smooth cosine horizontal back-and-forth scribble (no sharp corners!)
        let smooth_horiz: Vec<Point> = (0..80)
            .map(|i| {
                let u = (i as f32 / 80.0) * std::f32::consts::TAU * 2.5;
                Point::new(150.0 + u.cos() * 45.0, 120.0 + (i as f32) * 0.35, 0.6, i as u64 * 8)
            })
            .collect();
        assert!(is_scribble_erase(&smooth_horiz), "Smooth rounded 5-leg scribble must erase");

        // Diagonal 45-degree scratch-out rotated from horizontal
        let ang = std::f32::consts::FRAC_PI_4;
        let smooth_diag: Vec<Point> = smooth_horiz
            .iter()
            .map(|p| {
                let dx = p.x - 150.0;
                let dy = p.y - 120.0;
                Point::new(
                    200.0 + dx * ang.cos() - dy * ang.sin(),
                    200.0 + dx * ang.sin() + dy * ang.cos(),
                    p.pressure,
                    p.time_ms,
                )
            })
            .collect();
        assert!(is_scribble_erase(&smooth_diag), "Diagonal smooth scribble must erase");
    }

    #[test]
    fn recognizes_ellipse_inverted_triangle_and_hv_snapped_line() {
        // Elongated oval (1.8x aspect ratio)
        let oval: Vec<Point> = (0..=44)
            .map(|i| {
                let a = (i as f32 / 44.0) * std::f32::consts::TAU;
                Point::new(220.0 + a.cos() * 90.0, 180.0 + a.sin() * 50.0, 0.6, i as u64 * 10)
            })
            .collect();
        assert_eq!(recognize_shape_for_hold(&oval).map(|(k, _)| k), Some(ShapeKind::Circle));

        // Inverted triangle preserves top base (y=100) and bottom apex (y=240)
        let inv_top_l = Point::new(100.0, 100.0, 0.6, 0);
        let inv_top_r = Point::new(260.0, 100.0, 0.6, 0);
        let inv_apex = Point::new(180.0, 240.0, 0.6, 0);
        let mut inv_tri = Vec::new();
        inv_tri.extend(resample_segment(inv_top_l, inv_top_r, 8));
        inv_tri.extend(resample_segment(inv_top_r, inv_apex, 8));
        inv_tri.extend(resample_segment(inv_apex, inv_top_l, 8));
        let (kind, snapped) = recognize_shape_for_hold(&inv_tri).expect("inverted triangle");
        assert_eq!(kind, ShapeKind::Triangle);
        let top_xs: Vec<f32> = snapped.iter().filter(|p| p.y < 110.0).map(|p| p.x).collect();
        assert!(top_xs.iter().copied().fold(f32::NEG_INFINITY, f32::max)
            - top_xs.iter().copied().fold(f32::INFINITY, f32::min) > 100.0);

        // Nearly-horizontal line snaps dead horizontal
        let almost_horiz: Vec<Point> = (0..16)
            .map(|i| Point::new(50.0 + i as f32 * 10.0, 100.0 + i as f32 * 0.2, 0.6, i as u64 * 10))
            .collect();
        let (lkind, lpts) = recognize_shape_for_hold(&almost_horiz).expect("horizontal line");
        assert_eq!(lkind, ShapeKind::Line);
        assert!((lpts.first().unwrap().y - lpts.last().unwrap().y).abs() < 0.01);

        // Center-based scaling preserves closed shape size cleanly
        let scaled = scale_points_about_center(&oval, Point::new(220.0, 180.0, 0.6, 0), 1.5);
        assert!((scaled[0].x - (220.0 + 135.0)).abs() < 0.1);
    }

    #[test]
    fn constrain_shape_end_enforces_square_circle_and_15_deg_angles() {
        let s = Point::new(100.0, 100.0, 0.5, 0);
        let sq = constrain_shape_end(ShapeKind::Rectangle, s, Point::new(160.0, 125.0, 0.5, 1));
        assert!(((sq.x - s.x).abs() - (sq.y - s.y).abs()).abs() < 0.01);
        assert_eq!(sq.x, 160.0);
        assert_eq!(sq.y, 160.0);

        let ci = constrain_shape_end(ShapeKind::Circle, s, Point::new(60.0, 120.0, 0.5, 1));
        assert_eq!(ci.x, 60.0);
        assert_eq!(ci.y, 140.0);

        let ln = constrain_shape_end(ShapeKind::Line, s, Point::new(200.0, 103.0, 0.5, 1));
        assert!((ln.y - 100.0).abs() < 0.05);

        let d45 = constrain_shape_end(ShapeKind::Arrow, s, Point::new(150.0, 146.0, 0.5, 1));
        assert!(((d45.x - s.x) - (d45.y - s.y)).abs() < 0.05);
    }
}
