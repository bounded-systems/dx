use crate::errors::{DxError, DxErrorCode};
use serde_json::{json, Value};
use std::env;
use std::io;

/// SARIF emission levels
#[derive(Debug, Clone, Copy)]
pub enum Level {
    Error,
    Warning,
    Note,
}

impl Level {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Note => "note",
        }
    }
}

/// Emit human-readable error line to stderr (matches install.sh dx_human format)
pub fn emit_human(code: &DxErrorCode, short: &str) {
    eprintln!("dx: [{}] {}", code, short);
}

/// Emit SARIF 2.1.0 JSON to stdout (matches install.sh format)
pub fn emit_sarif(
    level: Level,
    code: &DxErrorCode,
    short: &str,
    long: Option<&str>,
    uri: Option<&str>,
) -> io::Result<()> {
    let ts = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();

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
                        "id": code.to_string(),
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
                "ruleId": code.to_string(),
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

/// Handle error with appropriate output based on DX_SARIF environment variable
pub fn handle_error(err: &DxError) {
    // Always emit human-readable error to stderr
    emit_human(&err.code, &err.short);

    // Emit SARIF if requested
    if env::var("DX_SARIF").unwrap_or_default() == "1" {
        let _ = emit_sarif(
            Level::Error,
            &err.code,
            &err.short,
            err.long.as_deref(),
            err.uri.as_deref(),
        );
    }
}

/// Emit a warning with SARIF support
pub fn warn(code: DxErrorCode, short: &str, long: Option<&str>, uri: Option<&str>) {
    emit_human(&code, short);

    if env::var("DX_SARIF").unwrap_or_default() == "1" {
        let _ = emit_sarif(Level::Warning, &code, short, long, uri);
    }
}

/// Emit a note with SARIF support
pub fn note(short: &str, long: Option<&str>, uri: Option<&str>) {
    // Use a generic info code for notes
    let code = DxErrorCode::DXE1011; // Reuse for info messages

    if env::var("DX_SARIF").unwrap_or_default() == "1" {
        let _ = emit_sarif(Level::Note, &code, short, long, uri);
    }
}
