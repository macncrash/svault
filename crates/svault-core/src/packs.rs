//! Neutral multi-format Knowledge Pack Importer & Pack Store engine (`svault-pack/1`).
//!
//! Normalizes ANY user-supplied or third-party pack format (Parquet, JSONL/JSON, Triples JSONL,
//! CSV/TSV, Markdown, Plain Text, and ZIM headers) directly into SVault's unified
//! FTS5 + Ternary Triple Index (SPO/POS/OSP) + Property Graph + Spatial POIs.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::Path;

use anyhow::{bail, Context, Result};
use chrono::Utc;
use parquet::file::reader::{FileReader, SerializedFileReader};
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use crate::proto::{
    DocumentRecord, FactbookDossier, GeoPoi, NodeId, PackFileSpec, PackManifest, PackRecord,
    PackStoreCatalog, PackTransport, TrustState,
};
use crate::store::LibraryStore;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct IngestReport {
    pub pack_id: String,
    pub files_processed: usize,
    pub docs_added: usize,
    pub triples_added: usize,
    pub nodes_added: usize,
    pub edges_added: usize,
    pub pois_added: usize,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TorrentMetadata {
    pub infohash: Option<String>,
    pub name: Option<String>,
    pub trackers: Vec<String>,
    pub magnet_uri: String,
}

/// Parse a `magnet:?xt=urn:btih:...` URI cleanly (offline, zero network).
pub fn parse_magnet_uri(uri: &str) -> Result<TorrentMetadata> {
    if !uri.starts_with("magnet:?") {
        bail!("not a magnet URI");
    }
    let mut infohash = None;
    let mut name = None;
    let mut trackers = Vec::new();
    for pair in uri["magnet:?".len()..].split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            match k {
                "xt" => {
                    if let Some(h) = v.strip_prefix("urn:btih:") {
                        infohash = Some(h.to_ascii_lowercase());
                    }
                }
                "dn" => name = Some(v.replace('+', " ")),
                "tr" => trackers.push(v.to_string()),
                _ => {}
            }
        }
    }
    if infohash.is_none() {
        bail!("magnet URI missing xt=urn:btih:<infohash>");
    }
    Ok(TorrentMetadata {
        infohash,
        name,
        trackers,
        magnet_uri: uri.to_string(),
    })
}

/// Inspect a ZIM archive header safely in pure Rust (bounds-checked ≥80 bytes, magic 0x044c495a).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ZimHeaderInfo {
    pub major_version: u16,
    pub minor_version: u16,
    pub article_count: u32,
    pub cluster_count: u32,
    pub sha256: String,
    pub size_bytes: u64,
}

pub fn inspect_zim_header(path: &Path) -> Result<ZimHeaderInfo> {
    let bytes = fs::read(path).with_context(|| format!("reading ZIM {}", path.display()))?;
    if bytes.len() < 80 {
        bail!("truncated ZIM file (<80 bytes): {}", path.display());
    }
    let magic = u32::from_le_bytes(bytes[0..4].try_into()?);
    if magic != 72_173_914 {
        // 0x044c495a ("ZIM\x04")
        bail!("invalid ZIM magic header: 0x{magic:08x}");
    }
    let major = u16::from_le_bytes(bytes[4..6].try_into()?);
    let minor = u16::from_le_bytes(bytes[6..8].try_into()?);
    let article_count = u32::from_le_bytes(bytes[24..28].try_into()?);
    let cluster_count = u32::from_le_bytes(bytes[28..32].try_into()?);
    let sha = hex::encode(Sha256::digest(&bytes));
    Ok(ZimHeaderInfo {
        major_version: major,
        minor_version: minor,
        article_count,
        cluster_count,
        sha256: sha,
        size_bytes: bytes.len() as u64,
    })
}

pub fn parse_pack_manifest(toml_str: &str) -> Result<PackManifest> {
    Ok(toml::from_str(toml_str)?)
}

pub fn parse_store_catalog(toml_str: &str) -> Result<PackStoreCatalog> {
    Ok(toml::from_str(toml_str)?)
}

/// Import a local directory OR single file (Parquet, JSONL, JSON, CSV, Markdown, TXT, ZIM, or `pack.toml` folder)
/// directly into the vault's FTS5 + Ternary Triple Index (SPO/POS/OSP) + Property Graph!
pub fn import_local_path(
    store: &LibraryStore,
    path: &Path,
    pack_id_override: Option<&str>,
    name_override: Option<&str>,
    category_override: Option<&str>,
) -> Result<IngestReport> {
    if !path.exists() {
        bail!("path does not exist: {}", path.display());
    }

    let manifest_path = if path.is_dir() {
        let cand = path.join("pack.toml");
        if cand.exists() {
            Some(cand)
        } else {
            None
        }
    } else if path.file_name().and_then(|n| n.to_str()) == Some("pack.toml") {
        Some(path.to_path_buf())
    } else {
        None
    };

    let (root_dir, manifest) = if let Some(mp) = manifest_path {
        let raw = fs::read_to_string(&mp)?;
        let m = parse_pack_manifest(&raw)?;
        let root = mp.parent().unwrap_or(Path::new(".")).to_path_buf();
        (root, m)
    } else {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("custom-pack");
        let slug: String = stem
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let pid = pack_id_override.unwrap_or(&slug).to_string();
        let pname = name_override.unwrap_or(stem).to_string();
        let cat = category_override.unwrap_or("custom").to_string();
        let files = if path.is_file() {
            vec![PackFileSpec {
                path: path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("file")
                    .to_string(),
                format: None,
                role: None,
                subject_column: None,
                label_column: None,
                lat_column: None,
                lon_column: None,
            }]
        } else {
            Vec::new()
        };
        let root = if path.is_file() {
            path.parent().unwrap_or(Path::new(".")).to_path_buf()
        } else {
            path.to_path_buf()
        };
        let m = PackManifest {
            schema: "svault-pack/1".into(),
            id: pid,
            name: pname,
            version: Utc::now().format("%Y.%m.%d").to_string(),
            category: cat,
            as_of: Some(Utc::now().format("%Y-%m-%d").to_string()),
            description: format!("User-imported knowledge pack from {}", path.display()),
            license: "User-Provided".into(),
            attribution: String::new(),
            tags: vec!["user-import".into()],
            transport: PackTransport {
                kind: "local".into(),
                url: None,
                magnet: None,
                infohash: None,
                local_path: Some(path.display().to_string()),
                mirrors: Vec::new(),
                size_bytes: None,
                sha256: None,
            },
            files,
        };
        (root, m)
    };

    let pack_rec = PackRecord {
        id: manifest.id.clone(),
        name: manifest.name.clone(),
        version: manifest.version.clone(),
        category: manifest.category.clone(),
        description: manifest.description.clone(),
        license: manifest.license.clone(),
        attribution: manifest.attribution.clone(),
        as_of: manifest.as_of.clone(),
        transport_kind: manifest.transport.kind.clone(),
        source_uri: manifest
            .transport
            .url
            .clone()
            .or_else(|| manifest.transport.local_path.clone()),
        magnet: manifest.transport.magnet.clone(),
        sha256: manifest.transport.sha256.clone(),
        trust: if manifest.transport.sha256.is_some() {
            TrustState::Pinned
        } else {
            TrustState::VerifiedLocal
        },
        enabled: true,
        installed: true,
        doc_count: 0,
        triple_count: 0,
        installed_at: Some(Utc::now().to_rfc3339()),
    };
    store.upsert_pack(&pack_rec)?;

    let mut report = IngestReport {
        pack_id: manifest.id.clone(),
        files_processed: 0,
        docs_added: 0,
        triples_added: 0,
        nodes_added: 0,
        edges_added: 0,
        pois_added: 0,
        warnings: Vec::new(),
    };

    // Determine file list (explicit in pack.toml OR auto-discovered in directory)
    let file_specs: Vec<(std::path::PathBuf, PackFileSpec)> = if !manifest.files.is_empty() {
        manifest
            .files
            .iter()
            .map(|f| (root_dir.join(&f.path), f.clone()))
            .collect()
    } else {
        WalkDir::new(&root_dir)
            .max_depth(6)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .filter(|e| e.file_name() != "pack.toml")
            .map(|e| {
                let rel = e
                    .path()
                    .strip_prefix(&root_dir)
                    .unwrap_or(e.path())
                    .display()
                    .to_string();
                (
                    e.path().to_path_buf(),
                    PackFileSpec {
                        path: rel,
                        format: None,
                        role: None,
                        subject_column: None,
                        label_column: None,
                        lat_column: None,
                        lon_column: None,
                    },
                )
            })
            .collect()
    };

    for (fpath, spec) in file_specs {
        if !fpath.exists() {
            report
                .warnings
                .push(format!("missing declared file: {}", fpath.display()));
            continue;
        }
        let fmt = detect_format(&fpath, spec.format.as_deref());
        match fmt.as_str() {
            "parquet" => ingest_parquet(store, &manifest, &fpath, &spec, &mut report)?,
            "csv" | "tsv" => ingest_csv(store, &manifest, &fpath, &spec, fmt == "tsv", &mut report)?,
            "triples" => ingest_triples_jsonl(store, &manifest, &fpath, &mut report)?,
            "jsonl" | "json" => ingest_json(store, &manifest, &fpath, &spec, &mut report)?,
            "markdown" | "text" => ingest_markdown(store, &manifest, &fpath, &mut report)?,
            "zim" => match inspect_zim_header(&fpath) {
                Ok(info) => {
                    let doc_id = format!("{}:zim:{}", manifest.id, spec.path);
                    store.insert_doc(&DocumentRecord {
                        id: doc_id.clone(),
                        pack_id: manifest.id.clone(),
                        kind: "zim".into(),
                        title: format!("ZIM Archive: {}", spec.path),
                        path: spec.path.clone(),
                        summary: format!(
                            "ZIM v{}.{} · {} articles · {} clusters · SHA-256 {}",
                            info.major_version,
                            info.minor_version,
                            info.article_count,
                            info.cluster_count,
                            &info.sha256[..12]
                        ),
                        body: format!(
                            "Pure-Rust verified ZIM archive.\nArticles: {}\nClusters: {}\nSize: {} bytes\nSHA-256: {}",
                            info.article_count, info.cluster_count, info.size_bytes, info.sha256
                        ),
                        as_of: manifest.as_of.clone(),
                        license: manifest.license.clone(),
                        safety_class: "general".into(),
                        tags: vec!["zim".into()],
                    })?;
                    store.insert_triple(
                        &manifest.id,
                        &spec.path,
                        "zim.article_count",
                        &info.article_count.to_string(),
                        None,
                        manifest.as_of.as_deref(),
                        Some(&doc_id),
                        "verified",
                    )?;
                    report.files_processed += 1;
                    report.docs_added += 1;
                    report.triples_added += 1;
                }
                Err(e) => report.warnings.push(format!("ZIM skipped ({}): {e}", spec.path)),
            },
            other => {
                report
                    .warnings
                    .push(format!("unsupported file format '{other}' for {}", spec.path));
            }
        }
    }

    Ok(report)
}

fn detect_format(path: &Path, explicit: Option<&str>) -> String {
    if let Some(f) = explicit {
        return f.to_ascii_lowercase();
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if name.ends_with(".triples.jsonl") {
        return "triples".into();
    }
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "parquet" => "parquet".into(),
        "csv" => "csv".into(),
        "tsv" => "tsv".into(),
        "jsonl" | "ndjson" => "jsonl".into(),
        "json" => "json".into(),
        "md" | "markdown" => "markdown".into(),
        "txt" => "text".into(),
        "zim" => "zim".into(),
        other => other.to_string(),
    }
}

/// Pure-Rust Parquet importer -> FTS5 + Ternary Triple Index (SPO/POS/OSP) + Graph + POIs!
fn ingest_parquet(
    store: &LibraryStore,
    manifest: &PackManifest,
    path: &Path,
    spec: &PackFileSpec,
    report: &mut IngestReport,
) -> Result<()> {
    let file = File::open(path)?;
    let reader = SerializedFileReader::new(file)?;
    let iter = reader.get_row_iter(None)?;
    report.files_processed += 1;

    for (row_idx, row_res) in iter.enumerate().take(20_000) {
        let row = row_res?;
        let mut fields: BTreeMap<String, String> = BTreeMap::new();
        for (col_name, field) in row.get_column_iter() {
            let val = field.to_string().trim_matches('"').to_string();
            if !val.is_empty() && val != "null" {
                fields.insert(col_name.clone(), val);
            }
        }
        if fields.is_empty() {
            continue;
        }
        ingest_tabular_row(store, manifest, spec, "parquet_row", row_idx, &fields, report)?;
    }
    Ok(())
}

fn ingest_csv(
    store: &LibraryStore,
    manifest: &PackManifest,
    path: &Path,
    spec: &PackFileSpec,
    is_tsv: bool,
    report: &mut IngestReport,
) -> Result<()> {
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(if is_tsv { b'\t' } else { b',' })
        .flexible(true)
        .from_path(path)?;
    let headers: Vec<String> = rdr.headers()?.iter().map(|s| s.trim().to_string()).collect();
    report.files_processed += 1;

    for (row_idx, rec_res) in rdr.records().enumerate().take(20_000) {
        let rec = rec_res?;
        let mut fields = BTreeMap::new();
        for (i, val) in rec.iter().enumerate() {
            let v = val.trim();
            if !v.is_empty() {
                let col = headers.get(i).cloned().unwrap_or_else(|| format!("col_{i}"));
                fields.insert(col, v.to_string());
            }
        }
        if fields.is_empty() {
            continue;
        }
        ingest_tabular_row(store, manifest, spec, "csv_row", row_idx, &fields, report)?;
    }
    Ok(())
}

fn ingest_tabular_row(
    store: &LibraryStore,
    manifest: &PackManifest,
    spec: &PackFileSpec,
    doc_kind: &str,
    row_idx: usize,
    fields: &BTreeMap<String, String>,
    report: &mut IngestReport,
) -> Result<()> {
    let subject = spec
        .subject_column
        .as_deref()
        .and_then(|c| fields.get(c))
        .or_else(|| fields.get("id"))
        .or_else(|| fields.get("iso_a2"))
        .or_else(|| fields.get("subject"))
        .or_else(|| fields.get("name"))
        .cloned()
        .unwrap_or_else(|| format!("{}:row:{}", manifest.id, row_idx + 1));

    let label = spec
        .label_column
        .as_deref()
        .and_then(|c| fields.get(c))
        .or_else(|| fields.get("name"))
        .or_else(|| fields.get("title"))
        .cloned()
        .unwrap_or_else(|| subject.clone());

    let lat = spec
        .lat_column
        .as_deref()
        .or(Some("lat"))
        .and_then(|c| fields.get(c))
        .and_then(|s| s.parse::<f64>().ok());
    let lon = spec
        .lon_column
        .as_deref()
        .or(Some("lon"))
        .and_then(|c| fields.get(c))
        .and_then(|s| s.parse::<f64>().ok());

    let doc_id = format!("{}:{}:{}", manifest.id, spec.path, row_idx);
    let mut body_lines = Vec::new();
    for (k, v) in fields {
        body_lines.push(format!("| {k} | {v} |"));
    }
    let body = format!("| Field | Value |\n|---|---|\n{}", body_lines.join("\n"));

    store.insert_doc(&DocumentRecord {
        id: doc_id.clone(),
        pack_id: manifest.id.clone(),
        kind: doc_kind.into(),
        title: label.clone(),
        path: format!("{}#row={}", spec.path, row_idx + 1),
        summary: fields
            .iter()
            .take(4)
            .map(|(k, v)| format!("{k}: {v}"))
            .collect::<Vec<_>>()
            .join(" · "),
        body,
        as_of: manifest.as_of.clone(),
        license: manifest.license.clone(),
        safety_class: "general".into(),
        tags: manifest.tags.clone(),
    })?;
    report.docs_added += 1;

    let node_id = store.upsert_node(
        &manifest.id,
        spec.role.as_deref().unwrap_or(&manifest.category),
        &subject,
        &label,
        Some(&doc_id),
        lat,
        lon,
        fields,
    )?;
    report.nodes_added += 1;

    for (k, v) in fields {
        store.insert_triple(
            &manifest.id,
            &subject,
            k,
            v,
            None,
            manifest.as_of.as_deref(),
            Some(&doc_id),
            "extracted",
        )?;
        report.triples_added += 1;
    }

    if let (Some(la), Some(lo)) = (lat, lon) {
        let poi_kind = fields
            .get("kind")
            .or_else(|| fields.get("type"))
            .cloned()
            .unwrap_or_else(|| manifest.category.clone());
        store.upsert_poi(&GeoPoi {
            id: format!("{}:poi:{}", manifest.id, node_id.as_str()),
            pack_id: manifest.id.clone(),
            kind: poi_kind,
            name: label,
            region: fields.get("region").cloned().unwrap_or_default(),
            lat: la,
            lon: lo,
            distance_km: None,
            bearing_deg: None,
            notes: fields.get("notes").cloned().unwrap_or_default(),
            as_of: manifest.as_of.clone(),
        })?;
        report.pois_added += 1;
    }

    Ok(())
}

fn ingest_triples_jsonl(
    store: &LibraryStore,
    manifest: &PackManifest,
    path: &Path,
    report: &mut IngestReport,
) -> Result<()> {
    let raw = fs::read_to_string(path)?;
    report.files_processed += 1;
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let v: serde_json::Value = serde_json::from_str(line)?;
        let s = v.get("s").or_else(|| v.get("subject")).and_then(|x| x.as_str());
        let p = v.get("p").or_else(|| v.get("predicate")).and_then(|x| x.as_str());
        let o = v.get("o").or_else(|| v.get("object")).and_then(|x| x.as_str());
        if let (Some(s), Some(p), Some(o)) = (s, p, o) {
            let unit = v.get("unit").and_then(|x| x.as_str());
            let as_of = v
                .get("as_of")
                .and_then(|x| x.as_str())
                .or(manifest.as_of.as_deref());
            let conf = v
                .get("confidence")
                .and_then(|x| x.as_str())
                .unwrap_or("extracted");
            store.insert_triple(&manifest.id, s, p, o, unit, as_of, None, conf)?;
            report.triples_added += 1;

            let src = store.upsert_node(&manifest.id, "entity", s, s, None, None, None, &BTreeMap::new())?;
            let dst = store.upsert_node(&manifest.id, "entity", o, o, None, None, None, &BTreeMap::new())?;
            store.upsert_edge(&manifest.id, &src, &dst, p, 1.0)?;
            report.edges_added += 1;
        }
    }
    Ok(())
}

fn ingest_json(
    store: &LibraryStore,
    manifest: &PackManifest,
    path: &Path,
    spec: &PackFileSpec,
    report: &mut IngestReport,
) -> Result<()> {
    let raw = fs::read_to_string(path)?;
    report.files_processed += 1;
    let items: Vec<serde_json::Value> = if raw.trim_start().starts_with('[') {
        serde_json::from_str(&raw)?
    } else if raw.trim_start().starts_with('{') && serde_json::from_str::<serde_json::Value>(&raw).is_ok() {
        vec![serde_json::from_str(&raw)?]
    } else {
        raw.lines()
            .filter(|l| !l.trim().is_empty())
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    };

    for (idx, val) in items.into_iter().enumerate() {
        // Check if it looks like a FactbookDossier
        if let Ok(fb) = serde_json::from_value::<FactbookDossier>(val.clone()) {
            ingest_factbook_dossier(store, &fb, report)?;
            continue;
        }
        if let Some(obj) = val.as_object() {
            let mut fields = BTreeMap::new();
            for (k, v) in obj {
                let s = match v {
                    serde_json::Value::String(st) => st.clone(),
                    serde_json::Value::Null => continue,
                    other => other.to_string(),
                };
                fields.insert(k.clone(), s);
            }
            ingest_tabular_row(store, manifest, spec, "json_record", idx, &fields, report)?;
        }
    }
    Ok(())
}

pub fn ingest_factbook_dossier(
    store: &LibraryStore,
    fb: &FactbookDossier,
    report: &mut IngestReport,
) -> Result<()> {
    store.upsert_factbook(fb)?;
    let doc_id = format!("factbook:{}", fb.iso_a2);
    let emerg = fb
        .emergency_numbers
        .iter()
        .map(|(k, v)| format!("| {k} | {v} |"))
        .collect::<Vec<_>>()
        .join("\n");
    let body = format!(
        "# {} ({} / GEC {})\n\nRegion: {} · Capital: {} · Population: {} · Area: {} km²\n\n## Emergency Numbers\n| Service | Number |\n|---|---|\n{}\n\n## Power & Grid\nVoltage: {} · Frequency: {} · Plugs: {}\n\n## Climate & Terrain\nClimate: {}\nTerrain: {}\n\n## Hazards & Strategic Context\nHazards: {}\nBorders: {}\nChokepoints: {}\n\n*Baseline as of {} (Public-Domain Reference Archive; no agency endorsement implied).*",
        fb.name,
        fb.iso_a2,
        fb.gec_code,
        fb.region,
        fb.capital,
        fb.population,
        fb.area_km2,
        emerg,
        fb.voltage,
        fb.frequency_hz,
        fb.plug_types.join(", "),
        fb.climate,
        fb.terrain,
        fb.hazards.join(", "),
        fb.borders.join(", "),
        fb.chokepoints.join(", "),
        fb.as_of
    );
    store.insert_doc(&DocumentRecord {
        id: doc_id.clone(),
        pack_id: fb.pack_id.clone(),
        kind: "factbook".into(),
        title: format!("{} — Factbook Dossier", fb.name),
        path: format!("factbook/{}.md", fb.iso_a2),
        summary: format!(
            "{} · Capital: {} · Pop: {} · Power: {} {} · As of {}",
            fb.region, fb.capital, fb.population, fb.voltage, fb.frequency_hz, fb.as_of
        ),
        body,
        as_of: Some(fb.as_of.clone()),
        license: "Public-Domain".into(),
        safety_class: "general".into(),
        tags: vec!["factbook".into(), fb.region.to_ascii_lowercase()],
    })?;
    report.docs_added += 1;

    let mut props = BTreeMap::new();
    props.insert("iso_a2".into(), fb.iso_a2.clone());
    props.insert("gec_code".into(), fb.gec_code.clone());
    props.insert("capital".into(), fb.capital.clone());
    props.insert("region".into(), fb.region.clone());
    props.insert("population".into(), fb.population.clone());
    props.insert("voltage".into(), fb.voltage.clone());

    let cnode = store.upsert_node(
        &fb.pack_id,
        "country",
        &fb.iso_a2,
        &fb.name,
        Some(&doc_id),
        Some(fb.lat),
        Some(fb.lon),
        &props,
    )?;
    report.nodes_added += 1;

    // Emit ternary triples for instant SPO/POS/OSP lookup
    let pairs = [
        ("iso_a3", fb.iso_a3.as_str()),
        ("gec_code", fb.gec_code.as_str()),
        ("name", fb.name.as_str()),
        ("region", fb.region.as_str()),
        ("capital", fb.capital.as_str()),
        ("population", fb.population.as_str()),
        ("area_km2", fb.area_km2.as_str()),
        ("power.voltage", fb.voltage.as_str()),
        ("power.frequency_hz", fb.frequency_hz.as_str()),
    ];
    for (p, o) in pairs {
        store.insert_triple(&fb.pack_id, &fb.iso_a2, p, o, None, Some(&fb.as_of), Some(&doc_id), "pinned")?;
        report.triples_added += 1;
    }
    for (svc, num) in &fb.emergency_numbers {
        store.insert_triple(
            &fb.pack_id,
            &fb.iso_a2,
            &format!("emergency.{svc}"),
            num,
            None,
            Some(&fb.as_of),
            Some(&doc_id),
            "pinned",
        )?;
        report.triples_added += 1;
    }
    for b in &fb.borders {
        store.insert_triple(&fb.pack_id, &fb.iso_a2, "BORDERS", b, None, Some(&fb.as_of), Some(&doc_id), "pinned")?;
        let dst = NodeId::from_key("country", b);
        store.upsert_edge(&fb.pack_id, &cnode, &dst, "BORDERS", 1.0)?;
        report.triples_added += 1;
        report.edges_added += 1;
    }
    for h in &fb.hazards {
        store.insert_triple(&fb.pack_id, &fb.iso_a2, "HAZARD", h, None, Some(&fb.as_of), Some(&doc_id), "pinned")?;
        let hnode = store.upsert_node(&fb.pack_id, "hazard", h, h, None, None, None, &BTreeMap::new())?;
        store.upsert_edge(&fb.pack_id, &cnode, &hnode, "AFFECTED_BY", 0.8)?;
        report.triples_added += 1;
        report.edges_added += 1;
    }
    for cp in &fb.chokepoints {
        store.insert_triple(&fb.pack_id, &fb.iso_a2, "CHOKEPOINT", cp, None, Some(&fb.as_of), Some(&doc_id), "pinned")?;
        let cpnode = store.upsert_node(&fb.pack_id, "chokepoint", cp, cp, None, None, None, &BTreeMap::new())?;
        store.upsert_edge(&fb.pack_id, &cnode, &cpnode, "NEAR_CHOKEPOINT", 0.9)?;
        report.triples_added += 1;
        report.edges_added += 1;
    }

    // Capital POI
    store.upsert_poi(&GeoPoi {
        id: format!("capital:{}", fb.iso_a2),
        pack_id: fb.pack_id.clone(),
        kind: "capital".into(),
        name: format!("{} ({})", fb.capital, fb.name),
        region: fb.iso_a2.clone(),
        lat: fb.lat,
        lon: fb.lon,
        distance_km: None,
        bearing_deg: None,
        notes: format!("Capital of {} · Emergency: {:?}", fb.name, fb.emergency_numbers),
        as_of: Some(fb.as_of.clone()),
    })?;
    report.pois_added += 1;
    Ok(())
}

fn ingest_markdown(
    store: &LibraryStore,
    manifest: &PackManifest,
    path: &Path,
    report: &mut IngestReport,
) -> Result<()> {
    let raw = fs::read_to_string(path)?;
    report.files_processed += 1;
    let rel = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("doc.md")
        .to_string();
    let title = raw
        .lines()
        .find(|l| l.trim().starts_with("# "))
        .map(|l| l.trim().trim_start_matches("# ").trim().to_string())
        .unwrap_or_else(|| rel.clone());
    let doc_id = format!("{}:md:{}", manifest.id, rel);
    let summary = raw
        .lines()
        .find(|l| !l.trim().is_empty() && !l.trim().starts_with('#') && !l.trim().starts_with("---"))
        .unwrap_or("")
        .trim()
        .to_string();

    // Parse simple key: value front-matter into ternary triples!
    let mut front_triples: Vec<(String, String)> = Vec::new();
    if let Some(rest) = raw.strip_prefix("---\n") {
        if let Some((fm, _)) = rest.split_once("\n---") {
            for line in fm.lines() {
                if let Some((k, v)) = line.split_once(':') {
                    let k = k.trim();
                    let v = v.trim().trim_matches('"');
                    if !k.is_empty() && !v.is_empty() {
                        front_triples.push((k.to_string(), v.to_string()));
                    }
                }
            }
        }
    }

    store.insert_doc(&DocumentRecord {
        id: doc_id.clone(),
        pack_id: manifest.id.clone(),
        kind: manifest.category.clone(),
        title: title.clone(),
        path: rel.clone(),
        summary,
        body: raw,
        as_of: manifest.as_of.clone(),
        license: manifest.license.clone(),
        safety_class: "general".into(),
        tags: manifest.tags.clone(),
    })?;
    report.docs_added += 1;

    let mut props = BTreeMap::new();
    props.insert("path".into(), rel.clone());
    store.upsert_node(
        &manifest.id,
        &manifest.category,
        &doc_id,
        &title,
        Some(&doc_id),
        None,
        None,
        &props,
    )?;
    report.nodes_added += 1;

    for (k, v) in front_triples {
        store.insert_triple(
            &manifest.id,
            &title,
            &k,
            &v,
            None,
            manifest.as_of.as_deref(),
            Some(&doc_id),
            "extracted",
        )?;
        report.triples_added += 1;
    }
    Ok(())
}
