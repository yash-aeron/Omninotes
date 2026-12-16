use uuid::Uuid;

use crate::engine::ink::BBox;
use crate::model::{Point, Stroke};

pub fn is_point_in_polygon(px: f32, py: f32, polygon: &[Point]) -> bool {
    if polygon.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = polygon.len() - 1;
    for i in 0..polygon.len() {
        let xi = polygon[i].x;
        let yi = polygon[i].y;
        let xj = polygon[j].x;
        let yj = polygon[j].y;

        let denom = yj - yi;
        let intersects = (yi > py) != (yj > py)
            && denom.abs() > 1e-6
            && px < ((xj - xi) * (py - yi)) / denom + xi;
        if intersects {
            inside = !inside;
        }
        j = i;
    }
    inside
}

pub fn select_strokes_in_lasso(strokes: &[Stroke], polygon: &[Point], active_layer_only: Option<&str>) -> Vec<String> {
    if polygon.len() < 3 {
        return Vec::new();
    }
    let mut selected = Vec::new();
    for s in strokes {
        if let Some(layer) = active_layer_only {
            if s.layer_id != layer {
                continue;
            }
        }
        if s.points.is_empty() {
            continue;
        }
        let inside_count = s
            .points
            .iter()
            .filter(|p| is_point_in_polygon(p.x, p.y, polygon))
            .count();
        if (inside_count as f32 / s.points.len() as f32) >= 0.25 {
            selected.push(s.id.clone());
        }
    }
    selected
}

pub fn strokes_bounding_box(strokes: &[&Stroke]) -> Option<BBox> {
    if strokes.is_empty() {
        return None;
    }
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for s in strokes {
        for p in &s.points {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
    }
    if min_x.is_infinite() {
        None
    } else {
        Some(BBox {
            min_x,
            min_y,
            max_x,
            max_y,
        })
    }
}

pub fn translate_strokes(strokes: &mut [Stroke], ids: &[String], dx: f32, dy: f32) {
    for s in strokes.iter_mut() {
        if ids.contains(&s.id) {
            for p in &mut s.points {
                p.x += dx;
                p.y += dy;
            }
        }
    }
}

pub fn recolor_strokes(strokes: &mut [Stroke], ids: &[String], color: [u8; 4]) {
    for s in strokes.iter_mut() {
        if ids.contains(&s.id) {
            s.style.color = color;
        }
    }
}

pub fn duplicate_strokes(strokes: &[Stroke], ids: &[String], offset_x: f32, offset_y: f32) -> Vec<Stroke> {
    strokes
        .iter()
        .filter(|s| ids.contains(&s.id))
        .map(|s| {
            let mut copy = s.clone();
            copy.id = Uuid::new_v4().to_string();
            copy.created_at = chrono::Utc::now().timestamp_millis();
            for p in &mut copy.points {
                p.x += offset_x;
                p.y += offset_y;
            }
            copy
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::StrokeStyle;

    #[test]
    fn lasso_selects_and_transforms_strokes() {
        let mut strokes = vec![
            Stroke::new(
                "layer-2",
                vec![Point::new(50.0, 50.0, 0.5, 0), Point::new(80.0, 80.0, 0.5, 1)],
                StrokeStyle::default(),
            ),
            Stroke::new(
                "layer-2",
                vec![Point::new(400.0, 400.0, 0.5, 0), Point::new(440.0, 440.0, 0.5, 1)],
                StrokeStyle::default(),
            ),
        ];
        let poly = vec![
            Point::new(20.0, 20.0, 0.5, 0),
            Point::new(120.0, 20.0, 0.5, 0),
            Point::new(120.0, 120.0, 0.5, 0),
            Point::new(20.0, 120.0, 0.5, 0),
        ];
        let selected = select_strokes_in_lasso(&strokes, &poly, None);
        assert_eq!(selected, vec![strokes[0].id.clone()]);

        translate_strokes(&mut strokes, &selected, 15.0, -10.0);
        assert_eq!(strokes[0].points[0].x, 65.0);
        assert_eq!(strokes[0].points[0].y, 40.0);

        recolor_strokes(&mut strokes, &selected, [220, 38, 38, 255]);
        assert_eq!(strokes[0].style.color, [220, 38, 38, 255]);

        let dupes = duplicate_strokes(&strokes, &selected, 20.0, 20.0);
        assert_eq!(dupes.len(), 1);
        assert_ne!(dupes[0].id, strokes[0].id);
        assert_eq!(dupes[0].points[0].x, 85.0);
    }
}
