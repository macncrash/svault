//! Built-in clean-room starter knowledge packs & default Pack Store catalog.
//!
//! Seeds SVault immediately on first boot (zero network required) with:
//! 1. `builtin-factbook-seed` — 18 global country/region dossiers with reviewed GEC<->ISO crosswalk,
//!    emergency numbers, power/plugs, borders, hazards, and strategic chokepoints.
//! 2. `builtin-playbooks-seed` — Clean-room structured field reference cards & NOAA/ARES radio frequencies.
//! 3. `builtin-pois-seed` — Strategic global chokepoints & sample emergency facility POIs.

use std::collections::BTreeMap;

use anyhow::Result;

use crate::packs::{ingest_factbook_dossier, IngestReport};
use crate::proto::{
    DocumentRecord, FactbookDossier, GeoPoi, NodeId, PackRecord, PackStoreCatalog, RadioEntry,
    StorePackEntry, TrustState,
};
use crate::store::LibraryStore;

pub fn seed_builtin_packs(store: &LibraryStore) -> Result<()> {
    let existing = store.list_packs()?;
    if !existing.is_empty() {
        return Ok(());
    }

    // 1. World Factbook Starter Pack
    store.upsert_pack(&PackRecord {
        id: "builtin-factbook-seed".into(),
        name: "World Factbook Reference Seed".into(),
        version: "2026.12.22".into(),
        category: "factbook".into(),
        description: "Clean-room structured country dossiers with GEC-to-ISO crosswalk, emergency numbers, grid voltages, borders, hazards, and strategic chokepoints.".into(),
        license: "Public-Domain".into(),
        attribution: "Public-domain geopolitical reference baseline (as-of 2026-02-01; no agency endorsement)".into(),
        as_of: Some("2026-02-01".into()),
        transport_kind: "builtin".into(),
        source_uri: None,
        magnet: None,
        sha256: None,
        trust: TrustState::Pinned,
        enabled: true,
        installed: true,
        doc_count: 0,
        triple_count: 0,
        installed_at: Some("2026-12-22T00:00:00Z".into()),
    })?;

    let mut rep = IngestReport {
        pack_id: "builtin-factbook-seed".into(),
        files_processed: 0,
        docs_added: 0,
        triples_added: 0,
        nodes_added: 0,
        edges_added: 0,
        pois_added: 0,
        warnings: Vec::new(),
    };
    for fb in builtin_factbook_countries() {
        ingest_factbook_dossier(store, &fb, &mut rep)?;
    }

    // 2. Clean-Room Field Playbooks, Cards & Radio Reference Pack
    store.upsert_pack(&PackRecord {
        id: "builtin-playbooks-seed".into(),
        name: "Field Playbooks, Action Cards & Radio Reference".into(),
        version: "2026.12.22".into(),
        category: "playbooks".into(),
        description: "Clean-room offline action checklists, water/grid/comms reference cards, and receive-only NOAA/ARES frequency table.".into(),
        license: "MIT OR Apache-2.0".into(),
        attribution: "Original SVault reference cards; radio frequencies sourced from public FCC/NOAA tables".into(),
        as_of: Some("2026-12-22".into()),
        transport_kind: "builtin".into(),
        source_uri: None,
        magnet: None,
        sha256: None,
        trust: TrustState::Pinned,
        enabled: true,
        installed: true,
        doc_count: 0,
        triple_count: 0,
        installed_at: Some("2026-12-22T00:00:00Z".into()),
    })?;

    for doc in builtin_playbooks() {
        store.insert_doc(&doc)?;
        let mut props = BTreeMap::new();
        props.insert("safety_class".into(), doc.safety_class.clone());
        let pnode = store.upsert_node(
            &doc.pack_id,
            &doc.kind,
            &doc.id,
            &doc.title,
            Some(&doc.id),
            None,
            None,
            &props,
        )?;
        for tag in &doc.tags {
            let tnode = store.upsert_node(&doc.pack_id, "hazard", tag, tag, None, None, None, &BTreeMap::new())?;
            store.upsert_edge(&doc.pack_id, &pnode, &tnode, "ADDRESSES", 0.9)?;
            store.insert_triple(&doc.pack_id, &doc.id, "ADDRESSES", tag, None, doc.as_of.as_deref(), Some(&doc.id), "pinned")?;
        }
    }

    // Seed universal radio frequencies keyed by Hz (never ambiguous WX channel numbers!)
    for r in builtin_radio_frequencies() {
        let subj = format!("{}Hz", r.freq_hz);
        store.insert_triple("builtin-playbooks-seed", &subj, "radio.label", &r.label, None, Some(&r.verified_on), Some("card:radio-comms"), "pinned")?;
        store.insert_triple("builtin-playbooks-seed", &subj, "radio.freq_mhz", &r.freq_mhz, Some("MHz"), Some(&r.verified_on), Some("card:radio-comms"), "pinned")?;
        store.insert_triple("builtin-playbooks-seed", &subj, "radio.service", &r.service, None, Some(&r.verified_on), Some("card:radio-comms"), "pinned")?;
        store.insert_triple("builtin-playbooks-seed", &subj, "radio.tx_allowed", if r.tx_allowed { "licence_or_free" } else { "receive_only" }, None, Some(&r.verified_on), Some("card:radio-comms"), "pinned")?;
    }

    // 3. Strategic Chokepoints & Reference POIs Pack
    store.upsert_pack(&PackRecord {
        id: "builtin-pois-seed".into(),
        name: "Global Strategic Chokepoints & Reference POIs".into(),
        version: "2026.12.22".into(),
        category: "maps".into(),
        description: "Global maritime chokepoints and sample reference hospitals, water points, and shelters for offline spatial lookup testing.".into(),
        license: "Public-Domain".into(),
        attribution: "Public-domain reference coordinates; install regional OSM/PMTiles pack for local street routing".into(),
        as_of: Some("2026-12-22".into()),
        transport_kind: "builtin".into(),
        source_uri: None,
        magnet: None,
        sha256: None,
        trust: TrustState::Pinned,
        enabled: true,
        installed: true,
        doc_count: 0,
        triple_count: 0,
        installed_at: Some("2026-12-22T00:00:00Z".into()),
    })?;

    for poi in builtin_pois() {
        store.upsert_poi(&poi)?;
        let mut props = BTreeMap::new();
        props.insert("kind".into(), poi.kind.clone());
        props.insert("region".into(), poi.region.clone());
        let pnode = store.upsert_node(
            &poi.pack_id,
            "poi",
            &poi.id,
            &poi.name,
            None,
            Some(poi.lat),
            Some(poi.lon),
            &props,
        )?;
        if !poi.region.is_empty() {
            let cnode = NodeId::from_key("country", &poi.region);
            store.upsert_edge(&poi.pack_id, &pnode, &cnode, "LOCATED_IN", 0.7)?;
        }
    }

    Ok(())
}

/// Default Pack Store catalog showing built-in packs + third-party/torrent-ready templates.
/// Users can add any third-party `store.toml`, `pack.toml`, local Parquet/JSONL/CSV/MD/ZIM, or magnet URL!
pub fn default_pack_store_catalog() -> PackStoreCatalog {
    PackStoreCatalog {
        schema: "svault-store/1".into(),
        store_id: "svault-starter-store".into(),
        name: "SVault Starter Pack Store & Vault Builder".into(),
        maintainer: "SVault Project (Neutral Pack Catalog)".into(),
        updated: "2026-12-22".into(),
        packs: vec![
            StorePackEntry {
                id: "builtin-factbook-seed".into(),
                name: "World Factbook Reference Seed (18 Countries)".into(),
                category: "factbook".into(),
                version: "2026.12.22".into(),
                description: "Built-in structured country dossiers with GEC-to-ISO crosswalk, emergency numbers, power grids, borders, hazards, and chokepoints.".into(),
                license: "Public-Domain".into(),
                size_bytes: Some(48_000),
                manifest_url: None,
                magnet: None,
                torrent_url: None,
                sha256: None,
                tags: vec!["factbook".into(), "builtin".into(), "countries".into()],
                builtin: true,
            },
            StorePackEntry {
                id: "builtin-playbooks-seed".into(),
                name: "Field Playbooks, Action Cards & Radio Reference".into(),
                category: "playbooks".into(),
                version: "2026.12.22".into(),
                description: "Clean-room action cards (water disinfection, grid-down, earthquake, comms) and NOAA/ARES receive-only frequency reference.".into(),
                license: "MIT OR Apache-2.0".into(),
                size_bytes: Some(32_000),
                manifest_url: None,
                magnet: None,
                torrent_url: None,
                sha256: None,
                tags: vec!["playbooks".into(), "radio".into(), "builtin".into()],
                builtin: true,
            },
            StorePackEntry {
                id: "builtin-pois-seed".into(),
                name: "Global Chokepoints & Reference POIs".into(),
                category: "maps".into(),
                version: "2026.12.22".into(),
                description: "Strategic maritime chokepoints and sample reference emergency facilities for offline map/globe and nearest-POI lookup.".into(),
                license: "Public-Domain".into(),
                size_bytes: Some(18_000),
                manifest_url: None,
                magnet: None,
                torrent_url: None,
                sha256: None,
                tags: vec!["geo".into(), "chokepoints".into(), "builtin".into()],
                builtin: true,
            },
            StorePackEntry {
                id: "full-factbook-parquet-template".into(),
                name: "Full World Factbook Archive (Parquet / Torrent Template)".into(),
                category: "factbook".into(),
                version: "2026.02.01".into(),
                description: "Import any 260-entity frozen World Factbook archive (.parquet or .jsonl) via local folder, HTTPS mirror, or third-party .torrent/magnet.".into(),
                license: "Public-Domain".into(),
                size_bytes: Some(48_000_000),
                manifest_url: Some("https://example.org/svault-packs/world-factbook-2026/pack.toml".into()),
                magnet: Some("magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=svault-factbook-2026".into()),
                torrent_url: None,
                sha256: None,
                tags: vec!["parquet".into(), "torrent".into(), "factbook".into()],
                builtin: false,
            },
            StorePackEntry {
                id: "kiwix-wikimed-zim-template".into(),
                name: "Medical Wikipedia ZIM (Kiwix / User-Supplied)".into(),
                category: "wiki".into(),
                version: "2026.10".into(),
                description: "Bring your own Kiwix .zim archive (WikiMed, Simple English Wikipedia, Wikivoyage, iFixit) — validated in pure Rust and indexed locally.".into(),
                license: "CC-BY-SA-4.0".into(),
                size_bytes: Some(2_100_000_000),
                manifest_url: Some("https://library.kiwix.org/catalog/v2/entries".into()),
                magnet: None,
                torrent_url: None,
                sha256: None,
                tags: vec!["zim".into(), "wikipedia".into(), "medical".into()],
                builtin: false,
            },
            StorePackEntry {
                id: "osm-pmtiles-region-template".into(),
                name: "Regional Offline Vector Maps (PMTiles / ODbL)".into(),
                category: "maps".into(),
                version: "2026.12".into(),
                description: "Bring your own Protomaps .pmtiles extract + OSM POI parquet/csv for street-level offline maps and nearest-facility lookup.".into(),
                license: "ODbL-1.0".into(),
                size_bytes: Some(850_000_000),
                manifest_url: Some("https://maps.protomaps.com/builds/".into()),
                magnet: None,
                torrent_url: None,
                sha256: None,
                tags: vec!["pmtiles".into(), "maps".into(), "osm".into()],
                builtin: false,
            },
        ],
    }
}

pub fn builtin_radio_frequencies() -> Vec<RadioEntry> {
    vec![
        RadioEntry {
            freq_hz: 162_400_000,
            freq_mhz: "162.400".into(),
            label: "NOAA Weather 162.400 MHz".into(),
            service: "NOAA NWR".into(),
            mode: "FM".into(),
            region: "US/CA".into(),
            tx_allowed: false,
            notes: "Receive-only weather broadcast; indexed by Hz (never ambiguous WX#).".into(),
            verified_on: "2026-12-22".into(),
        },
        RadioEntry {
            freq_hz: 162_425_000,
            freq_mhz: "162.425".into(),
            label: "NOAA Weather 162.425 MHz".into(),
            service: "NOAA NWR".into(),
            mode: "FM".into(),
            region: "US/CA".into(),
            tx_allowed: false,
            notes: "Receive-only weather broadcast.".into(),
            verified_on: "2026-12-22".into(),
        },
        RadioEntry {
            freq_hz: 162_450_000,
            freq_mhz: "162.450".into(),
            label: "NOAA Weather 162.450 MHz".into(),
            service: "NOAA NWR".into(),
            mode: "FM".into(),
            region: "US/CA".into(),
            tx_allowed: false,
            notes: "Receive-only weather broadcast.".into(),
            verified_on: "2026-12-22".into(),
        },
        RadioEntry {
            freq_hz: 162_475_000,
            freq_mhz: "162.475".into(),
            label: "NOAA Weather 162.475 MHz".into(),
            service: "NOAA NWR".into(),
            mode: "FM".into(),
            region: "US/CA".into(),
            tx_allowed: false,
            notes: "Receive-only weather broadcast.".into(),
            verified_on: "2026-12-22".into(),
        },
        RadioEntry {
            freq_hz: 162_500_000,
            freq_mhz: "162.500".into(),
            label: "NOAA Weather 162.500 MHz".into(),
            service: "NOAA NWR".into(),
            mode: "FM".into(),
            region: "US/CA".into(),
            tx_allowed: false,
            notes: "Receive-only weather broadcast.".into(),
            verified_on: "2026-12-22".into(),
        },
        RadioEntry {
            freq_hz: 162_525_000,
            freq_mhz: "162.525".into(),
            label: "NOAA Weather 162.525 MHz".into(),
            service: "NOAA NWR".into(),
            mode: "FM".into(),
            region: "US/CA".into(),
            tx_allowed: false,
            notes: "Receive-only weather broadcast.".into(),
            verified_on: "2026-12-22".into(),
        },
        RadioEntry {
            freq_hz: 162_550_000,
            freq_mhz: "162.550".into(),
            label: "NOAA Weather 162.550 MHz".into(),
            service: "NOAA NWR".into(),
            mode: "FM".into(),
            region: "US/CA".into(),
            tx_allowed: false,
            notes: "Receive-only weather broadcast (often labeled WX1 on commercial radios).".into(),
            verified_on: "2026-12-22".into(),
        },
        RadioEntry {
            freq_hz: 156_800_000,
            freq_mhz: "156.800".into(),
            label: "Marine VHF Ch 16 Distress & Calling".into(),
            service: "Marine VHF".into(),
            mode: "FM".into(),
            region: "Global".into(),
            tx_allowed: false,
            notes: "Receive-only on non-marine radios (CHIRP Duplex=off). International maritime distress.".into(),
            verified_on: "2026-12-22".into(),
        },
        RadioEntry {
            freq_hz: 146_520_000,
            freq_mhz: "146.520".into(),
            label: "2m Amateur National Simplex Calling".into(),
            service: "Amateur VHF".into(),
            mode: "FM".into(),
            region: "North America".into(),
            tx_allowed: true,
            notes: "Requires Amateur Radio license to transmit (except bona fide life-safety emergencies per local law).".into(),
            verified_on: "2026-12-22".into(),
        },
        RadioEntry {
            freq_hz: 446_000_000,
            freq_mhz: "446.000".into(),
            label: "70cm Amateur National Simplex Calling".into(),
            service: "Amateur UHF".into(),
            mode: "FM".into(),
            region: "North America".into(),
            tx_allowed: true,
            notes: "Requires Amateur Radio license to transmit.".into(),
            verified_on: "2026-12-22".into(),
        },
        RadioEntry {
            freq_hz: 462_675_000,
            freq_mhz: "462.675".into(),
            label: "GMRS Ch 20 Travel / Emergency".into(),
            service: "GMRS".into(),
            mode: "FM".into(),
            region: "US".into(),
            tx_allowed: false,
            notes: "Receive-only on non-Part-95E radios (CHIRP Duplex=off).".into(),
            verified_on: "2026-12-22".into(),
        },
    ]
}

fn mk_fb(
    iso_a2: &str,
    iso_a3: &str,
    gec: &str,
    name: &str,
    region: &str,
    capital: &str,
    lat: f64,
    lon: f64,
    pop: &str,
    area: &str,
    langs: &[&str],
    emerg: &[(&str, &str)],
    volt: &str,
    freq: &str,
    plugs: &[&str],
    climate: &str,
    terrain: &str,
    hazards: &[&str],
    borders: &[&str],
    chokepoints: &[&str],
) -> FactbookDossier {
    FactbookDossier {
        iso_a2: iso_a2.into(),
        iso_a3: iso_a3.into(),
        gec_code: gec.into(),
        name: name.into(),
        region: region.into(),
        capital: capital.into(),
        lat,
        lon,
        population: pop.into(),
        area_km2: area.into(),
        languages: langs.iter().map(|s| s.to_string()).collect(),
        emergency_numbers: emerg
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        voltage: volt.into(),
        frequency_hz: freq.into(),
        plug_types: plugs.iter().map(|s| s.to_string()).collect(),
        climate: climate.into(),
        terrain: terrain.into(),
        hazards: hazards.iter().map(|s| s.to_string()).collect(),
        borders: borders.iter().map(|s| s.to_string()).collect(),
        chokepoints: chokepoints.iter().map(|s| s.to_string()).collect(),
        as_of: "2026-02-01".into(),
        pack_id: "builtin-factbook-seed".into(),
        extra_triples: Vec::new(),
    }
}

fn builtin_factbook_countries() -> Vec<FactbookDossier> {
    vec![
        mk_fb("US", "USA", "US", "United States", "North America", "Washington, D.C.", 38.9072, -77.0369, "341M", "9,833,517", &["English", "Spanish"], &[("all", "911")], "120 V", "60 Hz", &["A", "B"], "Mostly temperate; tropical in Hawaii/Florida; arctic in Alaska; arid in Southwest", "Vast central plain, mountains in west, hills and low mountains in east", &["earthquake", "wildfire", "hurricane", "tornado", "blizzard"], &["CA", "MX"], &["Panama Canal Approach", "Bering Strait"]),
        mk_fb("CA", "CAN", "CA", "Canada", "North America", "Ottawa", 45.4215, -75.6972, "41M", "9,984,670", &["English", "French"], &[("all", "911")], "120 V", "60 Hz", &["A", "B"], "Temperate in south to subarctic and arctic in north", "Mostly plains with mountains in west and lowlands in southeast", &["blizzard", "wildfire", "earthquake", "flood"], &["US"], &["Northwest Passage", "St. Lawrence Seaway"]),
        mk_fb("MX", "MEX", "MX", "Mexico", "North America", "Mexico City", 19.4326, -99.1332, "130M", "1,964,375", &["Spanish"], &[("all", "911")], "127 V", "60 Hz", &["A", "B"], "Varies from tropical to desert", "High rugged mountains, low coastal plains, high plateaus, desert", &["earthquake", "hurricane", "volcano"], &["US"], &["Yucatan Channel"]),
        mk_fb("GB", "GBR", "UK", "United Kingdom", "Europe", "London", 51.5074, -0.1278, "68M", "243,610", &["English"], &[("all", "999 / 112")], "230 V", "50 Hz", &["G"], "Temperate; moderated by prevailing southwest winds over North Atlantic Current", "Mostly rugged hills and low mountains; level to rolling plains in east and southeast", &["flood", "winter-storm"], &["IE"], &["Strait of Dover", "GIUK Gap"]),
        mk_fb("DE", "DEU", "GM", "Germany", "Europe", "Berlin", 52.52, 13.405, "84M", "357,022", &["German"], &[("police", "110"), ("fire_ambulance", "112")], "230 V", "50 Hz", &["C", "F"], "Temperate and marine; cool, cloudy, wet winters and summers", "Lowlands in north, uplands in center, Bavarian Alps in south", &["flood", "heatwave"], &["FR", "AT", "CH", "PL"], &["Kiel Canal"]),
        mk_fb("AT", "AUT", "AU", "Austria", "Europe", "Vienna", 48.2082, 16.3738, "9.1M", "83,871", &["German"], &[("all", "112"), ("police", "133"), ("ambulance", "144")], "230 V", "50 Hz", &["C", "F"], "Temperate; continental, cloudy; cold winters with frequent rain and snow in mountains", "In the west and south mostly mountains (Alps); along eastern and northern margins mostly flat or gently sloping", &["avalanche", "flood"], &["DE", "CH", "IT"], &["Danube Corridor"]),
        mk_fb("CH", "CHE", "SZ", "Switzerland", "Europe", "Bern", 46.948, 7.4474, "8.9M", "41,277", &["German", "French", "Italian", "Romansh"], &[("all", "112"), ("police", "117"), ("ambulance", "144")], "230 V", "50 Hz", &["C", "J"], "Temperate, varying with altitude; cold, cloudy, rainy/snowy winters", "Mostly mountains (Alps in south, Jura in northwest) with a central plateau", &["avalanche", "landslide", "flood"], &["DE", "FR", "IT", "AT"], &["Gotthard Pass"]),
        mk_fb("FR", "FRA", "FR", "France", "Europe", "Paris", 48.8566, 2.3522, "68M", "551,695", &["French"], &[("all", "112"), ("ambulance", "15"), ("police", "17"), ("fire", "18")], "230 V", "50 Hz", &["C", "E"], "Generally cool winters and mild summers; mild winters and hot summers along Mediterranean", "Mostly flat plains or gently rolling hills in north and west; mountainous in south and east", &["flood", "heatwave", "wildfire"], &["DE", "CH", "IT", "ES"], &["Strait of Dover"]),
        mk_fb("JP", "JPN", "JA", "Japan", "East Asia", "Tokyo", 35.6762, 139.6503, "124M", "377,915", &["Japanese"], &[("police", "110"), ("fire_ambulance", "119")], "100 V", "50/60 Hz", &["A", "B"], "Varies from tropical in south to cool temperate in north", "Mostly rugged and mountainous", &["earthquake", "tsunami", "typhoon", "volcano"], &[], &["Tsugaru Strait", "Korea Strait"]),
        mk_fb("KR", "KOR", "KS", "South Korea", "East Asia", "Seoul", 37.5665, 126.978, "51.7M", "99,720", &["Korean"], &[("police", "112"), ("fire_ambulance", "119")], "220 V", "60 Hz", &["C", "F"], "Temperate, with rainfall heavier in summer than winter; cold winters", "Mostly hills and mountains; wide coastal plains in west and south", &["typhoon", "flood"], &[], &["Korea Strait"]),
        mk_fb("SG", "SGP", "SN", "Singapore", "Southeast Asia", "Singapore", 1.3521, 103.8198, "6.0M", "719", &["English", "Malay", "Mandarin", "Tamil"], &[("police", "999"), ("fire_ambulance", "995")], "230 V", "50 Hz", &["G"], "Tropical; hot, humid, rainy", "Lowland; gently undulating central plateau", &["extreme-heat", "flash-flood"], &[], &["Strait of Malacca"]),
        mk_fb("AU", "AUS", "AS", "Australia", "Oceania", "Canberra", -35.2809, 149.13, "27M", "7,741,220", &["English"], &[("all", "000 / 112")], "230 V", "50 Hz", &["I"], "Generally arid to semiarid; temperate in south and east; tropical in north", "Mostly low plateau with deserts; fertile plain in southeast", &["wildfire", "cyclone", "extreme-heat", "flood"], &[], &["Torres Strait", "Bass Strait"]),
        mk_fb("NZ", "NZL", "NZ", "New Zealand", "Oceania", "Wellington", -41.2865, 174.7762, "5.3M", "268,838", &["English", "Maori"], &[("all", "111")], "230 V", "50 Hz", &["I"], "Temperate with sharp regional contrasts", "Predominately mountainous with some large coastal plains", &["earthquake", "volcano", "tsunami"], &[], &["Cook Strait"]),
        mk_fb("BH", "BHR", "BA", "Bahrain", "Middle East", "Manama", 26.2285, 50.586, "1.5M", "760", &["Arabic", "English"], &[("all", "999")], "230 V", "50 Hz", &["G"], "Arid; mild, pleasant winters; very hot, humid summers", "Mostly low desert plain rising gently to low central escarpment", &["extreme-heat", "dust-storm"], &["SA"], &["Strait of Hormuz"]),
        mk_fb("SA", "SAU", "SA", "Saudi Arabia", "Middle East", "Riyadh", 24.7136, 46.6753, "36M", "2,149,690", &["Arabic"], &[("all", "911"), ("police", "999"), ("ambulance", "997")], "230 V", "60 Hz", &["G"], "Harsh, dry desert with great temperature extremes", "Mostly uninhabited, sandy desert", &["extreme-heat", "dust-storm", "flash-flood"], &["BH", "QA", "AE", "EG"], &["Strait of Hormuz", "Bab el-Mandeb"]),
        mk_fb("EG", "EGY", "EG", "Egypt", "North Africa", "Cairo", 30.0444, 31.2357, "114M", "1,001,450", &["Arabic"], &[("police", "122"), ("ambulance", "123"), ("fire", "180")], "220 V", "50 Hz", &["C", "F"], "Desert; hot, dry summers with moderate winters", "Vast desert plateau interrupted by Nile valley and delta", &["extreme-heat", "dust-storm", "earthquake"], &["SA"], &["Suez Canal"]),
        mk_fb("BR", "BRA", "BR", "Brazil", "South America", "Brasilia", -15.7975, -47.8919, "216M", "8,515,770", &["Portuguese"], &[("police", "190"), ("ambulance", "192"), ("fire", "193")], "127/220 V", "60 Hz", &["C", "N"], "Mostly tropical, but temperate in south", "Mostly flat to rolling lowlands in north; plains, hills, mountains, narrow coastal belt", &["flood", "drought", "wildfire"], &["AR"], &["South Atlantic Corridor"]),
        mk_fb("IS", "ISL", "IC", "Iceland", "Europe", "Reykjavik", 64.1466, -21.9426, "0.39M", "103,000", &["Icelandic"], &[("all", "112")], "230 V", "50 Hz", &["C", "F"], "Temperate; moderated by North Atlantic Current; mild, windy winters", "Mostly plateau interspersed with mountain peaks, icefields; coast deeply indented by bays and fiords", &["volcano", "earthquake", "winter-storm"], &[], &["GIUK Gap"]),
    ]
}

fn builtin_playbooks() -> Vec<DocumentRecord> {
    vec![
        DocumentRecord {
            id: "card:water-disinfection".into(),
            pack_id: "builtin-playbooks-seed".into(),
            kind: "card".into(),
            title: "Emergency Water Disinfection Reference Card".into(),
            path: "cards/water-disinfection.md".into(),
            summary: "Boiling (primary) and household unscented bleach concentration table (verify against EPA/local guidance).".into(),
            body: "# Emergency Water Disinfection Reference Card\n\n> **Source Notice:** Reference summary aligned with U.S. EPA emergency disinfection guidance. Boiling is the safest primary method. Chemical disinfection does **not** remove chemical, fuel, or heavy-metal contamination.\n\n## 1. Boiling (Primary Method)\n1. Filter cloudy water through a clean cloth or coffee filter.\n2. Bring water to a **rolling boil for 1 full minute** (3 minutes at elevations above 2,000 m / 6,500 ft).\n3. Let cool naturally and store in clean, covered containers.\n\n## 2. Unscented Liquid Household Bleach (Sodium Hypochlorite Only)\nUse plain, unscented bleach with **no** added cleaners, thickeners, or color-safe additives.\n\n| Bleach Strength | Clear Water (per 1 L) | Clear Water (per 1 US Gal / 3.8 L) | Cloudy Water | Contact Wait |\n|---|---|---|---|---|\n| 5% – 6% NaOCl | 2 drops | 8 drops (about 1/8 tsp) | Double dose | 30 minutes |\n| 8.25% NaOCl | 2 drops | 6 drops | Double dose | 30 minutes |\n\n- Water should have a slight chlorine odor after 30 minutes; if not, repeat dose once and wait 15 more minutes.\n- Never mix bleach with ammonia or acids (produces toxic chlorine/chloramine gas).\n".into(),
            as_of: Some("2026-12-22".into()),
            license: "MIT OR Apache-2.0".into(),
            safety_class: "water".into(),
            tags: vec!["water".into(), "flood".into(), "grid-down".into(), "earthquake".into()],
        },
        DocumentRecord {
            id: "card:grid-down-72h".into(),
            pack_id: "builtin-playbooks-seed".into(),
            kind: "playbook".into(),
            title: "Extended Grid-Down First 72 Hours Playbook".into(),
            path: "playbooks/grid-down-72h.md".into(),
            summary: "Power triage, refrigeration preservation, safe heating/CO prevention, and communications schedule.".into(),
            body: "# Extended Grid-Down — First 72 Hours\n\n## Immediate Actions (Hour 0–2)\n1. Confirm scope: check household breakers, neighbors, and local utility outage map if cellular still works.\n2. Protect sensitive electronics from restoration surges by unplugging non-essential loads.\n3. Keep refrigerator and freezer doors closed (fridge ~4h, full freezer ~48h unopened).\n\n## Carbon Monoxide & Fire Safety\n- **NEVER** run portable generators, camp stoves, or charcoal grills indoors, in garages, or near open windows/vents.\n- Place generators at least 6 m (20 ft) from openings with exhaust directed away.\n- Verify battery-powered CO detectors are active.\n\n## Communications Cadence\n- Switch phones to low-power / airplane mode between scheduled check-in windows (top of every even hour).\n- Monitor NOAA Weather Radio (162.400–162.550 MHz) and local AM/FM broadcast stations.\n".into(),
            as_of: Some("2026-12-22".into()),
            license: "MIT OR Apache-2.0".into(),
            safety_class: "general".into(),
            tags: vec!["grid-down".into(), "winter-storm".into(), "hurricane".into(), "earthquake".into()],
        },
        DocumentRecord {
            id: "card:earthquake-immediate".into(),
            pack_id: "builtin-playbooks-seed".into(),
            kind: "playbook".into(),
            title: "Earthquake & Tsunami Immediate Response".into(),
            path: "playbooks/earthquake-immediate.md".into(),
            summary: "Drop/Cover/Hold On, coastal tsunami self-evacuation rule, utility shutoff safety.".into(),
            body: "# Earthquake & Tsunami Immediate Response\n\n## During Shaking\n1. **Drop, Cover, and Hold On** under sturdy furniture away from glass and heavy shelves.\n2. Do **not** run outside during shaking (falling masonry and glass are major hazards).\n\n## Coastal Tsunami Rule\n- If you are in a coastal zone and feel strong shaking lasting >20 seconds (or see rapid ocean recession), **move immediately to high ground** without waiting for official sirens.\n\n## After Shaking Stops\n1. Put on sturdy shoes and gloves before walking over debris.\n2. Only shut off natural gas if you smell gas, hear hissing, or see a spinning meter — **never** turn gas back on yourself (utility technician required).\n3. Expect strong aftershocks.\n".into(),
            as_of: Some("2026-12-22".into()),
            license: "MIT OR Apache-2.0".into(),
            safety_class: "general".into(),
            tags: vec!["earthquake".into(), "tsunami".into()],
        },
        DocumentRecord {
            id: "card:radio-comms".into(),
            pack_id: "builtin-playbooks-seed".into(),
            kind: "card".into(),
            title: "Offline Radio & Emergency Frequency Reference".into(),
            path: "cards/radio-comms.md".into(),
            summary: "NOAA Weather frequencies (by Hz), Marine Ch 16, Amateur calling frequencies, and receive-only safety rules.".into(),
            body: "# Offline Radio & Emergency Frequency Reference\n\nAll frequencies are indexed by exact Hz/MHz to avoid radio-specific channel numbering conflicts. Exported CHIRP CSV files default to `Duplex=off` (receive-only) on all non-certified services.\n\n| Frequency | Service | Mode | Default Export |\n|---|---|---|---|\n| 162.400 – 162.550 MHz | NOAA Weather Radio (7 channels, 25 kHz steps) | FM | Receive-only (`Duplex=off`) |\n| 156.800 MHz | Marine VHF Ch 16 Distress & Calling | FM | Receive-only (`Duplex=off`) |\n| 146.520 MHz | 2m Amateur National Simplex Calling | FM | Licensed TX |\n| 446.000 MHz | 70cm Amateur National Simplex Calling | FM | Licensed TX |\n| 462.675 MHz | GMRS Ch 20 Emergency/Travel | FM | Receive-only on non-Part-95E |\n".into(),
            as_of: Some("2026-12-22".into()),
            license: "MIT OR Apache-2.0".into(),
            safety_class: "general".into(),
            tags: vec!["radio".into(), "grid-down".into()],
        },
        DocumentRecord {
            id: "card:first-aid-bleeding".into(),
            pack_id: "builtin-playbooks-seed".into(),
            kind: "card".into(),
            title: "Severe Bleeding Control — Reference Pointer".into(),
            path: "cards/first-aid-bleeding.md".into(),
            summary: "Direct pressure, wound packing, and commercial tourniquet overview (verify against Stop the Bleed / Red Cross training).".into(),
            body: "# Severe Bleeding Control (Reference Pointer)\n\n> **Medical Disclaimer:** This reference card is not a substitute for emergency medical care or certified training (e.g., ACS Stop the Bleed / Red Cross). Call local emergency services immediately whenever any signal exists.\n\n## Core Sequence\n1. **Scene safety & call emergency services** (check local country emergency number in Factbook).\n2. **Find the source** of life-threatening bleeding (spurting, pooling, soaking through clothing).\n3. **Apply firm, continuous direct pressure** with clean gauze/cloth.\n4. **Commercial limb tourniquet** (extremity bleeding not controlled by pressure): place high and tight on the limb (not over a joint), tighten until bleeding stops, lock windlass, and **note exact application time**.\n5. Do **not** remove a placed tourniquet in the field.\n".into(),
            as_of: Some("2026-12-22".into()),
            license: "MIT OR Apache-2.0".into(),
            safety_class: "medical".into(),
            tags: vec!["medical".into(), "earthquake".into(), "wildfire".into()],
        },
    ]
}

fn builtin_pois() -> Vec<GeoPoi> {
    vec![
        GeoPoi { id: "choke:hormuz".into(), pack_id: "builtin-pois-seed".into(), kind: "chokepoint".into(), name: "Strait of Hormuz".into(), region: "BH".into(), lat: 26.5667, lon: 56.25, distance_km: None, bearing_deg: None, notes: "Critical global maritime oil & LNG chokepoint between Persian Gulf and Gulf of Oman.".into(), as_of: Some("2026-02-01".into()) },
        GeoPoi { id: "choke:suez".into(), pack_id: "builtin-pois-seed".into(), kind: "chokepoint".into(), name: "Suez Canal".into(), region: "EG".into(), lat: 30.5852, lon: 32.2654, distance_km: None, bearing_deg: None, notes: "Connects Mediterranean Sea and Red Sea; major Europe-Asia maritime artery.".into(), as_of: Some("2026-02-01".into()) },
        GeoPoi { id: "choke:malacca".into(), pack_id: "builtin-pois-seed".into(), kind: "chokepoint".into(), name: "Strait of Malacca".into(), region: "SG".into(), lat: 1.43, lon: 102.89, distance_km: None, bearing_deg: None, notes: "Primary shipping channel between Indian Ocean and Pacific Ocean.".into(), as_of: Some("2026-02-01".into()) },
        GeoPoi { id: "choke:panama".into(), pack_id: "builtin-pois-seed".into(), kind: "chokepoint".into(), name: "Panama Canal".into(), region: "US".into(), lat: 9.08, lon: -79.68, distance_km: None, bearing_deg: None, notes: "Interoceanic lock canal linking Atlantic and Pacific Oceans.".into(), as_of: Some("2026-02-01".into()) },
        GeoPoi { id: "choke:dover".into(), pack_id: "builtin-pois-seed".into(), kind: "chokepoint".into(), name: "Strait of Dover".into(), region: "GB".into(), lat: 51.03, lon: 1.47, distance_km: None, bearing_deg: None, notes: "Narrowest part of the English Channel; major North Sea maritime corridor.".into(), as_of: Some("2026-02-01".into()) },
        GeoPoi { id: "hosp:us-seattle".into(), pack_id: "builtin-pois-seed".into(), kind: "hospital".into(), name: "Harborview Medical Center (Level I Trauma)".into(), region: "US".into(), lat: 47.604, lon: -122.324, distance_km: None, bearing_deg: None, notes: "Reference POI — call first to verify operational status.".into(), as_of: Some("2026-12-22".into()) },
        GeoPoi { id: "hosp:us-dc".into(), pack_id: "builtin-pois-seed".into(), kind: "hospital".into(), name: "MedStar Washington Hospital Center".into(), region: "US".into(), lat: 38.9296, lon: -77.0147, distance_km: None, bearing_deg: None, notes: "Reference POI — call first to verify operational status.".into(), as_of: Some("2026-12-22".into()) },
        GeoPoi { id: "hosp:ch-zurich".into(), pack_id: "builtin-pois-seed".into(), kind: "hospital".into(), name: "University Hospital Zurich (USZ)".into(), region: "CH".into(), lat: 47.3769, lon: 8.5509, distance_km: None, bearing_deg: None, notes: "Reference POI — call first to verify operational status.".into(), as_of: Some("2026-12-22".into()) },
        GeoPoi { id: "hosp:bh-manama".into(), pack_id: "builtin-pois-seed".into(), kind: "hospital".into(), name: "Salmaniya Medical Complex".into(), region: "BH".into(), lat: 26.2169, lon: 50.5681, distance_km: None, bearing_deg: None, notes: "Reference POI — call 999 / verify operational status.".into(), as_of: Some("2026-12-22".into()) },
        GeoPoi { id: "water:us-seattle".into(), pack_id: "builtin-pois-seed".into(), kind: "water".into(), name: "Cascadia Regional Water Distribution Hub (Reference)".into(), region: "US".into(), lat: 47.615, lon: -122.33, distance_km: None, bearing_deg: None, notes: "Install local OSM pack for verified public taps and springs.".into(), as_of: Some("2026-12-22".into()) },
        GeoPoi { id: "shelter:us-seattle".into(), pack_id: "builtin-pois-seed".into(), kind: "shelter".into(), name: "Seattle Center Community Assembly Area (Reference)".into(), region: "US".into(), lat: 47.6215, lon: -122.3509, distance_km: None, bearing_deg: None, notes: "Structure/assembly area — not a guaranteed active emergency shelter; check local alerts.".into(), as_of: Some("2026-12-22".into()) },
    ]
}
