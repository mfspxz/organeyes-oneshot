use crate::analytics::Analytics;
use crate::model::{Confidence, Edge, Layer, Node, NodeId};
use crate::store::GraphStore;
use std::collections::HashMap;

/// Holds query utilities over a [`GraphStore`].
pub struct Queries<'a> {
    /// Analytics engine bound to the store.
    pub analytics: Analytics<'a>,
    /// Reference to the underlying graph store.
    pub store: &'a GraphStore,
}

impl<'a> Queries<'a> {
    /// Creates a new `Queries` instance for the given store.
    ///
    /// The internal `Analytics` is instantiated with the provided store.
    pub fn new(store: &'a GraphStore) -> Self {
        Self {
            analytics: Analytics::new(store),
            store,
        }
    }

    /// Returns all edges whose confidence rank is below `Confirmed` (i.e. `< 5`),
    /// sorted by confidence rank ascending and then edge id ascending.
    pub fn gaps(&self) -> Vec<&'a Edge> {
        let mut gaps: Vec<&Edge> = self
            .store
            .edges
            .iter()
            .filter(|e| e.confidence.rank() < 5)
            .collect();
        gaps.sort_by(|a, b| {
            let ra = a.confidence.rank();
            let rb = b.confidence.rank();
            ra.cmp(&rb).then_with(|| a.id.cmp(&b.id))
        });
        gaps
    }

    /// Returns the number of unresolved claims (i.e. the number of gaps).
    pub fn unresolved_claims_count(&self) -> usize {
        self.gaps().len()
    }

    /// Summary information per layer.
    ///
    /// For each distinct `Layer` that appears on at least one node, the count of
    /// nodes belonging to the layer and the count of edges whose *source* node
    /// belongs to the layer are reported.  The results are sorted by `Layer`.
    pub fn layers_summary(&self) -> Vec<LayerSummary> {
        // Count nodes per layer.
        let mut node_counts: HashMap<Layer, usize> = HashMap::new();
        for node in self.store.nodes.values() {
            if let Some(layer) = &node.layer {
                *node_counts.entry(*layer).or_default() += 1;
            }
        }

        // Count edges per layer (based on the `from` node's layer).
        let mut edge_counts: HashMap<Layer, usize> = HashMap::new();
        for edge in &self.store.edges {
            if let Some(node) = self.store.node(&edge.from) {
                if let Some(layer) = &node.layer {
                    *edge_counts.entry(*layer).or_default() += 1;
                }
            }
        }

        // Assemble summaries, omitting layers with zero nodes.
        let mut summaries: Vec<LayerSummary> = node_counts
            .into_iter()
            .map(|(layer, nodes)| LayerSummary {
                layer,
                nodes,
                edges: edge_counts.get(&layer).cloned().unwrap_or(0),
            })
            .collect();

        summaries.sort_by_key(|a| a.layer);
        summaries
    }

    /// Returns leverage chains ending at `target` with a maximum length of `max_len`.
    ///
    /// Delegates to the underlying `Analytics` implementation.
    pub fn chains_to(&self, target: &NodeId, max_len: usize) -> Vec<Vec<NodeId>> {
        self.analytics.leverage_chains(target, max_len)
    }

    /// Performs a case‑insensitive substring search over node identifiers and labels.
    ///
    /// If `q` is empty, all nodes are returned.  The results are sorted by `NodeId`.
    pub fn search(&self, q: &str) -> Vec<&'a Node> {
        let query = q.to_ascii_lowercase();
        let mut matches: Vec<&Node> = self
            .store
            .nodes
            .values()
            .filter(|node| {
                if query.is_empty() {
                    true
                } else {
                    let id_str = format!("{:?}", node.id).to_ascii_lowercase();
                    let label_str = node.label.to_ascii_lowercase();
                    id_str.contains(&query) || label_str.contains(&query)
                }
            })
            .collect();

        matches.sort_by(|a, b| a.id.cmp(&b.id));
        matches
    }

    /// Detailed information about a node, including its incident edges and immediate neighborhood.
    pub fn node_detail(&self, id: &NodeId) -> Option<NodeDetail<'a>> {
        let node = self.store.node(id)?;
        let out_edges = self.store.out_edges(id);
        let in_edges = self.store.in_edges(id);
        let neighborhood = out_edges.iter().map(|e| e.to.clone()).collect();
        Some(NodeDetail {
            node,
            out_edges,
            in_edges,
            neighborhood,
        })
    }

    /// Returns a histogram of confidence levels present in the graph.
    ///
    /// The vector is sorted by confidence rank descending.
    pub fn confidence_histogram(&self) -> Vec<(Confidence, usize)> {
        let mut counts: HashMap<Confidence, usize> = HashMap::new();
        for edge in &self.store.edges {
            *counts.entry(edge.confidence).or_default() += 1;
        }
        let mut hist: Vec<(Confidence, usize)> = counts.into_iter().collect();
        hist.sort_by_key(|(c, _)| std::cmp::Reverse(c.rank()));
        hist
    }
}

/// Summary information for a specific [`Layer`].
pub struct LayerSummary {
    /// The layer being summarized.
    pub layer: Layer,
    /// Number of nodes belonging to the layer.
    pub nodes: usize,
    /// Number of edges whose source node belongs to the layer.
    pub edges: usize,
}

/// Detailed view of a node and its immediate graph context.
pub struct NodeDetail<'a> {
    /// Reference to the node itself.
    pub node: &'a Node,
    /// Outgoing edges from the node.
    pub out_edges: Vec<&'a Edge>,
    /// Incoming edges to the node.
    pub in_edges: Vec<&'a Edge>,
    /// Immediate one‑hop out‑neighbors (node identifiers).
    pub neighborhood: Vec<NodeId>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Confidence, Edge, Layer, Node, NodeId};
    use crate::store::GraphStore;
    use std::collections::HashMap;

    fn make_store() -> GraphStore {
        // Simple helper to construct a store for testing.
        let mut nodes = HashMap::new();

        let n1 = Node {
            id: NodeId::new("n1", 0).expect("test id"),
            label: "Human Node".to_string(),
            layer: Some(Layer::Human),
            node_type: "type".to_string(),
            attrs: serde_json::json!({}),
        };
        let n2 = Node {
            id: NodeId::new("n2", 0).expect("test id"),
            label: "Technical Node".to_string(),
            layer: Some(Layer::Technical),
            node_type: "type".to_string(),
            attrs: serde_json::json!({}),
        };
        let n3 = Node {
            id: NodeId::new("n3", 0).expect("test id"),
            label: "Orphan".to_string(),
            layer: None,
            node_type: "type".to_string(),
            attrs: serde_json::json!({}),
        };
        nodes.insert(n1.id.clone(), n1);
        nodes.insert(n2.id.clone(), n2);
        nodes.insert(n3.id.clone(), n3);

        let edges = vec![
            Edge {
                id: "e1".to_string(),
                from: NodeId::new("n1", 0).expect("test id"),
                to: NodeId::new("n2", 0).expect("test id"),
                rel: crate::model::Relationship::new("owns", 0).expect("owns in vocabulary"),
                confidence: Confidence::Confirmed, // Confirmed
                sources: vec![],
            },
            Edge {
                id: "e2".to_string(),
                from: NodeId::new("n2", 0).expect("test id"),
                to: NodeId::new("n3", 0).expect("test id"),
                rel: crate::model::Relationship::new("owns", 0).expect("owns in vocabulary"),
                confidence: Confidence::Likely, // likely
                sources: vec![],
            },
            Edge {
                id: "e3".to_string(),
                from: NodeId::new("n3", 0).expect("test id"),
                to: NodeId::new("n1", 0).expect("test id"),
                rel: crate::model::Relationship::new("owns", 0).expect("owns in vocabulary"),
                confidence: Confidence::Speculative, // speculative
                sources: vec![],
            },
        ];

        GraphStore {
            nodes,
            edges,
            // The real GraphStore also implements helper methods; they are omitted here.
            // For tests we rely on direct field access.
        }
    }

    #[test]
    fn test_gaps_and_unresolved_count() {
        let store = make_store();
        let queries = Queries::new(&store);
        let gaps = queries.gaps();
        assert_eq!(gaps.len(), 2);
        // Should be sorted by rank asc (1 then 3) then id.
        assert_eq!(gaps[0].id, "e3");
        assert_eq!(gaps[1].id, "e2");
        assert_eq!(queries.unresolved_claims_count(), 2);
    }

    #[test]
    fn test_layers_summary() {
        let store = make_store();
        let queries = Queries::new(&store);
        let mut summary = queries.layers_summary();
        // Expect two layers: human and technical.
        assert_eq!(summary.len(), 2);
        summary.sort_by_key(|a| a.layer.to_string());
        assert_eq!(summary[0].layer.to_string(), "HUMAN");
        assert_eq!(summary[0].nodes, 1);
        assert_eq!(summary[0].edges, 1); // e1 originates from n1 (human)
        assert_eq!(summary[1].layer.to_string(), "TECHNICAL");
        assert_eq!(summary[1].nodes, 1);
        assert_eq!(summary[1].edges, 1); // e2 originates from n2 (technical)
    }

    #[test]
    fn test_search() {
        let store = make_store();
        let queries = Queries::new(&store);
        let all = queries.search("");
        assert_eq!(all.len(), 3);
        let by_label = queries.search("human");
        assert_eq!(by_label.len(), 1);
        assert_eq!(by_label[0].id.to_string(), "n1");
        let by_id = queries.search("n3");
        assert_eq!(by_id.len(), 1);
        assert_eq!(by_id[0].id.to_string(), "n3");
    }

    #[test]
    fn test_node_detail() {
        let store = make_store();
        let queries = Queries::new(&store);
        let detail = queries.node_detail(&NodeId::new("n2", 0).expect("test id")).expect("node should exist");
        assert_eq!(detail.node.id.to_string(), "n2");
        assert_eq!(detail.out_edges.len(), 1);
        assert_eq!(detail.out_edges[0].id, "e2");
        assert_eq!(detail.in_edges.len(), 1);
        assert_eq!(detail.in_edges[0].id, "e1");
        assert_eq!(detail.neighborhood, vec![NodeId::new("n3", 0).expect("test id")]);

        assert!(queries.node_detail(&NodeId::new("nonexistent", 0).expect("test id")).is_none());
    }

    #[test]
    fn test_confidence_histogram() {
        let store = make_store();
        let queries = Queries::new(&store);
        let hist = queries.confidence_histogram();
        // Expect three confidence levels: Confirmed=5, Likely=4, Speculative=2.
        assert_eq!(hist.len(), 3);
        assert_eq!(hist[0].0.rank(), 5);
        assert_eq!(hist[0].1, 1);
        assert_eq!(hist[1].0.rank(), 4);
        assert_eq!(hist[1].1, 1);
        assert_eq!(hist[2].0.rank(), 2);
        assert_eq!(hist[2].1, 1);
    }


}
