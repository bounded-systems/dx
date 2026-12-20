use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{env, fs, path::Path};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ToolMapping {
    name: String,
    #[serde(default)]
    aliases: Vec<String>,
    packages: Vec<Package>,
    platforms: Vec<String>,
    notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Package {
    flake_attr: String,
    bin: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CuratedDatabase {
    version: u32,
    tools: Vec<ToolMapping>,
}

fn main() -> Result<()> {
    // Tell cargo to rerun if the mapping file changes
    println!("cargo:rerun-if-changed=../data/tools/mapping.toml");

    let manifest_dir = env::var("CARGO_MANIFEST_DIR")?;
    let mapping_path = Path::new(&manifest_dir)
        .parent()
        .unwrap()
        .join("data/tools/mapping.toml");

    if !mapping_path.exists() {
        return Err(anyhow::anyhow!(
            "Mapping file not found: {}",
            mapping_path.display()
        ));
    }

    // Read and parse the mapping file
    let mapping_content =
        fs::read_to_string(&mapping_path).context("Failed to read mapping file")?;

    let tools: toml::Value =
        toml::from_str(&mapping_content).context("Failed to parse mapping TOML")?;

    let tool_mappings: Vec<ToolMapping> = tools
        .get("tool")
        .and_then(|v| v.as_array())
        .context("No 'tool' array found in mapping file")?
        .iter()
        .map(|v| v.clone().try_into())
        .collect::<Result<Vec<_>, _>>()
        .context("Failed to deserialize tool mappings")?;

    let database = CuratedDatabase {
        version: 1,
        tools: tool_mappings,
    };

    // Serialize to bincode for fast embedding
    let serialized =
        bincode::serialize(&database).context("Failed to serialize curated database")?;

    // Write to output directory
    let out_dir = env::var("OUT_DIR")?;
    let output_path = Path::new(&out_dir).join("curated_mapping.bin");

    fs::write(&output_path, &serialized).context("Failed to write serialized mapping")?;

    println!(
        "Generated curated mapping: {} tools, {} bytes",
        database.tools.len(),
        serialized.len()
    );

    Ok(())
}
