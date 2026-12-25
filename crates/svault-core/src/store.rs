use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};

use crate::proto::{
    Citation, DocumentRecord, FactbookDossier, GeoPoi, GraphEdge, GraphNode, NodeId, PackRecord,
    Triple, TrustState, VaultStats,
};

/// Single-writer SQLite knowledge store combining:
/// - `packs`, `docs`, `chunks`, `chunks_fts` (external-content FTS5 BM25)
/// - Ternary Triple Index (`triples` with SPO, POS, and OSP covering indexes)
/// - Property Graph (`nodes`, `edges`, `communities`)
/// - Spatial R-tree (`pois`, `pois_rtree`)
pub struct LibraryStore {
    conn: Mutex<Connection>,
}

impl LibraryStore {
    pub fn open(path: &Path, portable_delete_journal: bool) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("failed to open SQLite store at {}", path.display()))?;
        let journal = if portable_delete_journal { "DELETE" } else { "WAL" };
        conn.execute_batch(&format!(
            "PRAGMA journal_mode = {journal};
             PRAGMA synchronous = FULL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;"
        ))?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.migrate()?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS packs (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                version TEXT NOT NULL,
                category TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                license TEXT NOT NULL DEFAULT 'User-Provided',
                attribution TEXT NOT NULL DEFAULT '',
                as_of TEXT,
                transport_kind TEXT NOT NULL DEFAULT 'local',
                source_uri TEXT,
                magnet TEXT,
                sha256 TEXT,
                trust TEXT NOT NULL DEFAULT 'unverified',
                enabled INTEGER NOT NULL DEFAULT 1,
                installed INTEGER NOT NULL DEFAULT 1,
                installed_at TEXT
            );

            CREATE TABLE IF NOT EXISTS docs (
                id TEXT PRIMARY KEY,
                pack_id TEXT NOT NULL REFERENCES packs(id) ON DELETE CASCADE,
                kind TEXT NOT NULL,
                title TEXT NOT NULL,
                path TEXT NOT NULL,
                summary TEXT NOT NULL DEFAULT '',
                body TEXT NOT NULL,
                as_of TEXT,
                license TEXT NOT NULL DEFAULT 'User-Provided',
                safety_class TEXT NOT NULL DEFAULT 'general',
                tags_json TEXT NOT NULL DEFAULT '[]'
            );
            CREATE INDEX IF NOT EXISTS idx_docs_pack ON docs(pack_id);
            CREATE INDEX IF NOT EXISTS idx_docs_kind ON docs(kind);

            CREATE TABLE IF NOT EXISTS chunks (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                doc_id TEXT NOT NULL REFERENCES docs(id) ON DELETE CASCADE,
                pack_id TEXT NOT NULL,
                seq INTEGER NOT NULL,
                title TEXT NOT NULL,
                heading TEXT NOT NULL DEFAULT '',
                text TEXT NOT NULL,
                is_table INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_chunks_doc ON chunks(doc_id);

            CREATE VIRTUAL TABLE IF NOT EXISTS chunks_fts USING fts5(
                title, heading, text,
                content='chunks', content_rowid='id',
                tokenize='porter unicode61 remove_diacritics 2'
            );

            CREATE TRIGGER IF NOT EXISTS chunks_ai AFTER INSERT ON chunks BEGIN
                INSERT INTO chunks_fts(rowid, title, heading, text)
                VALUES (new.id, new.title, new.heading, new.text);
            END;
            CREATE TRIGGER IF NOT EXISTS chunks_ad AFTER DELETE ON chunks BEGIN
                INSERT INTO chunks_fts(chunks_fts, rowid, title, heading, text)
                VALUES ('delete', old.id, old.title, old.heading, old.text);
            END;
            CREATE TRIGGER IF NOT EXISTS chunks_au AFTER UPDATE OF title, heading, text ON chunks BEGIN
                INSERT INTO chunks_fts(chunks_fts, rowid, title, heading, text)
                VALUES ('delete', old.id, old.title, old.heading, old.text);
                INSERT INTO chunks_fts(rowid, title, heading, text)
                VALUES (new.id, new.title, new.heading, new.text);
            END;

            -- TERNARY TRIPLE INDEX (SPO / POS / OSP)
            CREATE TABLE IF NOT EXISTS triples (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                pack_id TEXT NOT NULL REFERENCES packs(id) ON DELETE CASCADE,
                subject TEXT NOT NULL,
                predicate TEXT NOT NULL,
                object TEXT NOT NULL,
                unit TEXT,
                as_of TEXT,
                source_doc_id TEXT,
                confidence TEXT NOT NULL DEFAULT 'extracted',
                UNIQUE(pack_id, subject, predicate, object)
            );
            CREATE INDEX IF NOT EXISTS idx_triples_spo ON triples(subject, predicate, object);
            CREATE INDEX IF NOT EXISTS idx_triples_pos ON triples(predicate, object, subject);
            CREATE INDEX IF NOT EXISTS idx_triples_osp ON triples(object, subject, predicate);
            CREATE INDEX IF NOT EXISTS idx_triples_pack ON triples(pack_id);

            -- PROPERTY GRAPH TABLES
            CREATE TABLE IF NOT EXISTS nodes (
                id TEXT PRIMARY KEY,
                pack_id TEXT NOT NULL REFERENCES packs(id) ON DELETE CASCADE,
                kind TEXT NOT NULL,
                key TEXT NOT NULL,
                label TEXT NOT NULL,
                doc_id TEXT,
                lat REAL,
                lon REAL,
                props_json TEXT NOT NULL DEFAULT '{}',
                UNIQUE(kind, key)
            );
            CREATE INDEX IF NOT EXISTS idx_nodes_pack ON nodes(pack_id);
            CREATE INDEX IF NOT EXISTS idx_nodes_label ON nodes(label);

            CREATE TABLE IF NOT EXISTS edges (
                src TEXT NOT NULL,
                dst TEXT NOT NULL,
                kind TEXT NOT NULL,
                weight REAL NOT NULL DEFAULT 1.0,
                pack_id TEXT NOT NULL REFERENCES packs(id) ON DELETE CASCADE,
                PRIMARY KEY(src, dst, kind)
            );
            CREATE INDEX IF NOT EXISTS idx_edges_dst ON edges(dst, kind);
            CREATE INDEX IF NOT EXISTS idx_edges_pack ON edges(pack_id);

            -- SPATIAL POIs (with SQLite R-tree)
            CREATE TABLE IF NOT EXISTS pois (
                rowid_id INTEGER PRIMARY KEY AUTOINCREMENT,
                id TEXT NOT NULL UNIQUE,
                pack_id TEXT NOT NULL REFERENCES packs(id) ON DELETE CASCADE,
                kind TEXT NOT NULL,
                name TEXT NOT NULL,
                region TEXT NOT NULL DEFAULT '',
                lat REAL NOT NULL,
                lon REAL NOT NULL,
                notes TEXT NOT NULL DEFAULT '',
                as_of TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_pois_kind ON pois(kind);
            CREATE VIRTUAL TABLE IF NOT EXISTS pois_rtree USING rtree(
                id, min_lat, max_lat, min_lon, max_lon
            );

            -- STRUCTURED FACTBOOK TABLE
            CREATE TABLE IF NOT EXISTS factbook (
                iso_a2 TEXT PRIMARY KEY,
                iso_a3 TEXT NOT NULL,
                gec_code TEXT NOT NULL,
                name TEXT NOT NULL,
                region TEXT NOT NULL,
                capital TEXT NOT NULL,
                lat REAL NOT NULL,
                lon REAL NOT NULL,
                population TEXT NOT NULL,
                area_km2 TEXT NOT NULL,
                languages_json TEXT NOT NULL,
                emergency_json TEXT NOT NULL,
                voltage TEXT NOT NULL,
                frequency_hz TEXT NOT NULL,
                plug_types_json TEXT NOT NULL,
                climate TEXT NOT NULL,
                terrain TEXT NOT NULL,
                hazards_json TEXT NOT NULL,
                borders_json TEXT NOT NULL,
                chokepoints_json TEXT NOT NULL,
                as_of TEXT NOT NULL,
                pack_id TEXT NOT NULL REFERENCES packs(id) ON DELETE CASCADE
            );
            CREATE INDEX IF NOT EXISTS idx_factbook_gec ON factbook(gec_code);
            CREATE INDEX IF NOT EXISTS idx_factbook_name ON factbook(name);
            ",
        )?;
        Ok(())
    }

    pub fn upsert_pack(&self, pack: &PackRecord) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let trust = serde_json::to_value(pack.trust)?
            .as_str()
            .unwrap_or("unverified")
            .to_string();
        conn.execute(
            "INSERT INTO packs (id, name, version, category, description, license, attribution, as_of,
                                transport_kind, source_uri, magnet, sha256, trust, enabled, installed, installed_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)
             ON CONFLICT(id) DO UPDATE SET
                name=excluded.name, version=excluded.version, category=excluded.category,
                description=excluded.description, license=excluded.license, attribution=excluded.attribution,
                as_of=excluded.as_of, transport_kind=excluded.transport_kind, source_uri=excluded.source_uri,
                magnet=excluded.magnet, sha256=excluded.sha256, trust=excluded.trust,
                enabled=excluded.enabled, installed=excluded.installed, installed_at=excluded.installed_at",
            params![
                pack.id,
                pack.name,
                pack.version,
                pack.category,
                pack.description,
                pack.license,
                pack.attribution,
                pack.as_of,
                pack.transport_kind,
                pack.source_uri,
                pack.magnet,
                pack.sha256,
                trust,
                pack.enabled as i64,
                pack.installed as i64,
                pack.installed_at,
            ],
        )?;
        Ok(())
    }

    pub fn set_pack_enabled(&self, pack_id: &str, enabled: bool) -> Result<bool> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let n = conn.execute(
            "UPDATE packs SET enabled = ?2 WHERE id = ?1",
            params![pack_id, enabled as i64],
        )?;
        Ok(n > 0)
    }

    pub fn delete_pack(&self, pack_id: &str) -> Result<bool> {
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM pois_rtree WHERE id IN (SELECT rowid_id FROM pois WHERE pack_id = ?1)",
            params![pack_id],
        )?;
        let n = tx.execute("DELETE FROM packs WHERE id = ?1", params![pack_id])?;
        tx.commit()?;
        Ok(n > 0)
    }

    pub fn list_packs(&self) -> Result<Vec<PackRecord>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare(
            "SELECT p.id, p.name, p.version, p.category, p.description, p.license, p.attribution,
                    p.as_of, p.transport_kind, p.source_uri, p.magnet, p.sha256, p.trust,
                    p.enabled, p.installed, p.installed_at,
                    (SELECT COUNT(*) FROM docs d WHERE d.pack_id = p.id),
                    (SELECT COUNT(*) FROM triples t WHERE t.pack_id = p.id)
             FROM packs p ORDER BY p.category, p.name",
        )?;
        let rows = stmt.query_map([], |r| {
            let trust_str: String = r.get(12)?;
            let trust = match trust_str.as_str() {
                "pinned" => TrustState::Pinned,
                "verified_local" => TrustState::VerifiedLocal,
                "tofu_recorded" => TrustState::TofuRecorded,
                _ => TrustState::Unverified,
            };
            Ok(PackRecord {
                id: r.get(0)?,
                name: r.get(1)?,
                version: r.get(2)?,
                category: r.get(3)?,
                description: r.get(4)?,
                license: r.get(5)?,
                attribution: r.get(6)?,
                as_of: r.get(7)?,
                transport_kind: r.get(8)?,
                source_uri: r.get(9)?,
                magnet: r.get(10)?,
                sha256: r.get(11)?,
                trust,
                enabled: r.get::<_, i64>(13)? != 0,
                installed: r.get::<_, i64>(14)? != 0,
                installed_at: r.get(15)?,
                doc_count: r.get::<_, i64>(16)? as u64,
                triple_count: r.get::<_, i64>(17)? as u64,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn insert_doc(&self, doc: &DocumentRecord) -> Result<()> {
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction()?;
        let tags_json = serde_json::to_string(&doc.tags)?;
        // Delete previous chunks first so FTS delete triggers run cleanly (never INSERT OR REPLACE on chunks!)
        tx.execute("DELETE FROM chunks WHERE doc_id = ?1", params![doc.id])?;
        tx.execute(
            "INSERT INTO docs (id, pack_id, kind, title, path, summary, body, as_of, license, safety_class, tags_json)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
             ON CONFLICT(id) DO UPDATE SET
               pack_id=excluded.pack_id, kind=excluded.kind, title=excluded.title,
               path=excluded.path, summary=excluded.summary, body=excluded.body,
               as_of=excluded.as_of, license=excluded.license, safety_class=excluded.safety_class,
               tags_json=excluded.tags_json",
            params![
                doc.id,
                doc.pack_id,
                doc.kind,
                doc.title,
                doc.path,
                doc.summary,
                doc.body,
                doc.as_of,
                doc.license,
                doc.safety_class,
                tags_json
            ],
        )?;

        let chunks = chunk_markdown_preserving_tables(&doc.body, 1100);
        for (seq, (heading, text, is_table)) in chunks.into_iter().enumerate() {
            tx.execute(
                "INSERT INTO chunks (doc_id, pack_id, seq, title, heading, text, is_table)
                 VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![
                    doc.id,
                    doc.pack_id,
                    seq as i64,
                    doc.title,
                    heading,
                    text,
                    is_table as i64
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn insert_triple(
        &self,
        pack_id: &str,
        subject: &str,
        predicate: &str,
        object: &str,
        unit: Option<&str>,
        as_of: Option<&str>,
        source_doc_id: Option<&str>,
        confidence: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT OR IGNORE INTO triples (pack_id, subject, predicate, object, unit, as_of, source_doc_id, confidence)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![pack_id, subject, predicate, object, unit, as_of, source_doc_id, confidence],
        )?;
        Ok(())
    }

    /// Query the Ternary Triple Index across SPO, POS, or OSP indexes!
    pub fn query_triples(
        &self,
        subject: Option<&str>,
        predicate: Option<&str>,
        object: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Triple>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut clauses = vec!["p.enabled = 1".to_string()];
        let mut binds: Vec<String> = Vec::new();
        if let Some(s) = subject.filter(|v| !v.trim().is_empty()) {
            clauses.push("LOWER(t.subject) LIKE ?".to_string());
            binds.push(format!("%{}%", s.trim().to_ascii_lowercase()));
        }
        if let Some(p) = predicate.filter(|v| !v.trim().is_empty()) {
            clauses.push("LOWER(t.predicate) LIKE ?".to_string());
            binds.push(format!("%{}%", p.trim().to_ascii_lowercase()));
        }
        if let Some(o) = object.filter(|v| !v.trim().is_empty()) {
            clauses.push("LOWER(t.object) LIKE ?".to_string());
            binds.push(format!("%{}%", o.trim().to_ascii_lowercase()));
        }
        let sql = format!(
            "SELECT t.id, t.pack_id, t.subject, t.predicate, t.object, t.unit, t.as_of, t.source_doc_id, t.confidence
             FROM triples t
             JOIN packs p ON p.id = t.pack_id
             WHERE {}
             ORDER BY t.subject, t.predicate
             LIMIT {}",
            clauses.join(" AND "),
            limit.min(500)
        );
        let mut stmt = conn.prepare(&sql)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            binds.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
        let rows = stmt.query_map(params_refs.as_slice(), |r| {
            Ok(Triple {
                id: r.get(0)?,
                pack_id: r.get(1)?,
                subject: r.get(2)?,
                predicate: r.get(3)?,
                object: r.get(4)?,
                unit: r.get(5)?,
                as_of: r.get(6)?,
                source_doc_id: r.get(7)?,
                confidence: r.get(8)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn upsert_node(
        &self,
        pack_id: &str,
        kind: &str,
        key: &str,
        label: &str,
        doc_id: Option<&str>,
        lat: Option<f64>,
        lon: Option<f64>,
        props: &BTreeMap<String, String>,
    ) -> Result<NodeId> {
        let id = NodeId::from_key(kind, key);
        let props_json = serde_json::to_string(props)?;
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO nodes (id, pack_id, kind, key, label, doc_id, lat, lon, props_json)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
             ON CONFLICT(kind, key) DO UPDATE SET
               label=excluded.label, doc_id=COALESCE(excluded.doc_id, nodes.doc_id),
               lat=COALESCE(excluded.lat, nodes.lat), lon=COALESCE(excluded.lon, nodes.lon),
               props_json=excluded.props_json",
            params![id.as_str(), pack_id, kind, key, label, doc_id, lat, lon, props_json],
        )?;
        Ok(id)
    }

    pub fn upsert_edge(
        &self,
        pack_id: &str,
        src: &NodeId,
        dst: &NodeId,
        kind: &str,
        weight: f32,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT OR REPLACE INTO edges (src, dst, kind, weight, pack_id) VALUES (?1,?2,?3,?4,?5)",
            params![src.as_str(), dst.as_str(), kind, weight, pack_id],
        )?;
        Ok(())
    }

    pub fn load_graph_raw(&self) -> Result<(Vec<GraphNode>, Vec<GraphEdge>)> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut nstmt = conn.prepare(
            "SELECT n.id, n.kind, n.key, n.label, n.pack_id, n.doc_id, n.lat, n.lon, n.props_json
             FROM nodes n JOIN packs p ON p.id = n.pack_id WHERE p.enabled = 1
             ORDER BY n.id",
        )?;
        let nodes = nstmt
            .query_map([], |r| {
                let pj: String = r.get(8)?;
                let props: BTreeMap<String, String> = serde_json::from_str(&pj).unwrap_or_default();
                Ok(GraphNode {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    key: r.get(2)?,
                    label: r.get(3)?,
                    pack_id: r.get(4)?,
                    doc_id: r.get(5)?,
                    cluster: 0,
                    degree: 0,
                    lat: r.get(6)?,
                    lon: r.get(7)?,
                    props,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut estmt = conn.prepare(
            "SELECT e.src, e.dst, e.kind, e.weight, e.pack_id
             FROM edges e JOIN packs p ON p.id = e.pack_id WHERE p.enabled = 1
             ORDER BY e.src, e.dst, e.kind",
        )?;
        let edges = estmt
            .query_map([], |r| {
                Ok(GraphEdge {
                    src: r.get(0)?,
                    dst: r.get(1)?,
                    kind: r.get(2)?,
                    weight: r.get(3)?,
                    pack_id: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok((nodes, edges))
    }

    pub fn upsert_poi(&self, poi: &GeoPoi) -> Result<()> {
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction()?;
        if let Some(old_id) = tx
            .query_row(
                "SELECT rowid_id FROM pois WHERE id = ?1",
                params![poi.id],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
        {
            tx.execute("DELETE FROM pois_rtree WHERE id = ?1", params![old_id])?;
            tx.execute("DELETE FROM pois WHERE rowid_id = ?1", params![old_id])?;
        }
        tx.execute(
            "INSERT INTO pois (id, pack_id, kind, name, region, lat, lon, notes, as_of)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                poi.id,
                poi.pack_id,
                poi.kind,
                poi.name,
                poi.region,
                poi.lat,
                poi.lon,
                poi.notes,
                poi.as_of
            ],
        )?;
        let rowid = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO pois_rtree (id, min_lat, max_lat, min_lon, max_lon)
             VALUES (?1,?2,?2,?3,?3)",
            params![rowid, poi.lat, poi.lon],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_pois(&self, kind_filter: Option<&str>) -> Result<Vec<GeoPoi>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let (sql, bind): (&str, Option<String>) = if let Some(k) = kind_filter {
            (
                "SELECT o.id, o.pack_id, o.kind, o.name, o.region, o.lat, o.lon, o.notes, o.as_of
                 FROM pois o JOIN packs p ON p.id = o.pack_id
                 WHERE p.enabled = 1 AND LOWER(o.kind) = LOWER(?1)
                 ORDER BY o.name",
                Some(k.to_string()),
            )
        } else {
            (
                "SELECT o.id, o.pack_id, o.kind, o.name, o.region, o.lat, o.lon, o.notes, o.as_of
                 FROM pois o JOIN packs p ON p.id = o.pack_id
                 WHERE p.enabled = 1
                 ORDER BY o.kind, o.name",
                None,
            )
        };
        let mut stmt = conn.prepare(sql)?;
        let mapper = |r: &rusqlite::Row<'_>| -> rusqlite::Result<GeoPoi> {
            Ok(GeoPoi {
                id: r.get(0)?,
                pack_id: r.get(1)?,
                kind: r.get(2)?,
                name: r.get(3)?,
                region: r.get(4)?,
                lat: r.get(5)?,
                lon: r.get(6)?,
                distance_km: None,
                bearing_deg: None,
                notes: r.get(7)?,
                as_of: r.get(8)?,
            })
        };
        let list = if let Some(b) = bind {
            stmt.query_map(params![b], mapper)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        } else {
            stmt.query_map([], mapper)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        Ok(list)
    }

    pub fn upsert_factbook(&self, fb: &FactbookDossier) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO factbook (iso_a2, iso_a3, gec_code, name, region, capital, lat, lon,
                                   population, area_km2, languages_json, emergency_json,
                                   voltage, frequency_hz, plug_types_json, climate, terrain,
                                   hazards_json, borders_json, chokepoints_json, as_of, pack_id)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22)
             ON CONFLICT(iso_a2) DO UPDATE SET
               iso_a3=excluded.iso_a3, gec_code=excluded.gec_code, name=excluded.name,
               region=excluded.region, capital=excluded.capital, lat=excluded.lat, lon=excluded.lon,
               population=excluded.population, area_km2=excluded.area_km2,
               languages_json=excluded.languages_json, emergency_json=excluded.emergency_json,
               voltage=excluded.voltage, frequency_hz=excluded.frequency_hz,
               plug_types_json=excluded.plug_types_json, climate=excluded.climate, terrain=excluded.terrain,
               hazards_json=excluded.hazards_json, borders_json=excluded.borders_json,
               chokepoints_json=excluded.chokepoints_json, as_of=excluded.as_of, pack_id=excluded.pack_id",
            params![
                fb.iso_a2,
                fb.iso_a3,
                fb.gec_code,
                fb.name,
                fb.region,
                fb.capital,
                fb.lat,
                fb.lon,
                fb.population,
                fb.area_km2,
                serde_json::to_string(&fb.languages)?,
                serde_json::to_string(&fb.emergency_numbers)?,
                fb.voltage,
                fb.frequency_hz,
                serde_json::to_string(&fb.plug_types)?,
                fb.climate,
                fb.terrain,
                serde_json::to_string(&fb.hazards)?,
                serde_json::to_string(&fb.borders)?,
                serde_json::to_string(&fb.chokepoints)?,
                fb.as_of,
                fb.pack_id,
            ],
        )?;
        Ok(())
    }

    pub fn list_factbook(&self) -> Result<Vec<FactbookDossier>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare(
            "SELECT f.iso_a2, f.iso_a3, f.gec_code, f.name, f.region, f.capital, f.lat, f.lon,
                    f.population, f.area_km2, f.languages_json, f.emergency_json,
                    f.voltage, f.frequency_hz, f.plug_types_json, f.climate, f.terrain,
                    f.hazards_json, f.borders_json, f.chokepoints_json, f.as_of, f.pack_id
             FROM factbook f JOIN packs p ON p.id = f.pack_id
             WHERE p.enabled = 1
             ORDER BY f.name",
        )?;
        let rows = stmt.query_map([], map_factbook_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn get_factbook(&self, code_or_name: &str) -> Result<Option<FactbookDossier>> {
        let key = code_or_name.trim();
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let fb = conn
            .query_row(
                "SELECT f.iso_a2, f.iso_a3, f.gec_code, f.name, f.region, f.capital, f.lat, f.lon,
                        f.population, f.area_km2, f.languages_json, f.emergency_json,
                        f.voltage, f.frequency_hz, f.plug_types_json, f.climate, f.terrain,
                        f.hazards_json, f.borders_json, f.chokepoints_json, f.as_of, f.pack_id
                 FROM factbook f JOIN packs p ON p.id = f.pack_id
                 WHERE p.enabled = 1 AND (UPPER(f.iso_a2) = UPPER(?1) OR UPPER(f.iso_a3) = UPPER(?1) OR LOWER(f.name) = LOWER(?1))
                 LIMIT 1",
                params![key],
                map_factbook_row,
            )
            .optional()?;
        drop(conn);
        if let Some(mut dossier) = fb {
            dossier.extra_triples = self.query_triples(Some(&dossier.iso_a2), None, None, 100)?;
            return Ok(Some(dossier));
        }
        Ok(None)
    }

    pub fn search_fts(&self, query: &str, limit: usize) -> Result<Vec<Citation>> {
        let clean = sanitize_fts_query(query);
        if clean.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare(
            "SELECT d.id, d.pack_id, d.title, c.text, d.as_of, d.safety_class,
                    bm25(chunks_fts, 2.5, 1.8, 1.0) AS rank
             FROM chunks_fts
             JOIN chunks c ON c.id = chunks_fts.rowid
             JOIN docs d ON d.id = c.doc_id
             JOIN packs p ON p.id = d.pack_id
             WHERE p.enabled = 1 AND chunks_fts MATCH ?1
             ORDER BY rank
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![clean, limit as i64], |r| {
            let text: String = r.get(3)?;
            let rank: f64 = r.get(6)?;
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                text,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, String>(5)?,
                (-rank).max(0.01),
            ))
        })?;
        let mut out = Vec::new();
        for (i, item) in rows.enumerate() {
            let (doc_id, pack_id, title, text, as_of, safety_class, score) = item?;
            out.push(Citation {
                index: i + 1,
                doc_id,
                pack_id,
                title,
                snippet: truncate_utf8(&text, 420),
                as_of,
                safety_class,
                score,
            });
        }
        Ok(out)
    }

    pub fn get_doc(&self, id: &str) -> Result<Option<DocumentRecord>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let doc = conn
            .query_row(
                "SELECT id, pack_id, kind, title, path, summary, body, as_of, license, safety_class, tags_json
                 FROM docs WHERE id = ?1",
                params![id],
                |r| {
                    let tj: String = r.get(10)?;
                    Ok(DocumentRecord {
                        id: r.get(0)?,
                        pack_id: r.get(1)?,
                        kind: r.get(2)?,
                        title: r.get(3)?,
                        path: r.get(4)?,
                        summary: r.get(5)?,
                        body: r.get(6)?,
                        as_of: r.get(7)?,
                        license: r.get(8)?,
                        safety_class: r.get(9)?,
                        tags: serde_json::from_str(&tj).unwrap_or_default(),
                    })
                },
            )
            .optional()?;
        Ok(doc)
    }

    pub fn list_docs(&self, kind_filter: Option<&str>, limit: usize) -> Result<Vec<DocumentRecord>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let (sql, bind) = if let Some(k) = kind_filter {
            (
                "SELECT d.id, d.pack_id, d.kind, d.title, d.path, d.summary, d.body, d.as_of, d.license, d.safety_class, d.tags_json
                 FROM docs d JOIN packs p ON p.id = d.pack_id
                 WHERE p.enabled = 1 AND d.kind = ?1
                 ORDER BY d.title LIMIT ?2",
                Some(k.to_string()),
            )
        } else {
            (
                "SELECT d.id, d.pack_id, d.kind, d.title, d.path, d.summary, d.body, d.as_of, d.license, d.safety_class, d.tags_json
                 FROM docs d JOIN packs p ON p.id = d.pack_id
                 WHERE p.enabled = 1
                 ORDER BY d.kind, d.title LIMIT ?1",
                None,
            )
        };
        let mut stmt = conn.prepare(sql)?;
        let mapper = |r: &rusqlite::Row<'_>| -> rusqlite::Result<DocumentRecord> {
            let tj: String = r.get(10)?;
            Ok(DocumentRecord {
                id: r.get(0)?,
                pack_id: r.get(1)?,
                kind: r.get(2)?,
                title: r.get(3)?,
                path: r.get(4)?,
                summary: r.get(5)?,
                body: r.get(6)?,
                as_of: r.get(7)?,
                license: r.get(8)?,
                safety_class: r.get(9)?,
                tags: serde_json::from_str(&tj).unwrap_or_default(),
            })
        };
        let list = if let Some(b) = bind {
            stmt.query_map(params![b, limit as i64], mapper)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        } else {
            stmt.query_map(params![limit as i64], mapper)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        Ok(list)
    }

    pub fn stats(&self, graph_nodes: usize, graph_edges: usize, graph_clusters: usize) -> Result<VaultStats> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let q = |sql: &str| -> Result<u64> {
            let v: i64 = conn.query_row(sql, [], |r| r.get(0))?;
            Ok(v as u64)
        };
        Ok(VaultStats {
            packs_installed: q("SELECT COUNT(*) FROM packs WHERE installed = 1")?,
            packs_enabled: q("SELECT COUNT(*) FROM packs WHERE enabled = 1")?,
            docs_total: q("SELECT COUNT(*) FROM docs d JOIN packs p ON p.id=d.pack_id WHERE p.enabled=1")?,
            chunks_total: q("SELECT COUNT(*) FROM chunks c JOIN packs p ON p.id=c.pack_id WHERE p.enabled=1")?,
            triples_total: q("SELECT COUNT(*) FROM triples t JOIN packs p ON p.id=t.pack_id WHERE p.enabled=1")?,
            graph_nodes,
            graph_edges,
            graph_clusters,
            pois_total: q("SELECT COUNT(*) FROM pois o JOIN packs p ON p.id=o.pack_id WHERE p.enabled=1")?,
            factbook_countries: q("SELECT COUNT(*) FROM factbook f JOIN packs p ON p.id=f.pack_id WHERE p.enabled=1")?,
        })
    }
}

fn map_factbook_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<FactbookDossier> {
    Ok(FactbookDossier {
        iso_a2: r.get(0)?,
        iso_a3: r.get(1)?,
        gec_code: r.get(2)?,
        name: r.get(3)?,
        region: r.get(4)?,
        capital: r.get(5)?,
        lat: r.get(6)?,
        lon: r.get(7)?,
        population: r.get(8)?,
        area_km2: r.get(9)?,
        languages: serde_json::from_str(&r.get::<_, String>(10)?).unwrap_or_default(),
        emergency_numbers: serde_json::from_str(&r.get::<_, String>(11)?).unwrap_or_default(),
        voltage: r.get(12)?,
        frequency_hz: r.get(13)?,
        plug_types: serde_json::from_str(&r.get::<_, String>(14)?).unwrap_or_default(),
        climate: r.get(15)?,
        terrain: r.get(16)?,
        hazards: serde_json::from_str(&r.get::<_, String>(17)?).unwrap_or_default(),
        borders: serde_json::from_str(&r.get::<_, String>(18)?).unwrap_or_default(),
        chokepoints: serde_json::from_str(&r.get::<_, String>(19)?).unwrap_or_default(),
        as_of: r.get(20)?,
        pack_id: r.get(21)?,
        extra_triples: Vec::new(),
    })
}

/// Sanitize arbitrary user search text into a safe SQLite FTS5 query (no syntax errors on quotes/operators).
pub fn sanitize_fts_query(raw: &str) -> String {
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
        .filter(|t| !t.is_empty())
        .take(12)
        .map(|t| format!("\"{}\"", t.replace('"', "")))
        .collect();
    tokens.join(" OR ")
}

/// UTF-8 char-boundary safe truncation.
pub fn truncate_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &s[..end])
}

/// Split markdown into paragraph/heading chunks while keeping Markdown tables intact (never stripping dosing tables!).
fn chunk_markdown_preserving_tables(body: &str, target_chars: usize) -> Vec<(String, String, bool)> {
    let mut out = Vec::new();
    let mut heading = String::new();
    let mut buf = String::new();
    let mut table_buf = String::new();
    let mut in_table = false;

    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            if in_table && !table_buf.is_empty() {
                out.push((heading.clone(), std::mem::take(&mut table_buf), true));
                in_table = false;
            }
            if !buf.trim().is_empty() {
                out.push((heading.clone(), std::mem::take(&mut buf), false));
            }
            heading = trimmed.trim_start_matches('#').trim().to_string();
            continue;
        }
        if trimmed.starts_with('|') && trimmed.ends_with('|') {
            if !in_table && !buf.trim().is_empty() {
                out.push((heading.clone(), std::mem::take(&mut buf), false));
            }
            in_table = true;
            table_buf.push_str(line);
            table_buf.push('\n');
            continue;
        } else if in_table {
            out.push((heading.clone(), std::mem::take(&mut table_buf), true));
            in_table = false;
        }

        if buf.len() + line.len() > target_chars && !buf.trim().is_empty() {
            out.push((heading.clone(), std::mem::take(&mut buf), false));
        }
        buf.push_str(line);
        buf.push('\n');
    }

    if in_table && !table_buf.is_empty() {
        out.push((heading.clone(), table_buf, true));
    }
    if !buf.trim().is_empty() {
        out.push((heading, buf, false));
    }
    if out.is_empty() {
        out.push((String::new(), body.to_string(), false));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ternary_triple_index_and_fts_work_together() {
        let store = LibraryStore::open_in_memory().unwrap();
        store
            .upsert_pack(&PackRecord {
                id: "test-pack".into(),
                name: "Test".into(),
                version: "1.0".into(),
                category: "custom".into(),
                description: "".into(),
                license: "MIT".into(),
                attribution: "".into(),
                as_of: Some("2026-12-22".into()),
                transport_kind: "local".into(),
                source_uri: None,
                magnet: None,
                sha256: None,
                trust: TrustState::VerifiedLocal,
                enabled: true,
                installed: true,
                doc_count: 0,
                triple_count: 0,
                installed_at: None,
            })
            .unwrap();
        store
            .insert_doc(&DocumentRecord {
                id: "doc-1".into(),
                pack_id: "test-pack".into(),
                kind: "card".into(),
                title: "Water Purification".into(),
                path: "water.md".into(),
                summary: "Boil or disinfect".into(),
                body: "# Disinfection\n| Strength | Drops/L |\n|---|---|\n| 5-6% | 2 |\n".into(),
                as_of: Some("2026-12-22".into()),
                license: "MIT".into(),
                safety_class: "water".into(),
                tags: vec!["water".into()],
            })
            .unwrap();
        store
            .insert_triple(
                "test-pack",
                "US",
                "emergency.ambulance",
                "911",
                None,
                Some("2026-12-22"),
                Some("doc-1"),
                "pinned",
            )
            .unwrap();

        let hits = store.search_fts("Disinfection 5-6%", 5).unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].snippet.contains("5-6%"));

        // Query by SPO, POS, and OSP
        assert_eq!(store.query_triples(Some("US"), None, None, 10).unwrap().len(), 1);
        assert_eq!(store.query_triples(None, Some("ambulance"), None, 10).unwrap().len(), 1);
        assert_eq!(store.query_triples(None, None, Some("911"), 10).unwrap().len(), 1);
    }
}
