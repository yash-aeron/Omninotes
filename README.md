# Omninotes

> **Pure Rust Stylus-First AI Notes & Digital Stationery Studio**

Omninotes v2.0 is a native desktop note-taking studio written in **100% Pure Rust** using **egui / eframe**, **tiny-skia**, and **lopdf**—with zero Electron, Node.js, or WebView runtime overhead.

---

## Core Capabilities

### 1. Pressure & Velocity-Sensitive Stylus Ink Engine (`src/engine/ink.rs`)
- **Variable-Width Ribbon Pipeline:** Smooth EMA streamline filtering and perpendicular normal ribbons with rounded caps rendered directly as GPU triangle-strip meshes.
- **Stylus Tools:** Ballpoint, Fountain Pen (tapered start/end), Calligraphy (chisel-nib directional width), Brush, Semi-transparent Highlighter, Segment-Accurate Precision Eraser, Freeform Lasso Selection (Move, Duplicate, Recolor, Delete), Direct Geometric Shape Tool, Editable Text Blocks, Syntax Code Blocks, and Image Insertion.
- **Auto-Shape Snapping:** Real-time recognition and snapping for Lines, Rectangles, Circles, and Triangles.

### 2. GoodNotes-Style Pages Drawer & Stationery Templates (`src/ui/pages_panel.rs`, `src/ui/templates.rs`)
- **Live Vector Thumbnails:** Grid and List views rendering live miniature vector handwriting previews on A4 sheets.
- **Page Management:** Instant page jumping, pinning/bookmarking, duplication, reordering (`↑` / `↓`), and safe deletion.
- **11 Stationery Templates:** Blank Canvas, College Ruled, Square Grid, Bullet Dot Grid, Cornell Notes, Isometric Grid, Music Manuscript, Daily Reflection, Meeting Minutes, Lecture Notes, and Code & Ink Split.
- **5 Paper Themes:** Clean White, Warm Ivory, Legal Yellow, Dark Slate, and OLED Black.

### 3. Pure-Rust PDF Import & Multi-Format Export (`src/engine/pdf.rs`, `src/engine/export.rs`, `src/engine/raster.rs`)
- **PDF Import:** Parse PDFs via `lopdf` into annotatable pages with extracted text.
- **Export Formats:** Multi-page vector PDF (`.pdf`), standalone vector SVG (`.svg`), high-DPI raster PNG (`.png`), and structured Markdown (`.md`).

### 4. Offline Ollama Vision & Reasoning (`src/engine/ollama.rs`)
- Connects asynchronously to local Ollama (`http://localhost:11434`, configurable).
- Rasterizes the active ink canvas via `tiny-skia` to PNG and sends it to local vision models (`moondream`, `llava`, `llama3.2-vision`) for handwriting OCR, action-item extraction, math solving, flashcards, and summarization.
- Stamp AI responses directly onto the canvas as editable text blocks.

### 5. Model Context Protocol (MCP) Hub (`src/engine/mcp.rs`)
- Built-in tools: `notes_search`, `notes_read_page`, `notes_create_page`, safe recursive-descent `calculator`, and `web_fetch`.
- Connect custom external HTTP/JSON-RPC MCP servers (`tools/list` discovery and `tools/call` execution).

### 6. Atomic Persistence, Layers, Snapshots & Time-Lapse
- **OS-Native Atomic Storage:** Saves workspace JSON safely via temp-file + rename in the platform data directory, plus manual JSON backup/restore.
- **Layers & Version Snapshots:** Multi-layer visibility/lock/opacity controls and page-level snapshot restore.
- **Time-Lapse Replay:** Animated stroke-by-stroke playback with `1x`–`10x` speed control.

---

## Building & Running

### Prerequisites
- [Rust](https://www.rust-lang.org/) (1.80+ / stable MSVC toolchain on Windows)
- *(Optional for Local AI)* [Ollama](https://ollama.ai/) running locally (`ollama serve`)

### Commands
```bash
# Run unit & integration tests
cargo test

# Run linter
cargo clippy --all-targets

# Run in debug mode
cargo run

# Build optimized native executable
cargo build --release
```
The release binary is output to `target/release/omninotes.exe` (or `target/release/omninotes` on Unix).

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + K` | Open Global Command Palette |
| `Ctrl + P` | Toggle Pages Thumbnail Drawer |
| `Ctrl + B` | Toggle Notebooks & Sections Sidebar |
| `Ctrl + Shift + N` | Add New Page with Stationery Template |
| `Ctrl + Z` / `Ctrl + Y` | Undo / Redo |
| `1` – `8` | Quick-switch Stylus Tools |
| `Space` *(Hold)* / Middle Drag | Pan Canvas |
| `Ctrl + Scroll` | Zoom Canvas |
| `Ctrl + 0` | Reset Zoom & Pan |
| `F11` | Distraction-Free Focus Mode |

---

## License

MIT License. See [LICENSE](LICENSE) for details.
