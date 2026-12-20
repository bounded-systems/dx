use crate::manifest::{parse_manifest_with_domain, Entry, SemanticRef};
use crate::xdg_paths::DxPaths;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
};

#[derive(Default, Debug)]
pub struct DomainNode {
    pub top_level: BTreeMap<String, String>, // verb -> summary (2-part)
    pub by_resource: BTreeMap<String, BTreeMap<String, String>>, // resource -> (verb -> summary) (3-part)
}

#[derive(Default)]
pub struct HelpTree {
    pub domains: BTreeMap<String, DomainNode>,
    pub aliases: BTreeMap<String, SemanticRef>,
}

impl HelpTree {
    pub fn add_entry(&mut self, e: Entry) {
        match e {
            Entry::Cmd {
                domain,
                resource,
                verb,
                summary,
            } => {
                let domain_node = self.domains.entry(domain).or_default();
                match resource {
                    Some(r) => {
                        domain_node
                            .by_resource
                            .entry(r)
                            .or_default()
                            .insert(verb, summary);
                    }
                    None => {
                        domain_node.top_level.insert(verb, summary);
                    }
                }
            }
            Entry::Alias { legacy, target } => {
                self.aliases.insert(legacy, target);
            }
        }
    }
}

fn ext_roots() -> Vec<PathBuf> {
    let mut v = Vec::new();

    // XDG config extensions
    if let Ok(dx_paths) = DxPaths::new() {
        v.push(dx_paths.config_root.join("ext"));
    }

    // Repo-local support
    if let Ok(current_dir) = std::env::current_dir() {
        v.push(current_dir.join(".dx/ext"));
        v.push(current_dir.join("ext")); // Also check ext/ directly
    }

    v
}

pub fn collect_help() -> HelpTree {
    let mut tree = HelpTree::default();
    let mut seen_domains = BTreeSet::new();

    for root in ext_roots() {
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for ent in entries.flatten() {
            if !ent.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
                continue;
            }

            let domain = ent.file_name().to_string_lossy().to_string();

            // Try different manifest file names
            let manifest_paths = [
                ent.path().join("manifest"),
                ent.path().join("manifest.toml"),
            ];

            let mut found_manifest = false;
            for manifest_path in &manifest_paths {
                if manifest_path.exists() {
                    for e in parse_manifest_with_domain(manifest_path, &domain) {
                        tree.add_entry(e);
                    }
                    seen_domains.insert(domain.clone());
                    found_manifest = true;
                    break;
                }
            }

            // If no manifest found, create empty domain entry for visibility
            if !found_manifest {
                tree.domains.entry(domain).or_default();
            }
        }
    }

    tree
}

pub fn print_help() {
    let tree = collect_help();

    println!("dx - Development Experience CLI\n");
    println!("Usage:");
    println!("  dx <domain> <verb> [args]");
    println!("  dx <domain> <resource> <verb> [args]");
    println!("  dx <legacy-alias> [args]      # compatibility\n");

    if tree.domains.is_empty() {
        println!("No extensions found. Install extensions with 'dx ext install <ext>'");
        return;
    }

    println!("Domains:");
    for (domain, node) in &tree.domains {
        println!("  {domain}");

        // Print top-level verbs (2-part commands)
        if !node.top_level.is_empty() {
            for (verb, summary) in &node.top_level {
                println!("    {} - {}", verb, summary);
            }
        }

        // Print resource-scoped verbs (3-part commands)
        if !node.by_resource.is_empty() {
            for (resource, verbs) in &node.by_resource {
                for (verb, summary) in verbs {
                    println!("    {resource} {verb} - {summary}");
                }
            }
        }

        // Show if domain has no commands
        if node.top_level.is_empty() && node.by_resource.is_empty() {
            println!("    (no commands declared; manifest missing)");
        }

        println!();
    }

    if !tree.aliases.is_empty() {
        println!("Legacy aliases:");
        for (legacy, target) in &tree.aliases {
            match &target.resource {
                Some(resource) => {
                    println!(
                        "  {:<18} → {} {} {}",
                        legacy, target.domain, resource, target.verb
                    );
                }
                None => {
                    println!("  {:<18} → {} {}", legacy, target.domain, target.verb);
                }
            }
        }
    }
}
