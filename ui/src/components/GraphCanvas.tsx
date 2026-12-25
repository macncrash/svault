import React, { useEffect, useRef } from "react";

export interface GraphNode {
  id: string;
  kind: string;
  key: string;
  label: string;
  pack_id: string;
  doc_id?: string;
  cluster: number;
  degree: number;
  lat?: number;
  lon?: number;
}

export interface GraphEdge {
  src: string;
  dst: string;
  kind: string;
  weight: number;
}

interface Props {
  nodes: GraphNode[];
  edges: GraphEdge[];
  selectedId: string | null;
  onSelect: (node: GraphNode) => void;
}

const PALETTE = [
  "#38bdf8",
  "#e25634",
  "#54c489",
  "#c084fc",
  "#f59e0b",
  "#2dd4bf",
  "#f472b6",
  "#a3e635",
];

export const GraphCanvas: React.FC<Props> = ({
  nodes,
  edges,
  selectedId,
  onSelect,
}) => {
  const ref = useRef<HTMLCanvasElement | null>(null);
  const posRef = useRef<Map<string, { x: number; y: number }>>(new Map());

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

    // Deterministic radial cluster-grouped initial layout + 45 fast force iterations (settles cleanly!)
    const pos = new Map<string, { x: number; y: number; vx: number; vy: number }>();
    const n = nodes.length || 1;
    nodes.forEach((node, idx) => {
      const angle = (idx / n) * Math.PI * 2 + node.cluster * 0.7;
      const rad = Math.min(w, h) * (0.2 + ((node.cluster % 4) * 0.08));
      pos.set(node.id, {
        x: w / 2 + Math.cos(angle) * rad,
        y: h / 2 + Math.sin(angle) * rad,
        vx: 0,
        vy: 0,
      });
    });

    for (let iter = 0; iter < 45; iter++) {
      // Repulsion
      for (let i = 0; i < nodes.length; i++) {
        const a = pos.get(nodes[i].id)!;
        for (let j = i + 1; j < nodes.length; j++) {
          const b = pos.get(nodes[j].id)!;
          const dx = a.x - b.x;
          const dy = a.y - b.y;
          const dist2 = dx * dx + dy * dy + 25;
          const f = 900 / dist2;
          const dist = Math.sqrt(dist2);
          a.vx += (dx / dist) * f;
          a.vy += (dy / dist) * f;
          b.vx -= (dx / dist) * f;
          b.vy -= (dy / dist) * f;
        }
      }
      // Edge attraction
      for (const e of edges) {
        const a = pos.get(e.src);
        const b = pos.get(e.dst);
        if (!a || !b) continue;
        const dx = b.x - a.x;
        const dy = b.y - a.y;
        const d = Math.sqrt(dx * dx + dy * dy) + 1;
        const f = (d - 75) * 0.03;
        a.vx += (dx / d) * f;
        a.vy += (dy / d) * f;
        b.vx -= (dx / d) * f;
        b.vy -= (dy / d) * f;
      }
      // Gravity & integrate
      for (const node of nodes) {
        const p = pos.get(node.id)!;
        p.vx = (p.vx + (w / 2 - p.x) * 0.015) * 0.72;
        p.vy = (p.vy + (h / 2 - p.y) * 0.015) * 0.72;
        p.x = Math.max(24, Math.min(w - 24, p.x + p.vx));
        p.y = Math.max(24, Math.min(h - 24, p.y + p.vy));
      }
    }

    const simplePos = new Map<string, { x: number; y: number }>();
    pos.forEach((v, k) => simplePos.set(k, { x: v.x, y: v.y }));
    posRef.current = simplePos;

    const cs = getComputedStyle(document.documentElement);
    const bg = cs.getPropertyValue("--sv-code").trim() || "#181a1c";
    const ink = cs.getPropertyValue("--sv-code-ink").trim() || "#eef4ff";

    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, w, h);

    // Edges
    ctx.strokeStyle = "rgba(148,163,184,0.28)";
    ctx.lineWidth = 1;
    for (const e of edges) {
      const a = simplePos.get(e.src);
      const b = simplePos.get(e.dst);
      if (!a || !b) continue;
      ctx.beginPath();
      ctx.moveTo(a.x, a.y);
      ctx.lineTo(b.x, b.y);
      ctx.stroke();
    }

    // Nodes colored by deterministic Louvain cluster
    ctx.font = "10.5px ui-monospace, monospace";
    for (const node of nodes) {
      const p = simplePos.get(node.id);
      if (!p) continue;
      const rad = 4 + Math.min(6, node.degree * 0.8);
      const isSel = node.id === selectedId;
      ctx.beginPath();
      ctx.arc(p.x, p.y, isSel ? rad + 2.5 : rad, 0, Math.PI * 2);
      ctx.fillStyle = PALETTE[node.cluster % PALETTE.length];
      ctx.fill();
      if (isSel) {
        ctx.strokeStyle = "#ffffff";
        ctx.lineWidth = 2;
        ctx.stroke();
      }
      if (node.degree >= 2 || isSel || nodes.length <= 45) {
        ctx.fillStyle = ink;
        ctx.fillText(node.label.slice(0, 22), p.x + rad + 4, p.y + 3);
      }
    }
  }, [nodes, edges, selectedId]);

  const handleClick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const canvas = ref.current;
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    const mx = e.clientX - rect.left;
    const my = e.clientY - rect.top;
    let best: { node: GraphNode; d: number } | null = null;
    for (const n of nodes) {
      const p = posRef.current.get(n.id);
      if (!p) continue;
      const d = Math.hypot(p.x - mx, p.y - my);
      if (d < 16 && (!best || d < best.d)) {
        best = { node: n, d };
      }
    }
    if (best) onSelect(best.node);
  };

  return <canvas ref={ref} className="canvas-box" onClick={handleClick} />;
};
