/// Deterministic graph analytics algorithms.
///
/// All algorithms are pure and deterministic; they never perform I/O or rely on randomness.
use crate::model::{Layer, NodeId};
use crate::store::GraphStore;
use std::collections::{HashMap, HashSet, VecDeque};

/// Provides a suite of analytical queries over a [`GraphStore`].
///
/// The struct holds a reference to the underlying store and a pre‑computed adjacency list
/// for efficient directed traversals.
pub struct Analytics<'a> {
    store: &'a GraphStore,
    adj: HashMap<NodeId, Vec<NodeId>>,
}

impl<'a> Analytics<'a> {
    /// Constructs a new [`Analytics`] from the supplied store.
    ///
    /// Builds a deterministic adjacency index: for each node the neighbour list is
    /// deduplicated and sorted.
    pub fn new(store: &'a GraphStore) -> Self {
        let mut adj: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
        for edge in &store.edges {
            adj.entry(edge.from.clone())
                .or_default()
                .push(edge.to.clone());
        }
        // dedup & sort
        for vec in adj.values_mut() {
            vec.sort();
            vec.dedup();
        }
        Analytics { store, adj }
    }

    /// Returns the slice of neighbours for `id` in the directed adjacency list.
    ///
    /// If the node has no outgoing edges, an empty slice is returned.
    fn neighbors(&self, id: &NodeId) -> &[NodeId] {
        self.adj.get(id).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// Returns all nodes reachable from `from` via directed edges (transitive closure),
    /// excluding `from` itself. The result is sorted.
    ///
    /// If `from` does not exist in the graph, an empty vector is returned.
    pub fn reachable(&self, from: &NodeId) -> Vec<NodeId> {
        let mut visited: HashSet<NodeId> = HashSet::new();
        let mut queue: VecDeque<NodeId> = VecDeque::new();
        if !self.store.nodes.contains_key(from) {
            return Vec::new();
        }
        visited.insert(from.clone());
        queue.extend(self.neighbors(from).iter().cloned());

        while let Some(v) = queue.pop_front() {
            if visited.insert(v.clone()) {
                queue.extend(self.neighbors(&v).iter().cloned());
            }
        }
        // remove the source itself
        visited.remove(from);
        let mut result: Vec<NodeId> = visited.into_iter().collect();
        result.sort();
        result
    }

    /// Computes the shortest directed path from `from` to `to` (inclusive).
    ///
    /// Returns `None` if either endpoint is missing or no path exists.
    /// If `from == to`, returns a single‑element path containing `from`.
    pub fn shortest_path(&self, from: &NodeId, to: &NodeId) -> Option<Vec<NodeId>> {
        if !self.store.nodes.contains_key(from) || !self.store.nodes.contains_key(to) {
            return None;
        }
        if from == to {
            return Some(vec![from.clone()]);
        }

        let mut visited: HashSet<NodeId> = HashSet::new();
        let mut queue: VecDeque<NodeId> = VecDeque::new();
        let mut pred: HashMap<NodeId, NodeId> = HashMap::new();

        visited.insert(from.clone());
        for nb in self.neighbors(from) {
            // Record predecessors for the initial frontier too, so path
            // reconstruction can walk all the way back to `from`.
            pred.insert(nb.clone(), from.clone());
            queue.push_back(nb.clone());
        }

        while let Some(v) = queue.pop_front() {
            if visited.insert(v.clone()) {
                if v == *to {
                    // reconstruct path by walking predecessors back from the target
                    let mut path = vec![v.clone()];
                    let mut cur = v.clone();
                    while let Some(p) = pred.get(&cur) {
                        path.push(p.clone());
                        cur = p.clone();
                    }
                    // path currently: target .. source; reverse to source .. target
                    path.reverse();
                    return Some(path);
                }
                for nb in self.neighbors(&v) {
                    // First discovery wins: never overwrite a predecessor, so
                    // the reconstructed path is the lexicographically smallest
                    // among shortest (neighbors are visited in sorted order).
                    if !visited.contains(nb) && !pred.contains_key(nb) {
                        pred.insert(nb.clone(), v.clone());
                        queue.push_back(nb.clone());
                    }
                }
            }
        }
        None
    }

    /// Computes the betweenness centrality for every node using Brandes' algorithm.
    ///
    /// Scores are normalized by the factor `(n-1)*(n-2)` for `n >= 3`; for smaller graphs
    /// all scores are zero. The returned map contains entries for **all** nodes, including
    /// isolated ones.
    pub fn betweenness(&self) -> HashMap<NodeId, f64> {
        let nodes: Vec<NodeId> = self.store.nodes.keys().cloned().collect();
        let n = nodes.len();
        let mut cb: HashMap<NodeId, f64> = HashMap::new();
        for v in &nodes {
            cb.insert(v.clone(), 0.0);
        }

        for s in &nodes {
            // single‑source shortest‑paths
            let mut stack: Vec<NodeId> = Vec::new();
            let mut pred: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
            let mut sigma: HashMap<NodeId, usize> = HashMap::new();
            let mut dist: HashMap<NodeId, isize> = HashMap::new();

            for v in &nodes {
                pred.insert(v.clone(), Vec::new());
                sigma.insert(v.clone(), 0);
                dist.insert(v.clone(), -1);
            }
            sigma.insert(s.clone(), 1);
            dist.insert(s.clone(), 0);

            let mut q: VecDeque<NodeId> = VecDeque::new();
            q.push_back(s.clone());

            while let Some(v) = q.pop_front() {
                stack.push(v.clone());
                let v_dist = dist[&v];
                for w in self.neighbors(&v) {
                    // path discovery
                    if dist[w] < 0 {
                        dist.insert(w.clone(), v_dist + 1);
                        q.push_back(w.clone());
                    }
                    // path counting
                    if dist[w] == v_dist + 1 {
                        let sigma_v = sigma[&v];
                        let sigma_w = sigma[w];
                        sigma.insert(w.clone(), sigma_w + sigma_v);
                        pred.get_mut(w).unwrap().push(v.clone());
                    }
                }
            }

            // accumulation
            let mut delta: HashMap<NodeId, f64> = HashMap::new();
            for v in &nodes {
                delta.insert(v.clone(), 0.0);
            }
            while let Some(w) = stack.pop() {
                let coeff = (1.0 + delta[&w]) / sigma[&w] as f64;
                for v in &pred[&w] {
                    let contrib = sigma[v] as f64 * coeff;
                    *delta.get_mut(v).unwrap() += contrib;
                }
                if w != *s {
                    *cb.get_mut(&w).unwrap() += delta[&w];
                }
            }
        }

        // Normalization
        if n >= 3 {
            let norm = ((n - 1) * (n - 2)) as f64;
            for v in cb.values_mut() {
                *v /= norm;
            }
        } else {
            for v in cb.values_mut() {
                *v = 0.0;
            }
        }
        cb
    }

    /// Returns the top‑`k` nodes sorted by betweenness centrality (descending).
    ///
    /// Ties are broken by ascending `NodeId`. The returned vector contains at most `k`
    /// elements; if `k` exceeds the number of nodes, all nodes are returned.
    pub fn top_betweenness(&self, k: usize) -> Vec<(NodeId, f64)> {
        let mut scores: Vec<(NodeId, f64)> = self.betweenness().into_iter().collect();
        scores.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap()
                .then_with(|| a.0.cmp(&b.0))
        });
        scores.truncate(k);
        scores
    }

    /// Computes articulation points on the *undirected* projection of the graph.
    ///
    /// Nodes with degree zero are ignored. The result is sorted.
    pub fn articulation_points(&self) -> Vec<NodeId> {
        // Build undirected adjacency
        let mut und_adj: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
        for edge in &self.store.edges {
            und_adj.entry(edge.from.clone()).or_default().push(edge.to.clone());
            und_adj.entry(edge.to.clone()).or_default().push(edge.from.clone());
        }
        for vec in und_adj.values_mut() {
            vec.sort();
            vec.dedup();
        }
        self.tarjan_articulation(&und_adj)
    }

    /// Returns single points of failure for a specific [`Layer`].
    ///
    /// Considers only nodes whose `layer` matches the supplied value, builds the undirected
    /// projection of that induced subgraph, and returns its articulation points.
    pub fn layer_spof(&self, layer: Layer) -> Vec<NodeId> {
        let mut set: HashSet<NodeId> = HashSet::new();
        for (id, node) in &self.store.nodes {
            if node.layer.as_ref() == Some(&layer) {
                set.insert(id.clone());
            }
        }
        // Build undirected adjacency restricted to the set
        let mut und_adj: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
        for edge in &self.store.edges {
            if set.contains(&edge.from) && set.contains(&edge.to) {
                und_adj.entry(edge.from.clone()).or_default().push(edge.to.clone());
                und_adj.entry(edge.to.clone()).or_default().push(edge.from.clone());
            }
        }
        for vec in und_adj.values_mut() {
            vec.sort();
            vec.dedup();
        }
        self.tarjan_articulation(&und_adj)
    }

    /// Returns the `hops`‑hop *out*‑neighbourhood of `id` (excluding `id` itself). Sorted.
    ///
    /// If `hops == 0`, an empty vector is returned.
    pub fn neighborhood(&self, id: &NodeId, hops: usize) -> Vec<NodeId> {
        if hops == 0 || !self.store.nodes.contains_key(id) {
            return Vec::new();
        }
        let mut visited: HashSet<NodeId> = HashSet::new();
        let mut current: Vec<NodeId> = vec![id.clone()];
        visited.insert(id.clone());

        for _ in 0..hops {
            let mut next: Vec<NodeId> = Vec::new();
            for v in &current {
                for nb in self.neighbors(v) {
                    if visited.insert(nb.clone()) {
                        next.push(nb.clone());
                    }
                }
            }
            current = next;
        }
        visited.remove(id);
        let mut result: Vec<NodeId> = visited.into_iter().collect();
        result.sort();
        result
    }

    /// Returns the blast radius of `id`: all nodes reachable via directed edges (excluding `id`),
    /// sorted.
    pub fn blast_radius(&self, id: &NodeId) -> Vec<NodeId> {
        self.reachable(id)
    }

    /// Returns all directed shortest paths to `target` whose length (in edges) is ≤ `max_len`.
    ///
    /// Each path includes both source and target. The collection is sorted by:
    ///
    /// 1. Path length (ascending)
    /// 2. Source node betweenness (descending)
    /// 3. Source node id (ascending)
    ///
    /// The output is capped at 50 chains.
    pub fn leverage_chains(&self, target: &NodeId, max_len: usize) -> Vec<Vec<NodeId>> {
        if !self.store.nodes.contains_key(target) {
            return Vec::new();
        }
        let betw = self.betweenness();
        let mut chains: Vec<Vec<NodeId>> = Vec::new();

        for src in self.store.nodes.keys() {
            if src == target {
                continue;
            }
            if let Some(path) = self.shortest_path(src, target) {
                let edge_len = path.len() - 1;
                if edge_len >= 1 && edge_len <= max_len {
                    chains.push(path);
                }
            }
        }

        // sort according to the specification
        chains.sort_by(|a, b| {
            let len_cmp = a.len().cmp(&b.len());
            if len_cmp != std::cmp::Ordering::Equal {
                return len_cmp;
            }
            // source node is first element
            let a_src = &a[0];
            let b_src = &b[0];
            let a_score = betw.get(a_src).copied().unwrap_or(0.0);
            let b_score = betw.get(b_src).copied().unwrap_or(0.0);
            b_score
                .partial_cmp(&a_score)
                .unwrap()
                .then_with(|| a_src.cmp(b_src))
        });

        chains.truncate(50);
        chains
    }

    /// Internal helper: Tarjan articulation point algorithm on an undirected adjacency map.
    fn tarjan_articulation(
        &self,
        und_adj: &HashMap<NodeId, Vec<NodeId>>,
    ) -> Vec<NodeId> {
        let mut visited: HashSet<NodeId> = HashSet::new();
        let mut disc: HashMap<NodeId, usize> = HashMap::new();
        let mut low: HashMap<NodeId, usize> = HashMap::new();
        let mut parent: HashMap<NodeId, NodeId> = HashMap::new();
        let mut ap: HashSet<NodeId> = HashSet::new();
        let mut time = 0usize;

        #[allow(clippy::too_many_arguments)]
        fn dfs(
            u: &NodeId,
            time: &mut usize,
            visited: &mut HashSet<NodeId>,
            disc: &mut HashMap<NodeId, usize>,
            low: &mut HashMap<NodeId, usize>,
            parent: &mut HashMap<NodeId, NodeId>,
            ap: &mut HashSet<NodeId>,
            und_adj: &HashMap<NodeId, Vec<NodeId>>,
        ) {
            visited.insert(u.clone());
            *time += 1;
            disc.insert(u.clone(), *time);
            low.insert(u.clone(), *time);
            let mut children = 0usize;

            for v in und_adj.get(u).unwrap_or(&Vec::new()) {
                if !visited.contains(v) {
                    children += 1;
                    parent.insert(v.clone(), u.clone());
                    dfs(
                        v,
                        time,
                        visited,
                        disc,
                        low,
                        parent,
                        ap,
                        und_adj,
                    );
                    let low_u = low[u];
                    let low_v = low[v];
                    low.insert(u.clone(), low_u.min(low_v));

                    // articulation condition
                    if parent.get(u).is_none() && children > 1 {
                        ap.insert(u.clone());
                    }
                    if parent.get(u).is_some()
                        && low[v] >= disc[u]
                    {
                        ap.insert(u.clone());
                    }
                } else if parent.get(u) != Some(v) {
                    // back edge
                    let low_u = low[u];
                    let disc_v = disc[v];
                    low.insert(u.clone(), low_u.min(disc_v));
                }
            }
        }

        for node in und_adj.keys() {
            if !visited.contains(node) && !und_adj.get(node).unwrap().is_empty() {
                dfs(
                    node,
                    &mut time,
                    &mut visited,
                    &mut disc,
                    &mut low,
                    &mut parent,
                    &mut ap,
                    und_adj,
                );
            }
        }

        let mut result: Vec<NodeId> = ap.into_iter().collect();
        result.sort();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Confidence, Edge, Layer, Node, NodeId, Relationship};
    use std::collections::HashMap;

    fn nid(s: &str) -> NodeId {
        NodeId::new(s, 0).expect("valid test node id")
    }

    fn rel() -> Relationship {
        Relationship::new("owns", 0).expect("owns is in the vocabulary")
    }

    fn make_store(nodes: Vec<Node>, edges: Vec<Edge>) -> GraphStore {
        let mut node_map = HashMap::new();
        for n in nodes {
            node_map.insert(n.id.clone(), n);
        }
        GraphStore {
            nodes: node_map,
            edges,
        }
    }

    #[test]
    fn test_line_fixture() {
        // A->B->C->D
        let nodes = vec![
            Node { id: nid("A"), label: "A".into(), layer: None, node_type: "T".into(), attrs: serde_json::json!({}) },
            Node { id: nid("B"), label: "B".into(), layer: None, node_type: "T".into(), attrs: serde_json::json!({}) },
            Node { id: nid("C"), label: "C".into(), layer: None, node_type: "T".into(), attrs: serde_json::json!({}) },
            Node { id: nid("D"), label: "D".into(), layer: None, node_type: "T".into(), attrs: serde_json::json!({}) },
        ];
        let edges = vec![
            Edge { id: "e1".into(), from: nid("A"), to: nid("B"), rel: rel(), confidence: Confidence::Confirmed, sources: Vec::new() },
            Edge { id: "e2".into(), from: nid("B"), to: nid("C"), rel: rel(), confidence: Confidence::Confirmed, sources: Vec::new() },
            Edge { id: "e3".into(), from: nid("C"), to: nid("D"), rel: rel(), confidence: Confidence::Confirmed, sources: Vec::new() },
        ];
        let store = make_store(nodes, edges);
        let analytics = Analytics::new(&store);

        // reachable
        let reach = analytics.reachable(&nid("A"));
        assert_eq!(reach, vec![nid("B"), nid("C"), nid("D")]);

        // shortest_path
        let path = analytics.shortest_path(&nid("A"), &nid("D")).expect("path should exist");
        assert_eq!(path, vec![nid("A"), nid("B"), nid("C"), nid("D")]);

        // betweenness
        let betw = analytics.betweenness();
        let b = betw.get(&nid("B")).copied().unwrap_or(0.0);
        let c = betw.get(&nid("C")).copied().unwrap_or(0.0);
        assert!((b - 1.0/3.0).abs() < 1e-9);
        assert!((c - 1.0/3.0).abs() < 1e-9);
        assert_eq!(betw.get(&nid("A")).copied().unwrap_or(0.0), 0.0);
        assert_eq!(betw.get(&nid("D")).copied().unwrap_or(0.0), 0.0);

        // articulation points
        let arts = analytics.articulation_points();
        assert_eq!(arts, vec![nid("B"), nid("C")]);

        // leverage_chains targeting D with max_len 3
        let chains = analytics.leverage_chains(&nid("D"), 3);
        let expected = vec![
            vec![nid("C"), nid("D")],
            vec![nid("B"), nid("C"), nid("D")],
            vec![nid("A"), nid("B"), nid("C"), nid("D")],
        ];
        assert_eq!(chains, expected);
    }

    #[test]
    fn test_triangle_isolate_fixture() {
        // X->Y->Z->X plus isolated W
        let nodes = vec![
            Node { id: nid("X"), label: "X".into(), layer: None, node_type: "T".into(), attrs: serde_json::json!({}) },
            Node { id: nid("Y"), label: "Y".into(), layer: None, node_type: "T".into(), attrs: serde_json::json!({}) },
            Node { id: nid("Z"), label: "Z".into(), layer: None, node_type: "T".into(), attrs: serde_json::json!({}) },
            Node { id: nid("W"), label: "W".into(), layer: None, node_type: "T".into(), attrs: serde_json::json!({}) },
        ];
        let edges = vec![
            Edge { id: "e1".into(), from: nid("X"), to: nid("Y"), rel: rel(), confidence: Confidence::Confirmed, sources: Vec::new() },
            Edge { id: "e2".into(), from: nid("Y"), to: nid("Z"), rel: rel(), confidence: Confidence::Confirmed, sources: Vec::new() },
            Edge { id: "e3".into(), from: nid("Z"), to: nid("X"), rel: rel(), confidence: Confidence::Confirmed, sources: Vec::new() },
        ];
        let store = make_store(nodes, edges);
        let analytics = Analytics::new(&store);

        // articulation points should be empty (cycle)
        let arts = analytics.articulation_points();
        assert!(arts.is_empty());

        // betweenness of isolated W is zero
        let betw = analytics.betweenness();
        assert_eq!(betw.get(&nid("W")).copied().unwrap_or(0.0), 0.0);
    }

    #[test]
    fn test_diamond_fixture() {
        // A->B, A->C, B->D, C->D
        let nodes = vec![
            Node { id: nid("A"), label: "A".into(), layer: None, node_type: "T".into(), attrs: serde_json::json!({}) },
            Node { id: nid("B"), label: "B".into(), layer: None, node_type: "T".into(), attrs: serde_json::json!({}) },
            Node { id: nid("C"), label: "C".into(), layer: None, node_type: "T".into(), attrs: serde_json::json!({}) },
            Node { id: nid("D"), label: "D".into(), layer: None, node_type: "T".into(), attrs: serde_json::json!({}) },
        ];
        let edges = vec![
            Edge { id: "e1".into(), from: nid("A"), to: nid("B"), rel: rel(), confidence: Confidence::Confirmed, sources: Vec::new() },
            Edge { id: "e2".into(), from: nid("A"), to: nid("C"), rel: rel(), confidence: Confidence::Confirmed, sources: Vec::new() },
            Edge { id: "e3".into(), from: nid("B"), to: nid("D"), rel: rel(), confidence: Confidence::Confirmed, sources: Vec::new() },
            Edge { id: "e4".into(), from: nid("C"), to: nid("D"), rel: rel(), confidence: Confidence::Confirmed, sources: Vec::new() },
        ];
        let store = make_store(nodes, edges);
        let analytics = Analytics::new(&store);

        // shortest_path A->D should be A,B,D (lexicographically smallest)
        let path = analytics.shortest_path(&nid("A"), &nid("D")).expect("path exists");
        assert_eq!(path, vec![nid("A"), nid("B"), nid("D")]);

        // betweenness: B and C equal
        let betw = analytics.betweenness();
        let b = betw.get(&nid("B")).copied().unwrap_or(0.0);
        let c = betw.get(&nid("C")).copied().unwrap_or(0.0);
        assert!((b - c).abs() < 1e-9);

        // neighborhood tests
        let nb1 = analytics.neighborhood(&nid("A"), 1);
        assert_eq!(nb1, vec![nid("B"), nid("C")]);
        let nb2 = analytics.neighborhood(&nid("A"), 2);
        assert_eq!(nb2, vec![nid("B"), nid("C"), nid("D")]);
    }

    #[test]
    fn test_layer_spof() {
        // Human chain H1->H2->H3, plus a Technical node T1->T2 (ignored)
        let nodes = vec![
            Node { id: nid("H1"), label: "H1".into(), layer: Some(Layer::Human), node_type: "T".into(), attrs: serde_json::json!({}) },
            Node { id: nid("H2"), label: "H2".into(), layer: Some(Layer::Human), node_type: "T".into(), attrs: serde_json::json!({}) },
            Node { id: nid("H3"), label: "H3".into(), layer: Some(Layer::Human), node_type: "T".into(), attrs: serde_json::json!({}) },
            Node { id: nid("T1"), label: "T1".into(), layer: Some(Layer::Technical), node_type: "T".into(), attrs: serde_json::json!({}) },
            Node { id: nid("T2"), label: "T2".into(), layer: Some(Layer::Technical), node_type: "T".into(), attrs: serde_json::json!({}) },
        ];
        let edges = vec![
            Edge { id: "e1".into(), from: nid("H1"), to: nid("H2"), rel: rel(), confidence: Confidence::Confirmed, sources: Vec::new() },
            Edge { id: "e2".into(), from: nid("H2"), to: nid("H3"), rel: rel(), confidence: Confidence::Confirmed, sources: Vec::new() },
            Edge { id: "e3".into(), from: nid("T1"), to: nid("T2"), rel: rel(), confidence: Confidence::Confirmed, sources: Vec::new() },
        ];
        let store = make_store(nodes, edges);
        let analytics = Analytics::new(&store);

        let spof = analytics.layer_spof(Layer::Human);
        assert_eq!(spof, vec![nid("H2")]);
    }
}
