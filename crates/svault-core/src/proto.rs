use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Opaque wire-safe BLAKE3 node identifier (`"b3:<16-hex>"`).
/// Avoids 63-bit integer overflow in JavaScript `Number` (53-bit max safe integer).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NodeId(pub String);

impl NodeId {
    pub fn from_key(kind: &str, key: &str) -> Self {
        let mut h = blake3::Hasher::new();
        h.update(kind.as_bytes());
        h.update(b"::");
        h.update(key.as_bytes());
        let bytes = h.finalize();
        let hex8 = hex::encode(&bytes.as_bytes()[..8]);
        Self(format!("b3:{hex8}"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustState {
    Pinned,
    VerifiedLocal,
    TofuRecorded,
    Unverified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldClass {
    Public,
    Household,
    Medical,
    Case,
    Secret,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackTransport {
    pub kind: String, // local | https | torrent | magnet | builtin
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub magnet: Option<String>,
    #[serde(default)]
    pub infohash: Option<String>,
    #[serde(default)]
    pub local_path: Option<String>,
    #[serde(default)]
    pub mirrors: Vec<String>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
    #[serde(default)]
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackFileSpec {
    pub path: String,
    #[serde(default)]
    pub format: Option<String>, // parquet | jsonl | csv | markdown | triples | zim | pmtiles | text
    #[serde(default)]
    pub role: Option<String>, // document | triples | factbook | poi | playbook | map | zim
    #[serde(default)]
    pub subject_column: Option<String>,
    #[serde(default)]
    pub label_column: Option<String>,
    #[serde(default)]
    pub lat_column: Option<String>,
    #[serde(default)]
    pub lon_column: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackManifest {
    #[serde(default = "default_pack_schema")]
    pub schema: String,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default = "default_category")]
    pub category: String,
    #[serde(default)]
    pub as_of: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_license")]
    pub license: String,
    #[serde(default)]
    pub attribution: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub transport: PackTransport,
    #[serde(default)]
    pub files: Vec<PackFileSpec>,
}

fn default_pack_schema() -> String {
    "svault-pack/1".into()
}
fn default_category() -> String {
    "custom".into()
}
fn default_license() -> String {
    "User-Provided".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackRecord {
    pub id: String,
    pub name: String,
    pub version: String,
    pub category: String,
    pub description: String,
    pub license: String,
    pub attribution: String,
    pub as_of: Option<String>,
    pub transport_kind: String,
    pub source_uri: Option<String>,
    pub magnet: Option<String>,
    pub sha256: Option<String>,
    pub trust: TrustState,
    pub enabled: bool,
    pub installed: bool,
    pub doc_count: u64,
    pub triple_count: u64,
    pub installed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorePackEntry {
    pub id: String,
    pub name: String,
    pub category: String,
    pub version: String,
    pub description: String,
    pub license: String,
    #[serde(default)]
    pub size_bytes: Option<u64>,
    #[serde(default)]
    pub manifest_url: Option<String>,
    #[serde(default)]
    pub magnet: Option<String>,
    #[serde(default)]
    pub torrent_url: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub builtin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackStoreCatalog {
    #[serde(default = "default_store_schema")]
    pub schema: String,
    pub store_id: String,
    pub name: String,
    #[serde(default)]
    pub maintainer: String,
    #[serde(default)]
    pub updated: String,
    #[serde(default)]
    pub packs: Vec<StorePackEntry>,
}

fn default_store_schema() -> String {
    "svault-store/1".into()
}

/// Core ternary triple record stored across SPO / POS / OSP indexes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Triple {
    pub id: i64,
    pub pack_id: String,
    pub subject: String,
    pub predicate: String,
    pub object: String,
    pub unit: Option<String>,
    pub as_of: Option<String>,
    pub source_doc_id: Option<String>,
    pub confidence: String, // pinned | verified | extracted | user
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentRecord {
    pub id: String,
    pub pack_id: String,
    pub kind: String, // factbook | playbook | card | wiki | reference | parquet_row | csv_row | zim | user
    pub title: String,
    pub path: String,
    pub summary: String,
    pub body: String,
    pub as_of: Option<String>,
    pub license: String,
    pub safety_class: String, // general | medical | water | radiation | edibility
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Citation {
    pub index: usize,
    pub doc_id: String,
    pub pack_id: String,
    pub title: String,
    pub snippet: String,
    pub as_of: Option<String>,
    pub safety_class: String,
    pub score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String, // "b3:<16-hex>"
    pub kind: String,
    pub key: String,
    pub label: String,
    pub pack_id: String,
    pub doc_id: Option<String>,
    pub cluster: u32,
    pub degree: u32,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub props: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphEdge {
    pub src: String,
    pub dst: String,
    pub kind: String,
    pub weight: f32,
    pub pack_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphNeighborhood {
    pub center: Option<String>,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub total_nodes: usize,
    pub total_edges: usize,
    pub clusters: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeoPoi {
    pub id: String,
    pub pack_id: String,
    pub kind: String, // hospital | water | shelter | capital | chokepoint | airport | port | radio | hazard
    pub name: String,
    pub region: String,
    pub lat: f64,
    pub lon: f64,
    pub distance_km: Option<f64>,
    pub bearing_deg: Option<f64>,
    pub notes: String,
    pub as_of: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactbookDossier {
    pub iso_a2: String,
    pub iso_a3: String,
    pub gec_code: String,
    pub name: String,
    pub region: String,
    pub capital: String,
    pub lat: f64,
    pub lon: f64,
    pub population: String,
    pub area_km2: String,
    pub languages: Vec<String>,
    pub emergency_numbers: BTreeMap<String, String>,
    pub voltage: String,
    pub frequency_hz: String,
    pub plug_types: Vec<String>,
    pub climate: String,
    pub terrain: String,
    pub hazards: Vec<String>,
    pub borders: Vec<String>,
    pub chokepoints: Vec<String>,
    pub as_of: String,
    pub pack_id: String,
    pub extra_triples: Vec<Triple>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RadioEntry {
    pub freq_hz: u64,
    pub freq_mhz: String,
    pub label: String,
    pub service: String,
    pub mode: String,
    pub region: String,
    pub tx_allowed: bool, // false -> CHIRP Duplex=off (receive-only default!)
    pub notes: String,
    pub verified_on: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultStats {
    pub packs_installed: u64,
    pub packs_enabled: u64,
    pub docs_total: u64,
    pub chunks_total: u64,
    pub triples_total: u64,
    pub graph_nodes: usize,
    pub graph_edges: usize,
    pub graph_clusters: usize,
    pub pois_total: u64,
    pub factbook_countries: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResponse {
    pub query: String,
    pub critical_class: Option<String>,
    pub citations: Vec<Citation>,
    pub triples: Vec<Triple>,
    pub pois: Vec<GeoPoi>,
    pub graph: GraphNeighborhood,
    pub notice: Option<String>,
}
