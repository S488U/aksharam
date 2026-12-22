use anyhow::{Context, Result, bail};
use notify::{EventKind, RecursiveMode, Watcher, event::ModifyKind};
use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultEntry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub depth: usize,
    pub expanded: bool,
    pub parent_hint: Option<String>,
}

const MAX_SCAN_DEPTH: usize = 8;
const MAX_VAULT_ENTRIES: usize = 10_000;
const MAX_SEARCH_VISITS: usize = 25_000;

/// Returns the sidebar display label for a vault entry, optionally hiding file extensions.
/// Directories and dotfiles always preserve their full name.
pub fn display_entry_name(name: &str, is_dir: bool, show_extensions: bool) -> String {
    if is_dir || show_extensions {
        return name.to_string();
    }
    let path = Path::new(name);
    if path.extension().is_some()
        && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
        && !stem.is_empty()
    {
        return stem.to_string();
    }
    name.to_string()
}

fn should_skip_name(name: &str) -> bool {
    name.starts_with('.') || matches!(name, "node_modules" | "target" | "__pycache__")
}

fn entry_kind(entry: &fs::DirEntry, path: &Path) -> (bool, bool) {
    match entry.file_type() {
        Ok(ft) if !ft.is_symlink() => (ft.is_dir(), ft.is_file()),
        _ => (path.is_dir(), path.is_file()),
    }
}

/// Scans `root` into a flat, depth-annotated tree list respecting `expanded_dirs`.
/// Directories sort before files, alphabetically case-insensitive. Hidden entries are skipped.
pub fn scan_vault_tree(root: &Path, expanded_dirs: &HashSet<PathBuf>) -> Vec<VaultEntry> {
    let mut out = Vec::new();
    if !root.is_dir() {
        return out;
    }
    scan_dir_recursive(root, 0, expanded_dirs, &mut out);
    out
}

fn scan_dir_recursive(
    dir: &Path,
    depth: usize,
    expanded_dirs: &HashSet<PathBuf>,
    out: &mut Vec<VaultEntry>,
) {
    if depth >= MAX_SCAN_DEPTH || out.len() >= MAX_VAULT_ENTRIES {
        return;
    }
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };

    let mut dirs = Vec::new();
    let mut files = Vec::new();

    for entry in read_dir.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if should_skip_name(name) {
            continue;
        }
        let (is_dir, is_file) = entry_kind(&entry, &path);
        if is_dir {
            dirs.push((name.to_string(), path));
        } else if is_file && is_likely_text_file(&path) {
            files.push((name.to_string(), path));
        }
    }

    dirs.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    files.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));

    for (name, path) in dirs {
        if out.len() >= MAX_VAULT_ENTRIES {
            return;
        }
        let expanded = expanded_dirs.contains(&path);
        out.push(VaultEntry {
            path: path.clone(),
            name,
            is_dir: true,
            depth,
            expanded,
            parent_hint: None,
        });
        if expanded {
            scan_dir_recursive(&path, depth + 1, expanded_dirs, out);
        }
    }

    for (name, path) in files {
        if out.len() >= MAX_VAULT_ENTRIES {
            return;
        }
        out.push(VaultEntry {
            path,
            name,
            is_dir: false,
            depth,
            expanded: false,
            parent_hint: None,
        });
    }
}

/// Searches folders and text files under `root` matching `query` case-insensitively.
pub fn search_vault_entries(root: &Path, query: &str, max_results: usize) -> Vec<VaultEntry> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() || !root.is_dir() {
        return Vec::new();
    }

    let mut matches = Vec::new();
    let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::new();
    queue.push_back((root.to_path_buf(), 0));
    let mut visited = 0usize;

    while let Some((dir, depth)) = queue.pop_front() {
        if depth >= MAX_SCAN_DEPTH || visited >= MAX_SEARCH_VISITS {
            break;
        }
        let Ok(read_dir) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in read_dir.flatten() {
            visited += 1;
            let path = entry.path();
            let Some(name_str) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if should_skip_name(name_str) {
                continue;
            }
            let name = name_str.to_string();
            let (is_dir, is_file) = entry_kind(&entry, &path);
            let rel_parent = path
                .parent()
                .and_then(|p| p.strip_prefix(root).ok())
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .filter(|s| !s.is_empty());

            if is_dir {
                if name.to_ascii_lowercase().contains(&q) {
                    matches.push(VaultEntry {
                        path: path.clone(),
                        name,
                        is_dir: true,
                        depth: 0,
                        expanded: false,
                        parent_hint: rel_parent,
                    });
                }
                if depth + 1 < MAX_SCAN_DEPTH {
                    queue.push_back((path, depth + 1));
                }
            } else if is_file && is_likely_text_file(&path) && name.to_ascii_lowercase().contains(&q) {
                matches.push(VaultEntry {
                    path,
                    name,
                    is_dir: false,
                    depth: 0,
                    expanded: false,
                    parent_hint: rel_parent,
                });
            }

            if visited >= MAX_SEARCH_VISITS {
                break;
            }
        }
    }

    matches.sort_by(|a, b| {
        let a_lower = a.name.to_ascii_lowercase();
        let b_lower = b.name.to_ascii_lowercase();
        let a_prefix = a_lower.starts_with(&q);
        let b_prefix = b_lower.starts_with(&q);
        b_prefix
            .cmp(&a_prefix)
            .then_with(|| b.is_dir.cmp(&a.is_dir))
            .then_with(|| a_lower.cmp(&b_lower))
    });
    matches.truncate(max_results);
    matches
}

/// Non-recursive watcher tracking the active vault root and expanded subdirectories.
pub struct VaultWatcher {
    watcher: notify::RecommendedWatcher,
    watched: HashSet<PathBuf>,
}

impl VaultWatcher {
    pub fn new(on_change: async_channel::Sender<()>) -> Result<Self> {
        let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            let Ok(event) = res else {
                return;
            };
            let relevant_kind = matches!(
                event.kind,
                EventKind::Create(_)
                    | EventKind::Remove(_)
                    | EventKind::Modify(ModifyKind::Name(_))
                    | EventKind::Modify(ModifyKind::Any)
                    | EventKind::Any
            );
            if !relevant_kind {
                return;
            }
            let all_hidden = !event.paths.is_empty()
                && event.paths.iter().all(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with('.'))
                });
            if !all_hidden {
                let _ = on_change.try_send(());
            }
        })?;
        Ok(Self {
            watcher,
            watched: HashSet::new(),
        })
    }

    pub fn sync_dirs(&mut self, root: &Path, expanded: &HashSet<PathBuf>) {
        let mut desired = HashSet::new();
        if root.is_dir() {
            desired.insert(root.to_path_buf());
        }
        for dir in expanded {
            if dir.starts_with(root) && dir.is_dir() {
                desired.insert(dir.clone());
            }
        }

        let to_remove: Vec<PathBuf> = self
            .watched
            .difference(&desired)
            .cloned()
            .collect();
        for dir in to_remove {
            let _ = self.watcher.unwatch(&dir);
            self.watched.remove(&dir);
        }

        for dir in desired {
            if !self.watched.contains(&dir)
                && self.watcher.watch(&dir, RecursiveMode::NonRecursive).is_ok()
            {
                self.watched.insert(dir);
            }
        }
    }
}

pub fn is_likely_text_file(path: &Path) -> bool {
    match path.extension().and_then(|e| e.to_str()) {
        None => true,
        Some(ext) => matches!(
            ext.to_ascii_lowercase().as_str(),
            "txt"
                | "md"
                | "markdown"
                | "note"
                | "notes"
                | "log"
                | "json"
                | "yaml"
                | "yml"
                | "toml"
                | "ini"
                | "conf"
                | "cfg"
                | "csv"
                | "tsv"
                | "rs"
                | "py"
                | "js"
                | "ts"
                | "html"
                | "css"
                | "sh"
                | "sql"
                | "xml"
        ),
    }
}

/// Validates a single filename/folder name component (no path separators or traversal).
pub fn validate_entry_name(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("Name cannot be empty");
    }
    if trimmed == "." || trimmed == ".." || trimmed.contains('/') || trimmed.contains('\\') {
        bail!("Name cannot contain slashes or '.' / '..'");
    }
    Ok(trimmed.to_string())
}

/// Collects canonical `Untitled-<N>` indices already present as files in `dir`.
pub fn existing_untitled_indices_in_dir(dir: &Path) -> HashSet<usize> {
    let mut used = HashSet::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return used;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_dir() {
            continue;
        }
        let path = entry.path();
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str())
            && let Some(idx) = crate::editor_tab::parse_untitled_title_index(stem)
        {
            used.insert(idx);
        }
    }
    used
}

/// Resolves the target directory for an implicit Untitled tab from the
/// currently focused vault path, falling back to `vault_root`.
pub fn resolve_implicit_save_dir(vault_root: &Path, focused_path: Option<&Path>) -> PathBuf {
    let Some(focused) = focused_path else {
        return vault_root.to_path_buf();
    };
    if !focused.starts_with(vault_root) {
        return vault_root.to_path_buf();
    }
    if focused.is_dir() {
        focused.to_path_buf()
    } else {
        focused
            .parent()
            .filter(|p| p.starts_with(vault_root) && p.is_dir())
            .unwrap_or(vault_root)
            .to_path_buf()
    }
}

/// Picks a unique filename (e.g. `Untitled-1.txt`, `Untitled-2.txt`) inside `dir`
/// without creating a file on disk, avoiding any names in `reserved_names`.
#[cfg_attr(not(test), allow(dead_code))]
pub fn next_unique_note_name(
    dir: &Path,
    base_stem: &str,
    reserved_names: &HashSet<String>,
) -> String {
    let mut name = format!("{base_stem}.txt");
    let mut n = 2usize;
    while dir.join(&name).exists() || reserved_names.contains(&name) {
        name = format!("{base_stem}-{n}.txt");
        n += 1;
    }
    name
}

/// Resolves a collision-free target file path inside `dir` for `desired_name`.
pub fn unique_target_path(dir: &Path, desired_name: &str) -> PathBuf {
    let initial = dir.join(desired_name);
    if !initial.exists() {
        return initial;
    }
    let path = Path::new(desired_name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Note");
    let ext = path.extension().and_then(|e| e.to_str());
    let mut n = 2usize;
    loop {
        let candidate_name = match ext {
            Some(ext) => format!("{stem}-{n}.{ext}"),
            None => format!("{stem}-{n}"),
        };
        let candidate = dir.join(candidate_name);
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
    }
}

/// Creates a unique note file inside `dir` (e.g., `Untitled.txt`, `Untitled-2.txt`, ...).
#[cfg_attr(not(test), allow(dead_code))]
pub fn create_unique_note_file(dir: &Path, base_stem: &str) -> Result<PathBuf> {
    fs::create_dir_all(dir)
        .with_context(|| format!("failed to access folder {}", dir.display()))?;
    let mut candidate = dir.join(format!("{base_stem}.txt"));
    let mut n = 2usize;
    while candidate.exists() {
        candidate = dir.join(format!("{base_stem}-{n}.txt"));
        n += 1;
    }
    fs::File::create(&candidate)
        .with_context(|| format!("failed to create note {}", candidate.display()))?;
    Ok(candidate)
}

/// Renames `old_path` to `new_name` in the same parent directory.
pub fn rename_entry(old_path: &Path, new_name: &str) -> Result<PathBuf> {
    let clean = validate_entry_name(new_name)?;
    let parent = old_path.parent().context("item has no parent folder")?;
    let target = parent.join(&clean);
    if target == old_path {
        return Ok(target);
    }
    if target.exists() {
        bail!("\"{clean}\" already exists in this folder");
    }
    fs::rename(old_path, &target).with_context(|| {
        format!(
            "failed to rename {} to {}",
            old_path.display(),
            target.display()
        )
    })?;
    Ok(target)
}

/// Moves `src` (file or folder) into `dest_dir`, validating against cycles and conflicts.
pub fn move_entry(src: &Path, dest_dir: &Path) -> Result<PathBuf> {
    if !dest_dir.is_dir() {
        bail!("Destination {} is not a folder", dest_dir.display());
    }
    if src == dest_dir || dest_dir.starts_with(src) {
        bail!("Cannot move a folder into itself");
    }
    if src.parent() == Some(dest_dir) {
        return Ok(src.to_path_buf());
    }
    let name = src.file_name().context("item has no file name")?;
    let target = dest_dir.join(name);
    if target.exists() {
        bail!(
            "\"{}\" already exists in target folder",
            name.to_string_lossy()
        );
    }
    fs::rename(src, &target).with_context(|| {
        format!("failed to move {} to {}", src.display(), target.display())
    })?;
    Ok(target)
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
        let dir = std::env::temp_dir().join(format!("notepad_vault_{name}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn display_entry_name_hides_only_file_extensions() {
        assert_eq!(display_entry_name("Welcome.md", false, false), "Welcome");
        assert_eq!(display_entry_name("Scratchpad.txt", false, false), "Scratchpad");
        assert_eq!(display_entry_name("my.notes.md", false, false), "my.notes");
        assert_eq!(display_entry_name("LICENSE", false, false), "LICENSE");
        assert_eq!(display_entry_name(".gitignore", false, false), ".gitignore");
        assert_eq!(display_entry_name("v1.0", true, false), "v1.0");
        assert_eq!(display_entry_name("Welcome.md", false, true), "Welcome.md");
    }

    #[test]
    fn vault_tree_sorts_dirs_first_and_respects_expanded() {
        let root = temp_dir("tree");
        let sub = root.join("Projects");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("roadmap.md"), "plan").unwrap();
        fs::write(root.join("alpha.txt"), "a").unwrap();
        fs::write(root.join(".hidden.txt"), "skip").unwrap();

        let collapsed = HashSet::new();
        let entries = scan_vault_tree(&root, &collapsed);
        assert_eq!(entries.len(), 2);
        assert!(entries[0].is_dir);
        assert_eq!(entries[0].name, "Projects");
        assert_eq!(entries[1].name, "alpha.txt");

        let mut expanded = HashSet::new();
        expanded.insert(sub.clone());
        let entries_open = scan_vault_tree(&root, &expanded);
        assert_eq!(entries_open.len(), 3);
        assert_eq!(entries_open[1].name, "roadmap.md");
        assert_eq!(entries_open[1].depth, 1);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn create_and_rename_note_validates_conflicts() {
        let root = temp_dir("rename");
        let p1 = create_unique_note_file(&root, "Note").unwrap();
        let p2 = create_unique_note_file(&root, "Note").unwrap();
        assert_eq!(p1.file_name().unwrap(), "Note.txt");
        assert_eq!(p2.file_name().unwrap(), "Note-2.txt");

        assert!(rename_entry(&p2, "Note.txt").is_err());
        assert!(rename_entry(&p2, "bad/name.txt").is_err());
        let renamed = rename_entry(&p2, "Renamed.md").unwrap();
        assert!(renamed.exists());
        assert!(!p2.exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn deferred_note_names_avoid_disk_and_open_conflicts() {
        let root = temp_dir("deferred");
        fs::write(root.join("Note.txt"), "existing").unwrap();
        let mut reserved = HashSet::new();
        reserved.insert("Note-2.txt".to_string());

        let picked = next_unique_note_name(&root, "Note", &reserved);
        assert_eq!(picked, "Note-3.txt");
        assert!(!root.join(&picked).exists());

        let target = unique_target_path(&root, "Note.txt");
        assert_eq!(target.file_name().unwrap(), "Note-2.txt");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn move_entry_validates_descendants_and_conflicts() {
        let root = temp_dir("move");
        let folder_a = root.join("A");
        let folder_b = root.join("B");
        let sub_a = folder_a.join("Sub");
        fs::create_dir_all(&sub_a).unwrap();
        fs::create_dir_all(&folder_b).unwrap();
        let file = root.join("note.txt");
        fs::write(&file, "hi").unwrap();

        // Moving folder into its own descendant fails.
        assert!(move_entry(&folder_a, &sub_a).is_err());

        // Moving file into A succeeds.
        let moved = move_entry(&file, &folder_a).unwrap();
        assert_eq!(moved, folder_a.join("note.txt"));
        assert!(moved.exists() && !file.exists());

        // Conflict check when moving another file with same name.
        let dup = folder_b.join("note.txt");
        fs::write(&dup, "other").unwrap();
        assert!(move_entry(&dup, &folder_a).is_err());

        // Moving back out to parent root succeeds.
        let moved_out = move_entry(&moved, &root).unwrap();
        assert_eq!(moved_out, file);
        assert!(file.exists() && !moved.exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn search_vault_entries_finds_nested_files_and_folders() {
        let root = temp_dir("search");
        let work = root.join("WorkNotes");
        let ignored = root.join("node_modules");
        fs::create_dir_all(&work).unwrap();
        fs::create_dir_all(&ignored).unwrap();
        fs::write(work.join("demo_plan.md"), "plan").unwrap();
        fs::write(ignored.join("demo_skip.txt"), "skip").unwrap();
        fs::write(root.join("daily.txt"), "daily").unwrap();

        let results = search_vault_entries(&root, "demo", 50);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].name, "demo_plan.md");
        assert_eq!(results[0].parent_hint.as_deref(), Some("WorkNotes"));

        let dir_results = search_vault_entries(&root, "work", 50);
        assert_eq!(dir_results.len(), 1);
        assert!(dir_results[0].is_dir);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn resolve_implicit_save_dir_handles_folders_files_and_outside_paths() {
        let root = temp_dir("implicit_dir");
        let sub = root.join("packaging").join("arch");
        fs::create_dir_all(&sub).unwrap();
        let pkg = sub.join("PKGBUILD");
        fs::write(&pkg, "pkgname=test").unwrap();
        let outside = temp_dir("implicit_outside");
        fs::create_dir_all(&outside).unwrap();

        assert_eq!(resolve_implicit_save_dir(&root, None), root);
        assert_eq!(resolve_implicit_save_dir(&root, Some(&sub)), sub);
        assert_eq!(resolve_implicit_save_dir(&root, Some(&pkg)), sub);
        assert_eq!(resolve_implicit_save_dir(&root, Some(&outside)), root);
        assert_eq!(
            resolve_implicit_save_dir(&root, Some(&sub.join("deleted.txt"))),
            sub
        );
        assert_eq!(
            resolve_implicit_save_dir(&root, Some(&root.join("missing_dir"))),
            root
        );

        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&outside);
    }

    #[test]
    fn existing_untitled_indices_in_dir_scans_files_only() {
        let root = temp_dir("untitled_scan");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("Untitled-1.txt"), "").unwrap();
        fs::write(root.join("Untitled-3.md"), "").unwrap();
        fs::write(root.join("Untitled-0.txt"), "").unwrap();
        fs::write(root.join("Untitled-02.txt"), "").unwrap();
        fs::write(root.join("Untitled-4.backup.txt"), "").unwrap();
        fs::create_dir(root.join("Untitled-5")).unwrap();

        let used = existing_untitled_indices_in_dir(&root);
        assert!(used.contains(&1));
        assert!(used.contains(&3));
        assert_eq!(used.len(), 2);

        let _ = fs::remove_dir_all(&root);
    }
}
