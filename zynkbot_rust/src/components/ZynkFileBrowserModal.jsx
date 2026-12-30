import React, { useState, useEffect, useCallback } from 'react';
import Icon from './Icon';
import ReactDOM from 'react-dom';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { save, open } from '@tauri-apps/plugin-dialog';
import ControlsPage from './ControlsPage';
import { OWN_FILES } from '../utils/shareNames';
import '../styles/ZynkFileBrowserModal.css';

/** Format seconds as "1h 23m 45s", "2m 15s", or "8s". */
function formatDuration(seconds) {
  if (!isFinite(seconds) || seconds < 0) return '—';
  if (seconds < 60) return `${Math.round(seconds)}s`;
  const m = Math.floor(seconds / 60);
  const s = Math.round(seconds % 60);
  if (m < 60) return `${m}m ${s}s`;
  const h = Math.floor(m / 60);
  const mm = m % 60;
  return `${h}h ${mm}m ${s}s`;
}

/** Format a bytes/second number as "1.4 MB/s" or "850 KB/s". */
function formatRate(bytesPerSecond) {
  if (!isFinite(bytesPerSecond) || bytesPerSecond <= 0) return '—';
  if (bytesPerSecond < 1024) return `${bytesPerSecond.toFixed(0)} B/s`;
  if (bytesPerSecond < 1048576) return `${(bytesPerSecond / 1024).toFixed(1)} KB/s`;
  return `${(bytesPerSecond / 1048576).toFixed(1)} MB/s`;
}

function buildFolderTree(files) {
  const root = { children: {}, files: [] };
  files.forEach(file => {
    const parts = file.relative_path.replace(/\\/g, '/').split('/');
    const dirs = parts.slice(0, -1);
    let node = root;
    for (const dir of dirs) {
      if (!node.children[dir]) {
        node.children[dir] = { name: dir, children: {}, files: [] };
      }
      node = node.children[dir];
    }
    node.files.push(file);
  });
  return root;
}

function fileIcon(filename) {
  const ext = filename.split('.').pop().toLowerCase();
  if (ext === 'pdf') return '📑';
  if (['doc', 'docx', 'txt', 'md', 'rtf'].includes(ext)) return '📄';
  if (['jpg', 'jpeg', 'png', 'gif', 'svg', 'webp'].includes(ext)) return '🖼️';
  if (['mp3', 'wav', 'ogg', 'flac'].includes(ext)) return '🎵';
  if (['mp4', 'avi', 'mov', 'mkv'].includes(ext)) return '🎬';
  if (['xls', 'xlsx', 'csv'].includes(ext)) return '📊';
  if (['zip', 'tar', 'gz', '7z'].includes(ext)) return '📦';
  if (['rs', 'js', 'jsx', 'ts', 'tsx', 'py', 'go', 'java', 'c', 'cpp'].includes(ext)) return '💻';
  if (['json', 'yaml', 'yml', 'toml', 'xml'].includes(ext)) return '⚙️';
  return '📄';
}

const KB_TYPES = new Set(['pdf', 'txt', 'md', 'csv', 'json', 'yaml', 'yml', 'xml', 'html', 'htm', 'toml', 'rs', 'js', 'jsx', 'ts', 'tsx', 'py', 'java', 'cpp', 'c', 'h', 'css', 'log']);
const isKBCompatible = (filename) => KB_TYPES.has(filename.split('.').pop().toLowerCase());
// A model file: "→ Models" makes it usable here without taking it out of the share (2026-10-23).
const isModelFile = (filename) => filename.toLowerCase().endsWith('.gguf');

// The phone's screen stays on while any download runs (MainActivity.keepScreenOn), so the
// app stays in front and a long model transfer is not frozen with the screen. Tracked per
// file; released when the last one ends or fails.
const activeDownloads = new Set();
const holdScreen = (key, on) => {
  if (!window.AndroidPaths?.keepScreenOn) return;
  if (on) activeDownloads.add(key); else activeDownloads.delete(key);
  try { window.AndroidPaths.keepScreenOn(activeDownloads.size > 0); } catch (_) {}
};

function formatBytes(bytes) {
  if (!bytes) return '';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1048576) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1073741824) return `${(bytes / 1048576).toFixed(1)} MB`;
  return `${(bytes / 1073741824).toFixed(2)} GB`;
}

// Several files at once (Matt, 2026-12-07: "you can't select multiple files at a time. Could
// you do a long press to select multiple files or some other method?"): Select at the top
// turns on a tick box per file, and one bar of actions works on what is ticked; on a phone a
// long press on a file does the same as Select, with that file ticked.
function useLongPress(onLongPress, ms = 550) {
  const timer = React.useRef(null);
  const start = (e) => { if (!onLongPress) return; const arg = e.currentTarget; timer.current = setTimeout(() => { timer.current = null; onLongPress(arg); }, ms); };
  const cancel = () => { if (timer.current) { clearTimeout(timer.current); timer.current = null; } };
  return { onTouchStart: start, onTouchEnd: cancel, onTouchMove: cancel, onTouchCancel: cancel };
}

function FileRow({ file, filename, extra, selecting, selected, onTick, onLongPress, children }) {
  const hold = useLongPress(onLongPress ? () => onLongPress(file.relative_path) : null);
  return (
    <div className={`zfb-file-row${extra ? ' ' + extra : ''}${selected ? ' zfb-selected' : ''}`} {...hold}
      onClick={selecting ? () => onTick(file.relative_path) : undefined} style={selecting ? { cursor: 'pointer' } : undefined}>
      {selecting && <input type="checkbox" checked={!!selected} onChange={() => onTick(file.relative_path)} onClick={(e) => e.stopPropagation()} aria-label={`Select ${filename}`} style={{ width: '18px', height: '18px', flexShrink: 0 }} />}
      <span className="zfb-file-icon">{fileIcon(filename)}</span>
      <span className="zfb-file-name" title={file.relative_path}>{filename}</span>
      {file.file_size > 0 && (
        <span className="zfb-file-size">{formatBytes(file.file_size)}</span>
      )}
      {!selecting && children}
    </div>
  );
}

function FolderNode({ node, name, level, expandedFolders, onToggle, onKB, onSave, onAddModel, shareId, deviceId, isOwnShare, onRemove, onMove, selecting, selected, onTick, onLongPress }) {
  const isExpanded = expandedFolders.has(name);
  const childKeys = Object.keys(node.children);

  return (
    <div className="zfb-folder-node" style={{ paddingLeft: level > 0 ? '16px' : '0' }}>
      <div className="zfb-folder-header" onClick={() => onToggle(name)}>
        <span>{isExpanded ? '📂' : '📁'}</span>
        <span className="zfb-folder-name">{node.name}</span>
      </div>

      {isExpanded && (
        <div className="zfb-folder-contents">
          {childKeys.map(key => (
            <FolderNode
              key={key}
              node={node.children[key]}
              name={`${name}/${key}`}
              level={level + 1}
              expandedFolders={expandedFolders}
              onToggle={onToggle}
              onKB={onKB}
              onSave={onSave}
              onAddModel={onAddModel}
              onRemove={onRemove}
              onMove={onMove}
              shareId={shareId}
              deviceId={deviceId}
              isOwnShare={isOwnShare}
              selecting={selecting}
              selected={selected}
              onTick={onTick}
              onLongPress={onLongPress}
            />
          ))}
          {node.files.map((file, idx) => {
            const filename = file.relative_path.replace(/\\/g, '/').split('/').pop();
            return (
              <FileRow key={idx} file={file} filename={filename} selecting={selecting} selected={selected.has(file.relative_path)} onTick={onTick} onLongPress={onLongPress}>
                <div className="zfb-file-actions">
                    {isModelFile(filename) && (
                      <button
                        className="zfb-btn-kb"
                        onClick={() => onAddModel(shareId, file.relative_path, deviceId)}
                        title="Add to my models: make this model available in the model list"
                      >
                        → Models
                      </button>
                    )}
                    {isOwnShare && (
                      <>
                        <button className="zfb-btn-save" onClick={() => onMove(shareId, file.relative_path)} title="Move this file somewhere else on this device">Move…</button>
                        <button className="zfb-btn-danger" onClick={() => onRemove(shareId, file.relative_path, file.file_size)} title="Remove this file from this device's folder">Remove</button>
                      </>
                    )}
                    {!isOwnShare && isKBCompatible(filename) && (
                      <button
                        className="zfb-btn-kb"
                        onClick={() => onKB(shareId, file.relative_path, deviceId)}
                        title="Download to Knowledge Base"
                      >
                        → KB
                      </button>
                    )}
                    {!isOwnShare && (
                      <button
                        className="zfb-btn-save"
                        onClick={() => onSave(shareId, file.relative_path, deviceId)}
                        title="Save to custom location"
                      >
                        Save…
                      </button>
                    )}
                </div>
              </FileRow>
            );
          })}
        </div>
      )}
    </div>
  );
}

export default function ZynkFileBrowserModal({ isOpen, onClose, shareId, deviceId, shareName, userId, localDeviceId }) {
  const [files, setFiles] = useState([]);
  // Several files at once: which are ticked, by their path within the share (2026-12-07).
  const [selecting, setSelecting] = useState(false);
  const [selected, setSelected] = useState(() => new Set());
  const [busy, setBusy] = useState(false);
  const [loading, setLoading] = useState(false);
  const [message, setMessage] = useState('');
  const [expandedFolders, setExpandedFolders] = useState(new Set());

  // Active downloads keyed by relative_path. Each entry holds:
  //   { bytesWritten, totalBytes, startedAt (ms), status: 'transferring'|'complete' }
  // Populated by listening for zynklink:download:{start,progress,complete} events
  // emitted by the Rust streaming download in src-tauri/src/lib.rs.
  const [downloads, setDownloads] = useState({});
  // Sort order (Matt, 2026-10-29: a share with many files needs more than name order).
  // Remembered per browser; folders keep their place, files inside each folder follow it.
  const [sortBy, setSortBy] = useState(() => { try { return localStorage.getItem('zfb.sort') || 'name'; } catch (_) { return 'name'; } });
  const changeSort = (k) => { setSortBy(k); try { localStorage.setItem('zfb.sort', k); } catch (_) {} };
  // Find narrows the list as you type (2026-11-01, added with the Knowledge Base's).
  const [findText, setFindText] = useState('');
  const sortedFiles = React.useMemo(() => {
    const name = (f) => f.relative_path.replace(/\\/g, '/').split('/').pop().toLowerCase();
    const q = findText.trim().toLowerCase();
    const out = files.filter((f) => !q || name(f).includes(q));
    if (sortBy === 'size') out.sort((a, b) => (b.file_size || 0) - (a.file_size || 0) || name(a).localeCompare(name(b)));
    else if (sortBy === 'newest') out.sort((a, b) => new Date(b.last_modified || 0) - new Date(a.last_modified || 0) || name(a).localeCompare(name(b)));
    else out.sort((a, b) => name(a).localeCompare(name(b)));
    return out;
  }, [files, sortBy, findText]);

  // A ticking "now" so the progress panel re-renders ~every second to update
  // speed/ETA without needing a new event from the backend.
  const [, setTick] = useState(0);
  useEffect(() => {
    if (Object.keys(downloads).length === 0) return undefined;
    const id = setInterval(() => setTick(t => t + 1), 1000);
    return () => clearInterval(id);
  }, [downloads]);

  const loadFiles = useCallback(async () => {
    if (!shareId || !deviceId) return;
    setLoading(true);
    setMessage('');
    try {
      const data = await invoke('list_shared_files', { shareId, deviceId });
      setFiles(data.files || []);
    } catch (err) {
      setMessage('✗ Failed to load files: ' + err);
    } finally {
      setLoading(false);
    }
  }, [shareId, deviceId]);

  useEffect(() => {
    if (isOpen) {
      setFiles([]);
      setExpandedFolders(new Set());
      loadFiles();
    }
  }, [isOpen, loadFiles]);

  // Subscribe to Tauri download events from the streaming ZynkLink download
  // backend (lib.rs::download_to_custom_location / download_to_knowledge_base).
  // Keep listeners alive for the entire modal session so downloads kicked off
  // late in the session are still tracked.
  useEffect(() => {
    if (!isOpen) return undefined;

    const unlisteners = [];

    listen('zynklink:download:start', (event) => {
      const { relative_path, total_bytes } = event.payload || {};
      if (!relative_path) return;
      holdScreen(relative_path, true);
      setDownloads(prev => ({
        ...prev,
        [relative_path]: {
          bytesWritten: 0,
          totalBytes: total_bytes ?? null,
          startedAt: Date.now(),
          status: 'transferring',
        },
      }));
    }).then(fn => unlisteners.push(fn));

    listen('zynklink:download:progress', (event) => {
      const { relative_path, bytes_written, total_bytes } = event.payload || {};
      if (!relative_path) return;
      setDownloads(prev => {
        const existing = prev[relative_path];
        if (!existing) {
          // Progress event arrived before start — synthesize an entry so the
          // user still sees progress.
          return {
            ...prev,
            [relative_path]: {
              bytesWritten: bytes_written ?? 0,
              totalBytes: total_bytes ?? null,
              startedAt: Date.now(),
              status: 'transferring',
            },
          };
        }
        return {
          ...prev,
          [relative_path]: {
            ...existing,
            bytesWritten: bytes_written ?? existing.bytesWritten,
            totalBytes: total_bytes ?? existing.totalBytes,
          },
        };
      });
    }).then(fn => unlisteners.push(fn));

    // "→ KB": the transfer is done but the file is being indexed, which on a phone
    // takes minutes for a big PDF. The row stays open and counts pieces until the
    // complete event, which the backend now sends only after indexing (2026-09-20).
    listen('zynklink:download:indexing', (event) => {
      const { relative_path, done, total } = event.payload || {};
      if (!relative_path) return;
      setDownloads(prev => {
        const existing = prev[relative_path] || { bytesWritten: 0, totalBytes: null, startedAt: Date.now() };
        return {
          ...prev,
          [relative_path]: {
            ...existing,
            bytesWritten: existing.totalBytes ?? existing.bytesWritten,
            status: 'indexing',
            indexDone: done ?? 0,
            indexTotal: total ?? 0,
          },
        };
      });
    }).then(fn => unlisteners.push(fn));

    listen('zynklink:download:complete', (event) => {
      const { relative_path, total_bytes, indexed, index_error } = event.payload || {};
      if (!relative_path) return;
      holdScreen(relative_path, false);
      setDownloads(prev => {
        const existing = prev[relative_path];
        if (!existing) return prev;
        return {
          ...prev,
          [relative_path]: {
            ...existing,
            bytesWritten: total_bytes ?? existing.bytesWritten,
            totalBytes: total_bytes ?? existing.totalBytes,
            status: 'complete',
            indexed: indexed ?? null,
            indexError: index_error || null,
          },
        };
      });
      // Auto-clear the entry 5s after completion so the panel doesn't clutter
      // up after long sessions with many downloads.
      setTimeout(() => {
        setDownloads(prev => {
          if (!prev[relative_path]) return prev;
          const next = { ...prev };
          delete next[relative_path];
          return next;
        });
      }, 5000);
    }).then(fn => unlisteners.push(fn));

    listen('zynklink:download:cancelled', (event) => {
      const { relative_path } = event.payload || {};
      if (!relative_path) return;
      holdScreen(relative_path, false);
      // Remove the row immediately on cancellation — the user already knows
      // they clicked cancel; no need to leave a "cancelled" status hanging
      // around. The error toast from setMessage() already conveys what happened.
      setDownloads(prev => {
        if (!prev[relative_path]) return prev;
        const next = { ...prev };
        delete next[relative_path];
        return next;
      });
    }).then(fn => unlisteners.push(fn));

    return () => {
      unlisteners.forEach(fn => { try { fn(); } catch (e) { /* ignore */ } });
    };
  }, [isOpen]);

  // Trigger backend cancellation for a download in-flight. The backend's
  // streaming loop sees the flag on its next chunk-poll, deletes its .part
  // file, and emits zynklink:download:cancelled (which the listener above
  // uses to clear the row).
  const handleCancelDownload = async (relativePath) => {
    try {
      await invoke('cancel_zynklink_download', { relativePath });
    } catch (err) {
      // Most likely cause: the download finished or failed a moment before we
      // could cancel it. Either way, clean up the UI state optimistically.
      setDownloads(prev => {
        if (!prev[relativePath]) return prev;
        const next = { ...prev };
        delete next[relativePath];
        return next;
      });
    }
  };

  const toggleFolder = (path) => {
    setExpandedFolders(prev => {
      const next = new Set(prev);
      next.has(path) ? next.delete(path) : next.add(path);
      return next;
    });
  };

  // A .gguf on a linked device or in your own share folder becomes a usable model (Matt,
  // 2026-10-23). On a phone the download lands in the share folder first, so the model can
  // be passed on; it is then linked into the models folder. Nothing leaves the share.
  const handleAddModel = async (shareId, relativePath, deviceId) => {
    const filename = relativePath.replace(/\\/g, '/').split('/').pop();
    try {
      let path;
      if (deviceId === localDeviceId) {
        path = await invoke('get_shared_file_path', { shareId, relativePath });
      } else {
        setMessage(`Downloading ${filename}… a large model takes a few minutes`);
        const dest = window.AndroidPaths
          ? `${window.AndroidPaths.getShareDir()}/${filename}`
          : `${await invoke('models_user_dir')}/${filename}`;
        path = await invoke('download_to_custom_location', { shareId, relativePath, deviceId, destinationPath: dest });
        if (window.AndroidPaths) { try { window.AndroidPaths.shareFileWritten?.(path); } catch (_) {} }
      }
      const res = await invoke('add_model_from_file', { path });
      setMessage(res?.how === 'already' ? `✓ Already in your models: ${filename}` : `✓ Added to your models: ${filename}`);
      window.dispatchEvent(new CustomEvent('zynk-models-changed'));
      setTimeout(() => setMessage(''), 5000);
    } catch (err) {
      holdScreen(relativePath, false);
      setMessage(`✗ Failed: ${err}`);
      setTimeout(() => setMessage(''), 6000);
    }
  };

  const handleKB = async (shareId, relativePath, deviceId) => {
    if (!userId) { setMessage('✗ User ID not available'); return; }
    const filename = relativePath.replace(/\\/g, '/').split('/').pop();
    setMessage(`Downloading ${filename} to Knowledge Base…`);
    try {
      await invoke('download_to_knowledge_base', { shareId, relativePath, deviceId, userId });
      setMessage(`✓ In the Knowledge Base and indexed: ${filename}`);
      setTimeout(() => setMessage(''), 5000);
    } catch (err) {
      setMessage(`✗ Failed: ${err}`);
      setTimeout(() => setMessage(''), 5000);
    }
  };

  const handleSave = async (shareId, relativePath, deviceId) => {
    const filename = relativePath.replace(/\\/g, '/').split('/').pop();
    try {
      let selectedPath;
      if (window.AndroidPaths) {
        // Android: save to the app's ZynkbotShare folder (no permissions needed)
        const shareDir = window.AndroidPaths.getShareDir();
        selectedPath = `${shareDir}/${filename}`;
      } else {
        selectedPath = await save({ defaultPath: filename, title: 'Save File' });
      }
      if (!selectedPath) { setMessage('Canceled'); setTimeout(() => setMessage(''), 2000); return; }
      setMessage(`Downloading ${filename}…`);
      const savedPath = await invoke('download_to_custom_location', { shareId, relativePath, deviceId, destinationPath: selectedPath });
      if (window.AndroidPaths) {
        // Refresh any open Files-app view of the Zynkbot location.
        try { window.AndroidPaths.shareFileWritten?.(savedPath); } catch (_) {}
        // The location is app storage, which the photo gallery never indexes; offer a
        // copy in Pictures/Zynkbot for images (Matt, 2026-09-19).
        if (/\.(jpe?g|png|gif|webp|heic|heif|bmp)$/i.test(filename) && window.AndroidPaths.saveToGallery) {
          const wantsGallery = window.confirm(`Also add ${filename} to your photo gallery?`);
          if (wantsGallery) {
            const err = window.AndroidPaths.saveToGallery(savedPath);
            if (err) { setMessage(`✓ Saved, but could not add to the gallery: ${err}`); setTimeout(() => setMessage(''), 8000); return; }
            setMessage(`✓ Saved to ${OWN_FILES}, the Zynkbot folder in your Files app, and to your photo gallery`);
            setTimeout(() => setMessage(''), 8000);
            return;
          }
        }
        setMessage(`✓ Saved to ${OWN_FILES}, the Zynkbot folder in your Files app`);
        setTimeout(() => setMessage(''), 8000);
        return;
      }
      setMessage(`✓ Saved to: ${savedPath}`);
      setTimeout(() => setMessage(''), 8000);
    } catch (err) {
      setMessage(`✗ Failed: ${err}`);
      setTimeout(() => setMessage(''), 5000);
    }
  };

  // Own-share files (Matt, 2026-10-29): the browser could add files and send a model to
  // the models folder, but not remove or move anything.
  const handleRemoveOwn = async (shareId, relativePath, size) => {
    const filename = relativePath.replace(/\\/g, '/').split('/').pop();
    if (!window.confirm(`Remove ${filename}${size > 0 ? ' (' + formatBytes(size) + ')' : ''} from ${OWN_FILES}? This cannot be undone.`)) return;
    try {
      await invoke('remove_shared_file', { shareId, relativePath });
      setFiles(prev => prev.filter(f => f.relative_path !== relativePath));
      setMessage(`✓ Removed ${filename}`);
      setTimeout(() => setMessage(''), 4000);
    } catch (err) {
      setMessage(`✗ ${err}`);
      setTimeout(() => setMessage(''), 6000);
    }
  };
  // Desktop: a save dialog names the destination and Rust moves the file. Android: the
  // system save-as picker (MainActivity.moveFileTo) streams it where the user chooses,
  // the same way the Current Model page moves a model file.
  const handleMoveOwn = async (shareId, relativePath) => {
    const filename = relativePath.replace(/\\/g, '/').split('/').pop();
    try {
      if (window.AndroidPaths?.moveFileTo) {
        const abs = await invoke('get_shared_file_path', { shareId, relativePath });
        await new Promise((resolve, reject) => {
          window.__zmvResolve = resolve; window.__zmvReject = reject;
          if (!window.AndroidPaths.moveFileTo(abs)) { window.__zmvResolve = null; window.__zmvReject = null; reject('file not found'); }
        });
        try { await invoke('scan_shared_directory', { shareId, maxFiles: 1000 }); } catch (_) {}
      } else {
        const dest = await save({ defaultPath: filename, title: 'Move file to' });
        if (!dest) return;
        await invoke('move_shared_file', { shareId, relativePath, destinationPath: dest });
      }
      setFiles(prev => prev.filter(f => f.relative_path !== relativePath));
      setMessage(`✓ Moved ${filename}`);
      setTimeout(() => setMessage(''), 4000);
    } catch (err) {
      if (err !== 'cancelled') { setMessage(`✗ ${err}`); setTimeout(() => setMessage(''), 6000); }
    }
  };

  // "+ Add Files" opens the phone's documents picker, which lists pictures by file name;
  // "+ Add Pictures" opens its photo picker, which shows the pictures themselves (Matt,
  // 2026-12-29: "you have to know the names of the pictures"). Either way the phone copies
  // what was picked into this folder and says how many.
  const handleAddFile = async (pictures = false) => {
    if (!window.AndroidPaths) return;
    try {
      // The phone's picker in multi mode (2026-10-24): resolves with how many were copied.
      const added = await new Promise((resolve, reject) => {
        window.__zfpResolve = resolve;
        window.__zfpReject = reject;
        if (pictures) window.AndroidPaths.pickPicturesIntoShare(); else window.AndroidPaths.pickFile();
      });
      setMessage('Scanning…');
      await invoke('scan_shared_directory', { shareId, maxFiles: 1000 });
      await loadFiles();
      const n = parseInt(added, 10) || 1;
      const what = pictures ? 'picture' : 'file';
      setMessage(n === 1 ? `✓ 1 ${what} added` : `✓ ${n} ${what}s added`);
      setTimeout(() => setMessage(''), 3000);
    } catch (e) {
      if (e !== 'cancelled') { setMessage('✗ ' + e); setTimeout(() => setMessage(''), 4000); }
    }
  };

  // Refresh for own share: rescan filesystem into the manifest, then reload the list.
  // For remote shares, plain loadFiles is enough (the HTTP call fetches whatever the
  // remote device's manifest currently has).
  const handleRefreshOwn = async () => {
    try {
      setMessage('Rescanning…');
      await invoke('scan_shared_directory', { shareId, maxFiles: 1000 });
      await loadFiles();
      setMessage('');
    } catch (e) {
      setMessage('✗ ' + e);
      setTimeout(() => setMessage(''), 4000);
    }
  };

  if (!isOpen) return null;

  const isOwnShare = deviceId === localDeviceId;
  const tree = buildFolderTree(sortedFiles);
  // Several files at once: which are ticked, by their path within the share.
  const startSelecting = (path) => { setSelecting(true); if (path) setSelected((s) => new Set(s).add(path)); };
  const stopSelecting = () => { setSelecting(false); setSelected(new Set()); };
  const tick = (path) => setSelected((s) => { const n = new Set(s); if (n.has(path)) n.delete(path); else n.add(path); return n; });
  const selectAll = () => setSelected(new Set(files.map((f) => f.relative_path)));
  const pickedPaths = () => files.map((f) => f.relative_path).filter((p) => selected.has(p));
  // Save: on the phone every file goes into the Zynkbot folder and the pictures are offered to
  // the gallery once, together; on a computer one folder is chosen for them all.
  const saveSelected = async () => {
    const paths = pickedPaths(); if (paths.length === 0) return;
    setBusy(true);
    try {
      let dir = null;
      if (window.AndroidPaths) dir = window.AndroidPaths.getShareDir();
      else { dir = await open({ directory: true, title: 'Save the files to' }); if (!dir) { setBusy(false); return; } }
      const savedPictures = []; let done = 0;
      for (const rel of paths) {
        const filename = rel.replace(/\\/g, '/').split('/').pop();
        setMessage(`Downloading ${filename} (${done + 1} of ${paths.length})…`);
        try {
          const savedPath = await invoke('download_to_custom_location', { shareId, relativePath: rel, deviceId, destinationPath: `${dir}/${filename}` });
          done++;
          if (window.AndroidPaths) { try { window.AndroidPaths.shareFileWritten?.(savedPath); } catch (_) {} if (/\.(jpe?g|png|gif|webp|heic|heif|bmp)$/i.test(filename)) savedPictures.push(savedPath); }
        } catch (err) { setMessage(`✗ ${filename}: ${err}`); }
      }
      let note = `✓ Saved ${done} of ${paths.length}`;
      if (savedPictures.length > 0 && window.AndroidPaths?.saveToGallery && window.confirm(`Also add ${savedPictures.length} picture${savedPictures.length > 1 ? 's' : ''} to your photo gallery?`)) {
        const failed = savedPictures.map((p) => window.AndroidPaths.saveToGallery(p)).filter(Boolean).length;
        note += failed ? `, ${savedPictures.length - failed} added to the gallery, ${failed} not` : `, ${savedPictures.length} added to the gallery`;
      }
      setMessage(note); setTimeout(() => setMessage(''), 8000);
      stopSelecting();
    } finally { setBusy(false); }
  };
  const kbSelected = async () => {
    const paths = pickedPaths().filter((p) => isKBCompatible(p.split('/').pop())); if (paths.length === 0) return;
    setBusy(true);
    try {
      let done = 0;
      for (const rel of paths) {
        const filename = rel.replace(/\\/g, '/').split('/').pop();
        setMessage(`Downloading ${filename} to the Knowledge Base (${done + 1} of ${paths.length})…`);
        try { await invoke('download_to_knowledge_base', { shareId, relativePath: rel, deviceId, userId }); done++; }
        catch (err) { setMessage(`✗ ${filename}: ${err}`); }
      }
      setMessage(`✓ ${done} of ${paths.length} in the Knowledge Base and indexed`); setTimeout(() => setMessage(''), 6000);
      stopSelecting();
    } finally { setBusy(false); }
  };
  const removeSelected = async () => {
    const paths = pickedPaths(); if (paths.length === 0) return;
    if (!window.confirm(`Remove ${paths.length} file${paths.length > 1 ? 's' : ''} from ${OWN_FILES}? This cannot be undone.`)) return;
    setBusy(true);
    try {
      let done = 0;
      for (const rel of paths) {
        try { await invoke('remove_shared_file', { shareId, relativePath: rel }); done++; setFiles((prev) => prev.filter((f) => f.relative_path !== rel)); }
        catch (err) { setMessage(`✗ ${rel.split('/').pop()}: ${err}`); }
      }
      setMessage(`✓ Removed ${done} of ${paths.length}`); setTimeout(() => setMessage(''), 5000);
      stopSelecting();
    } finally { setBusy(false); }
  };
  const topFolderKeys = Object.keys(tree.children);

  return ReactDOM.createPortal(
    <ControlsPage icon="📁" title={shareName || 'Files'} closeLabel="Close" zIndex={3000} accent="#f1fa8c" onClose={onClose}>
      {/* The shared page shell (ui-redo, 2026-11-18). */}
      {/* The list scrolls inside the card: .zfb-page is a bounded flex column. */}
      <div className="zfb-page">
        <div className="zfb-toolbar">
          {!loading && (
            <span className="zfb-count">{files.length} file{files.length !== 1 ? 's' : ''}</span>
          )}
          {!loading && files.length > 1 && !selecting && (
            <button className="zfb-sort-btn" onClick={() => startSelecting(null)} title="Check several files and act on them together; on a phone, hold a file">Select</button>
          )}
          {window.AndroidPaths && isOwnShare ? (
            <div style={{ display: 'flex', flexDirection: 'column', gap: '4px' }}>
              <button className="zfb-refresh-btn" style={{ width: '100%' }} onClick={() => handleAddFile(false)} title="Pick one file, or long-press the first to pick several">
                + Add Files
              </button>
              {window.AndroidPaths.pickPicturesIntoShare && (
                <button className="zfb-refresh-btn" style={{ width: '100%' }} onClick={() => handleAddFile(true)}>
                  + Add Pictures
                </button>
              )}
              <button className="zfb-refresh-btn" style={{ width: '100%' }} onClick={handleRefreshOwn} disabled={loading}>
                <Icon name="sync" /> Refresh
              </button>
            </div>
          ) : isOwnShare ? (
            <button className="zfb-refresh-btn" onClick={handleRefreshOwn} disabled={loading} title="Refresh">
              <Icon name="sync" /> Refresh
            </button>
          ) : (
            <button className="zfb-refresh-btn" onClick={loadFiles} disabled={loading} title="Refresh">
              <Icon name="sync" /> Refresh
            </button>
          )}
        </div>

        {/* How to pick several, in words on the page: the two buttons above say it only in
            a tooltip, and a phone shows no tooltips (Matt, 2026-12-29: "that instruction
            isn't visible anywhere and no one would know to do that"). */}
        {window.AndroidPaths && !loading && !selecting && (isOwnShare || files.length > 1) && (
          <div className="zfb-hint">
            {isOwnShare && <div>With + Add Files: to pick several, hold down on the first file, then tap the others.</div>}
            {files.length > 1 && <div>To act on several files, tap Select or hold down on a file.</div>}
          </div>
        )}

        <div className="zfb-body">
          {!loading && files.length > 1 && (
            <div className="zfb-sort-row">
              <span>Sort:</span>
              {[['name', 'Name'], ['size', 'Size'], ['newest', 'Newest']].map(([k, label]) => (
                <button key={k} className={`zfb-sort-btn${sortBy === k ? ' active' : ''}`} onClick={() => changeSort(k)}>{label}</button>
              ))}
              <input className="zfb-find" type="text" value={findText} onChange={(e) => setFindText(e.target.value)} placeholder="Find by name…" aria-label="Find a file by name" />
            </div>
          )}
          {loading ? (
            <div className="zfb-loading">
              <div className="zfb-spinner" />
              <p>Loading files…</p>
            </div>
          ) : files.length === 0 ? (
            <div className="zfb-empty">
              <p>No files found in this share.</p>
              <p className="zfb-hint">Try refreshing or check that the remote device is online.</p>
            </div>
          ) : (
            <div className="zfb-tree">
              {/* Root-level files */}
              {tree.files.map((file, idx) => {
                const filename = file.relative_path.replace(/\\/g, '/').split('/').pop();
                return (
                  <FileRow key={idx} file={file} filename={filename} extra="zfb-root-file" selecting={selecting} selected={selected.has(file.relative_path)} onTick={tick} onLongPress={startSelecting}>
                      <div className="zfb-file-actions">
                        {isModelFile(filename) && (
                          <button className="zfb-btn-kb" onClick={() => handleAddModel(shareId, file.relative_path, deviceId)} title="Add to my models: make this model available in the model list">→ Models</button>
                        )}
                        {!isOwnShare && isKBCompatible(filename) && (
                          <button className="zfb-btn-kb" onClick={() => handleKB(shareId, file.relative_path, deviceId)} title="Download to Knowledge Base">→ KB</button>
                        )}
                        {!isOwnShare && (
                          <button className="zfb-btn-save" onClick={() => handleSave(shareId, file.relative_path, deviceId)} title="Save to custom location">Save…</button>
                        )}
                        {isOwnShare && (
                          <>
                            <button className="zfb-btn-save" onClick={() => handleMoveOwn(shareId, file.relative_path)} title="Move this file somewhere else on this device">Move…</button>
                            <button className="zfb-btn-danger" onClick={() => handleRemoveOwn(shareId, file.relative_path, file.file_size)} title="Remove this file from this device's folder">Remove</button>
                          </>
                        )}
                      </div>
                  </FileRow>
                );
              })}
              {/* Top-level folders */}
              {topFolderKeys.map(key => (
                <FolderNode
                  key={key}
                  node={tree.children[key]}
                  name={key}
                  level={0}
                  expandedFolders={expandedFolders}
                  onToggle={toggleFolder}
                  onKB={handleKB}
                  onSave={handleSave}
                  onAddModel={handleAddModel}
                  onRemove={handleRemoveOwn}
                  onMove={handleMoveOwn}
                  shareId={shareId}
                  deviceId={deviceId}
                  isOwnShare={isOwnShare}
                  selecting={selecting}
                  selected={selected}
                  onTick={tick}
                  onLongPress={startSelecting}
                />
              ))}
            </div>
          )}
        </div>

        {selecting && (
          <div className="zfb-select-bar" role="group" aria-label="Selected files">
            <span className="zfb-count">{selected.size} selected</span>
            <button className="zfb-sort-btn" onClick={selectAll} disabled={files.length === 0}>All</button>
            {!isOwnShare && <button className="zfb-btn-save" onClick={saveSelected} disabled={selected.size === 0 || busy}>Save…</button>}
            {!isOwnShare && <button className="zfb-btn-kb" onClick={kbSelected} disabled={selected.size === 0 || busy || ![...selected].some((p) => isKBCompatible(p.split('/').pop()))}>→ KB</button>}
            {isOwnShare && <button className="zfb-btn-danger" onClick={removeSelected} disabled={selected.size === 0 || busy}>Remove</button>}
            <button className="zfb-sort-btn" onClick={stopSelecting}>Done</button>
          </div>
        )}

        {Object.keys(downloads).length > 0 && (
          <div className="zfb-downloads">
            {Object.entries(downloads).map(([relPath, dl]) => {
              const filename = relPath.replace(/\\/g, '/').split('/').pop();
              const elapsedMs = Date.now() - dl.startedAt;
              const elapsedSec = Math.max(elapsedMs / 1000, 0.001);
              const speedBps = dl.bytesWritten / elapsedSec;
              const haveTotal = dl.totalBytes && dl.totalBytes > 0;
              const pct = haveTotal
                ? Math.min(100, (dl.bytesWritten / dl.totalBytes) * 100)
                : null;
              const remaining = haveTotal ? Math.max(0, dl.totalBytes - dl.bytesWritten) : null;
              const etaSec = (haveTotal && speedBps > 0) ? remaining / speedBps : null;

              if (dl.status === 'complete') {
                const tail = dl.indexed === true ? 'indexed, ready to ask about'
                  : dl.indexed === false ? `saved, but not indexed: ${dl.indexError || 'unknown error'}`
                  : 'finished';
                return (
                  <div key={relPath} className="zfb-download-row zfb-download-complete">
                    <div className="zfb-download-name">{dl.indexed === false ? '⚠' : '✓'} {filename}</div>
                    <div className="zfb-download-meta">
                      {formatBytes(dl.bytesWritten)} · {tail}
                    </div>
                  </div>
                );
              }

              if (dl.status === 'indexing') {
                const idxPct = dl.indexTotal > 0 ? Math.min(100, (dl.indexDone / dl.indexTotal) * 100) : null;
                return (
                  <div key={relPath} className="zfb-download-row">
                    <div className="zfb-download-header">
                      <div className="zfb-download-name"><Icon name="settings" /> {filename}</div>
                    </div>
                    <div className="zfb-download-bar-wrapper">
                      <div
                        className={`zfb-download-bar ${idxPct === null ? 'zfb-download-bar-indeterminate' : ''}`}
                        style={idxPct !== null ? { width: `${idxPct}%` } : undefined}
                      />
                    </div>
                    <div className="zfb-download-meta">
                      {dl.indexTotal > 0
                        ? `Indexing ${dl.indexDone} / ${dl.indexTotal} chunks`
                        : 'Reading the file for indexing'}
                      {' · replies may be slow until this finishes'}
                    </div>
                  </div>
                );
              }

              return (
                <div key={relPath} className="zfb-download-row">
                  <div className="zfb-download-header">
                    <div className="zfb-download-name">⬇ {filename}</div>
                    <button
                      className="zfb-download-cancel"
                      onClick={() => handleCancelDownload(relPath)}
                      title="Cancel this download"
                    >
                      <Icon name="close" /> Cancel
                    </button>
                  </div>
                  <div className="zfb-download-bar-wrapper">
                    <div
                      className={`zfb-download-bar ${pct === null ? 'zfb-download-bar-indeterminate' : ''}`}
                      style={pct !== null ? { width: `${pct}%` } : undefined}
                    />
                  </div>
                  <div className="zfb-download-meta">
                    {haveTotal
                      ? `${formatBytes(dl.bytesWritten)} / ${formatBytes(dl.totalBytes)} (${pct.toFixed(1)}%)`
                      : formatBytes(dl.bytesWritten)
                    }
                    {' · '}
                    {formatRate(speedBps)}
                    {etaSec !== null && ` · ${formatDuration(etaSec)} left`}
                  </div>
                </div>
              );
            })}
          </div>
        )}

        {message && (
          <div className={`zfb-message ${message.startsWith('✓') ? 'zfb-success' : 'zfb-error'}`}>
            {message}
          </div>
        )}
      </div>
    </ControlsPage>,
    document.body
  );
}
