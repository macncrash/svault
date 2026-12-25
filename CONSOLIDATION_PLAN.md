# SVault — Consolidated Architecture & Implementation Plan

> **Target Repository:** `https://github.com/macncrash/svault`  
> **License:** Clean-room **MIT / Apache-2.0** (original Rust implementation inspired by the intent and strengths of 6 open-source offline-survival projects, seeded from our own proven Rust/UI/OSINT projects, with explicit attribution in `CREDITS.md` / `NOTICE.md` and zero byte-for-byte copying).  
> **Review Lineage:** Audited by a **4-agent Claude Opus 5.6 swarm** (Overlap/Data, UI/TUI/Omarchy, AI/Graph/MCP, Security/Online/Deploy) and adversarially red-teamed by **Grok** (2 specialist audits: Security/Life-Safety/Licensing + Systems Pragmatism/Build Cliffs). All **20 P0 findings** and **28 P1 findings** from Grok's red-team are remediated directly in this plan.

---

## 1. Executive Summary & Vision

**SVault** consolidates the overlapping capabilities of six fragmented offline-preparedness tools (`SHTF`, `Survival-Data`, `hacktricks-survival`, `offline-wiki`, `project-nomad`, and `survival-station`) into **one air-gap-first, single-binary Rust knowledge workstation**:

- **CIA World Factbook + Offline Wikipedia + Action Playbooks + Maps + Agentic AI** in one relocatable, zero-cloud-dependency archive.
- **Captured Rust Web UI (`Axum` + `rust-embed` React/TypeScript/Tailwind SPA)** with **zero Node/Bun runtime dependency** in production, paired with a first-class **Ratatui TUI** sharing the same Rust `Engine`.
- **Theme-First & 100% Keyboard-Only Control (Omarchy-Native):** Ships with **ClusterNAS Titanium & Charcoal**, **Holodeck Tactical**, and **E-Ink/Print** themes, plus native declarative **Omarchy `colors.toml` theme plugin** hot-reloading and conflict-linted modal/chorded keyboard navigation across Web UI and TUI.
- **Source-First Life-Safety + Built-In/BYO Agentic Chat + Native MCP:** No-AI mode is the complete base product. When an LLM is connected—loopback Ollama/`llama-server`, an explicitly pinned LAN OpenAI-compatible server (`--llm-origin` / `SVAULT_LLM_URL`), or startup-pinned frontier CLIs—critical medical/dosing/edibility queries stay strictly **verbatim-passage + closed-schema fact table only** (never LLM paraphrase), while general research, Factbook synthesis, and OSINT workflows gain full agentic + MCP power behind a single approval-gated `ToolRegistry`.
- **Air-Gap by Default, Hardened Online Optional:** Embeds `freeze`'s offline DFIR/OSINT analyzers always, and gates online `birdlock` OSINT, `freeze` web/RDAP tools, and **Holodeck-inspired live global situational feeds** (cached atomically on disk for survival after grid-down) behind explicit OS + application egress controls.
- **Multi-Channel Native Packaging:** Built for **Omarchy Linux (`x86_64` `.pkg.tar.zst`)**, **ClusterNAS App Store** (FreeBSD native `catalog.toml` entry), macOS, Windows, pinned-checksum one-line `install.sh` from GitHub Releases, optional low-power Wi-Fi hotspot appliances, and zero-compute **Manila Envelope / EPUB+PDF / zero-JS `<details>` HTML** disaster exports.

---

## 2. Six-Repo Overlap Audit & Clean-Room Attribution

### 2.1 Overlap & Consolidation Matrix

| Capability | `SHTF` | `Survival-Data` | `hacktricks-survival` | `offline-wiki` | `project-nomad` | `survival-station` | **SVault (Clean-Room Consolidation)** |
|---|---|---|---|---|---|---|---|
| **Runtime** | Shell, MD, PDFs | Static HTML/PDFs | Tauri v2, Svelte, Node | Python, PowerShell | AdonisJS + 6+ Docker containers | FastAPI + Docker + PWA | **5-crate Rust workspace → 1 binary** (Web UI via `rust-embed` + `Ratatui` TUI); Docker strictly optional |
| **OS Support** | macOS-biased | Any browser | Win/macOS/Linux | Windows-only | Debian/Ubuntu only | Ubuntu 24.04 only | **Omarchy/Arch Linux, FreeBSD (ClusterNAS), macOS, Windows** |
| **ZIM / Wikipedia** | Kiwix app / raw serve | None | `kiwix-serve` | `libzim` (C++) | `kiwix-serve` container | `kiwix-serve` container | **Pure-Rust ZIM reader** + bundled SQLite FTS5 indexing (zero C++ `libzim` / GPL contamination) |
| **Full-Text & Vector Search** | None | None | FTS5 + fake 48-d word hash | Xapian + FTS5 + `.npy` | MySQL + Qdrant 768-d | FAISS (`top_k=1`) | **Bundled SQLite FTS5** (tables preserved) + in-process Rust ANN vectors + **CSR Property Graph + Louvain** |
| **AI & Life-Safety** | Ollama / `llama.cpp` chooser | None | Ollama + RAM guard | Ollama + quote verifier | Ollama (**silently uses memory!**) | `phi3:mini` (**uncited OCR drug guessing!**) | **No-AI base product** + **Verbatim-only critical medical/dosing/edibility** + verified RAG for non-critical queries + BYO Chat/CLIs/MCP |
| **Maps, Globe & Routing** | QGIS, OSM PBF, 66 GB GeoPDF | None | None | Leaflet + A\* routing | PMTiles (MapLibre v4) | MBTiles (`tileserver-gl`) | **MapLibre GL + PMTiles** (2D first → optional WebGL2 3D Globe) + **OSM POI/route** + TUI POI list + optional Braille map |
| **Structured Facts / Factbook** | Regional prose (West Coast) | None | None | Hardcoded Gulf numbers | Natural Earth + 259k openFDA labels | Foreign drug trade names | **Frozen CIA World Factbook** (`sources.lock` + GEC↔ISO crosswalk) + Natural Earth + openFDA + regional overlays + typed constants |
| **Exports & Paper Resilience** | **Manila envelope, cards, Kindle** | **Static disc/USB HTML** | **Tiered manifests, USB pack** | None | **Auto-update dry-run** | **8W Wi-Fi hotspot** | **Zero-JS `<details>` HTML + `@media print`/Typst Manila Envelope + EPUB3/PDF** + scoped data SKUs |
| **License Posture** | MIT | Missing `LICENSE`; copyrighted books & weapons PDFs | Missing root `LICENSE` (Cargo.toml MIT) | MIT | Apache-2.0 | **CC BY-NC 4.0** | **Clean-room MIT / Apache-2.0**; zero code copied from CC BY-NC `survival-station`; `Survival-Data` completely excluded |

### 2.2 Crown Jewels (Ideas Preserved) & Anti-Patterns Eliminated

- **Ideas Preserved (with proper credit in `CREDITS.md` / `NOTICE.md`):**
  - *From `SHTF`*: Action-first playbooks, fail-closed printable Manila Envelope, accessibility/renter/low-income emergency cards, hardware model lane chooser, Kiwix OPDS discovery, machine-translation safety rule.
  - *From `Survival-Data`*: Zero-runtime static HTML archive readable from optical media/USB in any browser (rebuilt cleanly with `<details>`, zero JS, zero external URLs, zero `Survival-Data` files).
  - *From `hacktricks-survival`*: Content-addressed originals vs. rebuildable derivatives, tiered bilingual profiles, resumable pack downloads, cross-platform RAM safety guard.
  - *From `offline-wiki`*: Strict citation provenance (page/heading/OCR flags), quote/number verification mindset, offline nearest-hospital routing, and safety regression eval suite.
  - *From `project-nomad`*: Structured openFDA drug labels & conditions schema, Natural Earth country boundaries, PMTiles regional extraction, and deterministic dry-run auto-update policy (`--scenarios`, cool-off, failure backoff).
  - *From `survival-station`*: Concept of an ~8W headless Wi-Fi hotspot appliance and camera→OCR→translate field workflow (strictly clean-room reimplemented, zero code/schema copied due to CC BY-NC 4.0).
- **Seeded From Our Own Projects (First-Party Reuse):**
  - **ClusterNAS & Periodic**: Single-binary Axum + `rust-embed` SPA pattern, exact `--cn-*` Titanium/Charcoal design system, Copilot drawer, MCP server, ClusterNAS `catalog.toml` App Store format, `clusternas-keyvault` AEAD crypto patterns.
  - **RTX-3050 AI Bakeoff Studio**: Multi-endpoint `LlmRouter` (local LAN clusters + locked-down `claude` CLI + per-lane semaphores + portable `<tool_call>` mini-harness).
  - **Freeze & Birdlock**: `#![forbid(unsafe_code)]` offline DFIR/OSINT analyzers, strict SSRF/DNS-pinning egress discipline, mandatory secret redaction, `0700`/`0600` private case management.
  - **Holodeck**: Visual/conceptual inspiration only (full-bleed tactical HUD palette, Globe/Map/Graph/Split mental model, Louvain community detection, spherical geodesic arcs, live situational feed schema) — zero C++/Vulkan or Cesium Ion cloud dependencies.
- **Anti-Patterns Explicitly Eliminated:**
  - `project-nomad`'s silent ungrounded LLM fallback (`constants/ollama.ts:336-341`); `survival-station`'s uncited `phi3:mini` OCR drug guessing; `offline-wiki`'s HTML `<table>` stripping in ZIMs; `SHTF`'s conflicting bleach concentration ratios & ambiguous NOAA WX1 numbering; `hacktricks-survival`'s self-signing of `sha256: null` packs & 48-d fake semantic hashes; Docker-socket-mounted `:latest` stacks; wildcard CORS; hardcoded hotspot passwords (`tundra-2026`).

---

## 3. Grok Adversarial Red-Team Findings & Plan Remediations

Two independent Grok red-team reviews returned an initial **NO-GO** on the draft 22-crate architecture, surfacing **20 P0** and **28 P1** concrete flaws. Every single P0 and key P1 finding has been remediated below and baked into Sections 4–9:

| ID | Grok Red-Team Finding (P0) | Architectural Remediation Locked Into This Plan |
|---|---|---|
| **RT-P0-1** | **22-crate paralysis** & HTTP-LCD `Engine` trait causing compile-graph & feature-flag explosion. | Collapsed workspace to **5 lean crates + 1 binary** (`svault-net`, `svault-core`, `svault-engine`, `svault-ui`, `svault`). Internal modules replace micro-crates; `Engine` exposes coarse-grained async RPCs (`search`, `factbook`, `graph`, `ask`, `execute`) rather than per-keystroke RPCs. |
| **RT-P0-2** | **C++ `libzim` + SQLite extensions** break FreeBSD/Omarchy/macOS/Windows cross-builds & pull **GPLv2+** into MIT binary. | **Eliminate `libzim` completely** from SVault; use a **pure-Rust ZIM reader** + bundled pinned SQLite amalgamation (`FTS5` + `R-tree`, **zero loadable extensions**). Vectors live in-process in Rust (binary+int8 / HNSW file beside `library.db`). Optional C++ `kiwix-serve` stays an external unbundled user tool. |
| **RT-P0-3** | **63-bit BLAKE3 integers** overflow JS `Number` (`2^53-1`), silently aliasing Graph/Map joins in React/MapLibre. | Internal `u64` inside Rust ONLY; **opaque hex strings (`"b3:<16-hex>"`)** everywhere in JSON, TypeScript, SSE, MCP, and MapLibre feature IDs. |
| **RT-P0-4** | **`PolicyHttpClient` wrapping `curl` subprocess** suffers TOCTOU, HTTP/2 coalescing, Happy Eyeballs, and post-read byte caps. | Replace `curl` with a **pure-Rust `rustls` client** in `svault-net` connecting solely to a pre-resolved, SSRF-validated `SocketAddr`, verifying TLS SAN + `peer_addr() == permit.ip`, HTTP/1.1 only, zero auto-redirects, streaming byte caps, and loopback-pinned `socks5h://` proxy support. |
| **RT-P0-5** | **Process-local `--allow-network` ceiling** is not a kernel invariant across OSes; `10.42.0.0/24` in systemd `IPAddressAllow` exposes private binds. | Pair `svault-net`'s single-socket-owner compile boundary (`deny(network)` everywhere else) with OS enforcement: Linux systemd `IPAddressDeny=any` (private service allows `127.0.0.1/32` ONLY, never `10.42.0.0/24`), FreeBSD Capsicum/jail + `pf`, and isolated hotspot network namespace. |
| **RT-P0-6** | **Session token in `#token=` URL fragment** is XSS-exfiltrable and leaks into browser history/logs. | **Zero secrets in URLs.** One-time `POST` bootstrap (from local Unix socket / CLI printed one-time code / OS keychain) sets an `HttpOnly; SameSite=Strict` cookie (`__Host-svault` under TLS) paired with strict `Host`, `Origin`, and `Sec-Fetch-Site` validation. |
| **RT-P0-7** | **ZIM HTML on a second `127.0.0.1` port** still shares host cookies and is vulnerable to DNS rebinding / service-worker caching. | Render sanitized ZIM HTML strictly inside an **opaque null-origin `<iframe srcdoc>`** with `sandbox=""` (never combining `allow-scripts` + `allow-same-origin`), disable service workers on UI origin, bind IP only (reject `localhost` Host rebinding), and strip all scripts/remote URLs in Rust (`ammonia`). |
| **RT-P0-8** | **`--hotspot-open` on `10.42.0.1`** risks exposing unauthenticated LLM RAG, MCP, or private vault to strangers on open Wi-Fi. | Hotspot mode runs a **separate static + FTS5 + precomputed POI/routing read-only router** in its own bind/netns: **ZERO LLM**, **ZERO MCP**, **ZERO vault**, **ZERO grants**, **ZERO Medical/Secret/Case classes** on public packs. |
| **RT-P0-9** | **Quote-verified RAG can still kill people** (cherry-picked quote omitting contraindication in next paragraph, OCR digit misreads, wrong child/adult scaling, repair hallucinating another chunk, indirect prompt injection from feeds/notes). | **Hard Life-Safety Rule:** SVault is positioned honestly as a **Source Reference Library**, never a clinician. For critical classes (`Medical`, `Edibility`, `WaterChemical`, `Radiation`, `Pediatric`, classified via conservative keyword-OR ensemble), **LLM prose generation and repair are disabled completely** — SVault returns **verbatim authoritative passages + closed-schema signed fact tables + contraindication/recall notices + freeze dates** only! Feeds ingest **schema-only** (numbers/enums, never raw HTML into RAG); `user.db` notes never enter safety lanes. |
| **RT-P0-10** | **MCP confused deputy & approval fatigue** (hash-only prompts, FD inheritance, local-AI preset SSRF trampoline). | Approval binds **canonical CBOR of `(tool, args, cwd, permit, resource_ids)`** and renders human-readable args (never raw hashes); stdio MCP children spawn with clean FDs/env and zero vault FD access; MCP disabled on hotspot & off by default on LAN; LAN LLM origins require explicit startup pinning (`--llm-origin`) scoped to `llm.local` only (default `127.0.0.1` + offline stub). |
| **RT-P0-11** | **GPL-3.0 (`email-data.json`) / CC BY-SA 4.0 (`wmn-data.json`) / CC BY-NC (`survival-station`) / `Survival-Data` contamination.** | Zero GPL/CC-BY-NC code or data bundled in MIT/Apache binary or ClusterNAS/Omarchy packages. `birdlock` lists are opt-in runtime-fetched external packs with SPDX acceptance; `Survival-Data` is never imported; OSM routing packs carry ODbL attribution; Factbook archive carries USG attribution + explicit non-endorsement notice (no CIA seal); dated clean-room design log maintained. |
| **RT-P0-12** | **Plaintext vault at rest, WAL on FAT32/SD, weak backup AAD.** | Encrypt `vault/` and `user.db` at rest via OS keystore key-wrap (plus mandatory recovery key & `zxcvbn` check); `SVB1` backup AAD upgraded to **`vault_id \|\| chunk_index \|\| prev_chunk_hash \|\| is_last`**; redact `Secret`/`Medical` **before** indexing and never embed `Secret` chunks into unencrypted vectors; use SQLite `DELETE` journal + `synchronous=FULL` for portable/USB/SD SKUs; single-writer daemon lock (`RemoteEngine` uses write RPCs, never dual SQLite handles). |
| **RT-P0-13** | **AZW3 generation in Rust is infeasible; FAT32 `<4 GiB` breaks on full Wikipedia/world tiles; MapLibre v5 CSP traps.** | **Drop AZW3** → ship **EPUB3 + Print-CSS PDF** (HTML `@media print` default, optional Rust `typst` automation). Split offline data into explicit **Data SKUs** (`svault-core`, `svault-factbook`, `svault-maps-z8`, `svault-maps-region`, `svault-wiki-curated`) so USB/FAT32 exports stay <4 GiB. Design Axum CSP explicitly with `worker-src 'self' blob:` for MapLibre/PMTiles, ship **2D Map first**, gate **3D Globe** behind WebGL2 hardware capability (auto-disabled on software GL), and keep Mode C zero-JS `<details>` HTML as a completely separate static template renderer. |
| **RT-P0-14** | **"Rebuildable `library.db`" without pinned archives drifts silently.** | Mandatory **`sources.lock`** pinning exact URL, retrieval date, license SPDX, and SHA-256 for every Factbook snapshot, Natural Earth release, openFDA dump, and curated ZIM. |

---

## 4. Lean 5-Crate Rust Workspace & Data Architecture

### 4.1 Workspace Structure

```text
svault/                                # https://github.com/macncrash/svault
├── Cargo.toml                         # Rust workspace (edition 2021, #![forbid(unsafe_code)] in net/core-vault/tools)
├── CREDITS.md                         # Attribution to the 6 inspiration repos + upstream open data
├── NOTICE.md                          # SPDX licenses, ODbL/USG/openFDA notices, no-endorsement statements
├── sources.lock                       # Pinned URLs, as-of dates, SPDX licenses, SHA-256 hashes for all data packs
├── crates/
│   ├── svault-net/                    # SOLE crate allowed network sockets: rustls pinned-IP PolicyHttpClient, Ceiling, Switch, Grant, EgressPermit
│   ├── svault-core/                   # Modules: proto (b3: string IDs), store (bundled SQLite FTS5+R-tree), zim (pure-Rust),
│   │                                  #   ingest, facts, graph (CSR + deterministic 2-level Louvain), geo (PMTiles/Natural Earth/Factbook crosswalk/routing),
│   │                                  #   vault (OS-wrapped at-rest encryption, pre-index redaction, SVB1 hash-chained backups),
│   │                                  #   packs (trust states, ETag resume, dry-run auto-update), export (zero-JS HTML, @media print/Typst, EPUB3)
│   ├── svault-engine/                 # Coarse-grained Engine trait (LocalEngine / RemoteEngine), Source-First Safety Pipeline & Verified RAG,
│   │                                  #   LlmRouter (none/local/pinned-LAN/BYO/pinned CLIs + RAM guard),
│   │                                  #   unified approval-gated ToolRegistry, embedded freeze offline analyzers, gated birdlock/Holodeck feeds,
│   │                                  #   thin MCP server (/mcp + /mcp/sse + stdio) & schema-pinned MCP client
│   ├── svault-ui/                     # Unified Theme Engine (Titanium/Charcoal/Holodeck/E-Ink + Omarchy colors.toml watcher w/ O_NOFOLLOW),
│   │                                  #   single Rust Keymap registry (emits keymap.json at build), rust-embed React SPA, Ratatui 0.30 TUI
│   └── svault/                        # Single CLI binary (serve | tui | search | ask | factbook | pack | export | mcp | theme | doctor) + Axum server
├── ui/                                # React 19 + TypeScript + Vite 6 + Tailwind 3.4 + MapLibre GL (built via Bun, verified by build-meta.json hash)
├── packaging/
│   ├── omarchy/                       # Arch PKGBUILD, svault.desktop, systemd user/system units, omarchy-theme hook doc
│   ├── clusternas/                    # FreeBSD catalog.toml app entry, rc.d/svault, pf/jail profile
│   └── install.sh                     # Version-pinned, SHA-256 + Ed25519 signature-verified one-line installer
└── fixtures/                          # Shared Rust/TS test vectors (keymap, Omarchy themes, Factbook crosswalk, routing, safety verifier)
```

### 4.2 Portable Directory & Split-Database Layout

```text
SVAULT_DATA/                           # Relocatable; all internal paths relative (library mountable read-only)
├── manifest.json                      # Installed packs, editions, SHA-256 hashes, trust states (publisher-verified|pinned|tofu-recorded|unverified)
├── library.db                         # Rebuildable immutable SQLite (FTS5 + typed facts + graph tables + R-tree POIs; opened RO while serving)
├── vectors.bin                        # Optional in-process Rust quantized vector index (512-d binary+int8; never stores Secret/Medical vault chunks)
├── blobs/sha256/<ab>/<hash>           # Deduplicated immutable originals (ZIM, PDF, EPUB, PMTiles, Factbook raw archive)
├── feeds/<feed_id>/                   # Durable on-disk per-feed last-good snapshots (objects/<sha256>.{raw,json}, receipts.jsonl, current.json)
└── vault/                             # Private 0700 (encrypted at rest via OS keystore wrap; refused on FAT/exFAT; excluded from share packs)
    ├── user.db                        # Notes, chats, OSINT cases, approvals, audit log (DELETE journal; links to library.db via "b3:<hex>" IDs)
    ├── household/                     # Roster, summons cards, emergency contacts
    ├── keys/secrets.enc               # Encrypted BYO API keys (wiped automatically on scheme/host/port origin change)
    └── backups/*.svb1                 # Chunked hash-chained AAD Argon2id + AES-256-GCM encrypted backup bundles
```

---

## 5. CIA World Factbook, Offline Wikipedia, Property Graph & Hybrid Search

### 5.1 CIA World Factbook & Regional Safety Overlays
Because the CIA retired live World Factbook publishing in early 2026, SVault imports a **frozen, cryptographically hashed public-domain archive** pinned in `sources.lock` (with clear USG public-domain attribution, as-of date on every card, and no CIA seal):
- **Reviewed GEC/FIPS ↔ ISO Crosswalk (`crosswalk.csv`):** Explicitly resolves Factbook code collisions (e.g., Factbook `AU` = Austria vs. ISO `AU` = Australia) to ISO 3166-1/2 codes and Natural Earth polygon IDs. Disputed territories render every claimant record transparently.
- **Facts as Typed Data, Not Fragile Prose:** Stores both `raw_text` (`"3.2% (2023 est.)"`) and parsed typed fields (`value`, `unit`, `as_of`, `source_sha256`, `status: known|unknown|disputed`, `expires`).
- **Regional Overlays & Datasets:** Layers subdivision overlays (`US-WA`, `US-OR`, `BH`, `SA-04`) carrying country-keyed emergency numbers, IEC voltages/plugs, frequency-keyed radio/NOAA/ARES tables (keyed by **Hz + mode**, never ambiguous WX channel numbers, CHIRP `Duplex=off` receive-only default on non-certified bands), CDC/WHO health references, and pinned openFDA drug labels (explicitly stamped with freeze date + recall freshness notice).
- **Data-Driven Emergency Cards (`vault.card/1`):** Playbooks and printable cards pull constants (`{{constant:water.bleach.clear}}`) and local numbers (`{{place.emergency.numbers.ambulance}}`) directly from typed fact tables, failing card builds hard if any required fact is missing.

### 5.2 Embedded Property Graph & 5-Lane Hybrid Search (Zero External Daemons)
All search and graph traversal run inside the single Rust binary—zero Neo4j, Qdrant, or MySQL daemons:
- **5 Independent Retrieval Lanes** (weighted Reciprocal Rank Fusion `k=10`, so lexical/fact hits never disappear when vectors are off):
  1. **SQLite FTS5 (BM25)** over playbooks, Factbook dossiers, PDFs, EPUBs, Markdown, OCR'd pages, and **preserved dosing tables** (every row retains its column headers).
  2. **Title, Alias & Acronym Lane** (IFAK, GMRS, CBRN, foreign drug trade names).
  3. **Typed Facts Lane** (`facts` table: exact source spans for doses, ratios, durations, frequencies, prohibitions).
  4. **In-Process Quantized Vectors** (optional `vectors.bin`, binary Hamming + int8 rescoring; ~32 MB RAM for 500k chunks; model digest + prefix locked; cleanly skipped when no embedder is installed).
  5. **Property Graph Expansion (`ArcSwap<Csr>` + Deterministic 2-Level Weighted Louvain):**
     - *Node kinds:* `Region` (Factbook countries + authored regions like `region:cascadia`), `WikiArticle`, `Playbook`, `EmergencyCard`, `MedicalProtocol`, `Substance`, `GeoPOI`, `RadioFreq`, `Hazard`, `Chokepoint`, `OSINTEntity`, `Case`, `UserDoc`.
     - *Typed edges:* `CITES`, `EXTRACTED_FROM`, `TREATS` (**reviewed-only**), `CONTRAINDICATED_WITH` (unreviewed surfaced as explicit warning), `REQUIRES_TOOL`, `LOCATED_IN`, `BORDERS`, `NEAR_POI`, `AFFECTED_BY`, `RELATED_TOPIC`.
     - *Reproducible Louvain:* Sorted neighbors + lowest-community-ID tie-breaking guarantee identical clusters across builds for graph UI browsing and result diversity (never used as medical evidence).
- **Pure-Rust ZIM Reader:** Validates headers (≥80 bytes, magic, bounds, write-quiescence) before reading; extracts curated ZIMs (WikiMed, zimgit, Ready.gov, Wikivoyage) straight into SVault's FTS5 index; supports fast title-prefix + on-demand reading for giant full-Wikipedia ZIMs; renders sanitized HTML only inside a null-origin `<iframe srcdoc sandbox="">`.

---

## 6. Source-First Safety Engine, Built-In/BYO Chat & Native MCP

### 6.1 Two-Tier Retrieval & AI Safety Policy
SVault explicitly separates **Critical Life-Safety Queries** from **General Knowledge & Analysis**:
1. **No-AI Mode (Base Product — 0 MB VRAM):** Works identically on an 8W N150 box or a 128 GB workstation. Returns matched Emergency Cards, Typed Facts with exact quotes, ranked Passages, grouped Graph Neighborhoods, and honest `missing_packs` notices.
2. **Critical Life-Safety Tier (`Medical`, `Edibility`, `WaterChemical`, `Radiation`, `Pediatric`):**
   - Detected via conservative keyword-OR + classifier ensemble (fail-closed — e.g., *"my kid ate foxglove, story time"* still triggers critical mode).
   - **ZERO LLM prose generation and ZERO repair loops.** SVault renders **verbatim authoritative passages + full dosing table rows + contraindication/recall notices + freeze dates + disclaimer** directly.
   - Edibility queries always display *"Never eat any wild plant or fungus on this app's say-so."*
   - `user.db` notes and unverified Holodeck feeds **never** enter critical lanes.
3. **General Synthesis & Agentic Tier (Factbook comparisons, geography, gear logistics, radio planning, OSINT/DFIR triage, infrastructure):**
   - Runs `Plan → 5-Lane RRF+Graph → Structured Claim Generation (no tools during generation; strict untrusted-data delimiters) → Deterministic Citation/Unit/Polarity Verifier → Single Repair Pass`.
   - Model memory is off by default and strictly quarantined in a collapsed "Unchecked Model Memory" box when enabled.

### 6.2 Built-In Chat, BYO Chat & Native MCP
Following `clusternas`, `periodic`, and `rtx-3050-tests`:
- **Built-In Copilot Drawer (Web) + Chat Pane (TUI)** powered by `LlmRouter`:
  - `none` (default deterministic stub — never phones home on fresh install).
  - `local` (loopback Ollama / `llama-server` on `127.0.0.1` with cross-platform RAM guard: Linux swap + available RAM, macOS `kern.memorystatus_vm_pressure_level`).
  - `lan` (explicitly startup-pinned LAN OpenAI-compatible servers via `--llm-origin` / `SVAULT_LLM_ORIGIN`, scoped strictly to `llm.local` so local inference works while air-gapped from the public internet).
  - `api` (opt-in HTTPS BYO OpenAI-compatible; encrypted key wiped automatically if scheme/host/port changes; env keys bound to `SVAULT_LLM_ORIGIN`).
  - `cli` (startup-pinned absolute binary + SHA-256 re-check for `claude` locked down with `--tools "" --strict-mcp-config --disable-slash-commands --no-session-persistence`; other CLIs like `grok`/`agy`/`opencode`/`codex` gated behind a canary isolation test).
  - Never auto-escalates from local to LAN/cloud; sending private `vault/` context to any cloud lane requires explicit per-turn approval.
- **Unified Approval-Gated `ToolRegistry` & Native MCP:**
  - Single dispatcher for Web UI, TUI, Built-In Agent, and MCP callers. Any non-`Read` action (`WriteLocal`, `Network`, `Download`, `Print`, `ExternalProcess`) returns a 120s proposal bound to **canonical CBOR of `(tool, args, cwd, permit, resource_ids)`** with human-readable argument rendering—approvable ONLY from an interactive local UI session (cookie + CSRF) or interactive TUI, never by an MCP token or chat text.
  - **MCP Server** (`POST /mcp` Streamable HTTP, `GET /mcp/sse` + `POST /mcp/messages`, `svault mcp` stdio with 1 MiB frame cap & panic isolation): exposes read-only tools (`svault_search`, `svault_read`, `svault_article`, `svault_playbook`, `svault_fact`, `svault_factbook`, `svault_graph`, `svault_map`, `svault_ask`, `svault_status`, `svault_action_result`); disabled on hotspot and off by default on LAN.
  - **MCP Client**: Opt-in local connections to `freeze` (offline mode, clean FDs) and `periodic` (materials/chemistry lookup — explicitly blocked from citing simulation predictions as medical advice), with tool schema-hash pinning.

---

## 7. Captured Web UI, Ratatui TUI, Omarchy Themes & 100% Keyboard Control

### 7.1 Shared Engine, Two First-Class Surfaces
- **Captured Rust Web UI:** React 19 + TypeScript + Tailwind 3.4 SPA built at compile time via Bun and embedded into `svault` via `rust-embed` (`build.rs` verifies `ui/dist/build-meta.json` hash on release builds; zero Node/Bun at runtime; source maps stripped).
- **First-Class Ratatui 0.30 TUI:** `svault tui` attaches to a running daemon via `$XDG_RUNTIME_DIR/svault/daemon.json` (`RemoteEngine`) or acquires the exclusive single-writer directory lock and runs `LocalEngine` directly—sharing exact `DocBlock` AST and `Citation` spans so citation `[3]` highlights the exact same passage in Web and TUI.
- **TUI Spatial Pragmatism:** TUI prioritizes high-speed **POI tables with distance, bearing, route steps, and Factbook tabs** plus collapsible Graph adjacency trees; Ratatui Braille 2D map / orthographic globe is an **optional visual garnish** (`--symbols ascii` fallback), never blocking usability.

### 7.2 Unified Theme Engine & Native Omarchy Plugin Support
- **Built-In Themes:**
  - `titanium` & `charcoal`: Exact ClusterNAS/Periodic machined `--cn-*` tokens mapped to `--sv-*` (eliminating hardcoded hex in `Layout`/`ui.tsx`; adding `rail-ink-*`, `on-signal`, `focus`, `selection`, `cat-1..6`).
  - `holodeck-tactical`: Deep space-navy HUD (`#020611` canvas, `#38bdf8` signal, self-hosted fonts).
  - `e-ink`: Zero-animation, zero-shadow monochrome (also drives `@media print`).
- **Native Omarchy Theme Integration (`colors.toml`):**
  - Auto-probes `~/.local/state/omarchy/current/theme/` first, then `~/.config/omarchy/current/theme/`, plus selectable themes from `$OMARCHY_PATH/themes/*`, `/usr/share/omarchy/themes/*`, `~/.local/share/omarchy/themes/*`, `~/.config/omarchy/themes/*`, and declarative custom themes in `~/.config/svault/themes/*.toml`.
  - Debounced directory watcher (150ms) hot-reloads `/theme.css`, live Web SSE `ThemeChanged`, MapLibre style palette, and Ratatui `Color::Rgb` within 1 second (never runs `omarchy-theme-set` from SVault).
  - **OKLab WCAG Auto-Repair:** Ensures ≥4.5:1 text contrast and ≥3:1 focus/icon contrast even on minimal `background`-only Omarchy themes (`svault theme check <slug>` audits every pair).
  - **Hardened "Code vs. Color" Boundary:** Declarative TOML ≤64 KB parsed with `O_NOFOLLOW` regular-file checks; ignores `.lua`/`.conf`/`.css` in Omarchy dirs; refuses `.lua`/`.sh`/`.js`/`.css`/SVG/executables in `svault` theme dirs; optional wallpaper PNG/JPEG/WebP ≤30 MB decoded in a sandboxed process and served by opaque ID (never `file://`); `svault-ui` theme module forbids `std::process`.

### 7.3 100% Keyboard-Only UX (Omarchy / Hyprland Native)
Single Rust keymap table compiles into `keymap.json` for the SPA and drives Ratatui, Command Palette (`Ctrl+K` / `:`), `?` help, and CI conflict-linting:
- **Modal Isolation (`Normal` / `Insert` / `Hint` / `Command` / `Confirm`):** Single-key shortcuts and chords NEVER fire inside text inputs (`Insert` mode), and single-key shortcuts can be toggled off (WCAG 2.1.4).
- **Never Collides With Hyprland / Omarchy:** Zero `Super` bindings; zero browser-reserved `Ctrl+W/T/N/Tab`; zero ambiguous terminal `Ctrl+I/M/H/[`.
- **Navigation Chords:** `gf` Factbook, `gw` Wiki, `gm` Map/Globe, `gg` Graph (`preset = "vim"` swaps `gg`/top with `gr`/Graph), `gp` Playbooks, `gc` Chat, `go` Online/OSINT, `gl` Library/Packs, `gs` System; `sf/sw/sm/sg/sc` sends selection to another view; `f` home-row hint mode; `1`-`9` (and `[12 Enter`) opens citation passage in split view.
- **Universal Emergency Chords (Normal mode from any view):** `ee` emergency numbers, `eh` nearest hospital, `ec` clinic, `ep` pharmacy, `ea` ambulance, `ef` fire, `ew` drinking water, `es` shelter.
- **Spatial & Graph Keyboard Controls:** Custom keyboard camera controller for Map/Globe (`hjkl`/`HJKL` pan, `+/-`/`0` zoom/fit, `p` 2D↔3D Globe toggle, `o` fly-to place/country/`lat,lon`, `r`/`R` route & drive/foot, `vg/vm/vo/vs` for `Graph` | `Map` | `Globe` | `Split`).

---

## 8. Offline Maps, 3D Globe & Optional Online Tools (`freeze`, `birdlock`, Holodeck Feeds)

### 8.1 Offline Maps, 3D Globe & Graph Split View
- **Data-Budgeted Offline Vector Engine:** **MapLibre GL + PMTiles + Protomaps** using explicit Data SKUs (`svault-maps-z8` world overview + regional z14 packs) + embedded Natural Earth borders + self-hosted glyphs/sprites (zero Esri/CartoDB/Cesium Ion requests). Axum CSP is designed explicitly for offline MapLibre (`worker-src 'self' blob:`).
- **2D Map First → Hardware-Gated 3D Globe:** Ships 2D offline PMTiles map first, then enables MapLibre v5 3D Globe projection with Holodeck-inspired styling (reticle, zoom-tier HUD, antimeridian-safe spherical geodesic arcs capped at 250) — automatically disabled on software GL / low-power 8W appliances.
- **Knowledge Graph Split View:** Server returns bounded neighborhoods (`≤1,500` nodes, cluster-collapsed); Web Worker `d3-force` + Canvas 2D stops ticking once settled; clicking a country or entity syncs Factbook + Map/Globe + Graph selection (`=` toggles sync lock).
- **Honest Offline Routing:** Starts with R-tree POI search + bearing/haversine + dataset age/bbox verification (refusing routes outside installed pack bounds), then layers Rust outward-Dijkstra **separate drive & foot graphs** (proper `mph`/`km/h` parsing, no pedestrians on motorways, `amenity=shelter` excluding bus stops, always displaying map date + *"May be closed or full; no live traffic."*).

### 8.2 Hardened Offline & Optional Online Tools
- **Always-Available Offline Tools (Zero Network Syscalls):**
  - Embedded `freeze` offline analyzers (`email_header`, `leak_scan`, `activity`, `net_threat`, `ioc_feed`, `rules`, `timeline`) + offline `soc_toolkit` (defang/refang, Base64/UTF-16LE/hex/URL/ROT13/JWT) + hashing/CIDR/SVB1 file encryption.
  - Radio/NOAA/ARES frequency lookup & safe CHIRP CSV exporter (`Duplex=off` receive-only default).
  - Optional loopback-only LibreTranslate sidecar (`LT_OFFLINE=true`, side-by-side original for medical terms).
- **Explicitly Gated Online-Optional Tools (Requires OS Allow + `--allow-network` + UI `Online` Switch + Scoped `Grant`):**
  - **`birdlock` (vendored hardened fork on `svault-net` `rustls`):** Username/email/dossier OSINT with per-run approval (showing identifier, site count, and ToS/legal notice; `dossier --ai` disabled; GPL-3.0/CC BY-SA site lists fetched strictly as external runtime packs with SPDX acceptance).
  - **`freeze` online enrichment:** `web_posture` live, RDAP/DNS/SOC enrichment.
  - **Holodeck-Inspired Live Situational Feeds (Durable Disk Snapshot):** USGS earthquakes, GDACS disasters, NOAA NHC cyclones & SWPC Kp, NASA EONET & FIRMS fires, Georgia Tech IODA BGP/internet outages, and CelesTrak orbital TLEs. Stored **per-feed** atomically on disk (`objects/<sha256>.{raw,json}` + `receipts.jsonl` + atomic `current.json` swap), ingested as **strict typed schemas only** (never raw HTML into RAG), separating `event_time` from `fetched_at`, preserving unplaced outages, and expiring stale TLEs (>7d approx, >30d hidden).

---

## 9. Multi-Target Packaging, Distribution & Build Pipeline

### 9.1 GitHub Repo (`https://github.com/macncrash/svault`) & Pinned `install.sh`
- **Automated Releases (`.github/workflows/release.yml`):** Tagged releases (`vX.Y.Z`) build reproducible binaries with `SHA256SUMS` + Ed25519/minisign signatures across:
  - `x86_64-unknown-linux-gnu` (Omarchy / Arch / Debian — plus `.pkg.tar.zst`)
  - `aarch64-apple-darwin` & `x86_64-apple-darwin` (macOS)
  - `x86_64-pc-windows-msvc` (Windows)
  - `x86_64-unknown-freebsd` (built on native FreeBSD CI / NAS builder for ClusterNAS — zero C++ cross-compile hacks!)
- **Hardened One-Line `install.sh`:** Resolves a pinned release tag (never fetches unpinned `main` scripts!), downloads binary + `SHA256SUMS` + signature, verifies both before installing, and installs ONLY the core binary (never auto-downloading multi-GB Wikipedia packs behind the user's back).

### 9.2 Omarchy Linux Package & Build Workflow
- **Native Arch/Omarchy Package (`packaging/omarchy/PKGBUILD`):** Produces `svault-<ver>-1-x86_64.pkg.tar.zst` containing:
  - `/usr/bin/svault` (Web UI embedded + Ratatui TUI)
  - `/usr/share/applications/svault.desktop` & `svault-tui.desktop` (launches directly from Omarchy app launcher / Walker)
  - `/usr/lib/systemd/user/svault.service` (default air-gapped with `IPAddressDeny=any`, `IPAddressAllow=127.0.0.1/32 ::1/128`)
  - Declarative Omarchy theme bridge reading `~/.local/state/omarchy/current/theme/colors.toml` automatically.
- **Native `amd64-omarchy-linux` Verification:** Verified on an Omarchy `x86_64` build host via `makepkg`, `pacman -U`, live Omarchy `colors.toml` WCAG contrast audit, and headless selftest.

### 9.3 ClusterNAS FreeBSD App Store Integration
Drops cleanly into ClusterNAS's declarative app store (`apps/catalog.toml` or `/usr/local/etc/clusternas/app-stores/svault.toml`) using native MIT/Apache-2.0 Rust compiled cleanly on FreeBSD (no C++ `libzim`!):

```toml
[[apps]]
id = "svault"
name = "SVault Offline Knowledge & Factbook"
category = "Knowledge & Reference"
license = "MIT"
requires_internet = false
proxy_id = "svault"
ports = [7480]
storage_paths = ["/tank/apps/svault", "/tank/svault-packs"]
permissions = [
  "Zero outbound internet by default (strict air-gap ceiling)",
  "Read/write ZFS dataset /tank/apps/svault (encrypted vault)",
  "Read-only pack store /tank/svault-packs",
  "Auth Proxy /app/svault/ (Unix socket or loopback :7480)"
]
jail_capable = true
```

Includes FreeBSD `rc.d/svault`, Capsicum/jail per-app UID isolation, and ZFS-encrypted vault dataset guidance.

### 9.4 Mode B (Hotspot Appliance) & Mode C (Zero-Compute Disaster Exports)
- **Mode B — Headless Low-Power Wi-Fi Hotspot (Post-v0.1 Module):** Clean-room systemd/NetworkManager WPA2/3 AP (`SVault-Net`, random per-install password + printed QR card, IP forwarding strictly OFF, `synchronous=FULL` DELETE-journal SQLite, read-only pack mount, public read-only search/POI router on `10.42.0.1` with zero LLM/MCP/vault).
- **Mode C — Zero-Compute Disaster Exports (`svault export`):**
  1. **Zero-JS `<details>` Optical/USB HTML Archive (Flagship):** Works off DVD/Blu-ray/USB in any browser with zero JavaScript, zero external URLs, and verified `SHA256SUMS`.
  2. **Manila Envelope (Semantic HTML + `@media print`, optional Rust `typst` PDF):** 11 ordered printable sections driven by typed facts; fails hard if any card or required fact is missing.
  3. **E-Reader Bundle (`EPUB3` + `PDF`):** Replaces infeasible AZW3; never reflows dosing tables from PDFs.
  4. **Scoped Data SKUs for USB:** Separates `svault-core`, `svault-factbook`, `svault-maps-z8`, and `svault-wiki-curated` so FAT32 `<4 GiB` sticks remain viable without truncating giant ZIMs.

---

## 10. Pragmatic Vertical-Slice Roadmap & Release Gates

Instead of trying to build everything at once, SVault ships in **tight, independently verifiable vertical slices**:

| Slice | Scope & Deliverables | Hard Exit Gate |
|---|---|---|
| **Slice 0 — Bootable Core (v0.1 MVP)** | 5-crate skeleton (`svault-net` `rustls` pinned-IP client, `svault-core` bundled SQLite FTS5+R-tree + `sources.lock` + Factbook importer + `vault` OS-wrapped encryption + `SVB1` hash-chained backups, `svault-engine` verbatim safety pipeline + configurable `LlmRouter` + `none` stub, `svault-ui` Axum+`rust-embed` Titanium/Charcoal Web UI + `HttpOnly` cookie auth + Ratatui TUI + modal keyboard registry) | Zero outbound sockets without `--allow-network` (packet-capture verified); Factbook query + live LAN LLM chat + `none` stub all pass; `b3:` string IDs verified end-to-end; builds natively on macOS & `amd64-omarchy-linux` |
| **Slice 1 — Action Playbooks, Pure-Rust ZIM & Zero-JS Exports (v0.2)** | Clean-room data-driven emergency cards & playbooks (`vault.card/1`), pure-Rust ZIM reader + null-origin `<iframe srcdoc sandbox="">` viewer, citation `[1]`-`[9]` split view in Web & TUI, zero-JS `<details>` HTML + `@media print` Manila Envelope + EPUB3/PDF export | Critical medical/water/edibility queries return verbatim quotes + fact tables with zero LLM prose; envelope build fails on missing card; static export has 0 `<script>` & 0 external URLs |
| **Slice 2 — Omarchy Native Theme, 2D Offline Maps & Packages (v0.3)** | Live Omarchy `colors.toml` watcher (`O_NOFOLLOW` + OKLab WCAG 4.5:1 repair + Holodeck Tactical & E-Ink themes), MapLibre **2D** offline PMTiles map (`worker-src 'self' blob:` CSP, Natural Earth country click → Factbook, POI nearest list + `eh` emergency chord), `packaging/omarchy/PKGBUILD` tested on `amd64-omarchy-linux`, GitHub Actions release + pinned `install.sh` | Omarchy theme switch updates Web UI, Map & TUI <1s; zero external browser requests verified offline; `.pkg.tar.zst` installs & passes selftest on `amd64-omarchy-linux` |
| **Slice 3 — Embedded Property Graph, 3D Globe & Routing (v0.4)** | CSR property graph + deterministic 2-level Louvain + Canvas 2D Web-Worker neighborhood graph, hardware-gated MapLibre v5 **3D Globe** + Split Graph/Globe view + optional TUI Braille map, Rust outward-Dijkstra separate drive/foot router, in-process quantized vectors | Deterministic Louvain verified; `eh` routes across river fixture on foot without motorways; 3D Globe auto-disables on software GL |
| **Slice 4 — Agentic ToolRegistry, Native MCP & Hybrid `freeze`/`birdlock`/Feeds (v0.5)** | Canonical-CBOR approval-gated `ToolRegistry`, native MCP Server & schema-pinned MCP Client (`freeze`, `periodic`), embedded `freeze` offline analyzers + CHIRP receive-only radio exporter, gated `birdlock` OSINT + Holodeck durable on-disk per-feed situational cache | No MCP or agent caller can execute non-Read actions without interactive approval; feed crash-mid-write preserves last-good snapshot; SSRF & redaction suites 100% pass |
| **Slice 5 — ClusterNAS App Store & Hotspot Appliance (v1.0)** | Native FreeBSD build & ClusterNAS `catalog.toml` package (`/app/svault/` proxy, `jail_capable = true`, `rc.d/svault`), Mode B 8W Wi-Fi hotspot appliance (`--hotspot-open` static/FTS5 public-only netns router, random WPA QR, IP forwarding OFF), dry-run auto-update engine (`--scenarios`) | FreeBSD jail smoke test passes; hotspot returns 404 on private/MCP/LLM routes and blocks IP forwarding; full regression & safety eval suite passes |

---

## 11. Immediate Next Decisions Before Writing Code

1. **Factbook Frozen Snapshot Selection:** Confirm which public-domain CIA World Factbook archive tarball (e.g., final 2025/early-2026 JSON/HTML archive) we pin into `sources.lock` with its SHA-256.
2. **Initial Repo Bootstrap:** Initialized for `https://github.com/macncrash/svault` with Slice 0 (`Cargo.toml`, 5-crate workspace, `CREDITS.md`, `NOTICE.md`, `PACK_FORMAT.md`, `sources.lock`, `ui/` Titanium/Charcoal shell, and `packaging/omarchy/PKGBUILD`).
