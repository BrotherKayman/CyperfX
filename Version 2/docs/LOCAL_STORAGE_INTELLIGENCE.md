# Local Storage Intelligence

Premium-only file inventory and cleanup module integrated into CyperfX Version 2.

## Security and privacy model

- Directory traversal, metadata inspection, SHA-256 hashing, categorization and duplicate grouping execute in Rust on the local machine.
- No file contents, names, paths, hashes or directory listings are sent to Gemini or any cloud service.
- Gemini is not required. The classifier is deterministic and extension/path based.
- Symlinks are not followed. Inaccessible entries are skipped and counted.
- Cleanup is a separate command. The UI must obtain an explicit confirmation before invoking it.
- Rust checks that every requested path belongs to the latest scanned root, verifies it remains a regular file, and re-hashes it before moving it to the operating system Trash / Recycle Bin.
- Files are moved to Trash, not permanently unlinked.

## Premium build

The backend gates both scanning and cleanup behind the Cargo feature `premium-storage`. The default/free build does not expose access to the feature. Build the Premium edition with:

```powershell
cd "Version 2"
npm install
npm run tauri -- build --features premium-storage
```

The app reports Premium availability from Rust; the frontend cannot grant itself access. This is a compile-time edition gate, not a complete online subscription/licence verification system. Connect it to the product's signed entitlement/licensing service before selling time-limited subscriptions.

## Current scan categories

Temporary/cache candidates, installers, archives, documents, media and other files. Files of at least 1 GB are flagged. Backup-like extensions and files older than 365 days are marked as review candidates, never auto-deleted. Duplicate candidates are exact SHA-256 matches. The reclaimable duplicate estimate keeps one copy per matching hash group. Rust also enforces this during cleanup: if every member of a duplicate group is selected, one deterministic copy is retained. A category or flag is a review hint, not a claim that a file is safe to delete.

## Scan progress and cancellation

The desktop UI listens for Rust-emitted progress events and displays entries visited, files fingerprinted and the current filename. The user can request cancellation at any time. Rust checks the cancellation flag between directory entries and between 1 MiB hashing chunks. A cancelled scan returns an error, does not replace the previous completed scan snapshot, and never invokes cleanup.

Traversal, hashing and cleanup run on dedicated blocking workers. This keeps long-running filesystem operations away from the UI command thread and allows cancellation requests to be handled concurrently. A shared operation lock prevents scans and cleanup from running over the same snapshot at the same time.

## Windows application icon

The repository currently has no `src-tauri/icons/icon.ico`. The CI workflow generates a tiny temporary ICO in Cargo's build output directory only to validate Rust and Tauri compilation; it is not a product icon and is never committed or used by normal builds. Before distributing CyperfX, provide the approved branded icon at `Version 2/src-tauri/icons/icon.ico` and verify the installer artwork.

## Known next steps

1. Add worker-thread scanning, progress events and cancellation for very large trees.
2. Add platform-aware known cache/temp locations and safer exclusion rules.
3. Add a dedicated duplicate-set view with one-copy-retention workflow.
4. Add unit/integration tests for traversal, path escape, symlink, mutation and trash failures.
5. Add signed entitlement verification and Premium account lifecycle.
6. Add optional Gemini conversation using user-selected metadata only, with explicit opt-in and no automatic file-content upload.
