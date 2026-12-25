# SVault Knowledge Pack Specification (`svault-pack/1`)

SVault is a **neutral knowledge engine and vault builder**. Anyone—individuals, communities, researchers, or third-party curators—can publish a **Knowledge Pack** or a **Pack Store Catalog** (`store.toml`) that SVault users can select, verify, download (via local path, HTTPS, or BitTorrent/magnet), and compile straight into their offline **FTS5 + Ternary Triple Index (SPO/POS/OSP) + Property Graph**.

Because SVault normalizes every supported format into a unified **Documents + Ternary Triple Index (`subject`, `predicate`, `object`) + Knowledge Graph**, upstream authors do not need a proprietary database format—standard **Parquet**, **JSONL**, **CSV**, **Markdown**, **ZIM**, and **PMTiles** files all work seamlessly.

---

## 1. Pack Manifest (`pack.toml`)

Every pack folder, archive, or torrent payload includes a `pack.toml` manifest at its root:

```toml
schema = "svault-pack/1"
id = "world-factbook-2026"
name = "World Factbook Archive (2026 Frozen Baseline)"
version = "2026.02.01"
category = "factbook"          # factbook | wiki | playbooks | medical | maps | radio | reference | osint | custom
as_of = "2026-02-01"
description = "Public-domain structured country dossiers with GEC-to-ISO crosswalk."
license = "Public-Domain"      # SPDX identifier or descriptive license string
attribution = "Archived public-domain world reference data"
tags = ["geography", "countries", "infrastructure", "emergency"]

[transport]
kind = "torrent"               # local | https | torrent | magnet
url = "https://example.org/packs/world-factbook-2026.torrent"
magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=world-factbook-2026"
infohash = "0123456789abcdef0123456789abcdef01234567"
mirrors = ["https://mirror.example.org/packs/world-factbook-2026.tar.zst"]
size_bytes = 48234496
sha256 = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"

[[files]]
path = "countries.parquet"     # Format auto-detected or explicit: parquet | jsonl | csv | markdown | triples | zim | pmtiles | text
format = "parquet"
role = "factbook"              # document | triples | factbook | poi | playbook | map | zim
subject_column = "iso_a2"      # Optional: column that becomes the Triple subject
label_column = "name"          # Optional: human-readable node label
lat_column = "lat"             # Optional: spatial latitude for Globe/Map placement
lon_column = "lon"             # Optional: spatial longitude for Globe/Map placement
```

---

## 2. Third-Party Pack Store Catalog (`store.toml`)

Users can subscribe to any third-party Pack Store catalog (local file or HTTPS URL when network is enabled) inside SVault's **Pack Store & Vault Builder** tab, pick & choose which packs they want, and compile their custom offline vault:

```toml
schema = "svault-store/1"
store_id = "community-field-vault"
name = "Community Offline Reference Store"
maintainer = "Third-Party Maintainer"
updated = "2026-12-22"

[[packs]]
id = "world-factbook-2026"
name = "World Factbook 2026 Archive"
category = "factbook"
version = "2026.02.01"
license = "Public-Domain"
size_bytes = 48234496
manifest_url = "https://example.org/packs/world-factbook-2026/pack.toml"
magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567"
sha256 = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
tags = ["factbook", "countries", "parquet"]
```

---

## 3. Supported Data Formats & How They Map to the Ternary Triple Index

SVault indexes every ingested pack into **three synchronized views**:
1. **Documents & FTS5 (`docs`, `chunks`, `chunks_fts`)** — full-text BM25 search with exact passage citations.
2. **Ternary Triple Index (`triples` with SPO, POS, and OSP indexes)** — instant graph/fact queries regardless of source file format.
3. **Property Graph (`nodes`, `edges`, CSR + Louvain)** — visual Graph/Globe navigation and GraphRAG neighborhood expansion.

| Format | Extension | Automatic Ingestion Rules |
|---|---|---|
| **Parquet** | `.parquet` | Each row becomes a node (`subject_column` or row ID); every non-null column becomes a triple `(subject, column_name, value)` + full-text searchable document chunk. Coordinates auto-populate the R-tree POI/Globe layer! |
| **Triples JSONL** | `.triples.jsonl` | Explicit `{ "s": "...", "p": "...", "o": "...", "unit": "...", "as_of": "...", "confidence": "..." }` lines inserted directly into SPO/POS/OSP & Graph edges. |
| **Structured JSONL / JSON** | `.jsonl`, `.json` | Objects with `id`/`title`/`body` or flat key-value Factbook dossiers automatically emit document chunks + property triples + `BORDERS`/`LOCATED_IN`/`RELATED_TO` graph edges. |
| **CSV / TSV** | `.csv`, `.tsv` | Header row defines predicates; each data row creates triples + preserved table chunk (ideal for radio frequencies, emergency numbers, POIs, inventory, chemicals). |
| **Markdown** | `.md` | YAML/TOML front-matter keys emit triples (`id`, `hazards`, `requires`, `region`); headings, numbered steps, and tables become structured `DocBlock`s for both Web UI, TUI, and printable Manila Envelopes. |
| **ZIM Archive** | `.zim` | Validated by pure-Rust ZIM reader (`≥80B` header bounds check); articles extracted to FTS5 + rendered inside null-origin `<iframe srcdoc sandbox="">`. |
| **Vector Maps** | `.pmtiles` | Registered in `svault-geo` range-request tile server for offline 2D Map and 3D Globe viewing. |

---

## 4. Trust States (Honest Provenance Without Censorship)

SVault never hides or censors user-chosen packs. Instead, it displays an explicit **integrity trust badge** on every pack:
- `pinned` — SHA-256 matched a pinned entry in `sources.lock` or a signed store manifest.
- `verified-local` — Local directory/Parquet/Markdown imported directly by the user; SHA-256 recorded at ingest.
- `tofu-recorded` — First download hashed locally (detects later tampering/corruption).
- `unverified` — Imported without a publisher hash (clearly marked, never falsely labeled "verified").
