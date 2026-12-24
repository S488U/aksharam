use crate::fs_util::{atomic_write_if_changed, content_hash};
use anyhow::Result;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTab {
    pub id: String,
    pub file_path: Option<PathBuf>,
    #[serde(default)]
    pub pending_save_dir: Option<PathBuf>,
    pub untitled_index: Option<usize>,
    #[serde(default)]
    pub custom_title: Option<String>,
    pub dirty: bool,
    pub cursor_line: usize,
    pub cursor_col: usize,
    /// Hash of the draft content if `has_draft` is true.
    pub draft_hash: Option<u64>,
    pub has_draft: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SessionManifest {
    pub active_tab_id: Option<String>,
    pub tabs: Vec<SessionTab>,
}

/// Manages intelligent, low-disk-wear session persistence.
///
/// Design for minimal SSD wear:
/// - Clean file-backed tabs do NOT duplicate content into `drafts/`; only their path is stored.
/// - Dirty or untitled tabs store their buffer in `drafts/<id>.txt`, written only when the
///   content hash differs from what was already persisted.
/// - `session.json` is written only when the serialized manifest differs from disk.
/// - Stale draft files for closed or cleanly saved tabs are pruned automatically.
pub struct SessionStore {
    data_dir: PathBuf,
    enabled: bool,
}

impl SessionStore {
    /// Returns an isolated no-op store that never reads, writes, or deletes session files.
    pub fn disabled() -> Self {
        Self {
            data_dir: PathBuf::new(),
            enabled: false,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn default_store() -> Self {
        let data_dir = if let Some(proj) = ProjectDirs::from(
            crate::brand::XDG_QUALIFIER,
            crate::brand::XDG_ORG,
            crate::brand::XDG_APP,
        ) {
            proj.data_dir().to_path_buf()
        } else {
            PathBuf::from(".aksharam_data")
        };
        if !data_dir.join("session.json").exists()
            && let Some(legacy_proj) = ProjectDirs::from(
                crate::brand::LEGACY_XDG_QUALIFIER,
                crate::brand::LEGACY_XDG_ORG,
                crate::brand::LEGACY_XDG_APP,
            )
        {
            let legacy_dir = legacy_proj.data_dir();
            if legacy_dir.join("session.json").exists() {
                let _ = fs::create_dir_all(data_dir.join("drafts"));
                let _ = fs::copy(legacy_dir.join("session.json"), data_dir.join("session.json"));
                if let Ok(entries) = fs::read_dir(legacy_dir.join("drafts")) {
                    for entry in entries.flatten() {
                        let dest = data_dir.join("drafts").join(entry.file_name());
                        let _ = fs::copy(entry.path(), dest);
                    }
                }
            }
        }
        Self {
            data_dir,
            enabled: true,
        }
    }

    #[cfg(test)]
    pub fn with_dir(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            enabled: true,
        }
    }

    fn manifest_path(&self) -> PathBuf {
        self.data_dir.join("session.json")
    }

    fn drafts_dir(&self) -> PathBuf {
        self.data_dir.join("drafts")
    }

    pub fn draft_path(&self, tab_id: &str) -> PathBuf {
        self.drafts_dir().join(format!("{tab_id}.txt"))
    }

    pub fn load_manifest(&self) -> Option<SessionManifest> {
        if !self.enabled {
            return None;
        }
        let raw = fs::read_to_string(self.manifest_path()).ok()?;
        serde_json::from_str(&raw).ok()
    }

    pub fn load_draft(&self, tab_id: &str) -> Option<String> {
        if !self.enabled {
            return None;
        }
        fs::read_to_string(self.draft_path(tab_id)).ok()
    }

    /// Writes a single tab's draft only if its hash changed relative to `known_persisted_hash`.
    /// Returns the new persisted hash if written (or unchanged).
    pub fn persist_draft_if_needed(
        &self,
        tab_id: &str,
        content: &str,
        known_persisted_hash: Option<u64>,
    ) -> Result<(u64, bool)> {
        let bytes = content.as_bytes();
        let hash = content_hash(bytes);
        if !self.enabled {
            return Ok((hash, false));
        }
        let path = self.draft_path(tab_id);
        if known_persisted_hash == Some(hash) && path.exists() {
            return Ok((hash, false));
        }
        let wrote = atomic_write_if_changed(&path, bytes)?;
        Ok((hash, wrote))
    }

    pub fn remove_draft(&self, tab_id: &str) {
        if !self.enabled {
            return;
        }
        let path = self.draft_path(tab_id);
        if path.exists() {
            let _ = fs::remove_file(path);
        }
    }

    /// Saves the manifest if changed, and prunes orphan draft files not referenced as `has_draft`.
    pub fn save_manifest(&self, manifest: &SessionManifest) -> Result<bool> {
        if !self.enabled {
            return Ok(false);
        }
        let active_drafts: HashSet<String> = manifest
            .tabs
            .iter()
            .filter(|t| t.has_draft)
            .map(|t| format!("{}.txt", t.id))
            .collect();

        if let Ok(entries) = fs::read_dir(self.drafts_dir()) {
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str()
                    && name.ends_with(".txt")
                    && !active_drafts.contains(name)
                {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }

        let bytes = serde_json::to_vec_pretty(manifest)?;
        atomic_write_if_changed(&self.manifest_path(), &bytes)
    }

    pub fn clear(&self) {
        if !self.enabled {
            return;
        }
        let _ = fs::remove_file(self.manifest_path());
        if let Ok(entries) = fs::read_dir(self.drafts_dir()) {
            for entry in entries.flatten() {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("notepad_sess_{name}_{nanos}"))
    }

    #[test]
    fn session_store_persists_only_changed_drafts_and_prunes_orphans() {
        let dir = temp_dir("store");
        let store = SessionStore::with_dir(dir.clone());

        let (h1, wrote1) = store
            .persist_draft_if_needed("tab-1", "unsaved scratch", None)
            .unwrap();
        assert!(wrote1);

        // Identical hash + existing draft -> no write.
        let (h2, wrote2) = store
            .persist_draft_if_needed("tab-1", "unsaved scratch", Some(h1))
            .unwrap();
        assert_eq!(h1, h2);
        assert!(!wrote2);

        // Orphan draft on disk should be cleaned up when manifest excludes it.
        store
            .persist_draft_if_needed("tab-orphan", "old text", None)
            .unwrap();
        assert!(store.draft_path("tab-orphan").exists());

        let manifest = SessionManifest {
            active_tab_id: Some("tab-1".into()),
            tabs: vec![SessionTab {
                id: "tab-1".into(),
                file_path: None,
                pending_save_dir: None,
                untitled_index: Some(1),
                custom_title: None,
                dirty: true,
                cursor_line: 0,
                cursor_col: 4,
                draft_hash: Some(h1),
                has_draft: true,
            }],
        };

        assert!(store.save_manifest(&manifest).unwrap());
        // Second identical manifest save skips write.
        assert!(!store.save_manifest(&manifest).unwrap());

        assert!(store.draft_path("tab-1").exists());
        assert!(!store.draft_path("tab-orphan").exists());
        assert_eq!(store.load_manifest().unwrap(), manifest);
        assert_eq!(store.load_draft("tab-1").unwrap(), "unsaved scratch");

        // Legacy session.json files containing `next_untitled_index` still deserialize cleanly.
        let legacy_json = r#"{
            "active_tab_id": "tab-1",
            "next_untitled_index": 75,
            "tabs": []
        }"#;
        fs::write(store.manifest_path(), legacy_json).unwrap();
        let legacy = store.load_manifest().unwrap();
        assert_eq!(legacy.active_tab_id.as_deref(), Some("tab-1"));
        assert!(legacy.tabs.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn disabled_session_store_is_a_noop() {
        let store = SessionStore::disabled();
        assert!(!store.is_enabled());
        assert!(store.load_manifest().is_none());
        assert!(store.load_draft("tab-1").is_none());
        let (_hash, wrote) = store
            .persist_draft_if_needed("tab-1", "content", None)
            .unwrap();
        assert!(!wrote);
        assert!(!store.save_manifest(&SessionManifest::default()).unwrap());
        store.remove_draft("tab-1");
        store.clear();
    }
}
