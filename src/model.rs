use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::error::Error;
use std::fmt::{self, Display, Formatter};

/// Identifier for a node in the graph.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NodeId(pub String);

impl NodeId {
    /// Creates a new `NodeId` after validation.
    ///
    /// # Errors
    ///
    /// Returns `ModelError::Validation` if the string is empty,
    /// longer than 128 characters, or contains characters outside
    /// `[A-Za-z0-9:_.-]`.
    pub fn new(s: &str, line: usize) -> Result<Self, ModelError> {
        if s.is_empty() {
            return Err(ModelError::validation_err(
                line,
                "node id cannot be empty".to_string(),
            ));
        }
        if s.len() > 128 {
            return Err(ModelError::validation_err(
                line,
                "node id exceeds 128 characters".to_string(),
            ));
        }
        if !s
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '.' | '-'))
        {
            return Err(ModelError::validation_err(
                line,
                format!("node id contains invalid character: {}", s),
            ));
        }
        Ok(NodeId(s.to_owned()))
    }
}

impl Display for NodeId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Graph layer categories.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layer {
    Human,
    Technical,
    Jurisdictional,
    Market,
}

impl Layer {
    /// Map legacy type strings to a `Layer`.
    pub fn from_legacy_type(ty: &str) -> Option<Self> {
        match ty {
            "person" | "contact_point" => Some(Layer::Human),
            "product" => Some(Layer::Technical),
            "company" => Some(Layer::Jurisdictional),
            "channel" => Some(Layer::Market),
            _ => None,
        }
    }
}

impl Display for Layer {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let s = match self {
            Layer::Human => "HUMAN",
            Layer::Technical => "TECHNICAL",
            Layer::Jurisdictional => "JURISDICTIONAL",
            Layer::Market => "MARKET",
        };
        write!(f, "{}", s)
    }
}

/// Confidence ranking for edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    Confirmed,
    Likely,
    Plausible,
    Speculative,
    Disputed,
    Unverified,
}

impl Confidence {
    /// Returns a numeric rank (5 for `Confirmed` down to 0 for `Unverified`).
    pub fn rank(&self) -> u8 {
        match self {
            Confidence::Confirmed => 5,
            Confidence::Likely => 4,
            Confidence::Plausible => 3,
            Confidence::Speculative => 2,
            Confidence::Disputed => 1,
            Confidence::Unverified => 0,
        }
    }

    /// Parses a confidence string case‑insensitively.
    pub fn parse(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "confirmed" => Confidence::Confirmed,
            "likely" => Confidence::Likely,
            "plausible" => Confidence::Plausible,
            "speculative" => Confidence::Speculative,
            "disputed" | "argued" => Confidence::Disputed,
            "unverified" => Confidence::Unverified,
            _ => Confidence::Unverified,
        }
    }
}

impl Display for Confidence {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let s = match self {
            Confidence::Confirmed => "confirmed",
            Confidence::Likely => "likely",
            Confidence::Plausible => "plausible",
            Confidence::Speculative => "speculative",
            Confidence::Disputed => "disputed",
            Confidence::Unverified => "unverified",
        };
        write!(f, "{}", s)
    }
}

/// Controlled vocabulary for relationship types.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Relationship(pub String);

/// Vocabulary list for relationship validation.
pub const RELATIONSHIP_VOCABULARY: &[&str] = &[
    "owns",
    "founded",
    "cofounded",
    "leads",
    "affiliated_with",
    "invested_in",
    "likely_alt_of",
    "operates",
    "prospecting",
    "competes_with",
    "threatens",
    "has_finding",
    "supports",
    "amplifies",
    "evidences",
    "includes",
    "questions",
    "acquires_via",
    "suggests",
    "offers",
    "reached_via",
    "listed_in",
    "missing_from",
    "appeared_on",
    "adjacent_to",
    "powers",
    "employs",
    "contracts_with",
    "regulates",
    "cites",
    "refutes",
    "supersedes",
    "mentions",
    "located_in",
    "uses",
    "depends_on",
    "integrates_with",
];

impl Relationship {
    /// Creates a new `Relationship` after checking against the controlled vocabulary.
    ///
    /// # Errors
    ///
    /// Returns `ModelError::Validation` if the string is not part of the vocabulary.
    pub fn new(s: &str, line: usize) -> Result<Self, ModelError> {
        if RELATIONSHIP_VOCABULARY.contains(&s) {
            Ok(Relationship(s.to_owned()))
        } else {
            Err(ModelError::validation_err(
                line,
                format!("invalid relationship: {}", s),
            ))
        }
    }
}

impl Display for Relationship {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Reference to an external source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceRef {
    pub kind: String,
    pub reference: String,
}

/// Node definition.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Node {
    pub id: NodeId,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<Layer>,
    pub node_type: String,
    #[serde(default)]
    pub attrs: Value,
}

/// Edge definition.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Edge {
    pub id: String,
    pub from: NodeId,
    pub to: NodeId,
    pub rel: Relationship,
    pub confidence: Confidence,
    pub sources: Vec<SourceRef>,
}

/// Model error enumeration.
#[derive(Debug)]
pub enum ModelError {
    Parse { line: usize, msg: String },
    Validation { line: usize, msg: String },
}

impl ModelError {
    pub fn parse_err(line: usize, msg: impl Into<String>) -> Self {
        ModelError::Parse {
            line,
            msg: msg.into(),
        }
    }

    pub fn validation_err(line: usize, msg: impl Into<String>) -> Self {
        ModelError::Validation {
            line,
            msg: msg.into(),
        }
    }
}

impl Display for ModelError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            ModelError::Parse { line, msg } => write!(f, "Parse error at line {}: {}", line, msg),
            ModelError::Validation { line, msg } => {
                write!(f, "Validation error at line {}: {}", line, msg)
            }
        }
    }
}

impl Error for ModelError {}

/// Parses a JSONL line into a `Node`.
pub fn parse_node_line(line: &str, line_no: usize) -> Result<Node, ModelError> {
    let v: Value = serde_json::from_str(line).map_err(|e| ModelError::parse_err(line_no, e.to_string()))?;
    let map = v
        .as_object()
        .ok_or_else(|| ModelError::parse_err(line_no, "expected JSON object"))?;

    // Extract id
    let id_str = map
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ModelError::validation_err(line_no, "missing id"))?;
    let id = NodeId::new(id_str, line_no)?;

    // Detect schema style
    let layer_opt = if let Some(layer_val) = map.get("layer") {
        let layer_str = layer_val
            .as_str()
            .ok_or_else(|| ModelError::validation_err(line_no, "layer must be a string"))?;
        Some(
            serde_json::from_str::<Layer>(&format!("\"{}\"", layer_str))
                .map_err(|e| ModelError::validation_err(line_no, e.to_string()))?,
        )
    } else if let Some(ty_val) = map.get("type") {
        let ty = ty_val
            .as_str()
            .ok_or_else(|| ModelError::validation_err(line_no, "type must be a string"))?;
        Layer::from_legacy_type(ty)
    } else {
        None
    };

    // label
    let label = map
        .get("label")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ModelError::validation_err(line_no, "missing label"))?
        .to_owned();

    // node_type
    let node_type = map
        .get("type")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ModelError::validation_err(line_no, "missing type"))?
        .to_owned();

    // attrs (optional)
    let attrs = map
        .get("attrs")
        .cloned()
        .unwrap_or(Value::Null);

    Ok(Node {
        id,
        label,
        layer: layer_opt,
        node_type,
        attrs,
    })
}

/// Generates an edge identifier.
pub fn edge_id(from: &NodeId, rel: &Relationship, to: &NodeId) -> String {
    // Content-based: the same (from, rel, to) triple is the same edge.
    // Parallel edges are rejected as duplicates by the store.
    format!("{}#{}#{}", from, rel, to)
}

/// Parses a JSONL line into an `Edge`.
pub fn parse_edge_line(
    line: &str,
    line_no: usize,
    edge_idx: usize,
) -> Result<Edge, ModelError> {
    let v: Value = serde_json::from_str(line).map_err(|e| ModelError::parse_err(line_no, e.to_string()))?;
    let map = v
        .as_object()
        .ok_or_else(|| ModelError::parse_err(line_no, "expected JSON object"))?;

    // from
    let from_str = map
        .get("from")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ModelError::validation_err(line_no, "missing from"))?;
    let from = NodeId::new(from_str, line_no)?;

    // to
    let to_str = map
        .get("to")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ModelError::validation_err(line_no, "missing to"))?;
    let to = NodeId::new(to_str, line_no)?;

    // rel
    let rel_str = map
        .get("rel")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ModelError::validation_err(line_no, "missing rel"))?;
    let rel = Relationship::new(rel_str, line_no)?;

    // attrs object
    let attrs = map
        .get("attrs")
        .and_then(|v| v.as_object())
        .ok_or_else(|| ModelError::validation_err(line_no, "missing attrs object"))?;

    // confidence
    let conf_str = attrs
        .get("confidence")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ModelError::validation_err(line_no, "missing confidence"))?;
    let confidence = Confidence::parse(conf_str);

    // source (required)
    let source_str = attrs
        .get("source")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ModelError::validation_err(line_no, "missing required source"))?;
    if source_str.is_empty() {
        return Err(ModelError::validation_err(line_no, "missing required source"));
    }
    let source = SourceRef {
        kind: "default".to_owned(),
        reference: source_str.to_owned(),
    };

    let _ = edge_idx;
    let edge_id_str = edge_id(&from, &rel, &to);

    Ok(Edge {
        id: edge_id_str,
        from,
        to,
        rel,
        confidence,
        sources: vec![source],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nodeid_accepts_valid_chars() {
        let good = "abcDEF123:_.-";
        assert!(NodeId::new(good, 1).is_ok());
    }

    #[test]
    fn nodeid_rejects_invalid_chars() {
        let bad = "bad$char";
        assert!(NodeId::new(bad, 1).is_err());
    }

    #[test]
    fn confidence_parse_cases() {
        assert_eq!(Confidence::parse("confirmed"), Confidence::Confirmed);
        assert_eq!(Confidence::parse("ARGUED"), Confidence::Disputed);
        assert_eq!(Confidence::parse("unknown"), Confidence::Unverified);
    }

    #[test]
    fn relationship_vocab_accepts_known() {
        assert!(Relationship::new("owns", 1).is_ok());
    }

    #[test]
    fn relationship_vocab_rejects_unknown() {
        assert!(Relationship::new("unknown_rel", 1).is_err());
    }

    #[test]
    fn parse_node_canonical() {
        let line = r#"{"id":"n1","label":"Label","layer":"human","type":"person","attrs":{}}"#;
        let node = parse_node_line(line, 1).expect("parse");
        assert_eq!(node.id.0, "n1");
        assert_eq!(node.layer, Some(Layer::Human));
    }

    #[test]
    fn parse_node_legacy() {
        let line = r#"{"id":"n2","type":"product","label":"Prod","attrs":{}}"#;
        let node = parse_node_line(line, 2).expect("parse");
        assert_eq!(node.id.0, "n2");
        assert_eq!(node.layer, Some(Layer::Technical));
    }

    #[test]
    fn parse_node_missing_source_error() {
        let line = r#"{"from":"a","to":"b","rel":"owns","attrs":{"confidence":"likely"}}"#;
        let err = parse_edge_line(line, 3, 0).unwrap_err();
        match err {
            ModelError::Validation { line, msg } => {
                assert_eq!(line, 3);
                assert!(msg.contains("missing required source"));
            }
            _ => panic!("unexpected error type"),
        }
    }

    #[test]
    fn parse_malformed_json() {
        let line = r#"{"id":"n3","label":"Bad JSON""#;
        let err = parse_node_line(line, 4).unwrap_err();
        match err {
            ModelError::Parse { line, .. } => assert_eq!(line, 4),
            _ => panic!("expected parse error"),
        }
    }
}

