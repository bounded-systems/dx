use crate::errors::{DxError, DxErrorCode, Result};
use crate::nix::NixUtil;
use crate::xdg_paths::DxPaths;
use chrono;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Router index data structure
#[derive(Serialize, Deserialize, Clone, Debug)]
struct RouterIndexData {
    pub schema_version: u32,
    pub generated_at: String,
    pub flake_ref: String,
    pub flake_metadata: FlakeMetadata,
    pub apps: Vec<String>,
    pub packages: PackageInfo,
}

/// Main router index struct for managing the index
#[derive(Debug)]
pub struct RouterIndex {
    paths: DxPaths,
    data: Option<RouterIndexData>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FlakeMetadata {
    #[serde(rename = "lastModified")]
    pub last_modified: Option<u64>,
    pub rev: Option<String>,
    pub dirty: Option<bool>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PackageInfo {
    pub system: String,
    pub names: Vec<String>,
}

pub struct RouterIndexManager;

// RouterIndexManager kept for potential future use
impl RouterIndexManager {
    /// Get the default index path
    pub fn get_index_path() -> Result<PathBuf> {
        let dx_paths = DxPaths::new()
            .map_err(|_| DxError::new(DxErrorCode::DXE1001, "Failed to initialize DX paths"))?;

        Ok(dx_paths.state_root.join("router").join("index.json"))
    }
}

/// Type of tool resolution
#[derive(Debug, Clone)]
pub enum ToolKind {
    App(String),
    Package(String),
}

impl ToolKind {
    pub fn to_attr(&self, flake_ref: &str) -> String {
        match self {
            ToolKind::App(name) => format!("{}#{}", flake_ref, name),
            ToolKind::Package(name) => format!("{}#{}", flake_ref, name),
        }
    }
}

/// Resolved tool with execution capability
#[derive(Debug, Clone)]
pub enum ResolvedTool {
    App { name: String, flake_ref: String },
    Package { name: String, flake_ref: String },
}

impl ResolvedTool {
    pub fn route_type(&self) -> &'static str {
        match self {
            ResolvedTool::App { .. } => "app",
            ResolvedTool::Package { .. } => "package",
        }
    }

    pub fn execute(&self, args: &[String]) -> Result<()> {
        let attr = match self {
            ResolvedTool::App { name, flake_ref } => {
                format!("{}#{}", flake_ref, name)
            }
            ResolvedTool::Package { name, flake_ref } => {
                format!("{}#{}", flake_ref, name)
            }
        };

        // Use nix run to execute the resolved tool
        crate::nix::NixUtil::run(&attr, args)
    }
}

impl RouterIndex {
    /// Create a new RouterIndex instance
    pub fn new() -> RouterIndex {
        let paths = DxPaths::new().expect("Failed to get DX paths");
        RouterIndex { paths, data: None }
    }

    /// Check if the router index needs to be refreshed
    pub fn needs_refresh(&self) -> Result<bool> {
        let index_path = self.paths.router_index_path();

        // If index doesn't exist, we need to create it
        if !index_path.exists() {
            return Ok(true);
        }

        // If we don't have data loaded, load it
        if self.data.is_none() {
            return Ok(true);
        }

        // Check if flake has changed since last index generation
        let flake_ref = ".";
        match NixUtil::flake_metadata(flake_ref) {
            Ok(metadata) => {
                let data = self.data.as_ref().unwrap();
                let current_modified = metadata.get("lastModified").and_then(|v| v.as_u64());
                let current_rev = metadata.get("rev").and_then(|v| v.as_str());

                if current_modified != data.flake_metadata.last_modified {
                    return Ok(true);
                }

                if current_rev != data.flake_metadata.rev.as_deref() {
                    return Ok(true);
                }

                Ok(false)
            }
            Err(_) => {
                // If we can't get metadata, assume we need refresh
                Ok(true)
            }
        }
    }

    /// Refresh the router index by generating it from the flake
    pub fn refresh(&mut self) -> Result<()> {
        let flake_ref = ".";
        let index_dir = self.paths.router_index_dir();
        let index_path = self.paths.router_index_path();

        eprintln!("🔄 Generating router index for {}...", flake_ref);

        // Create index directory
        fs::create_dir_all(&index_dir).map_err(|e| {
            DxError::new(
                DxErrorCode::DXE1001,
                format!("Failed to create index directory: {}", e),
            )
        })?;

        // Get flake metadata
        let metadata = NixUtil::flake_metadata(flake_ref)?;
        let flake_meta = FlakeMetadata {
            last_modified: metadata.get("lastModified").and_then(|v| v.as_u64()),
            rev: metadata
                .get("rev")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            dirty: metadata.get("dirty").and_then(|v| v.as_bool()),
        };

        // Discover apps
        let apps = NixUtil::list_apps(flake_ref).unwrap_or_else(|_| {
            eprintln!("   Warning: Could not list apps, using empty list");
            vec![]
        });

        // Discover packages
        let system = NixUtil::current_system()?;
        let packages = NixUtil::list_packages(flake_ref).unwrap_or_else(|_| {
            eprintln!("   Warning: Could not list packages, using empty list");
            vec![]
        });

        let index_data = RouterIndexData {
            schema_version: 1,
            generated_at: chrono::Utc::now().to_rfc3339(),
            flake_ref: flake_ref.to_string(),
            flake_metadata: flake_meta,
            apps,
            packages: PackageInfo {
                system,
                names: packages,
            },
        };

        // Save index
        let content = serde_json::to_string_pretty(&index_data).map_err(|e| {
            DxError::new(
                DxErrorCode::DXE1001,
                format!("Failed to serialize index: {}", e),
            )
        })?;

        fs::write(&index_path, content).map_err(|e| {
            DxError::new(
                DxErrorCode::DXE1001,
                format!("Failed to write index: {}", e),
            )
        })?;

        eprintln!(
            "✅ Router index generated: {} apps, {} packages",
            index_data.apps.len(),
            index_data.packages.names.len()
        );

        // Store the data in our instance
        self.data = Some(index_data);

        Ok(())
    }

    /// Resolve a tool name to a ResolvedTool if it exists in the index
    pub fn resolve_tool(&mut self, tool: &str) -> Result<Option<ResolvedTool>> {
        // Load data if not present
        if self.data.is_none() {
            let index_path = self.paths.router_index_path();
            if index_path.exists() {
                let content = fs::read_to_string(&index_path).map_err(|e| {
                    DxError::new(DxErrorCode::DXE1001, format!("Failed to read index: {}", e))
                })?;

                let data: RouterIndexData = serde_json::from_str(&content).map_err(|e| {
                    DxError::new(
                        DxErrorCode::DXE1001,
                        format!("Failed to parse index JSON: {}", e),
                    )
                })?;

                self.data = Some(data);
            } else {
                // No index exists
                return Ok(None);
            }
        }

        let data = self.data.as_ref().unwrap();

        // Check apps first (preferred)
        if data.apps.contains(&tool.to_string()) {
            return Ok(Some(ResolvedTool::App {
                name: tool.to_string(),
                flake_ref: data.flake_ref.clone(),
            }));
        }

        // Check packages
        if data.packages.names.contains(&tool.to_string()) {
            return Ok(Some(ResolvedTool::Package {
                name: tool.to_string(),
                flake_ref: data.flake_ref.clone(),
            }));
        }

        Ok(None)
    }
}
