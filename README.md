[Active R&D Lab] — no CI runs on record; active development, expect rough edges.

# OrganEyes

## Overview
OrganEyes is a deterministic Rust CLI that maps organizations across **four layers**:

| Layer | Domain |
|-------|--------|
| **HUMAN**   | People, roles |
| **TECHNICAL** | Products, technology stack |
| **JURISDICTIONAL** | Legal entities, regulators, IP |
| **MARKET** | Competitors, channels, pricing |

The tool provides **only deterministic analytics** – no probabilistic inference – and presents the map as a board of sourced facts with confidence levels.

---

## Core Analytics

| Metric | Purpose |
|--------|---------|
| **Betweenness Centrality** | Identify leverage points |
| **Articulation Points** | Reveal friction points |
| **Shortest Directed Paths** | Show minimal influence routes |
| **Per‑Layer Single Points of Failure** | Detect critical nodes per layer |
| **k‑Hop Neighborhoods** | Explore local impact |
| **Blast Radius** | Quantify downstream effect of node removal |

All results are reproducible given the same input data and seed graph.

---

## Neutrality Doctrine
- The map **asserts only sourced facts**; each fact carries a confidence level.
- The operator **plays the board** – the CLI never adds unsourced assertions.
- No hidden inference; every output is traceable to an input datum.

---

## Architecture – 95/5 Deterministic Core

| Component | Description |
|-----------|-------------|
| **Deterministic Core (95 %)** | Pure Rust graph engine, deterministic algorithms, append‑only log. |
| **AI Judgment Points (5 %)** | Implemented via a `Judge` trait with exactly two hooks: |
| • *hypothesis scoring* | Returns a confidence score for a proposed fact. |
| • *brief generation* | Produces a human‑readable summary of a subgraph. |
| **Inference Policy** | Uses Groq™ only; when the Groq API key is absent a deterministic stub returns `unverified`. |
| **Hash‑Chained Append‑Only Log** | Tamper‑evident log of findings; hashes chain entries but do **not** authenticate the author. |

---

## Confidence Model (Six Levels)

| Level | Meaning |
|-------|---------|
| **confirmed** | Directly sourced from a verified document. |
| **likely**    | Strong indirect evidence, high trust source. |
| **plausible** | Reasonable inference, moderate trust. |
| **speculative** | Weak inference, low trust. |
| **disputed** | Conflicting sources exist. |
| **unverified** | No source or AI stub fallback. |

The confidence level is stored with every fact and propagated through analytics.

---

## Relationship Vocabulary (Controlled)

Only the following relationship types are permitted (stored as edge labels):

```
employs, reports_to, produces, uses, owns, licenses,
regulated_by, partners_with, competes_with, distributes,
pricing_for, belongs_to, cites, references
```

Attempting to add an undefined label results in a runtime error.

---

## Data Model & Seed Graph
- **Seed data**: `seed/agency.graph.jsonl` – a 72‑node, 88‑edge graph representing a government agency.
- The seed is loaded automatically on first run and can be extended with `ingest`.

---

## CLI Reference

All commands emit **JSONL** by default; add `--pretty` for human‑readable formatting.

| Command | Description |
|---------|-------------|
| `organeyes ingest <file>` | Load facts (JSONL) into the graph. |
| `organeyes query <expr>` | Retrieve facts matching a predicate. |
| `organeyes layers` | List available layers and node counts. |
| `organeyes leverage` | Compute betweenness centrality per layer. |
| `organeyes friction` | Find articulation points per layer. |
| `organeyes path <src> <dst>` | Shortest directed path (all layers). |
| `organeyes gaps` | Detect missing single points of failure. |
| `organeyes chains <k>` | Show k‑hop neighborhoods for a node. |
| `organeyes board` | Emit a self‑contained HTML board (no external assets). |
| `organeyes brief <subgraph>` | Generate AI‑driven brief (uses `Judge::brief`). |
| `organeyes log` | Append a finding to the hash‑chained log. |
| `organeyes log-verify` | Verify integrity of the log chain. |

**Exit codes**

| Code | Meaning |
|------|----------|
| `0` | Success |
| `1` | Operational error (e.g., malformed input) |
| `2` | No results found |

---

## Build & Installation

```bash
# Install Rust toolchain (1.70+ recommended)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Clone repository
git clone https://github.com/yourorg/OrganEyes.git
cd OrganEyes

# Build (release)
cargo build --release

# Install globally
cargo install --path .
```

The binary `organeyes` will be placed in `~/.cargo/bin`.

---

## Configuration

| Variable | Description | Default |
|----------|-------------|---------|
| `ORGAN_EYES_GROQ_KEY` | Groq API key for AI judgment points. | *unset* (uses deterministic stub) |
| `ORGAN_EYES_LOG_FILE` | Path to the append‑only log. | `./organeyes.log` |
| `ORGAN_EYES_SEED` | Path to seed graph. | `seed/agency.graph.jsonl` |

Configuration can be supplied via environment variables or a `.env` file in the working directory.

---

## Testing

```bash
cargo test --all
```

All tests are deterministic and verify:

- Correctness of analytics
- Confidence propagation
- Integrity of the hash‑chained log
- HTML board renders without external resources

---

## Contributing

1. Fork the repository.  
2. Create a feature branch.  
3. Write tests for any new functionality.  
4. Ensure `cargo fmt` and `cargo clippy` pass.  
5. Submit a pull request.

Please respect the **controlled vocabulary** and the **neutrality doctrine** when adding data or code.

---

## License

OrganEyes is licensed under the **MIT License**. See `LICENSE` for full terms.

---

**End of README**
