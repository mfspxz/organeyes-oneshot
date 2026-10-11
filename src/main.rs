#![allow(clippy::needless_pass_by_value)]
pub mod model;
pub mod store;
pub mod analytics;
pub mod query;
pub mod finding_log;
pub mod judge;
pub mod board;


use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use serde_json::json;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Command‑line interface for OrganEyes.
#[derive(Parser)]
#[command(
    name = "OrganEyes",
    version,
    about = "Graph analysis tool for OrganEyes data.",
    long_about = concat!(
        "OrganEyes is a CLI for ingesting, querying, and analysing ",
        "graph data. Exit codes:\n",
        "0 – success.\n",
        "1 – operational error (missing file, invalid input, verification failure).\n",
        "2 – the query ran but found no results.\n"
    )
)]
struct Cli {
    /// Print pretty‑printed JSON instead of JSONL.
    #[arg(global = true, short, long)]
    pretty: bool,

    #[command(subcommand)]
    command: Commands,
}

/// Sub‑commands for the CLI.
#[derive(Subcommand)]
enum Commands {
    /// Ingest node and edge files into a fresh database snapshot.
    Ingest {
        /// Path to the nodes file (JSONL).
        nodes: PathBuf,
        /// Path to the edges file (JSONL).
        edges: PathBuf,
        /// Output snapshot path.
        #[arg(long, default_value = "organeyes.db.json")]
        out: PathBuf,
    },

    /// Query nodes, optionally by id.
    Query {
        /// Path to the database snapshot.
        #[arg(long)]
        db: PathBuf,
        /// Optional search term (default empty → all).
        #[arg(long)]
        search: Option<String>,
        /// Optional node id to fetch detail.
        #[arg(long)]
        node: Option<String>,
    },

    /// Summary of layers.
    Layers {
        /// Path to the database snapshot.
        #[arg(long)]
        db: PathBuf,
    },

    /// Leverage analysis (betweenness centrality).
    Leverage {
        /// Path to the database snapshot.
        #[arg(long)]
        db: PathBuf,
        /// Number of top nodes to return.
        #[arg(long, default_value_t = 10)]
        top: usize,
    },

    /// Friction analysis (articulation points / SPOF).
    Friction {
        /// Path to the database snapshot.
        #[arg(long)]
        db: PathBuf,
        /// Optional layer restriction (human, technical, jurisdictional, market).
        #[arg(long)]
        layer: Option<String>,
    },

    /// Shortest path between two nodes.
    Path {
        /// Path to the database snapshot.
        #[arg(long)]
        db: PathBuf,
        /// Source node id.
        #[arg(long)]
        from: String,
        /// Destination node id.
        #[arg(long)]
        to: String,
    },

    /// List gaps (below‑confirmed edges).
    Gaps {
        /// Path to the database snapshot.
        #[arg(long)]
        db: PathBuf,
    },

    /// Chains leading to a target node.
    Chains {
        /// Path to the database snapshot.
        #[arg(long)]
        db: PathBuf,
        /// Target node id.
        #[arg(long)]
        to: String,
        /// Maximum chain length.
        #[arg(long, default_value_t = 4)]
        max_len: usize,
    },

    /// Render a board view.
    Board {
        /// Path to the database snapshot.
        #[arg(long)]
        db: PathBuf,
        /// Output file for the board rendering.
        #[arg(long)]
        out: PathBuf,
    },

    /// Generate a brief using a judge.
    Brief {
        /// Path to the database snapshot.
        #[arg(long)]
        db: PathBuf,
        /// Subject node id.
        #[arg(long)]
        on: String,
    },

    /// Append to or view the finding log.
    Log {
        /// Path to the finding log.
        #[arg(long)]
        log: PathBuf,
        /// Actor name (if appending).
        #[arg(long)]
        actor: Option<String>,
        /// Kind of finding (required with --actor).
        #[arg(long)]
        kind: Option<String>,
        /// Body of the finding (required with --actor).
        #[arg(long)]
        body: Option<String>,
    },

    /// Verify the integrity of a finding log.
    LogVerify {
        /// Path to the finding log.
        #[arg(long)]
        log: PathBuf,
    },
}

/// Load a `GraphStore` from a snapshot file.
///
/// The snapshot must be a JSON object with `nodes` and `edges` arrays.
fn load_db(path: &Path) -> Result<crate::store::GraphStore> {
    let data = fs::read_to_string(path)
        .with_context(|| format!("failed to read DB snapshot from {}", path.display()))?;
    let v: serde_json::Value = serde_json::from_str(&data)
        .with_context(|| "failed to parse DB snapshot as JSON")?;
    let nodes = v
        .get("nodes")
        .and_then(|n| n.as_array())
        .ok_or_else(|| anyhow::anyhow!("snapshot missing `nodes` array"))?;
    let edges = v
        .get("edges")
        .and_then(|e| e.as_array())
        .ok_or_else(|| anyhow::anyhow!("snapshot missing `edges` array"))?;

    // Deserialize into concrete types.
    let nodes: Vec<crate::model::Node> = serde_json::from_value(json!(nodes))?;
    let edges: Vec<crate::model::Edge> = serde_json::from_value(json!(edges))?;

    let mut store = crate::store::GraphStore::new();
    for n in nodes {
        store.nodes.insert(n.id.clone(), n);
    }
    store.edges = edges;
    Ok(store)
}

/// Parse a node identifier string into a `NodeId`.
fn parse_id(s: &str) -> Result<crate::model::NodeId> {
    crate::model::NodeId::new(s, 0).map_err(|e| anyhow::anyhow!("invalid NodeId `{}`: {:?}", s, e))
}

/// Write a snapshot of the current store to `out`.
fn write_snapshot(store: &crate::store::GraphStore, out: &Path) -> Result<()> {
    // Nodes as a sorted array (deterministic); edges in insertion order.
    let mut nodes: Vec<&crate::model::Node> = store.nodes.values().collect();
    nodes.sort_by(|a, b| a.id.cmp(&b.id));
    let obj = json!({
        "nodes": nodes,
        "edges": store.edges,
    });
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent).with_context(|| "failed to create output directory")?;
    }
    let mut file = File::create(out).with_context(|| "failed to create snapshot file")?;
    file.write_all(serde_json::to_string_pretty(&obj)?.as_bytes())
        .with_context(|| "failed to write snapshot data")?;
    Ok(())
}

/// Helper to emit JSON output respecting the `pretty` flag.
fn emit_json(pretty: bool, objs: &[serde_json::Value]) {
    if pretty {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::Value::Array(objs.to_vec()))
                .unwrap()
        );
    } else {
        for v in objs {
            println!("{}", serde_json::to_string(v).unwrap());
        }
    }
}

/// Exit the process with the given code and an optional message.
fn exit_with(code: i32, msg: &str) -> ! {
    eprintln!("{}", msg);
    std::process::exit(code);
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Ingest { nodes, edges, out } => {
            let nodes_str = fs::read_to_string(&nodes)
                .with_context(|| format!("cannot read nodes file {}", nodes.display()))?;
            let edges_str = fs::read_to_string(&edges)
                .with_context(|| format!("cannot read edges file {}", edges.display()))?;
            let mut store = crate::store::GraphStore::new();
            let n = store
                .ingest_nodes(&nodes_str)
                .with_context(|| "failed to ingest nodes")?;
            let e = store
                .ingest_edges(&edges_str)
                .with_context(|| "failed to ingest edges")?;
            store.resolve_finding_layers();
            write_snapshot(&store, &out)?;
            let out_json = json!({ "nodes": n, "edges": e, "out": out.display().to_string() });
            emit_json(cli.pretty, &[out_json]);
            Ok(())
        }
        Commands::Query { db, search, node } => {
            let store = load_db(&db)?;
            let queries = crate::query::Queries::new(&store);
            if let Some(id_str) = node {
                let nid = parse_id(&id_str)?;
                if let Some(detail) = queries.node_detail(&nid) {
                    let node = detail.node;
                    let out_obj = json!({
                        "id": node.id,
                        "label": node.label,
                        "layer": node.layer,
                        "type": node.node_type,
                        "out_edges": detail.out_edges.iter().map(|e| json!({
                            "id": e.id,
                            "rel": e.rel.to_string(),
                            "confidence": e.confidence.to_string()
                        })).collect::<Vec<_>>(),
                        "in_edges": detail.in_edges.iter().map(|e| json!({
                            "id": e.id,
                            "rel": e.rel.to_string(),
                            "confidence": e.confidence.to_string()
                        })).collect::<Vec<_>>(),
                        "neighborhood": detail.neighborhood,
                    });
                    emit_json(cli.pretty, &[out_obj]);
                    Ok(())
                } else {
                    exit_with(2, "node not found");
                }
            } else {
                let term = search.unwrap_or_default();
                let results = queries.search(&term);
                if results.is_empty() {
                    exit_with(2, "no matching nodes");
                }
                let objs: Vec<serde_json::Value> = results
                    .into_iter()
                    .map(|n| json!({
                        "id": n.id,
                        "label": n.label,
                        "layer": n.layer,
                        "type": n.node_type,
                    }))
                    .collect();
                emit_json(cli.pretty, &objs);
                Ok(())
            }
        }
        Commands::Layers { db } => {
            let store = load_db(&db)?;
            let queries = crate::query::Queries::new(&store);
            let summaries = queries.layers_summary();
            let objs: Vec<serde_json::Value> = summaries
                .into_iter()
                .map(|s| json!({
                    "layer": s.layer,
                    "nodes": s.nodes,
                    "edges": s.edges,
                }))
                .collect();
            emit_json(cli.pretty, &objs);
            Ok(())
        }
        Commands::Leverage { db, top } => {
            let store = load_db(&db)?;
            let analytics = crate::analytics::Analytics::new(&store);
            let betweenness = analytics.top_betweenness(top);
            if betweenness.is_empty() {
                exit_with(2, "no leverage nodes");
            }
            let objs: Vec<serde_json::Value> = betweenness
                .into_iter()
                .filter_map(|(nid, score)| {
                    store.node(&nid).map(|n| {
                        json!({
                            "node": nid,
                            "label": n.label,
                            "layer": n.layer,
                            "betweenness": score,
                            "algorithm": "betweenness centrality (Brandes, directed, normalized)",
                            "limitations": "directed-only; scores depend on graph completeness; a missing edge can hide leverage"
                        })
                    })
                })
                .collect();
            emit_json(cli.pretty, &objs);
            Ok(())
        }
        Commands::Friction { db, layer } => {
            let store = load_db(&db)?;
            let analytics = crate::analytics::Analytics::new(&store);
            let nodes = if let Some(l_str) = layer {
                let l = match l_str.to_ascii_lowercase().as_str() {
                    "human" => crate::model::Layer::Human,
                    "technical" => crate::model::Layer::Technical,
                    "jurisdictional" => crate::model::Layer::Jurisdictional,
                    "market" => crate::model::Layer::Market,
                    _ => exit_with(1, "invalid layer"),
                };
                analytics.layer_spof(l)
            } else {
                analytics.articulation_points()
            };
            if nodes.is_empty() {
                exit_with(2, "no friction points");
            }
            let objs: Vec<serde_json::Value> = nodes
                .into_iter()
                .filter_map(|nid| {
                    store.node(&nid).map(|n| {
                        json!({
                            "node": nid,
                            "label": n.label,
                            "layer": n.layer,
                            "algorithm": "articulation point (Tarjan on undirected projection)",
                            "limitations": "direction dropped; projection may overstate fragmentation"
                        })
                    })
                })
                .collect();
            emit_json(cli.pretty, &objs);
            Ok(())
        }
        Commands::Path { db, from, to } => {
            let store = load_db(&db)?;
            let analytics = crate::analytics::Analytics::new(&store);
            let from_id = parse_id(&from)?;
            let to_id = parse_id(&to)?;
            if let Some(path_vec) = analytics.shortest_path(&from_id, &to_id) {
                let obj = json!({
                    "from": from_id,
                    "to": to_id,
                    "path": path_vec,
                    "length": path_vec.len()
                });
                emit_json(cli.pretty, &[obj]);
                Ok(())
            } else {
                exit_with(2, "no path found");
            }
        }
        Commands::Gaps { db } => {
            let store = load_db(&db)?;
            let queries = crate::query::Queries::new(&store);
            let gaps = queries.gaps();
            if gaps.is_empty() {
                exit_with(2, "no gaps");
            }
            let objs: Vec<serde_json::Value> = gaps
                .into_iter()
                .map(|e| json!({
                    "id": e.id,
                    "from": e.from,
                    "to": e.to,
                    "rel": e.rel.to_string(),
                    "confidence": e.confidence.to_string(),
                    "sources": e.sources.iter().map(|s| s.reference.clone()).collect::<Vec<_>>()
                }))
                .collect();
            emit_json(cli.pretty, &objs);
            Ok(())
        }
        Commands::Chains { db, to, max_len } => {
            let store = load_db(&db)?;
            let queries = crate::query::Queries::new(&store);
            let target = parse_id(&to)?;
            let chains = queries.chains_to(&target, max_len);
            if chains.is_empty() {
                exit_with(2, "no chains found");
            }
            let objs: Vec<serde_json::Value> = chains
                .into_iter()
                .map(|c| json!({ "chain": c, "length": c.len() }))
                .collect();
            emit_json(cli.pretty, &objs);
            Ok(())
        }
        Commands::Board { db, out } => {
            let store = load_db(&db)?;
            let board_str = crate::board::render_board(&store);
            if let Some(parent) = out.parent() {
                fs::create_dir_all(parent).with_context(|| "cannot create output directory")?;
            }
            let mut file = File::create(&out).with_context(|| "cannot create board file")?;
            file.write_all(board_str.as_bytes())
                .with_context(|| "cannot write board data")?;
            let obj = json!({ "out": out.display().to_string(), "bytes": board_str.len() });
            emit_json(cli.pretty, &[obj]);
            Ok(())
        }
        Commands::Brief { db, on } => {
            let store = load_db(&db)?;
            let queries = crate::query::Queries::new(&store);
            let nid = parse_id(&on)?;
            let detail = queries
                .node_detail(&nid)
                .ok_or_else(|| anyhow::anyhow!("node not found"))?;
            let mut facts = Vec::new();
            facts.push(detail.node.label.clone());
            if let Some(l) = &detail.node.layer {
                facts.push(format!("layer: {}", l));
            }
            for edge in detail.out_edges.iter().chain(detail.in_edges.iter()) {
                let target = if edge.from == nid { &edge.to } else { &edge.from };
                let target_node = store.node(target).map(|n| n.label.clone()).unwrap_or_else(|| target.to_string());
                facts.push(format!(
                    "{} {} [{}] ({})",
                    edge.rel,
                    target_node,
                    edge.confidence,
                    edge
                        .sources
                        .first()
                        .map(|s| s.reference.clone())
                        .unwrap_or_default()
                ));
            }
            let judge_impl = if let Some(g) = crate::judge::GroqJudge::from_env() {
                ("groq", Box::new(g) as Box<dyn crate::judge::Judge>)
            } else {
                ("stub", Box::new(crate::judge::StubJudge) as Box<dyn crate::judge::Judge>)
            };
            let brief = judge_impl.1.generate_brief(&nid.to_string(), &facts);
            let obj = json!({
                "subject": nid,
                "brief": brief,
                "judge": judge_impl.0
            });
            emit_json(cli.pretty, &[obj]);
            Ok(())
        }
        Commands::Log { log, actor, kind, body } => {
            let mut flog = crate::finding_log::FindingLog::open(&log)
                .map_err(|e| anyhow::anyhow!("cannot open log: {}", e))?;
            if let Some(actor_name) = actor {
                let kind_str = kind.ok_or_else(|| anyhow::anyhow!("--kind required with --actor"))?;
                let body_str = body.ok_or_else(|| anyhow::anyhow!("--body required with --actor"))?;
                flog.append(&actor_name, &kind_str, &body_str)
                    .map_err(|e| anyhow::anyhow!("append failed: {}", e))?;
                let obj = json!({ "appended": flog.records().last().map(|r| r.seq).unwrap_or(0) });
                emit_json(cli.pretty, &[obj]);
                Ok(())
            } else {
                let objs: Vec<serde_json::Value> = flog
                    .records()
                    .iter()
                    .map(|rec| json!({
                        "seq": rec.seq,
                        "timestamp_ms": rec.timestamp_ms,
                        "actor": rec.actor,
                        "kind": rec.kind,
                        "body": rec.body,
                        "prev_hash": rec.prev_hash,
                        "record_hash": rec.record_hash,
                    }))
                    .collect();
                emit_json(cli.pretty, &objs);
                Ok(())
            }
        }
        Commands::LogVerify { log } => {
            let flog = crate::finding_log::FindingLog::open(&log)
                .map_err(|e| anyhow::anyhow!("cannot open log: {}", e))?;
            match flog.verify() {
                Ok(_) => {
                    println!("{}", json!({ "valid": true }));
                    Ok(())
                }
                Err(e) => {
                    eprintln!("verification failed: {}", e);
                    std::process::exit(1);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    fn unique_temp_path(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!(
            "organeyes_test_{}_{}",
            name,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        p
    }

    #[test]
    fn ingest_seed_loads_72_88() -> Result<()> {
        let nodes_path = concat!(env!("CARGO_MANIFEST_DIR"), "/seed/agency-nodes.jsonl");
        let edges_path = concat!(env!("CARGO_MANIFEST_DIR"), "/seed/agency-edges.jsonl");
        let nodes_str = std::fs::read_to_string(nodes_path)?;
        let edges_str = std::fs::read_to_string(edges_path)?;
        let mut store = crate::store::GraphStore::new();
        let n = store.ingest_nodes(&nodes_str)?;
        let e = store.ingest_edges(&edges_str)?;
        store.resolve_finding_layers();
        assert_eq!(n, 72);
        assert_eq!(e, 88);
        assert!(store.nodes.iter().all(|(_, node)| node.layer.is_some()));
        Ok(())
    }

    #[test]
    fn snapshot_roundtrip() -> Result<()> {
        // tiny graph
        let nodes_json = r#"{"id":"n1","label":"A","layer":"human","type":"person","attrs":{}}"#;
        let edges_json = "";
        let mut store = crate::store::GraphStore::new();
        store.ingest_nodes(nodes_json)?;
        store.ingest_edges(edges_json)?;
        store.resolve_finding_layers();

        let tmp = unique_temp_path("snapshot");
        write_snapshot(&store, &tmp)?;

        let loaded = load_db(&tmp)?;
        assert_eq!(store.nodes.len(), loaded.nodes.len());
        assert_eq!(store.edges.len(), loaded.edges.len());
        let _ = std::fs::remove_file(&tmp);
        Ok(())
    }

    #[test]
    fn exit_code_contract_documented() {
        let help = Cli::command().render_long_help().to_string();
        assert!(help.contains("Exit codes"));
    }
}
