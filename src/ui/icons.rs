use eframe::egui::{self, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolIcon {
    Home,
    Sidebar,
    Search,
    Sparkles,
    PdfImport,
    Lasso,
    Pen,
    Highlighter,
    Eraser,
    Text,
    Image,
    Shapes,
    Tape,
    Laser,
    Hand,
    AddPage,
    Undo,
    Redo,
    CheckCircle,
    Grid,
    List,
    Bookmark,
    ColorWheel,
    Settings,
}

/// Draw crisp procedural vector glyphs so UI icons never suffer missing-glyph font boxes.
pub fn draw_tool_icon(painter: &Painter, center: Pos2, icon: ToolIcon, color: Color32) {
    let s = Stroke::new(1.55_f32, color);
    let thin = Stroke::new(1.25_f32, color);

    match icon {
        ToolIcon::Home => {
            let pts = [
                Pos2::new(center.x - 6.0, center.y - 0.5),
                Pos2::new(center.x, center.y - 6.0),
                Pos2::new(center.x + 6.0, center.y - 0.5),
            ];
            painter.add(Shape::line(pts.to_vec(), s));
            let body = [
                Pos2::new(center.x - 4.5, center.y - 1.0),
                Pos2::new(center.x - 4.5, center.y + 5.5),
                Pos2::new(center.x + 4.5, center.y + 5.5),
                Pos2::new(center.x + 4.5, center.y - 1.0),
            ];
            painter.add(Shape::line(body.to_vec(), s));
        }
        ToolIcon::Sidebar => {
            let r = Rect::from_center_size(center, Vec2::new(14.0, 11.5));
            painter.rect_stroke(r, CornerRadius::same(2), s, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(r.left() + 4.5, r.top()), Pos2::new(r.left() + 4.5, r.bottom())],
                thin,
            );
        }
        ToolIcon::Search => {
            let c = Pos2::new(center.x - 1.2, center.y - 1.2);
            painter.circle_stroke(c, 4.4, s);
            painter.line_segment(
                [Pos2::new(center.x + 2.0, center.y + 2.0), Pos2::new(center.x + 5.8, center.y + 5.8)],
                Stroke::new(1.7_f32, color),
            );
        }
        ToolIcon::Sparkles => {
            let r = 6.2;
            let m = 1.9;
            let pts = vec![
                Pos2::new(center.x, center.y - r),
                Pos2::new(center.x + m, center.y - m),
                Pos2::new(center.x + r, center.y),
                Pos2::new(center.x + m, center.y + m),
                Pos2::new(center.x, center.y + r),
                Pos2::new(center.x - m, center.y + m),
                Pos2::new(center.x - r, center.y),
                Pos2::new(center.x - m, center.y - m),
            ];
            painter.add(Shape::closed_line(pts, thin));
            painter.circle_filled(Pos2::new(center.x + 5.2, center.y - 5.2), 1.4, color);
        }
        ToolIcon::PdfImport => {
            let r = Rect::from_center_size(center, Vec2::new(11.5, 13.5));
            painter.rect_stroke(r, CornerRadius::same(2), s, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(center.x, center.y - 2.5), Pos2::new(center.x, center.y + 3.5)],
                s,
            );
            painter.line_segment(
                [Pos2::new(center.x - 2.6, center.y + 0.8), Pos2::new(center.x, center.y + 3.6)],
                thin,
            );
            painter.line_segment(
                [Pos2::new(center.x + 2.6, center.y + 0.8), Pos2::new(center.x, center.y + 3.6)],
                thin,
            );
        }
        ToolIcon::Lasso => {
            // Dashed freeform lasso loop (distinct from magnifying glass Search icon)
            let loop_pts = [
                Pos2::new(center.x - 5.5, center.y - 1.5),
                Pos2::new(center.x - 3.5, center.y - 5.2),
                Pos2::new(center.x + 1.5, center.y - 5.8),
                Pos2::new(center.x + 5.8, center.y - 2.8),
                Pos2::new(center.x + 5.2, center.y + 2.2),
                Pos2::new(center.x + 0.8, center.y + 5.2),
                Pos2::new(center.x - 4.2, center.y + 3.8),
                Pos2::new(center.x - 5.5, center.y - 1.5),
            ];
            for (i, w) in loop_pts.windows(2).enumerate() {
                if i % 2 == 0 {
                    painter.line_segment([w[0], w[1]], s);
                }
            }
            painter.circle_filled(Pos2::new(center.x + 4.8, center.y + 4.5), 1.8, color);
        }
        ToolIcon::Pen => {
            let tip = Pos2::new(center.x - 5.5, center.y + 5.5);
            let top = Pos2::new(center.x + 5.5, center.y - 5.5);
            let p1 = Pos2::new(center.x - 1.0, center.y - 2.0);
            let p2 = Pos2::new(center.x + 2.0, center.y + 1.0);
            painter.line_segment([tip, p1], s);
            painter.line_segment([tip, p2], s);
            painter.line_segment([p1, top], s);
            painter.line_segment([p2, top], s);
            painter.line_segment(
                [Pos2::new(center.x + 2.5, center.y - 5.0), Pos2::new(center.x + 5.0, center.y - 2.5)],
                thin,
            );
        }
        ToolIcon::Highlighter => {
            let body = [
                Pos2::new(center.x - 2.0, center.y + 3.0),
                Pos2::new(center.x + 4.5, center.y - 3.5),
                Pos2::new(center.x + 1.5, center.y - 6.5),
                Pos2::new(center.x - 5.0, center.y + 0.0),
            ];
            painter.add(Shape::closed_line(body.to_vec(), s));
            painter.line_segment(
                [Pos2::new(center.x - 6.0, center.y + 6.0), Pos2::new(center.x + 5.5, center.y + 6.0)],
                Stroke::new(2.2_f32, color),
            );
        }
        ToolIcon::Eraser => {
            let pts = [
                Pos2::new(center.x - 5.8, center.y + 2.2),
                Pos2::new(center.x + 1.0, center.y - 4.5),
                Pos2::new(center.x + 5.8, center.y + 0.4),
                Pos2::new(center.x - 1.0, center.y + 5.8),
            ];
            painter.add(Shape::closed_line(pts.to_vec(), s));
            painter.line_segment(
                [Pos2::new(center.x - 2.2, center.y + 5.8), Pos2::new(center.x + 6.0, center.y + 5.8)],
                thin,
            );
        }
        ToolIcon::Text => {
            let r = Rect::from_center_size(center, Vec2::splat(13.0));
            painter.rect_stroke(r, CornerRadius::same(2), thin, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(center.x - 3.6, center.y - 3.2), Pos2::new(center.x + 3.6, center.y - 3.2)],
                s,
            );
            painter.line_segment(
                [Pos2::new(center.x, center.y - 3.2), Pos2::new(center.x, center.y + 3.8)],
                s,
            );
        }
        ToolIcon::Image => {
            let r = Rect::from_center_size(center, Vec2::new(13.5, 11.0));
            painter.rect_stroke(r, CornerRadius::same(2), s, egui::StrokeKind::Inside);
            painter.circle_filled(Pos2::new(center.x - 3.2, center.y - 2.2), 1.4, color);
            let mtn = [
                Pos2::new(r.left() + 2.0, r.bottom() - 2.0),
                Pos2::new(center.x - 0.5, center.y + 0.5),
                Pos2::new(center.x + 1.5, center.y + 2.5),
                Pos2::new(center.x + 3.5, center.y - 0.2),
                Pos2::new(r.right() - 2.0, r.bottom() - 2.0),
            ];
            painter.add(Shape::line(mtn.to_vec(), thin));
        }
        ToolIcon::Shapes => {
            let c = Pos2::new(center.x - 2.6, center.y - 2.2);
            painter.circle_stroke(c, 3.6, thin);
            let r = Rect::from_min_size(center + Vec2::new(-0.5, -0.5), Vec2::splat(6.5));
            painter.rect_stroke(r, CornerRadius::same(1), s, egui::StrokeKind::Inside);
        }
        ToolIcon::Tape => {
            let r1 = Rect::from_center_size(center + Vec2::new(-1.5, 1.2), Vec2::new(9.5, 9.5));
            let r2 = Rect::from_center_size(center + Vec2::new(2.0, -1.6), Vec2::new(9.5, 9.5));
            painter.rect_stroke(r1, CornerRadius::same(2), thin, egui::StrokeKind::Inside);
            painter.rect_stroke(r2, CornerRadius::same(2), s, egui::StrokeKind::Inside);
        }
        ToolIcon::Laser => {
            let p0 = Pos2::new(center.x - 5.5, center.y + 5.5);
            let p1 = Pos2::new(center.x + 2.0, center.y - 2.0);
            painter.line_segment([p0, p1], Stroke::new(1.9_f32, color));
            painter.circle_stroke(Pos2::new(center.x + 4.2, center.y - 4.2), 2.8, thin);
            painter.circle_filled(Pos2::new(center.x + 4.2, center.y - 4.2), 1.3, color);
        }
        ToolIcon::Hand => {
            // Four-way pan arrows with distinct arrowheads (not a plain '+')
            let arm = 6.2_f32;
            painter.line_segment(
                [Pos2::new(center.x - arm, center.y), Pos2::new(center.x + arm, center.y)],
                thin,
            );
            painter.line_segment(
                [Pos2::new(center.x, center.y - arm), Pos2::new(center.x, center.y + arm)],
                thin,
            );
            for (dx, dy) in [(0.0_f32, -arm), (0.0, arm), (-arm, 0.0), (arm, 0.0)] {
                let tip = Pos2::new(center.x + dx, center.y + dy);
                if dx == 0.0 {
                    let sy = -dy.signum() * 2.2;
                    painter.line_segment([tip, tip + Vec2::new(-2.0, sy)], thin);
                    painter.line_segment([tip, tip + Vec2::new(2.0, sy)], thin);
                } else {
                    let sx = -dx.signum() * 2.2;
                    painter.line_segment([tip, tip + Vec2::new(sx, -2.0)], thin);
                    painter.line_segment([tip, tip + Vec2::new(sx, 2.0)], thin);
                }
            }
        }
        ToolIcon::AddPage => {
            let r = Rect::from_center_size(center, Vec2::new(11.5, 13.5));
            painter.rect_stroke(r, CornerRadius::same(2), s, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(center.x - 3.0, center.y), Pos2::new(center.x + 3.0, center.y)],
                thin,
            );
            painter.line_segment(
                [Pos2::new(center.x, center.y - 3.0), Pos2::new(center.x, center.y + 3.0)],
                thin,
            );
        }
        ToolIcon::Undo => {
            let arc = [
                Pos2::new(center.x - 5.2, center.y - 1.5),
                Pos2::new(center.x + 1.5, center.y - 1.5),
                Pos2::new(center.x + 5.0, center.y + 1.2),
                Pos2::new(center.x + 2.5, center.y + 4.8),
                Pos2::new(center.x - 2.0, center.y + 4.8),
            ];
            painter.add(Shape::line(arc.to_vec(), s));
            painter.line_segment(
                [Pos2::new(center.x - 2.4, center.y - 4.2), Pos2::new(center.x - 5.4, center.y - 1.5)],
                thin,
            );
            painter.line_segment(
                [Pos2::new(center.x - 2.4, center.y + 1.2), Pos2::new(center.x - 5.4, center.y - 1.5)],
                thin,
            );
        }
        ToolIcon::Redo => {
            let arc = [
                Pos2::new(center.x + 5.2, center.y - 1.5),
                Pos2::new(center.x - 1.5, center.y - 1.5),
                Pos2::new(center.x - 5.0, center.y + 1.2),
                Pos2::new(center.x - 2.5, center.y + 4.8),
                Pos2::new(center.x + 2.0, center.y + 4.8),
            ];
            painter.add(Shape::line(arc.to_vec(), s));
            painter.line_segment(
                [Pos2::new(center.x + 2.4, center.y - 4.2), Pos2::new(center.x + 5.4, center.y - 1.5)],
                thin,
            );
            painter.line_segment(
                [Pos2::new(center.x + 2.4, center.y + 1.2), Pos2::new(center.x + 5.4, center.y - 1.5)],
                thin,
            );
        }
        ToolIcon::CheckCircle => {
            painter.circle_stroke(center, 6.2, thin);
            let chk = [
                Pos2::new(center.x - 2.8, center.y + 0.2),
                Pos2::new(center.x - 0.6, center.y + 2.6),
                Pos2::new(center.x + 3.2, center.y - 2.2),
            ];
            painter.add(Shape::line(chk.to_vec(), s));
        }
        ToolIcon::Grid => {
            for (dx, dy) in [(-3.0_f32, -3.0_f32), (3.0, -3.0), (-3.0, 3.0), (3.0, 3.0)] {
                let r = Rect::from_center_size(center + Vec2::new(dx, dy), Vec2::splat(4.0));
                painter.rect_stroke(r, CornerRadius::same(1), thin, egui::StrokeKind::Inside);
            }
        }
        ToolIcon::List => {
            for dy in [-3.5_f32, 0.0, 3.5] {
                painter.circle_filled(Pos2::new(center.x - 4.5, center.y + dy), 1.1, color);
                painter.line_segment(
                    [Pos2::new(center.x - 1.5, center.y + dy), Pos2::new(center.x + 5.5, center.y + dy)],
                    thin,
                );
            }
        }
        ToolIcon::Bookmark => {
            let pts = [
                Pos2::new(center.x - 4.0, center.y + 5.5),
                Pos2::new(center.x - 4.0, center.y - 5.5),
                Pos2::new(center.x + 4.0, center.y - 5.5),
                Pos2::new(center.x + 4.0, center.y + 5.5),
                Pos2::new(center.x, center.y + 2.2),
            ];
            painter.add(Shape::closed_line(pts.to_vec(), s));
        }
        ToolIcon::ColorWheel => {
            let hues = [
                Color32::from_rgb(209, 77, 65),
                Color32::from_rgb(218, 112, 44),
                Color32::from_rgb(208, 162, 21),
                Color32::from_rgb(135, 154, 57),
                Color32::from_rgb(67, 133, 190),
                Color32::from_rgb(139, 126, 200),
            ];
            let r_outer = 6.5_f32;
            for (i, &c) in hues.iter().enumerate() {
                let a0 = (i as f32 / hues.len() as f32) * std::f32::consts::TAU;
                let a1 = ((i + 1) as f32 / hues.len() as f32) * std::f32::consts::TAU;
                let p0 = Pos2::new(center.x + a0.cos() * r_outer, center.y + a0.sin() * r_outer);
                let p1 = Pos2::new(center.x + a1.cos() * r_outer, center.y + a1.sin() * r_outer);
                painter.line_segment([p0, p1], Stroke::new(3.2_f32, c));
            }
            painter.circle_filled(center, 2.2, color);
        }
        ToolIcon::Settings => {
            painter.circle_stroke(center, 3.0, s);
            for i in 0..6 {
                let a = (i as f32 / 6.0) * std::f32::consts::TAU;
                let p0 = Pos2::new(center.x + a.cos() * 4.2, center.y + a.sin() * 4.2);
                let p1 = Pos2::new(center.x + a.cos() * 6.2, center.y + a.sin() * 6.2);
                painter.line_segment([p0, p1], Stroke::new(1.8_f32, color));
            }
        }
    }
}
