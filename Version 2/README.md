# CyperfX — Version 2

Windows-first, local-first technician diagnostics application built with **Tauri 2 + Rust + React + TypeScript** and a local Python diagnostics bridge.

## Run locally

From this directory:

```powershell
npm install
python -m pip install -r diagnostics/requirements.txt
npm run tauri dev
```

## Premium Local Storage Intelligence

See [docs/LOCAL_STORAGE_INTELLIGENCE.md](docs/LOCAL_STORAGE_INTELLIGENCE.md) for the privacy model, safety controls and Premium build instructions.

The storage scanner runs entirely in Rust on the local device. It categorizes files without AI, computes SHA-256 hashes locally for exact duplicate detection, reports storage analytics, and moves user-approved files to the system Trash / Recycle Bin. It does not upload files or file contents. Gemini is not required.

## Existing limitations

This remains a development scaffold. Python is invoked from the host environment; fully offline Python packaging is a later task. Hardware diagnostics are informational, not a definitive health or security verdict.
