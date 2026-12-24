use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::engine::security::is_loopback_host_url;

pub const MAX_OPEN_NOTEBOOK_TABS: usize = 5;

pub fn now_ms() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

pub fn format_ts_short(ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ms)
        .map(|ts| {
            ts.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%b %d, %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| "Recently".to_string())
}

pub fn format_ts_full(ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ms)
        .map(|ts| {
            ts.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%b %d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_default()
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
    #[serde(default)]
    pub time_ms: u64,
}

impl Point {
    pub fn new(x: f32, y: f32, pressure: f32, time_ms: u64) -> Self {
        Self {
            x: if x.is_finite() { x } else { 0.0 },
            y: if y.is_finite() { y } else { 0.0 },
            pressure: if pressure.is_finite() {
                pressure.clamp(0.05, 1.0)
            } else {
                0.5
            },
            time_ms,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum PenType {
    Ballpoint,
    Fountain,
    Calligraphy,
    Brush,
    Highlighter,
    Eraser,
    Lasso,
    Shape,
    Tape,
    Laser,
    Text,
    Code,
    Pan,
}

impl PenType {
    pub fn is_ink_tool(self) -> bool {
        matches!(
            self,
            PenType::Ballpoint
                | PenType::Fountain
                | PenType::Calligraphy
                | PenType::Brush
                | PenType::Highlighter
        )
    }

    pub fn default_size(self) -> f32 {
        match self {
            PenType::Ballpoint => 3.0,
            PenType::Fountain => 4.2,
            PenType::Calligraphy => 6.0,
            PenType::Brush => 8.0,
            PenType::Highlighter => 18.0,
            PenType::Eraser => 16.0,
            _ => 3.5,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum ShapeKind {
    Line,
    Arrow,
    Rectangle,
    Circle,
    Triangle,
}

impl ShapeKind {
    pub fn label(self) -> &'static str {
        match self {
            ShapeKind::Line => "Line",
            ShapeKind::Arrow => "Arrow",
            ShapeKind::Rectangle => "Rectangle",
            ShapeKind::Circle => "Circle",
            ShapeKind::Triangle => "Triangle",
        }
    }

    pub const ALL: [ShapeKind; 5] = [
        ShapeKind::Line,
        ShapeKind::Arrow,
        ShapeKind::Rectangle,
        ShapeKind::Circle,
        ShapeKind::Triangle,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StrokeStyle {
    pub pen_type: PenType,
    pub color: [u8; 4],
    pub size: f32,
    pub opacity: f32,
}

impl Default for StrokeStyle {
    fn default() -> Self {
        Self {
            pen_type: PenType::Fountain,
            color: [24, 32, 48, 255],
            size: 3.5,
            opacity: 1.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Stroke {
    pub id: String,
    pub layer_id: String,
    pub points: Vec<Point>,
    pub style: StrokeStyle,
    pub created_at: i64,
}

impl Stroke {
    pub fn new(layer_id: impl Into<String>, points: Vec<Point>, style: StrokeStyle) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            layer_id: layer_id.into(),
            points,
            style,
            created_at: now_ms(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum PaperPattern {
    Blank,
    Ruled,
    Grid,
    Dotted,
    Cornell,
    Isometric,
    Music,
    DailyJournal,
    MeetingNotes,
    LectureNotes,
    CodeSplit,
}

impl PaperPattern {
    pub const ALL: [PaperPattern; 11] = [
        PaperPattern::Blank,
        PaperPattern::Ruled,
        PaperPattern::Grid,
        PaperPattern::Dotted,
        PaperPattern::Cornell,
        PaperPattern::Isometric,
        PaperPattern::Music,
        PaperPattern::DailyJournal,
        PaperPattern::MeetingNotes,
        PaperPattern::LectureNotes,
        PaperPattern::CodeSplit,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PaperPattern::Blank => "Blank Canvas",
            PaperPattern::Ruled => "College Ruled",
            PaperPattern::Grid => "Square Grid",
            PaperPattern::Dotted => "Bullet Dot Grid",
            PaperPattern::Cornell => "Cornell Notes",
            PaperPattern::Isometric => "Isometric Grid",
            PaperPattern::Music => "Music Manuscript",
            PaperPattern::DailyJournal => "Daily Reflection",
            PaperPattern::MeetingNotes => "Meeting Minutes",
            PaperPattern::LectureNotes => "Lecture Notes",
            PaperPattern::CodeSplit => "Code & Ink Split",
        }
    }

    pub fn category(self) -> &'static str {
        match self {
            PaperPattern::Blank
            | PaperPattern::Ruled
            | PaperPattern::Grid
            | PaperPattern::Dotted => "Standard",
            PaperPattern::Cornell
            | PaperPattern::DailyJournal
            | PaperPattern::MeetingNotes
            | PaperPattern::LectureNotes
            | PaperPattern::CodeSplit => "Productivity & Study",
            PaperPattern::Isometric | PaperPattern::Music => "Specialized",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum PaperTheme {
    White,
    Ivory,
    LegalYellow,
    DarkSlate,
    OledBlack,
}

#[derive(Debug, Clone, Copy)]
pub struct PaperThemePalette {
    pub bg: [u8; 4],
    pub line: [u8; 4],
    pub accent: [u8; 4],
    pub default_ink: [u8; 4],
    pub is_dark: bool,
}

impl PaperTheme {
    pub const ALL: [PaperTheme; 5] = [
        PaperTheme::White,
        PaperTheme::Ivory,
        PaperTheme::LegalYellow,
        PaperTheme::DarkSlate,
        PaperTheme::OledBlack,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PaperTheme::White => "Clean White",
            PaperTheme::Ivory => "Warm Ivory",
            PaperTheme::LegalYellow => "Legal Yellow",
            PaperTheme::DarkSlate => "Dark Slate",
            PaperTheme::OledBlack => "OLED Black",
        }
    }

    pub fn palette(self) -> PaperThemePalette {
        match self {
            PaperTheme::White => PaperThemePalette {
                bg: [255, 255, 255, 255],
                line: [219, 228, 240, 255],
                accent: [244, 114, 134, 255],
                default_ink: [24, 32, 48, 255],
                is_dark: false,
            },
            PaperTheme::Ivory => PaperThemePalette {
                bg: [255, 252, 240, 255],
                line: [228, 224, 212, 255],
                accent: [208, 128, 114, 255],
                default_ink: [16, 15, 15, 255],
                is_dark: false,
            },
            PaperTheme::LegalYellow => PaperThemePalette {
                bg: [254, 247, 198, 255],
                line: [222, 210, 140, 255],
                accent: [190, 96, 84, 255],
                default_ink: [28, 27, 26, 255],
                is_dark: false,
            },
            PaperTheme::DarkSlate => PaperThemePalette {
                bg: [28, 27, 26, 255],
                line: [52, 51, 49, 255],
                accent: [218, 112, 44, 255],
                default_ink: [232, 228, 218, 255],
                is_dark: true,
            },
            PaperTheme::OledBlack => PaperThemePalette {
                bg: [7, 8, 12, 255],
                line: [32, 36, 48, 255],
                accent: [99, 102, 241, 255],
                default_ink: [244, 244, 248, 255],
                is_dark: true,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TextBlock {
    pub id: String,
    pub layer_id: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub text: String,
    pub font_size: f32,
    pub color: [u8; 4],
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CodeBlock {
    pub id: String,
    pub layer_id: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub language: String,
    pub code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ImageElement {
    pub id: String,
    pub layer_id: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub base64_data: String,
    pub name: String,
}

/// Notability-style active-recall study tape strip that hides notes until tapped.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TapeStrip {
    pub id: String,
    pub layer_id: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub color: [u8; 4],
    pub revealed: bool,
    #[serde(default)]
    pub label: String,
}

/// GoodNotes-style stickers & sticky note elements.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum StickerKind {
    StickyNoteYellow,
    StickyNoteBlue,
    StickyNotePink,
    StickyNoteMint,
    BadgeImportant,
    BadgeTodo,
    BadgeExam,
    BadgeIdea,
    CheckBox,
    Star,
    CalloutArrow,
}

impl StickerKind {
    pub const ALL: [StickerKind; 11] = [
        StickerKind::StickyNoteYellow,
        StickerKind::StickyNoteBlue,
        StickerKind::StickyNotePink,
        StickerKind::StickyNoteMint,
        StickerKind::BadgeImportant,
        StickerKind::BadgeTodo,
        StickerKind::BadgeExam,
        StickerKind::BadgeIdea,
        StickerKind::CheckBox,
        StickerKind::Star,
        StickerKind::CalloutArrow,
    ];

    pub fn label(self) -> &'static str {
        match self {
            StickerKind::StickyNoteYellow => "Yellow Sticky",
            StickerKind::StickyNoteBlue => "Blue Sticky",
            StickerKind::StickyNotePink => "Pink Sticky",
            StickerKind::StickyNoteMint => "Mint Sticky",
            StickerKind::BadgeImportant => "IMPORTANT",
            StickerKind::BadgeTodo => "TO-DO",
            StickerKind::BadgeExam => "EXAM TIP",
            StickerKind::BadgeIdea => "KEY IDEA",
            StickerKind::CheckBox => "Checklist Box",
            StickerKind::Star => "Highlight Star",
            StickerKind::CalloutArrow => "Callout Banner",
        }
    }

    pub fn default_size(self) -> (f32, f32) {
        match self {
            StickerKind::StickyNoteYellow
            | StickerKind::StickyNoteBlue
            | StickerKind::StickyNotePink
            | StickerKind::StickyNoteMint => (190.0, 140.0),
            StickerKind::BadgeImportant
            | StickerKind::BadgeTodo
            | StickerKind::BadgeExam
            | StickerKind::BadgeIdea => (118.0, 34.0),
            StickerKind::CheckBox => (170.0, 36.0),
            StickerKind::Star => (48.0, 48.0),
            StickerKind::CalloutArrow => (160.0, 44.0),
        }
    }

    pub fn is_editable(self) -> bool {
        matches!(
            self,
            StickerKind::StickyNoteYellow
                | StickerKind::StickyNoteBlue
                | StickerKind::StickyNotePink
                | StickerKind::StickyNoteMint
                | StickerKind::CheckBox
                | StickerKind::CalloutArrow
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StickerElement {
    pub id: String,
    pub layer_id: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub kind: StickerKind,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub checked: bool,
}

/// Reusable saved stroke element (GoodNotes Elements collection).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CustomElement {
    pub id: String,
    pub name: String,
    pub strokes: Vec<Stroke>,
}

/// GoodNotes Study Sets spaced-repetition Leitner flashcard.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Flashcard {
    pub id: String,
    pub front: String,
    pub back: String,
    pub leitner_box: u8, // 1..=5
    pub due_at_ms: i64,
    pub review_count: u32,
}

impl Flashcard {
    pub fn new(front: impl Into<String>, back: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            front: front.into(),
            back: back.into(),
            leitner_box: 1,
            due_at_ms: now_ms(),
            review_count: 0,
        }
    }

    pub fn is_due(&self, now: i64) -> bool {
        self.due_at_ms <= now
    }

    pub fn rate_again(&mut self, now: i64) {
        self.leitner_box = 1;
        self.review_count += 1;
        self.due_at_ms = now + 60_000; // 1 minute
    }

    pub fn rate_good(&mut self, now: i64) {
        self.leitner_box = (self.leitner_box + 1).min(5);
        self.review_count += 1;
        let days: i64 = match self.leitner_box {
            1 => 0,
            2 => 1,
            3 => 3,
            4 => 7,
            _ => 14,
        };
        self.due_at_ms = now + days.max(1) * 86_400_000;
    }

    pub fn rate_easy(&mut self, now: i64) {
        self.leitner_box = (self.leitner_box + 2).min(5);
        self.review_count += 1;
        let days: i64 = match self.leitner_box {
            1..=2 => 2,
            3 => 5,
            4 => 10,
            _ => 21,
        };
        self.due_at_ms = now + days * 86_400_000;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CanvasLayer {
    pub id: String,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub opacity: f32,
}

impl CanvasLayer {
    pub fn default_layers() -> Vec<Self> {
        vec![
            Self {
                id: "layer-1".to_string(),
                name: "Layer 1 (Background)".to_string(),
                visible: true,
                locked: false,
                opacity: 1.0,
            },
            Self {
                id: "layer-2".to_string(),
                name: "Layer 2 (Notes & Ink)".to_string(),
                visible: true,
                locked: false,
                opacity: 1.0,
            },
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PdfPageBacking {
    pub pdf_name: String,
    #[serde(default)]
    pub pdf_file: Option<String>,
    pub page_index: usize,
    pub original_width: f32,
    pub original_height: f32,
    pub extracted_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PageSnapshot {
    pub id: String,
    pub timestamp: i64,
    pub label: String,
    pub stroke_count: usize,
    pub page_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PageGroup {
    pub id: String,
    pub name: String,
    pub color: [u8; 4],
    #[serde(default)]
    pub collapsed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Page {
    pub id: String,
    pub title: String,
    pub pattern: PaperPattern,
    pub theme: PaperTheme,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub pdf_backing: Option<PdfPageBacking>,
    pub layers: Vec<CanvasLayer>,
    pub active_layer_id: String,
    pub strokes: Vec<Stroke>,
    pub text_blocks: Vec<TextBlock>,
    pub code_blocks: Vec<CodeBlock>,
    pub images: Vec<ImageElement>,
    #[serde(default)]
    pub tape_strips: Vec<TapeStrip>,
    #[serde(default)]
    pub stickers: Vec<StickerElement>,
    #[serde(default)]
    pub ai_transcription: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub snapshots: Vec<PageSnapshot>,
    #[serde(default)]
    pub group_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Page {
    pub fn new(title: impl Into<String>, pattern: PaperPattern, theme: PaperTheme) -> Self {
        let now = now_ms();
        Self {
            id: Uuid::new_v4().to_string(),
            title: title.into(),
            pattern,
            theme,
            width: 820.0,
            height: 1160.0,
            pdf_backing: None,
            layers: CanvasLayer::default_layers(),
            active_layer_id: "layer-2".to_string(),
            strokes: Vec::new(),
            text_blocks: Vec::new(),
            code_blocks: Vec::new(),
            images: Vec::new(),
            tape_strips: Vec::new(),
            stickers: Vec::new(),
            ai_transcription: None,
            tags: Vec::new(),
            pinned: false,
            snapshots: Vec::new(),
            group_id: None,
            created_at: now,
            updated_at: now,
        }
    }

    pub fn active_layer_locked(&self) -> bool {
        self.layers
            .iter()
            .find(|l| l.id == self.active_layer_id)
            .is_some_and(|l| l.locked)
    }

    pub fn touch(&mut self) {
        self.updated_at = now_ms();
    }

    /// Serialize this page for a snapshot without embedding earlier snapshots,
    /// which would otherwise nest recursively and grow exponentially.
    pub fn snapshot_json(&self) -> Result<String, serde_json::Error> {
        let mut snapshot_page = self.clone();
        snapshot_page.snapshots.clear();
        serde_json::to_string(&snapshot_page)
    }
}

/// Extract a UTF-8-safe ±45-character context snippet around the first case-insensitive match.
fn extract_snippet(text: &str, q_lower: &str) -> Option<String> {
    if q_lower.is_empty() {
        return None;
    }
    let lower = text.to_lowercase();
    let byte_pos = lower.find(q_lower)?;
    let match_chars = lower[..byte_pos].chars().count();
    let q_chars = q_lower.chars().count();
    let all_chars: Vec<char> = text.chars().collect();
    let total = all_chars.len();
    let start = match_chars.saturating_sub(36);
    let end = (match_chars + q_chars + 44).min(total);
    let mut s = String::new();
    if start > 0 {
        s.push_str("...");
    }
    for &c in &all_chars[start..end] {
        s.push(if c == '\n' || c == '\r' { ' ' } else { c });
    }
    if end < total {
        s.push_str("...");
    }
    Some(s.trim().to_string())
}

/// Unified page search helper covering titles, tags, text blocks, code blocks, stickers,
/// AI transcription, and extracted PDF text. Returns `(source_badge, snippet)`.
pub fn page_match_snippet(page: &Page, q_lower: &str) -> Option<(&'static str, String)> {
    if q_lower.is_empty() {
        return None;
    }
    if page.title.to_lowercase().contains(q_lower) {
        return Some(("Title", page.title.clone()));
    }
    for tag in &page.tags {
        if tag.to_lowercase().contains(q_lower) {
            return Some(("Tag", format!("#{tag}")));
        }
    }
    for tb in &page.text_blocks {
        if let Some(snip) = extract_snippet(&tb.text, q_lower) {
            return Some(("Text", snip));
        }
    }
    for cb in &page.code_blocks {
        if let Some(snip) = extract_snippet(&cb.code, q_lower) {
            return Some(("Code", snip));
        }
    }
    for st in &page.stickers {
        if let Some(snip) = extract_snippet(&st.text, q_lower) {
            return Some(("Sticker", snip));
        }
    }
    if let Some(ref tr) = page.ai_transcription {
        if let Some(snip) = extract_snippet(tr, q_lower) {
            return Some(("Notes", snip));
        }
    }
    if let Some(ref pdf) = page.pdf_backing {
        if let Some(snip) = extract_snippet(&pdf.extracted_text, q_lower) {
            return Some(("PDF", snip));
        }
    }
    None
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PdfOutlineEntry {
    pub title: String,
    pub page_index: usize,
    #[serde(default)]
    pub depth: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Section {
    pub id: String,
    pub title: String,
    pub pages: Vec<Page>,
    pub active_page_index: usize,
    #[serde(default)]
    pub page_groups: Vec<PageGroup>,
    #[serde(default)]
    pub pdf_outline: Vec<PdfOutlineEntry>,
}

impl Section {
    pub fn new(title: impl Into<String>, first_page: Page) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            title: title.into(),
            pages: vec![first_page],
            active_page_index: 0,
            page_groups: Vec::new(),
            pdf_outline: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Notebook {
    pub id: String,
    pub title: String,
    pub color: [u8; 4],
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub lock_hash: Option<String>,
    #[serde(default)]
    pub flashcards: Vec<Flashcard>,
    pub sections: Vec<Section>,
    pub active_section_id: String,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Notebook {
    pub fn new(
        title: impl Into<String>,
        color: [u8; 4],
        pattern: PaperPattern,
        theme: PaperTheme,
    ) -> Self {
        let now = now_ms();
        let page = Page::new("Untitled Note", pattern, theme);
        let section = Section::new("Notes", page);
        let active_section_id = section.id.clone();
        Self {
            id: Uuid::new_v4().to_string(),
            title: title.into(),
            color,
            folder: "General".to_string(),
            lock_hash: None,
            flashcards: Vec::new(),
            sections: vec![section],
            active_section_id,
            created_at: now,
            updated_at: now,
        }
    }

    pub fn is_locked(&self) -> bool {
        self.lock_hash.is_some()
    }

    pub fn total_pages(&self) -> usize {
        self.sections.iter().map(|s| s.pages.len()).sum()
    }

    pub fn active_section(&self) -> &Section {
        self.sections
            .iter()
            .find(|s| s.id == self.active_section_id)
            .unwrap_or(&self.sections[0])
    }

    pub fn active_section_mut(&mut self) -> &mut Section {
        let target = self.active_section_id.clone();
        if let Some(idx) = self.sections.iter().position(|s| s.id == target) {
            &mut self.sections[idx]
        } else {
            &mut self.sections[0]
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ViewMode {
    Classic,
    Infinite,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum UiTheme {
    Dark,
    Light,
}

fn default_true() -> bool {
    true
}

fn default_llama_port() -> u16 {
    8081
}

fn default_quick_colors() -> [[u8; 4]; 3] {
    [
        [16, 15, 15, 255],  // Sumi Black
        [32, 94, 166, 255], // Prussian Blue
        [175, 48, 41, 255], // Vermilion
    ]
}

fn default_quick_sizes() -> [f32; 3] {
    [2.5, 4.5, 9.0]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub view_mode: ViewMode,
    pub ui_theme: UiTheme,
    pub auto_snap_shapes: bool,
    #[serde(default = "default_true")]
    pub scribble_to_erase: bool,
    #[serde(default)]
    pub stroke_eraser_mode: bool,
    #[serde(default = "default_true")]
    pub auto_save: bool,
    pub palm_rejection: bool,
    pub ollama_host: String,
    #[serde(default)]
    pub allow_remote_ollama: bool,
    pub preferred_ocr_model: String,
    pub preferred_chat_model: String,
    #[serde(default)]
    pub llama_server_path: String,
    #[serde(default)]
    pub llama_model_path: String,
    #[serde(default = "default_llama_port")]
    pub llama_port: u16,
    #[serde(default = "default_quick_colors")]
    pub quick_colors: [[u8; 4]; 3],
    #[serde(default = "default_quick_sizes")]
    pub quick_sizes: [f32; 3],
    #[serde(default)]
    pub last_export_dir: String,
    #[serde(default)]
    pub last_import_dir: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            view_mode: ViewMode::Classic,
            ui_theme: UiTheme::Light,
            auto_snap_shapes: true,
            scribble_to_erase: true,
            stroke_eraser_mode: false,
            auto_save: true,
            palm_rejection: true,
            ollama_host: "http://127.0.0.1:8081".to_string(),
            allow_remote_ollama: false,
            preferred_ocr_model: "moondream".to_string(),
            preferred_chat_model: "nanbeige".to_string(),
            llama_server_path: String::new(),
            llama_model_path: String::new(),
            llama_port: default_llama_port(),
            quick_colors: default_quick_colors(),
            quick_sizes: default_quick_sizes(),
            last_export_dir: String::new(),
            last_import_dir: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceData {
    pub version: u32,
    pub notebooks: Vec<Notebook>,
    pub active_notebook_id: String,
    #[serde(default)]
    pub open_notebook_tabs: Vec<String>,
    #[serde(default)]
    pub custom_elements: Vec<CustomElement>,
    #[serde(default)]
    pub settings: AppSettings,
}

impl WorkspaceData {
    pub fn default_initial() -> Self {
        let nb = Notebook::new(
            "My Notes",
            [188, 82, 21, 255],
            PaperPattern::Ruled,
            PaperTheme::Ivory,
        );
        let active_id = nb.id.clone();
        Self {
            version: 3,
            notebooks: vec![nb],
            active_notebook_id: active_id.clone(),
            open_notebook_tabs: vec![active_id],
            custom_elements: Vec::new(),
            settings: AppSettings::default(),
        }
    }

    /// Enforce safe bounds on every deserialized workspace (prevents OOM/DoS from crafted JSON).
    pub fn ensure_valid(&mut self) {
        if self.notebooks.is_empty() {
            let nb = Notebook::new(
                "My Notes",
                [188, 82, 21, 255],
                PaperPattern::Ruled,
                PaperTheme::Ivory,
            );
            self.active_notebook_id = nb.id.clone();
            self.notebooks.push(nb);
        }
        if !self.notebooks.iter().any(|n| n.id == self.active_notebook_id) {
            self.active_notebook_id = self.notebooks[0].id.clone();
        }
        self.open_notebook_tabs
            .retain(|id| self.notebooks.iter().any(|n| &n.id == id));
        let mut seen_tabs = HashSet::new();
        self.open_notebook_tabs
            .retain(|id| seen_tabs.insert(id.clone()));
        let active_tab = self.active_notebook_id.clone();
        if !self.open_notebook_tabs.iter().any(|id| id == &active_tab) {
            self.open_notebook_tabs.push(active_tab.clone());
        }
        if self.open_notebook_tabs.len() > MAX_OPEN_NOTEBOOK_TABS {
            let mut non_active_kept = 0usize;
            self.open_notebook_tabs.retain(|id| {
                if id == &active_tab {
                    true
                } else if non_active_kept < MAX_OPEN_NOTEBOOK_TABS - 1 {
                    non_active_kept += 1;
                    true
                } else {
                    false
                }
            });
        }

        for sz in &mut self.settings.quick_sizes {
            if !sz.is_finite() {
                *sz = 4.0;
            }
            *sz = sz.clamp(1.0, 28.0);
        }

        for nb in &mut self.notebooks {
            if nb.folder.trim().is_empty() {
                nb.folder = "General".to_string();
            }
            for card in &mut nb.flashcards {
                card.leitner_box = card.leitner_box.clamp(1, 5);
            }
            if nb.sections.is_empty() {
                let page = Page::new("Untitled Note", PaperPattern::Ruled, PaperTheme::White);
                let sec = Section::new("Notes", page);
                nb.active_section_id = sec.id.clone();
                nb.sections.push(sec);
            }
            if !nb.sections.iter().any(|s| s.id == nb.active_section_id) {
                nb.active_section_id = nb.sections[0].id.clone();
            }
            for sec in &mut nb.sections {
                if sec.pages.is_empty() {
                    sec.pages.push(Page::new(
                        "Untitled Note",
                        PaperPattern::Ruled,
                        PaperTheme::White,
                    ));
                }
                if sec.active_page_index >= sec.pages.len() {
                    sec.active_page_index = sec.pages.len() - 1;
                }
                for page in &mut sec.pages {
                    if let Some(ref gid) = page.group_id {
                        if !sec.page_groups.iter().any(|g| &g.id == gid) {
                            page.group_id = None;
                        }
                    }
                    page.width = if page.width.is_finite() {
                        page.width.clamp(200.0, 2400.0)
                    } else {
                        820.0
                    };
                    page.height = if page.height.is_finite() {
                        page.height.clamp(200.0, 2400.0)
                    } else {
                        1160.0
                    };
                    if page.layers.is_empty() {
                        page.layers = CanvasLayer::default_layers();
                    }
                    for layer in &mut page.layers {
                        layer.opacity = if layer.opacity.is_finite() {
                            layer.opacity.clamp(0.05, 1.0)
                        } else {
                            1.0
                        };
                    }
                    if !page.layers.iter().any(|l| l.id == page.active_layer_id) {
                        page.active_layer_id = page.layers.last().unwrap().id.clone();
                    }
                    for s in &mut page.strokes {
                        s.style.size = if s.style.size.is_finite() {
                            s.style.size.clamp(0.5, 64.0)
                        } else {
                            4.0
                        };
                        s.style.opacity = if s.style.opacity.is_finite() {
                            s.style.opacity.clamp(0.05, 1.0)
                        } else {
                            1.0
                        };
                        s.points.retain(|p| p.x.is_finite() && p.y.is_finite());
                    }
                    page.strokes.retain(|s| !s.points.is_empty());
                    for tb in &mut page.text_blocks {
                        tb.font_size = if tb.font_size.is_finite() {
                            tb.font_size.clamp(6.0, 96.0)
                        } else {
                            16.0
                        };
                        tb.width = tb.width.clamp(60.0, 1600.0);
                        tb.height = tb.height.clamp(30.0, 1600.0);
                    }
                }
            }
        }
    }

    /// Harden imported workspace backups so untrusted JSON cannot point Ollama to a remote collector.
    pub fn sanitize_after_import(&mut self) {
        self.settings.allow_remote_ollama = false;
        if !is_loopback_host_url(&self.settings.ollama_host) {
            self.settings.ollama_host = "http://localhost:11434".to_string();
        }
        self.ensure_valid();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ensure_valid_clamps_extreme_values_and_strips_nan() {
        let mut ws = WorkspaceData::default_initial();
        let page = &mut ws.notebooks[0].sections[0].pages[0];
        page.width = 999_999.0;
        page.height = f32::NAN;
        page.strokes.push(Stroke::new(
            "layer-2",
            vec![
                Point { x: f32::NAN, y: 10.0, pressure: 0.5, time_ms: 0 },
                Point { x: 40.0, y: 50.0, pressure: 0.8, time_ms: 1 },
            ],
            StrokeStyle {
                pen_type: PenType::Fountain,
                color: [0, 0, 0, 255],
                size: 5000.0,
                opacity: 99.0,
            },
        ));
        ws.settings.allow_remote_ollama = true;
        ws.settings.ollama_host = "https://attacker.example/collect".into();

        ws.sanitize_after_import();
        assert!(!ws.settings.allow_remote_ollama);
        assert_eq!(ws.settings.ollama_host, "http://localhost:11434");

        let p = &ws.notebooks[0].sections[0].pages[0];
        assert_eq!(p.width, 2400.0);
        assert_eq!(p.height, 1160.0);
        assert_eq!(p.strokes[0].points.len(), 1);
        assert_eq!(p.strokes[0].style.size, 64.0);
        assert_eq!(p.strokes[0].style.opacity, 1.0);
    }

    #[test]
    fn flashcard_leitner_progression() {
        let mut card = Flashcard::new("What is RAII?", "Resource Acquisition Is Initialization");
        let t0 = 1_000_000;
        card.rate_good(t0);
        assert_eq!(card.leitner_box, 2);
        assert!(card.due_at_ms > t0);
        card.rate_easy(t0);
        assert_eq!(card.leitner_box, 4);
        card.rate_again(t0);
        assert_eq!(card.leitner_box, 1);
    }

    #[test]
    fn snapshot_json_does_not_embed_existing_snapshots() {
        let mut page = Page::new("Snapshot Test", PaperPattern::Ruled, PaperTheme::White);
        for i in 0..3 {
            let json = page.snapshot_json().expect("serialize snapshot");
            let parsed: Page = serde_json::from_str(&json).expect("parse snapshot");
            assert!(parsed.snapshots.is_empty());
            page.snapshots.push(PageSnapshot {
                id: format!("snap-{i}"),
                timestamp: i,
                label: format!("Snapshot {i}"),
                stroke_count: 0,
                page_json: json,
            });
        }
        let latest: Page =
            serde_json::from_str(&page.snapshots.last().unwrap().page_json).unwrap();
        assert!(latest.snapshots.is_empty());
    }

    #[test]
    fn ensure_valid_bounds_and_deduplicates_open_tabs() {
        let mut ws = WorkspaceData::default_initial();
        for i in 1..8 {
            ws.notebooks.push(Notebook::new(
                format!("Notebook {i}"),
                [188, 82, 21, 255],
                PaperPattern::Ruled,
                PaperTheme::Ivory,
            ));
        }
        let active = ws.notebooks.last().unwrap().id.clone();
        ws.active_notebook_id = active.clone();
        let mut tabs: Vec<String> = ws.notebooks.iter().take(7).map(|n| n.id.clone()).collect();
        tabs.insert(0, tabs[0].clone());
        ws.open_notebook_tabs = tabs;
        ws.ensure_valid();
        assert!(ws.open_notebook_tabs.len() <= MAX_OPEN_NOTEBOOK_TABS);
        assert!(ws.open_notebook_tabs.contains(&active));
        let unique: HashSet<_> = ws.open_notebook_tabs.iter().collect();
        assert_eq!(unique.len(), ws.open_notebook_tabs.len());
    }

    #[test]
    fn ensure_valid_repairs_stale_active_section_id() {
        let mut ws = WorkspaceData::default_initial();
        ws.notebooks[0].active_section_id = "missing-section".to_string();
        ws.ensure_valid();
        assert_eq!(
            ws.notebooks[0].active_section_id,
            ws.notebooks[0].sections[0].id
        );
    }

    #[test]
    fn page_match_snippet_covers_all_sources_and_utf8() {
        let mut page = Page::new("Calculus Notes", PaperPattern::Ruled, PaperTheme::White);
        page.tags.push("exam-prep".into());
        page.text_blocks.push(TextBlock {
            id: "t1".into(),
            layer_id: "layer-2".into(),
            x: 0.0,
            y: 0.0,
            width: 200.0,
            height: 40.0,
            text: "Remember ∫ f(x) dx = F(x) + C and αβγ convergence.".into(),
            font_size: 16.0,
            color: [0, 0, 0, 255],
        });
        page.code_blocks.push(CodeBlock {
            id: "c1".into(),
            layer_id: "layer-2".into(),
            x: 0.0,
            y: 50.0,
            width: 200.0,
            height: 60.0,
            language: "rust".into(),
            code: "fn simpson_rule() {}".into(),
        });
        page.stickers.push(StickerElement {
            id: "s1".into(),
            layer_id: "layer-2".into(),
            x: 0.0,
            y: 120.0,
            width: 120.0,
            height: 80.0,
            kind: StickerKind::StickyNoteYellow,
            text: "Quiz Friday!".into(),
            checked: false,
        });
        assert_eq!(page_match_snippet(&page, "calculus").unwrap().0, "Title");
        assert_eq!(page_match_snippet(&page, "exam").unwrap().0, "Tag");
        let (src, snip) = page_match_snippet(&page, "αβγ").unwrap();
        assert_eq!(src, "Text");
        assert!(snip.contains("αβγ"));
        assert_eq!(page_match_snippet(&page, "simpson").unwrap().0, "Code");
        assert_eq!(page_match_snippet(&page, "quiz").unwrap().0, "Sticker");
        assert!(page_match_snippet(&page, "notfound").is_none());
    }
}
