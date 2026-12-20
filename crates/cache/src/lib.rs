pub mod filemap;

use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheKey {
    pub tool: String,
    pub platform: String,
    pub project_id: String,
    pub flake_lock_digest: String,
    pub devshell_map_digest: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EntrySource {
    Project,
    Curated,
    Dynamic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheEntry {
    pub tool: String,
    pub store_path: String,
    pub pkg_attr: Option<String>,
    pub version: Option<String>,
    pub source: EntrySource,
    pub created_at: DateTime<Utc>,
    pub last_verified_at: Option<DateTime<Utc>>,
}

pub trait LookupCache: Send + Sync {
    fn get(&self, key: &CacheKey) -> Result<Option<CacheEntry>>;
    fn put(&self, key: CacheKey, entry: CacheEntry) -> Result<()>;
    fn invalidate_project(&self, project_id: &str) -> Result<()>;
    fn clear(&self) -> Result<()>;
}
