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

/// GoodNotes 6 Scribble-to-Erase gesture detector:
/// Requires a dense rapid back-and-forth scratch-out (>= 5 sharp reversals > 145 deg,
/// path length >= 3.8x bounding diagonal) so normal cursive words, letters ('m', 'w', 's'),
/// and loops ('8', spirals) are never misclassified as an erase gesture.
pub fn is_scribble_erase(points: &[Point]) -> bool {
    if points.len() < 12 {
        return false;
    }

    // Subsample segments >= 8px so normal handwriting tremor never counts as reversals
    let mut key_pts = vec![points[0]];
    for &p in &points[1..] {
        if dist(*key_pts.last().unwrap(), p) >= 8.0 {
            key_pts.push(p);
        }
    }
    if key_pts.len() < 8 {
        return false;
    }

    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for p in &key_pts {
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }
    let diag = ((max_x - min_x).powi(2) + (max_y - min_y).powi(2)).sqrt();
    let total_len = path_length(&key_pts);
    if diag < 24.0 || total_len < diag * 3.8 {
        return false;
    }

    let mut reversals = 0usize;
    for win in key_pts.windows(3) {
        let v1x = win[1].x - win[0].x;
        let v1y = win[1].y - win[0].y;
        let v2x = win[2].x - win[1].x;
        let v2y = win[2].y - win[1].y;
        let l1 = (v1x * v1x + v1y * v1y).sqrt();
        let l2 = (v2x * v2x + v2y * v2y).sqrt();
        if l1 > 6.0 && l2 > 6.0 {
            let dot = (v1x * v2x + v1y * v2y) / (l1 * l2);
            // cos(145 deg) ~= -0.82
            if dot < -0.82 {
                reversals += 1;
            }
        }
    }

    if reversals < 5 {
        return false;
    }

    let t0 = key_pts.first().map(|p| p.time_ms).unwrap_or(0);
    let t1 = key_pts.last().map(|p| p.time_ms).unwrap_or(0);
    if t1 > t0 {
        let ms_per_rev = (t1 - t0) as f32 / reversals as f32;
        if ms_per_rev > 450.0 {
            return false;
        }
    }

    true
}

/// Detect clean geometric primitives (Line, Circle, Rectangle, Triangle) from raw freehand ink.
#[cfg(test)]
pub fn recognize_shape(points: &[Point]) -> Option<(ShapeKind, Vec<Point>)> {
    recognize_shape_inner(points, 0.91)
}

/// Generous recognition variant used when the user holds down the stylus at stroke end (Draw & Hold).
pub fn recognize_shape_for_hold(points: &[Point]) -> Option<(ShapeKind, Vec<Point>)> {
    recognize_shape_inner(points, 0.85)
}

fn recognize_shape_inner(points: &[Point], line_straightness: f32) -> Option<(ShapeKind, Vec<Point>)> {
    if points.len() < 8 {
        return None;
    }

    let start = points[0];
    let end = *points.last().unwrap();
    let total_len = path_length(points);
    if total_len < 36.0 {
        return None;
    }
    let direct = dist(start, end);

    // 1. Straight line
    if direct > 32.0 && (direct / total_len) > line_straightness {
        return Some((ShapeKind::Line, generate_shape_points(ShapeKind::Line, start, end)));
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

    if direct <= (diag * 0.32).max(36.0) {
        let cx = (min_x + max_x) * 0.5;
        let cy = (min_y + max_y) * 0.5;
        let radii: Vec<f32> = points
            .iter()
            .map(|p| ((p.x - cx).powi(2) + (p.y - cy).powi(2)).sqrt())
            .collect();
        let mean_r = radii.iter().sum::<f32>() / radii.len() as f32;
        let variance = radii
            .iter()
            .map(|r| (r - mean_r).powi(2))
            .sum::<f32>()
            / radii.len() as f32;
        let rel_std = variance.sqrt() / mean_r.max(1.0);
        let aspect = (width / height).max(height / width);

        // 2. Circle
        if rel_std < 0.22 && aspect < 1.45 && mean_r > 14.0 {
            let steps = 42;
            let snapped = (0..=steps)
                .map(|i| {
                    let a = (i as f32 / steps as f32) * std::f32::consts::TAU;
                    Point::new(cx + a.cos() * mean_r, cy + a.sin() * mean_r, 0.6, start.time_ms)
                })
                .collect();
            return Some((ShapeKind::Circle, snapped));
        }

        // 3. Triangle detection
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
            let is_upright_tri = top_span < width * 0.45 && bot_span > width * 0.65;
            let is_inverted_tri = bot_span < width * 0.45 && top_span > width * 0.65;
            if is_upright_tri || is_inverted_tri {
                return Some((
                    ShapeKind::Triangle,
                    generate_shape_points(
                        ShapeKind::Triangle,
                        Point::new(min_x, min_y, 0.6, start.time_ms),
                        Point::new(max_x, max_y, 0.6, start.time_ms),
                    ),
                ));
            }
        }

        // 4. Rectangle
        let box_perimeter = 2.0 * (width + height);
        let len_ratio = total_len / box_perimeter.max(1.0);
        if (0.78..=1.28).contains(&len_ratio) {
            let mut box_err = 0.0_f32;
            for p in points {
                let d_left = (p.x - min_x).abs();
                let d_right = (max_x - p.x).abs();
                let d_top = (p.y - min_y).abs();
                let d_bottom = (max_y - p.y).abs();
                box_err += d_left.min(d_right).min(d_top).min(d_bottom);
            }
            let mean_box_err = box_err / points.len() as f32;
            if mean_box_err < diag * 0.085 {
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
    }
}
