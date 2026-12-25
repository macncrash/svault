import React, { useEffect, useRef, useState } from "react";
import {
  GlobeCanvas,
  CoastlinePoly,
  WorldCountry,
  GeoPoi,
  GeodesicArc,
} from "./components/GlobeCanvas";
import { GraphCanvas, GraphNode, GraphEdge } from "./components/GraphCanvas";

type ViewId =
  | "factbook"
  | "globe"
  | "graph"
  | "triples"
  | "playbooks"
  | "packs"
  | "tools"
  | "system";

interface FactbookDossier extends WorldCountry {
  population: string;
  area_km2: string;
  languages: string[];
  voltage: string;
  frequency_hz: string;
  plug_types: string[];
  climate: string;
  terrain: string;
  hazards: string[];
  borders: string[];
  chokepoints: string[];
  as_of: string;
  pack_id: string;
}

interface PackRecord {
  id: string;
  name: string;
  version: string;
  category: string;
  description: string;
  license: string;
  transport_kind: string;
  source_uri?: string;
  magnet?: string;
  trust: string;
  enabled: boolean;
  installed: boolean;
  doc_count: number;
  triple_count: number;
}

interface Triple {
  id: number;
  pack_id: string;
  subject: string;
  predicate: string;
  object: string;
  unit?: string;
  as_of?: string;
  confidence: string;
}

interface DocRecord {
  id: string;
  pack_id: string;
  kind: string;
  title: string;
  summary: string;
  body: string;
  as_of?: string;
  safety_class: string;
}

interface Citation {
  index: number;
  doc_id: string;
  pack_id: string;
  title: string;
  snippet: string;
  as_of?: string;
  safety_class: string;
}

interface ThemeSummary {
  slug: string;
  name: string;
  source: string;
  is_light: boolean;
}

async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const r = await fetch(path, {
    headers: { "Content-Type": "application/json" },
    ...init,
  });
  const data = await r.json();
  if (!r.ok) throw new Error(data.error || `HTTP ${r.status}`);
  return data;
}

export default function App() {
  const [view, setView] = useState<ViewId>("factbook");
  const [status, setStatus] = useState<any>(null);
  const [themes, setThemes] = useState<ThemeSummary[]>([]);
  const [activeTheme, setActiveTheme] = useState<string>("titanium");
  const [keymap, setKeymap] = useState<any[]>([]);

  // Data slices
  const [countries, setCountries] = useState<FactbookDossier[]>([]);
  const [selectedIso, setSelectedIso] = useState<string>("US");
  const [world, setWorld] = useState<{
    coastlines: CoastlinePoly[];
    countries: WorldCountry[];
    pois: GeoPoi[];
    arcs: GeodesicArc[];
  }>({ coastlines: [], countries: [], pois: [], arcs: [] });
  const [globeLat, setGlobeLat] = useState(25);
  const [globeLon, setGlobeLon] = useState(-35);
  const [globeZoom, setGlobeZoom] = useState(1.0);
  const [mode3d, setMode3d] = useState(true);
  const [poiKind, setPoiKind] = useState<string>("");

  const [graph, setGraph] = useState<{
    nodes: GraphNode[];
    edges: GraphEdge[];
    total_nodes: number;
    total_edges: number;
    clusters: number;
  }>({ nodes: [], edges: [], total_nodes: 0, total_edges: 0, clusters: 0 });
  const [selNode, setSelNode] = useState<GraphNode | null>(null);

  const [triples, setTriples] = useState<Triple[]>([]);
  const [tSub, setTSub] = useState("");
  const [tPred, setTPred] = useState("");
  const [tObj, setTObj] = useState("");

  const [docs, setDocs] = useState<DocRecord[]>([]);
  const [selDoc, setSelDoc] = useState<DocRecord | null>(null);
  const [radio, setRadio] = useState<any[]>([]);
  const [exportMsg, setExportMsg] = useState<string>("");

  const [packs, setPacks] = useState<PackRecord[]>([]);
  const [stores, setStores] = useState<any[]>([]);
  const [importPath, setImportPath] = useState("");
  const [importName, setImportName] = useState("");
  const [importMsg, setImportMsg] = useState("");
  const [extId, setExtId] = useState("");
  const [extName, setExtName] = useState("");
  const [extMagnet, setExtMagnet] = useState("");
  const [extUrl, setExtUrl] = useState("");
  const [storeToml, setStoreToml] = useState("");

  // Search & Chat
  const [searchQ, setSearchQ] = useState("");
  const [searchRes, setSearchRes] = useState<any>(null);
  const searchInputRef = useRef<HTMLInputElement | null>(null);

  const [chatOpen, setChatOpen] = useState(false);
  const [chatInput, setChatInput] = useState("");
  const [chatHistory, setChatHistory] = useState<
    { role: "user" | "assistant"; content: string; mode?: string; model?: string; citations?: Citation[]; notice?: string }[]
  >([]);
  const [chatBusy, setChatBusy] = useState(false);

  // LLM config
  const [llmMode, setLlmMode] = useState("none");
  const [llmUrl, setLlmUrl] = useState("http://127.0.0.1:11434");
  const [llmModel, setLlmModel] = useState("");
  const [llmModels, setLlmModels] = useState<string[]>([]);
  const [llmStatus, setLlmStatus] = useState("");

  // Offline analyzer
  const [anKind, setAnKind] = useState("leak_scan");
  const [anInput, setAnInput] = useState("Authorization: Bearer exampletokenvalue12345 key=sk-demo0000000000000000");
  const [anRes, setAnRes] = useState<any>(null);

  // Approvals & Overlays
  const [approvals, setApprovals] = useState<any[]>([]);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [paletteQ, setPaletteQ] = useState("");
  const [helpOpen, setHelpOpen] = useState(false);
  const [toast, setToast] = useState<string>("");
  const pendingChord = useRef<string | null>(null);

  const flash = (msg: string) => {
    setToast(msg);
    setTimeout(() => setToast(""), 4000);
  };

  const refreshAll = async () => {
    try {
      const [st, th, km, fb, wd, gr, tr, dc, pk, sto, rd, ap] = await Promise.all([
        api<any>("/api/status"),
        api<any>("/api/themes"),
        api<any[]>("/api/keymap"),
        api<FactbookDossier[]>("/api/factbook"),
        api<any>("/api/geo/world"),
        api<any>("/api/graph"),
        api<Triple[]>("/api/triples?limit=80"),
        api<DocRecord[]>("/api/docs"),
        api<PackRecord[]>("/api/packs"),
        api<any[]>("/api/packs/store"),
        api<any[]>("/api/radio"),
        api<any[]>("/api/approvals"),
      ]);
      setStatus(st);
      setThemes(th.themes || []);
      setActiveTheme(th.active?.slug || "titanium");
      setKeymap(km);
      setCountries(fb);
      setWorld(wd);
      setGraph(gr);
      setTriples(tr);
      setDocs(dc);
      if (!selDoc && dc.length > 0) {
        setSelDoc(dc.find((d) => d.kind === "card" || d.kind === "playbook") || dc[0]);
      }
      setPacks(pk);
      setStores(sto);
      setRadio(rd);
      setApprovals(ap);
      if (st?.llm) {
        setLlmMode(st.llm.mode);
        setLlmUrl(st.llm.base_url || "http://127.0.0.1:11434");
        setLlmModel(st.llm.model || "");
        setLlmModels(st.llm.available_models || []);
      }
    } catch (e: any) {
      flash(`Load error: ${e.message}`);
    }
  };

  useEffect(() => {
    refreshAll();
  }, []);

  const switchTheme = async (slug: string) => {
    try {
      await api("/api/themes", { method: "POST", body: JSON.stringify({ slug }) });
      setActiveTheme(slug);
      const link = document.getElementById("svault-theme-css") as HTMLLinkElement | null;
      if (link) link.href = `/theme.css?t=${Date.now()}`;
      flash(`Theme switched to ${slug}`);
    } catch (e: any) {
      flash(e.message);
    }
  };

  // 100% Keyboard-Only Control (Omarchy / Hyprland safe — zero Super collisions, modal Insert isolation)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inInput =
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable);

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPaletteOpen((v) => !v);
        setPaletteQ("");
        return;
      }

      if (e.key === "Escape") {
        setPaletteOpen(false);
        setHelpOpen(false);
        if (inInput && target) target.blur();
        pendingChord.current = null;
        return;
      }

      if (inInput) return;

      if (pendingChord.current) {
        const chord = `${pendingChord.current}${e.key.toLowerCase()}`;
        pendingChord.current = null;
        e.preventDefault();
        if (chord === "gf") setView("factbook");
        else if (chord === "gm") setView("globe");
        else if (chord === "gg") setView("graph");
        else if (chord === "gt") setView("triples");
        else if (chord === "gp") setView("playbooks");
        else if (chord === "gl") setView("packs");
        else if (chord === "go") setView("tools");
        else if (chord === "gs") setView("system");
        else if (chord === "gc") setChatOpen((v) => !v);
        else if (chord === "ee") {
          setView("factbook");
          flash("EMERGENCY: Country emergency numbers active");
        } else if (chord === "eh") {
          setView("globe");
          setPoiKind("hospital");
          flash("EMERGENCY: Filtered to Hospitals");
        } else if (chord === "ew") {
          setView("playbooks");
          const wc = docs.find((d) => d.id === "card:water-disinfection");
          if (wc) setSelDoc(wc);
          flash("EMERGENCY: Water Disinfection Reference Card");
        } else if (chord === "es") {
          setView("globe");
          setPoiKind("shelter");
          flash("EMERGENCY: Filtered to Shelters / Assembly Areas");
        }
        return;
      }

      if (e.key === "g" || e.key === "e") {
        pendingChord.current = e.key;
        return;
      }
      if (e.key === ":") {
        e.preventDefault();
        setPaletteOpen(true);
        setPaletteQ("");
      } else if (e.key === "/") {
        e.preventDefault();
        searchInputRef.current?.focus();
      } else if (e.key === "?") {
        setHelpOpen((v) => !v);
      } else if (e.key === "T") {
        if (themes.length > 0) {
          const i = themes.findIndex((t) => t.slug === activeTheme);
          const next = themes[(i + 1) % themes.length];
          switchTheme(next.slug);
        }
      } else if (view === "globe") {
        if (e.key === "h") setGlobeLon((v) => v - 15);
        else if (e.key === "l") setGlobeLon((v) => v + 15);
        else if (e.key === "j") setGlobeLat((v) => Math.max(-75, v - 10));
        else if (e.key === "k") setGlobeLat((v) => Math.min(75, v + 10));
        else if (e.key === "p") setMode3d((v) => !v);
        else if (e.key === "+" || e.key === "=") setGlobeZoom((z) => Math.min(4, z + 0.25));
        else if (e.key === "-") setGlobeZoom((z) => Math.max(0.6, z - 0.25));
        else if (e.key === "0") {
          setGlobeLat(25);
          setGlobeLon(-35);
          setGlobeZoom(1);
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [themes, activeTheme, view, docs]);

  const runSearch = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!searchQ.trim()) return;
    try {
      const res = await api<any>(`/api/search?q=${encodeURIComponent(searchQ)}&limit=10`);
      setSearchRes(res);
    } catch (err: any) {
      flash(err.message);
    }
  };

  const runTripleQuery = async () => {
    const p = new URLSearchParams();
    if (tSub) p.set("s", tSub);
    if (tPred) p.set("p", tPred);
    if (tObj) p.set("o", tObj);
    p.set("limit", "100");
    const list = await api<Triple[]>(`/api/triples?${p.toString()}`);
    setTriples(list);
  };

  const sendChat = async (e: React.FormEvent) => {
    e.preventDefault();
    const q = chatInput.trim();
    if (!q || chatBusy) return;
    setChatInput("");
    setChatBusy(true);
    const nextHist = [...chatHistory, { role: "user" as const, content: q }];
    setChatHistory(nextHist);
    try {
      const res = await api<any>("/api/ask", {
        method: "POST",
        body: JSON.stringify({
          question: q,
          history: nextHist.map((m) => ({ role: m.role, content: m.content })),
        }),
      });
      setChatHistory([
        ...nextHist,
        {
          role: "assistant",
          content: res.answer,
          mode: res.mode,
          model: res.model,
          citations: res.citations,
          notice: res.notice,
        },
      ]);
    } catch (err: any) {
      setChatHistory([...nextHist, { role: "assistant", content: `Error: ${err.message}` }]);
    } finally {
      setChatBusy(false);
    }
  };

  const saveLlm = async (override?: { mode: string; base_url: string; model?: string }) => {
    try {
      const body = override || { mode: llmMode, base_url: llmUrl, model: llmModel };
      const cfg = await api<any>("/api/llm/config", {
        method: "POST",
        body: JSON.stringify(body),
      });
      setLlmMode(cfg.mode);
      setLlmUrl(cfg.base_url);
      setLlmModel(cfg.model);
      if (cfg.mode !== "none") {
        const disc = await api<any>("/api/llm/discover", { method: "POST" });
        setLlmModels(disc.models || []);
        if (!cfg.model && disc.models?.length) {
          setLlmModel(disc.models[0]);
        }
        setLlmStatus(`Connected: ${(disc.models || []).length} models discovered`);
      } else {
        setLlmStatus("Offline Deterministic (No-AI) mode active");
      }
      refreshAll();
    } catch (e: any) {
      setLlmStatus(`Error: ${e.message}`);
    }
  };

  const currentCountry =
    countries.find((c) => c.iso_a2 === selectedIso) || countries[0] || null;

  const navItems: { id: ViewId; label: string; chord: string }[] = [
    { id: "factbook", label: "World Factbook", chord: "gf" },
    { id: "globe", label: "3D Globe & Map", chord: "gm" },
    { id: "graph", label: "Knowledge Graph", chord: "gg" },
    { id: "triples", label: "Ternary Triples", chord: "gt" },
    { id: "playbooks", label: "Playbooks & Export", chord: "gp" },
    { id: "packs", label: "Pack Store / Builder", chord: "gl" },
    { id: "tools", label: "Offline Intel Tools", chord: "go" },
    { id: "system", label: "System & Themes", chord: "gs" },
  ];

  const filteredPois = poiKind
    ? world.pois.filter((p) => p.kind === poiKind)
    : world.pois;

  return (
    <div className="shell">
      {/* Left Machined Navigation Rail */}
      <aside className="rail">
        <div className="rail-brand">
          <h1>
            <span>SVAULT</span>
            <span className="kbd">v0.1</span>
          </h1>
          <div className="rail-sub">Offline Factbook · Graph · Vault</div>
        </div>

        <nav style={{ display: "flex", flexDirection: "column", gap: 3 }}>
          {navItems.map((n) => (
            <button
              key={n.id}
              className={`nav-btn ${view === n.id ? "active" : ""}`}
              onClick={() => setView(n.id)}
            >
              <span>{n.label}</span>
              <span className="kbd">{n.chord}</span>
            </button>
          ))}
        </nav>

        <div style={{ marginTop: "auto", display: "flex", flexDirection: "column", gap: 6, paddingTop: 10, borderTop: "1px solid var(--sv-rail-border)" }}>
          <button className="btn btn-primary" onClick={() => setChatOpen(true)}>
            Agentic Copilot <span className="kbd" style={{ marginLeft: 6 }}>gc</span>
          </button>
          <button className="nav-btn" onClick={() => setPaletteOpen(true)}>
            <span>Command Palette</span>
            <span className="kbd">Ctrl+K</span>
          </button>
          <div className="rail-sub mono">
            {status
              ? `${status.stats.docs_total} docs · ${status.stats.triples_total} triples · ${status.stats.graph_nodes} nodes`
              : "loading vault..."}
          </div>
        </div>
      </aside>

      {/* Main Content Column */}
      <div className="main-col">
        <header className="topbar">
          <form onSubmit={runSearch} style={{ display: "flex", flex: 1, gap: 6 }}>
            <input
              ref={searchInputRef}
              className="search-input"
              placeholder="Search Factbook, Playbooks, Ternary Triples & Graph... (press /)"
              value={searchQ}
              onChange={(e) => setSearchQ(e.target.value)}
            />
            <button type="submit" className="btn btn-primary">Search</button>
            {searchRes && (
              <button type="button" className="btn" onClick={() => setSearchRes(null)}>
                Clear
              </button>
            )}
          </form>

          <span className={`pill ${status?.network?.switch === "online" ? "pill-warn" : "pill-ok"}`}>
            {status?.network?.switch === "online" ? "ONLINE" : "AIR-GAP"}
          </span>
          <span className="pill mono">
            {status?.llm?.mode === "none"
              ? "NO-AI"
              : `${status?.llm?.mode?.toUpperCase()}: ${status?.llm?.model || "auto"}`}
          </span>
          <button
            className="btn"
            onClick={() => {
              const i = themes.findIndex((t) => t.slug === activeTheme);
              if (themes.length) switchTheme(themes[(i + 1) % themes.length].slug);
            }}
            title="Cycle theme (Shift+T)"
          >
            Theme: {activeTheme}
          </button>
        </header>

        <main className="workspace">
          {toast && (
            <div className="panel" style={{ borderColor: "var(--sv-signal)", background: "var(--sv-signal-soft)" }}>
              <strong>{toast}</strong>
            </div>
          )}

          {/* Hybrid Search Overlay Results */}
          {searchRes && (
            <div className="panel">
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <h2>Hybrid Search Results: “{searchRes.query}”</h2>
                <button className="btn" onClick={() => setSearchRes(null)}>Close</button>
              </div>
              {searchRes.notice && (
                <div className="pill pill-crit" style={{ marginBottom: 8, display: "block" }}>
                  {searchRes.notice}
                </div>
              )}
              <div className="grid-equal">
                <div>
                  <h3>Indexed Passages ({searchRes.citations.length})</h3>
                  {searchRes.citations.map((c: Citation) => (
                    <div key={c.doc_id + c.index} className="list-row" style={{ marginBottom: 6 }}>
                      <strong>[{c.index}] {c.title}</strong>{" "}
                      <span className="pill mono">{c.pack_id}</span>
                      <div style={{ fontSize: 12, marginTop: 4, color: "var(--sv-ink-2)" }}>
                        {c.snippet}
                      </div>
                    </div>
                  ))}
                </div>
                <div>
                  <h3>Ternary Triples ({searchRes.triples.length})</h3>
                  <table className="data-tbl mono">
                    <thead>
                      <tr><th>Subject</th><th>Predicate</th><th>Object</th></tr>
                    </thead>
                    <tbody>
                      {searchRes.triples.slice(0, 15).map((t: Triple) => (
                        <tr key={t.id}>
                          <td>{t.subject}</td><td>{t.predicate}</td><td>{t.object}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            </div>
          )}

          {/* VIEW 1: CIA WORLD FACTBOOK */}
          {view === "factbook" && (
            <div className="grid-2">
              <div className="panel">
                <h2>World Factbook ({countries.length})</h2>
                <div className="list-scroll">
                  {countries.map((c) => (
                    <button
                      key={c.iso_a2}
                      className={`list-row ${c.iso_a2 === currentCountry?.iso_a2 ? "selected" : ""}`}
                      onClick={() => setSelectedIso(c.iso_a2)}
                    >
                      <div style={{ display: "flex", justifyContent: "space-between" }}>
                        <strong>{c.name}</strong>
                        <span className="mono">{c.iso_a2} / GEC {c.gec_code}</span>
                      </div>
                      <div style={{ fontSize: 11, color: "var(--sv-ink-3)" }}>
                        {c.region} · {c.capital}
                      </div>
                    </button>
                  ))}
                </div>
              </div>

              <div className="panel" style={{ overflow: "auto" }}>
                {currentCountry ? (
                  <>
                    <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 8 }}>
                      <div>
                        <h2 style={{ fontSize: 19, margin: 0 }}>{currentCountry.name}</h2>
                        <div className="mono" style={{ fontSize: 11.5, color: "var(--sv-ink-3)" }}>
                          ISO {currentCountry.iso_a2}/{currentCountry.iso_a3} · Factbook GEC {currentCountry.gec_code} · Capital: {currentCountry.capital} · As of {currentCountry.as_of}
                        </div>
                      </div>
                      <button
                        className="btn btn-primary"
                        onClick={() => {
                          setGlobeLat(currentCountry.lat);
                          setGlobeLon(currentCountry.lon);
                          setGlobeZoom(1.6);
                          setView("globe");
                        }}
                      >
                        Fly to on Globe
                      </button>
                    </div>

                    <div className="grid-equal" style={{ marginTop: 12 }}>
                      <div className="panel" style={{ background: "var(--sv-well)" }}>
                        <h3>Emergency Numbers</h3>
                        {Object.entries(currentCountry.emergency_numbers).map(([k, v]) => (
                          <div key={k} className="mono" style={{ fontSize: 13 }}>
                            <strong>{k.toUpperCase()}:</strong> {v}
                          </div>
                        ))}
                      </div>
                      <div className="panel" style={{ background: "var(--sv-well)" }}>
                        <h3>Power &amp; Infrastructure</h3>
                        <div className="mono">
                          {currentCountry.voltage} @ {currentCountry.frequency_hz} · Plugs: {currentCountry.plug_types.join(", ")}
                        </div>
                        <div style={{ marginTop: 4 }}>
                          Pop: <strong>{currentCountry.population}</strong> · Area: <strong>{currentCountry.area_km2} km²</strong>
                        </div>
                      </div>
                    </div>

                    <div style={{ marginTop: 12 }}>
                      <p><strong>Languages:</strong> {currentCountry.languages.join(", ")}</p>
                      <p><strong>Climate:</strong> {currentCountry.climate}</p>
                      <p><strong>Terrain:</strong> {currentCountry.terrain}</p>
                      <p><strong>Hazards:</strong> {currentCountry.hazards.map((h) => <span key={h} className="pill pill-warn" style={{ marginRight: 5 }}>{h}</span>)}</p>
                      <p><strong>Borders:</strong> {currentCountry.borders.length ? currentCountry.borders.join(", ") : "Island / Maritime"}</p>
                      <p><strong>Strategic Chokepoints:</strong> {currentCountry.chokepoints.join(", ")}</p>
                    </div>
                  </>
                ) : (
                  <p>No Factbook dossiers enabled. Enable a Factbook pack in Pack Store.</p>
                )}
              </div>
            </div>
          )}

          {/* VIEW 2: 3D GLOBE & 2D MAP */}
          {view === "globe" && (
            <div className="grid-2" style={{ gridTemplateColumns: "1fr 330px" }}>
              <div className="panel">
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 8 }}>
                  <h2>Offline {mode3d ? "3D Orthographic Globe" : "2D Vector Map"} (Click country for Factbook · hjkl pan · p toggle)</h2>
                  <div style={{ display: "flex", gap: 6 }}>
                    <button className="btn" onClick={() => setMode3d((v) => !v)}>
                      {mode3d ? "Switch to 2D" : "Switch to 3D Globe"}
                    </button>
                    <button className="btn" onClick={() => setGlobeZoom((z) => Math.min(4, z + 0.3))}>+</button>
                    <button className="btn" onClick={() => setGlobeZoom((z) => Math.max(0.6, z - 0.3))}>-</button>
                    <button className="btn" onClick={() => { setGlobeLat(25); setGlobeLon(-35); setGlobeZoom(1); }}>Reset</button>
                  </div>
                </div>
                <GlobeCanvas
                  coastlines={world.coastlines}
                  countries={world.countries}
                  pois={filteredPois}
                  arcs={world.arcs}
                  centerLat={globeLat}
                  centerLon={globeLon}
                  zoom={globeZoom}
                  mode3d={mode3d}
                  onSelectCountry={(iso) => {
                    setSelectedIso(iso);
                    setView("factbook");
                  }}
                  onPan={(dLat, dLon) => {
                    setGlobeLat((v) => Math.max(-75, Math.min(75, v + dLat)));
                    setGlobeLon((v) => v + dLon);
                  }}
                />
              </div>

              <div className="panel">
                <h2>POIs &amp; Strategic Chokepoints</h2>
                <div style={{ display: "flex", gap: 4, flexWrap: "wrap", marginBottom: 8 }}>
                  {["", "hospital", "water", "shelter", "chokepoint"].map((k) => (
                    <button
                      key={k || "all"}
                      className={`btn ${poiKind === k ? "btn-primary" : ""}`}
                      onClick={() => setPoiKind(k)}
                    >
                      {k || "All"}
                    </button>
                  ))}
                </div>
                <div className="list-scroll">
                  {filteredPois.map((p) => (
                    <button
                      key={p.id}
                      className="list-row"
                      onClick={() => {
                        setGlobeLat(p.lat);
                        setGlobeLon(p.lon);
                        setGlobeZoom(1.8);
                      }}
                    >
                      <div>
                        <span className="pill mono">{p.kind}</span> <strong>{p.name}</strong>
                      </div>
                      <div className="mono" style={{ fontSize: 11, color: "var(--sv-ink-3)", marginTop: 3 }}>
                        {p.lat.toFixed(2)}, {p.lon.toFixed(2)} · {p.region}
                      </div>
                      <div style={{ fontSize: 11.5, color: "var(--sv-ink-2)", marginTop: 2 }}>{p.notes}</div>
                    </button>
                  ))}
                </div>
              </div>
            </div>
          )}

          {/* VIEW 3: KNOWLEDGE GRAPH */}
          {view === "graph" && (
            <div className="grid-2" style={{ gridTemplateColumns: "1fr 310px" }}>
              <div className="panel">
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 8 }}>
                  <h2>Property Knowledge Graph ({graph.total_nodes} nodes · {graph.total_edges} edges · {graph.clusters} Louvain clusters)</h2>
                  <button className="btn" onClick={() => refreshAll()}>Refresh CSR</button>
                </div>
                <GraphCanvas
                  nodes={graph.nodes}
                  edges={graph.edges}
                  selectedId={selNode?.id || null}
                  onSelect={(n) => setSelNode(n)}
                />
              </div>
              <div className="panel">
                <h2>Node Inspector</h2>
                {selNode ? (
                  <>
                    <div className="mono" style={{ fontSize: 11, color: "var(--sv-ink-3)" }}>{selNode.id}</div>
                    <h3 style={{ marginTop: 4 }}>{selNode.label}</h3>
                    <p>Kind: <span className="pill mono">{selNode.kind}</span> · Cluster #{selNode.cluster} · Degree {selNode.degree}</p>
                    <p>Pack: <span className="mono">{selNode.pack_id}</span></p>
                    {selNode.lat != null && selNode.lon != null && (
                      <button
                        className="btn btn-primary"
                        onClick={() => {
                          setGlobeLat(selNode.lat!);
                          setGlobeLon(selNode.lon!);
                          setGlobeZoom(1.6);
                          setView("globe");
                        }}
                      >
                        Locate on Globe
                      </button>
                    )}
                    <button
                      className="btn"
                      style={{ marginLeft: 6 }}
                      onClick={() => {
                        setTSub(selNode.key);
                        setView("triples");
                      }}
                    >
                      View Triples
                    </button>
                  </>
                ) : (
                  <p>Click any node in the graph to inspect its metadata, cluster, and triples.</p>
                )}
              </div>
            </div>
          )}

          {/* VIEW 4: TERNARY TRIPLE INDEX (SPO / POS / OSP) */}
          {view === "triples" && (
            <div className="panel">
              <h2>Format-Agnostic Ternary Triple Index (SPO / POS / OSP)</h2>
              <p style={{ color: "var(--sv-ink-2)", marginTop: 0 }}>
                Every imported Parquet, JSONL, CSV, Markdown, Factbook, or ZIM pack automatically normalizes into indexed <code>(Subject, Predicate, Object)</code> triples.
              </p>
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr auto", gap: 8, marginBottom: 10 }}>
                <input className="input-field" placeholder="Subject (e.g. US, 162550000Hz)" value={tSub} onChange={(e) => setTSub(e.target.value)} />
                <input className="input-field" placeholder="Predicate (e.g. emergency, BORDERS, radio)" value={tPred} onChange={(e) => setTPred(e.target.value)} />
                <input className="input-field" placeholder="Object (e.g. 911, earthquake, Tokyo)" value={tObj} onChange={(e) => setTObj(e.target.value)} />
                <button className="btn btn-primary" onClick={runTripleQuery}>Query SPO/POS/OSP</button>
              </div>
              <div className="list-scroll">
                <table className="data-tbl mono">
                  <thead>
                    <tr><th>Subject</th><th>Predicate</th><th>Object</th><th>Pack</th><th>Confidence</th></tr>
                  </thead>
                  <tbody>
                    {triples.map((t) => (
                      <tr key={t.id}>
                        <td><strong>{t.subject}</strong></td>
                        <td>{t.predicate}</td>
                        <td>{t.object}{t.unit ? ` ${t.unit}` : ""}</td>
                        <td>{t.pack_id}</td>
                        <td><span className="pill">{t.confidence}</span></td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          )}

          {/* VIEW 5: PLAYBOOKS, RADIO & ZERO-COMPUTE EXPORTS */}
          {view === "playbooks" && (
            <div className="grid-2">
              <div className="panel">
                <h2>Action Cards &amp; Playbooks</h2>
                <div className="list-scroll" style={{ maxHeight: "42vh" }}>
                  {docs
                    .filter((d) => d.kind !== "factbook")
                    .map((d) => (
                      <button
                        key={d.id}
                        className={`list-row ${selDoc?.id === d.id ? "selected" : ""}`}
                        onClick={() => setSelDoc(d)}
                      >
                        <strong>{d.title}</strong>
                        <div style={{ fontSize: 11, color: "var(--sv-ink-3)" }}>
                          {d.kind} · {d.safety_class} · {d.pack_id}
                        </div>
                      </button>
                    ))}
                </div>
                <h3 style={{ marginTop: 14 }}>Zero-Compute Disaster Exports</h3>
                <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                  {[
                    ["zero_js_static", "Export Zero-JS <details> Optical/USB HTML"],
                    ["manila_envelope", "Export Printable Manila Envelope (@media print)"],
                    ["chirp_csv", "Export Safe Receive-Only CHIRP Radio CSV"],
                  ].map(([kind, label]) => (
                    <button
                      key={kind}
                      className="btn"
                      onClick={async () => {
                        try {
                          const r = await api<any>("/api/export", {
                            method: "POST",
                            body: JSON.stringify({ kind }),
                          });
                          setExportMsg(`Exported ${r.kind} -> ${r.output_path} (SHA-256: ${r.sha256.slice(0, 16)}…)`);
                        } catch (e: any) {
                          setExportMsg(`Export failed: ${e.message}`);
                        }
                      }}
                    >
                      {label}
                    </button>
                  ))}
                  {exportMsg && <div className="code-block mono">{exportMsg}</div>}
                </div>
              </div>

              <div className="panel" style={{ overflow: "auto" }}>
                {selDoc ? (
                  <>
                    <h2>{selDoc.title}</h2>
                    <div className="mono" style={{ fontSize: 11, color: "var(--sv-ink-3)", marginBottom: 8 }}>
                      ID: {selDoc.id} · Pack: {selDoc.pack_id} · Class: {selDoc.safety_class} · As of: {selDoc.as_of || "undated"}
                    </div>
                    <pre className="code-block">{selDoc.body}</pre>
                  </>
                ) : (
                  <p>Select a playbook or card.</p>
                )}
                <h3 style={{ marginTop: 14 }}>Receive-Only Safe Radio Frequency Table (Indexed by Hz)</h3>
                <table className="data-tbl mono">
                  <thead>
                    <tr><th>MHz</th><th>Service</th><th>Label</th><th>CHIRP TX</th></tr>
                  </thead>
                  <tbody>
                    {radio.map((r) => (
                      <tr key={r.freq_hz}>
                        <td>{r.freq_mhz}</td>
                        <td>{r.service}</td>
                        <td>{r.label}</td>
                        <td>{r.tx_allowed ? "Licensed" : "Duplex=off (RX Only)"}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          )}

          {/* VIEW 6: PACK STORE & VAULT BUILDER */}
          {view === "packs" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
              <div className="panel">
                <h2>Vault Configurator — Installed Knowledge Packs ({packs.length})</h2>
                <p style={{ color: "var(--sv-ink-2)", marginTop: 0 }}>
                  Pick and choose which packs are active in your offline FTS5 + Ternary Triple Index + Property Graph. SVault is a neutral tool—import any local Parquet, JSONL, CSV, Markdown, ZIM, or third-party torrent/magnet catalog.
                </p>
                <table className="data-tbl">
                  <thead>
                    <tr><th>Active</th><th>Pack</th><th>Category</th><th>Transport</th><th>Docs / Triples</th><th>Trust</th></tr>
                  </thead>
                  <tbody>
                    {packs.map((p) => (
                      <tr key={p.id}>
                        <td>
                          <input
                            type="checkbox"
                            checked={p.enabled}
                            onChange={async (e) => {
                              await api("/api/packs/toggle", {
                                method: "POST",
                                body: JSON.stringify({ id: p.id, enabled: e.target.checked }),
                              });
                              refreshAll();
                            }}
                          />
                        </td>
                        <td>
                          <strong>{p.name}</strong>
                          <div style={{ fontSize: 11, color: "var(--sv-ink-3)" }}>{p.description}</div>
                          {p.magnet && <div className="mono" style={{ fontSize: 10.5 }}>{p.magnet.slice(0, 72)}…</div>}
                        </td>
                        <td className="mono">{p.category}</td>
                        <td className="mono">{p.transport_kind}</td>
                        <td className="mono">{p.doc_count} / {p.triple_count}</td>
                        <td><span className="pill mono">{p.trust}</span></td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>

              <div className="grid-equal">
                <div className="panel">
                  <h3>Import Local Data Into Ternary Index (Parquet / JSONL / CSV / MD / ZIM / pack.toml)</h3>
                  <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                    <input
                      className="input-field mono"
                      placeholder="/path/to/dataset.parquet or /path/to/pack-folder"
                      value={importPath}
                      onChange={(e) => setImportPath(e.target.value)}
                    />
                    <input
                      className="input-field"
                      placeholder="Optional pack display name"
                      value={importName}
                      onChange={(e) => setImportName(e.target.value)}
                    />
                    <button
                      className="btn btn-primary"
                      onClick={async () => {
                        try {
                          const rep = await api<any>("/api/packs/import", {
                            method: "POST",
                            body: JSON.stringify({
                              path: importPath,
                              name: importName || undefined,
                            }),
                          });
                          setImportMsg(
                            `Imported '${rep.pack_id}': ${rep.files_processed} files, ${rep.docs_added} docs, ${rep.triples_added} triples, ${rep.nodes_added} graph nodes!`
                          );
                          refreshAll();
                        } catch (e: any) {
                          setImportMsg(`Import failed: ${e.message}`);
                        }
                      }}
                    >
                      Compile &amp; Index Into Offline Vault
                    </button>
                    {importMsg && <div className="code-block mono">{importMsg}</div>}
                  </div>
                </div>

                <div className="panel">
                  <h3>Register Third-Party Torrent / Magnet / HTTPS Pack</h3>
                  <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                    <input className="input-field mono" placeholder="pack-id (e.g. my-parquet-wiki)" value={extId} onChange={(e) => setExtId(e.target.value)} />
                    <input className="input-field" placeholder="Pack Name" value={extName} onChange={(e) => setExtName(e.target.value)} />
                    <input className="input-field mono" placeholder="magnet:?xt=urn:btih:... (optional)" value={extMagnet} onChange={(e) => setExtMagnet(e.target.value)} />
                    <input className="input-field mono" placeholder="https://.../pack.toml or .torrent URL (optional)" value={extUrl} onChange={(e) => setExtUrl(e.target.value)} />
                    <button
                      className="btn btn-primary"
                      onClick={async () => {
                        try {
                          await api("/api/packs/register", {
                            method: "POST",
                            body: JSON.stringify({
                              id: extId || `pack-${Date.now()}`,
                              name: extName || extId || "Custom Pack",
                              category: "custom",
                              version: "1.0.0",
                              description: "Third-party user-registered pack",
                              license: "User-Provided",
                              magnet: extMagnet || null,
                              manifest_url: extUrl || null,
                            }),
                          });
                          flash("Registered external pack entry in Pack Store");
                          setExtId(""); setExtName(""); setExtMagnet(""); setExtUrl("");
                          refreshAll();
                        } catch (e: any) {
                          flash(e.message);
                        }
                      }}
                    >
                      Add to Pack Store
                    </button>
                  </div>
                </div>
              </div>

              <div className="panel">
                <h3>Third-Party Pack Store Catalogs (`svault-store/1` TOML)</h3>
                {stores.map((s: any) => (
                  <div key={s.store_id} style={{ marginBottom: 10 }}>
                    <strong>{s.name}</strong> <span className="mono">({s.store_id} · {s.packs?.length || 0} packs)</span>
                  </div>
                ))}
                <textarea
                  className="input-field mono"
                  rows={4}
                  placeholder="Paste a third-party store.toml catalog here to subscribe..."
                  value={storeToml}
                  onChange={(e) => setStoreToml(e.target.value)}
                />
                <button
                  className="btn"
                  style={{ marginTop: 6 }}
                  onClick={async () => {
                    try {
                      await api("/api/packs/store", {
                        method: "POST",
                        body: JSON.stringify({ toml: storeToml }),
                      });
                      setStoreToml("");
                      flash("Subscribed to third-party Pack Store catalog");
                      refreshAll();
                    } catch (e: any) {
                      flash(e.message);
                    }
                  }}
                >
                  Subscribe Store Catalog TOML
                </button>
              </div>
            </div>
          )}

          {/* VIEW 7: OFFLINE INTEL TOOLS (FREEZE-INSPIRED) */}
          {view === "tools" && (
            <div className="panel">
              <h2>Strictly-Offline DFIR &amp; OSINT Utility Analyzers (Zero Network Syscalls)</h2>
              <div style={{ display: "flex", gap: 6, marginBottom: 8 }}>
                {["leak_scan", "email_header", "codec_kit"].map((k) => (
                  <button
                    key={k}
                    className={`btn ${anKind === k ? "btn-primary" : ""}`}
                    onClick={() => setAnKind(k)}
                  >
                    {k}
                  </button>
                ))}
              </div>
              <textarea
                className="input-field mono"
                rows={5}
                value={anInput}
                onChange={(e) => setAnInput(e.target.value)}
              />
              <button
                className="btn btn-primary"
                style={{ marginTop: 8 }}
                onClick={async () => {
                  const res = await api<any>("/api/analyze", {
                    method: "POST",
                    body: JSON.stringify({ analyzer: anKind, input: anInput }),
                  });
                  setAnRes(res);
                }}
              >
                Run Offline Analyzer
              </button>
              {anRes && (
                <div style={{ marginTop: 10 }}>
                  <div>
                    Verdict: <span className="pill pill-warn mono">{anRes.verdict}</span> · Network used: <strong>false</strong>
                  </div>
                  <ul>
                    {anRes.findings.map((f: string, idx: number) => (
                      <li key={idx} className="mono">{f}</li>
                    ))}
                  </ul>
                  <pre className="code-block">{anRes.redacted_preview}</pre>
                </div>
              )}
            </div>
          )}

          {/* VIEW 8: SYSTEM, THEMES (OMARCHY), LOCAL AI & APPROVALS */}
          {view === "system" && (
            <div className="grid-equal">
              <div className="panel">
                <h2>Local &amp; BYO AI Backend Router</h2>
                <p style={{ color: "var(--sv-ink-2)", marginTop: 0 }}>
                  Critical medical, edibility, and chemical-dosing queries always remain verbatim-only regardless of LLM backend.
                </p>
                <div style={{ display: "flex", gap: 6, flexWrap: "wrap", marginBottom: 8 }}>
                  {(status?.network?.pinned_llm_origins || ["http://127.0.0.1:11434", "http://127.0.0.1:8080"]).map((origin: string) => (
                    <button
                      key={origin}
                      className={`btn ${llmUrl === origin && llmMode !== "none" ? "btn-primary" : ""}`}
                      onClick={() =>
                        saveLlm({
                          mode: origin.includes("127.0.0.1") ? "local" : "lan",
                          base_url: origin,
                        })
                      }
                    >
                      Use {origin.replace(/^https?:\/\//, "")}
                    </button>
                  ))}
                  <button
                    className={`btn ${llmMode === "none" ? "btn-primary" : ""}`}
                    onClick={() =>
                      saveLlm({ mode: "none", base_url: "http://127.0.0.1:11434" })
                    }
                  >
                    No-AI Deterministic
                  </button>
                </div>

                <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                  <input className="input-field mono" value={llmUrl} onChange={(e) => setLlmUrl(e.target.value)} />
                  <select className="input-field mono" value={llmModel} onChange={(e) => setLlmModel(e.target.value)}>
                    <option value="">Auto-select first discovered model</option>
                    {llmModels.map((m) => (
                      <option key={m} value={m}>{m}</option>
                    ))}
                  </select>
                  <button className="btn" onClick={() => saveLlm()}>Save &amp; Probe /v1/models</button>
                  {llmStatus && <div className="mono" style={{ fontSize: 12 }}>{llmStatus}</div>}
                </div>
              </div>

              <div className="panel">
                <h2>Theme Engine &amp; Omarchy `colors.toml` Plugins</h2>
                <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                  {themes.map((t) => (
                    <button
                      key={t.slug}
                      className={`list-row ${t.slug === activeTheme ? "selected" : ""}`}
                      onClick={() => switchTheme(t.slug)}
                    >
                      <div style={{ display: "flex", justifyContent: "space-between" }}>
                        <strong>{t.name}</strong>
                        <span className="pill mono">{t.source}</span>
                      </div>
                    </button>
                  ))}
                </div>
              </div>

              <div className="panel">
                <h2>Air-Gap Network Ceiling</h2>
                <p className="mono">
                  Startup ceiling allow_internet: <strong>{String(status?.network?.ceiling_allow_internet)}</strong>
                  <br />
                  Runtime switch: <strong>{status?.network?.switch}</strong>
                  <br />
                  Pinned Local-AI origins: {(status?.network?.pinned_llm_origins || []).join(", ")}
                </p>
                <div style={{ display: "flex", gap: 6 }}>
                  <button
                    className="btn"
                    onClick={async () => {
                      try {
                        await api("/api/network/switch", {
                          method: "POST",
                          body: JSON.stringify({ switch: "air_gap" }),
                        });
                        refreshAll();
                      } catch (e: any) {
                        flash(e.message);
                      }
                    }}
                  >
                    Force Air-Gap
                  </button>
                  <button
                    className="btn"
                    onClick={async () => {
                      try {
                        await api("/api/network/switch", {
                          method: "POST",
                          body: JSON.stringify({ switch: "online" }),
                        });
                        refreshAll();
                      } catch (e: any) {
                        flash(e.message);
                      }
                    }}
                  >
                    Enable Online Switch
                  </button>
                </div>
              </div>

              <div className="panel">
                <h2>MCP / Tool Approval Queue ({approvals.length})</h2>
                {approvals.length === 0 ? (
                  <p style={{ color: "var(--sv-ink-3)" }}>No pending mutating tool proposals.</p>
                ) : (
                  approvals.map((a) => (
                    <div key={a.id} className="list-row" style={{ marginBottom: 6 }}>
                      <strong>{a.tool}</strong> <span className="pill mono">{a.status}</span>
                      <div style={{ fontSize: 12 }}>{a.summary}</div>
                      {a.status === "pending" && (
                        <div style={{ display: "flex", gap: 6, marginTop: 6 }}>
                          <button
                            className="btn btn-primary"
                            onClick={async () => {
                              await api("/api/approvals", {
                                method: "POST",
                                body: JSON.stringify({ id: a.id, approve: true }),
                              });
                              refreshAll();
                            }}
                          >
                            Approve
                          </button>
                          <button
                            className="btn"
                            onClick={async () => {
                              await api("/api/approvals", {
                                method: "POST",
                                body: JSON.stringify({ id: a.id, approve: false }),
                              });
                              refreshAll();
                            }}
                          >
                            Reject
                          </button>
                        </div>
                      )}
                    </div>
                  ))
                )}
              </div>
            </div>
          )}
        </main>

        <footer className="status-bar mono">
          <span>
            <span className="pill pill-sig" style={{ marginRight: 8 }}>EMERGENCY: ee · eh · ew · es</span>
            <span>g[f|m|g|t|p|l|o|s|c] navigate · / search · T theme · ? help</span>
          </span>
          <span>MCP: POST /mcp · Data: {status?.data_dir || ".svault-data"}</span>
        </footer>
      </div>

      {/* Built-In / BYO Agentic Copilot Drawer */}
      {chatOpen && (
        <div className="drawer-backdrop" onClick={() => setChatOpen(false)}>
          <div className="drawer" onClick={(e) => e.stopPropagation()}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <h2 style={{ margin: 0 }}>SVault Agentic Copilot</h2>
              <div style={{ display: "flex", gap: 6 }}>
                <button
                  className="btn"
                  onClick={() => { setChatOpen(false); setView("system"); }}
                >
                  Configure LLM
                </button>
                <button className="btn" onClick={() => setChatOpen(false)}>Close (Esc)</button>
              </div>
            </div>
            <div className="list-scroll" style={{ flex: 1 }}>
              {chatHistory.length === 0 && (
                <div className="panel" style={{ background: "var(--sv-well)" }}>
                  Ask anything across your Factbook, Playbooks, Ternary Triples, and imported Parquet/ZIM packs.
                  <br />
                  <small>Critical medical/water/edibility queries stay strictly verbatim-only.</small>
                </div>
              )}
              {chatHistory.map((m, idx) => (
                <div
                  key={idx}
                  className="panel"
                  style={{
                    background: m.role === "user" ? "var(--sv-well)" : "var(--sv-surface)",
                    borderColor: m.mode === "verbatim_critical" ? "var(--sv-crit-fg)" : "var(--sv-border)",
                  }}
                >
                  <div className="mono" style={{ fontSize: 11, marginBottom: 4, color: "var(--sv-ink-3)" }}>
                    {m.role.toUpperCase()} {m.mode ? `· ${m.mode}` : ""} {m.model ? `· ${m.model}` : ""}
                  </div>
                  <div style={{ whiteSpace: "pre-wrap" }}>{m.content}</div>
                  {m.notice && (
                    <div style={{ marginTop: 6, fontSize: 11.5, color: "var(--sv-warn-fg)" }}>{m.notice}</div>
                  )}
                </div>
              ))}
            </div>
            <form onSubmit={sendChat} style={{ display: "flex", gap: 6 }}>
              <input
                className="input-field"
                placeholder="Ask SVault..."
                value={chatInput}
                onChange={(e) => setChatInput(e.target.value)}
              />
              <button className="btn btn-primary" disabled={chatBusy}>
                {chatBusy ? "..." : "Send"}
              </button>
            </form>
          </div>
        </div>
      )}

      {/* Command Palette (Ctrl+K / :) */}
      {paletteOpen && (
        <div className="modal-backdrop" onClick={() => setPaletteOpen(false)}>
          <div className="modal" onClick={(e) => e.stopPropagation()}>
            <input
              autoFocus
              className="input-field mono"
              placeholder="Type a command or view..."
              value={paletteQ}
              onChange={(e) => setPaletteQ(e.target.value)}
            />
            <div className="list-scroll" style={{ maxHeight: "50vh" }}>
              {keymap
                .filter(
                  (c) =>
                    !paletteQ ||
                    c.title.toLowerCase().includes(paletteQ.toLowerCase()) ||
                    c.description.toLowerCase().includes(paletteQ.toLowerCase())
                )
                .map((c) => (
                  <button
                    key={c.id}
                    className="list-row"
                    onClick={() => {
                      setPaletteOpen(false);
                      if (c.id === "go.factbook") setView("factbook");
                      else if (c.id === "go.globe") setView("globe");
                      else if (c.id === "go.graph") setView("graph");
                      else if (c.id === "go.triples") setView("triples");
                      else if (c.id === "go.playbooks") setView("playbooks");
                      else if (c.id === "go.packs") setView("packs");
                      else if (c.id === "go.tools") setView("tools");
                      else if (c.id === "go.system") setView("system");
                      else if (c.id === "go.chat") setChatOpen(true);
                      else if (c.id === "emerg.hospital") { setView("globe"); setPoiKind("hospital"); }
                      else if (c.id === "emerg.water") setView("playbooks");
                      else if (c.id === "emerg.numbers") setView("factbook");
                    }}
                  >
                    <div style={{ display: "flex", justifyContent: "space-between" }}>
                      <strong>{c.title}</strong>
                      <span className="kbd">{c.keys}</span>
                    </div>
                    <div style={{ fontSize: 11.5, color: "var(--sv-ink-3)" }}>{c.description}</div>
                  </button>
                ))}
            </div>
          </div>
        </div>
      )}

      {/* Keyboard Help Overlay (?) */}
      {helpOpen && (
        <div className="modal-backdrop" onClick={() => setHelpOpen(false)}>
          <div className="modal" onClick={(e) => e.stopPropagation()}>
            <div style={{ display: "flex", justifyContent: "space-between" }}>
              <h2 style={{ margin: 0 }}>Keyboard Controls (Omarchy / Zero-Mouse)</h2>
              <button className="btn" onClick={() => setHelpOpen(false)}>Close</button>
            </div>
            <table className="data-tbl mono">
              <thead><tr><th>Keys</th><th>Command</th><th>Description</th></tr></thead>
              <tbody>
                {keymap.map((c) => (
                  <tr key={c.id}><td>{c.keys}</td><td>{c.title}</td><td>{c.description}</td></tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}
    </div>
  );
}
