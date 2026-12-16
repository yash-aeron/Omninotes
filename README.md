# Omninotes

> **Pure Rust Stylus-First AI Notes & Digital Stationery Studio**

Omninotes v2.1 is a native desktop note-taking studio written in **100% Pure Rust** using **egui / eframe**, **tiny-skia**, and **lopdf**—with zero Electron, Node.js, or WebView runtime overhead.

---

## Core Capabilities

### 1. Pressure & Velocity-Sensitive Stylus Ink Engine (`src/engine/ink.rs`, `src/ui/canvas.rs`)
- **Variable-Width Ribbon Pipeline:** Smooth EMA streamline filtering and perpendicular normal ribbons with rounded caps rendered directly as GPU triangle-strip meshes.
- **Stylus & Presentation Tools:** Ballpoint, Fountain Pen, Calligraphy, Brush, Semi-transparent Highlighter, Segment-Accurate Precision Eraser, **Scribble-to-Erase** zig-zag gesture, **Laser Pointer** (Trail & Dot modes), **Active-Recall Study Tape** (click to hide/reveal), **Precision Zoom Writing Box** (`2.4x`), **Rotatable Straightedge Ruler**, Freeform Lasso (Move, Scale, Width, Recolor, Duplicate, Save as Element, Delete), Geometric Shapes, Editable Text Blocks, Code Blocks, and Images.
- **Auto-Shape Snapping:** Real-time recognition and snapping for Lines, Rectangles, Circles, and Triangles.

### 2. GoodNotes-Style Library, Multi-Tab Notebooks, Elements & Flashcards
- **Library Shelf & Folders:** Grid and List views organized by Folders, search across titles/tags/notes/PDFs, JSON backup/restore, and **Apple Notes-style Password-Locked Notebooks** (salted 100k-round SHA-256).
- **Multi-Tab Notebooks & Pages Drawer:** Open multiple notebooks in tabs, view live miniature vector page thumbnails (Grid, List, and **Outline / Bookmarks** views), manage **Page Tags**, pin/reorder/duplicate pages, or toggle **Read-Only Mode**.
- **Elements & Stickers:** Built-in sticky notes, study badges, checklists, stars, and reusable custom ink Elements saved from Lasso selections.
- **Study Flashcards (`src/ui/flashcards.rs`):** Built-in Leitner spaced-repetition deck (`Again` / `Good` / `Easy`) with one-click Q/A import from AI outputs.
- **11 Stationery Templates & 5 Paper Themes:** Blank, College Ruled, Square Grid, Bullet Dot Grid, Cornell Notes, Isometric Grid, Music Manuscript, Daily Reflection, Meeting Minutes, Lecture Notes, and Code & Ink Split across White, Ivory, Legal Yellow, Dark Slate, and OLED Black.

### 3. Pure-Rust PDF Import & Multi-Format Export (`src/engine/pdf.rs`, `src/engine/export.rs`, `src/engine/raster.rs`)
- **PDF Import:** Parse PDFs via `lopdf` (`0.48`) into annotatable pages with extracted text.
- **Export Formats:** Multi-page vector PDF (`.pdf`), standalone vector SVG (`.svg`), high-DPI raster PNG (`.png`), and structured Markdown (`.md`).

### 4. Offline Ollama Vision & Model Context Protocol (`src/engine/ollama.rs`, `src/engine/mcp.rs`)
- **Ollama Second Brain:** Rasterizes ink via `tiny-skia` to PNG for local Vision OCR (`moondream`, `llava`, `llama3.2-vision`), action items, math solving, flashcards, summarization, and chat. Remote Ollama hosts are blocked by default unless explicitly opted in.
- **MCP Hub:** Built-in `notes_search`, `notes_read_page`, `notes_create_page`, depth-bounded recursive-descent `calculator`, and SSRF-hardened `web_fetch`, plus external HTTP/JSON-RPC MCP server discovery.

### 5. Security & Crash-Safe Storage (`src/engine/security.rs`, `src/engine/storage.rs`)
- **Crash-Safe Atomic Persistence:** Unique temp-file writes with automatic `.bak` backup recovery and size-capped imports (`50 MB` backup/PDF, `15 MB` image, `200` PDF pages).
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
