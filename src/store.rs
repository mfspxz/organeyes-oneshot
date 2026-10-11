use crate::model::{Edge, Layer, ModelError, Node, NodeId};
use std::collections::{BTreeSet, HashMap, HashSet};

/// In‑memory representation of the graph.
pub struct GraphStore {
    pub nodes: HashMap<NodeId, Node>,
    pub edges: Vec<Edge>,
}

impl Default for GraphStore {
    fn default() -> Self {
        Self::new()
    }
}

impl GraphStore {
    /// Creates a new empty `GraphStore`.
    pub fn new() -> Self {
        GraphStore {
            nodes: HashMap::new(),
            edges: Vec::new(),
        }
    }

    /// Ingests node definitions from a newline‑separated string.
    ///
    /// Returns the number of nodes successfully added.
    pub fn ingest_nodes(&mut self, text: &str) -> Result<usize, ModelError> {
        let mut count = 0usize;
        for (i, line) in text.lines().enumerate() {
            let line_no = i + 1;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let node = crate::model::parse_node_line(trimmed, line_no)?;
            if self.nodes.contains_key(&node.id) {
                return Err(ModelError::validation_err(
                    line_no,
                    format!("duplicate node id {}", node.id),
                ));
            }
            self.nodes.insert(node.id.clone(), node);
            count += 1;
        }
        Ok(count)
    }

    /// Ingests edge definitions from a newline‑separated string.
    ///
    /// Returns the number of edges successfully added.
    pub fn ingest_edges(&mut self, text: &str) -> Result<usize, ModelError> {
        let mut count = 0usize;
        let mut seen_ids: HashSet<String> = HashSet::new();
        for (i, line) in text.lines().enumerate() {
            let line_no = i + 1;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let edge = crate::model::parse_edge_line(trimmed, line_no, count)?;
            // Verify endpoints exist
            if !self.nodes.contains_key(&edge.from) || !self.nodes.contains_key(&edge.to) {
                return Err(ModelError::validation_err(
                    line_no,
                    "unknown endpoint".to_string(),
                ));
            }
            if !seen_ids.insert(edge.id.clone()) {
                return Err(ModelError::validation_err(
                    line_no,
                    format!("duplicate edge id {}", edge.id),
                ));
            }
            self.edges.push(edge);
            count += 1;
        }
        Ok(count)
    }

    /// Resolves layers for nodes whose `layer` is `None`.
    ///
    /// For each such node, the layer is set to the majority layer among its
    /// incident neighbors (both incoming and outgoing). Ties are broken by
    /// the enum order `Human < Technical < Jurisdictional < Market`. Nodes with
    /// no neighbors default to `Market`.
    pub fn resolve_finding_layers(&mut self) {
        // Collect node ids that need resolution to avoid borrowing issues.
        let to_resolve: Vec<NodeId> = self
            .nodes
            .iter()
            .filter_map(|(id, node)| {
                if node.layer.is_none() {
                    Some(id.clone())
                } else {
                    None
                }
            })
            .collect();

        for node_id in to_resolve {
            // Count neighboring layers
            let mut counts: HashMap<Layer, usize> = HashMap::new();
            for edge in self.edges.iter() {
                let neighbor_opt = if edge.from == node_id {
                    Some(&edge.to)
                } else if edge.to == node_id {
                    Some(&edge.from)
                } else {
                    None
                };
                if let Some(neighbor_id) = neighbor_opt {
                    if let Some(neighbor) = self.nodes.get(neighbor_id) {
                        if let Some(layer) = neighbor.layer {
                            *counts.entry(layer).or_default() += 1;
                        }
                    }
                }
            }

            let resolved = if counts.is_empty() {
                Layer::Market
            } else {
                // Find max count, then select smallest enum by order on tie.
                let max = counts.values().copied().max().unwrap();
                let mut candidates: Vec<Layer> = counts
                    .iter()
                    .filter_map(|(&layer, &cnt)| if cnt == max { Some(layer) } else { None })
                    .collect();
                candidates.sort(); // enum order is the desired tie‑break
                candidates[0]
            };

            if let Some(node) = self.nodes.get_mut(&node_id) {
                node.layer = Some(resolved);
            }
        }
    }

    /// Returns a reference to the node with the given `id`, if present.
    pub fn node(&self, id: &NodeId) -> Option<&Node> {
        self.nodes.get(id)
    }

    /// Returns the total number of nodes.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Returns the total number of edges.
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    /// Returns an ordered collection of outgoing edges from `id`.
    pub fn out_edges(&self, id: &NodeId) -> Vec<&Edge> {
        self.edges.iter().filter(|e| &e.from == id).collect()
    }

    /// Returns an ordered collection of incoming edges to `id`.
    pub fn in_edges(&self, id: &NodeId) -> Vec<&Edge> {
        self.edges.iter().filter(|e| &e.to == id).collect()
    }

    /// Returns a deduped, sorted list of node identifiers reachable via outgoing edges.
    pub fn neighbors_out(&self, id: &NodeId) -> Vec<NodeId> {
        let mut set = BTreeSet::new();
        for edge in self.out_edges(id) {
            set.insert(edge.to.clone());
        }
        set.into_iter().collect()
    }

    /// Returns a sorted list of distinct layers present across all nodes.
    pub fn layers_present(&self) -> Vec<Layer> {
        let mut set = BTreeSet::new();
        for node in self.nodes.values() {
            if let Some(layer) = node.layer {
                set.insert(layer);
            }
        }
        set.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_nodes() -> &'static str {
        r#"
        {"id":"A","label":"A","layer":"human","type":"person","attrs":{}}
        {"id":"B","label":"B","layer":"technical","type":"product","attrs":{}}
        {"id":"C","label":"C","type":"finding","attrs":{}}
        "#}
    fn sample_edges() -> &'static str {
        r#"
        {"from":"A","to":"C","rel":"owns","attrs":{"confidence":"confirmed","source":"src1"}}
        {"from":"B","to":"C","rel":"invested_in","attrs":{"confidence":"likely","source":"src2"}}
        {"from":"A","to":"B","rel":"affiliated_with","attrs":{"confidence":"plausible","source":"src3"}}
        "#}
    #[test]
    fn duplicate_node_rejected() {
        let mut store = GraphStore::new();
        let txt = r#"
        {"id":"X","label":"X","layer":"human","type":"person","attrs":{}}
        {"id":"X","label":"Dup","layer":"human","type":"person","attrs":{}}
        "#;
        let err = store.ingest_nodes(txt).unwrap_err();
        match err {
            ModelError::Validation { line, .. } => assert_eq!(line, 3),
            _ => panic!("expected validation error"),
        }
    }

    #[test]
    fn unknown_endpoint_rejected() {
        let mut store = GraphStore::new();
        store.ingest_nodes(sample_nodes()).expect("nodes");
        let txt = r#"{"from":"A","to":"Z","rel":"owns","attrs":{"confidence":"confirmed","source":"s"}}"#;
        let err = store.ingest_edges(txt,).unwrap_err();
        match err {
            ModelError::Validation { line, .. } => assert_eq!(line, 1),
            _ => panic!("expected validation error"),
        }
    }

    #[test]
    fn duplicate_edge_rejected() {
        let mut store = GraphStore::new();
        store.ingest_nodes(sample_nodes()).expect("nodes");
        let txt = r#"
        {"from":"A","to":"B","rel":"owns","attrs":{"confidence":"confirmed","source":"s1"}}
        {"from":"A","to":"B","rel":"owns","attrs":{"confidence":"confirmed","source":"s2"}}
        "#;
        let err = store.ingest_edges(txt).unwrap_err();
        match err {
            ModelError::Validation { line, .. } => assert_eq!(line, 3),
            _ => panic!("expected validation error"),
        }
    }

    #[test]
    fn self_edge_allowed() {
        let mut store = GraphStore::new();
        store.ingest_nodes(sample_nodes()).expect("nodes");
        let txt = r#"{"from":"A","to":"A","rel":"owns","attrs":{"confidence":"confirmed","source":"s"}}"#;
        store.ingest_edges(txt).expect("ingest self edge");
        assert_eq!(store.edge_count(), 1);
    }

    #[test]
    fn resolve_finding_layers_majority_rule() {
        let mut store = GraphStore::new();
        store.ingest_nodes(sample_nodes()).expect("nodes");
        store.ingest_edges(sample_edges()).expect("edges");
        // before resolution
        let node_c = store.node(&NodeId::new("C", 1).unwrap()).unwrap();
        assert!(node_c.layer.is_none());

        store.resolve_finding_layers();

        let resolved = store.node(&NodeId::new("C", 1).unwrap()).unwrap();
        // C is connected to A (Human) and B (Technical); majority is Human (2 vs 1)
        assert_eq!(resolved.layer, Some(Layer::Human));
    }
}

