# Omninotes

Omninotes is a native Windows desktop note-taking, PDF annotation, and local AI workspace written in Pure Rust using `eframe`/`egui`, `tiny-skia`, `lopdf`, and Windows `Windows.Data.Pdf`. It compiles to a single standalone executable (`~12.8 MB`) with no Electron, Node.js, or WebView runtime overhead.

**Latest Release:** [Omninotes v2.4.1](https://github.com/yash-aeron/Omninotes/releases/latest) | **License:** [MIT](LICENSE) | **Platform:** Windows 10/11 (x64)

![Omninotes Paper Light PDF editor showing Goodnotes-style illustrated toolbar, Pen sub-toolbar, and margin annotation](docs/screenshots/editor-light-pdf.png)

## Screenshots

<table>
  <tr>
    <td width="50%">
      <strong>Notebook library in Paper Light with folders and custom logo</strong><br />
      <img src="docs/screenshots/library.png" alt="Omninotes Paper Light notebook shelf displaying six cloth-bound notebooks, folder tabs, search bar, and custom O/N pencil logo" />
    </td>
    <td width="50%">
      <strong>Collapsible page groups and visual stickers picker</strong><br />
      <img src="docs/screenshots/pages-and-stickers.png" alt="Omninotes virtualized Pages drawer showing color-coded collapsible page groups with PDF thumbnails alongside the 3-column Stickers and Elements picker" />
    </td>
  </tr>
  <tr>
    <td width="50%">
      <strong>Ink Dark studio with 2.4x Precision Zoom Writing Box</strong><br />
      <img src="docs/screenshots/editor-dark-annotated.png" alt="Omninotes Ink Dark studio with 2.4x Precision Zoom Writing Box magnifying a calculus equation and ink annotations at 1:1 fidelity" />
    </td>
    <td width="50%">
      <strong>Local AI assistant powered by llama.cpp and Nanbeige 4.3</strong><br />
      <img src="docs/screenshots/ai-assistant.png" alt="Omninotes Local AI Assistant connected to llama.cpp server on port 8081 running Nanbeige 4.3-3B GGUF summarizing the active PDF page" />
    </td>
  </tr>
</table>

## Capabilities

### Stylus ink and annotation tools
- **Variable-width ribbon ink engine:** Uses exponential moving average streamline smoothing and normal-vector offsets rendered as GPU triangle-strip meshes (`src/engine/ink.rs`).
- **Brushes, color wheel, and dual-mode eraser:** Ballpoint, Fountain, Calligraphy, Brush, and translucent Highlighter paired with an HSV Color Wheel picker, Standard (segment-splitting) and Whole-Stroke erasers, and toggleable scribble-to-erase gestures.
- **Draw and Hold snapping and unified lasso:** Hold at the end of a stroke (`550 ms`) to snap into a live adjustable Line, Circle, Rectangle, or Triangle; circle handwriting, typed text blocks, code blocks, images, or stickers with the dashed Lasso tool to move, proportionally resize via 4 corner handles, recolor, duplicate, or delete (`Delete`/`Backspace`).
- **Study and presentation modes:** Active-recall Study Tape strips (click to hide or reveal), fading Laser Pointer, 2.4x Zoom Writing Box, rotatable straightedge ruler, auto-focused inline Text Boxes, 1-click Image insertion, Leitner spaced-repetition flashcards (`src/ui/flashcards.rs`), and 11 paper templates across 5 page themes.

### PDF rendering, large-book import, and selective export
- **Native Windows PDF rasterizer:** Uses `Windows.Data.Pdf` in-process via WinRT (`InMemoryRandomAccessStream` in an STA worker thread) so embedded JPEG/Flate images, fonts, equations, and vector diagrams render crisply on both the editor canvas and page thumbnails. Maintains LRU caches of 16 full-resolution pages (`1400 px`) and 48 drawer thumbnails (`180 px`) with adjacent-page prefetching (`src/engine/pdf_render.rs`).
- **Large-book background importer:** Parses PDFs up to `512 MB` and `5,000` pages on a worker thread via `lopdf`, resolving inherited `MediaBox`, `CropBox`, and `Rotate` attributes and falling back to native Windows page sizing if a PDF uses XRef quirks (`src/engine/pdf.rs`).
- **In-place legacy PDF relinking:** Notebooks created before file-backed PDF caching show an inline **Relink Source PDF...** banner on the page so you can link the original `.pdf` file without losing existing strokes, tags, or bookmarks.
- **Export formats:** Export full notebooks or multi-page selections (`Select` -> `Export PDF`) as PDFs preserving rendered PDF page backings, pasted images, and vector ink annotations (`src/engine/export.rs`), or export single pages to SVG, PNG (`src/engine/raster.rs`), and Markdown.

### Workspace layout and theme system
- **Two-row Goodnotes-style header and illustrated icons:** Row 1 holds Library navigation, notebook tabs, page title, live `Saved` / `Saving...` autosave pill, and Add Page; Row 2 provides 4x-supersampled illustrated PNG icons (`assets/icons/`) for Lasso, Pen, Eraser, Text, Visual Stickers, Image, Shapes, Study Tape, Laser, Hand, and Tools alongside Export and Overflow popovers (`src/ui/toolbar.rs`, `src/ui/icons.rs`).
- **Visual Stickers & Elements picker:** Dedicated 3-column miniature visual grid popover for sticky notes, badges (`IMPORTANT`, `TO-DO`, `EXAM TIP`, `KEY IDEA`), checklist boxes, stars, callouts, and saved custom elements (`src/ui/toolbar.rs`).
- **Editorial theme pair:** Defaults to Paper Light (`#FFFCF0` primary, `#F2F0E5` secondary, `#BC5215` terracotta accent) and includes Ink Dark (`#100F0F` primary, `#1C1B1A` secondary, `#DA702C` accent) using Windows `Segoe UI`, `Georgia`, and `Cascadia Mono` typography (`src/ui/theme.rs`).
- **Virtualized pages drawer with collapsible groups:** Displays Grid, List, and Bookmarked views for multi-hundred-page books, auto-grouped PDF book sets, browser-style collapsible `PageGroup` headers, batch multi-page `Group`, `Export PDF`, and `Delete` actions, a `Go to Page #` jump box, and password-locked notebooks using 100,000-round salted SHA-256 hashes (`src/ui/pages_panel.rs`).

### Local AI (`llama.cpp` + Ollama) and MCP hub
- **First-class `llama.cpp` GGUF launcher & auto-detection:** Auto-discovers `llama-server` and local `.gguf` models (such as Nanbeige 4.3), lets you start/stop `llama-server` directly from the Assistant drawer, scans `:8081`, `:8080`, `:11434`, and `:1234` via **Auto-Detect**, and uses explicit `127.0.0.1` loopback routing with transparent text-only fallback for non-vision GGUF models (`src/engine/ollama.rs`, `src/ui/ai_panel.rs`).
- **Editable model selector and vision OCR:** Pick discovered local models from the dropdown or type custom model names directly, attach a canvas raster PNG snapshot for multimodal models (`moondream`, `llava`), inspect extracted PDF/ink notes inside the scrollable collapsible **Page Transcription** section, and stamp responses onto the canvas or convert Q&A output into flashcards.
- **Built-in and external MCP tools:** Includes local `notes_search`, `notes_read_page`, `notes_create_page`, recursive-descent `calculator`, and SSRF-checked `web_fetch` tools, plus external HTTP JSON-RPC MCP server configuration (`src/engine/mcp.rs`).

### Security and storage guarantees
- **Retry-safe crash-proof autosave:** Debounces automatic saves (`~0.5 s` after edits with automatic retry on transient failure and toggleable Auto-Save), supports immediate `Ctrl + S` or header-pill saves, and writes workspace JSON atomically via unique sibling `.tmp` files and `.bak` backups in `%APPDATA%\omninotes\Omninotes\data` (overrideable with `OMNINOTES_DATA_DIR`).
- **Network and parser hardening:** Defaults AI requests to loopback hosts unless explicitly opted in, blocks RFC 1918/link-local/IMDS/loopback SSRF targets, disables automatic HTTP redirects, clamps imported coordinates and stroke counts, and sanitizes SVG/XML and PDF strings (`src/engine/security.rs`).

## Architecture

```text
src/
  main.rs               Application entry point and native window options
  app.rs                Top-level state, event routing, background workers, shortcuts
  model.rs              Core data structures (WorkspaceData, Notebook, Page, Stroke)
  history.rs            Per-page undo/redo snapshot stack
  engine/
    ink.rs              Streamline smoothing, variable-width stroke ribbons, eraser hit tests
    shapes.rs           Geometric shape snapping and scribble-erase recognition
    lasso.rs            Freeform polygon hit testing and batch stroke transforms
    pdf.rs              Async multi-hundred-page PDF importer and metadata extraction
    pdf_render.rs       In-process Windows.Data.Pdf WinRT rasterizer worker
    raster.rs           tiny-skia PNG rasterizer for export and vision snapshots
    export.rs           Multi-page vector PDF, SVG, PNG, and Markdown exporters
    ollama.rs           Ollama and OpenAI /v1 local LLM client
    mcp.rs              Built-in tools and external HTTP JSON-RPC MCP client
    storage.rs          Atomic .tmp/.bak workspace persistence and PDF cache resolution
    security.rs         SHA-256 locking, SSRF filters, size caps, and input sanitization
  ui/
    theme.rs            Paper Light / Ink Dark Flexoki palette and font installation
    motion.rs           Spring damping and easing curves for drawers and panels
    icons.rs            4x-supersampled Goodnotes-style illustrated PNG icon cache
    library.rs          Shelf Grid / List views, search, folder tabs, backup actions
    toolbar.rs          Two-row docked editor header and downward tool popovers
    canvas.rs           Interactive canvas, PDF texture rendering, ruler, zoom box
    pages_panel.rs      Virtualized page thumbnails, outline, tags, selective PDF export
    sidebar.rs          Notebook section navigation and template properties
    ai_panel.rs         Local AI chat drawer, model picker, quick canvas actions
    flashcards.rs       Leitner spaced-repetition review modal
    modals.rs           Command palette, Add Page, MCP Hub, History, Layers, Time-lapse
    templates.rs        11 procedural stationery templates across 5 page themes
```

## Download

Prebuilt Windows x64 binaries and checksums are available on the [Releases page](https://github.com/yash-aeron/Omninotes/releases/latest):

- `Omninotes-2.4.1-windows-x64.zip` (portable archive containing `Omninotes.exe`, `README.md`, and `LICENSE`)
- `Omninotes-2.4.1-windows-x64.exe` (standalone executable)
- `SHA256SUMS.txt` (SHA-256 verification file)

Verify a downloaded file in PowerShell before running:

```powershell
Get-FileHash .\Omninotes-2.4.1-windows-x64.zip -Algorithm SHA256
```

## Build from source

### Prerequisites
- Windows 10 or 11 (x64) with the Microsoft Visual C++ build tools
- [Rust](https://www.rust-lang.org/) 1.80+ (`stable-x86_64-pc-windows-msvc`)

### Commands

```powershell
# Run unit tests
cargo test

# Run strict lint checks
cargo clippy --all-targets -- -D warnings

# Run debug build
cargo run

# Build optimized standalone binary (target\release\omninotes.exe)
cargo build --release
```

## Local AI setup

1. Install or run any local AI server:
   - **`llama.cpp` (`llama-server` / Nanbeige 4.3 GGUF):** Place your `.gguf` model under `%USERPROFILE%\models` or browse to it inside the Assistant drawer under **llama.cpp GGUF Server**, then click **Start Server** (or connect to an already-running `llama-server` on `http://127.0.0.1:8081` or `:8080`).
   - **Ollama:** Run `ollama serve` and pull a model (for example `ollama pull llama3.2:1b` or `ollama pull moondream`), or click the **Ollama :11434** preset.
   - **LM Studio:** Enable the local server and click **LM Studio :1234**.
2. Click the Sparkles AI button in the top-left toolbar (or press `Ctrl + K` and select **Toggle Local AI Assistant**).
3. Click **Auto-Detect** (or **Check**) to load available models.

## Keyboard shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + S` | Force save workspace immediately (also auto-saves ~0.5 s after edits) |
| `Ctrl + K` | Open Command Palette |
| `Ctrl + P` | Toggle Pages Drawer |
| `Ctrl + B` | Toggle Notebooks & Sections Sidebar |
| `Ctrl + Shift + N` | Add New Page with Stationery Template |
| `Ctrl + Shift + M` | Toggle Precision Zoom Writing Box |
| `Ctrl + Z` / `Ctrl + Y` | Undo / Redo |
| `1` .. `5` | Select Ballpoint, Fountain, Calligraphy, Brush, or Highlighter |
| `6` / `7` / `8` | Select Eraser, Lasso, or Shape tool |
| `T` / `L` | Switch to Study Tape or Laser Pointer |
| `Space` (hold) / Middle drag | Pan canvas |
| Two-finger touchpad scroll | Pan canvas vertically and horizontally (`Shift + Wheel` pans horizontally) |
| Two-finger horizontal swipe | Turn to previous or next page when page fits width |
| Pinch / `Ctrl + Scroll` / `Ctrl + +` or `-` | Zoom canvas anchored at cursor |
| `ArrowUp` / `ArrowDown` / `ArrowLeft` / `ArrowRight` | Pan canvas (hold `Shift` for faster steps) and turn pages at page edges |
| `PageUp` / `PageDown` (`Alt + Left` / `Right`) | Jump to previous or next page |
| `Home` / `End` (`Ctrl + Home` / `End`) | Scroll to top/bottom of page (or jump to first/last page with `Ctrl`) |
| `Ctrl + 0` | Reset canvas zoom and pan |
| `Esc` | Dismiss open modal or popover |
| `F11` | Toggle Distraction-Free Focus Mode |

## License

MIT License. See [LICENSE](LICENSE).
