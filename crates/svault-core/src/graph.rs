use std::collections::{BTreeMap, HashMap, HashSet};

use crate::proto::{GraphEdge, GraphNeighborhood, GraphNode};

/// Immutable in-memory Compressed Sparse Row (CSR) property graph with deterministic
/// weighted Louvain community detection and bounded N-hop GraphRAG activation.
#[derive(Debug, Clone)]
pub struct CsrGraph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    id_to_idx: HashMap<String, usize>,
    adj: Vec<Vec<(usize, f32, usize)>>, // (neighbor_idx, weight, edge_idx)
    pub cluster_count: usize,
}

impl CsrGraph {
    pub fn build(mut nodes: Vec<GraphNode>, edges: Vec<GraphEdge>) -> Self {
        nodes.sort_by(|a, b| a.id.cmp(&b.id));
        let mut id_to_idx = HashMap::with_capacity(nodes.len());
        for (i, n) in nodes.iter().enumerate() {
            id_to_idx.insert(n.id.clone(), i);
        }

        let mut adj = vec![Vec::new(); nodes.len()];
        let mut valid_edges = Vec::new();
        for e in edges {
            if let (Some(&u), Some(&v)) = (id_to_idx.get(&e.src), id_to_idx.get(&e.dst)) {
                if u != v {
                    let eidx = valid_edges.len();
                    adj[u].push((v, e.weight.max(0.05), eidx));
                    adj[v].push((u, e.weight.max(0.05), eidx));
                    valid_edges.push(e);
                }
            }
        }
        // Sort neighbors deterministically so Louvain is 100% reproducible across runs!
        for list in &mut adj {
            list.sort_by_key(|&(nb, _, _)| nb);
        }
        for (i, n) in nodes.iter_mut().enumerate() {
            n.degree = adj[i].len() as u32;
        }

        let communities = deterministic_louvain(&adj);
        let mut uniq: BTreeMap<u32, u32> = BTreeMap::new();
        let mut next_cid = 0u32;
        for (i, &c) in communities.iter().enumerate() {
            let mapped = *uniq.entry(c).or_insert_with(|| {
                let id = next_cid;
                next_cid += 1;
                id
            });
            nodes[i].cluster = mapped;
        }

        Self {
            nodes,
            edges: valid_edges,
            id_to_idx,
            adj,
            cluster_count: next_cid as usize,
        }
    }

    pub fn node_by_id(&self, id: &str) -> Option<&GraphNode> {
        self.id_to_idx.get(id).map(|&i| &self.nodes[i])
    }

    pub fn find_seed_indices(&self, query: &str, max_seeds: usize) -> Vec<usize> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let terms: Vec<&str> = q
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| t.len() >= 2)
            .collect();
        let mut scored: Vec<(usize, u32)> = Vec::new();
        for (i, n) in self.nodes.iter().enumerate() {
            let label = n.label.to_ascii_lowercase();
            let key = n.key.to_ascii_lowercase();
            let mut score = 0u32;
            if label == q || key == q {
                score += 100;
            } else if label.contains(&q) || key.contains(&q) {
                score += 40;
            }
            for t in &terms {
                if label.contains(t) || key.contains(t) {
                    score += 15;
                }
            }
            if score > 0 {
                scored.push((i, score + n.degree.min(10)));
            }
        }
        scored.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        scored.into_iter().take(max_seeds).map(|(i, _)| i).collect()
    }

    /// Return a bounded subgraph (up to `max_nodes`) around `center_id` or top-degree overview.
    pub fn neighborhood(
        &self,
        center_id: Option<&str>,
        hops: usize,
        max_nodes: usize,
    ) -> GraphNeighborhood {
        let cap = max_nodes.min(1500);
        let mut chosen: Vec<usize> = Vec::new();
        let mut seen: HashSet<usize> = HashSet::new();

        if let Some(cid) = center_id {
            if let Some(&start) = self.id_to_idx.get(cid) {
                let mut frontier = vec![start];
                seen.insert(start);
                chosen.push(start);
                for _ in 0..hops {
                    let mut next = Vec::new();
                    for u in frontier {
                        for &(v, _, _) in &self.adj[u] {
                            if seen.insert(v) {
                                chosen.push(v);
                                next.push(v);
                                if chosen.len() >= cap {
                                    break;
                                }
                            }
                        }
                        if chosen.len() >= cap {
                            break;
                        }
                    }
                    frontier = next;
                    if chosen.len() >= cap || frontier.is_empty() {
                        break;
                    }
                }
            }
        }

        if chosen.is_empty() {
            // Top-degree overview across clusters
            let mut all: Vec<usize> = (0..self.nodes.len()).collect();
            all.sort_by(|&a, &b| {
                self.nodes[b]
                    .degree
                    .cmp(&self.nodes[a].degree)
                    .then_with(|| self.nodes[a].id.cmp(&self.nodes[b].id))
            });
            for idx in all.into_iter().take(cap) {
                seen.insert(idx);
                chosen.push(idx);
            }
        }

        let sub_nodes: Vec<GraphNode> = chosen.iter().map(|&i| self.nodes[i].clone()).collect();
        let mut sub_edges = Vec::new();
        let mut seen_e = HashSet::new();
        for &u in &chosen {
            for &(v, _, eidx) in &self.adj[u] {
                if seen.contains(&v) && seen_e.insert(eidx) {
                    sub_edges.push(self.edges[eidx].clone());
                }
            }
        }

        GraphNeighborhood {
            center: center_id.map(|s| s.to_string()),
            nodes: sub_nodes,
            edges: sub_edges,
            total_nodes: self.nodes.len(),
            total_edges: self.edges.len(),
            clusters: self.cluster_count,
        }
    }

    pub fn neighborhood_for_query(&self, query: &str, max_nodes: usize) -> GraphNeighborhood {
        let seeds = self.find_seed_indices(query, 6);
        if let Some(&first) = seeds.first() {
            self.neighborhood(Some(&self.nodes[first].id), 2, max_nodes)
        } else {
            self.neighborhood(None, 1, max_nodes.min(60))
        }
    }
}

/// Deterministic weighted Louvain modularity optimization (lowest community ID tie-break).
fn deterministic_louvain(adj: &[Vec<(usize, f32, usize)>]) -> Vec<u32> {
    let n = adj.len();
    if n == 0 {
        return Vec::new();
    }
    let mut comm: Vec<u32> = (0..n as u32).collect();
    let deg: Vec<f64> = adj
        .iter()
        .map(|l| l.iter().map(|&(_, w, _)| w as f64).sum())
        .collect();
    let m2: f64 = deg.iter().sum::<f64>().max(1e-9);
    let mut tot: Vec<f64> = deg.clone();

    for _sweep in 0..10 {
        let mut moved = false;
        for u in 0..n {
            let ku = deg[u];
            if ku <= 0.0 {
                continue;
            }
            let cur_c = comm[u];
            tot[cur_c as usize] -= ku;

            let mut neighbor_weights: BTreeMap<u32, f64> = BTreeMap::new();
            for &(v, w, _) in &adj[u] {
                *neighbor_weights.entry(comm[v]).or_insert(0.0) += w as f64;
            }

            let mut best_c = cur_c;
            let mut best_gain = 0.0f64;
            for (cand_c, k_in) in neighbor_weights {
                let gain = k_in - (tot[cand_c as usize] * ku) / m2;
                if gain > best_gain + 1e-12 || ((gain - best_gain).abs() <= 1e-12 && cand_c < best_c)
                {
                    best_gain = gain;
                    best_c = cand_c;
                }
            }
            comm[u] = best_c;
            tot[best_c as usize] += ku;
            if best_c != cur_c {
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    comm
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn louvain_is_deterministic_across_rebuilds() {
        let make = |id: &str| GraphNode {
            id: id.into(),
            kind: "region".into(),
            key: id.into(),
            label: id.into(),
            pack_id: "p".into(),
            doc_id: None,
            cluster: 0,
            degree: 0,
            lat: None,
            lon: None,
            props: BTreeMap::new(),
        };
        let nodes = vec![make("b3:1"), make("b3:2"), make("b3:3"), make("b3:4")];
        let edges = vec![
            GraphEdge { src: "b3:1".into(), dst: "b3:2".into(), kind: "BORDERS".into(), weight: 2.0, pack_id: "p".into() },
            GraphEdge { src: "b3:3".into(), dst: "b3:4".into(), kind: "BORDERS".into(), weight: 2.0, pack_id: "p".into() },
        ];
        let g1 = CsrGraph::build(nodes.clone(), edges.clone());
        let g2 = CsrGraph::build(nodes, edges);
        assert_eq!(g1.nodes.iter().map(|n| n.cluster).collect::<Vec<_>>(),
                   g2.nodes.iter().map(|n| n.cluster).collect::<Vec<_>>());
        assert_eq!(g1.cluster_count, 2);
    }
}
