# SVault

**Air-gap-first, single-binary Rust offline knowledge vault, ternary triple graph (SPO/POS/OSP), World Factbook + 3D Globe/Maps workstation, Pack Store configurator, and Agentic MCP server.**

SVault ships as **one Rust binary** with:
- **Captured Rust Web UI** (`Axum` + `rust-embed` React/TypeScript SPA — zero Node runtime in production)
- **First-Class Ratatui TUI** (`svault tui`) — 100% keyboard-driven
- **Unified Theme Engine** — ClusterNAS `titanium` & `charcoal`, `holodeck-tactical`, `e-ink`, plus native declarative **Omarchy `colors.toml`** theme plugin discovery with WCAG 4.5:1 contrast auto-repair
- **Neutral Vault Builder & Open Pack Format (`svault-pack/1`)** — import your own or third-party **Parquet**, **JSONL**, **CSV**, **Markdown**, **ZIM**, or **`.torrent`/magnet** packs straight into one searchable **FTS5 + Ternary Triple Index (SPO/POS/OSP) + Property Graph**
- **Built-In / BYO Agentic Chat + Native MCP** — works 100% offline with zero AI, or connects to your loopback Ollama/`llama-server` or a user-pinned LAN OpenAI-compatible server (`--llm-origin`) while keeping critical medical/water/edibility queries strictly **verbatim-only**
- **Always-Offline Intel Tools & Zero-Compute Exports** — `freeze`-inspired offline `leak_scan`, `email_header`, `codec_kit`, plus Zero-JS `<details>` HTML, Printable Manila Envelope (`@media print`), and receive-only CHIRP CSV (`Duplex=off`).

See [PACK_FORMAT.md](PACK_FORMAT.md), [CREDITS.md](CREDITS.md), [NOTICE.md](NOTICE.md), and [CONSOLIDATION_PLAN.md](CONSOLIDATION_PLAN.md).

---

## Quick Start

```bash
# 1. Build the captured React/TypeScript UI (embedded via rust-embed)
(cd ui && npm install && npm run build)

# 2. Run the full Rust workspace test suite
cargo test --workspace

# 3. Launch the single-binary Web UI (air-gapped by default on 127.0.0.1:7480)
cargo run --release --bin svault -- serve

# Or launch with a pinned local/LAN OpenAI-compatible inference server:
cargo run --release --bin svault -- \
  --llm-origin http://<lan-ai-host>:8080 \
  --llm-mode lan --llm-url http://<lan-ai-host>:8080 \
  serve --bind 127.0.0.1:7480

# Or launch the 100% keyboard-only Ratatui TUI:
cargo run --release --bin svault -- tui --theme omarchy
```

### CLI Examples

```bash
svault doctor
svault factbook US
svault search "Strait of Hormuz"
svault triple --predicate emergency
svault pack import ./my-dataset.parquet --name "Custom Parquet Pack"
svault ask "Compare power voltage and emergency numbers in Japan and Austria"
svault export zero_js_static --out ./usb-archive
svault export manila_envelope --out ./print-envelope
svault export chirp_csv --out ./radio
svault theme --check titanium
svault mcp
```

## Packaging

- **Omarchy Linux (`amd64-omarchy-linux`):** `packaging/omarchy/PKGBUILD`, `.desktop` launchers, and air-gapped systemd user unit (`IPAddressDeny=any`).
- **ClusterNAS App Store (FreeBSD Native):** `packaging/clusternas/svault-store.toml` + `rc.d/svault`.
- **Pinned-Checksum One-Line Installer:** `packaging/install.sh` (verifies `SHA256SUMS` against tagged releases on `https://github.com/macncrash/svault`).

## License

Dual-licensed under **MIT OR Apache-2.0**. See [NOTICE.md](NOTICE.md) and [CREDITS.md](CREDITS.md).
