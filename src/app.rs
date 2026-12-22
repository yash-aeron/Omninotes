use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use base64::Engine;
use eframe::egui::{self, Color32, CornerRadius, Key, Margin, Pos2, Rect, RichText, Stroke, Vec2};
use uuid::Uuid;

use crate::engine::export::{
    export_notebook_to_pdf, export_page_to_markdown, export_page_to_png, export_page_to_svg,
};
use crate::engine::lasso::delete_selection;
use crate::engine::mcp::{
    built_in_tools, create_server_config, execute_builtin_tool, load_mcp_servers,
    save_mcp_servers, BuiltInOutcome, McpAsyncResult, McpAsyncWorker, McpToolInfo,
};
use crate::engine::ollama::{
    auto_discover_gguf_models, auto_discover_llama_server, pick_chat_model, pick_vision_model,
    AiMode, ChatMessage, LlamaServerManager, OllamaClient, OllamaResponse,
};
use crate::engine::pdf::{PdfImportUpdate, PdfImportWorker};
use crate::engine::pdf_render::{inspect_pdf_page_sizes, PdfRenderWorker};
use crate::engine::raster::render_page_to_png;
use crate::engine::security::{
    hash_password, sanitize_filename, verify_password, MAX_BACKUP_BYTES, MAX_IMAGE_BYTES,
};
use crate::engine::storage::{load_workspace, resolve_pdf_path, save_workspace, store_pdf_copy};
use crate::history::{PageContentState, PageHistory};
use crate::model::{
    now_ms, CodeBlock, CustomElement, ImageElement, Notebook, Page, PageGroup, PageSnapshot,
    PaperPattern, PaperTheme, PenType, Section, ShapeKind, StickerElement, StickerKind,
    StrokeStyle, TextBlock, UiTheme, ViewMode, WorkspaceData, MAX_OPEN_NOTEBOOK_TABS,
};
use crate::ui::ai_panel::{show_ai_panel, AiPanelAction, AiPanelState};
use crate::ui::canvas::{show_stylus_canvas, CanvasEvent, CanvasUiState};
use crate::ui::flashcards::{
    parse_flashcards_from_ai_text, show_flashcards_modal, FlashcardsModalState,
};
use crate::ui::library::{show_library_view, LibraryAction, LibraryUiState};
use crate::ui::modals::{
    show_add_page_modal, show_command_palette, show_history_modal, show_layers_window,
    show_mcp_modal, show_timelapse_window, AddPageAction, AddPageModalState, CommandEntry,
    CommandPaletteState, HistoryModalAction, McpModalAction, McpModalState, TimeLapseState,
};
use crate::ui::motion::Spring;
use crate::ui::pages_panel::{
    show_pages_panel, PagesPanelAction, PagesPanelState, GROUP_SWATCHES,
};
use crate::ui::sidebar::{show_notebook_sidebar, SidebarAction, SidebarState};
use crate::ui::theme::{apply_studio_theme, capsule_colors, install_editorial_fonts, ACCENT};
use crate::ui::toolbar::{
    show_editor_header, show_floating_undo_redo_pill, ToolbarAction, ToolbarUiState,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppScreen {
    Library,
    Editor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LockPromptPurpose {
    UnlockToOpen,
    SetPassword,
    RemovePassword,
}

struct LockModalState {
    is_open: bool,
    notebook_id: String,
    notebook_title: String,
    purpose: LockPromptPurpose,
    password_buf: String,
    confirm_buf: String,
    error_msg: Option<String>,
}

impl Default for LockModalState {
    fn default() -> Self {
        Self {
            is_open: false,
            notebook_id: String::new(),
            notebook_title: String::new(),
            purpose: LockPromptPurpose::UnlockToOpen,
            password_buf: String::new(),
            confirm_buf: String::new(),
            error_msg: None,
        }
    }
}

pub struct OmninotesApp {
    workspace: WorkspaceData,
    screen: AppScreen,
    history: PageHistory,
    style: StrokeStyle,
    last_ink_pen: PenType,
    tool_sizes: HashMap<PenType, f32>,
    shape_kind: ShapeKind,
    show_sidebar: bool,
    show_pages_panel: bool,
    show_layers: bool,
    show_ai_panel: bool,
    show_history_modal: bool,
    history_label_buf: String,
    is_focus_mode: bool,
    read_only_mode: bool,
    unlocked_notebook_ids: HashSet<String>,
    lock_modal: LockModalState,

    library_state: LibraryUiState,
    canvas_state: CanvasUiState,
    pages_state: PagesPanelState,
    sidebar_state: SidebarState,
    toolbar_state: ToolbarUiState,
    ai_state: AiPanelState,
    cmd_palette: CommandPaletteState,
    add_page_modal: AddPageModalState,
    timelapse_state: TimeLapseState,
    flashcards_state: FlashcardsModalState,
    mcp_modal: McpModalState,
    builtin_tools: Vec<McpToolInfo>,

    pages_drawer_spring: Spring,
    ai_drawer_spring: Spring,

    ollama: OllamaClient,
    llama_server: LlamaServerManager,
    llama_poll_at: Option<Instant>,
    llama_poll_attempts: u8,
    mcp_worker: McpAsyncWorker,
    pdf_worker: PdfImportWorker,
    pdf_renderer: PdfRenderWorker,
    pdf_import_status: Option<(usize, usize, String)>,

    last_applied_theme: Option<UiTheme>,
    dirty: bool,
    last_mutation: Instant,
    last_saved_at: Option<Instant>,
    last_save_attempt: Instant,
    last_save_error: Option<String>,
    toast: Option<(String, Instant)>,
}

impl OmninotesApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_editorial_fonts(&cc.egui_ctx);
        let mut workspace = load_workspace();
        workspace.ensure_valid();
        if workspace.settings.llama_server_path.trim().is_empty() {
            if let Some(p) = auto_discover_llama_server() {
                workspace.settings.llama_server_path = p.display().to_string();
            }
        }
        if workspace.settings.llama_model_path.trim().is_empty() {
            if let Some(m) = auto_discover_gguf_models().into_iter().next() {
                workspace.settings.llama_model_path = m.display().to_string();
            }
        }
        let servers = load_mcp_servers();

        Self {
            workspace,
            screen: AppScreen::Library,
            history: PageHistory::default(),
            style: StrokeStyle::default(),
            last_ink_pen: PenType::Fountain,
            tool_sizes: HashMap::new(),
            shape_kind: ShapeKind::Rectangle,
            show_sidebar: false,
            show_pages_panel: false,
            show_layers: false,
            show_ai_panel: false,
            show_history_modal: false,
            history_label_buf: String::new(),
            is_focus_mode: false,
            read_only_mode: false,
            unlocked_notebook_ids: HashSet::new(),
            lock_modal: LockModalState::default(),

            library_state: LibraryUiState::default(),
            canvas_state: CanvasUiState::default(),
            pages_state: PagesPanelState::default(),
            sidebar_state: SidebarState::default(),
            toolbar_state: ToolbarUiState::default(),
            ai_state: AiPanelState::default(),
            cmd_palette: CommandPaletteState::default(),
            add_page_modal: AddPageModalState::default(),
            timelapse_state: TimeLapseState::default(),
            flashcards_state: FlashcardsModalState::default(),
            mcp_modal: McpModalState::new(servers),
            builtin_tools: built_in_tools(),

            pages_drawer_spring: Spring::drawer(0.0),
            ai_drawer_spring: Spring::drawer(0.0),

            ollama: OllamaClient::spawn(),
            llama_server: LlamaServerManager::default(),
            llama_poll_at: None,
            llama_poll_attempts: 0,
            mcp_worker: McpAsyncWorker::spawn(),
            pdf_worker: PdfImportWorker::default(),
            pdf_renderer: PdfRenderWorker::default(),
            pdf_import_status: None,

            last_applied_theme: None,
            dirty: false,
            last_mutation: Instant::now(),
            last_saved_at: None,
            last_save_attempt: Instant::now() - Duration::from_secs(10),
            last_save_error: None,
            toast: None,
        }
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn mark_dirty(&mut self) {
        self.dirty = true;
        self.last_mutation = Instant::now();
    }

    fn save_now(&mut self, show_toast: bool) {
        self.last_save_attempt = Instant::now();
        match save_workspace(&self.workspace) {
            Ok(()) => {
                self.dirty = false;
                self.last_save_error = None;
                self.last_saved_at = Some(Instant::now());
                if show_toast {
                    self.set_toast("Saved workspace");
                }
            }
            Err(e) => {
                self.last_save_error = Some(e.clone());
                self.set_toast(format!("Auto-save error: {e}"));
            }
        }
    }

    fn active_nb_index(&self) -> usize {
        self.workspace
            .notebooks
            .iter()
            .position(|n| n.id == self.workspace.active_notebook_id)
            .unwrap_or(0)
    }

    fn active_nb(&self) -> &Notebook {
        let idx = self.active_nb_index();
        &self.workspace.notebooks[idx]
    }

    fn active_nb_mut(&mut self) -> &mut Notebook {
        let idx = self.active_nb_index();
        &mut self.workspace.notebooks[idx]
    }

    fn active_page(&self) -> &Page {
        let sec = self.active_nb().active_section();
        let idx = sec.active_page_index.min(sec.pages.len() - 1);
        &sec.pages[idx]
    }

    fn active_page_mut(&mut self) -> &mut Page {
        let sec = self.active_nb_mut().active_section_mut();
        let idx = sec.active_page_index.min(sec.pages.len() - 1);
        &mut sec.pages[idx]
    }

    fn sync_default_ink_for_page(&mut self) {
        let pal = self.active_page().theme.palette();
        if (pal.is_dark && self.style.color == [24, 32, 48, 255])
            || (!pal.is_dark && self.style.color[0] > 230 && self.style.color[1] > 230)
        {
            self.style.color = pal.default_ink;
        }
    }

    fn ensure_tab_open(&mut self, nb_id: &str) {
        if self.workspace.open_notebook_tabs.iter().any(|t| t == nb_id) {
            return;
        }
        if self.workspace.open_notebook_tabs.len() >= MAX_OPEN_NOTEBOOK_TABS {
            let active_id = self.workspace.active_notebook_id.clone();
            if let Some(pos) = self.workspace.open_notebook_tabs.iter().position(|t| {
                t != nb_id && t != &active_id
            }) {
                self.workspace.open_notebook_tabs.remove(pos);
            }
        }
        self.workspace.open_notebook_tabs.push(nb_id.to_string());
    }

    fn try_open_notebook(&mut self, nb_id: String, target_page: Option<(String, usize)>) {
        let Some(nb) = self.workspace.notebooks.iter().find(|n| n.id == nb_id) else {
            return;
        };
        if nb.is_locked() && !self.unlocked_notebook_ids.contains(&nb_id) {
            self.lock_modal = LockModalState {
                is_open: true,
                notebook_id: nb.id.clone(),
                notebook_title: nb.title.clone(),
                purpose: LockPromptPurpose::UnlockToOpen,
                password_buf: String::new(),
                confirm_buf: String::new(),
                error_msg: None,
            };
            return;
        }
        self.workspace.active_notebook_id = nb_id.clone();
        self.ensure_tab_open(&nb_id);
        if let Some((sec_id, p_idx)) = target_page {
            let nb_mut = self.active_nb_mut();
            nb_mut.active_section_id = sec_id;
            let sec = nb_mut.active_section_mut();
            sec.active_page_index = p_idx.min(sec.pages.len().saturating_sub(1));
        }
        self.screen = AppScreen::Editor;
        self.canvas_state.pan = Vec2::ZERO;
        self.canvas_state.invalidate_stroke_cache();
        self.sync_default_ink_for_page();
    }

    fn any_modal_open(&self) -> bool {
        self.cmd_palette.is_open
            || self.add_page_modal.is_open
            || self.mcp_modal.is_open
            || self.show_history_modal
            || self.flashcards_state.is_open
            || self.lock_modal.is_open
            || self.show_layers
            || self.pdf_import_status.is_some()
    }

    fn poll_background_workers(&mut self, ctx: &egui::Context) {
        while let Some(rendered) = self.pdf_renderer.try_recv() {
            self.canvas_state.insert_rendered_pdf_page(ctx, rendered);
            ctx.request_repaint();
        }

        while let Some(resp) = self.ollama.try_recv() {
            match resp {
                OllamaResponse::ModelsChecked {
                    connected,
                    models,
                    detected_host,
                    error,
                } => {
                    self.ai_state.ollama_connected = Some(connected);
                    self.ai_state.available_models = models.clone();
                    if connected {
                        self.llama_poll_at = None;
                        self.llama_poll_attempts = 0;
                        if let Some(h) = detected_host {
                            if h != self.workspace.settings.ollama_host {
                                self.workspace.settings.ollama_host = h;
                                self.mark_dirty();
                            }
                        }
                        if self.ai_state.selected_model.trim().is_empty()
                            || !models.iter().any(|m| m == &self.ai_state.selected_model)
                        {
                            self.ai_state.selected_model = pick_chat_model(
                                &models,
                                &self.workspace.settings.preferred_chat_model,
                            );
                        }
                        self.ai_state.status_message = if let Some(first) = models.first() {
                            let short = first.rsplit(['\\', '/']).next().unwrap_or(first);
                            format!("Ready ({short})")
                        } else {
                            "Local AI connected".to_string()
                        };
                    } else if let Some(err) = error {
                        self.ai_state.status_message = err;
                    }
                }
                OllamaResponse::Generated {
                    model,
                    reply,
                    is_transcription,
                    error,
                } => {
                    self.ai_state.is_busy = false;
                    let short = model.rsplit(['\\', '/']).next().unwrap_or(&model).to_string();
                    if let Some(err) = error {
                        self.ai_state.status_message = "Local AI request failed".to_string();
                        self.ai_state.messages.push(ChatMessage {
                            is_user: false,
                            content: err,
                            model: Some(short),
                            timestamp: now_ms(),
                        });
                    } else {
                        self.ai_state.status_message = format!("Completed with {short}");
                        if is_transcription && !reply.is_empty() {
                            let page = self.active_page_mut();
                            page.ai_transcription = Some(reply.clone());
                            page.touch();
                            self.mark_dirty();
                        }
                        self.ai_state.messages.push(ChatMessage {
                            is_user: false,
                            content: reply,
                            model: Some(short),
                            timestamp: now_ms(),
                        });
                    }
                }
            }
        }

        while let Some(res) = self.mcp_worker.try_recv() {
            match res {
                McpAsyncResult::ServerPinged {
                    server_id,
                    online,
                    discovered_tools,
                    message,
                } => {
                    if let Some(srv) = self
                        .mcp_modal
                        .servers
                        .iter_mut()
                        .find(|s| s.id == server_id)
                    {
                        srv.status = if online {
                            format!("online: {message}")
                        } else {
                            format!("error: {message}")
                        };
                    }
                    if online {
                        self.mcp_modal
                            .remote_tools
                            .retain(|t| !discovered_tools.iter().any(|d| d.name == t.name));
                        self.mcp_modal.remote_tools.extend(discovered_tools);
                    }
                    let _ = save_mcp_servers(&self.mcp_modal.servers);
                }
                McpAsyncResult::ToolExecuted(rec) => {
                    self.mcp_modal.history.push(rec);
                }
            }
        }

        while let Some(upd) = self.pdf_worker.try_recv() {
            match upd {
                PdfImportUpdate::Progress {
                    current,
                    total,
                    filename,
                } => {
                    self.pdf_import_status = Some((current, total, filename));
                }
                PdfImportUpdate::Finished {
                    into_current_notebook,
                    title,
                    result,
                } => {
                    self.pdf_import_status = None;
                    match result {
                        Ok(mut pages) => {
                            let count = pages.len();
                            if into_current_notebook {
                                let sec = self.active_nb_mut().active_section_mut();
                                if count > 1 {
                                    let grp = PageGroup {
                                        id: Uuid::new_v4().to_string(),
                                        name: title.clone(),
                                        color: GROUP_SWATCHES
                                            [sec.page_groups.len() % GROUP_SWATCHES.len()],
                                        collapsed: false,
                                    };
                                    for p in &mut pages {
                                        p.group_id = Some(grp.id.clone());
                                    }
                                    sec.page_groups.push(grp);
                                }
                                let insert_at = (sec.active_page_index + 1).min(sec.pages.len());
                                for (offset, p) in pages.into_iter().enumerate() {
                                    sec.pages.insert(insert_at + offset, p);
                                }
                                sec.active_page_index = insert_at;
                                self.active_nb_mut().updated_at = now_ms();
                                self.canvas_state.invalidate_stroke_cache();
                                self.sync_default_ink_for_page();
                                self.mark_dirty();
                                self.set_toast(format!("Imported {count} PDF page(s)"));
                            } else {
                                let now = now_ms();
                                let mut groups = Vec::new();
                                if count > 1 {
                                    let grp = PageGroup {
                                        id: Uuid::new_v4().to_string(),
                                        name: title.clone(),
                                        color: GROUP_SWATCHES[0],
                                        collapsed: false,
                                    };
                                    for p in &mut pages {
                                        p.group_id = Some(grp.id.clone());
                                    }
                                    groups.push(grp);
                                }
                                let sec = Section {
                                    id: Uuid::new_v4().to_string(),
                                    title: "PDF Book".to_string(),
                                    pages,
                                    active_page_index: 0,
                                    page_groups: groups,
                                };
                                let nb = Notebook {
                                    id: Uuid::new_v4().to_string(),
                                    title: title.clone(),
                                    color: [59, 130, 246, 255],
                                    folder: "PDFs".to_string(),
                                    lock_hash: None,
                                    flashcards: Vec::new(),
                                    active_section_id: sec.id.clone(),
                                    sections: vec![sec],
                                    created_at: now,
                                    updated_at: now,
                                };
                                let nb_id = nb.id.clone();
                                self.workspace.notebooks.push(nb);
                                self.workspace.active_notebook_id = nb_id.clone();
                                self.ensure_tab_open(&nb_id);
                                self.screen = AppScreen::Editor;
                                self.canvas_state.invalidate_stroke_cache();
                                self.sync_default_ink_for_page();
                                self.mark_dirty();
                                self.set_toast(format!("Opened '{title}' ({count} pages)"));
                            }
                        }
                        Err(err) => self.set_toast(format!("PDF import failed: {err}")),
                    }
                }
            }
        }
    }

    fn close_major_modals(&mut self) {
        self.add_page_modal.is_open = false;
        self.flashcards_state.is_open = false;
        self.mcp_modal.is_open = false;
        self.show_history_modal = false;
    }

    fn navigate_page_delta(&mut self, delta: isize) -> bool {
        let switched = {
            let sec = self.active_nb_mut().active_section_mut();
            let count = sec.pages.len();
            if count == 0 {
                false
            } else {
                let target = (sec.active_page_index as isize + delta)
                    .clamp(0, (count - 1) as isize) as usize;
                if target != sec.active_page_index {
                    sec.active_page_index = target;
                    true
                } else {
                    false
                }
            }
        };
        if switched {
            self.canvas_state.pan = Vec2::ZERO;
            self.canvas_state.invalidate_stroke_cache();
            self.sync_default_ink_for_page();
        }
        switched
    }

    fn handle_global_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.cmd_palette.is_open {
                self.cmd_palette.is_open = false;
                return;
            }
            if self.lock_modal.is_open {
                self.lock_modal.is_open = false;
                return;
            }
            if self.add_page_modal.is_open {
                self.add_page_modal.is_open = false;
                return;
            }
            if self.flashcards_state.is_open {
                self.flashcards_state.is_open = false;
                return;
            }
            if self.mcp_modal.is_open {
                self.mcp_modal.is_open = false;
                return;
            }
            if self.show_history_modal {
                self.show_history_modal = false;
                return;
            }
            if self.show_layers {
                self.show_layers = false;
                return;
            }
            if self.toolbar_state.any_popover_open() {
                self.toolbar_state.close_popover();
                return;
            }
            if !self.canvas_state.selection.is_empty() {
                self.canvas_state.selection.clear();
                return;
            }
        }

        let wants_kb = ctx.wants_keyboard_input();
        let ctrl = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command);
        let shift = ctx.input(|i| i.modifiers.shift);

        if ctrl && ctx.input(|i| i.key_pressed(Key::K)) {
            self.cmd_palette.is_open = !self.cmd_palette.is_open;
            self.cmd_palette.query.clear();
            self.cmd_palette.selected_idx = 0;
        }
        if ctrl && ctx.input(|i| i.key_pressed(Key::S)) {
            self.save_now(true);
        }

        if self.screen != AppScreen::Editor {
            return;
        }

        if ctx.input(|i| i.key_pressed(Key::F11)) {
            self.is_focus_mode = !self.is_focus_mode;
        }
        if ctrl && ctx.input(|i| i.key_pressed(Key::B)) {
            self.show_sidebar = !self.show_sidebar;
        }
        if ctrl && ctx.input(|i| i.key_pressed(Key::P)) {
            self.show_pages_panel = !self.show_pages_panel;
        }
        if ctrl && shift && ctx.input(|i| i.key_pressed(Key::N)) {
            self.open_add_page_modal();
        }
        if ctrl && shift && ctx.input(|i| i.key_pressed(Key::M)) {
            self.canvas_state.zoom_window_open = !self.canvas_state.zoom_window_open;
        }
        if ctrl && ctx.input(|i| i.key_pressed(Key::Z)) && !wants_kb {
            if shift {
                self.do_redo();
            } else {
                self.do_undo();
            }
        }
        if ctrl && ctx.input(|i| i.key_pressed(Key::Y)) && !wants_kb {
            self.do_redo();
        }
        if ctrl && ctx.input(|i| i.key_pressed(Key::Num0)) {
            self.canvas_state.reset_view();
        }
        if !wants_kb && !self.any_modal_open() {
            let alt = ctx.input(|i| i.modifiers.alt);
            let view_mode = self.workspace.settings.view_mode;
            let page_size = {
                let p = self.active_page();
                Vec2::new(p.width, p.height)
            };
            let vp = self.canvas_state.last_viewport_size;
            let v_rect = Rect::from_min_size(Pos2::ZERO, vp);

            if ctrl && ctx.input(|i| i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals)) {
                let next_z = self.canvas_state.zoom * 1.15;
                self.canvas_state
                    .zoom_around_screen_pos(next_z, v_rect.center(), v_rect, page_size, view_mode);
            }
            if ctrl && ctx.input(|i| i.key_pressed(Key::Minus)) {
                let next_z = self.canvas_state.zoom / 1.15;
                self.canvas_state
                    .zoom_around_screen_pos(next_z, v_rect.center(), v_rect, page_size, view_mode);
            }

            if ctx.input(|i| i.key_pressed(Key::PageDown))
                || ((ctrl || alt) && ctx.input(|i| i.key_pressed(Key::ArrowRight)))
            {
                self.navigate_page_delta(1);
            } else if ctx.input(|i| i.key_pressed(Key::PageUp))
                || ((ctrl || alt) && ctx.input(|i| i.key_pressed(Key::ArrowLeft)))
            {
                self.navigate_page_delta(-1);
            } else if ctrl && ctx.input(|i| i.key_pressed(Key::Home)) {
                let cur = self.active_nb().active_section().active_page_index as isize;
                self.navigate_page_delta(-cur);
            } else if ctrl && ctx.input(|i| i.key_pressed(Key::End)) {
                let last = self
                    .active_nb()
                    .active_section()
                    .pages
                    .len()
                    .saturating_sub(1) as isize;
                let cur = self.active_nb().active_section().active_page_index as isize;
                self.navigate_page_delta(last - cur);
            } else if !ctrl && !alt {
                let step = if shift { 240.0 } else { 96.0 };
                let scaled_w = page_size.x * self.canvas_state.zoom;
                let scaled_h = page_size.y * self.canvas_state.zoom;
                let min_y = (vp.y - scaled_h - 64.0).min(0.0);
                let max_x = ((scaled_w - vp.x) * 0.5 + 48.0).max(0.0);

                if ctx.input(|i| i.key_pressed(Key::ArrowDown)) {
                    if view_mode == ViewMode::Infinite {
                        self.canvas_state.pan.y -= step;
                    } else if self.canvas_state.pan.y <= min_y + 4.0 {
                        self.navigate_page_delta(1);
                    } else {
                        self.canvas_state.pan.y = (self.canvas_state.pan.y - step).max(min_y);
                    }
                }
                if ctx.input(|i| i.key_pressed(Key::ArrowUp)) {
                    if view_mode == ViewMode::Infinite {
                        self.canvas_state.pan.y += step;
                    } else if self.canvas_state.pan.y >= -4.0 {
                        self.navigate_page_delta(-1);
                    } else {
                        self.canvas_state.pan.y = (self.canvas_state.pan.y + step).min(0.0);
                    }
                }
                if ctx.input(|i| i.key_pressed(Key::ArrowRight)) {
                    if view_mode == ViewMode::Infinite {
                        self.canvas_state.pan.x -= step;
                    } else if scaled_w <= vp.x + 8.0 || self.canvas_state.pan.x <= -max_x + 4.0 {
                        self.navigate_page_delta(1);
                    } else {
                        self.canvas_state.pan.x = (self.canvas_state.pan.x - step).max(-max_x);
                    }
                }
                if ctx.input(|i| i.key_pressed(Key::ArrowLeft)) {
                    if view_mode == ViewMode::Infinite {
                        self.canvas_state.pan.x += step;
                    } else if scaled_w <= vp.x + 8.0 || self.canvas_state.pan.x >= max_x - 4.0 {
                        self.navigate_page_delta(-1);
                    } else {
                        self.canvas_state.pan.x = (self.canvas_state.pan.x + step).min(max_x);
                    }
                }
                if ctx.input(|i| i.key_pressed(Key::Home)) {
                    self.canvas_state.pan.y = 0.0;
                }
                if ctx.input(|i| i.key_pressed(Key::End)) {
                    self.canvas_state.pan.y = min_y;
                }
                if (ctx.input(|i| i.key_pressed(Key::Delete))
                    || ctx.input(|i| i.key_pressed(Key::Backspace)))
                    && !self.canvas_state.selection.is_empty()
                {
                    let sel = std::mem::take(&mut self.canvas_state.selection);
                    let before = PageContentState::capture(self.active_page());
                    let page = self.active_page_mut();
                    delete_selection(page, &sel);
                    page.touch();
                    let pid = page.id.clone();
                    self.history.push(&pid, before);
                    self.mark_dirty();
                }
            }
        }
        if !wants_kb && !ctrl {
            let tool = if ctx.input(|i| i.key_pressed(Key::Num1)) {
                Some(PenType::Ballpoint)
            } else if ctx.input(|i| i.key_pressed(Key::Num2)) {
                Some(PenType::Fountain)
            } else if ctx.input(|i| i.key_pressed(Key::Num3)) {
                Some(PenType::Calligraphy)
            } else if ctx.input(|i| i.key_pressed(Key::Num4)) {
                Some(PenType::Brush)
            } else if ctx.input(|i| i.key_pressed(Key::Num5)) {
                Some(PenType::Highlighter)
            } else if ctx.input(|i| i.key_pressed(Key::Num6)) {
                Some(PenType::Eraser)
            } else if ctx.input(|i| i.key_pressed(Key::Num7)) {
                Some(PenType::Lasso)
            } else if ctx.input(|i| i.key_pressed(Key::Num8)) {
                Some(PenType::Shape)
            } else if ctx.input(|i| i.key_pressed(Key::T)) {
                Some(PenType::Tape)
            } else if ctx.input(|i| i.key_pressed(Key::L)) {
                Some(PenType::Laser)
            } else {
                None
            };
            if let Some(pen) = tool {
                self.select_tool(pen);
            }
        }
    }

    fn select_tool(&mut self, pen: PenType) {
        apply_tool_selection(
            &mut self.style,
            &mut self.last_ink_pen,
            &mut self.tool_sizes,
            pen,
        );
        self.toolbar_state.last_ink_pen = self.last_ink_pen;
        if pen != PenType::Lasso {
            self.canvas_state.selection.clear();
        }
    }

    fn zoom_ink_style(&self) -> StrokeStyle {
        if self.style.pen_type.is_ink_tool() {
            self.style.clone()
        } else {
            StrokeStyle {
                pen_type: self.last_ink_pen,
                color: self.style.color,
                size: self
                    .tool_sizes
                    .get(&self.last_ink_pen)
                    .copied()
                    .unwrap_or_else(|| self.last_ink_pen.default_size()),
                opacity: self.style.opacity,
            }
        }
    }

    fn do_undo(&mut self) {
        let mut page = self.active_page().clone();
        if self.history.undo(&mut page) {
            *self.active_page_mut() = page;
            self.canvas_state.invalidate_stroke_cache();
            self.mark_dirty();
        }
    }

    fn do_redo(&mut self) {
        let mut page = self.active_page().clone();
        if self.history.redo(&mut page) {
            *self.active_page_mut() = page;
            self.canvas_state.invalidate_stroke_cache();
            self.mark_dirty();
        }
    }

    fn open_add_page_modal(&mut self) {
        let (pattern, theme) = {
            let cur = self.active_page();
            (cur.pattern, cur.theme)
        };
        self.close_major_modals();
        self.add_page_modal.pattern = pattern;
        self.add_page_modal.theme = theme;
        self.add_page_modal.title.clear();
        self.add_page_modal.is_open = true;
    }

    fn import_pdf_into_current_notebook(&mut self) {
        if self.pdf_import_status.is_some() {
            self.set_toast("PDF import already in progress");
            return;
        }
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("PDF Document", &["pdf"])
            .pick_file()
        {
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("document.pdf")
                .to_string();
            self.pdf_import_status = Some((0, 0, name));
            self.pdf_worker.start_import(path, true);
        }
    }

    fn import_pdf_as_new_notebook(&mut self) {
        if self.pdf_import_status.is_some() {
            self.set_toast("PDF import already in progress");
            return;
        }
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("PDF Document", &["pdf"])
            .pick_file()
        {
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("book.pdf")
                .to_string();
            self.pdf_import_status = Some((0, 0, name));
            self.pdf_worker.start_import(path, false);
        }
    }

    fn relink_pdf_for_active_notebook(&mut self, target_pdf_name: &str) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("PDF Document", &["pdf"])
            .pick_file()
        else {
            return;
        };
        let stored_file = match store_pdf_copy(&path) {
            Ok(name) => name,
            Err(e) => {
                self.set_toast(format!("Failed caching PDF: {e}"));
                return;
            }
        };
        let sizes = resolve_pdf_path(&stored_file)
            .and_then(|p| inspect_pdf_page_sizes(&p).ok())
            .unwrap_or_default();

        let mut count = 0usize;
        for sec in &mut self.active_nb_mut().sections {
            for page in &mut sec.pages {
                let matches = page
                    .pdf_backing
                    .as_ref()
                    .is_some_and(|b| b.pdf_name == target_pdf_name);
                if matches {
                    if let Some(ref mut backing) = page.pdf_backing {
                        backing.pdf_file = Some(stored_file.clone());
                        if let Some(&(ow, oh)) = sizes.get(backing.page_index) {
                            backing.original_width = ow;
                            backing.original_height = oh;
                            let aspect = (oh / ow.max(1.0)).clamp(0.4, 2.5);
                            page.height = (page.width * aspect).round();
                        }
                    }
                    page.touch();
                    count += 1;
                }
            }
        }

        if count > 0 {
            self.pdf_renderer.clear_file(&stored_file);
            self.active_nb_mut().updated_at = now_ms();
            self.mark_dirty();
            self.set_toast(format!("Relinked {count} PDF pages — rendering full pages"));
        } else {
            self.set_toast("No matching PDF pages found in this notebook");
        }
    }

    fn insert_image_onto_page(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
            .pick_file()
        {
            if let Ok(meta) = std::fs::metadata(&path) {
                if meta.len() > MAX_IMAGE_BYTES as u64 {
                    self.set_toast("Image exceeds 15 MB safety limit");
                    return;
                }
            }
            match std::fs::read(&path) {
                Ok(bytes) => {
                    let Ok(img) = image::load_from_memory(&bytes) else {
                        self.set_toast("Unsupported or corrupted image file");
                        return;
                    };
                    let (w, h) = (img.width() as f32, img.height() as f32);
                    let scale = (360.0 / w.max(1.0)).min(1.0);
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                    let name = sanitize_filename(
                        path.file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("image"),
                    );

                    let before = PageContentState::capture(self.active_page());
                    let page = self.active_page_mut();
                    let layer_id = page.active_layer_id.clone();
                    page.images.push(ImageElement {
                        id: Uuid::new_v4().to_string(),
                        layer_id,
                        x: 80.0,
                        y: 120.0,
                        width: (w * scale).max(60.0),
                        height: (h * scale).max(60.0),
                        base64_data: b64,
                        name,
                    });
                    page.touch();
                    let pid = page.id.clone();
                    self.history.push(&pid, before);
                    self.mark_dirty();
                    self.set_toast("Inserted image onto page");
                }
                Err(err) => self.set_toast(format!("Image read error: {err}")),
            }
        }
    }

    fn add_sticker_to_page(&mut self, kind: StickerKind) {
        let before = PageContentState::capture(self.active_page());
        let page = self.active_page_mut();
        let (w, h) = kind.default_size();
        let offset = (page.stickers.len() as f32 % 5.0) * 26.0;
        let default_text = match kind {
            StickerKind::StickyNoteYellow
            | StickerKind::StickyNoteBlue
            | StickerKind::StickyNotePink
            | StickerKind::StickyNoteMint => "Sticky note...".to_string(),
            StickerKind::CheckBox => "Action item".to_string(),
            StickerKind::CalloutArrow => "Key insight ->".to_string(),
            _ => String::new(),
        };
        page.stickers.push(StickerElement {
            id: Uuid::new_v4().to_string(),
            layer_id: page.active_layer_id.clone(),
            x: 110.0 + offset,
            y: 130.0 + offset,
            width: w,
            height: h,
            kind,
            text: default_text,
            checked: false,
        });
        page.touch();
        let pid = page.id.clone();
        self.history.push(&pid, before);
        self.mark_dirty();
        self.set_toast(format!("Added {}", kind.label()));
    }

    fn add_code_block_to_page(&mut self) {
        let before = PageContentState::capture(self.active_page());
        let page = self.active_page_mut();
        let offset = (page.code_blocks.len() as f32 % 4.0) * 28.0;
        let width = 300.0_f32;
        let height = 130.0_f32;
        let max_x = (page.width - width - 8.0).max(8.0);
        let max_y = (page.height - height - 8.0).max(8.0);
        let cid = Uuid::new_v4().to_string();
        page.code_blocks.push(CodeBlock {
            id: cid.clone(),
            layer_id: page.active_layer_id.clone(),
            x: (120.0 + offset).clamp(8.0, max_x),
            y: (140.0 + offset).clamp(8.0, max_y),
            width,
            height,
            language: "rust".to_string(),
            code: "fn main() {\n    println!(\"Omninotes\");\n}".to_string(),
        });
        page.touch();
        let pid = page.id.clone();
        self.canvas_state.pending_focus_code_id = Some(cid);
        self.history.push(&pid, before);
        self.mark_dirty();
        self.set_toast("Inserted Code Block");
    }

    fn stamp_custom_element(&mut self, element_id: &str) {
        let Some(el) = self
            .workspace
            .custom_elements
            .iter()
            .find(|e| e.id == element_id)
            .cloned()
        else {
            return;
        };
        let before = PageContentState::capture(self.active_page());
        let page = self.active_page_mut();
        let layer_id = page.active_layer_id.clone();
        for mut s in el.strokes {
            s.id = Uuid::new_v4().to_string();
            s.layer_id = layer_id.clone();
            s.created_at = now_ms();
            for p in &mut s.points {
                p.x += 120.0;
                p.y += 140.0;
            }
            page.strokes.push(s);
        }
        page.touch();
        let pid = page.id.clone();
        self.history.push(&pid, before);
        self.mark_dirty();
        self.set_toast(format!("Stamped element '{}'", el.name));
    }

    fn trigger_ai_request(&mut self, mode: Option<AiMode>, custom_prompt: Option<String>) {
        let page = self.active_page().clone();
        let host = self.workspace.settings.ollama_host.clone();
        let allow_remote = self.workspace.settings.allow_remote_ollama;

        let pdf_snippet: String = page
            .pdf_backing
            .as_ref()
            .map(|p| p.extracted_text.chars().take(6000).collect())
            .unwrap_or_default();

        let page_context = format!(
            "Page Title: {}\nTemplate: {}\nTyped Notes: {}\nCode Snippets: {}\nPDF Text: {}",
            page.title,
            page.pattern.label(),
            page.text_blocks
                .iter()
                .map(|t| t.text.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            page.code_blocks
                .iter()
                .map(|c| c.code.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            pdf_snippet,
        );

        let typed_model = self.ai_state.selected_model.trim().to_string();
        let wants_vision_mode = mode == Some(AiMode::Transcribe);
        let chosen_is_vision = ["moondream", "llava", "vision", "vl", "minicpm-v"]
            .iter()
            .any(|k| typed_model.to_lowercase().contains(k));

        let image_b64 = if self.ai_state.include_canvas_snapshot
            && !page.strokes.is_empty()
            && (wants_vision_mode || chosen_is_vision)
        {
            render_page_to_png(&page, 1.0)
                .ok()
                .map(|bytes| base64::engine::general_purpose::STANDARD.encode(bytes))
        } else {
            None
        };

        let (prompt, user_label, is_transcription) = if let Some(m) = mode {
            (
                m.prompt_for(&page_context),
                format!("[{}] Analyze current page", m.label()),
                m == AiMode::Transcribe,
            )
        } else {
            let p = custom_prompt.unwrap_or_default();
            (
                format!("{p}\n\nCurrent Page Context:\n{page_context}"),
                p,
                false,
            )
        };

        let model = if !typed_model.is_empty() {
            if wants_vision_mode && image_b64.is_some() {
                pick_vision_model(&self.ai_state.available_models, &typed_model)
            } else {
                typed_model
            }
        } else if wants_vision_mode && image_b64.is_some() {
            pick_vision_model(
                &self.ai_state.available_models,
                &self.workspace.settings.preferred_ocr_model,
            )
        } else {
            pick_chat_model(
                &self.ai_state.available_models,
                &self.workspace.settings.preferred_chat_model,
            )
        };

        self.ai_state.is_busy = true;
        let short_model = model.rsplit(['\\', '/']).next().unwrap_or(&model);
        self.ai_state.status_message = format!("Running {short_model}...");
        self.ai_state.messages.push(ChatMessage {
            is_user: true,
            content: user_label,
            model: None,
            timestamp: now_ms(),
        });

        self.ollama.generate(
            &host,
            allow_remote,
            &model,
            prompt,
            image_b64,
            is_transcription,
        );
    }

    fn export_pdf_dialog(&mut self) {
        let nb = self.active_nb().clone();
        let pages = nb.active_section().pages.clone();
        let default_name = format!("{}.pdf", sanitize_filename(&nb.title));
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("PDF", &["pdf"])
            .save_file()
        {
            match export_notebook_to_pdf(&pages, &nb.title) {
                Ok(bytes) => match std::fs::write(&path, bytes) {
                    Ok(_) => self.set_toast(format!("Saved PDF to {}", path.display())),
                    Err(e) => self.set_toast(format!("Failed writing PDF: {e}")),
                },
                Err(e) => self.set_toast(format!("PDF export failed: {e}")),
            }
        }
    }

    fn export_selected_pages_pdf_dialog(&mut self, indices: &[usize]) {
        let nb = self.active_nb();
        let nb_title = nb.title.clone();
        let sec_pages = &nb.active_section().pages;
        let selected: Vec<Page> = indices
            .iter()
            .filter_map(|&idx| sec_pages.get(idx).cloned())
            .collect();
        if selected.is_empty() {
            self.set_toast("Select at least one page to export");
            return;
        }
        let default_name = format!(
            "{}_selected_{}_pages.pdf",
            sanitize_filename(&nb_title),
            selected.len()
        );
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("PDF", &["pdf"])
            .save_file()
        {
            let count = selected.len();
            match export_notebook_to_pdf(&selected, &nb_title) {
                Ok(bytes) => match std::fs::write(&path, bytes) {
                    Ok(_) => {
                        self.pages_state.select_mode = false;
                        self.pages_state.selected_page_ids.clear();
                        self.set_toast(format!("Exported {count} selected page(s) to PDF"));
                    }
                    Err(e) => self.set_toast(format!("Failed writing PDF: {e}")),
                },
                Err(e) => self.set_toast(format!("PDF export failed: {e}")),
            }
        }
    }

    fn export_svg_dialog(&mut self) {
        let page = self.active_page().clone();
        let default_name = format!("{}.svg", sanitize_filename(&page.title));
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("SVG", &["svg"])
            .save_file()
        {
            let svg = export_page_to_svg(&page);
            match std::fs::write(&path, svg) {
                Ok(_) => self.set_toast(format!("Saved SVG to {}", path.display())),
                Err(e) => self.set_toast(format!("Failed writing SVG: {e}")),
            }
        }
    }

    fn export_png_dialog(&mut self) {
        let page = self.active_page().clone();
        let default_name = format!("{}.png", sanitize_filename(&page.title));
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("PNG", &["png"])
            .save_file()
        {
            match export_page_to_png(&page, 2.0) {
                Ok(bytes) => match std::fs::write(&path, bytes) {
                    Ok(_) => self.set_toast(format!("Saved PNG to {}", path.display())),
                    Err(e) => self.set_toast(format!("Failed writing PNG: {e}")),
                },
                Err(e) => self.set_toast(format!("PNG export failed: {e}")),
            }
        }
    }

    fn export_markdown_dialog(&mut self) {
        let nb_title = self.active_nb().title.clone();
        let page = self.active_page().clone();
        let default_name = format!("{}.md", sanitize_filename(&page.title));
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("Markdown", &["md"])
            .save_file()
        {
            let md = export_page_to_markdown(&page, &nb_title);
            match std::fs::write(&path, md) {
                Ok(_) => self.set_toast(format!("Saved Markdown to {}", path.display())),
                Err(e) => self.set_toast(format!("Failed writing Markdown: {e}")),
            }
        }
    }

    fn execute_command(&mut self, cmd_id: &str) {
        match cmd_id {
            "library" => self.screen = AppScreen::Library,
            "add_page" => self.open_add_page_modal(),
            "toggle_pages" => self.show_pages_panel = !self.show_pages_panel,
            "toggle_sidebar" => self.show_sidebar = !self.show_sidebar,
            "toggle_ai" => {
                self.show_ai_panel = !self.show_ai_panel;
                if self.show_ai_panel && self.ai_state.ollama_connected != Some(true) {
                    self.ollama.auto_detect(
                        self.workspace.settings.allow_remote_ollama,
                        self.workspace.settings.llama_port,
                    );
                }
            }
            "toggle_mcp" => {
                let next = !self.mcp_modal.is_open;
                self.close_major_modals();
                self.mcp_modal.is_open = next;
            }
            "toggle_flashcards" => {
                let next = !self.flashcards_state.is_open;
                self.close_major_modals();
                self.flashcards_state.is_open = next;
                if next {
                    self.flashcards_state.reset_practice_session();
                }
            }
            "toggle_ruler" => self.canvas_state.ruler_enabled = !self.canvas_state.ruler_enabled,
            "toggle_zoom_box" => {
                self.canvas_state.zoom_window_open = !self.canvas_state.zoom_window_open;
            }
            "toggle_read_only" => self.read_only_mode = !self.read_only_mode,
            "toggle_layers" => self.show_layers = !self.show_layers,
            "toggle_timelapse" => self.handle_toolbar_action(ToolbarAction::ToggleTimeLapse),
            "toggle_history" => {
                let next = !self.show_history_modal;
                self.close_major_modals();
                self.show_history_modal = next;
            }
            "toggle_focus" => self.is_focus_mode = !self.is_focus_mode,
            "toggle_theme" => {
                self.workspace.settings.ui_theme = match self.workspace.settings.ui_theme {
                    UiTheme::Dark => UiTheme::Light,
                    UiTheme::Light => UiTheme::Dark,
                };
                self.mark_dirty();
            }
            "export_pdf" => self.export_pdf_dialog(),
            "export_svg" => self.export_svg_dialog(),
            "export_png" => self.export_png_dialog(),
            "export_md" => self.export_markdown_dialog(),
            "import_pdf" => self.import_pdf_into_current_notebook(),
            "reset_zoom" => self.canvas_state.reset_view(),
            "clear_page" => {
                let before = PageContentState::capture(self.active_page());
                let page = self.active_page_mut();
                page.strokes.clear();
                page.text_blocks.clear();
                page.code_blocks.clear();
                page.images.clear();
                page.tape_strips.clear();
                page.stickers.clear();
                page.touch();
                let pid = page.id.clone();
                self.history.push(&pid, before);
                self.canvas_state.invalidate_stroke_cache();
                self.mark_dirty();
                self.set_toast("Cleared active page");
            }
            _ => {}
        }
    }

    fn handle_toolbar_action(&mut self, tb_act: ToolbarAction) {
        match tb_act {
            ToolbarAction::None => {}
            ToolbarAction::GoLibrary => self.screen = AppScreen::Library,
            ToolbarAction::SwitchTab(id) => self.try_open_notebook(id, None),
            ToolbarAction::CloseTab(id) => {
                if self.workspace.open_notebook_tabs.len() > 1 {
                    self.workspace.open_notebook_tabs.retain(|t| t != &id);
                    if self.workspace.active_notebook_id == id {
                        let next = self.workspace.open_notebook_tabs[0].clone();
                        let next_locked = self
                            .workspace
                            .notebooks
                            .iter()
                            .find(|n| n.id == next)
                            .is_some_and(|n| {
                                n.is_locked() && !self.unlocked_notebook_ids.contains(&next)
                            });
                        if next_locked {
                            self.screen = AppScreen::Library;
                        }
                        self.try_open_notebook(next, None);
                    }
                    self.mark_dirty();
                }
            }
            ToolbarAction::ToggleSidebar => self.show_sidebar = !self.show_sidebar,
            ToolbarAction::TogglePagesPanel => self.show_pages_panel = !self.show_pages_panel,
            ToolbarAction::OpenAddPageModal => self.open_add_page_modal(),
            ToolbarAction::Undo => self.do_undo(),
            ToolbarAction::Redo => self.do_redo(),
            ToolbarAction::SaveNow => self.save_now(true),
            ToolbarAction::ToggleAutoSave => {
                self.workspace.settings.auto_save = !self.workspace.settings.auto_save;
                let msg = if self.workspace.settings.auto_save {
                    "Auto-Save enabled"
                } else {
                    "Auto-Save paused"
                };
                self.mark_dirty();
                self.set_toast(msg);
            }
            ToolbarAction::SelectTool(pen) => self.select_tool(pen),
            ToolbarAction::SelectShapeKind(kind) => self.shape_kind = kind,
            ToolbarAction::ToggleLaserTrail => {
                self.canvas_state.laser_trail_mode = !self.canvas_state.laser_trail_mode;
            }
            ToolbarAction::ToggleTapeAll(reveal) => {
                let before = PageContentState::capture(self.active_page());
                let page = self.active_page_mut();
                for t in &mut page.tape_strips {
                    t.revealed = reveal;
                }
                page.touch();
                let pid = page.id.clone();
                self.history.push(&pid, before);
                self.mark_dirty();
            }
            ToolbarAction::AddSticker(kind) => self.add_sticker_to_page(kind),
            ToolbarAction::StampCustomElement(id) => self.stamp_custom_element(&id),
            ToolbarAction::DeleteCustomElement(id) => {
                self.workspace.custom_elements.retain(|e| e.id != id);
                self.mark_dirty();
            }
            ToolbarAction::InsertImage => self.insert_image_onto_page(),
            ToolbarAction::ImportPdf => self.import_pdf_into_current_notebook(),
            ToolbarAction::ToggleAutoSnap => {
                self.workspace.settings.auto_snap_shapes =
                    !self.workspace.settings.auto_snap_shapes;
                self.mark_dirty();
            }
            ToolbarAction::ToggleScribbleErase => {
                self.workspace.settings.scribble_to_erase =
                    !self.workspace.settings.scribble_to_erase;
                self.mark_dirty();
            }
            ToolbarAction::ToggleStrokeEraser => {
                self.workspace.settings.stroke_eraser_mode =
                    !self.workspace.settings.stroke_eraser_mode;
                self.mark_dirty();
            }
            ToolbarAction::ToggleReadOnly => {
                self.read_only_mode = !self.read_only_mode;
            }
            ToolbarAction::ToggleRuler => {
                self.canvas_state.ruler_enabled = !self.canvas_state.ruler_enabled;
            }
            ToolbarAction::ToggleZoomWindow => {
                self.canvas_state.zoom_window_open = !self.canvas_state.zoom_window_open;
            }
            ToolbarAction::ToggleViewMode => {
                self.workspace.settings.view_mode = match self.workspace.settings.view_mode {
                    ViewMode::Classic => ViewMode::Infinite,
                    ViewMode::Infinite => ViewMode::Classic,
                };
                self.canvas_state.reset_view();
                self.mark_dirty();
            }
            ToolbarAction::SetPattern(pat) => {
                let p = self.active_page_mut();
                p.pattern = pat;
                p.touch();
                self.mark_dirty();
            }
            ToolbarAction::SetTheme(th) => {
                let p = self.active_page_mut();
                p.theme = th;
                p.touch();
                self.sync_default_ink_for_page();
                self.mark_dirty();
            }
            ToolbarAction::ToggleUiTheme => {
                self.workspace.settings.ui_theme = match self.workspace.settings.ui_theme {
                    UiTheme::Dark => UiTheme::Light,
                    UiTheme::Light => UiTheme::Dark,
                };
                self.mark_dirty();
            }
            ToolbarAction::ToggleFlashcards => {
                let next = !self.flashcards_state.is_open;
                self.close_major_modals();
                self.flashcards_state.is_open = next;
                if next {
                    self.flashcards_state.reset_practice_session();
                }
            }
            ToolbarAction::ToggleLayers => self.show_layers = !self.show_layers,
            ToolbarAction::ToggleTimeLapse => {
                self.timelapse_state.is_open = !self.timelapse_state.is_open;
                if self.timelapse_state.is_open {
                    self.timelapse_state.progress = 0.01;
                    self.timelapse_state.is_playing = true;
                } else {
                    self.timelapse_state.progress = 1.0;
                    self.timelapse_state.is_playing = false;
                }
            }
            ToolbarAction::ToggleHistory => {
                let next = !self.show_history_modal;
                self.close_major_modals();
                self.show_history_modal = next;
            }
            ToolbarAction::ClearPage => self.execute_command("clear_page"),
            ToolbarAction::ExportPdf => self.export_pdf_dialog(),
            ToolbarAction::ExportSvg => self.export_svg_dialog(),
            ToolbarAction::ExportPng => self.export_png_dialog(),
            ToolbarAction::ExportMarkdown => self.export_markdown_dialog(),
            ToolbarAction::ToggleMcp => {
                let next = !self.mcp_modal.is_open;
                self.close_major_modals();
                self.mcp_modal.is_open = next;
            }
            ToolbarAction::ToggleAiSplit => {
                self.show_ai_panel = !self.show_ai_panel;
                if self.show_ai_panel && self.ai_state.ollama_connected != Some(true) {
                    self.ollama.auto_detect(
                        self.workspace.settings.allow_remote_ollama,
                        self.workspace.settings.llama_port,
                    );
                }
            }
            ToolbarAction::OpenCommandPalette => {
                self.cmd_palette.is_open = true;
                self.cmd_palette.query.clear();
                self.cmd_palette.selected_idx = 0;
            }
            ToolbarAction::ToggleFocusMode => {
                self.is_focus_mode = !self.is_focus_mode;
            }
            ToolbarAction::AddCodeBlock => self.add_code_block_to_page(),
        }
    }

    fn show_lock_modal(&mut self, ctx: &egui::Context) {
        if !self.lock_modal.is_open {
            return;
        }
        let mut open = true;
        let title = match self.lock_modal.purpose {
            LockPromptPurpose::UnlockToOpen => {
                format!("Unlock '{}'", self.lock_modal.notebook_title)
            }
            LockPromptPurpose::SetPassword => {
                format!("Lock '{}'", self.lock_modal.notebook_title)
            }
            LockPromptPurpose::RemovePassword => {
                format!("Remove Lock — '{}'", self.lock_modal.notebook_title)
            }
        };

        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_width(320.0);
                ui.label("Password:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.lock_modal.password_buf)
                        .password(true)
                        .desired_width(f32::INFINITY),
                );
                if self.lock_modal.purpose == LockPromptPurpose::SetPassword {
                    ui.add_space(6.0);
                    ui.label("Confirm Password:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.lock_modal.confirm_buf)
                            .password(true)
                            .desired_width(f32::INFINITY),
                    );
                }
                if let Some(ref err) = self.lock_modal.error_msg {
                    ui.colored_label(Color32::from_rgb(239, 68, 68), err);
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Confirm").color(Color32::WHITE))
                                .fill(ACCENT),
                        )
                        .clicked()
                    {
                        let nb_id = self.lock_modal.notebook_id.clone();
                        match self.lock_modal.purpose {
                            LockPromptPurpose::UnlockToOpen => {
                                let valid = self
                                    .workspace
                                    .notebooks
                                    .iter()
                                    .find(|n| n.id == nb_id)
                                    .and_then(|n| n.lock_hash.as_deref())
                                    .is_some_and(|h| {
                                        verify_password(&self.lock_modal.password_buf, h)
                                    });
                                if valid {
                                    self.unlocked_notebook_ids.insert(nb_id.clone());
                                    self.lock_modal.is_open = false;
                                    self.try_open_notebook(nb_id, None);
                                } else {
                                    self.lock_modal.error_msg =
                                        Some("Incorrect password".to_string());
                                }
                            }
                            LockPromptPurpose::SetPassword => {
                                if self.lock_modal.password_buf.len() < 4 {
                                    self.lock_modal.error_msg =
                                        Some("Use at least 4 characters".to_string());
                                } else if self.lock_modal.password_buf != self.lock_modal.confirm_buf
                                {
                                    self.lock_modal.error_msg =
                                        Some("Passwords do not match".to_string());
                                } else {
                                    let hash = hash_password(&self.lock_modal.password_buf);
                                    if let Some(nb) =
                                        self.workspace.notebooks.iter_mut().find(|n| n.id == nb_id)
                                    {
                                        nb.lock_hash = Some(hash);
                                        nb.updated_at = now_ms();
                                    }
                                    self.unlocked_notebook_ids.insert(nb_id);
                                    self.lock_modal.is_open = false;
                                    self.mark_dirty();
                                    self.set_toast("Notebook protected with password");
                                }
                            }
                            LockPromptPurpose::RemovePassword => {
                                let valid = self
                                    .workspace
                                    .notebooks
                                    .iter()
                                    .find(|n| n.id == nb_id)
                                    .and_then(|n| n.lock_hash.as_deref())
                                    .is_some_and(|h| {
                                        verify_password(&self.lock_modal.password_buf, h)
                                    });
                                if valid {
                                    if let Some(nb) =
                                        self.workspace.notebooks.iter_mut().find(|n| n.id == nb_id)
                                    {
                                        nb.lock_hash = None;
                                        nb.updated_at = now_ms();
                                    }
                                    self.lock_modal.is_open = false;
                                    self.mark_dirty();
                                    self.set_toast("Removed notebook password lock");
                                } else {
                                    self.lock_modal.error_msg =
                                        Some("Incorrect password".to_string());
                                }
                            }
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        self.lock_modal.is_open = false;
                    }
                });
            });
        if !open {
            self.lock_modal.is_open = false;
        }
    }
}

impl eframe::App for OmninotesApp {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        // Always clear with the opaque theme panel color. eframe's default
        // clear color is semi-transparent, which can cause DWM/GL flicker
        // artifacts while Windows animates or snaps the window during hover.
        visuals.panel_fill.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.last_applied_theme != Some(self.workspace.settings.ui_theme) {
            apply_studio_theme(ctx, self.workspace.settings.ui_theme);
            self.last_applied_theme = Some(self.workspace.settings.ui_theme);
        }

        self.poll_background_workers(ctx);
        self.handle_global_shortcuts(ctx);

        let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
        self.pages_drawer_spring.set_target(
            if self.screen == AppScreen::Editor && !self.is_focus_mode && self.show_pages_panel {
                248.0
            } else {
                0.0
            },
        );
        self.ai_drawer_spring.set_target(
            if self.screen == AppScreen::Editor && !self.is_focus_mode && self.show_ai_panel {
                340.0
            } else {
                0.0
            },
        );
        let anim_pages = self.pages_drawer_spring.step(dt);
        let anim_ai = self.ai_drawer_spring.step(dt);
        if anim_pages
            || anim_ai
            || self.pdf_import_status.is_some()
            || self.ai_state.is_busy
            || self.pdf_renderer.has_pending()
        {
            ctx.request_repaint();
        }

        if self.llama_poll_at.is_some_and(|t| Instant::now() >= t) {
            if self.llama_poll_attempts < 10 && self.ai_state.ollama_connected != Some(true) {
                self.llama_poll_attempts += 1;
                self.llama_poll_at = Some(Instant::now() + Duration::from_secs(2));
                self.ollama.check_models(
                    &self.workspace.settings.ollama_host,
                    self.workspace.settings.allow_remote_ollama,
                );
            } else {
                self.llama_poll_at = None;
            }
        }
        if self.llama_poll_at.is_some() {
            ctx.request_repaint_after(Duration::from_millis(600));
        }

        if self.dirty && self.workspace.settings.auto_save && !self.canvas_state.is_actively_inking() {
            if self.last_mutation.elapsed() >= Duration::from_millis(500)
                && self.last_save_attempt.elapsed() >= Duration::from_secs(2)
            {
                self.save_now(false);
            } else {
                ctx.request_repaint_after(Duration::from_millis(520));
            }
        }

        match self.screen {
            AppScreen::Library => {
                let act = show_library_view(
                    ctx,
                    &self.workspace.notebooks,
                    &self.unlocked_notebook_ids,
                    self.workspace.settings.ui_theme,
                    &mut self.library_state,
                );
                match act {
                    LibraryAction::None => {}
                    LibraryAction::OpenNotebook(id) => self.try_open_notebook(id, None),
                    LibraryAction::OpenNotebookPage(nb_id, sec_id, page_idx) => {
                        self.try_open_notebook(nb_id, Some((sec_id, page_idx)));
                    }
                    LibraryAction::CreateNotebook {
                        title,
                        folder,
                        color,
                        pattern,
                        theme,
                    } => {
                        let mut nb = Notebook::new(title, color, pattern, theme);
                        nb.folder = folder;
                        let id = nb.id.clone();
                        self.workspace.notebooks.push(nb);
                        self.try_open_notebook(id, None);
                        self.mark_dirty();
                    }
                    LibraryAction::RenameNotebook(id, new_name) => {
                        if !new_name.is_empty() {
                            if let Some(nb) =
                                self.workspace.notebooks.iter_mut().find(|n| n.id == id)
                            {
                                nb.title = new_name;
                                nb.updated_at = now_ms();
                                self.mark_dirty();
                            }
                        }
                    }
                    LibraryAction::DeleteNotebook(id) => {
                        if self.workspace.notebooks.len() > 1 {
                            if let Some(nb) = self.workspace.notebooks.iter().find(|n| n.id == id) {
                                let page_ids: Vec<String> = nb
                                    .sections
                                    .iter()
                                    .flat_map(|s| s.pages.iter().map(|p| p.id.clone()))
                                    .collect();
                                for pid in page_ids {
                                    self.history.clear(&pid);
                                }
                            }
                            self.unlocked_notebook_ids.remove(&id);
                            self.workspace.notebooks.retain(|n| n.id != id);
                            self.workspace.ensure_valid();
                            self.canvas_state.invalidate_stroke_cache();
                            self.sync_default_ink_for_page();
                            self.mark_dirty();
                        }
                    }
                    LibraryAction::PromptLockNotebook(id) => {
                        if let Some(nb) = self.workspace.notebooks.iter().find(|n| n.id == id) {
                            self.lock_modal = LockModalState {
                                is_open: true,
                                notebook_id: nb.id.clone(),
                                notebook_title: nb.title.clone(),
                                purpose: LockPromptPurpose::SetPassword,
                                password_buf: String::new(),
                                confirm_buf: String::new(),
                                error_msg: None,
                            };
                        }
                    }
                    LibraryAction::RemoveNotebookLock(id) => {
                        if let Some(nb) = self.workspace.notebooks.iter().find(|n| n.id == id) {
                            self.lock_modal = LockModalState {
                                is_open: true,
                                notebook_id: nb.id.clone(),
                                notebook_title: nb.title.clone(),
                                purpose: LockPromptPurpose::RemovePassword,
                                password_buf: String::new(),
                                confirm_buf: String::new(),
                                error_msg: None,
                            };
                        }
                    }
                    LibraryAction::ImportPdfAsNotebook => self.import_pdf_as_new_notebook(),
                    LibraryAction::BackupWorkspace => {
                        if let Some(path) = rfd::FileDialog::new()
                            .set_file_name("omninotes_backup.json")
                            .add_filter("JSON", &["json"])
                            .save_file()
                        {
                            if let Ok(bytes) = serde_json::to_vec_pretty(&self.workspace) {
                                if std::fs::write(&path, bytes).is_ok() {
                                    self.set_toast("Workspace backup saved");
                                }
                            }
                        }
                    }
                    LibraryAction::RestoreWorkspace => {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("JSON", &["json"])
                            .pick_file()
                        {
                            if let Ok(meta) = std::fs::metadata(&path) {
                                if meta.len() > MAX_BACKUP_BYTES as u64 {
                                    self.set_toast("Backup file exceeds 512 MB safety cap");
                                    return;
                                }
                            }
                            if let Ok(bytes) = std::fs::read(&path) {
                                if let Ok(mut ws) = serde_json::from_slice::<WorkspaceData>(&bytes) {
                                    ws.sanitize_after_import();
                                    self.workspace = ws;
                                    self.unlocked_notebook_ids.clear();
                                    self.history = PageHistory::default();
                                    self.canvas_state.pan = Vec2::ZERO;
                                    self.canvas_state.invalidate_stroke_cache();
                                    self.mark_dirty();
                                    self.set_toast("Workspace restored safely from backup");
                                } else {
                                    self.set_toast("Invalid backup JSON");
                                }
                            }
                        }
                    }
                    LibraryAction::ToggleUiTheme => {
                        self.workspace.settings.ui_theme = match self.workspace.settings.ui_theme {
                            UiTheme::Dark => UiTheme::Light,
                            UiTheme::Light => UiTheme::Dark,
                        };
                        self.mark_dirty();
                    }
                }
            }
            AppScreen::Editor => {
                let ui_theme = self.workspace.settings.ui_theme;
                let view_mode = self.workspace.settings.view_mode;
                let mut overlay_rects: Vec<Rect> = Vec::new();
                let mut overlay_hovered = false;

                if !self.is_focus_mode {
                    self.toolbar_state.last_ink_pen = self.last_ink_pen;
                    let (mut page_title, page_pattern, page_theme) = {
                        let p = self.active_page();
                        (p.title.clone(), p.pattern, p.theme)
                    };
                    let mut quick_colors = self.workspace.settings.quick_colors;
                    let quick_sizes = self.workspace.settings.quick_sizes;
                    let (hdr_act, hdr_rects) = show_editor_header(
                        ctx,
                        ui_theme,
                        &self.workspace.notebooks,
                        &self.workspace.open_notebook_tabs,
                        &self.workspace.active_notebook_id,
                        &mut page_title,
                        page_pattern,
                        page_theme,
                        &mut self.style,
                        self.shape_kind,
                        self.canvas_state.laser_trail_mode,
                        self.workspace.settings.auto_snap_shapes,
                        self.workspace.settings.scribble_to_erase,
                        self.workspace.settings.stroke_eraser_mode,
                        self.workspace.settings.auto_save,
                        self.dirty,
                        self.last_save_error.is_some(),
                        self.read_only_mode,
                        self.canvas_state.ruler_enabled,
                        self.canvas_state.zoom_window_open,
                        view_mode,
                        self.show_pages_panel,
                        self.show_ai_panel,
                        &mut quick_colors,
                        &quick_sizes,
                        &self.workspace.custom_elements,
                        &mut self.toolbar_state,
                    );
                    overlay_rects.extend(hdr_rects);
                    if quick_colors != self.workspace.settings.quick_colors {
                        self.workspace.settings.quick_colors = quick_colors;
                        self.mark_dirty();
                    }
                    if page_title != self.active_page().title {
                        let p = self.active_page_mut();
                        p.title = page_title;
                        p.touch();
                        self.mark_dirty();
                    }
                    self.handle_toolbar_action(hdr_act);

                    // Notebooks & Sections Sidebar
                    if self.show_sidebar {
                        let sb_act = show_notebook_sidebar(
                            ctx,
                            &self.workspace.notebooks,
                            &self.workspace.active_notebook_id,
                            &mut self.sidebar_state,
                        );
                        match sb_act {
                            SidebarAction::None => {}
                            SidebarAction::SelectNotebook(id) => self.try_open_notebook(id, None),
                            SidebarAction::SelectSection(sec_id) => {
                                self.active_nb_mut().active_section_id = sec_id;
                                self.canvas_state.pan = Vec2::ZERO;
                                self.canvas_state.invalidate_stroke_cache();
                                self.sync_default_ink_for_page();
                            }
                            SidebarAction::AddSection(name) => {
                                let new_sec = Section::new(
                                    name,
                                    Page::new(
                                        "Untitled Note",
                                        PaperPattern::Ruled,
                                        PaperTheme::White,
                                    ),
                                );
                                let id = new_sec.id.clone();
                                let nb = self.active_nb_mut();
                                nb.sections.push(new_sec);
                                nb.active_section_id = id;
                                self.canvas_state.pan = Vec2::ZERO;
                                self.canvas_state.invalidate_stroke_cache();
                                self.sync_default_ink_for_page();
                                self.mark_dirty();
                            }
                            SidebarAction::DeleteSection(sec_id) => {
                                let switched = {
                                    let nb = self.active_nb_mut();
                                    if nb.sections.len() > 1
                                        && nb.sections.iter().any(|s| s.id == sec_id)
                                    {
                                        let was_active = nb.active_section_id == sec_id;
                                        nb.sections.retain(|s| s.id != sec_id);
                                        if was_active {
                                            nb.active_section_id = nb.sections[0].id.clone();
                                        }
                                        Some(was_active)
                                    } else {
                                        None
                                    }
                                };
                                if let Some(was_active) = switched {
                                    if was_active {
                                        self.canvas_state.pan = Vec2::ZERO;
                                        self.canvas_state.invalidate_stroke_cache();
                                        self.sync_default_ink_for_page();
                                    }
                                    self.mark_dirty();
                                }
                            }
                            SidebarAction::SelectPage(sec_id, p_idx) => {
                                let nb = self.active_nb_mut();
                                nb.active_section_id = sec_id;
                                let sec = nb.active_section_mut();
                                sec.active_page_index =
                                    p_idx.min(sec.pages.len().saturating_sub(1));
                                self.canvas_state.pan = Vec2::ZERO;
                                self.canvas_state.invalidate_stroke_cache();
                                self.sync_default_ink_for_page();
                            }
                        }
                    }

                    // Spring-animated Pages Thumbnail & Outline Drawer (zero-copy borrow for 60fps on 500+ page PDFs)
                    let pages_w = self.pages_drawer_spring.value;
                    if pages_w >= 8.0 {
                        let nb_idx = self.active_nb_index();
                        let pg_act = {
                            let sec = self.workspace.notebooks[nb_idx].active_section();
                            show_pages_panel(
                                ctx,
                                pages_w,
                                &sec.pages,
                                &sec.page_groups,
                                sec.active_page_index,
                                &self.canvas_state.pdf_thumbs,
                                &mut self.pdf_renderer,
                                &mut self.pages_state,
                            )
                        };
                        match pg_act {
                            PagesPanelAction::None => {}
                            PagesPanelAction::SelectPage(idx) => {
                                self.active_nb_mut().active_section_mut().active_page_index = idx;
                                self.canvas_state.pan = Vec2::ZERO;
                                self.canvas_state.invalidate_stroke_cache();
                                self.sync_default_ink_for_page();
                            }
                            PagesPanelAction::DuplicatePage(idx) => {
                                let sec = self.active_nb_mut().active_section_mut();
                                if let Some(orig) = sec.pages.get(idx).cloned() {
                                    let mut copy = orig;
                                    copy.id = Uuid::new_v4().to_string();
                                    copy.title = format!("{} (Copy)", copy.title);
                                    copy.touch();
                                    sec.pages.insert(idx + 1, copy);
                                    sec.active_page_index = idx + 1;
                                    self.canvas_state.pan = Vec2::ZERO;
                                    self.canvas_state.invalidate_stroke_cache();
                                    self.mark_dirty();
                                }
                            }
                            PagesPanelAction::MoveUp(idx) => {
                                let sec = self.active_nb_mut().active_section_mut();
                                if idx > 0 && idx < sec.pages.len() {
                                    sec.pages.swap(idx, idx - 1);
                                    if sec.active_page_index == idx {
                                        sec.active_page_index -= 1;
                                    } else if sec.active_page_index == idx - 1 {
                                        sec.active_page_index += 1;
                                    }
                                    self.mark_dirty();
                                }
                            }
                            PagesPanelAction::MoveDown(idx) => {
                                let sec = self.active_nb_mut().active_section_mut();
                                if idx + 1 < sec.pages.len() {
                                    sec.pages.swap(idx, idx + 1);
                                    if sec.active_page_index == idx {
                                        sec.active_page_index += 1;
                                    } else if sec.active_page_index == idx + 1 {
                                        sec.active_page_index -= 1;
                                    }
                                    self.mark_dirty();
                                }
                            }
                            PagesPanelAction::TogglePin(idx) => {
                                let sec = self.active_nb_mut().active_section_mut();
                                if let Some(p) = sec.pages.get_mut(idx) {
                                    p.pinned = !p.pinned;
                                    p.touch();
                                    self.mark_dirty();
                                }
                            }
                            PagesPanelAction::DeletePage(idx) => {
                                let removed_id = {
                                    let sec = self.active_nb_mut().active_section_mut();
                                    if sec.pages.len() > 1 && idx < sec.pages.len() {
                                        if idx < sec.active_page_index {
                                            sec.active_page_index -= 1;
                                        }
                                        let removed = sec.pages.remove(idx);
                                        sec.page_groups.retain(|g| {
                                            sec.pages
                                                .iter()
                                                .any(|p| p.group_id.as_deref() == Some(&g.id))
                                        });
                                        if sec.active_page_index >= sec.pages.len() {
                                            sec.active_page_index = sec.pages.len() - 1;
                                        }
                                        Some(removed.id)
                                    } else {
                                        None
                                    }
                                };
                                if let Some(pid) = removed_id {
                                    self.history.clear(&pid);
                                    self.canvas_state.invalidate_stroke_cache();
                                    self.sync_default_ink_for_page();
                                    self.mark_dirty();
                                }
                            }
                            PagesPanelAction::DeleteSelectedPages(indices) => {
                                let mut removed_ids = Vec::new();
                                {
                                    let sec = self.active_nb_mut().active_section_mut();
                                    let remaining = sec.pages.len().saturating_sub(indices.len());
                                    if remaining >= 1 && !indices.is_empty() {
                                        let mut sorted = indices;
                                        sorted.sort_unstable();
                                        sorted.dedup();
                                        let mut removed_before_active = 0usize;
                                        for &idx in sorted.iter().rev() {
                                            if idx < sec.pages.len() && sec.pages.len() > 1 {
                                                if idx < sec.active_page_index {
                                                    removed_before_active += 1;
                                                }
                                                let rem = sec.pages.remove(idx);
                                                removed_ids.push(rem.id);
                                            }
                                        }
                                        sec.active_page_index = sec
                                            .active_page_index
                                            .saturating_sub(removed_before_active);
                                        if sec.active_page_index >= sec.pages.len() {
                                            sec.active_page_index = sec.pages.len() - 1;
                                        }
                                        // Prune empty groups
                                        sec.page_groups.retain(|g| {
                                            sec.pages
                                                .iter()
                                                .any(|p| p.group_id.as_deref() == Some(&g.id))
                                        });
                                    }
                                }
                                if !removed_ids.is_empty() {
                                    let count = removed_ids.len();
                                    for pid in removed_ids {
                                        self.history.clear(&pid);
                                    }
                                    self.canvas_state.pan = Vec2::ZERO;
                                    self.canvas_state.invalidate_stroke_cache();
                                    self.sync_default_ink_for_page();
                                    self.mark_dirty();
                                    self.set_toast(format!("Deleted {count} selected page(s)"));
                                }
                            }
                            PagesPanelAction::AddTagToPage(idx, tag) => {
                                let sec = self.active_nb_mut().active_section_mut();
                                if let Some(page) = sec.pages.get_mut(idx) {
                                    if !page.tags.iter().any(|t| t == &tag) {
                                        page.tags.push(tag);
                                        page.touch();
                                        self.mark_dirty();
                                    }
                                }
                            }
                            PagesPanelAction::RemoveTagFromPage(idx, tag) => {
                                let sec = self.active_nb_mut().active_section_mut();
                                if let Some(page) = sec.pages.get_mut(idx) {
                                    page.tags.retain(|t| t != &tag);
                                    page.touch();
                                    self.mark_dirty();
                                }
                            }
                            PagesPanelAction::ExportSelectedPdf(indices) => {
                                self.export_selected_pages_pdf_dialog(&indices);
                            }
                            PagesPanelAction::GroupSelectedPages {
                                indices,
                                name,
                                color,
                            } => {
                                let grp = PageGroup {
                                    id: Uuid::new_v4().to_string(),
                                    name: name.clone(),
                                    color,
                                    collapsed: false,
                                };
                                let sec = self.active_nb_mut().active_section_mut();
                                for &idx in &indices {
                                    if let Some(p) = sec.pages.get_mut(idx) {
                                        p.group_id = Some(grp.id.clone());
                                    }
                                }
                                sec.page_groups.push(grp);
                                self.mark_dirty();
                                self.set_toast(format!(
                                    "Grouped {} pages into '{}'",
                                    indices.len(),
                                    name
                                ));
                            }
                            PagesPanelAction::GroupAllPdfPages => {
                                let sec = self.active_nb_mut().active_section_mut();
                                let mut created = 0usize;
                                let mut by_name: std::collections::HashMap<String, String> =
                                    std::collections::HashMap::new();
                                for p in &mut sec.pages {
                                    if p.group_id.is_none() {
                                        if let Some(ref pdf) = p.pdf_backing {
                                            let gid = if let Some(existing) =
                                                by_name.get(&pdf.pdf_name)
                                            {
                                                existing.clone()
                                            } else {
                                                let col = GROUP_SWATCHES
                                                    [sec.page_groups.len() % GROUP_SWATCHES.len()];
                                                let g = PageGroup {
                                                    id: Uuid::new_v4().to_string(),
                                                    name: pdf.pdf_name.clone(),
                                                    color: col,
                                                    collapsed: false,
                                                };
                                                let id = g.id.clone();
                                                sec.page_groups.push(g);
                                                by_name.insert(pdf.pdf_name.clone(), id.clone());
                                                created += 1;
                                                id
                                            };
                                            p.group_id = Some(gid);
                                        }
                                    }
                                }
                                if created > 0 {
                                    self.mark_dirty();
                                    self.set_toast(format!("Grouped {created} PDF book(s)"));
                                }
                            }
                            PagesPanelAction::ToggleGroupCollapse(gid) => {
                                let sec = self.active_nb_mut().active_section_mut();
                                if let Some(g) = sec.page_groups.iter_mut().find(|g| g.id == gid) {
                                    g.collapsed = !g.collapsed;
                                    self.mark_dirty();
                                }
                            }
                            PagesPanelAction::RenameGroup(gid, new_name) => {
                                let sec = self.active_nb_mut().active_section_mut();
                                if let Some(g) = sec.page_groups.iter_mut().find(|g| g.id == gid) {
                                    g.name = new_name;
                                    self.mark_dirty();
                                }
                            }
                            PagesPanelAction::UngroupPages(gid) => {
                                let sec = self.active_nb_mut().active_section_mut();
                                for p in &mut sec.pages {
                                    if p.group_id.as_deref() == Some(&gid) {
                                        p.group_id = None;
                                    }
                                }
                                sec.page_groups.retain(|g| g.id != gid);
                                self.mark_dirty();
                            }
                            PagesPanelAction::DeleteGroupPages(gid) => {
                                let mut removed_ids = Vec::new();
                                {
                                    let sec = self.active_nb_mut().active_section_mut();
                                    let keep_count = sec
                                        .pages
                                        .iter()
                                        .filter(|p| p.group_id.as_deref() != Some(&gid))
                                        .count();
                                    if keep_count >= 1 {
                                        let removed_before_active = sec
                                            .pages
                                            .iter()
                                            .enumerate()
                                            .filter(|(i, p)| {
                                                *i < sec.active_page_index
                                                    && p.group_id.as_deref() == Some(&gid)
                                            })
                                            .count();
                                        for p in &sec.pages {
                                            if p.group_id.as_deref() == Some(&gid) {
                                                removed_ids.push(p.id.clone());
                                            }
                                        }
                                        sec.pages.retain(|p| p.group_id.as_deref() != Some(&gid));
                                        sec.page_groups.retain(|g| g.id != gid);
                                        sec.active_page_index = sec
                                            .active_page_index
                                            .saturating_sub(removed_before_active);
                                        if sec.active_page_index >= sec.pages.len() {
                                            sec.active_page_index = sec.pages.len() - 1;
                                        }
                                    }
                                }
                                if !removed_ids.is_empty() {
                                    for pid in removed_ids {
                                        self.history.clear(&pid);
                                    }
                                    self.canvas_state.pan = Vec2::ZERO;
                                    self.canvas_state.invalidate_stroke_cache();
                                    self.sync_default_ink_for_page();
                                    self.mark_dirty();
                                }
                            }
                            PagesPanelAction::ExportGroupPdf(gid) => {
                                let indices: Vec<usize> = self
                                    .active_nb()
                                    .active_section()
                                    .pages
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, p)| p.group_id.as_deref() == Some(&gid))
                                    .map(|(i, _)| i)
                                    .collect();
                                if !indices.is_empty() {
                                    self.export_selected_pages_pdf_dialog(&indices);
                                }
                            }
                            PagesPanelAction::AssignPageGroup(idx, maybe_gid) => {
                                let sec = self.active_nb_mut().active_section_mut();
                                if let Some(p) = sec.pages.get_mut(idx) {
                                    p.group_id = maybe_gid;
                                    self.mark_dirty();
                                }
                            }
                            PagesPanelAction::OpenAddPageModal => self.open_add_page_modal(),
                            PagesPanelAction::ImportPdf => self.import_pdf_into_current_notebook(),
                        }
                    }

                    // Spring-animated AI Second Brain Slide-over
                    let ai_w = self.ai_drawer_spring.value;
                    if ai_w >= 8.0 {
                        let mut page_clone = self.active_page().clone();
                        let mut host = self.workspace.settings.ollama_host.clone();
                        let mut allow_remote = self.workspace.settings.allow_remote_ollama;
                        let llama_srv = self.workspace.settings.llama_server_path.clone();
                        let llama_model = self.workspace.settings.llama_model_path.clone();
                        let mut llama_port = self.workspace.settings.llama_port;
                        let llama_running = self.llama_server.is_running();
                        let ai_act = show_ai_panel(
                            ctx,
                            ai_w,
                            &mut page_clone,
                            &mut host,
                            &mut allow_remote,
                            &llama_srv,
                            &llama_model,
                            &mut llama_port,
                            llama_running,
                            &mut self.ai_state,
                        );
                        if host != self.workspace.settings.ollama_host {
                            self.workspace.settings.ollama_host = host;
                            self.mark_dirty();
                        }
                        if allow_remote != self.workspace.settings.allow_remote_ollama {
                            self.workspace.settings.allow_remote_ollama = allow_remote;
                            self.mark_dirty();
                        }
                        if llama_port != self.workspace.settings.llama_port {
                            self.workspace.settings.llama_port = llama_port;
                            self.mark_dirty();
                        }
                        if page_clone.ai_transcription != self.active_page().ai_transcription {
                            *self.active_page_mut() = page_clone;
                            self.mark_dirty();
                        }
                        match ai_act {
                            AiPanelAction::None => {}
                            AiPanelAction::CheckOllama => {
                                self.ollama.check_models(
                                    &self.workspace.settings.ollama_host,
                                    self.workspace.settings.allow_remote_ollama,
                                );
                            }
                            AiPanelAction::AutoDetect => {
                                self.ai_state.status_message =
                                    "Scanning local AI servers...".to_string();
                                self.ollama.auto_detect(
                                    self.workspace.settings.allow_remote_ollama,
                                    self.workspace.settings.llama_port,
                                );
                            }
                            AiPanelAction::BrowseGgufModel => {
                                if let Some(path) = rfd::FileDialog::new()
                                    .add_filter("GGUF Model", &["gguf"])
                                    .pick_file()
                                {
                                    self.workspace.settings.llama_model_path =
                                        path.display().to_string();
                                    self.mark_dirty();
                                }
                            }
                            AiPanelAction::BrowseLlamaServerExe => {
                                if let Some(path) = rfd::FileDialog::new()
                                    .add_filter("llama-server Executable", &["exe"])
                                    .pick_file()
                                {
                                    self.workspace.settings.llama_server_path =
                                        path.display().to_string();
                                    self.mark_dirty();
                                }
                            }
                            AiPanelAction::StartLlamaServer => {
                                let srv = self.workspace.settings.llama_server_path.clone();
                                let mdl = self.workspace.settings.llama_model_path.clone();
                                let port = self.workspace.settings.llama_port;
                                match self
                                    .llama_server
                                    .start(Path::new(&srv), Path::new(&mdl), port)
                                {
                                    Ok(url) => {
                                        self.workspace.settings.ollama_host = url.clone();
                                        self.ai_state.ollama_connected = None;
                                        self.ai_state.status_message =
                                            format!("Starting llama.cpp on {url}...");
                                        self.llama_poll_attempts = 0;
                                        self.llama_poll_at =
                                            Some(Instant::now() + Duration::from_secs(1));
                                        self.ollama.check_models(&url, false);
                                        self.mark_dirty();
                                    }
                                    Err(err) => {
                                        self.ai_state.ollama_connected = Some(false);
                                        self.ai_state.status_message = err.clone();
                                        self.set_toast(err);
                                    }
                                }
                            }
                            AiPanelAction::StopLlamaServer => {
                                self.llama_server.stop();
                                self.llama_poll_at = None;
                                self.ai_state.ollama_connected = Some(false);
                                self.ai_state.status_message =
                                    "Stopped managed llama.cpp server".to_string();
                            }
                            AiPanelAction::RunMode(mode) => {
                                self.trigger_ai_request(Some(mode), None);
                            }
                            AiPanelAction::SendPrompt(prompt) => {
                                self.trigger_ai_request(None, Some(prompt));
                            }
                            AiPanelAction::StampTextToCanvas(text) => {
                                let before = PageContentState::capture(self.active_page());
                                let page = self.active_page_mut();
                                let pal = page.theme.palette();
                                let layer_id = page.active_layer_id.clone();
                                page.text_blocks.push(TextBlock {
                                    id: Uuid::new_v4().to_string(),
                                    layer_id,
                                    x: 90.0,
                                    y: 120.0,
                                    width: 340.0,
                                    height: 120.0,
                                    text,
                                    font_size: 14.5,
                                    color: pal.default_ink,
                                });
                                page.touch();
                                let pid = page.id.clone();
                                self.history.push(&pid, before);
                                self.mark_dirty();
                                self.set_toast("Stamped AI output onto canvas");
                            }
                            AiPanelAction::ImportFlashcardsFromText(text) => {
                                let cards = parse_flashcards_from_ai_text(&text);
                                if cards.is_empty() {
                                    self.set_toast("No Q:/A: pairs found to import");
                                } else {
                                    let count = cards.len();
                                    self.active_nb_mut().flashcards.extend(cards);
                                    self.close_major_modals();
                                    self.flashcards_state.is_open = true;
                                    self.flashcards_state.reset_practice_session();
                                    self.mark_dirty();
                                    self.set_toast(format!("Added {count} flashcards to deck"));
                                }
                            }
                            AiPanelAction::OpenMcpHub => {
                                self.close_major_modals();
                                self.mcp_modal.is_open = true;
                            }
                            AiPanelAction::Close => self.show_ai_panel = false,
                        }
                    }
                }

                // Docked bottom status & navigation strip (zero floating overlap over canvas)
                if !self.is_focus_mode {
                    let (page_idx, page_count, stroke_count, has_pdf) = {
                        let sec = self.active_nb().active_section();
                        let cur = &sec.pages[sec.active_page_index.min(sec.pages.len() - 1)];
                        (
                            sec.active_page_index,
                            sec.pages.len(),
                            cur.strokes.len(),
                            cur.pdf_backing
                                .as_ref()
                                .is_some_and(|p| !p.extracted_text.is_empty()),
                        )
                    };

                    // Prefetch adjacent PDF pages around current index for zero-lag page flipping
                    {
                        let nb_idx = self.active_nb_index();
                        let sec = self.workspace.notebooks[nb_idx].active_section();
                        for adj in [page_idx.saturating_sub(1), page_idx + 1] {
                            if adj != page_idx {
                                if let Some(adj_page) = sec.pages.get(adj) {
                                    if let Some(ref pdf) = adj_page.pdf_backing {
                                        if let Some(ref file) = pdf.pdf_file {
                                            let key = (file.clone(), pdf.page_index);
                                            if !self.canvas_state.pdf_textures.contains_key(&key) {
                                                self.pdf_renderer.request_page(
                                                    file.clone(),
                                                    pdf.page_index,
                                                    1400,
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    egui::TopBottomPanel::bottom("editor_status_footer")
                        .exact_height(28.0)
                        .frame(
                            egui::Frame::new()
                                .fill(ctx.style().visuals.panel_fill)
                                .stroke(ctx.style().visuals.widgets.noninteractive.bg_stroke)
                                .inner_margin(Margin::symmetric(12, 3)),
                        )
                        .show(ctx, |ui| {
                            ui.horizontal(|ui| {
                                if ui
                                    .add_enabled(page_idx > 0, egui::Button::new("<").frame(false))
                                    .clicked()
                                {
                                    self.navigate_page_delta(-1);
                                }
                                ui.label(
                                    RichText::new(format!("Page {} of {}", page_idx + 1, page_count))
                                        .size(11.5),
                                );
                                if ui
                                    .add_enabled(
                                        page_idx + 1 < page_count,
                                        egui::Button::new(">").frame(false),
                                    )
                                    .clicked()
                                {
                                    self.navigate_page_delta(1);
                                }
                                if has_pdf
                                    && ui
                                        .selectable_label(
                                            self.canvas_state.show_pdf_text,
                                            "PDF Text",
                                        )
                                        .clicked()
                                {
                                    self.canvas_state.show_pdf_text =
                                        !self.canvas_state.show_pdf_text;
                                }

                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.add(egui::Button::new("Reset").frame(false)).clicked() {
                                        self.canvas_state.reset_view();
                                    }
                                    if ui.add(egui::Button::new("+").frame(false)).clicked() {
                                        let p = self.active_page();
                                        let page_size = Vec2::new(p.width, p.height);
                                        let v_rect = Rect::from_min_size(
                                            Pos2::ZERO,
                                            self.canvas_state.last_viewport_size,
                                        );
                                        let next_z = self.canvas_state.zoom + 0.1;
                                        self.canvas_state.zoom_around_screen_pos(
                                            next_z,
                                            v_rect.center(),
                                            v_rect,
                                            page_size,
                                            view_mode,
                                        );
                                    }
                                    ui.label(
                                        RichText::new(format!(
                                            "{:.0}%",
                                            self.canvas_state.zoom * 100.0
                                        ))
                                        .size(11.5),
                                    );
                                    if ui.add(egui::Button::new("-").frame(false)).clicked() {
                                        let p = self.active_page();
                                        let page_size = Vec2::new(p.width, p.height);
                                        let v_rect = Rect::from_min_size(
                                            Pos2::ZERO,
                                            self.canvas_state.last_viewport_size,
                                        );
                                        let next_z = self.canvas_state.zoom - 0.1;
                                        self.canvas_state.zoom_around_screen_pos(
                                            next_z,
                                            v_rect.center(),
                                            v_rect,
                                            page_size,
                                            view_mode,
                                        );
                                    }
                                    ui.separator();
                                    ui.label(
                                        RichText::new(format!("{stroke_count} strokes"))
                                            .size(11.0)
                                            .weak(),
                                    );
                                });
                            });
                        });
                } else {
                    // Focus mode exit pill (bottom-right)
                    let (cap_bg, cap_border) = capsule_colors(ui_theme);
                    let exit_pill = egui::Area::new(egui::Id::new("focus_exit_pill"))
                        .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-16.0, -16.0))
                        .order(egui::Order::Foreground)
                        .show(ctx, |ui| {
                            egui::Frame::new()
                                .fill(cap_bg)
                                .stroke(Stroke::new(1.0_f32, cap_border))
                                .corner_radius(CornerRadius::same(16))
                                .inner_margin(Margin::symmetric(10, 5))
                                .show(ui, |ui| {
                                    if ui.button("Exit Focus (F11)").clicked() {
                                        self.is_focus_mode = false;
                                    }
                                });
                        });
                    overlay_rects.push(exit_pill.response.rect);
                    if exit_pill.response.hovered() {
                        overlay_hovered = true;
                    }
                }

                // Canvas rect remaining after top header, docked footer, and open side drawers
                let canvas_rect = ctx.available_rect();

                // Goodnotes-style floating Undo / Redo pill anchored top-left over the canvas
                if !self.is_focus_mode {
                    let page_id = self.active_page().id.clone();
                    let can_undo = self.history.can_undo(&page_id);
                    let can_redo = self.history.can_redo(&page_id);
                    let (ur_act, ur_rect) =
                        show_floating_undo_redo_pill(ctx, canvas_rect, ui_theme, can_undo, can_redo);
                    overlay_rects.push(ur_rect);
                    if let Some(a) = ur_act {
                        self.handle_toolbar_action(a);
                    }
                }

                let pointer_pos = ctx.input(|i| i.pointer.interact_pos());
                let pointer_over_overlay = pointer_pos
                    .is_some_and(|p| overlay_rects.iter().any(|r| r.contains(p)));
                overlay_hovered |= pointer_over_overlay;

                // Only close floating Stickers / Tools / Color Wheel / Pen Settings popovers when clicking directly on canvas outside all overlays
                if !overlay_hovered
                    && self.toolbar_state.any_popover_open()
                    && ctx.input(|i| i.pointer.primary_pressed())
                {
                    if let Some(p) = pointer_pos {
                        if canvas_rect.contains(p) {
                            self.toolbar_state.close_popover();
                        }
                    }
                }

                // Main Stylus Canvas
                let overlay_blocks_canvas =
                    overlay_hovered && !self.canvas_state.has_active_gesture();
                let modal_open =
                    self.any_modal_open() || overlay_blocks_canvas || self.pdf_import_status.is_some();
                let scribble_erase = self.workspace.settings.scribble_to_erase;
                let auto_snap = self.workspace.settings.auto_snap_shapes;
                let stroke_eraser = self.workspace.settings.stroke_eraser_mode;
                let read_only = self.read_only_mode;

                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::new()
                            .fill(ctx.style().visuals.extreme_bg_color)
                            .inner_margin(Margin::ZERO),
                    )
                    .show(ctx, |ui| {
                        let tl_progress = if self.timelapse_state.is_open {
                            Some(self.timelapse_state.progress)
                        } else {
                            None
                        };

                        let zoom_ink_style = self.zoom_ink_style();
                        let nb_idx = self.active_nb_index();
                        let ev = {
                            let sec = self.workspace.notebooks[nb_idx].active_section_mut();
                            let p_idx = sec.active_page_index.min(sec.pages.len() - 1);
                            show_stylus_canvas(
                                ctx,
                                ui,
                                &mut sec.pages[p_idx],
                                &self.style,
                                &zoom_ink_style,
                                self.shape_kind,
                                view_mode,
                                auto_snap,
                                scribble_erase,
                                stroke_eraser,
                                read_only,
                                modal_open,
                                tl_progress,
                                &mut self.history,
                                &mut self.canvas_state,
                                &mut self.pdf_renderer,
                            )
                        };
                        match ev {
                            CanvasEvent::None => {}
                            CanvasEvent::Mutated => {
                                self.active_nb_mut().updated_at = now_ms();
                                self.mark_dirty();
                            }
                            CanvasEvent::Toast(msg) => {
                                self.active_nb_mut().updated_at = now_ms();
                                self.mark_dirty();
                                self.set_toast(msg);
                            }
                            CanvasEvent::SaveCustomElement(strokes) => {
                                let name = format!(
                                    "Element #{}",
                                    self.workspace.custom_elements.len() + 1
                                );
                                self.workspace.custom_elements.push(CustomElement {
                                    id: Uuid::new_v4().to_string(),
                                    name: name.clone(),
                                    strokes,
                                });
                                self.mark_dirty();
                                self.set_toast(format!("Saved '{name}' to Elements"));
                            }
                            CanvasEvent::RelinkPdf(pdf_name) => {
                                self.relink_pdf_for_active_notebook(&pdf_name);
                            }
                            CanvasEvent::RetryPdfRender(file) => {
                                self.pdf_renderer.clear_file(&file);
                                self.canvas_state.pdf_textures.retain(|(f, _), _| f != &file);
                                self.canvas_state.pdf_thumbs.retain(|(f, _), _| f != &file);
                                ctx.request_repaint();
                            }
                            CanvasEvent::NextPage => {
                                self.navigate_page_delta(1);
                            }
                            CanvasEvent::PrevPage => {
                                self.navigate_page_delta(-1);
                            }
                        }
                    });
            }
        }

        // Floating Panels & Modals
        if self.screen == AppScreen::Editor {
            if self.show_layers {
                let mut page_clone = self.active_page().clone();
                let before = PageContentState::capture(&page_clone);
                let prev_layer_count = page_clone.layers.len();
                let prev_vis_lock: Vec<(String, bool, bool)> = page_clone
                    .layers
                    .iter()
                    .map(|l| (l.id.clone(), l.visible, l.locked))
                    .collect();
                if show_layers_window(ctx, &mut page_clone, &mut self.show_layers) {
                    let structural = page_clone.layers.len() != prev_layer_count;
                    let vis_lock_changed = page_clone
                        .layers
                        .iter()
                        .map(|l| (l.id.clone(), l.visible, l.locked))
                        .collect::<Vec<_>>()
                        != prev_vis_lock;
                    let pid = page_clone.id.clone();
                    if structural {
                        self.history.push(&pid, before);
                    }
                    if structural || vis_lock_changed {
                        self.canvas_state.selection.clear();
                    }
                    self.canvas_state.invalidate_stroke_cache();
                    *self.active_page_mut() = page_clone;
                    self.mark_dirty();
                }
            }

            if self.timelapse_state.is_open {
                let stroke_count = self.active_page().strokes.len();
                show_timelapse_window(ctx, stroke_count, &mut self.timelapse_state);
            }

            if self.flashcards_state.is_open {
                let mut nb_clone = self.active_nb().clone();
                if show_flashcards_modal(ctx, &mut nb_clone, &mut self.flashcards_state) {
                    *self.active_nb_mut() = nb_clone;
                    self.mark_dirty();
                }
            }

            if self.show_history_modal {
                let page_snapshot = self.active_page().clone();
                let hist_act = show_history_modal(
                    ctx,
                    &page_snapshot,
                    &mut self.show_history_modal,
                    &mut self.history_label_buf,
                );
                match hist_act {
                    HistoryModalAction::None => {}
                    HistoryModalAction::CreateSnapshot(label) => {
                        let page_ref = self.active_page().clone();
                        if let Ok(json) = page_ref.snapshot_json() {
                            let snap = PageSnapshot {
                                id: Uuid::new_v4().to_string(),
                                timestamp: now_ms(),
                                label,
                                stroke_count: page_ref.strokes.len(),
                                page_json: json,
                            };
                            self.active_page_mut().snapshots.push(snap);
                            self.mark_dirty();
                            self.set_toast("Saved page snapshot");
                        }
                    }
                    HistoryModalAction::RestoreSnapshot(snap_id) => {
                        let existing_snaps = self.active_page().snapshots.clone();
                        let current_page_id = self.active_page().id.clone();
                        if let Some(found) = existing_snaps.iter().find(|s| s.id == snap_id) {
                            if let Ok(mut restored) = serde_json::from_str::<Page>(&found.page_json) {
                                let before = PageContentState::capture(self.active_page());
                                restored.id = current_page_id.clone();
                                restored.snapshots = existing_snaps;
                                restored.touch();
                                *self.active_page_mut() = restored;
                                self.history.push(&current_page_id, before);
                                self.canvas_state.invalidate_stroke_cache();
                                self.sync_default_ink_for_page();
                                self.mark_dirty();
                                self.set_toast("Restored page snapshot");
                            }
                        }
                    }
                    HistoryModalAction::DeleteSnapshot(snap_id) => {
                        self.active_page_mut()
                            .snapshots
                            .retain(|s| s.id != snap_id);
                        self.mark_dirty();
                    }
                }
            }
        }

        // Password Lock / Unlock Modal
        self.show_lock_modal(ctx);

        // Add Page Modal
        match show_add_page_modal(ctx, &mut self.add_page_modal) {
            AddPageAction::None => {}
            AddPageAction::Create {
                title,
                pattern,
                theme,
                after_current,
            } => {
                let page = Page::new(title, pattern, theme);
                let sec = self.active_nb_mut().active_section_mut();
                let insert_idx = if after_current {
                    (sec.active_page_index + 1).min(sec.pages.len())
                } else {
                    sec.pages.len()
                };
                sec.pages.insert(insert_idx, page);
                sec.active_page_index = insert_idx;
                self.screen = AppScreen::Editor;
                self.canvas_state.pan = Vec2::ZERO;
                self.canvas_state.invalidate_stroke_cache();
                self.sync_default_ink_for_page();
                self.mark_dirty();
            }
            AddPageAction::ImportPdf => self.import_pdf_into_current_notebook(),
        }

        // MCP Hub Modal
        match show_mcp_modal(ctx, &self.builtin_tools, &mut self.mcp_modal) {
            McpModalAction::None => {}
            McpModalAction::RunTool {
                tool_name,
                args_json,
                server_name,
            } => {
                if server_name == "Omninotes Core" {
                    match execute_builtin_tool(
                        &tool_name,
                        &args_json,
                        &self.workspace.notebooks,
                        &self.workspace.active_notebook_id,
                    ) {
                        BuiltInOutcome::Immediate(rec) => self.mcp_modal.history.push(rec),
                        BuiltInOutcome::CreatePage { page, record } => {
                            let sec = self.active_nb_mut().active_section_mut();
                            sec.pages.push(*page);
                            sec.active_page_index = sec.pages.len() - 1;
                            self.canvas_state.pan = Vec2::ZERO;
                            self.canvas_state.invalidate_stroke_cache();
                            self.sync_default_ink_for_page();
                            self.mark_dirty();
                            self.mcp_modal.history.push(record);
                        }
                        BuiltInOutcome::AsyncWebFetch(url) => {
                            self.mcp_worker.fetch_url(&url);
                        }
                    }
                } else if let Some(srv) = self
                    .mcp_modal
                    .servers
                    .iter()
                    .find(|s| s.endpoint == server_name || s.name == server_name)
                {
                    self.mcp_worker.call_remote_tool(
                        &srv.endpoint,
                        &srv.name,
                        &tool_name,
                        &args_json,
                    );
                }
            }
            McpModalAction::AddServer { name, endpoint } => {
                let srv = create_server_config(&name, &endpoint);
                let id = srv.id.clone();
                self.mcp_modal.servers.push(srv);
                let _ = save_mcp_servers(&self.mcp_modal.servers);
                self.mcp_worker.ping_server(&id, &endpoint);
            }
            McpModalAction::PingServer { id, endpoint } => {
                self.mcp_worker.ping_server(&id, &endpoint);
            }
            McpModalAction::RemoveServer(id) => {
                self.mcp_modal.servers.retain(|s| s.id != id);
                let _ = save_mcp_servers(&self.mcp_modal.servers);
            }
        }

        // Command Palette
        const COMMANDS: &[CommandEntry] = &[
            CommandEntry { id: "add_page", label: "Add New Page with Template", category: "Page", shortcut: "Ctrl+Shift+N" },
            CommandEntry { id: "toggle_pages", label: "Toggle Pages Thumbnail & Outline Drawer", category: "View", shortcut: "Ctrl+P" },
            CommandEntry { id: "toggle_sidebar", label: "Toggle Notebooks & Sections", category: "View", shortcut: "Ctrl+B" },
            CommandEntry { id: "toggle_flashcards", label: "Open Study Flashcards Deck", category: "Study", shortcut: "" },
            CommandEntry { id: "toggle_ruler", label: "Toggle Precision Straightedge Ruler", category: "Tools", shortcut: "" },
            CommandEntry { id: "toggle_zoom_box", label: "Toggle Precision Zoom Writing Box", category: "Tools", shortcut: "Ctrl+Shift+M" },
            CommandEntry { id: "toggle_read_only", label: "Toggle Read-Only Annotation Lock", category: "View", shortcut: "" },
            CommandEntry { id: "toggle_ai", label: "Toggle Local AI Assistant", category: "AI", shortcut: "" },
            CommandEntry { id: "toggle_mcp", label: "Open Model Context Protocol Hub", category: "Tools", shortcut: "" },
            CommandEntry { id: "toggle_layers", label: "Toggle Canvas Layers", category: "Canvas", shortcut: "" },
            CommandEntry { id: "toggle_timelapse", label: "Stroke Time-Lapse Replay", category: "Canvas", shortcut: "" },
            CommandEntry { id: "toggle_history", label: "Page Version Snapshots", category: "Page", shortcut: "" },
            CommandEntry { id: "export_pdf", label: "Export Notebook as Vector PDF", category: "Export", shortcut: "" },
            CommandEntry { id: "export_svg", label: "Export Current Page as SVG", category: "Export", shortcut: "" },
            CommandEntry { id: "export_png", label: "Export Current Page as PNG", category: "Export", shortcut: "" },
            CommandEntry { id: "export_md", label: "Export Current Page as Markdown", category: "Export", shortcut: "" },
            CommandEntry { id: "import_pdf", label: "Import PDF Document Pages", category: "Import", shortcut: "" },
            CommandEntry { id: "toggle_focus", label: "Toggle Distraction-Free Focus Mode", category: "View", shortcut: "F11" },
            CommandEntry { id: "toggle_theme", label: "Toggle Light / Dark UI Theme", category: "View", shortcut: "" },
            CommandEntry { id: "reset_zoom", label: "Reset Canvas Zoom & Pan", category: "View", shortcut: "Ctrl+0" },
            CommandEntry { id: "clear_page", label: "Clear All Ink & Blocks on Page", category: "Page", shortcut: "" },
            CommandEntry { id: "library", label: "Back to Notebook Library Shelf", category: "Navigation", shortcut: "" },
        ];
        if let Some(cmd_id) = show_command_palette(ctx, COMMANDS, &mut self.cmd_palette) {
            self.execute_command(cmd_id);
        }

        // PDF Book Import Progress Modal
        if let Some((cur, tot, ref fname)) = self.pdf_import_status {
            egui::Area::new(egui::Id::new("pdf_import_progress_modal"))
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(ctx.style().visuals.window_fill)
                        .stroke(Stroke::new(1.0_f32, ACCENT))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(Margin::same(18))
                        .show(ui, |ui| {
                            ui.set_min_width(300.0);
                            ui.label(RichText::new("Importing PDF Book").strong().size(14.5));
                            ui.label(RichText::new(fname).size(12.0).weak());
                            ui.add_space(8.0);
                            let frac = if tot > 0 {
                                (cur as f32 / tot as f32).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            ui.add(egui::ProgressBar::new(frac).animate(true).show_percentage());
                            let status = if tot > 0 {
                                format!("Parsing page {cur} of {tot}...")
                            } else {
                                "Opening PDF document...".to_string()
                            };
                            ui.add_space(4.0);
                            ui.label(RichText::new(status).size(11.5).weak());
                        });
                });
        }

        // Toast Notification Pill (top-right edge so it never overlaps center writing canvas)
        if let Some((msg, since)) = &self.toast {
            if since.elapsed() < Duration::from_secs(3) {
                let text = msg.clone();
                egui::Area::new(egui::Id::new("omninotes_toast"))
                    .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-16.0, 92.0))
                    .order(egui::Order::Foreground)
                    .show(ctx, |ui| {
                        let (toast_bg, toast_border) = capsule_colors(self.workspace.settings.ui_theme);
                        egui::Frame::new()
                            .fill(toast_bg)
                            .stroke(Stroke::new(1.0_f32, toast_border))
                            .corner_radius(CornerRadius::same(14))
                            .inner_margin(Margin::symmetric(14, 6))
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(text).color(ui.visuals().text_color()).size(12.5),
                                    )
                                    .extend(),
                                );
                            });
                    });
            } else {
                self.toast = None;
            }
        }
    }

    fn on_exit(&mut self) {
        self.llama_server.stop();
        let _ = save_workspace(&self.workspace);
    }
}

fn apply_tool_selection(
    style: &mut StrokeStyle,
    last_ink_pen: &mut PenType,
    tool_sizes: &mut HashMap<PenType, f32>,
    next_pen: PenType,
) {
    if style.pen_type.is_ink_tool()
        || style.pen_type == PenType::Eraser
        || style.pen_type == PenType::Shape
    {
        tool_sizes.insert(style.pen_type, style.size);
    }
    style.pen_type = next_pen;
    if next_pen.is_ink_tool() {
        *last_ink_pen = next_pen;
    }
    if next_pen.is_ink_tool() || next_pen == PenType::Eraser {
        style.size = tool_sizes
            .get(&next_pen)
            .copied()
            .unwrap_or_else(|| next_pen.default_size());
    } else if next_pen == PenType::Shape {
        style.size = tool_sizes
            .get(&PenType::Shape)
            .copied()
            .unwrap_or_else(|| tool_sizes.get(last_ink_pen).copied().unwrap_or(3.5));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_selection_preserves_last_ink_pen_and_per_tool_sizes() {
        let mut style = StrokeStyle::default();
        let mut last_ink_pen = PenType::Fountain;
        let mut tool_sizes = HashMap::new();

        apply_tool_selection(&mut style, &mut last_ink_pen, &mut tool_sizes, PenType::Ballpoint);
        style.size = 5.5;
        apply_tool_selection(&mut style, &mut last_ink_pen, &mut tool_sizes, PenType::Eraser);
        assert_eq!(last_ink_pen, PenType::Ballpoint);
        assert_eq!(style.size, PenType::Eraser.default_size());
        style.size = 30.0;

        let restore_pen = last_ink_pen;
        apply_tool_selection(&mut style, &mut last_ink_pen, &mut tool_sizes, restore_pen);
        assert_eq!(style.pen_type, PenType::Ballpoint);
        assert_eq!(style.size, 5.5);

        apply_tool_selection(&mut style, &mut last_ink_pen, &mut tool_sizes, PenType::Eraser);
        assert_eq!(style.size, 30.0);

        apply_tool_selection(&mut style, &mut last_ink_pen, &mut tool_sizes, PenType::Shape);
        assert_eq!(style.size, 5.5);
    }

    #[test]
    fn shape_after_eraser_uses_normal_stroke_width() {
        let mut style = StrokeStyle::default();
        let mut last_ink_pen = PenType::Fountain;
        let mut tool_sizes = HashMap::new();

        apply_tool_selection(&mut style, &mut last_ink_pen, &mut tool_sizes, PenType::Eraser);
        style.size = 30.0;
        apply_tool_selection(&mut style, &mut last_ink_pen, &mut tool_sizes, PenType::Shape);
        assert_eq!(style.pen_type, PenType::Shape);
        assert!((style.size - 3.5).abs() < 0.01);
    }

    #[test]
    fn tool_selection_updates_last_ink_pen_without_header_render() {
        let mut style = StrokeStyle::default();
        let mut last_ink_pen = PenType::Fountain;
        let mut tool_sizes = HashMap::new();

        apply_tool_selection(&mut style, &mut last_ink_pen, &mut tool_sizes, PenType::Brush);
        assert_eq!(last_ink_pen, PenType::Brush);
        apply_tool_selection(&mut style, &mut last_ink_pen, &mut tool_sizes, PenType::Highlighter);
        assert_eq!(last_ink_pen, PenType::Highlighter);
        apply_tool_selection(&mut style, &mut last_ink_pen, &mut tool_sizes, PenType::Eraser);
        assert_eq!(last_ink_pen, PenType::Highlighter);
    }
}
