use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// A single immutable record in the finding log.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Finding {
    /// Sequential identifier.
    pub seq: u64,
    /// Timestamp in milliseconds since the UNIX epoch.
    pub timestamp_ms: u64,
    /// Actor that created the record.
    pub actor: String,
    /// Kind/category of the finding.
    pub kind: String,
    /// Arbitrary textual body.
    pub body: String,
    /// Hash of the previous record in the chain.
    pub prev_hash: String,
    /// Hash of this record (including `prev_hash`).
    pub record_hash: String,
}

/// The constant that represents the previous‑hash of the genesis record.
pub const GENESIS_PREV: &str =
    "sha256:0000000000000000000000000000000000000000000000000000000000000000";

/// Computes the SHA‑256 hash for a record's canonical string representation.
///
/// The string is formed as:
/// `"{seq}\\n{timestamp_ms}\\n{actor}\\n{kind}\\n{body}\\n{prev_hash}"`.
fn hash_record(
    seq: u64,
    timestamp_ms: u64,
    actor: &str,
    kind: &str,
    body: &str,
    prev_hash: &str,
) -> String {
    let data = format!(
        "{seq}\n{timestamp_ms}\n{actor}\n{kind}\n{body}\n{prev_hash}"
    );
    let mut hasher = Sha256::new();
    hasher.update(data.as_bytes());
    let result = hasher.finalize();
    format!("sha256:{:x}", result)
}

/// Append‑only, hash‑chained log of findings.
pub struct FindingLog {
    path: PathBuf,
    records: Vec<Finding>,
}

impl FindingLog {
    /// Opens a log at `path`. If the file does not exist, an empty log is created.
    ///
    /// Existing files are parsed line‑by‑line as JSON `Finding`s. After parsing,
    /// the chain integrity is verified; any failure yields an `Err` with a
    /// descriptive message.
    pub fn open(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self {
                path: path.to_path_buf(),
                records: Vec::new(),
            });
        }

        let file = File::open(path).map_err(|e| e.to_string())?;
        let reader = BufReader::new(file);
        let mut records = Vec::new();

        for (idx, line) in reader.lines().enumerate() {
            let line = line.map_err(|e| e.to_string())?;
            if line.trim().is_empty() {
                continue;
            }
            let rec: Finding =
                serde_json::from_str(&line).map_err(|e| format!("line {idx}: {e}"))?;
            records.push(rec);
        }

        let log = Self {
            path: path.to_path_buf(),
            records,
        };
        log.verify()?;
        Ok(log)
    }

    /// Appends a new record to the log.
    ///
    /// Returns `Err` if any of the required fields are empty or on I/O failure.
    pub fn append(&mut self, actor: &str, kind: &str, body: &str) -> Result<(), String> {
        if actor.is_empty() || kind.is_empty() || body.is_empty() {
            return Err("actor, kind, and body must be non‑empty".to_string());
        }

        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_millis() as u64;

        let seq = self.records.len() as u64;
        let prev_hash = if let Some(prev) = self.records.last() {
            prev.record_hash.clone()
        } else {
            GENESIS_PREV.to_string()
        };

        let record_hash = hash_record(seq, timestamp_ms, actor, kind, body, &prev_hash);
        let new = Finding {
            seq,
            timestamp_ms,
            actor: actor.to_string(),
            kind: kind.to_string(),
            body: body.to_string(),
            prev_hash,
            record_hash,
        };
        self.records.push(new);

        // Persist atomically.
        let tmp_path = self.path.with_extension("tmp");
        {
            let mut tmp = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&tmp_path)
                .map_err(|e| e.to_string())?;
            for rec in &self.records {
                let line = serde_json::to_string(rec).map_err(|e| e.to_string())?;
                writeln!(tmp, "{line}").map_err(|e| e.to_string())?;
            }
            tmp.flush().map_err(|e| e.to_string())?;
        }
        fs::rename(&tmp_path, &self.path).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Verifies the integrity of the entire log.
    ///
    /// Checks that each record’s hash matches a freshly computed hash and that
    /// each `prev_hash` correctly links to the preceding record (the first
    /// record must link to `GENESIS_PREV`).  Returns an `Err` naming the first
    /// failing sequence number.
    pub fn verify(&self) -> Result<(), String> {
        for (i, rec) in self.records.iter().enumerate() {
            let expected_hash = hash_record(
                rec.seq,
                rec.timestamp_ms,
                &rec.actor,
                &rec.kind,
                &rec.body,
                &rec.prev_hash,
            );
            if rec.record_hash != expected_hash {
                return Err(format!("hash mismatch at seq {}", rec.seq));
            }
            if i == 0 {
                if rec.prev_hash != GENESIS_PREV {
                    return Err(format!("invalid genesis prev_hash at seq {}", rec.seq));
                }
            } else {
                let prev = &self.records[i - 1];
                if rec.prev_hash != prev.record_hash {
                    return Err(format!("broken chain at seq {}", rec.seq));
                }
            }
        }
        Ok(())
    }

    /// Returns an immutable slice of all records.
    pub fn records(&self) -> &[Finding] {
        &self.records
    }

    /// Returns the number of records in the log.
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use std::fs;
    use std::path::PathBuf;

    fn unique_temp_path() -> PathBuf {
        let mut p = env::temp_dir();
        let name = format!(
            "finding_log_test_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        p.push(name);
        p
    }

    #[test]
    fn test_append_and_verify() {
        let path = unique_temp_path();
        let mut log = FindingLog::open(&path).expect("should open new log");
        log.append("alice", "type1", "first body")
            .expect("append 1");
        log.append("bob", "type2", "second body")
            .expect("append 2");
        log.append("carol", "type3", "third body")
            .expect("append 3");
        assert_eq!(log.len(), 3);
        log.verify().expect("verification should pass");

        // Reopen and verify again.
        let log2 = FindingLog::open(&path).expect("reopen should succeed");
        assert_eq!(log2.len(), 3);
        log2.verify().expect("verification after reopen");
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn test_tamper_detection() {
        let path = unique_temp_path();
        let mut log = FindingLog::open(&path).expect("open");
        log.append("alice", "type1", "first body")
            .expect("append");
        log.append("bob", "type2", "second body")
            .expect("append");
        // Corrupt the file by appending garbage.
        {
            let mut f = OpenOptions::new()
                .append(true)
                .open(&path)
                .expect("open for append");
            writeln!(f, "corrupted line").expect("write corrupt");
        }
        let result = FindingLog::open(&path);
        assert!(result.is_err(), "opening corrupted log should fail");
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn test_in_memory_corruption_detection() {
        let path = unique_temp_path();
        let mut log = FindingLog::open(&path).expect("open");
        log.append("alice", "type1", "body").expect("append");
        assert!(log.verify().is_ok());

        // Mutate a record's body.
        if let Some(first) = log.records.get_mut(0) {
            first.body = "tampered".to_string();
        }
        let err = log.verify().expect_err("should detect tampered body");
        assert!(err.contains("hash mismatch"));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn test_empty_actor_rejected() {
        let path = unique_temp_path();
        let mut log = FindingLog::open(&path).expect("open");
        let err = log.append("", "type", "body").expect_err("should reject");
        assert!(err.contains("non‑empty"));
        let _ = fs::remove_file(&path);
    }
}
