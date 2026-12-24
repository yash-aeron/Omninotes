use std::collections::{HashMap, HashSet};

use eframe::egui::{
    self, Color32, CornerRadius, Margin, Pos2, Rect, RichText, Sense, Shape, Stroke, TextureHandle,
    Vec2,
};

use crate::engine::ink::{build_stroke_ribbon, ribbon_to_egui_mesh, stroke_color_with_opacity};
use crate::engine::pdf_render::PdfRenderWorker;
use crate::model::{Page, PageGroup, PdfOutlineEntry};
use crate::ui::icons::{paint_tool_icon, ToolIcon};
use crate::ui::templates::paint_paper_template;
use crate::ui::theme::{to_color32, ACCENT, DANGER, WARN};

pub const GROUP_SWATCHES: [[u8; 4]; 6] = [
    [32, 94, 166, 255],  // Blue
    [188, 82, 21, 255],  // Terracotta
    [102, 128, 11, 255], // Olive
    [94, 64, 157, 255],  // Plum
    [36, 131, 123, 255], // Cyan
    [175, 48, 41, 255],  // Crimson
];

pub struct PagesPanelState {
    pub grid_view: bool,
    pub pinned_only: bool,
    pub select_mode: bool,
    pub selected_page_ids: HashSet<String>,
    pub new_tag_buf: String,
    pub jump_page_buf: String,
    pub creating_group: bool,
    pub new_group_name: String,
    pub new_group_color: [u8; 4],
    pub renaming_group_id: Option<String>,
    pub rename_group_buf: String,
    pub dragging_page_idx: Option<usize>,
}

impl Default for PagesPanelState {
    fn default() -> Self {
        Self {
            grid_view: true,
            pinned_only: false,
            select_mode: false,
            selected_page_ids: HashSet::new(),
            new_tag_buf: String::new(),
            jump_page_buf: String::new(),
            creating_group: false,
            new_group_name: String::new(),
            new_group_color: GROUP_SWATCHES[0],
            renaming_group_id: None,
            rename_group_buf: String::new(),
            dragging_page_idx: None,
        }
    }
}

pub enum PagesPanelAction {
    None,
    SelectPage(usize),
    DuplicatePage(usize),
    MoveUp(usize),
    MoveDown(usize),
    MovePage { from: usize, to: usize },
    TogglePin(usize),
    DeletePage(usize),
    DeleteSelectedPages(Vec<usize>),
    AddTagToPage(usize, String),
    RemoveTagFromPage(usize, String),
    ExportSelectedPdf(Vec<usize>),
    GroupSelectedPages {
        indices: Vec<usize>,
        name: String,
        color: [u8; 4],
    },
    GroupAllPdfPages,
    ToggleGroupCollapse(String),
    RenameGroup(String, String),
    UngroupPages(String),
    DeleteGroupPages(String),
    ExportGroupPdf(String),
    AssignPageGroup(usize, Option<String>),
    OpenAddPageModal,
    ImportPdf,
}

enum DisplayRow {
    GroupHeader {
        group_id: String,
        count: usize,
    },
    GridPair(usize, Option<usize>, Option<[u8; 4]>),
    ListItem(usize, Option<[u8; 4]>),
}

// Fixed virtual-row heights: the actual card content (thumb height + card
// chrome) varies with the page aspect ratio, so each row is explicitly
// allocated to its computed height to keep the scroll geometry stable.
const GROUP_HEADER_ROW_H: f32 = 44.0;
const LIST_ROW_H: f32 = 72.0;
// Measured card-frame chrome (margins, page-number row, spacing) with slack.
const GRID_CARD_CHROME_ROW_H: f32 = 56.0;

fn page_thumb_height(page: &Page, compact_indent: bool) -> f32 {
    let thumb_w = if compact_indent { 79.0_f32 } else { 84.0_f32 };
    let aspect = (page.height / page.width.max(1.0)).clamp(0.7, 1.32);
    (thumb_w * aspect).round()
}

fn grid_pair_thumb_height(pages: &[Page], idx_a: usize, idx_b: Option<usize>, compact_indent: bool) -> f32 {
    [Some(idx_a), idx_b]
        .into_iter()
        .flatten()
        .filter_map(|idx| pages.get(idx))
        .map(|p| page_thumb_height(p, compact_indent))
        .fold(0.0_f32, f32::max)
}

fn grid_pair_row_height(
    pages: &[Page],
    idx_a: usize,
    idx_b: Option<usize>,
    has_group_color: bool,
) -> f32 {
    grid_pair_thumb_height(pages, idx_a, idx_b, has_group_color) + GRID_CARD_CHROME_ROW_H
}

fn mini_icon_btn(
    ui: &mut egui::Ui,
    icon: ToolIcon,
    active: bool,
    size: Vec2,
    tip: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if active {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(188, 82, 21, 34),
        );
    } else if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(150, 145, 135, 32),
        );
    }
    let icon_rect = Rect::from_center_size(
        rect.center(),
        Vec2::splat((size.x.min(size.y) - 6.0).clamp(14.0, 20.0)),
    );
    paint_tool_icon(ui, icon_rect, icon, if active { 1.0 } else { 0.92 });
    resp.on_hover_text(tip)
}

#[allow(clippy::too_many_arguments)]
pub fn show_pages_panel(
    ctx: &egui::Context,
    drawer_width: f32,
    pages: &[Page],
    page_groups: &[PageGroup],
    pdf_outline: &[PdfOutlineEntry],
    active_index: usize,
    pdf_thumbs: &HashMap<(String, usize), TextureHandle>,
    pdf_renderer: &mut PdfRenderWorker,
    state: &mut PagesPanelState,
) -> PagesPanelAction {
    if drawer_width < 8.0 {
        return PagesPanelAction::None;
    }

    let mut action = PagesPanelAction::None;

    egui::SidePanel::left("goodnotes_pages_panel")
        .resizable(false)
        .exact_width(drawer_width)
        .frame(
            egui::Frame::new()
                .fill(ctx.style().visuals.panel_fill)
                .stroke(ctx.style().visuals.widgets.noninteractive.bg_stroke)
                .inner_margin(Margin::same(10)),
        )
        .show(ctx, |ui| {
            ui.set_max_width((drawer_width - 20.0).max(1.0));

            // Clean Goodnotes-style top bar: Select | [Grid | List | Bookmarks] | + PDF
            ui.horizontal(|ui| {
                if mini_icon_btn(
                    ui,
                    ToolIcon::CheckCircle,
                    state.select_mode,
                    Vec2::new(26.0, 26.0),
                    "Select pages to Group, Export PDF, or Delete",
                )
                .clicked()
                {
                    state.select_mode = !state.select_mode;
                    if !state.select_mode {
                        state.selected_page_ids.clear();
                        state.creating_group = false;
                    }
                }

                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(3, 2))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if mini_icon_btn(
                                ui,
                                ToolIcon::Grid,
                                state.grid_view && !state.pinned_only,
                                Vec2::new(26.0, 22.0),
                                "Thumbnail Grid View",
                            )
                            .clicked()
                            {
                                state.grid_view = true;
                                state.pinned_only = false;
                            }
                            if mini_icon_btn(
                                ui,
                                ToolIcon::List,
                                !state.grid_view && !state.pinned_only,
                                Vec2::new(26.0, 22.0),
                                "Page List View",
                            )
                            .clicked()
                            {
                                state.grid_view = false;
                                state.pinned_only = false;
                            }
                            if mini_icon_btn(
                                ui,
                                ToolIcon::Bookmark,
                                state.pinned_only,
                                Vec2::new(26.0, 22.0),
                                "Bookmarked Pages Only",
                            )
                            .clicked()
                            {
                                state.pinned_only = !state.pinned_only;
                            }
                        });
                    });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if mini_icon_btn(
                        ui,
                        ToolIcon::PdfImport,
                        false,
                        Vec2::new(24.0, 24.0),
                        "Import PDF into this notebook",
                    )
                    .clicked()
                    {
                        action = PagesPanelAction::ImportPdf;
                    }
                    if mini_icon_btn(
                        ui,
                        ToolIcon::AddPage,
                        false,
                        Vec2::new(24.0, 24.0),
                        "Add Page (Ctrl+Shift+N)",
                    )
                    .clicked()
                    {
                        action = PagesPanelAction::OpenAddPageModal;
                    }
                });
            });

            // Quick jump + 1-click "Group PDF Book" helper when ungrouped PDF pages exist
            let has_ungrouped_pdf = pages
                .iter()
                .any(|p| p.pdf_backing.is_some() && p.group_id.is_none());
            if pages.len() > 8 || has_ungrouped_pdf {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if pages.len() > 8 {
                        let enter = ui
                            .add(
                                egui::TextEdit::singleline(&mut state.jump_page_buf)
                                    .hint_text(format!("Go to 1..{}", pages.len()))
                                    .desired_width(82.0),
                            )
                            .lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if (enter || ui.small_button("Go").clicked())
                            && !state.jump_page_buf.trim().is_empty()
                        {
                            if let Ok(num) = state.jump_page_buf.trim().parse::<usize>() {
                                if num >= 1 && num <= pages.len() {
                                    action = PagesPanelAction::SelectPage(num - 1);
                                }
                            }
                            state.jump_page_buf.clear();
                        }
                    }
                    if has_ungrouped_pdf
                        && ui
                            .small_button("Group Book")
                            .on_hover_text("Bundle all imported PDF book pages into a collapsible group")
                            .clicked()
                    {
                        action = PagesPanelAction::GroupAllPdfPages;
                    }
                });
            }

            // Multi-select batch action bar: Group | Export PDF | Delete
            if state.select_mode {
                let chosen: Vec<usize> = pages
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| state.selected_page_ids.contains(&p.id))
                    .map(|(i, _)| i)
                    .collect();
                let sel_count = chosen.len();
                let can_delete_selected =
                    sel_count > 0 && pages.len().saturating_sub(sel_count) >= 1;

                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .stroke(Stroke::new(1.0_f32, ACCENT))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(6, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{sel_count} sel")).size(11.0).strong());
                            if ui.small_button("All").clicked() {
                                state.selected_page_ids =
                                    pages.iter().map(|p| p.id.clone()).collect();
                            }
                            if ui.small_button("None").clicked() {
                                state.selected_page_ids.clear();
                            }
                        });
                        ui.add_space(3.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(sel_count > 0, egui::Button::new("Group"))
                                .on_hover_text("Group selected pages into a collapsible folder tab")
                                .clicked()
                            {
                                state.creating_group = !state.creating_group;
                                if state.new_group_name.trim().is_empty() {
                                    state.new_group_name =
                                        format!("Group {}", page_groups.len() + 1);
                                }
                            }
                            if ui
                                .add_enabled(
                                    sel_count > 0,
                                    egui::Button::new(
                                        RichText::new("Export PDF")
                                            .size(11.0)
                                            .color(Color32::WHITE),
                                    )
                                    .fill(ACCENT),
                                )
                                .clicked()
                            {
                                action = PagesPanelAction::ExportSelectedPdf(chosen.clone());
                            }
                            if ui
                                .add_enabled(
                                    can_delete_selected,
                                    egui::Button::new(
                                        RichText::new("Delete").size(11.0).color(DANGER),
                                    ),
                                )
                                .on_hover_text("Delete selected pages (keeps at least 1 page)")
                                .clicked()
                            {
                                action = PagesPanelAction::DeleteSelectedPages(chosen.clone());
                                state.selected_page_ids.clear();
                            }
                        });

                        if state.creating_group && sel_count > 0 {
                            ui.separator();
                            ui.add(
                                egui::TextEdit::singleline(&mut state.new_group_name)
                                    .hint_text("Group name...")
                                    .desired_width(f32::INFINITY),
                            );
                            ui.add_space(3.0);
                            ui.horizontal(|ui| {
                                for swatch in GROUP_SWATCHES {
                                    let (r, resp) =
                                        ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                                    ui.painter().circle_filled(
                                        r.center(),
                                        6.0,
                                        to_color32(swatch),
                                    );
                                    if state.new_group_color == swatch {
                                        ui.painter().circle_stroke(
                                            r.center(),
                                            7.5,
                                            Stroke::new(1.5_f32, ACCENT),
                                        );
                                    }
                                    if resp.clicked() {
                                        state.new_group_color = swatch;
                                    }
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("Save").clicked() {
                                            let name = if state.new_group_name.trim().is_empty() {
                                                format!("Group {}", page_groups.len() + 1)
                                            } else {
                                                state.new_group_name.trim().to_string()
                                            };
                                            action = PagesPanelAction::GroupSelectedPages {
                                                indices: chosen.clone(),
                                                name,
                                                color: state.new_group_color,
                                            };
                                            state.creating_group = false;
                                            state.new_group_name.clear();
                                        }
                                    },
                                );
                            });
                        }
                    });
            }

            ui.add_space(6.0);
            if !pdf_outline.is_empty() {
                egui::CollapsingHeader::new(
                    RichText::new(format!("Contents ({})", pdf_outline.len()))
                        .size(11.5)
                        .strong(),
                )
                .default_open(false)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("pdf_outline_scroll")
                        .max_height(150.0)
                        .show(ui, |ui| {
                            for entry in pdf_outline {
                                let indent = (entry.depth as f32 * 10.0).min(40.0);
                                ui.horizontal(|ui| {
                                    ui.add_space(indent);
                                    let is_cur = entry.page_index == active_index;
                                    if ui
                                        .selectable_label(
                                            is_cur,
                                            RichText::new(truncate(&entry.title, 22)).size(11.0),
                                        )
                                        .on_hover_text(format!(
                                            "{} (Page {})",
                                            entry.title,
                                            entry.page_index + 1
                                        ))
                                        .clicked()
                                    {
                                        action = PagesPanelAction::SelectPage(
                                            entry.page_index.min(pages.len().saturating_sub(1)),
                                        );
                                    }
                                });
                            }
                        });
                });
            }
            ui.separator();
            ui.add_space(4.0);

            // Build browser-tab-style collapsed/expanded display rows
            let indices: Vec<usize> = (0..pages.len())
                .filter(|&i| !state.pinned_only || pages[i].pinned)
                .collect();

            let group_map: HashMap<&str, &PageGroup> =
                page_groups.iter().map(|g| (g.id.as_str(), g)).collect();
            let mut group_counts: HashMap<&str, usize> = HashMap::new();
            for &i in &indices {
                if let Some(ref gid) = pages[i].group_id {
                    *group_counts.entry(gid.as_str()).or_insert(0) += 1;
                }
            }

            let mut rows: Vec<DisplayRow> = Vec::new();
            let mut seen_groups: HashSet<&str> = HashSet::new();
            let mut pending_col: Option<(usize, Option<[u8; 4]>)> = None;

            for &idx in &indices {
                let p = &pages[idx];
                let grp = p
                    .group_id
                    .as_deref()
                    .and_then(|gid| group_map.get(gid).copied());

                if let Some(g) = grp {
                    if seen_groups.insert(g.id.as_str()) {
                        if let Some((a, col)) = pending_col.take() {
                            rows.push(DisplayRow::GridPair(a, None, col));
                        }
                        let count = *group_counts.get(g.id.as_str()).unwrap_or(&0);
                        rows.push(DisplayRow::GroupHeader {
                            group_id: g.id.clone(),
                            count,
                        });
                    }
                    if g.collapsed {
                        continue;
                    }
                    let gcol = Some(g.color);
                    if state.grid_view {
                        match pending_col.take() {
                            None => pending_col = Some((idx, gcol)),
                            Some((a, acol)) if acol == gcol => {
                                rows.push(DisplayRow::GridPair(a, Some(idx), gcol));
                            }
                            Some((a, acol)) => {
                                rows.push(DisplayRow::GridPair(a, None, acol));
                                pending_col = Some((idx, gcol));
                            }
                        }
                    } else {
                        rows.push(DisplayRow::ListItem(idx, gcol));
                    }
                } else if state.grid_view {
                    match pending_col.take() {
                        None => pending_col = Some((idx, None)),
                        Some((a, acol)) if acol.is_none() => {
                            rows.push(DisplayRow::GridPair(a, Some(idx), None));
                        }
                        Some((a, acol)) => {
                            rows.push(DisplayRow::GridPair(a, None, acol));
                            pending_col = Some((idx, None));
                        }
                    }
                } else {
                    rows.push(DisplayRow::ListItem(idx, None));
                }
            }
            if let Some((a, col)) = pending_col.take() {
                rows.push(DisplayRow::GridPair(a, None, col));
            }

            // Variable-height O(visible) virtual scroll area for 5,000+ page support + compact Group headers
            let row_heights: Vec<f32> = rows
                .iter()
                .map(|r| match r {
                    DisplayRow::GroupHeader { .. } => GROUP_HEADER_ROW_H,
                    DisplayRow::GridPair(a, b, gcol) => {
                        grid_pair_row_height(pages, *a, *b, gcol.is_some())
                    }
                    DisplayRow::ListItem(_, _) => LIST_ROW_H,
                })
                .collect();
            let total_h: f32 = row_heights.iter().sum();

            let mut toggle_sel_id: Option<String> = None;

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show_viewport(ui, |ui, viewport| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let vis_top = viewport.top() - 80.0;
                    let vis_bot = viewport.bottom() + 80.0;
                    let mut y = 0.0_f32;
                    let mut first_rendered = false;

                    for (row_idx, row) in rows.iter().enumerate() {
                        let rh = row_heights[row_idx];
                        let r_top = y;
                        let r_bot = r_top + rh;

                        if r_bot < vis_top {
                            y = r_bot;
                            continue;
                        }
                        if r_top > vis_bot {
                            break;
                        }
                        if !first_rendered {
                            if r_top > 0.0 {
                                ui.add_space(r_top);
                            }
                            first_rendered = true;
                        }

                        ui.allocate_ui_with_layout(
                            Vec2::new(ui.available_width(), rh),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_min_height(rh);
                                match row {
                                    DisplayRow::GroupHeader { group_id, count } => {
                                        if let Some(g) = group_map.get(group_id.as_str()) {
                                            draw_group_header(
                                                ui,
                                                g,
                                                *count,
                                                pages.len(),
                                                state,
                                                &mut action,
                                            );
                                        }
                                    }
                                    DisplayRow::GridPair(idx_a, maybe_b, gcol) => {
                                        let bar_h = grid_pair_thumb_height(
                                            pages,
                                            *idx_a,
                                            *maybe_b,
                                            gcol.is_some(),
                                        );
                                        ui.horizontal(|ui| {
                                            if let Some(col) = gcol {
                                                let (bar_r, _) = ui.allocate_exact_size(
                                                    Vec2::new(3.0, bar_h),
                                                    Sense::hover(),
                                                );
                                                ui.painter().rect_filled(
                                                    bar_r,
                                                    CornerRadius::same(2),
                                                    to_color32(*col),
                                                );
                                            }
                                            for idx in [*idx_a]
                                                .into_iter()
                                                .chain(maybe_b.iter().copied())
                                            {
                                                let p = &pages[idx];
                                                let meta = ThumbCardMeta {
                                                    idx,
                                                    is_active: idx == active_index,
                                                    is_selected: state
                                                        .selected_page_ids
                                                        .contains(&p.id),
                                                    select_mode: state.select_mode,
                                                    total_pages: pages.len(),
                                                    compact_indent: gcol.is_some(),
                                                };
                                                if let Some(tid) = draw_page_thumb_card(
                                                    ui,
                                                    p,
                                                    page_groups,
                                                    meta,
                                                    pdf_thumbs,
                                                    pdf_renderer,
                                                    &mut state.new_tag_buf,
                                                    &mut state.dragging_page_idx,
                                                    &mut action,
                                                ) {
                                                    toggle_sel_id = Some(tid);
                                                }
                                            }
                                        });
                                    }
                                    DisplayRow::ListItem(idx, gcol) => {
                                        let p = &pages[*idx];
                                        let meta = ThumbCardMeta {
                                            idx: *idx,
                                            is_active: *idx == active_index,
                                            is_selected: state.selected_page_ids.contains(&p.id),
                                            select_mode: state.select_mode,
                                            total_pages: pages.len(),
                                            compact_indent: gcol.is_some(),
                                        };
                                        if let Some(tid) = draw_page_list_row(
                                            ui,
                                            p,
                                            page_groups,
                                            *gcol,
                                            meta,
                                            &mut state.new_tag_buf,
                                            &mut state.dragging_page_idx,
                                            &mut action,
                                        ) {
                                            toggle_sel_id = Some(tid);
                                        }
                                    }
                                }
                            },
                        );
                        y = r_bot;
                    }

                    if !first_rendered && total_h > 0.0 {
                        ui.add_space(total_h);
                    } else if y < total_h {
                        ui.add_space(total_h - y);
                    }
                });

            if let Some(tid) = toggle_sel_id {
                if !state.selected_page_ids.remove(&tid) {
                    state.selected_page_ids.insert(tid);
                }
            }
            if state.dragging_page_idx.is_some()
                && ctx.input(|i| i.pointer.any_released() || !i.pointer.primary_down())
            {
                state.dragging_page_idx = None;
            }
        });

    action
}

fn draw_group_header(
    ui: &mut egui::Ui,
    group: &PageGroup,
    count: usize,
    total_pages: usize,
    state: &mut PagesPanelState,
    action: &mut PagesPanelAction,
) {
    let col = to_color32(group.color);
    let bg = Color32::from_rgba_unmultiplied(group.color[0], group.color[1], group.color[2], 24);
    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(group.color[0], group.color[1], group.color[2], 95)))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::symmetric(6, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let arrow = if group.collapsed { ">" } else { "v" };
                if ui
                    .add(egui::Button::new(RichText::new(arrow).size(11.0).strong()).frame(false))
                    .clicked()
                {
                    *action = PagesPanelAction::ToggleGroupCollapse(group.id.clone());
                }

                let (dot_r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().circle_filled(dot_r.center(), 4.2, col);

                if state.renaming_group_id.as_deref() == Some(&group.id) {
                    let enter = ui
                        .add(
                            egui::TextEdit::singleline(&mut state.rename_group_buf)
                                .desired_width(110.0),
                        )
                        .lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if enter || ui.small_button("Ok").clicked() {
                        let new_name = state.rename_group_buf.trim().to_string();
                        if !new_name.is_empty() {
                            *action = PagesPanelAction::RenameGroup(group.id.clone(), new_name);
                        }
                        state.renaming_group_id = None;
                    }
                } else if ui
                    .add(
                        egui::Button::new(
                            RichText::new(format!("{} ({count})", truncate(&group.name, 14)))
                                .size(11.5)
                                .strong(),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    *action = PagesPanelAction::ToggleGroupCollapse(group.id.clone());
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.menu_button("...", |ui| {
                        if ui
                            .button(if group.collapsed {
                                "Expand Group"
                            } else {
                                "Collapse Group"
                            })
                            .clicked()
                        {
                            *action = PagesPanelAction::ToggleGroupCollapse(group.id.clone());
                            ui.close_menu();
                        }
                        if ui.button("Rename Group").clicked() {
                            state.renaming_group_id = Some(group.id.clone());
                            state.rename_group_buf = group.name.clone();
                            ui.close_menu();
                        }
                        if ui.button("Export Group PDF").clicked() {
                            *action = PagesPanelAction::ExportGroupPdf(group.id.clone());
                            ui.close_menu();
                        }
                        if ui.button("Ungroup Pages").clicked() {
                            *action = PagesPanelAction::UngroupPages(group.id.clone());
                            ui.close_menu();
                        }
                        if total_pages > count
                            && ui
                                .button(RichText::new("Delete Group Pages").color(DANGER))
                                .clicked()
                        {
                            *action = PagesPanelAction::DeleteGroupPages(group.id.clone());
                            ui.close_menu();
                        }
                    });
                });
            });
        });
}

struct ThumbCardMeta {
    idx: usize,
    is_active: bool,
    is_selected: bool,
    select_mode: bool,
    total_pages: usize,
    compact_indent: bool,
}

#[allow(clippy::too_many_arguments)]
fn draw_page_thumb_card(
    ui: &mut egui::Ui,
    page: &Page,
    page_groups: &[PageGroup],
    meta: ThumbCardMeta,
    pdf_thumbs: &HashMap<(String, usize), TextureHandle>,
    pdf_renderer: &mut PdfRenderWorker,
    new_tag_buf: &mut String,
    dragging_idx: &mut Option<usize>,
    action: &mut PagesPanelAction,
) -> Option<String> {
    let mut toggle_sel: Option<String> = None;
    let highlighted = if meta.select_mode {
        meta.is_selected
    } else {
        meta.is_active
    };
    let border = if highlighted {
        Stroke::new(2.0_f32, ACCENT)
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke
    };

    egui::Frame::new()
        .fill(ui.visuals().window_fill)
        .stroke(border)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(5))
        .show(ui, |ui| {
            let thumb_w = if meta.compact_indent { 79.0_f32 } else { 84.0_f32 };
            let aspect = (page.height / page.width.max(1.0)).clamp(0.7, 1.32);
            let thumb_h = (thumb_w * aspect).round();
            let scale = thumb_w / page.width.max(1.0);

            ui.vertical(|ui| {
                ui.set_width(thumb_w);
                let (rect, resp) = ui.allocate_exact_size(
                    Vec2::new(thumb_w, thumb_h),
                    egui::Sense::click_and_drag(),
                );
                if resp.drag_started() && !meta.select_mode {
                    *dragging_idx = Some(meta.idx);
                }
                if let Some(from) = *dragging_idx {
                    if from == meta.idx {
                        ui.painter().rect_stroke(
                            rect,
                            CornerRadius::same(4),
                            Stroke::new(2.0_f32, ACCENT.linear_multiply(0.6)),
                            egui::StrokeKind::Inside,
                        );
                    } else if ui.rect_contains_pointer(rect) {
                        ui.painter().line_segment(
                            [Pos2::new(rect.left(), rect.top()), Pos2::new(rect.left(), rect.bottom())],
                            Stroke::new(3.0_f32, ACCENT),
                        );
                        if ui.input(|i| i.pointer.any_released()) {
                            *action = PagesPanelAction::MovePage { from, to: meta.idx };
                            *dragging_idx = None;
                        }
                    }
                }
                let painter = ui.painter_at(rect);
                paint_paper_template(&painter, rect, scale, page.pattern, page.theme, true);

                if let Some(ref pdf) = page.pdf_backing {
                    if let Some(ref file) = pdf.pdf_file {
                        let key = (file.clone(), pdf.page_index);
                        if let Some(tex) = pdf_thumbs.get(&key) {
                            painter.image(
                                tex.id(),
                                rect,
                                Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        } else {
                            pdf_renderer.request_page(file.clone(), pdf.page_index, 180);
                        }
                    } else {
                        let badge = Rect::from_center_size(rect.center(), Vec2::new(36.0, 18.0));
                        painter.rect_filled(
                            badge,
                            CornerRadius::same(4),
                            Color32::from_rgb(242, 240, 229),
                        );
                        painter.text(
                            badge.center(),
                            egui::Align2::CENTER_CENTER,
                            "PDF",
                            egui::FontId::proportional(10.0),
                            Color32::from_rgb(157, 67, 16),
                        );
                    }
                }

                for stroke in page.strokes.iter().take(100) {
                    let ribbon = build_stroke_ribbon(&stroke.points, &stroke.style);
                    let col = stroke_color_with_opacity(&stroke.style, 1.0);
                    let mesh = ribbon_to_egui_mesh(&ribbon, col, rect.min, scale);
                    if !mesh.indices.is_empty() {
                        painter.add(Shape::mesh(mesh));
                    }
                }

                if page.pinned {
                    painter.circle_filled(
                        Pos2::new(rect.right() - 7.0, rect.top() + 7.0),
                        3.5,
                        WARN,
                    );
                }

                if meta.select_mode {
                    let badge_c = Pos2::new(rect.left() + 11.0, rect.top() + 11.0);
                    if meta.is_selected {
                        painter.circle_filled(badge_c, 7.5, ACCENT);
                        let chk = Stroke::new(1.8_f32, Color32::WHITE);
                        painter.line_segment(
                            [
                                badge_c + Vec2::new(-3.2, 0.2),
                                badge_c + Vec2::new(-0.8, 2.8),
                            ],
                            chk,
                        );
                        painter.line_segment(
                            [
                                badge_c + Vec2::new(-0.8, 2.8),
                                badge_c + Vec2::new(3.6, -2.8),
                            ],
                            chk,
                        );
                    } else {
                        painter.circle_filled(
                            badge_c,
                            7.5,
                            Color32::from_rgba_unmultiplied(255, 252, 240, 210),
                        );
                        painter.circle_stroke(badge_c, 7.5, Stroke::new(1.2_f32, ACCENT));
                    }
                }

                if resp.clicked() {
                    if meta.select_mode {
                        toggle_sel = Some(page.id.clone());
                    } else {
                        *action = PagesPanelAction::SelectPage(meta.idx);
                    }
                }

                resp.context_menu(|ui| {
                    draw_page_card_menu(ui, page, page_groups, &meta, new_tag_buf, action);
                });

                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{}", meta.idx + 1))
                            .size(11.0)
                            .weak(),
                    );
                    if let Some(first_tag) = page.tags.first() {
                        ui.label(
                            RichText::new(format!("#{}", truncate(first_tag, 5)))
                                .size(9.0)
                                .color(ACCENT),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.menu_button("...", |ui| {
                            draw_page_card_menu(ui, page, page_groups, &meta, new_tag_buf, action);
                        });
                    });
                });
            });
        });

    toggle_sel
}

fn draw_page_card_menu(
    ui: &mut egui::Ui,
    page: &Page,
    page_groups: &[PageGroup],
    meta: &ThumbCardMeta,
    new_tag_buf: &mut String,
    action: &mut PagesPanelAction,
) {
    if ui
        .button(if page.pinned { "Unpin" } else { "Pin" })
        .clicked()
    {
        *action = PagesPanelAction::TogglePin(meta.idx);
        ui.close_menu();
    }
    if ui.button("Duplicate").clicked() {
        *action = PagesPanelAction::DuplicatePage(meta.idx);
        ui.close_menu();
    }
    if meta.idx > 0 && ui.button("Move Up").clicked() {
        *action = PagesPanelAction::MoveUp(meta.idx);
        ui.close_menu();
    }
    if meta.idx + 1 < meta.total_pages && ui.button("Move Down").clicked() {
        *action = PagesPanelAction::MoveDown(meta.idx);
        ui.close_menu();
    }
    if !page_groups.is_empty() {
        ui.menu_button("Group", |ui| {
            for g in page_groups {
                let in_grp = page.group_id.as_deref() == Some(&g.id);
                if ui.selectable_label(in_grp, &g.name).clicked() {
                    *action = PagesPanelAction::AssignPageGroup(
                        meta.idx,
                        if in_grp { None } else { Some(g.id.clone()) },
                    );
                    ui.close_menu();
                }
            }
            if page.group_id.is_some() && ui.button("Remove from Group").clicked() {
                *action = PagesPanelAction::AssignPageGroup(meta.idx, None);
                ui.close_menu();
            }
        });
    }
    ui.menu_button("Tags", |ui| {
        for tag in &page.tags {
            if ui.small_button(format!("#{tag} x")).clicked() {
                *action = PagesPanelAction::RemoveTagFromPage(meta.idx, tag.clone());
            }
        }
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(new_tag_buf)
                    .hint_text("Add #tag")
                    .desired_width(86.0),
            );
            if ui.small_button("+").clicked() && !new_tag_buf.trim().is_empty() {
                let clean = new_tag_buf.trim().trim_start_matches('#').to_string();
                if !clean.is_empty() {
                    *action = PagesPanelAction::AddTagToPage(meta.idx, clean);
                }
                new_tag_buf.clear();
            }
        });
    });
    if meta.total_pages > 1
        && ui.button(RichText::new("Delete").color(DANGER)).clicked()
    {
        *action = PagesPanelAction::DeletePage(meta.idx);
        ui.close_menu();
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_page_list_row(
    ui: &mut egui::Ui,
    page: &Page,
    page_groups: &[PageGroup],
    group_color: Option<[u8; 4]>,
    meta: ThumbCardMeta,
    new_tag_buf: &mut String,
    dragging_idx: &mut Option<usize>,
    action: &mut PagesPanelAction,
) -> Option<String> {
    let mut toggle_sel = None;
    let highlighted = if meta.select_mode {
        meta.is_selected
    } else {
        meta.is_active
    };
    let border = if highlighted {
        Stroke::new(1.5_f32, ACCENT)
    } else if let Some(col) = group_color {
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(col[0], col[1], col[2], 120))
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke
    };
    let frame_resp = egui::Frame::new()
        .fill(ui.visuals().window_fill)
        .stroke(border)
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if meta.select_mode {
                    let mut checked = meta.is_selected;
                    if ui
                        .checkbox(
                            &mut checked,
                            format!("{}. {}", meta.idx + 1, truncate(&page.title, 14)),
                        )
                        .changed()
                    {
                        toggle_sel = Some(page.id.clone());
                    }
                } else {
                    let lbl_resp = ui.add(
                        egui::Button::new(
                            RichText::new(format!("{}. {}", meta.idx + 1, truncate(&page.title, 15)))
                                .strong(),
                        )
                        .frame(false)
                        .sense(Sense::click_and_drag()),
                    );
                    if lbl_resp.drag_started() {
                        *dragging_idx = Some(meta.idx);
                    }
                    if lbl_resp.clicked() {
                        *action = PagesPanelAction::SelectPage(meta.idx);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.menu_button("...", |ui| {
                        draw_page_card_menu(ui, page, page_groups, &meta, new_tag_buf, action);
                    });
                    if ui
                        .small_button(RichText::new(if page.pinned { "★" } else { "☆" }).color(if page.pinned { WARN } else { ui.visuals().weak_text_color() }))
                        .on_hover_text(if page.pinned { "Unpin page" } else { "Pin page" })
                        .clicked()
                    {
                        *action = PagesPanelAction::TogglePin(meta.idx);
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} · {} strokes",
                        page.pattern.label(),
                        page.strokes.len()
                    ))
                    .size(10.0)
                    .weak(),
                );
                if let Some(first_tag) = page.tags.first() {
                    ui.label(
                        RichText::new(format!("#{}", truncate(first_tag, 8)))
                            .size(9.5)
                            .color(ACCENT),
                    );
                }
            });
        });
    if let Some(from) = *dragging_idx {
        let r = frame_resp.response.rect;
        if from != meta.idx && ui.rect_contains_pointer(r) {
            ui.painter().line_segment(
                [Pos2::new(r.left(), r.top()), Pos2::new(r.right(), r.top())],
                Stroke::new(2.5_f32, ACCENT),
            );
            if ui.input(|i| i.pointer.any_released()) {
                *action = PagesPanelAction::MovePage { from, to: meta.idx };
                *dragging_idx = None;
            }
        }
    }
    frame_resp.response.context_menu(|ui| {
        draw_page_card_menu(ui, page, page_groups, &meta, new_tag_buf, action);
    });
    toggle_sel
}

fn truncate(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push_str("..");
        out
    }
}

#[cfg(test)]
mod virtual_scroll_tests {
    use super::*;
    use crate::model::{Page, PageGroup, PaperPattern, PaperTheme, UiTheme};

    fn synth_pages(aspect: f32) -> Vec<Page> {
        let mut a = Page::new("Test Title", PaperPattern::Ruled, PaperTheme::White);
        a.height = (a.width * aspect).round();
        let mut b = a.clone();
        b.id = "second-page".to_string();
        vec![a, b]
    }

    #[test]
    fn virtual_row_allocations_stay_within_computed_heights() {
        let ctx = egui::Context::default();
        crate::ui::theme::install_editorial_fonts(&ctx);
        crate::ui::theme::apply_studio_theme(&ctx, UiTheme::Light);

        for compact in [false, true] {
            for aspect in [0.7_f32, 0.9, 1.0, 1.32] {
                let pages = synth_pages(aspect);
                let mut computed = 0.0_f32;
                let mut measured = 0.0_f32;
                let _ = ctx.run(Default::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.set_max_width(240.0);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let rh = grid_pair_row_height(&pages, 0, Some(1), compact);
                        let gcol = compact.then_some([32_u8, 94, 166, 255]);
                        let mut action = PagesPanelAction::None;
                        let mut buf = String::new();
                        let mut renderer = PdfRenderWorker::default();
                        let resp = ui.allocate_ui_with_layout(
                            Vec2::new(ui.available_width(), rh),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_min_height(rh);
                                ui.horizontal(|ui| {
                                    if let Some(col) = gcol {
                                        let bar_h =
                                            grid_pair_thumb_height(&pages, 0, Some(1), compact);
                                        let (bar_r, _) = ui.allocate_exact_size(
                                            Vec2::new(3.0, bar_h),
                                            Sense::hover(),
                                        );
                                        ui.painter().rect_filled(
                                            bar_r,
                                            CornerRadius::same(2),
                                            to_color32(col),
                                        );
                                    }
                                    for (idx, p) in pages.iter().enumerate() {
                                        let meta = ThumbCardMeta {
                                            idx,
                                            is_active: idx == 0,
                                            is_selected: false,
                                            select_mode: false,
                                            total_pages: pages.len(),
                                            compact_indent: compact,
                                        };
                                        draw_page_thumb_card(
                                            ui,
                                            p,
                                            &[],
                                            meta,
                                            &HashMap::new(),
                                            &mut renderer,
                                            &mut buf,
                                            &mut None,
                                            &mut action,
                                        );
                                    }
                                });
                            },
                        );
                        computed = rh;
                        measured = resp.response.rect.height();
                    });
                });
                assert!(
                    measured <= computed + 0.51,
                    "grid row overflowed: compact={compact} aspect={aspect} measured={measured} computed={computed}"
                );
            }
        }

        let pages = synth_pages(0.7);
        let (mut list_computed, mut list_measured) = (0.0_f32, 0.0_f32);
        let (mut header_computed, mut header_measured) = (0.0_f32, 0.0_f32);
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.set_max_width(240.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut action = PagesPanelAction::None;
                let mut state = PagesPanelState::default();
                let list_resp = ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), LIST_ROW_H),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_min_height(LIST_ROW_H);
                        draw_page_list_row(
                            ui,
                            &pages[0],
                            &[],
                            Some([32, 94, 166, 255]),
                            ThumbCardMeta {
                                idx: 0,
                                is_active: false,
                                is_selected: false,
                                select_mode: false,
                                total_pages: 2,
                                compact_indent: true,
                            },
                            &mut state.new_tag_buf,
                            &mut None,
                            &mut action,
                        );
                    },
                );
                list_computed = LIST_ROW_H;
                list_measured = list_resp.response.rect.height();

                let group = PageGroup {
                    id: "g".into(),
                    name: "Group 1".into(),
                    color: [32, 94, 166, 255],
                    collapsed: false,
                };
                let header_resp = ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), GROUP_HEADER_ROW_H),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_min_height(GROUP_HEADER_ROW_H);
                        draw_group_header(ui, &group, 2, 2, &mut state, &mut action);
                    },
                );
                header_computed = GROUP_HEADER_ROW_H;
                header_measured = header_resp.response.rect.height();
            });
        });
        assert!(
            list_measured <= list_computed + 0.51,
            "list row overflowed: measured={list_measured} computed={list_computed}"
        );
        assert!(
            header_measured <= header_computed + 0.51,
            "group header overflowed: measured={header_measured} computed={header_computed}"
        );
    }

    #[test]
    fn drag_drop_page_card_emits_move_page() {
        let ctx = egui::Context::default();
        let pages = vec![
            Page::new("One", crate::model::PaperPattern::Blank, crate::model::PaperTheme::White),
            Page::new("Two", crate::model::PaperPattern::Blank, crate::model::PaperTheme::White),
        ];
        let mut state = PagesPanelState::default();
        let mut renderer = PdfRenderWorker::default();
        let thumbs = HashMap::new();

        // Warm frame to compute layout rects
        let _ = ctx.run(Default::default(), |ctx| {
            let _ = show_pages_panel(ctx, 240.0, &pages, &[], &[], 0, &thumbs, &mut renderer, &mut state);
        });

        // Start drag from card 0 and release over card 1 (~x=150, y=110)
        state.dragging_page_idx = Some(0);
        let input = egui::RawInput {
            events: vec![
                egui::Event::PointerMoved(egui::pos2(150.0, 110.0)),
                egui::Event::PointerButton {
                    pos: egui::pos2(150.0, 110.0),
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        let mut got_move = None;
        let _ = ctx.run(input, |ctx| {
            if let PagesPanelAction::MovePage { from, to } = show_pages_panel(
                ctx,
                240.0,
                &pages,
                &[],
                &[],
                0,
                &thumbs,
                &mut renderer,
                &mut state,
            ) {
                got_move = Some((from, to));
            }
        });
        assert_eq!(got_move, Some((0, 1)));
        assert!(state.dragging_page_idx.is_none());
    }
}
