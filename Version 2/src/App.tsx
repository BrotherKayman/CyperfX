import { useEffect, useMemo, useState } from "react";
import { Activity, AlertTriangle, Cpu, HardDrive, RefreshCw, ShieldCheck, MemoryStick, Monitor, CheckCircle2, CircleHelp, FolderSearch, Trash2, Search, LockKeyhole, ArrowLeft, File, Archive, Clock3 } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";

type Disk = { mountpoint: string; filesystem: string; total_gb: number; free_gb: number; used_percent: number };
type Snapshot = {
  computer_name: string; operating_system: string; os_release: string; processor: string;
  logical_processors: number; cpu_percent: number | null; memory_total_gb: number;
  memory_available_gb: number; memory_percent: number; disks: Disk[];
  battery_percent: number | null; battery_plugged_in: boolean | null;
  collected_at: string; notes: string[];
};
type StorageFile = { path: string; name: string; sizeBytes: number; modifiedUnix: number; category: string; flags: string[]; sha256: string | null; duplicateGroup: string | null };
type ScanProgress = { entriesVisited:number; filesHashed:number; currentName:string };
type StorageScan = { root: string; scannedAt: number; summary: { filesScanned:number; totalBytes:number; duplicateFiles:number; duplicateBytes:number; largeFiles:number; temporaryFiles:number; installers:number; archives:number; documents:number; media:number; reviewCandidates:number; skippedEntries:number }; files: StorageFile[] };

export default function App() {
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);
  const [view, setView] = useState<"overview"|"storage">("overview");
  const [premium, setPremium] = useState(false);
  const [scan, setScan] = useState<StorageScan|null>(null);
  const [scanError, setScanError] = useState("");
  const [scanBusy, setScanBusy] = useState(false);
  const [scanProgress, setScanProgress] = useState<ScanProgress|null>(null);
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState("all");
  const [selected, setSelected] = useState<string[]>([]);
  const [cleanupBusy, setCleanupBusy] = useState(false);
  const [notice, setNotice] = useState("");

  async function runDiagnosis() {
    setLoading(true); setError("");
    try { setSnapshot(await invoke<Snapshot>("get_system_snapshot")); }
    catch (e) { setError(String(e)); }
    finally { setLoading(false); }
  }
  useEffect(() => {
    void runDiagnosis();
    void invoke<boolean>("storage_feature_status").then(setPremium).catch(()=>setPremium(false));
    let stopProgress: (()=>void)|undefined;
    let stopComplete: (()=>void)|undefined;
    let stopCancelled: (()=>void)|undefined;
    void listen<ScanProgress>("storage-scan-progress", event => setScanProgress(event.payload)).then(fn => { stopProgress=fn; });
    void listen("storage-scan-complete", () => setScanProgress(null)).then(fn => { stopComplete=fn; });
    void listen("storage-scan-cancelled", () => setScanProgress(null)).then(fn => { stopCancelled=fn; });
    return () => { stopProgress?.(); stopComplete?.(); stopCancelled?.(); };
  }, []);

  async function chooseAndScan() {
    setScanError(""); setNotice("");
    try {
      const selectedFolder = await open({ directory:true, multiple:false, title:"Choose a folder for a local storage scan" });
      if (typeof selectedFolder !== "string") return;
      setScanBusy(true); setScanProgress({entriesVisited:0,filesHashed:0,currentName:"Starting scan"}); setSelected([]);
      setScan(await invoke<StorageScan>("scan_storage_directory", { path:selectedFolder }));
    } catch(e) { setScanError(String(e)); }
    finally { setScanBusy(false); setScanProgress(null); }
  }
  const visibleFiles = useMemo(() => (scan?.files ?? []).filter(file =>
    (category === "all" ||
      (category === "duplicates" && file.flags.includes("duplicate")) ||
      (category === "large" && file.flags.includes("large-file")) ||
      (category === "review" && file.flags.includes("review-candidate")) ||
      file.category === category) &&
    (file.name.toLowerCase().includes(query.toLowerCase()) || file.path.toLowerCase().includes(query.toLowerCase()))
  ), [scan, category, query]);
  const selectedBytes = (scan?.files ?? []).filter(f=>selected.includes(f.path)).reduce((sum,f)=>sum+f.sizeBytes,0);
  function toggleFile(path:string) { setSelected(current=>current.includes(path)?current.filter(p=>p!==path):[...current,path]); }
  function toggleVisible() {
    const visible = visibleFiles.slice(0,2000).map(f=>f.path);
    setSelected(current => visible.every(p=>current.includes(p)) ? current.filter(p=>!visible.includes(p)) : [...new Set([...current,...visible])]);
  }
  async function cancelScan() {
    try { await invoke<boolean>("cancel_storage_scan"); }
    catch(e) { setScanError(String(e)); }
  }
  async function cleanupSelected() {
    if (!selected.length) return;
    const approved = window.confirm(`Move ${selected.length} selected file(s) to your system Trash / Recycle Bin?\n\nThis action will not permanently erase them. Review your selection before continuing.`);
    if (!approved) return;
    setCleanupBusy(true); setNotice(""); setScanError("");
    try {
      const result = await invoke<{deletedToTrash:number;failed:string[]}>("move_storage_files_to_trash", { paths:selected, userConfirmed:true });
      setNotice(`${result.deletedToTrash} file(s) moved to Trash.${result.failed.length ? ` ${result.failed.length} could not be moved.` : ""}`);
      setSelected([]);
      if (scan) await rescanSameFolder(scan.root);
    } catch(e) { setScanError(String(e)); }
    finally { setCleanupBusy(false); }
  }
  async function rescanSameFolder(path:string) {
    try { setScan(await invoke<StorageScan>("scan_storage_directory",{path})); } catch(e) { setScanError(String(e)); }
  }

  const disk = snapshot?.disks?.[0];
  return <div className="app-shell">
    <aside className="sidebar">
      <div className="brand"><div className="brand-mark">CX</div><div><strong>CyperfX</strong><span>TECHNICIAN CONSOLE</span></div></div>
      <div className="nav-label">WORKSPACE</div>
      <button className={view==="overview"?"nav-item active":"nav-item"} onClick={()=>setView("overview")}><Activity size={17}/> Overview</button>
      <button className={view==="storage"?"nav-item active":"nav-item"} onClick={()=>setView("storage")}><FolderSearch size={17}/> Storage intelligence <span className="soon">PRO</span></button>
      <div className="nav-item muted"><HardDrive size={17}/> Drive health <span className="soon">NEXT</span></div>
      <div className="nav-item muted"><ShieldCheck size={17}/> Threat scan <span className="soon">NEXT</span></div>
      <div className="nav-item muted"><Monitor size={17}/> Reports <span className="soon">NEXT</span></div>
      <div className="sidebar-bottom"><span className="status-dot"/>Local workstation<br/><small>Local-first diagnostic mode</small></div>
    </aside>
    <main className="main-content">
      {view==="overview" ? <>
        <header className="topbar"><div><div className="eyebrow">SYSTEM DIAGNOSTICS / OVERVIEW</div><h1>Computer health</h1><p>Review a live snapshot of this workstation.</p></div><button className="refresh-button" onClick={() => void runDiagnosis()} disabled={loading}><RefreshCw size={16} className={loading ? "spin" : ""}/>{loading ? "Scanning…" : "Run diagnosis"}</button></header>
        {error && <div className="error-banner"><AlertTriangle size={18}/><div><strong>Could not collect diagnostics</strong><p>{error}</p><small>Confirm Python 3 and dependencies are installed, then launch via Tauri.</small></div></div>}
        <section className="status-strip"><div className="status-icon"><CheckCircle2 size={20}/></div><div><strong>{snapshot ? "System snapshot collected" : loading ? "Collecting system information" : "Waiting for first scan"}</strong><p>{snapshot ? "Last checked " + new Date(snapshot.collected_at).toLocaleString() : "No changes will be made to this computer."}</p></div><span className="readonly-pill">READ-ONLY</span></section>
        <section className="metric-grid">
          <Metric icon={<Cpu/>} label="CPU usage" value={snapshot?.cpu_percent == null ? "—" : snapshot.cpu_percent.toFixed(0) + "%"} detail={snapshot ? snapshot.logical_processors + " logical processors" : "Awaiting scan"} percent={snapshot?.cpu_percent ?? 0}/>
          <Metric icon={<MemoryStick/>} label="Memory in use" value={snapshot ? snapshot.memory_percent.toFixed(0) + "%" : "—"} detail={snapshot ? snapshot.memory_available_gb.toFixed(1) + " GB available" : "Awaiting scan"} percent={snapshot?.memory_percent ?? 0}/>
          <Metric icon={<HardDrive/>} label="System storage" value={disk ? disk.used_percent.toFixed(0) + "%" : "—"} detail={disk ? disk.free_gb.toFixed(1) + " GB free on " + disk.mountpoint : "Awaiting scan"} percent={disk?.used_percent ?? 0}/>
        </section>
        <section className="content-grid">
          <div className="panel"><div className="panel-heading"><div><span className="eyebrow">HARDWARE & OS</span><h2>System information</h2></div><Monitor size={19}/></div>
            <InfoRow label="Computer name" value={snapshot?.computer_name ?? "—"}/><InfoRow label="Operating system" value={snapshot ? snapshot.operating_system + " " + snapshot.os_release : "—"}/><InfoRow label="Processor" value={snapshot?.processor ?? "—"}/><InfoRow label="Installed memory" value={snapshot ? snapshot.memory_total_gb.toFixed(1) + " GB" : "—"}/><InfoRow label="Battery" value={snapshot?.battery_percent == null ? "Not reported / desktop" : snapshot.battery_percent + "%" + (snapshot.battery_plugged_in ? " · Plugged in" : "")}/>
          </div>
          <div className="panel"><div className="panel-heading"><div><span className="eyebrow">INITIAL CHECK</span><h2>Observations</h2></div><CircleHelp size={19}/></div>
            {!snapshot && !error && <div className="empty-state">Collecting the first system snapshot…</div>}
            {snapshot && snapshot.notes.length === 0 && <div className="finding good"><CheckCircle2 size={18}/><div><strong>No immediate threshold warnings</strong><p>This is not a full hardware or malware scan.</p></div></div>}
            {snapshot?.notes.map((note, i) => <div className="finding warning" key={i}><AlertTriangle size={18}/><div><strong>Review recommended</strong><p>{note}</p></div></div>)}
            <div className="notice"><ShieldCheck size={17}/><p>Initial checks are indicators only. SMART drive health and threat scanning will be added as separate, evidence-based modules.</p></div>
          </div>
        </section>
        <section className="panel drive-panel"><div className="panel-heading"><div><span className="eyebrow">STORAGE INVENTORY</span><h2>Detected filesystems</h2></div><span className="count-pill">{snapshot?.disks.length ?? 0} found</span></div>
          {snapshot?.disks.length ? <div className="table-wrap"><table><thead><tr><th>Mount point</th><th>Filesystem</th><th>Capacity</th><th>Free</th><th>Used</th></tr></thead><tbody>{snapshot.disks.map(d => <tr key={d.mountpoint}><td><HardDrive size={15}/> {d.mountpoint}</td><td>{d.filesystem || "Unknown"}</td><td>{d.total_gb.toFixed(1)} GB</td><td>{d.free_gb.toFixed(1)} GB</td><td><div className="usage-cell"><div className="usage-track"><div style={{width: Math.min(d.used_percent, 100) + "%"}}/></div>{d.used_percent.toFixed(0)}%</div></td></tr>)}</tbody></table></div> : <div className="empty-state">Drive information will appear after the snapshot is collected.</div>}
        </section>
        <footer>CyperfX Version 2 <span>•</span> Local-first foundation <span>•</span> No repair or deletion actions</footer>
      </> : <StorageView premium={premium} scan={scan} scanError={scanError} scanBusy={scanBusy} query={query} setQuery={setQuery} category={category} setCategory={setCategory} visibleFiles={visibleFiles} selected={selected} selectedBytes={selectedBytes} toggleFile={toggleFile} toggleVisible={toggleVisible} chooseAndScan={chooseAndScan} cleanupSelected={cleanupSelected} cleanupBusy={cleanupBusy} notice={notice} scanProgress={scanProgress} cancelScan={cancelScan} onBack={()=>setView("overview")}/>}
    </main>
  </div>;
}
function StorageView(props:{premium:boolean;scan:StorageScan|null;scanError:string;scanBusy:boolean;query:string;setQuery:(v:string)=>void;category:string;setCategory:(v:string)=>void;visibleFiles:StorageFile[];selected:string[];selectedBytes:number;toggleFile:(p:string)=>void;toggleVisible:()=>void;chooseAndScan:()=>void;cleanupSelected:()=>void;cleanupBusy:boolean;notice:string;scanProgress:ScanProgress|null;cancelScan:()=>void;onBack:()=>void}) {
  const {premium,scan,scanError,scanBusy,query,setQuery,category,setCategory,visibleFiles,selected,selectedBytes,toggleFile,toggleVisible,chooseAndScan,cleanupSelected,cleanupBusy,notice,scanProgress,cancelScan,onBack}=props;
  if (!premium) return <><header className="topbar"><div><div className="eyebrow">PREMIUM MODULE</div><h1>Local Storage Intelligence</h1><p>Private, on-device file analysis and cleanup.</p></div><button className="back-button" onClick={onBack}><ArrowLeft size={16}/> Overview</button></header><section className="premium-lock panel"><div className="lock-icon"><LockKeyhole size={28}/></div><span className="eyebrow">CYPERFX PREMIUM</span><h2>Unlock intelligent local storage management</h2><p>This module is reserved for Premium builds. Scanning, file classification and duplicate detection run on this device. No file contents are uploaded.</p><div className="lock-list"><span><CheckCircle2/> Local file classification without AI</span><span><CheckCircle2/> Duplicate detection and storage analytics</span><span><CheckCircle2/> User-approved cleanup to system Trash</span></div></section><footer>Premium entitlement is enforced by the Rust desktop backend.</footer></>;
  return <>
    <header className="topbar"><div><div className="eyebrow">PREMIUM / LOCAL FILE ANALYSIS</div><h1>Storage intelligence</h1><p>Discover what occupies storage. Your files remain on this device.</p></div><button className="back-button" onClick={onBack}><ArrowLeft size={16}/> Overview</button></header>
    <section className="storage-actions panel"><div><div className="eyebrow">LOCAL SCAN</div><h2>{scan ? scan.root : "Choose a folder to analyse"}</h2><p>File names, sizes and locally computed hashes are analysed by Rust. File contents never leave this device.</p></div><div className="scan-controls">{scanBusy&&<button className="back-button" onClick={()=>void cancelScan()}>Cancel scan</button>}<button className="refresh-button" onClick={()=>void chooseAndScan()} disabled={scanBusy||cleanupBusy}><FolderSearch size={16}/>{scanBusy?"Scanning files…":scan?"Scan another folder":"Choose folder & scan"}</button></div></section>
    {scanBusy && <div className="scan-progress panel"><div className="progress-copy"><strong>Scanning locally</strong><span>{scanProgress?.entriesVisited.toLocaleString() ?? "0"} entries visited · {scanProgress?.filesHashed.toLocaleString() ?? "0"} files fingerprinted</span></div><div className="progress-track"><div className="progress-indeterminate"/></div><small>{scanProgress?.currentName ?? "Preparing filesystem traversal"} · No files are uploaded.</small></div>}
    {scanError && <div className="error-banner"><AlertTriangle size={18}/><div><strong>Storage operation could not complete</strong><p>{scanError}</p></div></div>}
    {notice && <div className="status-strip"><CheckCircle2 size={18}/><strong>{notice}</strong></div>}
    {scan && <>
      <section className="storage-metrics">
        <Metric icon={<File/>} label="Files analysed" value={scan.summary.filesScanned.toLocaleString()} detail={formatBytes(scan.summary.totalBytes)+" total"} percent={0}/>
        <Metric icon={<CopyIcon/>} label="Duplicate files" value={scan.summary.duplicateFiles.toLocaleString()} detail={formatBytes(scan.summary.duplicateBytes)+" in duplicate sets"} percent={0}/>
        <Metric icon={<AlertTriangle/>} label="Large files" value={scan.summary.largeFiles.toLocaleString()} detail="1 GB or larger" percent={0}/>
        <Metric icon={<Clock3/>} label="Temporary files" value={scan.summary.temporaryFiles.toLocaleString()} detail="Review before cleanup" percent={0}/>
      </section>
      <section className="category-strip">
        {(["all","duplicates","large","review","document","media","archive","installer","temporary","other"] as const).map((c)=>{
          const count = c==="all" ? scan.files.length : c==="duplicates" ? scan.summary.duplicateFiles : c==="large" ? scan.summary.largeFiles : c==="review" ? scan.summary.reviewCandidates : scan.files.filter(f=>f.category===c).length;
          const label = c==="all" ? "All files" : c==="large" ? "Large files" : c==="review" ? "Review candidates" : c==="duplicates" ? "Duplicates" : c[0].toUpperCase()+c.slice(1);
          return <button key={c} className={category===c?"category-chip selected":"category-chip"} onClick={()=>setCategory(c)}>{label} <b>{count}</b></button>;
        })}
      </section>
      <section className="panel file-panel">
        <div className="file-toolbar"><div><span className="eyebrow">DISCOVERED FILES</span><h2>{visibleFiles.length.toLocaleString()} results</h2></div><div className="file-tools"><div className="search-box"><Search size={15}/><input value={query} onChange={e=>setQuery(e.target.value)} placeholder="Search file names or paths"/></div><button className="select-button" onClick={toggleVisible} disabled={scanBusy||cleanupBusy}>Select visible</button></div></div>
        <div className="selection-bar"><span>{selected.length} selected · {formatBytes(selectedBytes)}</span><button className="danger-button" onClick={()=>void cleanupSelected()} disabled={!selected.length||cleanupBusy||scanBusy}><Trash2 size={15}/>{cleanupBusy?"Moving…":"Move to Trash"}</button></div>
        <div className="table-wrap"><table className="files-table"><thead><tr><th></th><th>Name / path</th><th>Category</th><th>Size</th><th>Review flags</th></tr></thead><tbody>
          {visibleFiles.slice(0,2000).map(file=><tr key={file.path}><td><input type="checkbox" checked={selected.includes(file.path)} disabled={scanBusy||cleanupBusy} onChange={()=>toggleFile(file.path)}/></td><td><strong>{file.name}</strong><small>{file.path}</small></td><td><span className="file-category">{file.category}</span></td><td>{formatBytes(file.sizeBytes)}</td><td>{file.flags.map(flag=><span className="flag" key={flag}>{flag}</span>)}</td></tr>)}
          {!visibleFiles.length&&<tr><td colSpan={5}><div className="empty-state">No files match the current filters.</div></td></tr>}
        </tbody></table></div>
        {visibleFiles.length>2000&&<p className="table-footnote">Showing the first 2,000 matching files. Narrow the filters to review more.</p>}
      </section>
      <p className="safety-note"><ShieldCheck size={16}/> Cleanup sends selected files to the operating system Trash / Recycle Bin. Rust revalidates every path and file hash against the latest scan. Your explicit confirmation is required for each cleanup action.</p>
      <footer>Scanned {new Date(scan.scannedAt*1000).toLocaleString()} · {scan.summary.skippedEntries} inaccessible entries skipped · Local-only processing</footer>
    </>}
  </>;
}
function CopyIcon(){return <Archive/>}
function formatBytes(value:number){if(!value)return "0 B";const units=["B","KB","MB","GB","TB"];const i=Math.min(Math.floor(Math.log(value)/Math.log(1024)),4);return (value/Math.pow(1024,i)).toFixed(i?1:0)+" "+units[i];}
function Metric({icon,label,value,detail,percent}:{icon:React.ReactNode;label:string;value:string;detail:string;percent:number}) {
  return <div className="metric-card"><div className="metric-top"><span className="metric-icon">{icon}</span><span className="eyebrow">{label}</span></div><div className="metric-value">{value}</div><div className="metric-detail">{detail}</div><div className="metric-track"><div style={{width:Math.max(0,Math.min(percent,100)) + "%"}}/></div></div>;
}
function InfoRow({label,value}:{label:string;value:string}) { return <div className="info-row"><span>{label}</span><strong>{value}</strong></div>;}