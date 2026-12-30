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

const MAX_SCAN_DEPTH: usize = 32;
const MAX_VAULT_ENTRIES: usize = 10_000;
const MAX_SEARCH_VISITS: usize = 25_000;
pub const MAX_SYNC_EXPAND_ENTRIES: usize = 250;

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

fn should_skip_entry(name: &str, is_dir: bool) -> bool {
    if is_dir {
        return name.starts_with('.')
            || matches!(name, "node_modules" | "target" | "__pycache__");
    }
    matches!(name, ".DS_Store" | "Thumbs.db") || (name.starts_with('.') && name.contains(".tmp."))
}

fn entry_kind(entry: &fs::DirEntry, path: &Path) -> (bool, bool, bool) {
    match entry.file_type() {
        Ok(ft) if !ft.is_symlink() => (ft.is_dir(), ft.is_file(), false),
        _ => (path.is_dir(), path.is_file(), true),
    }
}

fn should_descend_dir(
    path: &Path,
    is_symlink: bool,
    visited_canonical: &mut HashSet<PathBuf>,
) -> bool {
    if !is_symlink {
        return true;
    }
    let Ok(canonical) = fs::canonicalize(path) else {
        return false;
    };
    visited_canonical.insert(canonical)
}

/// Scans `root` into a flat, depth-annotated tree list respecting `expanded_dirs`.
/// Directories sort before files, alphabetically case-insensitive. Hidden entries are skipped.
pub fn scan_vault_tree(root: &Path, expanded_dirs: &HashSet<PathBuf>) -> Vec<VaultEntry> {
    let mut out = Vec::new();
    if !root.is_dir() {
        return out;
    }
    let mut visited_canonical = HashSet::new();
    if let Ok(canon) = fs::canonicalize(root) {
        visited_canonical.insert(canon);
    }
    scan_dir_recursive(
        root,
        0,
        expanded_dirs,
        &mut visited_canonical,
        &mut out,
        MAX_VAULT_ENTRIES,
    );
    out
}

fn scan_dir_recursive(
    dir: &Path,
    depth: usize,
    expanded_dirs: &HashSet<PathBuf>,
    visited_canonical: &mut HashSet<PathBuf>,
    out: &mut Vec<VaultEntry>,
    entry_limit: usize,
) -> bool {
    if depth >= MAX_SCAN_DEPTH || out.len() >= entry_limit {
        return out.len() >= entry_limit;
    }
    let Ok(read_dir) = fs::read_dir(dir) else {
        return false;
    };

    let mut dirs = Vec::new();
    let mut files = Vec::new();
    let mut truncated = false;

    for entry in read_dir.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let (is_dir, is_file, is_symlink) = entry_kind(&entry, &path);
        if should_skip_entry(name, is_dir) {
            continue;
        }
        if is_dir {
            dirs.push((name.to_string(), path, is_symlink));
        } else if is_file && is_likely_text_file(&path) {
            files.push((name.to_string(), path));
        }
        if dirs.len() + files.len() > entry_limit.saturating_sub(out.len()) {
            truncated = true;
            if entry_limit < MAX_VAULT_ENTRIES {
                return true;
            }
        }
    }

    dirs.sort_by_cached_key(|(name, _, _)| name.to_lowercase());
    files.sort_by_cached_key(|(name, _)| name.to_lowercase());

    for (name, path, is_symlink) in dirs {
        if out.len() >= entry_limit {
            return true;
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
        if expanded && should_descend_dir(&path, is_symlink, visited_canonical) {
            if scan_dir_recursive(&path, depth + 1, expanded_dirs, visited_canonical, out, entry_limit)
            {
                truncated = true;
                if entry_limit < MAX_VAULT_ENTRIES {
                    return true;
                }
            }
        }
    }

    for (name, path) in files {
        if out.len() >= entry_limit {
            return true;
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
    truncated
}

/// Searches folders and text files under `root` matching `query` case-insensitively.
pub fn search_vault_entries(root: &Path, query: &str, max_results: usize) -> Vec<VaultEntry> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() || !root.is_dir() {
        return Vec::new();
    }

    let mut matches = Vec::new();
    let mut visited_canonical = HashSet::new();
    if let Ok(canon) = fs::canonicalize(root) {
        visited_canonical.insert(canon);
    }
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
            let (is_dir, is_file, is_symlink) = entry_kind(&entry, &path);
            if should_skip_entry(name_str, is_dir) {
                continue;
            }

            if is_dir {
                if name_str.to_ascii_lowercase().contains(&q) {
                    let rel_parent = path
                        .parent()
                        .and_then(|p| p.strip_prefix(root).ok())
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                        .filter(|s| !s.is_empty());
                    matches.push(VaultEntry {
                        path: path.clone(),
                        name: name_str.to_string(),
                        is_dir: true,
                        depth: 0,
                        expanded: false,
                        parent_hint: rel_parent,
                    });
                }
                if depth + 1 < MAX_SCAN_DEPTH
                    && should_descend_dir(&path, is_symlink, &mut visited_canonical)
                {
                    queue.push_back((path, depth + 1));
                }
            } else if is_file
                && is_likely_text_file(&path)
                && name_str.to_ascii_lowercase().contains(&q)
            {
                let name = name_str.to_string();
                let rel_parent = path
                    .parent()
                    .and_then(|p| p.strip_prefix(root).ok())
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .filter(|s| !s.is_empty());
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

    matches.sort_by_cached_key(|entry| {
        let lower = entry.name.to_ascii_lowercase();
        (!lower.starts_with(&q), !entry.is_dir, lower)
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
        Some(ext) => !matches!(
            ext.to_ascii_lowercase().as_str(),
            // Images
            "png"
                | "jpg"
                | "jpeg"
                | "gif"
                | "webp"
                | "bmp"
                | "ico"
                | "tiff"
                | "tif"
                | "avif"
                | "heic"
                | "heif"
                | "psd"
                // Audio / Video
                | "mp3"
                | "wav"
                | "flac"
                | "ogg"
                | "opus"
                | "m4a"
                | "aac"
                | "mp4"
                | "mkv"
                | "webm"
                | "avi"
                | "mov"
                | "wmv"
                // Archives / Disk images
                | "zip"
                | "tar"
                | "gz"
                | "bz2"
                | "xz"
                | "zst"
                | "7z"
                | "rar"
                | "iso"
                | "dmg"
                // Binaries / Build outputs
                | "exe"
                | "dll"
                | "so"
                | "dylib"
                | "a"
                | "o"
                | "obj"
                | "bin"
                | "class"
                | "pyc"
                | "wasm"
                | "rlib"
                | "rmeta"
                | "deb"
                | "rpm"
                | "pkg"
                | "appimage"
                // Documents / Fonts / Databases
                | "pdf"
                | "doc"
                | "docx"
                | "xls"
                | "xlsx"
                | "ppt"
                | "pptx"
                | "ttf"
                | "otf"
                | "woff"
                | "woff2"
                | "sqlite"
                | "sqlite3"
                | "db"
        ),
    }
}

/// Returns `true` when opening `opened_path` should trigger a vault tree rescan.
/// Skips rescans for paths outside the vault, filtered/hidden files, collapsed
/// folders, or files already present in `entries`.
pub fn should_refresh_vault_on_open(
    opened_path: &Path,
    vault_root: &Path,
    expanded_dirs: &HashSet<PathBuf>,
    entries: &[VaultEntry],
) -> bool {
    if !opened_path.starts_with(vault_root) {
        return false;
    }
    let Some(parent) = opened_path.parent() else {
        return false;
    };
    if parent != vault_root && !expanded_dirs.contains(parent) {
        return false;
    }
    let Some(name) = opened_path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if should_skip_entry(name, false) || !is_likely_text_file(opened_path) {
        return false;
    }
    !entries.iter().any(|e| e.path == opened_path)
}

/// Synchronously expands `target_dir` (and any collapsed ancestors inside `vault_root`)
/// inside `entries` so the folder opens in a single frame with no pop-in or jump.
#[cfg_attr(not(test), allow(dead_code))]
pub fn expand_dir_sync(
    entries: &mut Vec<VaultEntry>,
    vault_root: &Path,
    target_dir: &Path,
    expanded_dirs: &mut HashSet<PathBuf>,
) {
    let _ = expand_dir_sync_bounded(
        entries,
        vault_root,
        target_dir,
        expanded_dirs,
        MAX_VAULT_ENTRIES,
    );
}

/// Bounded variant of `expand_dir_sync` for the UI thread.
/// Returns `true` if any expanded folder exceeded `sync_entry_limit` and should
/// be populated asynchronously via `refresh_vault_tree`.
pub fn expand_dir_sync_bounded(
    entries: &mut Vec<VaultEntry>,
    vault_root: &Path,
    target_dir: &Path,
    expanded_dirs: &mut HashSet<PathBuf>,
    sync_entry_limit: usize,
) -> bool {
    if !target_dir.starts_with(vault_root) || target_dir == vault_root {
        return false;
    }
    let mut chain = Vec::new();
    let mut cur = target_dir;
    while cur != vault_root {
        chain.push(cur.to_path_buf());
        match cur.parent() {
            Some(p) => cur = p,
            None => return false,
        }
    }
    chain.reverse();

    let mut visited_canonical = HashSet::new();
    if let Ok(canon) = fs::canonicalize(vault_root) {
        visited_canonical.insert(canon);
    }

    let mut needs_async_refresh = false;
    for dir in chain {
        expanded_dirs.insert(dir.clone());
        let Some(pos) = entries.iter().position(|e| e.is_dir && e.path == dir) else {
            continue;
        };
        if entries[pos].expanded {
            continue;
        }
        let child_depth = entries[pos].depth + 1;
        entries[pos].expanded = true;
        if child_depth >= MAX_SCAN_DEPTH || entries.len() >= MAX_VAULT_ENTRIES {
            continue;
        }
        let budget = sync_entry_limit.min(MAX_VAULT_ENTRIES.saturating_sub(entries.len()));
        let mut children = Vec::new();
        let hit_limit = scan_dir_recursive(
            &dir,
            child_depth,
            expanded_dirs,
            &mut visited_canonical,
            &mut children,
            budget,
        );
        if hit_limit && sync_entry_limit < MAX_VAULT_ENTRIES {
            needs_async_refresh = true;
        } else {
            entries.splice((pos + 1)..(pos + 1), children);
        }
    }
    needs_async_refresh
}

/// Resolves a newly created file's on-disk name, defaulting to `.txt`
/// when no explicit extension is provided (preserving dotfiles like `.gitignore`).
pub fn resolve_new_file_name(raw_name: &str) -> Result<String> {
    let clean = validate_entry_name(raw_name)?;
    if Path::new(&clean).extension().is_some_and(|e| !e.is_empty()) || clean.starts_with('.') {
        Ok(clean)
    } else {
        Ok(format!("{clean}.txt"))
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

/// Collects canonical `Untitled-<N>` indices already present in an in-memory
/// vault entry slice for `dir`, avoiding a filesystem `read_dir` on the UI thread.
pub fn existing_untitled_indices_in_entries(entries: &[VaultEntry], dir: &Path) -> HashSet<usize> {
    let mut used = HashSet::new();
    for entry in entries {
        if entry.is_dir || entry.path.parent() != Some(dir) {
            continue;
        }
        if let Some(stem) = entry.path.file_stem().and_then(|s| s.to_str())
            && let Some(idx) = crate::editor_tab::parse_untitled_title_index(stem)
        {
            used.insert(idx);
        }
    }
    used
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTreeRow {
    Entry(usize),
    InlineCreate { depth: usize, is_dir: bool },
}

/// Returns the UTF-8 byte length of the filename stem to pre-select when renaming.
/// Folders, dotfiles, and extensionless files select the full name.
pub fn rename_stem_selection_len(name: &str, is_dir: bool) -> usize {
    if is_dir || name.starts_with('.') {
        return name.len();
    }
    let path = Path::new(name);
    if path.extension().is_some()
        && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
        && !stem.is_empty()
    {
        return stem.len();
    }
    name.len()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InlineCreateSlot {
    pub row_index: usize,
    pub depth: usize,
    pub is_dir: bool,
}

/// Computes the insertion position for an inline create row inside `parent_dir`
/// (root or expanded subfolder) matching VS Code ordering, without allocating a row Vec.
pub fn inline_create_slot(
    entries: &[VaultEntry],
    vault_root: &Path,
    inline_create: Option<(&Path, bool)>,
) -> Option<InlineCreateSlot> {
    let (parent_dir, is_dir) = inline_create?;

    if parent_dir == vault_root {
        let row_index = if is_dir {
            0
        } else {
            entries
                .iter()
                .position(|e| e.depth == 0 && !e.is_dir)
                .unwrap_or(entries.len())
        };
        return Some(InlineCreateSlot {
            row_index,
            depth: 0,
            is_dir,
        });
    }

    let parent_ix = entries.iter().position(|e| e.is_dir && e.path == parent_dir)?;
    let parent_depth = entries[parent_ix].depth;
    let child_depth = parent_depth + 1;
    let row_index = if is_dir {
        parent_ix + 1
    } else {
        let mut ix = parent_ix + 1;
        while ix < entries.len() && entries[ix].depth > parent_depth {
            if entries[ix].depth == child_depth && !entries[ix].is_dir {
                break;
            }
            ix += 1;
        }
        ix
    };
    Some(InlineCreateSlot {
        row_index,
        depth: child_depth,
        is_dir,
    })
}

/// Maps a visible `uniform_list` row index to a `SidebarTreeRow` in O(1) with zero allocation.
pub fn sidebar_row_at(
    entries_len: usize,
    slot: Option<InlineCreateSlot>,
    row_ix: usize,
) -> Option<SidebarTreeRow> {
    let Some(slot) = slot else {
        return (row_ix < entries_len).then_some(SidebarTreeRow::Entry(row_ix));
    };
    if row_ix < slot.row_index {
        (row_ix < entries_len).then_some(SidebarTreeRow::Entry(row_ix))
    } else if row_ix == slot.row_index {
        Some(SidebarTreeRow::InlineCreate {
            depth: slot.depth,
            is_dir: slot.is_dir,
        })
    } else {
        let entry_ix = row_ix - 1;
        (entry_ix < entries_len).then_some(SidebarTreeRow::Entry(entry_ix))
    }
}

/// Builds the ordered visible sidebar rows, inserting an inline create row
/// inside `parent_dir` (root or expanded subfolder) matching VS Code ordering.
#[cfg_attr(not(test), allow(dead_code))]
pub fn build_sidebar_rows(
    entries: &[VaultEntry],
    vault_root: &Path,
    inline_create: Option<(&Path, bool)>,
) -> Vec<SidebarTreeRow> {
    let slot = inline_create_slot(entries, vault_root, inline_create);
    let total = entries.len() + usize::from(slot.is_some());
    (0..total)
        .filter_map(|ix| sidebar_row_at(entries.len(), slot, ix))
        .collect()
}

/// Inserts a newly created entry into a depth-annotated `scan_vault_tree` list
/// in its exact sorted position (dirs first, case-insensitive) without waiting
/// for a background rescan.
pub fn insert_entry_sorted(
    entries: &mut Vec<VaultEntry>,
    vault_root: &Path,
    parent_dir: &Path,
    path: PathBuf,
    name: String,
    is_dir: bool,
    expanded: bool,
) {
    if should_skip_entry(&name, is_dir) || (!is_dir && !is_likely_text_file(&path)) {
        return;
    }
    if entries.iter().any(|e| e.path == path) {
        return;
    }
    let key = name.to_lowercase();

    let (target_depth, start_ix, end_ix) = if parent_dir == vault_root {
        (0usize, 0usize, entries.len())
    } else if let Some(parent_ix) = entries.iter().position(|e| e.is_dir && e.path == parent_dir) {
        let parent_depth = entries[parent_ix].depth;
        entries[parent_ix].expanded = true;
        let mut end = parent_ix + 1;
        while end < entries.len() && entries[end].depth > parent_depth {
            end += 1;
        }
        (parent_depth + 1, parent_ix + 1, end)
    } else {
        return;
    };

    let mut insert_at = end_ix;
    let mut ix = start_ix;
    while ix < end_ix {
        let e = &entries[ix];
        if e.depth == target_depth {
            let e_key = e.name.to_lowercase();
            let comes_before = match (is_dir, e.is_dir) {
                (true, false) => true,
                (false, true) => false,
                _ => key < e_key,
            };
            if comes_before {
                insert_at = ix;
                break;
            }
        }
        ix += 1;
    }

    entries.insert(
        insert_at,
        VaultEntry {
            path,
            name,
            is_dir,
            depth: target_depth,
            expanded,
            parent_hint: None,
        },
    );
}

/// Synchronously updates `entries` after renaming a file or folder (including
/// descendants and re-sorting its subtree among siblings in tree order).
pub fn retarget_entries_after_rename(
    entries: &mut Vec<VaultEntry>,
    old_path: &Path,
    new_path: &Path,
    is_dir: bool,
) {
    let Some(new_name) = new_path
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string)
    else {
        return;
    };
    let Some(target_ix) = entries.iter().position(|e| e.path == old_path) else {
        return;
    };

    let is_flat_search = entries[target_ix].parent_hint.is_some();
    if is_flat_search {
        entries[target_ix].path = new_path.to_path_buf();
        entries[target_ix].name = new_name;
        return;
    }

    let target_depth = entries[target_ix].depth;
    let mut end_ix = target_ix + 1;
    if is_dir {
        while end_ix < entries.len() && entries[end_ix].depth > target_depth {
            end_ix += 1;
        }
    }

    let mut subtree: Vec<VaultEntry> = entries.drain(target_ix..end_ix).collect();
    subtree[0].path = new_path.to_path_buf();
    subtree[0].name = new_name.clone();
    if is_dir {
        for child in subtree.iter_mut().skip(1) {
            if let Ok(rel) = child.path.strip_prefix(old_path) {
                child.path = new_path.join(rel);
            }
        }
    }

    // Find sibling range around `target_ix`.
    let mut range_start = target_ix;
    while range_start > 0 && entries[range_start - 1].depth >= target_depth {
        range_start -= 1;
    }
    let mut range_end = target_ix;
    while range_end < entries.len() && entries[range_end].depth >= target_depth {
        range_end += 1;
    }

    let key = new_name.to_lowercase();
    let mut insert_at = range_end;
    let mut ix = range_start;
    while ix < range_end {
        let e = &entries[ix];
        if e.depth == target_depth {
            let e_key = e.name.to_lowercase();
            let comes_before = match (is_dir, e.is_dir) {
                (true, false) => true,
                (false, true) => false,
                _ => key < e_key,
            };
            if comes_before {
                insert_at = ix;
                break;
            }
        }
        ix += 1;
    }

    entries.splice(insert_at..insert_at, subtree);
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
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::write(sub.join("roadmap.md"), "plan").unwrap();
        fs::write(root.join("alpha.txt"), "a").unwrap();
        fs::write(root.join(".env"), "KEY=1").unwrap();
        fs::write(root.join("file.env"), "KEY=2").unwrap();
        fs::write(root.join(".note.txt.tmp.123"), "tmp").unwrap();
        fs::write(root.join("photo.png"), "bin").unwrap();

        let collapsed = HashSet::new();
        let entries = scan_vault_tree(&root, &collapsed);
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["Projects", ".env", "alpha.txt", "file.env"]);

        let mut expanded = HashSet::new();
        expanded.insert(sub.clone());
        let entries_open = scan_vault_tree(&root, &expanded);
        assert_eq!(entries_open.len(), 5);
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

    #[test]
    fn rename_stem_selection_len_preserves_extensions_and_utf8_boundaries() {
        assert_eq!(rename_stem_selection_len("Untitled-1.txt", false), 10);
        assert_eq!(rename_stem_selection_len("notes.md", false), 5);
        assert_eq!(rename_stem_selection_len("my.backup.txt", false), 9);
        assert_eq!(rename_stem_selection_len(".gitignore", false), 10);
        assert_eq!(rename_stem_selection_len("Makefile", false), 8);
        assert_eq!(rename_stem_selection_len("my.folder", true), 9);
        let uni = "മലയാളം.txt";
        assert_eq!(rename_stem_selection_len(uni, false), "മലയാളം".len());
    }

    #[test]
    fn build_sidebar_rows_places_inline_create_like_vscode() {
        let root = PathBuf::from("/vault");
        let dir_a = root.join("alpha");
        let sub_a = dir_a.join("sub");
        let file_a1 = dir_a.join("a1.txt");
        let file_r1 = root.join("root.txt");
        let entries = vec![
            VaultEntry {
                path: dir_a.clone(),
                name: "alpha".into(),
                is_dir: true,
                depth: 0,
                expanded: true,
                parent_hint: None,
            },
            VaultEntry {
                path: sub_a.clone(),
                name: "sub".into(),
                is_dir: true,
                depth: 1,
                expanded: false,
                parent_hint: None,
            },
            VaultEntry {
                path: file_a1,
                name: "a1.txt".into(),
                is_dir: false,
                depth: 1,
                expanded: false,
                parent_hint: None,
            },
            VaultEntry {
                path: file_r1,
                name: "root.txt".into(),
                is_dir: false,
                depth: 0,
                expanded: false,
                parent_hint: None,
            },
        ];

        // Root folder creation -> top of root
        assert_eq!(
            build_sidebar_rows(&entries, &root, Some((&root, true)))[0],
            SidebarTreeRow::InlineCreate {
                depth: 0,
                is_dir: true
            }
        );
        // Root file creation -> before root.txt (index 3)
        assert_eq!(
            build_sidebar_rows(&entries, &root, Some((&root, false)))[3],
            SidebarTreeRow::InlineCreate {
                depth: 0,
                is_dir: false
            }
        );
        // Subfolder folder creation -> right under alpha (index 1)
        assert_eq!(
            build_sidebar_rows(&entries, &root, Some((&dir_a, true)))[1],
            SidebarTreeRow::InlineCreate {
                depth: 1,
                is_dir: true
            }
        );
        // Subfolder file creation -> after sub dir, before a1.txt (index 2)
        assert_eq!(
            build_sidebar_rows(&entries, &root, Some((&dir_a, false)))[2],
            SidebarTreeRow::InlineCreate {
                depth: 1,
                is_dir: false
            }
        );
        // Empty vault root create -> single row at depth 0
        assert_eq!(
            build_sidebar_rows(&[], &root, Some((&root, false))),
            vec![SidebarTreeRow::InlineCreate {
                depth: 0,
                is_dir: false
            }]
        );
        // Non-visible subfolder -> waits without misplacing at root
        assert_eq!(
            build_sidebar_rows(&entries, &root, Some((&root.join("hidden"), false))).len(),
            entries.len()
        );
    }

    #[test]
    fn insert_and_retarget_entries_keep_sorted_tree_order() {
        let root = PathBuf::from("/vault");
        let beta = root.join("beta");
        let beta_a = beta.join("a.txt");
        let alpha_file = root.join("alpha.txt");
        let mut entries = vec![
            VaultEntry {
                path: beta.clone(),
                name: "beta".into(),
                is_dir: true,
                depth: 0,
                expanded: true,
                parent_hint: None,
            },
            VaultEntry {
                path: beta_a.clone(),
                name: "a.txt".into(),
                is_dir: false,
                depth: 1,
                expanded: false,
                parent_hint: None,
            },
            VaultEntry {
                path: alpha_file.clone(),
                name: "alpha.txt".into(),
                is_dir: false,
                depth: 0,
                expanded: false,
                parent_hint: None,
            },
        ];

        // Insert folder `alpha` before `beta`
        let alpha_dir = root.join("alpha");
        insert_entry_sorted(&mut entries, &root, &root, alpha_dir.clone(), "alpha".into(), true, true);
        assert_eq!(entries[0].path, alpha_dir);
        assert_eq!(entries[1].path, beta);

        // Insert `b.txt` inside `beta` after `a.txt`
        let beta_b = beta.join("b.txt");
        insert_entry_sorted(&mut entries, &root, &beta, beta_b.clone(), "b.txt".into(), false, false);
        assert_eq!(entries[2].path, beta_a);
        assert_eq!(entries[3].path, beta_b);

        // Rename folder `alpha` -> `zeta` (moves after `beta` subtree, before root files)
        let zeta_dir = root.join("zeta");
        retarget_entries_after_rename(&mut entries, &alpha_dir, &zeta_dir, true);
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["beta", "a.txt", "b.txt", "zeta", "alpha.txt"]);

        // Rename folder `beta` -> `gamma` (descendant paths updated in place)
        let gamma_dir = root.join("gamma");
        retarget_entries_after_rename(&mut entries, &beta, &gamma_dir, true);
        assert_eq!(entries[0].path, gamma_dir);
        assert_eq!(entries[1].path, gamma_dir.join("a.txt"));
        assert_eq!(entries[2].path, gamma_dir.join("b.txt"));
    }

    #[test]
    fn resolve_new_file_name_defaults_to_txt_and_preserves_explicit_extensions() {
        assert_eq!(resolve_new_file_name("Untitled-1").unwrap(), "Untitled-1.txt");
        assert_eq!(resolve_new_file_name("notes").unwrap(), "notes.txt");
        assert_eq!(resolve_new_file_name("notes.md").unwrap(), "notes.md");
        assert_eq!(resolve_new_file_name("notes.txt").unwrap(), "notes.txt");
        assert_eq!(resolve_new_file_name("config.json").unwrap(), "config.json");
        assert_eq!(resolve_new_file_name(".gitignore").unwrap(), ".gitignore");
        assert!(resolve_new_file_name("").is_err());
        assert!(resolve_new_file_name("bad/name").is_err());
    }

    #[test]
    fn expand_dir_sync_opens_collapsed_folder_with_children_in_place() {
        let root = temp_dir("expand_sync");
        let sub = root.join("sub");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("inside.txt"), "").unwrap();
        fs::write(root.join("root.txt"), "").unwrap();

        let mut expanded = HashSet::new();
        let mut entries = scan_vault_tree(&root, &expanded);
        assert_eq!(entries.len(), 2);
        assert!(!entries[0].expanded);

        expand_dir_sync(&mut entries, &root, &sub, &mut expanded);
        assert!(expanded.contains(&sub));
        assert!(entries[0].expanded);
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["sub", "inside.txt", "root.txt"]);
        assert_eq!(entries[1].depth, 1);

        // Calling again when already expanded is a no-op (no duplicate children).
        expand_dir_sync(&mut entries, &root, &sub, &mut expanded);
        assert_eq!(entries.len(), 3);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn should_refresh_vault_on_open_avoids_redundant_rescans() {
        let root = PathBuf::from("/vault");
        let expanded_dir = root.join("notes");
        let collapsed_dir = root.join("archive");
        let existing_file = root.join("existing.md");
        let nested_existing = expanded_dir.join("daily.md");
        let mut expanded = HashSet::new();
        expanded.insert(expanded_dir.clone());
        let entries = vec![
            VaultEntry {
                path: existing_file.clone(),
                name: "existing.md".into(),
                is_dir: false,
                depth: 0,
                expanded: false,
                parent_hint: None,
            },
            VaultEntry {
                path: nested_existing.clone(),
                name: "daily.md".into(),
                is_dir: false,
                depth: 1,
                expanded: false,
                parent_hint: None,
            },
        ];

        assert!(!should_refresh_vault_on_open(&PathBuf::from("/outside/a.txt"), &root, &expanded, &entries));
        assert!(!should_refresh_vault_on_open(&existing_file, &root, &expanded, &entries));
        assert!(!should_refresh_vault_on_open(&nested_existing, &root, &expanded, &entries));
        assert!(!should_refresh_vault_on_open(&collapsed_dir.join("old.md"), &root, &expanded, &entries));
        assert!(!should_refresh_vault_on_open(&root.join("photo.png"), &root, &expanded, &entries));
        assert!(!should_refresh_vault_on_open(&root.join(".note.txt.tmp.123"), &root, &expanded, &entries));
        assert!(should_refresh_vault_on_open(&root.join("brand_new.md"), &root, &expanded, &entries));
        assert!(should_refresh_vault_on_open(&expanded_dir.join("brand_new.md"), &root, &expanded, &entries));
    }

    #[test]
    fn deep_nesting_and_bounded_sync_expand_work() {
        let root = temp_dir("deep_and_bounded");
        let mut cur = root.clone();
        let mut expanded = HashSet::new();
        for depth in 1..=12 {
            cur = cur.join(format!("d{depth:02}"));
            fs::create_dir_all(&cur).unwrap();
            expanded.insert(cur.clone());
        }
        fs::write(cur.join("deep_note.md"), "found").unwrap();

        let tree = scan_vault_tree(&root, &expanded);
        assert!(tree.iter().any(|e| e.name == "deep_note.md"));
        let hits = search_vault_entries(&root, "deep_note", 10);
        assert_eq!(hits.len(), 1);

        // Bounded sync expand defers large folders instead of blocking UI.
        let big = root.join("big");
        fs::create_dir_all(&big).unwrap();
        for i in 0..5 {
            fs::write(big.join(format!("f{i}.txt")), "").unwrap();
        }
        let mut collapsed = HashSet::new();
        let mut entries = scan_vault_tree(&root, &collapsed);
        let deferred = expand_dir_sync_bounded(&mut entries, &root, &big, &mut collapsed, 3);
        assert!(deferred);
        assert!(collapsed.contains(&big));
        assert!(entries.iter().find(|e| e.path == big).unwrap().expanded);

        // In-memory untitled index scan matches only direct children of `big`.
        fs::write(big.join("Untitled-2.txt"), "").unwrap();
        fs::write(root.join("Untitled-9.txt"), "").unwrap();
        let full_entries = scan_vault_tree(&root, &collapsed);
        let used = existing_untitled_indices_in_entries(&full_entries, &big);
        assert_eq!(used, HashSet::from([2]));

        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn scan_and_search_guard_against_symlink_cycles() {
        let root = temp_dir("symlink_cycle");
        let sub = root.join("sub");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("note.md"), "ok").unwrap();
        std::os::unix::fs::symlink(&root, sub.join("loop")).unwrap();

        let mut expanded = HashSet::new();
        expanded.insert(sub.clone());
        expanded.insert(sub.join("loop"));
        let tree = scan_vault_tree(&root, &expanded);
        assert!(tree.iter().any(|e| e.name == "note.md"));

        let hits = search_vault_entries(&root, "note", 10);
        assert_eq!(hits.len(), 1);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn sidebar_row_at_matches_build_sidebar_rows_without_allocating() {
        let root = PathBuf::from("/vault");
        let dir_a = root.join("alpha");
        let entries = vec![
            VaultEntry {
                path: dir_a.clone(),
                name: "alpha".into(),
                is_dir: true,
                depth: 0,
                expanded: true,
                parent_hint: None,
            },
            VaultEntry {
                path: dir_a.join("a1.txt"),
                name: "a1.txt".into(),
                is_dir: false,
                depth: 1,
                expanded: false,
                parent_hint: None,
            },
            VaultEntry {
                path: root.join("root.txt"),
                name: "root.txt".into(),
                is_dir: false,
                depth: 0,
                expanded: false,
                parent_hint: None,
            },
        ];

        for spec in [
            None,
            Some((root.as_path(), true)),
            Some((root.as_path(), false)),
            Some((dir_a.as_path(), true)),
            Some((dir_a.as_path(), false)),
        ] {
            let expected = build_sidebar_rows(&entries, &root, spec);
            let slot = inline_create_slot(&entries, &root, spec);
            for ix in 0..expected.len() {
                assert_eq!(sidebar_row_at(entries.len(), slot, ix), Some(expected[ix]));
            }
            assert_eq!(sidebar_row_at(entries.len(), slot, expected.len()), None);
        }
    }
}
