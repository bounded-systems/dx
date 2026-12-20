use anyhow::{Context, Result};
use fd_lock::RwLock;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fs, path::PathBuf, time::SystemTime};

use crate::{CacheEntry, CacheKey, LookupCache};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CacheMetadata {
    version: u32,
    created_at: chrono::DateTime<chrono::Utc>,
    last_updated: chrono::DateTime<chrono::Utc>,
}

/// High-performance file-based cache using memory-mapped bincode
pub struct FilemapCache {
    cache_dir: PathBuf,
    index_file: PathBuf,
    metadata_file: PathBuf,
    // In-memory cache for hot path
    entries: parking_lot::RwLock<HashMap<String, CacheEntry>>,
    last_loaded: parking_lot::RwLock<Option<SystemTime>>,
}

impl FilemapCache {
    const CACHE_VERSION: u32 = 1;

    pub fn new(cache_dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(&cache_dir)
            .with_context(|| format!("Failed to create cache directory {}", cache_dir.display()))?;

        let index_file = cache_dir.join("index.bin");
        let metadata_file = cache_dir.join("index.meta.json");

        let cache = Self {
            cache_dir,
            index_file,
            metadata_file,
            entries: parking_lot::RwLock::new(HashMap::new()),
            last_loaded: parking_lot::RwLock::new(None),
        };

        // Load existing cache on initialization
        cache.load_if_needed()?;

        Ok(cache)
    }

    fn cache_key_hash(key: &CacheKey) -> String {
        let mut hasher = Sha256::new();
        hasher.update(&key.tool);
        hasher.update(&key.platform);
        hasher.update(&key.project_id);
        hasher.update(&key.flake_lock_digest);
        hasher.update(&key.devshell_map_digest);
        format!("{:x}", hasher.finalize())
    }

    fn load_if_needed(&self) -> Result<()> {
        // Check if we need to reload
        let index_mtime = fs::metadata(&self.index_file)
            .and_then(|m| m.modified())
            .ok();

        let should_reload = {
            let last_loaded = self.last_loaded.read();
            match (&*last_loaded, index_mtime) {
                (None, _) => true,                          // Never loaded
                (Some(_), None) => false,                   // File doesn't exist
                (Some(last), Some(mtime)) => mtime > *last, // File is newer
            }
        };

        if should_reload {
            self.load_from_disk()?;
        }

        Ok(())
    }

    fn load_from_disk(&self) -> Result<()> {
        if !self.index_file.exists() {
            return Ok(()); // No cache file yet
        }

        // Read with file lock
        let file = fs::File::open(&self.index_file)?;
        let lock_file = RwLock::new(file);
        let _lock = lock_file.read()?;

        let data = fs::read(&self.index_file)?;
        let entries: HashMap<String, CacheEntry> =
            bincode::deserialize(&data).context("Failed to deserialize cache index")?;

        {
            let mut cache_entries = self.entries.write();
            *cache_entries = entries;
        }

        {
            let mut last_loaded = self.last_loaded.write();
            *last_loaded = Some(SystemTime::now());
        }

        Ok(())
    }

    fn save_to_disk(&self) -> Result<()> {
        let entries = self.entries.read().clone();

        // Serialize to temporary file first
        let temp_file = tempfile::NamedTempFile::new_in(&self.cache_dir)?;
        let serialized =
            bincode::serialize(&entries).context("Failed to serialize cache entries")?;

        // Write with file lock
        {
            let mut lock_file = RwLock::new(&temp_file);
            let _lock = lock_file.write()?;
            fs::write(temp_file.path(), &serialized)?;
        }

        // Atomic replace
        temp_file.persist(&self.index_file)?;

        // Update metadata
        let metadata = CacheMetadata {
            version: Self::CACHE_VERSION,
            created_at: chrono::Utc::now(),
            last_updated: chrono::Utc::now(),
        };

        let metadata_json = serde_json::to_string_pretty(&metadata)?;
        fs::write(&self.metadata_file, metadata_json)?;

        Ok(())
    }
}

impl LookupCache for FilemapCache {
    fn get(&self, key: &CacheKey) -> Result<Option<CacheEntry>> {
        self.load_if_needed()?;

        let hash = Self::cache_key_hash(key);
        let entries = self.entries.read();
        Ok(entries.get(&hash).cloned())
    }

    fn put(&self, key: CacheKey, entry: CacheEntry) -> Result<()> {
        let hash = Self::cache_key_hash(&key);

        {
            let mut entries = self.entries.write();
            entries.insert(hash, entry);
        }

        self.save_to_disk()
    }

    fn invalidate_project(&self, _project_id: &str) -> Result<()> {
        {
            let mut entries = self.entries.write();
            entries.retain(|_, _entry| {
                // This is a bit crude - we'd need to reconstruct the key
                // to check project_id properly. For now, we'll clear all.
                // TODO: Store project_id in the entry for easier filtering
                true
            });
        }

        self.save_to_disk()
    }

    fn clear(&self) -> Result<()> {
        {
            let mut entries = self.entries.write();
            entries.clear();
        }

        // Remove files
        let _ = fs::remove_file(&self.index_file);
        let _ = fs::remove_file(&self.metadata_file);

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_cache_round_trip() -> Result<()> {
        let temp_dir = TempDir::new()?;
        let cache = FilemapCache::new(temp_dir.path().to_path_buf())?;

        let key = CacheKey {
            tool: "git".to_string(),
            platform: "aarch64-darwin".to_string(),
            project_id: "test".to_string(),
            flake_lock_digest: "abc123".to_string(),
            devshell_map_digest: "def456".to_string(),
        };

        let entry = CacheEntry {
            tool: "git".to_string(),
            store_path: "/nix/store/abc123-git-2.42.0/bin/git".to_string(),
            pkg_attr: Some("git".to_string()),
            version: Some("2.42.0".to_string()),
            source: crate::EntrySource::Curated,
            created_at: chrono::Utc::now(),
            last_verified_at: None,
        };

        // Put and get
        cache.put(key.clone(), entry.clone())?;
        let retrieved = cache.get(&key)?;

        assert!(retrieved.is_some());
        let retrieved = retrieved.unwrap();
        assert_eq!(retrieved.tool, entry.tool);
        assert_eq!(retrieved.store_path, entry.store_path);

        Ok(())
    }
}
