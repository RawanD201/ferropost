//! What rspamd thinks of a mail before it is sent.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// rspamd's answer to `/checkv2`, as far as it is used.
#[derive(Debug, Deserialize)]
pub struct Checked {
    score: f64,
    #[serde(default)]
    thresholds: BTreeMap<String, Option<f64>>,
    #[serde(default)]
    symbols: BTreeMap<String, Symbol>,
}

#[derive(Debug, Deserialize)]
struct Symbol {
    #[serde(default)]
    score: f64,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    options: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Good,
    /// More than half way to being marked.
    Doubtful,
    /// Would be marked as spam.
    Spam,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Finding {
    pub name: String,
    pub score: f64,
    pub description: String,
    /// What it was found in: words, links.
    pub found: Vec<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct SpamScore {
    pub score: f64,
    /// From this score on mail is marked as spam.
    pub spam_from: f64,
    pub level: Level,
    /// What added points, most first.
    pub findings: Vec<Finding>,
}

/// Rules about the server that hands a mail over and its signatures. The
/// checked mail has neither yet: only its content and addresses count.
const ABOUT_THE_WAY: [&str; 13] = [
    "ARC_",
    "AUTH_NA",
    "BAD_REP_POLICIES",
    "DMARC_",
    "HFILTER_HELO_",
    "HFILTER_HOSTNAME_",
    "ONCE_RECEIVED",
    "RCVD_",
    "RDNS_",
    "R_DKIM_",
    "R_SPF_",
    "SPF_",
    "VIOLATED_DIRECT_SPF",
];
/// rspamd's own default for `add header`.
const SPAM_FROM: f64 = 6.0;

fn rounded(score: f64) -> f64 {
    // Adding 0 turns -0 into 0.
    (score * 100.0).round() / 100.0 + 0.0
}

pub fn summarise(checked: Checked) -> SpamScore {
    let spam_from = checked
        .thresholds
        .get("add header")
        .copied()
        .flatten()
        .filter(|t| *t > 0.0)
        .unwrap_or(SPAM_FROM);
    let mut score = checked.score;
    let mut findings = Vec::new();
    for (name, symbol) in checked.symbols {
        if ABOUT_THE_WAY.iter().any(|p| name.starts_with(p)) {
            score -= symbol.score;
        } else if symbol.score > 0.0 {
            findings.push(Finding {
                score: rounded(symbol.score),
                description: symbol.description.unwrap_or_default(),
                found: symbol.options.into_iter().take(5).collect(),
                name,
            });
        }
    }
    findings.sort_by(|a, b| b.score.total_cmp(&a.score));
    let score = rounded(score);
    let level = if score >= spam_from {
        Level::Spam
    } else if score >= spam_from / 2.0 {
        Level::Doubtful
    } else {
        Level::Good
    };
    SpamScore {
        score,
        spam_from,
        level,
        findings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(raw: &str) -> SpamScore {
        summarise(serde_json::from_str(raw).expect("answer"))
    }

    #[test]
    fn counts_the_mail_and_not_its_way() {
        let s = score(
            r#"{"score": 7.0, "required_score": 15.0,
                "thresholds": {"reject": 15.0, "add header": 6.0, "greylist": null},
                "symbols": {
                  "HFILTER_HOSTNAME_UNKNOWN": {"score": 2.5},
                  "DMARC_POLICY_REJECT": {"score": 2.0},
                  "MIME_HTML_ONLY": {"score": 0.2, "description": "Only HTML"},
                  "SUBJ_ALL_CAPS": {"score": 2.4, "options": ["29"]},
                  "MIME_GOOD": {"score": -0.1},
                  "ARC_NA": {"score": 0.0}}}"#,
        );
        assert_eq!(s.score, 2.5);
        assert_eq!(s.level, Level::Good);
        let names: Vec<_> = s.findings.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["SUBJ_ALL_CAPS", "MIME_HTML_ONLY"]);
        assert_eq!(s.findings[1].description, "Only HTML");
    }

    #[test]
    fn levels() {
        assert_eq!(score(r#"{"score": 2.99}"#).level, Level::Good);
        assert_eq!(score(r#"{"score": 3}"#).level, Level::Doubtful);
        assert_eq!(score(r#"{"score": 6}"#).level, Level::Spam);
        let own = score(r#"{"score": 4, "thresholds": {"add header": 4}}"#);
        assert_eq!((own.level, own.spam_from), (Level::Spam, 4.0));
        assert!(serde_json::from_str::<Checked>(r#"{"error": "x"}"#).is_err());
    }
}
