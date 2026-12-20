use std::{fs, path::PathBuf};

#[derive(Debug, Clone)]
pub struct SemanticRef {
    pub domain: String,
    pub resource: Option<String>,
    pub verb: String,
}

#[derive(Debug, Clone)]
pub enum Entry {
    /// e.g. `cmd: devshell enter - Enter nix shell` (2-part) or `cmd: home config apply - Apply configuration` (3-part)
    Cmd {
        domain: String,
        resource: Option<String>,
        verb: String,
        summary: String,
    },
    /// e.g. `alias: env:report -> devshell report`
    Alias { legacy: String, target: SemanticRef },
}

fn trim(s: &str) -> String {
    s.trim().to_string()
}

pub fn parse_manifest(path: &PathBuf) -> Vec<Entry> {
    let domain = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("unknown");
    parse_manifest_with_domain(path, domain)
}

pub fn parse_manifest_with_domain(path: &PathBuf, default_domain: &str) -> Vec<Entry> {
    let Ok(txt) = fs::read_to_string(path) else {
        return vec![];
    };
    let mut out = Vec::new();
    for line in txt.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }

        if let Some(rest) = l.strip_prefix("cmd:") {
            // Handle both spaced and colon forms
            if rest.trim_start().starts_with(' ') {
                // Spaced form: "cmd: domain [resource] verb - Summary"
                // Look for " - " (space-dash-space) separator, but be careful about hyphens in command names
                let (lhs, summary) = if let Some(pos) = rest.find(" - ") {
                    // Found proper separator with spaces around dash
                    let lhs = rest[..pos].trim();
                    let summary = rest[pos + 3..].trim();
                    (lhs, summary)
                } else {
                    // No proper separator found - treat whole thing as command with no summary
                    (rest.trim(), "")
                };
                let lhs = trim(lhs);
                let summary = trim(summary);
                let mut toks = lhs.split_whitespace();

                let tokens: Vec<String> = toks.map(trim).collect();
                match tokens.len() {
                    2 => {
                        // 2-part: domain verb
                        let domain = &tokens[0];
                        let verb = &tokens[1];
                        if !domain.is_empty() && !verb.is_empty() {
                            out.push(Entry::Cmd {
                                domain: domain.clone(),
                                resource: None,
                                verb: verb.clone(),
                                summary,
                            });
                        }
                    }
                    3 => {
                        // 3-part: domain resource verb
                        let domain = &tokens[0];
                        let resource = &tokens[1];
                        let verb = &tokens[2];
                        if !domain.is_empty() && !resource.is_empty() && !verb.is_empty() {
                            out.push(Entry::Cmd {
                                domain: domain.clone(),
                                resource: Some(resource.clone()),
                                verb: verb.clone(),
                                summary,
                            });
                        }
                    }
                    _ => {
                        // Skip invalid formats
                        eprintln!(
                            "Warning: Invalid cmd format in {}: {}",
                            path.display(),
                            line
                        );
                    }
                }
            } else {
                // Colon form: "cmd:verb" or "cmd:resource:verb"
                let mut parts = rest.splitn(2, " - ");
                let lhs = trim(parts.next().unwrap_or(""));
                let summary = trim(parts.next().unwrap_or(""));

                let colon_parts: Vec<&str> = lhs.split(':').collect();
                match colon_parts.len() {
                    1 => {
                        // cmd:verb
                        let verb = trim(colon_parts[0]);
                        if !verb.is_empty() {
                            out.push(Entry::Cmd {
                                domain: default_domain.to_string(),
                                resource: None,
                                verb,
                                summary,
                            });
                        }
                    }
                    2 => {
                        // cmd:resource:verb
                        let resource = trim(colon_parts[0]);
                        let verb = trim(colon_parts[1]);
                        if !resource.is_empty() && !verb.is_empty() {
                            out.push(Entry::Cmd {
                                domain: default_domain.to_string(),
                                resource: Some(resource),
                                verb,
                                summary,
                            });
                        }
                    }
                    _ => {
                        eprintln!(
                            "Warning: Complex colon cmd format in {}: {}",
                            path.display(),
                            line
                        );
                    }
                }
            }
        } else if let Some(rest) = l.strip_prefix("alias:") {
            // form: legacy -> domain [resource] verb
            let mut parts = rest.splitn(2, "->");
            let legacy = trim(parts.next().unwrap_or(""));
            let rhs = trim(parts.next().unwrap_or(""));

            if rhs.contains(':') {
                // Handle colon form in target: "resource:verb" or "verb"
                let colon_parts: Vec<&str> = rhs.split(':').collect();
                match colon_parts.len() {
                    1 => {
                        let verb = trim(colon_parts[0]);
                        if !legacy.is_empty() && !verb.is_empty() {
                            out.push(Entry::Alias {
                                legacy,
                                target: SemanticRef {
                                    domain: default_domain.to_string(),
                                    resource: None,
                                    verb,
                                },
                            });
                        }
                    }
                    2 => {
                        let resource = trim(colon_parts[0]);
                        let verb = trim(colon_parts[1]);
                        if !legacy.is_empty() && !resource.is_empty() && !verb.is_empty() {
                            out.push(Entry::Alias {
                                legacy,
                                target: SemanticRef {
                                    domain: default_domain.to_string(),
                                    resource: Some(resource),
                                    verb,
                                },
                            });
                        }
                    }
                    _ => {
                        eprintln!(
                            "Warning: Complex colon alias format in {}: {}",
                            path.display(),
                            line
                        );
                    }
                }
            } else {
                // Handle spaced form: "domain [resource] verb"
                let mut toks = rhs.split_whitespace();
                let tokens: Vec<String> = toks.map(trim).collect();

                match tokens.len() {
                    2 => {
                        // 2-part: domain verb
                        let domain = &tokens[0];
                        let verb = &tokens[1];
                        if !legacy.is_empty() && !domain.is_empty() && !verb.is_empty() {
                            out.push(Entry::Alias {
                                legacy,
                                target: SemanticRef {
                                    domain: domain.clone(),
                                    resource: None,
                                    verb: verb.clone(),
                                },
                            });
                        }
                    }
                    3 => {
                        // 3-part: domain resource verb
                        let domain = &tokens[0];
                        let resource = &tokens[1];
                        let verb = &tokens[2];
                        if !legacy.is_empty()
                            && !domain.is_empty()
                            && !resource.is_empty()
                            && !verb.is_empty()
                        {
                            out.push(Entry::Alias {
                                legacy,
                                target: SemanticRef {
                                    domain: domain.clone(),
                                    resource: Some(resource.clone()),
                                    verb: verb.clone(),
                                },
                            });
                        }
                    }
                    _ => {
                        eprintln!(
                            "Warning: Invalid alias format in {}: {}",
                            path.display(),
                            line
                        );
                    }
                }
            }
        }
    }
    out
}
