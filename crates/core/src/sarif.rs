//! SARIF output support for dx

use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};

/// SARIF levels
#[derive(Debug, Clone, Copy)]
pub enum Level {
    Error,
    Warning,
    Note,
}

impl Level {
    pub fn as_str(&self) -> &'static str {
        match self {
            Level::Error => "error",
            Level::Warning => "warning",
            Level::Note => "note",
        }
    }
}

/// Emit SARIF JSON to stdout
pub fn emit_sarif(
    level: Level,
    code: &str,
    short: &str,
    long: Option<&str>,
    uri: Option<&str>,
) -> std::io::Result<()> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let ts = format!("{}", ts); // Simple timestamp for now

    let mut locations = Vec::new();
    if let Some(uri) = uri {
        locations.push(json!({
            "physicalLocation": {
                "artifactLocation": {
                    "uri": uri
                }
            }
        }));
    }

    let sarif = json!({
        "version": "2.1.0",
        "runs": [{
            "tool": {
                "driver": {
                    "name": "dx",
                    "informationUri": "https://github.com/bdelanghe/dotfiles",
                    "rules": [{
                        "id": code,
                        "shortDescription": {
                            "text": short
                        },
                        "fullDescription": {
                            "text": long.unwrap_or(short)
                        }
                    }]
                }
            },
            "invocations": [{
                "startTimeUtc": ts
            }],
            "results": [{
                "ruleId": code,
                "level": level.as_str(),
                "message": {
                    "text": short
                },
                "properties": if long.is_some() {
                    Some(json!({
                        "detail": long.unwrap()
                    }))
                } else {
                    None
                },
                "locations": if locations.is_empty() {
                    Value::Null
                } else {
                    Value::Array(locations)
                }
            }]
        }]
    });

    println!("{}", sarif);
    Ok(())
}
