use eframe::egui::{Align2, FontId, Painter, Pos2, Rect, Stroke};

use crate::model::{PaperPattern, PaperTheme};
use crate::ui::theme::to_color32;

/// Render any of Omninotes' 11 stationery templates sharply in vector space.
pub fn paint_paper_template(
    painter: &Painter,
    page_rect: Rect,
    zoom: f32,
    pattern: PaperPattern,
    theme: PaperTheme,
    is_thumbnail: bool,
) {
    let pal = theme.palette();
    let bg = to_color32(pal.bg);
    let line = to_color32(pal.line);
    let accent = to_color32(pal.accent);
    let label_col = to_color32([
        pal.default_ink[0],
        pal.default_ink[1],
        pal.default_ink[2],
        if is_thumbnail { 110 } else { 150 },
    ]);

    painter.rect_filled(page_rect, 4.0 * zoom.min(1.2), bg);

    let line_w = (1.0 * zoom).clamp(0.5, 1.5);
    let accent_w = (1.5 * zoom).clamp(0.7, 2.2);
    let step_mult = if is_thumbnail { 2.0 } else { 1.0 };

    let to_screen = |lx: f32, ly: f32| -> Pos2 {
        Pos2::new(page_rect.left() + lx * zoom, page_rect.top() + ly * zoom)
    };
    let page_w = page_rect.width() / zoom.max(0.01);
    let page_h = page_rect.height() / zoom.max(0.01);

    match pattern {
        PaperPattern::Blank => {}
        PaperPattern::Ruled => {
            let spacing = 32.0 * step_mult;
            let mut y = 96.0;
            while y < page_h - 24.0 {
                painter.line_segment(
                    [to_screen(0.0, y), to_screen(page_w, y)],
                    Stroke::new(line_w, line),
                );
                y += spacing;
            }
            painter.line_segment(
                [to_screen(82.0, 0.0), to_screen(82.0, page_h)],
                Stroke::new(accent_w, accent.linear_multiply(0.7)),
            );
        }
        PaperPattern::Grid => {
            let spacing = 28.0 * step_mult;
            let mut x = spacing;
            while x < page_w {
                painter.line_segment(
                    [to_screen(x, 0.0), to_screen(x, page_h)],
                    Stroke::new(line_w, line),
                );
                x += spacing;
            }
            let mut y = spacing;
            while y < page_h {
                painter.line_segment(
                    [to_screen(0.0, y), to_screen(page_w, y)],
                    Stroke::new(line_w, line),
                );
                y += spacing;
            }
        }
        PaperPattern::Dotted => {
            let spacing = 28.0 * step_mult;
            let radius = (1.4 * zoom).clamp(0.7, 2.4);
            let mut y = spacing;
            while y < page_h {
                let mut x = spacing;
                while x < page_w {
                    painter.circle_filled(to_screen(x, y), radius, line);
                    x += spacing;
                }
                y += spacing;
            }
        }
        PaperPattern::Cornell => {
            let header_y = 104.0;
            let cue_x = 220.0;
            let summary_y = page_h - 180.0;
            painter.line_segment(
                [to_screen(0.0, header_y), to_screen(page_w, header_y)],
                Stroke::new(accent_w, accent),
            );
            painter.line_segment(
                [to_screen(cue_x, header_y), to_screen(cue_x, summary_y)],
                Stroke::new(accent_w, accent),
            );
            painter.line_segment(
                [to_screen(0.0, summary_y), to_screen(page_w, summary_y)],
                Stroke::new(accent_w, accent),
            );
            let spacing = 30.0 * step_mult;
            let mut y = header_y + spacing;
            while y < summary_y - 10.0 {
                painter.line_segment(
                    [to_screen(cue_x + 12.0, y), to_screen(page_w - 16.0, y)],
                    Stroke::new(line_w, line),
                );
                y += spacing;
            }
            if !is_thumbnail {
                let font = FontId::proportional((12.0 * zoom).clamp(8.0, 18.0));
                painter.text(to_screen(24.0, 28.0), Align2::LEFT_TOP, "TOPIC / TITLE", font.clone(), label_col);
                painter.text(to_screen(24.0, header_y + 12.0), Align2::LEFT_TOP, "CUES & QUESTIONS", font.clone(), label_col);
                painter.text(to_screen(cue_x + 16.0, header_y + 12.0), Align2::LEFT_TOP, "NOTES", font.clone(), label_col);
                painter.text(to_screen(24.0, summary_y + 12.0), Align2::LEFT_TOP, "SUMMARY", font, label_col);
            }
        }
        PaperPattern::Isometric => {
            let spacing = 32.0 * step_mult;
            let radius = (1.3 * zoom).clamp(0.6, 2.2);
            let mut row = 0usize;
            let mut y = spacing;
            while y < page_h {
                let offset = if row % 2 == 1 { spacing * 0.5 } else { 0.0 };
                let mut x = spacing + offset;
                while x < page_w {
                    painter.circle_filled(to_screen(x, y), radius, line);
                    x += spacing;
                }
                y += spacing * 0.866;
                row += 1;
            }
        }
        PaperPattern::Music => {
            let mut staff_top = 80.0;
            while staff_top + 60.0 < page_h {
                for i in 0..5 {
                    let y = staff_top + i as f32 * 10.0;
                    painter.line_segment(
                        [to_screen(44.0, y), to_screen(page_w - 44.0, y)],
                        Stroke::new(line_w, line),
                    );
                }
                staff_top += 96.0 * step_mult;
            }
        }
        PaperPattern::DailyJournal => {
            let top_box = Rect::from_min_max(to_screen(36.0, 96.0), to_screen(page_w * 0.48, 270.0));
            let grat_box = Rect::from_min_max(to_screen(page_w * 0.52, 96.0), to_screen(page_w - 36.0, 270.0));
            painter.rect_stroke(top_box, 8.0 * zoom, Stroke::new(accent_w, accent.linear_multiply(0.6)), eframe::egui::StrokeKind::Inside);
            painter.rect_stroke(grat_box, 8.0 * zoom, Stroke::new(accent_w, accent.linear_multiply(0.6)), eframe::egui::StrokeKind::Inside);
            if !is_thumbnail {
                let font = FontId::proportional((12.0 * zoom).clamp(8.0, 18.0));
                painter.text(to_screen(48.0, 108.0), Align2::LEFT_TOP, "TOP 3 PRIORITIES", font.clone(), label_col);
                painter.text(to_screen(page_w * 0.52 + 12.0, 108.0), Align2::LEFT_TOP, "GRATITUDE & MOOD", font, label_col);
            }
            let spacing = 32.0 * step_mult;
            let mut y = 310.0;
            while y < page_h - 32.0 {
                painter.line_segment(
                    [to_screen(36.0, y), to_screen(page_w - 36.0, y)],
                    Stroke::new(line_w, line),
                );
                y += spacing;
            }
        }
        PaperPattern::MeetingNotes => {
            let meta_y = 148.0;
            let action_y = page_h - 240.0;
            painter.line_segment(
                [to_screen(36.0, meta_y), to_screen(page_w - 36.0, meta_y)],
                Stroke::new(accent_w, accent),
            );
            painter.line_segment(
                [to_screen(36.0, action_y), to_screen(page_w - 36.0, action_y)],
                Stroke::new(accent_w, accent),
            );
            if !is_thumbnail {
                let font = FontId::proportional((12.0 * zoom).clamp(8.0, 18.0));
                painter.text(to_screen(36.0, 32.0), Align2::LEFT_TOP, "MEETING MINUTES  |  DATE & ATTENDEES", font.clone(), label_col);
                painter.text(to_screen(36.0, meta_y + 12.0), Align2::LEFT_TOP, "AGENDA & DISCUSSION", font.clone(), label_col);
                painter.text(to_screen(36.0, action_y + 12.0), Align2::LEFT_TOP, "ACTION ITEMS & OWNERS", font, label_col);
            }
            let spacing = 30.0 * step_mult;
            let mut y = meta_y + 42.0;
            while y < page_h - 28.0 {
                if (y - action_y).abs() > 14.0 {
                    painter.line_segment(
                        [to_screen(36.0, y), to_screen(page_w - 36.0, y)],
                        Stroke::new(line_w, line),
                    );
                }
                y += spacing;
            }
        }
        PaperPattern::LectureNotes => {
            let header_y = 104.0;
            let side_x = 200.0;
            painter.line_segment(
                [to_screen(0.0, header_y), to_screen(page_w, header_y)],
                Stroke::new(accent_w, accent),
            );
            painter.line_segment(
                [to_screen(side_x, header_y), to_screen(side_x, page_h)],
                Stroke::new(accent_w, accent),
            );
            let spacing = 28.0 * step_mult;
            let mut y = header_y + spacing;
            while y < page_h - 24.0 {
                painter.line_segment(
                    [to_screen(side_x + 12.0, y), to_screen(page_w - 16.0, y)],
                    Stroke::new(line_w, line),
                );
                y += spacing;
            }
            if !is_thumbnail {
                let font = FontId::proportional((12.0 * zoom).clamp(8.0, 18.0));
                painter.text(to_screen(24.0, 32.0), Align2::LEFT_TOP, "COURSE / LECTURE TOPIC", font.clone(), label_col);
                painter.text(to_screen(20.0, header_y + 12.0), Align2::LEFT_TOP, "KEY TERMS", font, label_col);
            }
        }
        PaperPattern::CodeSplit => {
            let split_x = page_w * 0.46;
            let code_bg = Rect::from_min_max(to_screen(split_x, 0.0), to_screen(page_w, page_h));
            painter.rect_filled(code_bg, 0.0, to_color32([15, 23, 42, if pal.is_dark { 180 } else { 24 }]));
            painter.line_segment(
                [to_screen(split_x, 0.0), to_screen(split_x, page_h)],
                Stroke::new(accent_w, accent),
            );
            let spacing = 30.0 * step_mult;
            let mut y = 64.0;
            while y < page_h - 24.0 {
                painter.line_segment(
                    [to_screen(18.0, y), to_screen(split_x - 16.0, y)],
                    Stroke::new(line_w, line),
                );
                y += spacing;
            }
            if !is_thumbnail {
                let font = FontId::proportional((11.5 * zoom).clamp(8.0, 17.0));
                painter.text(to_screen(20.0, 22.0), Align2::LEFT_TOP, "ARCHITECTURE & INK", font.clone(), label_col);
                painter.text(to_screen(split_x + 16.0, 22.0), Align2::LEFT_TOP, "CODE & IMPLEMENTATION", font, label_col);
            }
        }
    }
}
