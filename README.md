# Omninotes

> **Pure Rust Stylus-First AI Notes & Digital Stationery Studio**

Omninotes v2.2 is a native desktop note-taking studio written in **100% Pure Rust** using **egui / eframe**, **tiny-skia**, and **lopdf**—with zero Electron, Node.js, or WebView runtime overhead. Designed around a **Flexoki Editorial Stationery** palette (warm archival paper `#FFFCF0` / `#F2F0E5` default light mode, warm espresso charcoal `#100F0F` / `#1C1B1A` dark mode, terracotta ink `#BC5215` accents, and native `Segoe UI` + `Georgia` serif + `Cascadia Mono` typography), it pairs tactile cloth-bound shelf design with spring motion, large-book async PDF import, and multi-backend local AI support.

---

## Core Capabilities

### 1. Pressure & Velocity-Sensitive Stylus Ink Engine (`src/engine/ink.rs`, `src/ui/canvas.rs`)
- **Variable-Width Ribbon Pipeline:** Smooth EMA streamline filtering and perpendicular normal ribbons with rounded caps rendered directly as GPU triangle-strip meshes.
- **Stylus & Presentation Tools:** Ballpoint, Fountain Pen, Calligraphy, Brush, Semi-transparent Highlighter, Segment-Accurate Precision Eraser, **Scribble-to-Erase** zig-zag gesture, **Laser Pointer** (Trail & Dot modes), **Active-Recall Study Tape** (click to hide/reveal), **Precision Zoom Writing Box** (`2.4x`), **Rotatable Straightedge Ruler**, Freeform Lasso (Move, Scale, Width, Recolor, Duplicate, Save as Element, Delete), Geometric Shapes, Editable Text Blocks, Code Blocks, and Images.
- **Auto-Shape Snapping:** Real-time recognition and snapping for Lines, Rectangles, Circles, and Triangles.

### 2. Zero-Overlap Header Tool Dock, Bookshelf & Multi-Page Selection (`src/ui/toolbar.rs`, `src/ui/motion.rs`, `src/ui/icons.rs`)
- **Docked Two-Row Header & Slim Status Footer:** Keeps the writing canvas 100% clear of floating toolbars or overlays—combining the compact document navigation bar, a centered Row-2 stylus tool strip (`Pen`, `Mark`, `Erase`, `Lasso`, `Insert`, `Study`, `Hand` + favorite ink dots), downward contextual popovers, and a slim 28 px docked page/zoom status bar.
- **Library Shelf & Folders:** Tactile cloth-bound book cards in Grid and List views, search across titles/tags/notes/PDFs, JSON backup/restore, and **Apple Notes-style Password-Locked Notebooks** (salted 100k-round SHA-256).
- **Virtualized Pages Drawer & Selective PDF Export (`src/ui/pages_panel.rs`):** Smooth spring-damped side drawers, `Go to Page #` quick jump, virtualized thumbnail/list/outline rows built for 1,000+ page PDF books, multi-page **`Select` -> `Export PDF`** batch export, Page Tags, pin/reorder/duplicate actions, and **Read-Only Mode**.
- **Elements, Flashcards & Templates:** Built-in sticky notes, badges, custom ink Elements from Lasso selections, Leitner spaced-repetition flashcards (`src/ui/flashcards.rs`), and 11 stationery templates across 5 paper themes.

### 3. Native Windows PDF Rendering, 512 MB Async Import & Export (`src/engine/pdf_render.rs`, `src/engine/pdf.rs`, `src/engine/export.rs`)
- **Native Hardware-Accelerated PDF Renderer:** Renders full-resolution PDF pages on the canvas and live page thumbnails in the Pages drawer via Windows WinRT (`Windows.Data.Pdf`) with LRU texture caching and adjacent-page prefetching.
- **Background PDF Book Importer (`PdfImportWorker`):** Non-blocking worker thread with a live progress modal supporting books up to **512 MB / 5,000 pages** via `lopdf` (`0.48`), extracting text per page for search and AI context.
- **Export Formats:** Multi-page vector PDF (`.pdf`) preserving rendered PDF page backings + ink/text annotations (full notebook or selected pages), standalone vector SVG (`.svg`), high-DPI raster PNG (`.png`), and structured Markdown (`.md`).

### 4. Local AI Second Brain (Ollama + OpenAI-Compatible `/v1`) & MCP (`src/engine/ollama.rs`, `src/engine/mcp.rs`)
- **Ollama & OpenAI-Compatible Local LLM Support:** Works seamlessly with **Ollama** (`http://localhost:11434`) as well as OpenAI-compatible servers such as LM Studio or `llama-server` (`http://localhost:1234/v1`)—with an editable active model field so custom models like `nanbeige4.3`, `qwen2.5:3b-instruct`, `llama3.2:1b`, or Vision OCR models (`moondream`, `llava`) work out of the box. Remote non-localhost hosts remain blocked by default unless explicitly opted in.
- **MCP Hub:** Built-in `notes_search`, `notes_read_page`, `notes_create_page`, depth-bounded recursive-descent `calculator`, and SSRF-hardened `web_fetch`, plus external HTTP/JSON-RPC MCP server discovery.

### 5. Security & Crash-Safe Storage (`src/engine/security.rs`, `src/engine/storage.rs`)
- **Crash-Safe Atomic Persistence:** Unique temp-file writes with automatic `.bak` backup recovery and generous safety caps (`512 MB` backup/PDF, `15 MB` image, `5,000` PDF pages).
- **Network & Input Hardening:** SSRF IP/hostname filtering (blocks loopback, RFC1918, link-local/IMDS, and IPv4-mapped IPv6), disabled blind HTTP redirects, bounded network reads, filename/device-name sanitization, SVG/XML escaping, and numeric/coordinate clamping on imported workspaces.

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
cargo clippy --all-targets -- -D warnings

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
| `Ctrl + P` | Toggle Pages Thumbnail & Outline Drawer |
| `Ctrl + B` | Toggle Notebooks & Sections Sidebar |
| `Ctrl + Shift + N` | Add New Page with Stationery Template |
| `Ctrl + Shift + M` | Toggle Precision Zoom Writing Box |
| `Ctrl + Z` / `Ctrl + Y` | Undo / Redo |
| `1` – `8` | Quick-switch Pen, Eraser, Lasso & Shape Tools |
| `T` / `L` | Switch to Study Tape / Laser Pointer |
| `Space` *(Hold)* / Middle Drag | Pan Canvas |
| `Ctrl + Scroll` | Zoom Canvas |
| `Ctrl + 0` | Reset Zoom & Pan |
| `Esc` | Dismiss Open Modal |
| `F11` | Distraction-Free Focus Mode |

---

## License

MIT License. See [LICENSE](LICENSE) for details.
