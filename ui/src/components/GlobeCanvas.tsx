import React, { useEffect, useRef } from "react";

export interface CoastlinePoly {
  name: string;
  points: [number, number][];
}

export interface WorldCountry {
  iso_a2: string;
  iso_a3: string;
  gec_code: string;
  name: string;
  region: string;
  capital: string;
  lat: number;
  lon: number;
  emergency_numbers: Record<string, string>;
}

export interface GeoPoi {
  id: string;
  kind: string;
  name: string;
  region: string;
  lat: number;
  lon: number;
  distance_km?: number;
  bearing_deg?: number;
  notes: string;
}

export interface GeodesicArc {
  from_label: string;
  to_label: string;
  kind: string;
  points: [number, number][];
}

interface Props {
  coastlines: CoastlinePoly[];
  countries: WorldCountry[];
  pois: GeoPoi[];
  arcs: GeodesicArc[];
  centerLat: number;
  centerLon: number;
  zoom: number;
  mode3d: boolean;
  onSelectCountry: (iso: string) => void;
  onPan: (dLat: number, dLon: number) => void;
}

export const GlobeCanvas: React.FC<Props> = ({
  coastlines,
  countries,
  pois,
  arcs,
  centerLat,
  centerLon,
  zoom,
  mode3d,
  onSelectCountry,
  onPan,
}) => {
  const ref = useRef<HTMLCanvasElement | null>(null);
  const dragging = useRef<{ x: number; y: number } | null>(null);

  const project = (
    lat: number,
    lon: number,
    w: number,
    h: number
  ): { x: number; y: number; visible: boolean } => {
    if (!mode3d) {
      const scale = zoom * (w / 360);
      const x = w / 2 + (lon - centerLon) * scale;
      const y = h / 2 - (lat - centerLat) * scale;
      return { x, y, visible: true };
    }
    const r = Math.min(w, h) * 0.43 * zoom;
    const phi = (lat * Math.PI) / 180;
    const lam = (lon * Math.PI) / 180;
    const phi0 = (centerLat * Math.PI) / 180;
    const lam0 = (centerLon * Math.PI) / 180;
    const cosC =
      Math.sin(phi0) * Math.sin(phi) +
      Math.cos(phi0) * Math.cos(phi) * Math.cos(lam - lam0);
    const x = w / 2 + r * Math.cos(phi) * Math.sin(lam - lam0);
    const y =
      h / 2 -
      r *
        (Math.cos(phi0) * Math.sin(phi) -
          Math.sin(phi0) * Math.cos(phi) * Math.cos(lam - lam0));
    return { x, y, visible: cosC >= 0 };
  };

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const dpr = window.devicePixelRatio || 1;
    const w = canvas.clientWidth || 760;
    const h = canvas.clientHeight || 460;
    canvas.width = w * dpr;
    canvas.height = h * dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    const cs = getComputedStyle(document.documentElement);
    const bg = cs.getPropertyValue("--sv-code").trim() || "#040913";
    const lineCol = cs.getPropertyValue("--sv-cat-1").trim() || "#38bdf8";
    const sigCol = cs.getPropertyValue("--sv-signal").trim() || "#e25634";
    const arcCol = cs.getPropertyValue("--sv-cat-3").trim() || "#2dd4bf";
    const okCol = cs.getPropertyValue("--sv-ok-fg").trim() || "#54c489";
    const ink = cs.getPropertyValue("--sv-code-ink").trim() || "#eef4ff";

    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, w, h);

    // Draw sphere outline & graticule
    if (mode3d) {
      const r = Math.min(w, h) * 0.43 * zoom;
      ctx.beginPath();
      ctx.arc(w / 2, h / 2, r, 0, Math.PI * 2);
      ctx.strokeStyle = "rgba(148,163,184,0.35)";
      ctx.lineWidth = 1.5;
      ctx.stroke();

      // Subtle latitude/longitude grid
      ctx.strokeStyle = "rgba(148,163,184,0.12)";
      ctx.lineWidth = 1;
      for (let lat = -60; lat <= 60; lat += 30) {
        ctx.beginPath();
        let started = false;
        for (let lon = -180; lon <= 180; lon += 6) {
          const pt = project(lat, lon, w, h);
          if (pt.visible) {
            if (!started) {
              ctx.moveTo(pt.x, pt.y);
              started = true;
            } else {
              ctx.lineTo(pt.x, pt.y);
            }
          } else {
            started = false;
          }
        }
        ctx.stroke();
      }
    } else {
      ctx.strokeStyle = "rgba(148,163,184,0.12)";
      ctx.lineWidth = 1;
      for (let lat = -60; lat <= 60; lat += 30) {
        const a = project(lat, -180, w, h);
        const b = project(lat, 180, w, h);
        ctx.beginPath();
        ctx.moveTo(a.x, a.y);
        ctx.lineTo(b.x, b.y);
        ctx.stroke();
      }
    }

    // Draw embedded Natural Earth coastlines
    ctx.strokeStyle = lineCol;
    ctx.lineWidth = 1.3;
    for (const poly of coastlines) {
      ctx.beginPath();
      let started = false;
      let prevX = 0;
      for (const [lon, lat] of poly.points) {
        const pt = project(lat, lon, w, h);
        if (pt.visible) {
          if (!started || Math.abs(pt.x - prevX) > w * 0.4) {
            ctx.moveTo(pt.x, pt.y);
            started = true;
          } else {
            ctx.lineTo(pt.x, pt.y);
          }
          prevX = pt.x;
        } else {
          started = false;
        }
      }
      ctx.stroke();
    }

    // Draw geodesic border arcs
    ctx.strokeStyle = arcCol;
    ctx.globalAlpha = 0.65;
    ctx.lineWidth = 1.1;
    for (const arc of arcs) {
      ctx.beginPath();
      let started = false;
      let prevX = 0;
      for (const [lon, lat] of arc.points) {
        const pt = project(lat, lon, w, h);
        if (pt.visible) {
          if (!started || Math.abs(pt.x - prevX) > w * 0.4) {
            ctx.moveTo(pt.x, pt.y);
            started = true;
          } else {
            ctx.lineTo(pt.x, pt.y);
          }
          prevX = pt.x;
        } else {
          started = false;
        }
      }
      ctx.stroke();
    }
    ctx.globalAlpha = 1;

    // Draw POIs (chokepoints / hospitals / water / shelters)
    for (const p of pois) {
      if (p.kind === "capital") continue;
      const pt = project(p.lat, p.lon, w, h);
      if (!pt.visible) continue;
      ctx.fillStyle = p.kind === "hospital" ? okCol : p.kind === "chokepoint" ? sigCol : arcCol;
      ctx.fillRect(pt.x - 3, pt.y - 3, 6, 6);
    }

    // Draw Factbook countries
    ctx.font = "11px ui-monospace, monospace";
    for (const c of countries) {
      const pt = project(c.lat, c.lon, w, h);
      if (!pt.visible) continue;
      ctx.beginPath();
      ctx.arc(pt.x, pt.y, 4, 0, Math.PI * 2);
      ctx.fillStyle = sigCol;
      ctx.fill();
      ctx.fillStyle = ink;
      ctx.fillText(c.iso_a2, pt.x + 6, pt.y + 3);
    }

    // Center crosshair reticle (Holodeck tactical concept)
    ctx.strokeStyle = "rgba(255,255,255,0.28)";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(w / 2 - 10, h / 2);
    ctx.lineTo(w / 2 + 10, h / 2);
    ctx.moveTo(w / 2, h / 2 - 10);
    ctx.lineTo(w / 2, h / 2 + 10);
    ctx.stroke();

    // HUD tier label
    ctx.fillStyle = "rgba(255,255,255,0.65)";
    ctx.fillText(
      `${mode3d ? "ORBITAL GLOBE" : "2D VECTOR MAP"} · ${centerLat.toFixed(1)}°, ${centerLon.toFixed(1)}° · ZOOM ${zoom.toFixed(1)}x · OFFLINE EMBEDDED`,
      12,
      h - 12
    );
  }, [coastlines, countries, pois, arcs, centerLat, centerLon, zoom, mode3d]);

  const handleClick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const canvas = ref.current;
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    const mx = e.clientX - rect.left;
    const my = e.clientY - rect.top;
    let best: { iso: string; d: number } | null = null;
    for (const c of countries) {
      const pt = project(c.lat, c.lon, rect.width, rect.height);
      if (!pt.visible) continue;
      const d = Math.hypot(pt.x - mx, pt.y - my);
      if (d < 18 && (!best || d < best.d)) {
        best = { iso: c.iso_a2, d };
      }
    }
    if (best) onSelectCountry(best.iso);
  };

  return (
    <canvas
      ref={ref}
      className="canvas-box"
      onClick={handleClick}
      onMouseDown={(e) => {
        dragging.current = { x: e.clientX, y: e.clientY };
      }}
      onMouseUp={() => {
        dragging.current = null;
      }}
      onMouseLeave={() => {
        dragging.current = null;
      }}
      onMouseMove={(e) => {
        if (!dragging.current) return;
        const dx = e.clientX - dragging.current.x;
        const dy = e.clientY - dragging.current.y;
        dragging.current = { x: e.clientX, y: e.clientY };
        onPan(dy * 0.35, -dx * 0.45);
      }}
    />
  );
};
