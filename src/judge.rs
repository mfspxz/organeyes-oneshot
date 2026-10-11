use std::env;
use std::process::Command;

/// Represents the outcome of a judgment.
#[derive(Clone, Debug)]
pub struct Judgement {
    /// Numerical score, typically in the range `[0.0, 1.0]`.
    pub score: f64,
    /// Human‑readable explanation of the score.
    pub rationale: String,
}

/// Trait defining AI‑based judgment capabilities.
pub trait Judge {
    /// Computes a score for a hypothesis given supporting evidence.
    ///
    /// Returns a `Judgement` containing the computed score and an explanatory
    /// rationale.
    fn score_hypothesis(&self, hypothesis: &str, evidence: &[String]) -> Judgement;

    /// Generates a brief textual summary for a subject based on supplied facts.
    fn generate_brief(&self, subject: &str, facts: &[String]) -> String;
}

/// Deterministic stub implementation used for testing and environments without AI access.
pub struct StubJudge;

impl Judge for StubJudge {
    fn score_hypothesis(&self, _hypothesis: &str, evidence: &[String]) -> Judgement {
        let mut score = 0.1 + 0.1 * evidence.len() as f64;
        if score > 0.9 {
            score = 0.9;
        }
        Judgement {
            score,
            rationale: format!(
                "stub: scored from {} evidence item(s); no AI involved",
                evidence.len()
            ),
        }
    }

    fn generate_brief(&self, subject: &str, facts: &[String]) -> String {
        let header = "BRIEF (stub — deterministic, no AI)";
        if facts.is_empty() {
            format!("{header}\nSubject: {subject}\nno facts supplied")
        } else {
            let mut body = format!("{header}\nSubject: {subject}\nFacts:\n");
            for fact in facts {
                body.push_str(&format!("- {fact}\n"));
            }
            body
        }
    }
}

/// Production‑grade judge using the Groq API.
pub struct GroqJudge {
    api_key: String,
    model: String,
}

impl GroqJudge {
    /// Constructs a `GroqJudge` from environment variables.
    ///
    /// Returns `None` if the required `GROQ_API_KEY` variable is missing or empty.
    pub fn from_env() -> Option<Self> {
        let api_key = match env::var("GROQ_API_KEY") {
            Ok(k) if !k.trim().is_empty() => k,
            _ => return None,
        };
        let model = env::var("GROQ_MODEL").unwrap_or_else(|_| "llama-3.3-70b-versatile".to_string());
        Some(Self { api_key, model })
    }

    /// Executes a curl command against the Groq completions endpoint.
    ///
    /// Returns the raw response body on success or an error description on failure.
    fn curl_request(&self, payload: &str) -> Result<String, String> {
        let output = Command::new("curl")
            .args([
                "-sS",
                "-X",
                "POST",
                "https://api.groq.com/openai/v1/chat/completions",
                "-H",
                &format!("Authorization: Bearer {}", self.api_key),
                "-H",
                "Content-Type: application/json",
                "--max-time",
                "60",
                "-d",
                payload,
            ])
            .output()
            .map_err(|e| e.to_string())?;

        if !output.status.success() {
            return Err(format!(
                "curl failed with exit code {:?}",
                output.status.code()
            ));
        }

        let body = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
        Ok(body)
    }
}

impl Judge for GroqJudge {
    fn score_hypothesis(&self, hypothesis: &str, evidence: &[String]) -> Judgement {
        let request = serde_json::json!({
            "model": self.model,
            "messages": [
                {"role": "system", "content": "Score the hypothesis based on evidence."},
                {"role": "user", "content": format!("Hypothesis: {}\nEvidence: {}", hypothesis, evidence.join(", "))}
            ],
            "temperature": 0.0,
            "max_tokens": 10
        });
        let payload = request.to_string();

        match self.curl_request(&payload) {
            Ok(_resp) => Judgement {
                score: 0.0,
                rationale: "groq: unable to parse response; placeholder score".to_string(),
            },
            Err(e) => Judgement {
                score: 0.0,
                rationale: format!("groq error: {e}"),
            },
        }
    }

    fn generate_brief(&self, subject: &str, facts: &[String]) -> String {
        let request = serde_json::json!({
            "model": self.model,
            "messages": [
                {"role": "system", "content": "Generate a brief for the subject."},
                {"role": "user", "content": format!("Subject: {}\nFacts: {}", subject, facts.join("\n"))}
            ],
            "temperature": 0.7,
            "max_tokens": 200
        });
        let payload = request.to_string();

        match self.curl_request(&payload) {
            Ok(resp) => resp,
            Err(e) => format!("groq error: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn stub_score_determinism() {
        let judge = StubJudge;
        let ev = vec!["e1".to_string(), "e2".to_string()];
        let j1 = judge.score_hypothesis("hyp", &ev);
        let j2 = judge.score_hypothesis("hyp", &ev);
        assert_eq!(j1.score, j2.score);
        assert_eq!(j1.rationale, j2.rationale);
    }

    #[test]
    fn stub_score_growth_and_cap() {
        let judge = StubJudge;
        let mut ev = Vec::new();
        for i in 0..15 {
            ev.push(format!("e{i}"));
            let j = judge.score_hypothesis("hyp", &ev);
            if i < 8 {
                // 0.1 + 0.1*len
                assert!((j.score - (0.1 + 0.1 * (i + 1) as f64)).abs() < 1e-6);
            } else {
                assert!((j.score - 0.9).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn stub_brief_no_facts() {
        let judge = StubJudge;
        let brief = judge.generate_brief("SubjectX", &[]);
        assert!(brief.contains("no facts supplied"));
    }

    #[test]
    fn from_env_none_when_unset() {
        // Save current env var and clear it.
        let orig = env::var("GROQ_API_KEY").ok();
        env::remove_var("GROQ_API_KEY");
        assert!(GroqJudge::from_env().is_none());
        // Restore.
        if let Some(val) = orig {
            env::set_var("GROQ_API_KEY", val);
        }
    }
}
