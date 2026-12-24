<div align="center">

<img src="assets/app-icon.png" width="84" alt="Omninotes" />

<h1>Omninotes</h1>

<p><strong>Native Windows stylus notebook, PDF annotator, and local AI workspace in pure Rust.</strong></p>

<p>
  <a href="https://github.com/yash-aeron/Omninotes/releases/latest"><img src="https://img.shields.io/badge/release-v2.4.1-BC5215?style=flat-square" alt="Release v2.4.1" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%20x64-1C1B1A?style=flat-square" alt="Windows x64" />
  <img src="https://img.shields.io/badge/built%20with-Rust-CE422B?style=flat-square" alt="Built with Rust" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-4A7C59?style=flat-square" alt="MIT License" /></a>
  <img src="https://img.shields.io/badge/runtime-No%20Electron-5C5A55?style=flat-square" alt="No Electron" />
</p>

<p>
  <a href="#features">Features</a> ·
  <a href="#gallery">Gallery</a> ·
  <a href="#install">Install</a> ·
  <a href="#local-ai">Local AI</a> ·
  <a href="#keyboard-shortcuts">Shortcuts</a> ·
  <a href="#build-from-source">Build</a>
</p>

</div>

<p align="center">
  <img src="docs/screenshots/editor-light-pdf.png" width="100%" alt="Omninotes Paper Light PDF editor showing toolbar, pen sub-toolbar, and margin annotations" />
</p>

---

## Features

Omninotes compiles to a single standalone Windows executable with no Electron, Node.js, or WebView runtime.

### Stylus & Ink
- **Variable-width ribbon ink** — Ballpoint, Fountain, Calligraphy, Brush, and translucent Highlighter with streamline smoothing and an HSV color wheel.
- **Pen | Tablet mode toggle** — Always-visible segmented footer control to switch cleanly between stylus-only and mouse/touchpad input.
- **Dual eraser & Draw and Hold** — Segment-splitting and whole-stroke erasers, optional scribble-to-erase, and `550 ms` hold-to-snap Lines, Circles, Rectangles, and Triangles (`Shift` to constrain).
- **Unified lasso & canvas tools** — Select ink, text, code blocks, images, and stickers together to move, resize, recolor, duplicate, or delete. Includes a rotatable straightedge ruler, 2.4x Precision Zoom Writing Box, fading laser pointer, and active-recall Study Tape.

### PDF Books & Export
- **Native Windows PDF rendering** — In-process `Windows.Data.Pdf` rasterizer with LRU page/thumbnail caching, adjacent-page prefetching, and crisp zoomed rendering.
- **Large-book import & TOC** — Cancelable background importer (up to 512 MB / 5,000 pages) with embedded `/Outlines` table-of-contents extraction and in-place legacy PDF relinking.
- **Multi-format export** — Export full notebooks or selected page ranges as PDF (preserving backings, images, and vector ink), or single pages as SVG, PNG, and Markdown.

### Library & Study
- **Cloth-bound Library shelf** — Grid and List views with cover thumbnails, live search (`Ctrl+F`), sort controls, `#tag` chips, folder tabs, and a notebook properties modal.
- **Pages drawer & search** — Drag-to-reorder thumbnails, collapsible page groups, PDF outline navigation, batch actions, `Go to Page #`, and `Ctrl+F` in-notebook search.
- **Stationery & spaced repetition** — 11 paper templates across 5 page themes, Paper Light and Ink Dark UI themes, visual stickers picker, inline text and code blocks, and Leitner flashcards with keyboard review (`Space` / `1` / `2` / `3`).

### Local AI & MCP
- **Built-in local LLM support** — Manage `llama.cpp` GGUF models directly from the Assistant drawer or connect to Ollama and LM Studio over loopback.
- **Streaming chat & canvas actions** — Token streaming with multi-turn memory, Stop/Clear controls, optional multimodal vision snapshots, collapsible page transcription, and 1-click stamp-to-page or flashcard creation.
- **Built-in & external MCP tools** — Ships with `notes_search`, `notes_read_page`, `notes_create_page`, `calculator`, and SSRF-checked `web_fetch`, plus custom HTTP JSON-RPC MCP servers.

### Storage & Privacy
- **Crash-safe persistence** — Debounced atomic autosave (`Ctrl+S` anytime) with `.tmp`/`.bak` recovery, soft-delete Undo toast, and optional password-locked notebooks (100,000-round salted SHA-256).
- **Local-first by default** — Stores data in `%APPDATA%\omninotes\Omninotes\data` (override with `OMNINOTES_DATA_DIR`), defaults AI requests to loopback hosts, and validates imported coordinates and XML/PDF strings.

---

## Gallery

<table>
  <tr>
    <td width="50%" align="center" valign="top">
      <img src="docs/screenshots/library.png" alt="Omninotes Paper Light Library shelf" /><br />
      <sub><b>Library Shelf</b> — Cloth-bound notebooks, folders, search, sort, and tag chips</sub>
    </td>
    <td width="50%" align="center" valign="top">
      <img src="docs/screenshots/pages-and-stickers.png" alt="Pages drawer and stickers picker" /><br />
      <sub><b>Pages & Stickers</b> — Collapsible page groups, thumbnails, and visual elements picker</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top">
      <img src="docs/screenshots/editor-dark-annotated.png" alt="Ink Dark studio with 2.4x Zoom Writing Box" /><br />
      <sub><b>Ink Dark & Zoom Box</b> — 2.4x magnified writing box over PDF math annotations</sub>
    </td>
    <td width="50%" align="center" valign="top">
      <img src="docs/screenshots/ai-assistant.png" alt="Local AI Assistant drawer" /><br />
      <sub><b>Local AI Assistant</b> — Streaming local model chat alongside the active PDF page</sub>
    </td>
  </tr>
</table>

---

## Install

Download prebuilt Windows x64 binaries from the [latest release](https://github.com/yash-aeron/Omninotes/releases/latest):

| File | Description |
| :--- | :--- |
| `Omninotes-2.4.1-windows-x64.zip` | Portable archive with `Omninotes.exe`, `README.md`, and `LICENSE` |
| `Omninotes-2.4.1-windows-x64.exe` | Standalone executable |
| `SHA256SUMS.txt` | SHA-256 checksums for verification |

Verify in PowerShell before running:

```powershell
Get-FileHash .\Omninotes-2.4.1-windows-x64.zip -Algorithm SHA256
```

---

## Local AI

| Backend | Default Port | Notes |
| :--- | :--- | :--- |
| `llama.cpp` (`llama-server`) | `:8081` / `:8080` | Built-in GGUF launcher; auto-discovers models under `%USERPROFILE%\models` |
| Ollama | `:11434` | Run `ollama serve` and pull a model (e.g. `llama3.2:1b` or `moondream`) |
| LM Studio | `:1234` | Enable Local Server in LM Studio and select the preset |

**Quick setup:**
1. Start any backend above (or point the built-in **llama.cpp GGUF Server** card at a local `.gguf` file).
2. Open the **AI Assistant** button in the top toolbar (or run **Toggle Local AI Assistant** from `Ctrl+K`).
3. Click **Auto-Detect** to load available models.

---

## Keyboard Shortcuts

<details>
<summary>Press <code>?</code> or <code>F1</code> anytime inside Omninotes — click to expand full reference</summary>

<br />

#### Tools & Ink

| Shortcut | Action |
| :--- | :--- |
| `1` – `5` | Ballpoint / Fountain / Calligraphy / Brush / Highlighter |
| `6` or `E` | Toggle Eraser ↔ last pen |
| `7` | Toggle Lasso ↔ last pen |
| `8` | Shape tool (hold `Shift` to constrain) |
| `P` / `H` / `T` / `L` | Pen / Hand / Study Tape / Laser Pointer |
| `R` | Toggle Straightedge Ruler |
| `[` / `]` | Decrease / increase tool size |
| `Ctrl+Shift+M` | Precision Zoom Writing Box |

#### Selection & Editing

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+Z` / `Ctrl+Y` | Undo / Redo |
| `Ctrl+C` / `X` / `V` | Copy / Cut / Paste (images, text, ink) |
| `Ctrl+D` | Duplicate selection (or page) |
| `Ctrl+A` | Select all on unlocked layers |
| `Delete` / `Backspace` | Delete selected items |
| `Esc` | Exit text edit / clear selection / close modal |

#### Navigation & Zoom

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+F` | Find in current notebook |
| `Ctrl+K` | Command Palette |
| `Ctrl+P` / `Ctrl+B` | Toggle Pages drawer / Sidebar |
| `PgUp` / `PgDn` (`Alt+Left` / `Right`) | Previous / next page |
| `Ctrl+Home` / `Ctrl+End` | First / last page |
| `Arrows` (`+Shift`) | Pan canvas / turn page at edge |
| `Ctrl` + `+` / `-` / `0` | Zoom in / out / reset |

#### Workspace & Study

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+S` | Save workspace now |
| `Ctrl+Shift+N` | Add new page with template |
| `Ctrl+W` / `Ctrl+Shift+T` | Close tab / reopen closed tab |
| `Ctrl+Tab` | Cycle open notebook tabs |
| `F11` | Toggle Focus Mode |
| `?` or `F1` | Toggle shortcuts guide |
| `Space` / `1` / `2` / `3` | Flashcards: flip / Again / Good / Easy |

</details>

---

## Build from Source

Requires **Windows 10/11 (x64)** with Microsoft Visual C++ build tools and **Rust 1.80+** (`stable-x64-pc-windows-msvc`).

```powershell
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```

The optimized binary is written to `target\release\omninotes.exe`.

---

## Architecture & Security

<details>
<summary>Click to expand source layout and security notes</summary>

<br />

```text
src/
  main.rs               Entry point and native window options
  app.rs                Top-level state, event routing, workers, shortcuts
  model.rs              Core data model (WorkspaceData, Notebook, Page, Stroke)
  history.rs            Per-page undo/redo snapshot stack
  engine/
    ink.rs              Streamline smoothing, ribbon meshes, eraser hit tests
    shapes.rs           Geometric shape snapping and scribble-erase recognition
    lasso.rs            Freeform polygon hit testing and batch transforms
    pdf.rs              Async PDF importer, TOC outlines, metadata extraction
    pdf_render.rs       In-process Windows.Data.Pdf WinRT rasterizer worker
    raster.rs           tiny-skia PNG rasterizer for export and vision snapshots
    export.rs           Multi-page PDF, SVG, PNG, and Markdown exporters
    ollama.rs           llama.cpp, Ollama, and OpenAI-compatible /v1 client
    mcp.rs              Built-in tools and external HTTP JSON-RPC MCP client
    storage.rs          Atomic .tmp/.bak persistence and PDF cache resolution
    security.rs         SHA-256 locking, SSRF filters, size caps, sanitization
  ui/
    theme.rs            Paper Light / Ink Dark palettes and font setup
    motion.rs           Spring damping and easing curves for drawers/panels
    icons.rs            4x-supersampled illustrated PNG icon cache
    library.rs          Shelf Grid / List views, search, sort, tags, properties
    toolbar.rs          Two-row editor header, popovers, Pen | Tablet toggle
    canvas.rs           Interactive canvas, PDF textures, ruler, zoom box
    pages_panel.rs      Virtualized thumbnails, drag-reorder, TOC, tags, export
    sidebar.rs          Notebook sections and template properties
    ai_panel.rs         Local AI chat drawer, model picker, quick actions
    flashcards.rs       Leitner spaced-repetition review modal
    modals.rs           Command palette, shortcuts, Add Page, MCP, layers, history
    templates.rs        11 procedural stationery templates across 5 themes
```

**Security guarantees:**
- Atomic workspace writes via unique sibling `.tmp` files and `.bak` recovery backups.
- Loopback-only AI defaults unless explicitly opted in; SSRF filtering blocks RFC 1918, link-local, IMDS, and loopback `web_fetch` targets with automatic redirects disabled.
- Notebook passwords use 100,000-round salted SHA-256 hashes.
- Imported coordinates, stroke counts, XML/SVG output, and PDF strings are clamped and sanitized.

</details>

---

## License

MIT — see [LICENSE](LICENSE).
