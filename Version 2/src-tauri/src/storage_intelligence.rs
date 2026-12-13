use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::Read,
    path::{Component, Path, PathBuf},
    sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, State};
use walkdir::WalkDir;

#[derive(Clone, Default)]
pub struct StorageState {
    last_scan: Arc<Mutex<Option<ScanSnapshot>>>,
    cancel_scan: Arc<AtomicBool>,
    scan_running: Arc<AtomicBool>,
    operation_lock: Arc<Mutex<()>>,
}

struct ScanRunningGuard(Arc<AtomicBool>);
impl Drop for ScanRunningGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub entries_visited: usize,
    pub files_hashed: usize,
    pub current_name: String,
}

#[derive(Clone)]
struct ScanSnapshot {
    root: PathBuf,
    files: HashMap<String, ScannedFile>,
}

#[derive(Clone)]
struct ScannedFile {
    path: PathBuf,
    sha256: Option<String>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct StorageFile {
    pub path: String,
    pub name: String,
    pub size_bytes: u64,
    pub modified_unix: u64,
    pub category: String,
    pub flags: Vec<String>,
    pub sha256: Option<String>,
    pub duplicate_group: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageSummary {
    pub files_scanned: usize,
    pub total_bytes: u64,
    pub duplicate_files: usize,
    pub duplicate_bytes: u64,
    pub large_files: usize,
    pub temporary_files: usize,
    pub installers: usize,
    pub archives: usize,
    pub documents: usize,
    pub media: usize,
    pub review_candidates: usize,
    pub skipped_entries: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageScanResult {
    pub root: String,
    pub scanned_at: u64,
    pub summary: StorageSummary,
    pub files: Vec<StorageFile>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupResult {
    pub deleted_to_trash: usize,
    pub failed: Vec<String>,
}

#[tauri::command]
pub fn storage_feature_status() -> bool {
    cfg!(feature = "premium-storage")
}

#[tauri::command]
pub async fn scan_storage_directory(
    path: String,
    state: State<'_, StorageState>,
    app: AppHandle,
) -> Result<StorageScanResult, String> {
    let state = state.inner().clone();
    state.scan_running.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .map_err(|_| "A storage scan is already running.".to_string())?;
    state.cancel_scan.store(false, Ordering::Release);
    let running_guard = ScanRunningGuard(state.scan_running.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let _running_guard = running_guard;
        scan_storage_directory_blocking(path, state, app)
    })
    .await
    .map_err(|error| format!("Storage worker failed: {error}"))?
}

fn scan_storage_directory_blocking(
    path: String,
    state: StorageState,
    app: AppHandle,
) -> Result<StorageScanResult, String> {
    ensure_premium()?;
    let _operation_guard = state.operation_lock.try_lock()
        .map_err(|_| "Another storage operation is already running.".to_string())?;
    let requested = PathBuf::from(path.trim());
    if requested.as_os_str().is_empty() {
        return Err("Choose a folder to scan.".into());
    }
    let root = requested.canonicalize().map_err(|e| format!("Cannot access folder: {e}"))?;
    if !root.is_dir() {
        return Err("The selected location is not a folder.".into());
    }

    let mut entries_visited = 0usize;
    let mut files = Vec::new();
    let mut scanned = HashMap::new();
    let mut hash_groups: HashMap<String, Vec<usize>> = HashMap::new();
    let mut skipped = 0usize;

    for entry in WalkDir::new(&root).follow_links(false).into_iter() {
        if state.cancel_scan.load(Ordering::Relaxed) {
            let _ = app.emit("storage-scan-cancelled", ());
            return Err("Storage scan cancelled. No cleanup action was performed.".into());
        }
        entries_visited += 1;
        let entry = match entry {
            Ok(value) => value,
            Err(_) => { skipped += 1; continue; }
        };
        if entry.file_type().is_symlink() || !entry.file_type().is_file() {
            continue;
        }
        let file_path = entry.path().to_path_buf();
        let metadata = match fs::symlink_metadata(&file_path) {
            Ok(value) if value.file_type().is_file() => value,
            _ => { skipped += 1; continue; }
        };
        let size = metadata.len();
        let modified = metadata.modified().ok()
            .and_then(|v| v.duration_since(UNIX_EPOCH).ok())
            .map(|v| v.as_secs()).unwrap_or(0);
        let name = entry.file_name().to_string_lossy().to_string();
        let category = classify(&file_path, size);
        let mut flags = Vec::new();
        if size >= 1_000_000_000 { flags.push("large-file".to_string()); }
        if category == "temporary" { flags.push("temporary-review".to_string()); }
        if category == "installer" { flags.push("installer-review".to_string()); }
        if category == "archive" { flags.push("archive-review".to_string()); }
        let extension = file_path.extension().and_then(|v| v.to_str()).unwrap_or("").to_lowercase();
        if ["bak", "backup", "old", "orig", "swp", "swo", "save", "disabled"].contains(&extension.as_str()) {
            flags.push("backup-review".to_string());
            flags.push("review-candidate".to_string());
        }
        let age_seconds = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs().saturating_sub(modified);
        if modified > 0 && age_seconds > 365 * 24 * 60 * 60 {
            flags.push("stale-file".to_string());
            flags.push("review-candidate".to_string());
        }
        if !flags.is_empty() && flags.iter().any(|flag| flag.ends_with("-review")) {
            flags.push("review-candidate".to_string());
        }
        if name.starts_with('.') { flags.push("hidden".to_string()); }

        let digest = hash_file_with_cancel(&file_path, Some(&state.cancel_scan)).ok();
        if state.cancel_scan.load(Ordering::Relaxed) {
            let _ = app.emit("storage-scan-cancelled", ());
            return Err("Storage scan cancelled. No cleanup action was performed.".into());
        }
        let index = files.len();
        if let Some(hash) = &digest { hash_groups.entry(hash.clone()).or_default().push(index); }
        scanned.insert(file_path.to_string_lossy().to_string(), ScannedFile {
            path: file_path.clone(), sha256: digest.clone()
        });
        files.push(StorageFile {
            path: file_path.to_string_lossy().to_string(),
            name,
            size_bytes: size,
            modified_unix: modified,
            category,
            flags,
            sha256: digest,
            duplicate_group: None,
        });
        if entries_visited % 128 == 0 {
            let _ = app.emit("storage-scan-progress", ScanProgress {
                entries_visited,
                files_hashed: files.len(),
                current_name: name_for_progress(&file_path),
            });
        }
    }

    let mut duplicate_files = 0usize;
    let mut duplicate_bytes = 0u64;
    for (hash, indexes) in hash_groups {
        if indexes.len() > 1 {
            let mut keep_one = true;
            for index in indexes {
                files[index].duplicate_group = Some(hash.clone());
                files[index].flags.push("duplicate".into());
                files[index].flags.push("review-candidate".into());
                duplicate_files += 1;
                if keep_one {
                    keep_one = false;
                } else {
                    duplicate_bytes = duplicate_bytes.saturating_add(files[index].size_bytes);
                }
            }
        }
    }

    let total_bytes = files.iter().map(|f| f.size_bytes).sum();
    let count = |category: &str| files.iter().filter(|f| f.category == category).count();
    let summary = StorageSummary {
        files_scanned: files.len(),
        total_bytes,
        duplicate_files,
        duplicate_bytes,
        large_files: files.iter().filter(|f| f.flags.iter().any(|x| x == "large-file")).count(),
        temporary_files: count("temporary"),
        installers: count("installer"),
        archives: count("archive"),
        documents: count("document"),
        media: count("media"),
        review_candidates: files.iter().filter(|f| f.flags.iter().any(|flag| flag == "review-candidate")).count(),
        skipped_entries: skipped,
    };
    let _ = app.emit("storage-scan-progress", ScanProgress {
        entries_visited, files_hashed: files.len(), current_name: "Finalising results".into()
    });
    if state.cancel_scan.load(Ordering::Acquire) {
        let _ = app.emit("storage-scan-cancelled", ());
        return Err("Storage scan cancelled. No cleanup action was performed.".into());
    }
    let scanned_at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    *state.last_scan.lock().map_err(|_| "Storage scan state is unavailable.".to_string())? =
        Some(ScanSnapshot { root: root.clone(), files: scanned });

    let _ = app.emit("storage-scan-complete", ());
    Ok(StorageScanResult {
        root: root.to_string_lossy().to_string(), scanned_at, summary, files
    })
}

#[tauri::command]
pub fn cancel_storage_scan(state: State<'_, StorageState>) -> bool {
    if !state.scan_running.load(Ordering::Acquire) {
        return false;
    }
    state.cancel_scan.store(true, Ordering::Release);
    true
}

#[tauri::command]
pub async fn move_storage_files_to_trash(
    paths: Vec<String>,
    user_confirmed: bool,
    state: State<'_, StorageState>,
) -> Result<CleanupResult, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        move_storage_files_to_trash_blocking(paths, user_confirmed, state)
    })
    .await
    .map_err(|error| format!("Cleanup worker failed: {error}"))?
}

fn move_storage_files_to_trash_blocking(
    paths: Vec<String>,
    user_confirmed: bool,
    state: StorageState,
) -> Result<CleanupResult, String> {
    ensure_premium()?;
    let _operation_guard = state.operation_lock.try_lock()
        .map_err(|_| "Another storage operation is already running.".to_string())?;
    if !user_confirmed {
        return Err("Cleanup requires explicit user approval.".into());
    }
    if paths.is_empty() { return Err("Select at least one file.".into()); }
    let guard = state.last_scan.lock().map_err(|_| "Storage scan state is unavailable.".to_string())?;
    let snapshot = guard.as_ref().ok_or("Run a fresh scan before cleanup.")?;
    let requested: HashSet<String> = paths.into_iter().collect();
    let retain_one = duplicate_paths_to_retain(snapshot, &requested);

    let mut deleted = 0usize;
    let mut failed = Vec::new();

    for raw in requested {
        if retain_one.contains(&raw) {
            failed.push(format!("{raw}: retained as the final remaining copy in its duplicate group"));
            continue;
        }
        let Some(record) = snapshot.files.get(&raw) else {
            failed.push(format!("{raw}: not part of the latest scan"));
            continue;
        };
        let canonical = match record.path.canonicalize() {
            Ok(value) => value,
            Err(e) => { failed.push(format!("{raw}: {e}")); continue; }
        };
        if !canonical.starts_with(&snapshot.root) || canonical == snapshot.root
            || canonical.components().any(|c| matches!(c, Component::ParentDir)) {
            failed.push(format!("{raw}: path is outside the scanned folder"));
            continue;
        }
        if is_protected_path(&canonical) {
            failed.push(format!("{raw}: protected operating-system location"));
            continue;
        }
        match fs::symlink_metadata(&canonical) {
            Ok(value) if value.file_type().is_file() => {},
            _ => { failed.push(format!("{raw}: no longer a regular file")); continue; }
        }
        // A missing fingerprint means the scanner could not verify this file safely.
        let Some(expected) = &record.sha256 else {
            failed.push(format!("{raw}: file could not be fingerprinted during the scan"));
            continue;
        };
        // Re-hash immediately before trashing to avoid acting on a replaced file.
        match hash_file(&canonical) {
            Ok(actual) if &actual == expected => {},
            _ => { failed.push(format!("{raw}: file changed since the scan")); continue; }
        }
        match trash::delete(&canonical) {
            Ok(()) => deleted += 1,
            Err(e) => failed.push(format!("{raw}: {e}")),
        }
    }
    Ok(CleanupResult { deleted_to_trash: deleted, failed })
}

fn ensure_premium() -> Result<(), String> {
    if cfg!(feature = "premium-storage") { Ok(()) }
    else { Err("Local Storage Intelligence is a Premium feature.".into()) }
}

fn duplicate_paths_to_retain(
    snapshot: &ScanSnapshot,
    requested: &HashSet<String>,
) -> HashSet<String> {
    let mut groups: HashMap<String, Vec<String>> = HashMap::new();
    for (path, record) in &snapshot.files {
        if let Some(hash) = &record.sha256 {
            groups.entry(hash.clone()).or_default().push(path.clone());
        }
    }
    let mut retain = HashSet::new();
    for members in groups.values_mut() {
        if members.len() > 1 && members.iter().all(|path| requested.contains(path)) {
            members.sort();
            if let Some(keep_path) = members.first() {
                retain.insert(keep_path.clone());
            }
        }
    }
    retain
}

fn name_for_progress(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().to_string()
}

fn hash_file(path: &Path) -> Result<String, String> {
    hash_file_with_cancel(path, None)
}

fn hash_file_with_cancel(path: &Path, cancel: Option<&AtomicBool>) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 1024 * 1024];
    loop {
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err("Storage scan cancelled.".into());
        }
        let read = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if read == 0 { break; }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn classify(path: &Path, size: u64) -> String {
    let lower = path.to_string_lossy().to_lowercase();
    let ext = path.extension().and_then(|v| v.to_str()).unwrap_or("").to_lowercase();
    let temp_component = path.components().any(|part| {
        let value = part.as_os_str().to_string_lossy().to_lowercase();
        value == "temp" || value == "tmp" || value == "cache"
    });
    if temp_component || ["tmp", "temp", "log", "dmp", "cache"].contains(&ext.as_str()) {
        return "temporary".into();
    }
    if ["exe", "msi", "msix", "appx", "dmg", "pkg", "deb", "rpm", "appimage"].contains(&ext.as_str()) {
        return "installer".into();
    }
    if ["zip", "7z", "rar", "tar", "gz", "bz2", "xz", "zst"].contains(&ext.as_str()) {
        return "archive".into();
    }
    if ["pdf", "doc", "docx", "odt", "rtf", "txt", "md", "csv", "xls", "xlsx", "ppt", "pptx"].contains(&ext.as_str()) {
        return "document".into();
    }
    if ["jpg", "jpeg", "png", "gif", "webp", "bmp", "svg", "mp3", "wav", "flac", "aac", "mp4", "mkv", "mov", "avi"].contains(&ext.as_str()) {
        return "media".into();
    }
    let _ = (lower, size);
    "other".into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn classifies_common_file_types_without_ai() {
        assert_eq!(classify(Path::new("Downloads/setup.exe"), 12), "installer");
        assert_eq!(classify(Path::new("Docs/report.pdf"), 12), "document");
        assert_eq!(classify(Path::new("Media/movie.mp4"), 12), "media");
        assert_eq!(classify(Path::new("Temp/cache.bin"), 12), "temporary");
        assert_eq!(classify(Path::new("Backups/archive.zip"), 12), "archive");
        assert_eq!(classify(Path::new("Downloads/SETUP.MSI"), 12), "installer");
    }

    #[test]
    fn cancellation_interrupts_hashing() {
        use std::sync::atomic::AtomicBool;
        let cancel = AtomicBool::new(true);
        let result = hash_file_with_cancel(Path::new("this-file-does-not-need-to-exist"), Some(&cancel));
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("cancelled"));
    }

    #[test]
    fn duplicate_fingerprints_match_for_identical_content() {
        use std::io::Write;
        let unique = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path_a = std::env::temp_dir().join(format!("cyperfx-duplicate-a-{unique}.tmp"));
        let path_b = std::env::temp_dir().join(format!("cyperfx-duplicate-b-{unique}.tmp"));
        let mut a = File::create(&path_a).unwrap();
        let mut b = File::create(&path_b).unwrap();
        a.write_all(b"same local file content").unwrap();
        b.write_all(b"same local file content").unwrap();
        drop(a);
        drop(b);
        assert_eq!(hash_file(&path_a).unwrap(), hash_file(&path_b).unwrap());
        let _ = fs::remove_file(path_a);
        let _ = fs::remove_file(path_b);
    }

    #[test]
    fn duplicate_cleanup_always_retains_one_selected_copy() {
        let mut files = HashMap::new();
        for path in ["C:/test/a.bin", "C:/test/b.bin"] {
            files.insert(path.to_string(), ScannedFile {
                path: PathBuf::from(path),
                sha256: Some("identical-content-hash".into()),
            });
        }
        let snapshot = ScanSnapshot { root: PathBuf::from("C:/test"), files };
        let all_selected: HashSet<String> = ["C:/test/a.bin", "C:/test/b.bin"]
            .into_iter().map(|path| path.to_string()).collect();
        let retained = duplicate_paths_to_retain(&snapshot, &all_selected);
        assert_eq!(retained.len(), 1);
        assert!(retained.contains("C:/test/a.bin"));

        let one_selected: HashSet<String> = ["C:/test/b.bin"]
            .into_iter().map(|path| path.to_string()).collect();
        assert!(duplicate_paths_to_retain(&snapshot, &one_selected).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn protects_windows_system_root() {
        if let Some(root) = std::env::var_os("SystemRoot") {
            assert!(is_protected_path(&PathBuf::from(root).join("System32")));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn protects_linux_etc_tree() {
        assert!(is_protected_path(Path::new("/etc/passwd")));
    }
}

fn is_protected_path(path: &Path) -> bool {
    #[cfg(windows)]
    {
        for key in ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"] {
            if let Some(value) = std::env::var_os(key) {
                let root = PathBuf::from(value);
                if path.starts_with(&root) { return true; }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        for root in ["/System", "/Library", "/Applications"] {
            if path.starts_with(root) { return true; }
        }
    }
    #[cfg(target_os = "linux")]
    {
        for root in ["/bin", "/boot", "/dev", "/etc", "/lib", "/lib64", "/proc", "/root", "/run", "/sbin", "/sys", "/usr"] {
            if path.starts_with(root) { return true; }
        }
    }
    false
}
