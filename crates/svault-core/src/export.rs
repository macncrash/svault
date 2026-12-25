//! Zero-compute disaster exports generated from the exact same `LibraryStore`:
//! 1. Zero-JS `<details>` Optical/USB HTML Archive (0 `<script>`, 0 external URLs, `SHA256SUMS`)
//! 2. Printable Manila Envelope HTML (`@media print`, fail-closed missing-card check)
//! 3. Receive-only CHIRP CSV (`Duplex=off` enforced on non-certified bands)

use std::fs;
use std::path::Path;

use anyhow::{bail, Result};
use chrono::Utc;
use sha2::{Digest, Sha256};

use crate::seed::builtin_radio_frequencies;
use crate::store::LibraryStore;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ExportSummary {
    pub kind: String,
    pub output_path: String,
    pub files_written: Vec<String>,
    pub sha256: String,
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Export a 100% Zero-JavaScript, Zero-External-URL `<details>` HTML archive readable off DVD/USB in any browser.
pub fn export_zero_js_static(store: &LibraryStore, out_dir: &Path) -> Result<ExportSummary> {
    fs::create_dir_all(out_dir)?;
    let docs = store.list_docs(None, 500)?;
    let countries = store.list_factbook()?;
    let now = Utc::now().format("%Y-%m-%d %H:%M UTC");

    let mut sections = String::new();
    sections.push_str("<section><h2>World Factbook Reference Dossiers</h2>");
    for c in &countries {
        let emerg: String = c
            .emergency_numbers
            .iter()
            .map(|(k, v)| format!("{k}: {v}"))
            .collect::<Vec<_>>()
            .join(", ");
        sections.push_str(&format!(
            "<details><summary><strong>{}</strong> ({} / GEC {}) — {} · Emergency: {}</summary>\
             <div class=\"card\"><p>Capital: {} · Population: {} · Area: {} km² · Power: {} {}</p>\
             <p>Climate: {}</p><p>Hazards: {}</p><p><em>As of {}</em></p></div></details>",
            html_escape(&c.name),
            html_escape(&c.iso_a2),
            html_escape(&c.gec_code),
            html_escape(&c.region),
            html_escape(&emerg),
            html_escape(&c.capital),
            html_escape(&c.population),
            html_escape(&c.area_km2),
            html_escape(&c.voltage),
            html_escape(&c.frequency_hz),
            html_escape(&c.climate),
            html_escape(&c.hazards.join(", ")),
            html_escape(&c.as_of),
        ));
    }
    sections.push_str("</section><section><h2>Vault Library &amp; Action Cards</h2>");
    for d in &docs {
        if d.kind == "factbook" {
            continue;
        }
        sections.push_str(&format!(
            "<details><summary><strong>{}</strong> [{} · {}]</summary>\
             <div class=\"card\"><pre>{}</pre></div></details>",
            html_escape(&d.title),
            html_escape(&d.kind),
            html_escape(&d.pack_id),
            html_escape(&d.body),
        ));
    }
    sections.push_str("</section>");

    let html = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <title>SVault Offline Static Archive</title>\
         <style>\
         body{{font-family:ui-sans-serif,system-ui,sans-serif;max-width:960px;margin:2rem auto;padding:0 1rem;background:#f2f2ee;color:#181a1d;line-height:1.5}}\
         header{{border-bottom:2px solid #181a1d;padding-bottom:.75rem;margin-bottom:1.5rem}}\
         details{{background:#fff;border:1px solid #c5c7be;margin:.5rem 0;padding:.5rem .75rem}}\
         summary{{cursor:pointer}}\
         pre{{white-space:pre-wrap;font-family:ui-monospace,monospace;font-size:.9rem;background:#f7f7f4;padding:.75rem;border:1px solid #ddd}}\
         @media print{{body{{background:#fff;margin:0}}details{{break-inside:avoid}}}}\
         </style></head><body>\
         <header><h1>SVault — Zero-JS Offline Reference Archive</h1>\
         <p>Generated: {now} · Documents: {} · Countries: {} · Zero JavaScript · Zero External Network Requests</p></header>\
         {sections}</body></html>",
        docs.len(),
        countries.len()
    );

    let index_path = out_dir.join("index.html");
    fs::write(&index_path, html.as_bytes())?;
    let sha = hex::encode(Sha256::digest(html.as_bytes()));
    let sums_path = out_dir.join("SHA256SUMS");
    fs::write(&sums_path, format!("{sha}  index.html\n"))?;

    Ok(ExportSummary {
        kind: "zero_js_static".into(),
        output_path: index_path.display().to_string(),
        files_written: vec![index_path.display().to_string(), sums_path.display().to_string()],
        sha256: sha,
    })
}

/// Export a fail-closed Printable Manila Envelope HTML (designed for `@media print` / Print-to-PDF).
pub fn export_manila_envelope(store: &LibraryStore, out_dir: &Path) -> Result<ExportSummary> {
    fs::create_dir_all(out_dir)?;
    let required_ids = [
        "card:water-disinfection",
        "card:grid-down-72h",
        "card:earthquake-immediate",
        "card:radio-comms",
        "card:first-aid-bleeding",
    ];
    let mut cards = Vec::new();
    for id in required_ids {
        match store.get_doc(id)? {
            Some(doc) => cards.push(doc),
            None => bail!("manila envelope build refused: missing required card '{id}'"),
        }
    }

    let now = Utc::now().format("%Y-%m-%d");
    let mut body = String::new();
    for (idx, c) in cards.iter().enumerate() {
        body.push_str(&format!(
            "<article class=\"sheet\"><h2>{}. {}</h2><p class=\"meta\">Pack: {} · As of: {}</p><pre>{}</pre></article>",
            idx + 1,
            html_escape(&c.title),
            html_escape(&c.pack_id),
            html_escape(c.as_of.as_deref().unwrap_or("unknown")),
            html_escape(&c.body),
        ));
    }

    let html = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <title>SVault Printable Manila Envelope</title>\
         <style>\
         @page{{size:letter;margin:0.6in}}\
         body{{font-family:ui-sans-serif,system-ui,sans-serif;color:#000;background:#fff;margin:0;padding:1rem}}\
         .sheet{{border:1px solid #000;padding:1rem;margin-bottom:1rem;page-break-after:always}}\
         .meta{{font-size:.85rem;color:#333}}\
         pre{{white-space:pre-wrap;font-family:ui-monospace,monospace;font-size:.88rem}}\
         </style></head><body>\
         <h1>JUST IN CASE — SVault Household Reference Envelope ({now})</h1>\
         <p>Reference cards only — verify medical guidance against authoritative sources and contact local emergency services whenever possible.</p>\
         {body}</body></html>"
    );

    let out_path = out_dir.join("manila-envelope.html");
    fs::write(&out_path, html.as_bytes())?;
    let sha = hex::encode(Sha256::digest(html.as_bytes()));
    fs::write(out_dir.join("SHA256SUMS"), format!("{sha}  manila-envelope.html\n"))?;

    Ok(ExportSummary {
        kind: "manila_envelope".into(),
        output_path: out_path.display().to_string(),
        files_written: vec![out_path.display().to_string()],
        sha256: sha,
    })
}

/// Export receive-only safe CHIRP CSV (`Duplex=off` enforced on all non-certified bands).
pub fn export_chirp_csv(out_path: &Path) -> Result<ExportSummary> {
    if let Some(p) = out_path.parent() {
        fs::create_dir_all(p)?;
    }
    let mut csv = String::from(
        "Location,Name,Frequency,Duplex,Offset,Tone,rToneFreq,cToneFreq,DtcsCode,DtcsPolarity,Mode,TStep,Skip,Comment\n",
    );
    for (idx, r) in builtin_radio_frequencies().iter().enumerate() {
        let duplex = if r.tx_allowed { "" } else { "off" };
        let short_name: String = r
            .label
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == ' ')
            .take(16)
            .collect();
        csv.push_str(&format!(
            "{},{},{},{},0.000000,,88.5,88.5,023,NN,{},5.00,,\"{}\"\n",
            idx + 1,
            short_name.trim(),
            r.freq_mhz,
            duplex,
            r.mode,
            r.notes.replace('"', "'")
        ));
    }
    fs::write(out_path, csv.as_bytes())?;
    let sha = hex::encode(Sha256::digest(csv.as_bytes()));
    Ok(ExportSummary {
        kind: "chirp_csv".into(),
        output_path: out_path.display().to_string(),
        files_written: vec![out_path.display().to_string()],
        sha256: sha,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seed::seed_builtin_packs;

    #[test]
    fn zero_js_export_contains_no_scripts_or_external_urls() {
        let store = LibraryStore::open_in_memory().unwrap();
        seed_builtin_packs(&store).unwrap();
        let dir = std::env::temp_dir().join(format!("svault-exp-{}", uuid::Uuid::new_v4()));
        let sum = export_zero_js_static(&store, &dir).unwrap();
        let html = fs::read_to_string(&sum.output_path).unwrap();
        assert!(!html.to_ascii_lowercase().contains("<script"));
        assert!(!html.contains("http://"));
        assert!(!html.contains("https://"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn chirp_enforces_receive_only_on_noaa() {
        let path = std::env::temp_dir().join(format!("svault-chirp-{}.csv", uuid::Uuid::new_v4()));
        export_chirp_csv(&path).unwrap();
        let content = fs::read_to_string(&path).unwrap();
        assert!(content.contains("162.550,off,"));
        let _ = fs::remove_file(&path);
    }
}
