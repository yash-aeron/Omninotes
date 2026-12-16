use eframe::egui::{self, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolIcon {
    Pen,
    Highlighter,
    Eraser,
    Lasso,
    Insert,
    Study,
    Hand,
    Sparkles,
}

/// Draw crisp procedural vector glyphs so UI icons never suffer missing-glyph font boxes.
pub fn draw_tool_icon(painter: &Painter, center: Pos2, icon: ToolIcon, color: Color32) {
    let s = Stroke::new(1.6_f32, color);
    let thin = Stroke::new(1.25_f32, color);

    match icon {
        ToolIcon::Pen => {
            // Diagonal fountain nib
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
            // Chisel tip marker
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
                Pos2::new(center.x - 6.0, center.y + 2.5),
                Pos2::new(center.x + 1.0, center.y - 4.5),
                Pos2::new(center.x + 6.0, center.y + 0.5),
                Pos2::new(center.x - 1.0, center.y + 6.0),
            ];
            painter.add(Shape::closed_line(pts.to_vec(), s));
            painter.line_segment(
                [Pos2::new(center.x - 2.5, center.y + 6.0), Pos2::new(center.x + 6.0, center.y + 6.0)],
                thin,
            );
        }
        ToolIcon::Lasso => {
            // Dashed-style loop + tail
            painter.circle_stroke(
                Pos2::new(center.x, center.y - 1.0),
                5.2,
                s,
            );
            painter.circle_filled(Pos2::new(center.x + 4.2, center.y + 4.2), 2.0, color);
        }
        ToolIcon::Insert => {
            // Square + plus
            let r = Rect::from_center_size(center, Vec2::splat(13.0));
            painter.rect_stroke(r, CornerRadius::same(3), thin, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(center.x - 3.5, center.y), Pos2::new(center.x + 3.5, center.y)],
                s,
            );
            painter.line_segment(
                [Pos2::new(center.x, center.y - 3.5), Pos2::new(center.x, center.y + 3.5)],
                s,
            );
        }
        ToolIcon::Study => {
            // Open book / flashcard layers
            let r1 = Rect::from_center_size(center + Vec2::new(-1.5, 1.5), Vec2::new(9.5, 11.0));
            let r2 = Rect::from_center_size(center + Vec2::new(2.0, -1.5), Vec2::new(9.5, 11.0));
            painter.rect_stroke(r1, CornerRadius::same(2), thin, egui::StrokeKind::Inside);
            painter.rect_stroke(r2, CornerRadius::same(2), s, egui::StrokeKind::Inside);
        }
        ToolIcon::Hand => {
            // Four-way pan crosshair
            painter.line_segment(
                [Pos2::new(center.x - 6.0, center.y), Pos2::new(center.x + 6.0, center.y)],
                s,
            );
            painter.line_segment(
                [Pos2::new(center.x, center.y - 6.0), Pos2::new(center.x, center.y + 6.0)],
                s,
            );
            painter.circle_filled(center, 2.0, color);
        }
        ToolIcon::Sparkles => {
            // 4-point AI star + tiny accent dot
            let r = 6.5;
            let m = 2.0;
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
            painter.add(Shape::closed_line(pts, s));
            painter.circle_filled(Pos2::new(center.x + 5.2, center.y - 5.2), 1.4, color);
        }
    }
}
