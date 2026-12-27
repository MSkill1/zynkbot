import React, { useState, useEffect, useRef } from 'react';
import Icon from './Icon';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import '../styles/KnowledgeBaseManager.css';
import { confirmDialog } from '../utils/confirmDialog';

export default function KnowledgeBaseManager({ isOpen, onClose, userId, embedded = false }) {
  const [documents, setDocuments] = useState([]);
  const [availableFiles, setAvailableFiles] = useState([]);
  const [isLoading, setIsLoading] = useState(false);
  const [isScanning, setIsScanning] = useState(false);
  const [isIndexing, setIsIndexing] = useState(false);
  const [indexingFile, setIndexingFile] = useState('');
  const [indexingProgress, setIndexingProgress] = useState(null);
  const [kbFolderPath, setKbFolderPath] = useState('');
  const [expandedFolders, setExpandedFolders] = useState(new Set(['_root']));
  // Sort and Find for both lists (Matt, 2026-11-01: dozens of documents need more than
  // name order), the same controls as the ZynkLink file browser. The sort is remembered.
  const [sortBy, setSortBy] = useState(() => { try { return localStorage.getItem('kb.sort') || 'name'; } catch (_) { return 'name'; } });
  const changeSort = (k) => { setSortBy(k); try { localStorage.setItem('kb.sort', k); } catch (_) {} };
  const [findText, setFindText] = useState('');
  const fileExt = (n) => ((n || '').match(/\.([a-z0-9]+)$/i)?.[1] || '').toUpperCase();
  const sortAndFind = (list, nameOf, sizeOf, dateOf) => {
    const q = findText.trim().toLowerCase();
    const out = list.filter((x) => !q || nameOf(x).toLowerCase().includes(q));
    const byName = (a, b) => nameOf(a).toLowerCase().localeCompare(nameOf(b).toLowerCase());
    if (sortBy === 'size') out.sort((a, b) => (sizeOf(b) || 0) - (sizeOf(a) || 0) || byName(a, b));
    else if (sortBy === 'newest') out.sort((a, b) => new Date(dateOf(b) || 0) - new Date(dateOf(a) || 0) || byName(a, b));
    else out.sort(byName);
    return out;
  };
  const shownDocuments = sortAndFind(documents, (d) => d.file_name, (d) => d.file_size, (d) => d.indexed_at);
  const shownFiles = sortAndFind(availableFiles, (f) => f.name, (f) => f.size, (f) => f.modified);

  // Build folder tree structure from flat document list
  const buildFolderTree = (docs) => {
    const tree = {};

    docs.forEach(doc => {
      // Strip KB folder prefix from absolute paths to show relative paths
      // e.g., /home/matt/.config/Zynkbot/KB/[uuid]/example.txt -> example.txt
      // Keep relative paths unchanged (e.g., snap_ins/therapist/john_doe/file.txt)
      let relativePath = doc.file_path;
      if (kbFolderPath && doc.file_path.startsWith(kbFolderPath)) {
        relativePath = doc.file_path.substring(kbFolderPath.length);
        // Remove leading slash if present
        if (relativePath.startsWith('/')) {
          relativePath = relativePath.substring(1);
        }
      }

      const pathParts = relativePath.split('/');
      const folderPath = pathParts.slice(0, -1);

      if (folderPath.length === 0) {
        // Root level file
        if (!tree._root) {
          tree._root = { type: 'folder', name: 'Documents', path: '_root', children: {}, files: [] };
        }
        tree._root.files.push(doc);
      } else {
        // Navigate/create folder structure
        let current = tree;
        let currentPath = '';

        folderPath.forEach((folder, index) => {
          currentPath = currentPath ? `${currentPath}/${folder}` : folder;

          if (!current[folder]) {
            current[folder] = {
              type: 'folder',
              name: folder,
              path: currentPath,
              children: {},
              files: []
            };
          }

          // For last folder, add the file
          if (index === folderPath.length - 1) {
            current[folder].files.push(doc);
          }

          current = current[folder].children;
        });
      }
    });

    return tree;
  };

  const toggleFolder = (folderPath) => {
    setExpandedFolders(prev => {
      const newSet = new Set(prev);
      if (newSet.has(folderPath)) {
        newSet.delete(folderPath);
      } else {
        newSet.add(folderPath);
      }
      return newSet;
    });
  };

  useEffect(() => {
    if (isOpen || embedded) {
      loadData();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isOpen, embedded, userId]);

  useEffect(() => {
    let unlisten;
    listen('kb:indexing_progress', (event) => {
      const { current, total } = event.payload;
      setIndexingProgress({ current, total });
    }).then(fn => { unlisten = fn; });
    return () => { if (unlisten) unlisten(); };
  }, []);

  // A file sent here from a linked device ("→ KB" in the file browser) is indexed in
  // the background after the transfer, minutes for a big one. Until it is done it
  // sat under Available Files as if nothing were happening (Matt, 2026-09-20). Show
  // it as indexing, with the count, from the download's own progress events.
  const [remoteIndexing, setRemoteIndexing] = useState({}); // file name -> { done, total }
  // The listeners below are registered once, so they must not capture this render's
  // loadData (it closes over userId). They call the latest one through this ref.
  const loadDataRef = useRef(null);
  useEffect(() => {
    const offs = [];
    listen('zynklink:download:indexing', (event) => {
      const { relative_path, done, total } = event.payload || {};
      if (!relative_path) return;
      const name = relative_path.replace(/\\/g, '/').split('/').pop();
      setRemoteIndexing(prev => ({ ...prev, [name]: { done: done ?? 0, total: total ?? 0 } }));
    }).then(fn => offs.push(fn));
    listen('zynklink:download:complete', (event) => {
      const { relative_path } = event.payload || {};
      if (!relative_path) return;
      const name = relative_path.replace(/\\/g, '/').split('/').pop();
      setRemoteIndexing(prev => { const next = { ...prev }; delete next[name]; return next; });
      Promise.resolve(loadDataRef.current?.()).catch(() => {});
    }).then(fn => offs.push(fn));
    return () => { offs.forEach(fn => fn()); };
  }, []);

  const loadData = async () => {
    setIsLoading(true);
    try {
      // Get KB folder path
      const path = await invoke('get_kb_folder_path', { userId });
      setKbFolderPath(path);

      // Load indexed documents
      const freshDocs = await loadIndexedDocuments();

      // Scan for available files (pass fresh docs to avoid stale state)
      await scanKBFolder(path, freshDocs);
    } catch (error) {
      console.error('[KB Manager] Error loading data:', error);
      alert(`Error loading data: ${error}`);
    } finally {
      setIsLoading(false);
    }
  };

  // Keep the ref pointing at this render's loadData (see loadDataRef above).
  useEffect(() => { loadDataRef.current = loadData; });

  const loadIndexedDocuments = async () => {
    try {
      const docs = await invoke('list_kb_documents', { userId });
      setDocuments(docs);
      console.log('[KB Manager] Loaded', docs.length, 'indexed documents');
      return docs; // Return fresh docs for immediate use
    } catch (error) {
      console.error('[KB Manager] Error loading documents:', error);
      throw error;
    }
  };

  // Android: there is no way for the user to drop files into the app-private KB
  // folder, and Google Play does not allow the "all files access" permission that
  // a shared-folder scan would need. So files come in through the system document
  // picker and are copied into the KB folder by the Kotlin bridge, then rescanned.
  const [isImporting, setIsImporting] = useState(false);
  const importOnAndroid = async () => {
    if (!window.AndroidPaths?.pickDocuments || !window.AndroidPaths?.copyToKnowledgeBase) return;
    setIsImporting(true);
    try {
      const uris = await new Promise((resolve, reject) => {
        window.__pickFilesResolve = resolve;
        window.__pickFilesReject = reject;
        window.AndroidPaths.pickDocuments();
      });
      let copied = 0;
      const failed = [];
      for (const uri of uris || []) {
        const dest = window.AndroidPaths.copyToKnowledgeBase(uri, userId);
        if (dest) copied += 1;
        else failed.push(window.AndroidPaths.getFileName?.(uri) || uri);
      }
      console.log('[KB Manager] Imported', copied, 'file(s) via the document picker');
      if (failed.length) alert(`Could not import: ${failed.join(', ')}`);
      if (copied) await loadData();
    } catch (e) {
      if (e !== 'cancelled') alert(`Import failed: ${e}`);
    } finally {
      setIsImporting(false);
    }
  };

  const scanKBFolder = async (folderPath, indexedDocs = null) => {
    setIsScanning(true);
    try {
      const files = await invoke('scan_knowledge_base', { directory: folderPath });

      // Filter out already indexed files (use passed docs or state)
      const docsToUse = indexedDocs !== null ? indexedDocs : documents;
      const indexedPaths = new Set(docsToUse.map(doc => doc.file_path));
      const unindexed = files.filter(file => !indexedPaths.has(file.path));

      setAvailableFiles(unindexed);
      console.log('[KB Manager] Found', unindexed.length, 'unindexed files');
    } catch (error) {
      console.error('[KB Manager] Error scanning folder:', error);
    } finally {
      setIsScanning(false);
    }
  };

  const handleIndexFile = async (filePath, fileName) => {
    setIsIndexing(true);
    setIndexingFile(fileName);
    setIndexingProgress(null);

    try {
      console.log('[KB Manager] Indexing:', fileName);

      await invoke('index_kb_document', {
        userId,
        filePath
      });

      // Refresh lists
      const freshDocs = await loadIndexedDocuments();
      await scanKBFolder(kbFolderPath, freshDocs);

      alert(`Successfully indexed: ${fileName}`);
    } catch (error) {
      console.error('[KB Manager] Error indexing file:', error);
      alert(`Failed to index ${fileName}: ${error}`);
    } finally {
      setIsIndexing(false);
      setIndexingFile('');
      setIndexingProgress(null);
    }
  };

  const handleIndexAll = async () => {
    if (availableFiles.length === 0) {
      alert('No files to index');
      return;
    }

    const confirmed = await confirmDialog(
      `Index all ${availableFiles.length} files?\n\n` +
      `⏱️ Embedding runs on CPU without GPU acceleration.\n` +
      `Large files (100KB+) can take 5–15 minutes each to embed.\n` +
      `Multiple large files may take 30+ minutes total.\n\n` +
      `Do not close the app while indexing is in progress.`
    );

    if (!confirmed) return;

    setIsIndexing(true);

    let successCount = 0;
    let errorCount = 0;

    for (let i = 0; i < availableFiles.length; i++) {
      const file = availableFiles[i];
      setIndexingFile(file.name);
      setIndexingProgress({ current: i + 1, total: availableFiles.length });

      try {
        await invoke('index_kb_document', {
          userId,
          filePath: file.path
        });
        successCount++;
      } catch (error) {
        console.error(`[KB Manager] Error indexing ${file.name}:`, error);
        errorCount++;
      }
    }

    // Refresh lists
    const freshDocs = await loadIndexedDocuments();
    await scanKBFolder(kbFolderPath, freshDocs);

    setIsIndexing(false);
    setIndexingFile('');
    setIndexingProgress(null);

    alert(
      `Indexing complete!\n\n` +
      `Success: ${successCount}\n` +
      `Errors: ${errorCount}`
    );
  };

  const handleRemoveDocument = async (doc) => {
    const confirmed = await confirmDialog(
      `Remove "${doc.file_name}" from index?\n\n` +
      `This will delete all ${doc.chunk_count} chunks.\n` +
      `The file itself will not be deleted.`
    );

    if (!confirmed) return;

    try {
      await invoke('remove_kb_document', {
        userId,
        filePath: doc.file_path
      });

      // Refresh lists
      const freshDocs = await loadIndexedDocuments();
      await scanKBFolder(kbFolderPath, freshDocs);

      console.log('[KB Manager] Removed:', doc.file_name);
    } catch (error) {
      console.error('[KB Manager] Error removing document:', error);
      alert(`Failed to remove document: ${error}`);
    }
  };

  // Delete the file itself, not just its index (2026-09-20).
  const handleDeleteFile = async (filePath, fileName) => {
    // confirmDialog, not window.confirm: on Windows a synchronous confirm returns true before
    // the user has answered (KI-047), so this deleted the file first and only then showed the
    // dialog, and Cancel could not stop it.
    const confirmed = await confirmDialog(
      `Delete "${fileName}" from the Knowledge Base?\n\n` +
      `This removes it from the index and deletes the copy in the Knowledge Base folder. ` +
      `A copy in Files from this device or anywhere else is not touched.`
    );
    if (!confirmed) return;
    try {
      await invoke('delete_kb_file', { userId, filePath });
      const freshDocs = await loadIndexedDocuments();
      await scanKBFolder(kbFolderPath, freshDocs);
      console.log('[KB Manager] Deleted file:', fileName);
    } catch (error) {
      console.error('[KB Manager] Error deleting file:', error);
      alert(`Failed to delete the file: ${error}`);
    }
  };

  const handleReindexDocument = async (doc) => {
    const confirmed = await confirmDialog(
      `Re-index "${doc.file_name}"?\n\n` +
      `This will regenerate all embeddings for this document.`
    );

    if (!confirmed) return;

    await handleIndexFile(doc.file_path, doc.file_name);
  };

  // Render folder tree recursively
  const renderFolderTree = (treeNode, level = 0) => {
    if (!treeNode) return null;

    const isExpanded = expandedFolders.has(treeNode.path);
    const hasChildren = Object.keys(treeNode.children || {}).length > 0;
    const hasFiles = (treeNode.files || []).length > 0;

    return (
      <div key={treeNode.path} style={{ marginLeft: level > 0 ? '20px' : '0' }}>
        {/* Folder Header */}
        {treeNode.name && (
          <div
            onClick={() => toggleFolder(treeNode.path)}
            style={{
              display: 'flex',
              alignItems: 'center',
              padding: '8px 12px',
              cursor: 'pointer',
              background: '#44475a',
              borderRadius: '6px',
              marginBottom: '8px',
              fontWeight: 'bold',
              color: treeNode.name === 'snap_ins' ? '#ff79c6' : '#8be9fd'
            }}
          >
            <span style={{ marginRight: '8px' }}>
              {hasChildren || hasFiles ? (isExpanded ? '📂' : '📁') : '📄'}
            </span>
            <span>{treeNode.name}</span>
            <span style={{ marginLeft: '8px', fontSize: '0.9rem' }}>
              {(hasChildren || hasFiles) && (isExpanded ? '▼' : '▶')}
            </span>
          </div>
        )}

        {/* Folder Contents (when expanded) */}
        {isExpanded && (
          <div>
            {/* Child Folders */}
            {Object.values(treeNode.children || {}).map(child =>
              renderFolderTree(child, level + 1)
            )}

            {/* Files in this folder */}
            {(treeNode.files || []).map((doc) => (
              <div key={doc.id} className="kb-document-item" style={{ marginBottom: '8px' }}>
                <div className="kb-doc-main">
                  <div className="kb-doc-icon"><Icon name="file" /></div>
                  <div className="kb-doc-info">
                    <div className="kb-doc-name">{doc.file_name}</div>
                    <div className="kb-doc-meta">
                      {fileExt(doc.file_name) && <><span>{fileExt(doc.file_name)}</span><span className="kb-separator">•</span></>}
                      <span>{formatFileSize(doc.file_size)}</span>
                      <span className="kb-separator">•</span>
                      <span>{doc.chunk_count} chunks</span>
                      <span className="kb-separator">•</span>
                      <span>{formatDate(doc.indexed_at)}</span>
                    </div>
                    {doc.status !== 'indexed' && (
                      <div className={`kb-doc-status status-${doc.status}`}>
                        {doc.status}
                      </div>
                    )}
                  </div>
                </div>
                <div className="kb-doc-actions">
                  <button
                    onClick={() => handleReindexDocument(doc)}
                    className="kb-action-btn kb-reindex-btn"
                    title="Re-index document"
                  >
                    🔄
                  </button>
                  <button
                    onClick={() => handleRemoveDocument(doc)}
                    className="kb-action-btn kb-delete-btn"
                    title="Remove from index (keep the file)"
                  >
                    🗑️
                  </button>
                  <button
                    onClick={() => handleDeleteFile(doc.file_path, doc.file_name)}
                    className="kb-action-btn kb-delete-btn"
                    title="Delete the file from the Knowledge Base"
                  >
                    <Icon name="close" /> Delete
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    );
  };

  const formatFileSize = (bytes) => {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  };

  const formatDate = (dateString) => {
    const date = new Date(dateString);
    return date.toLocaleDateString() + ' ' + date.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  };

  if (!isOpen && !embedded) return null;

  // Embedded (ui-redo, 2026-10-25): the manager is the Knowledge Base page itself,
  // so no overlay, heading or close button; the page's shell provides those.
  return (
    <div className={embedded ? 'kb-manager-embedded' : 'kb-manager-overlay'} onClick={embedded ? undefined : onClose}>
      <div className={embedded ? 'kb-manager-embedded-body' : 'kb-manager-modal'} onClick={(e) => e.stopPropagation()}>
        {!embedded && (
        <div className="kb-manager-header">
          <h2>Knowledge Base Document Manager</h2>
        </div>
        )}

        {/* Loading State */}
        {isLoading ? (
          <div className="kb-loading">
            <div className="loading-spinner"></div>
            <p>Loading documents...</p>
          </div>
        ) : (
          <>
            {/* Indexing Progress */}
            {isIndexing && (
              <div className="kb-indexing-progress" style={{ flexShrink: 0 }}>
                <div className="progress-header">
                  <span>Indexing: {indexingFile}</span>
                  {indexingProgress
                    ? <span>{indexingProgress.current} / {indexingProgress.total} chunks</span>
                    : <span>Preparing…</span>
                  }
                </div>
                <div className="progress-bar">
                  <div
                    className="progress-fill"
                    style={{
                      width: indexingProgress && indexingProgress.total > 0
                        ? `${(indexingProgress.current / indexingProgress.total) * 100}%`
                        : '0%'
                    }}
                  ></div>
                </div>
                <div className="progress-note">
                  <Icon name="timer" /> Embedding runs on CPU — large files (100KB+) can take 5–15 minutes each. Do not close the app.
                </div>
              </div>
            )}

            {documents.length + availableFiles.length > 1 && (
              <div className="kb-sort-row">
                <span>Sort:</span>
                {[['name', 'Name'], ['size', 'Size'], ['newest', 'Newest']].map(([k, label]) => (
                  <button key={k} className={`kb-sort-btn${sortBy === k ? ' active' : ''}`} onClick={() => changeSort(k)}>{label}</button>
                ))}
                <input className="kb-find" type="text" value={findText} onChange={(e) => setFindText(e.target.value)} placeholder="Find by name…" aria-label="Find a document by name" />
              </div>
            )}

            {/* Sections body — flex so both sections share available height */}
            <div className="kb-body">

            {/* Indexed Documents Section */}
            <div className="kb-section">
              <div className="kb-section-header">
                <h3>Indexed Documents ({findText ? `${shownDocuments.length} of ${documents.length}` : documents.length})</h3>
              </div>
              <p className="kb-hint" style={{ margin: '0 0 10px' }}>Zynkbot's own user guides are indexed too, and are read whenever you ask about Zynkbot itself.</p>

              {documents.length === 0 ? (
                <div className="kb-empty-state">
                  <p>No documents indexed yet.</p>
                  <p className="kb-hint">
                    {window.AndroidPaths
                      ? 'Pick documents on this phone to add them, then index them.'
                      : 'Add files to your KB folder and index them below.'}
                  </p>
                  {/* The same button as in the Available Files header, repeated here
                      because this empty state is what a new user sees first — the
                      header copy sat below the fold on a phone and went unfound
                      (2026-09-11). On Android the system picker is the only way in
                      (KI-015), so this is the button. */}
                  {window.AndroidPaths?.copyToKnowledgeBase && (
                    <button
                      onClick={importOnAndroid}
                      disabled={isScanning || isIndexing || isImporting}
                      className="kb-scan-button"
                      style={{ marginTop: '10px' }}
                      title="Pick documents on this phone to add to your knowledge base"
                    >
                      {isImporting ? 'Importing…' : '📂 Add files'}
                    </button>
                  )}
                </div>
              ) : (
                <div className="kb-document-list">
                  {shownDocuments.length === 0 && <p className="kb-hint">No indexed document matches "{findText}".</p>}
                  {Object.values(buildFolderTree(shownDocuments)).map(folder =>
                    renderFolderTree(folder)
                  )}
                </div>
              )}
            </div>

            {/* Available Files Section */}
            <div className="kb-section">
              <div className="kb-section-header">
                <h3>Available Files ({findText ? `${shownFiles.length} of ${availableFiles.length}` : availableFiles.length})</h3>
                <div className="kb-section-actions">
                  {window.AndroidPaths?.copyToKnowledgeBase && (
                    <button
                      onClick={importOnAndroid}
                      disabled={isScanning || isIndexing || isImporting}
                      className="kb-scan-button"
                      title="Pick documents on this phone to add to your knowledge base"
                    >
                      {isImporting ? 'Importing…' : '📂 Add files'}
                    </button>
                  )}
                  <button
                    onClick={loadData}
                    disabled={isScanning || isIndexing}
                    className="kb-scan-button"
                  >
                    {isScanning ? 'Scanning...' : '🔄 Refresh'}
                  </button>
                  {availableFiles.length > 0 && (
                    <button
                      onClick={handleIndexAll}
                      disabled={isIndexing}
                      className="kb-index-all-button"
                    >
                      Index All ({availableFiles.length})
                    </button>
                  )}
                </div>
              </div>

              {availableFiles.length === 0 ? (
                <div className="kb-empty-state">
                  <p>{isScanning ? 'Scanning...' : 'No new files found.'}</p>
                  <p className="kb-hint">
                    {isScanning ? 'Please wait...' : 'All files in the KB folder are already indexed.'}
                  </p>
                </div>
              ) : (
                <div className="kb-file-list">
                  {shownFiles.length === 0 && <p className="kb-hint">No file matches "{findText}".</p>}
                  {shownFiles.map((file, index) => (
                    <div key={index} className="kb-file-item">
                      <div className="kb-file-main">
                        <div className="kb-file-icon"><Icon name="file" /></div>
                        <div className="kb-file-info">
                          <div className="kb-file-name">{file.name}</div>
                          <div className="kb-file-meta">
                            {fileExt(file.name) && <><span>{fileExt(file.name)}</span><span className="kb-separator">•</span></>}
                            <span>{formatFileSize(file.size)}</span>
                          </div>
                        </div>
                      </div>
                      <div className="kb-doc-actions" style={{ display: 'flex', alignItems: 'center', gap: '6px', flexShrink: 0 }}>
                      {remoteIndexing[file.name] ? (
                        <div className="kb-file-meta" style={{ minWidth: '160px' }}>
                          <div><Icon name="settings" /> Indexing{remoteIndexing[file.name].total > 0 ? ` ${remoteIndexing[file.name].done} / ${remoteIndexing[file.name].total} chunks` : '…'}</div>
                          <div style={{ height: '4px', background: '#44475a', borderRadius: '2px', marginTop: '4px' }}>
                            <div style={{ height: '4px', background: '#50fa7b', borderRadius: '2px', width: `${remoteIndexing[file.name].total > 0 ? Math.min(100, remoteIndexing[file.name].done / remoteIndexing[file.name].total * 100) : 5}%` }} />
                          </div>
                        </div>
                      ) : (
                      <button
                        onClick={() => handleIndexFile(file.path, file.name)}
                        disabled={isIndexing}
                        className="kb-index-button"
                      >
                        Index
                      </button>
                      )}
                      <button
                        onClick={() => handleDeleteFile(file.path, file.name)}
                        disabled={isIndexing}
                        className="kb-action-btn kb-delete-btn"
                        title="Delete the file from the Knowledge Base"
                      >
                        <Icon name="close" /> Delete
                      </button>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>

            </div> {/* end kb-body */}

            {/* Footer Info */}
            <div className="kb-footer-info">
              <p className="kb-folder-path">
                <strong>KB Folder:</strong> {kbFolderPath}
              </p>
              <p className="kb-help-text">
                Place documents in the KB folder and click "Index" to make them searchable.
                Supported formats: TXT, MD, JSON, PDF, Word, and code files.
              </p>
            </div>
          </>
        )}
      </div>

      {/* Floating close button - bottom right, like settings panel */}
      {!embedded && (
      <button
        onClick={onClose}
        style={{
          position: 'fixed', bottom: '20px', right: '20px',
          width: '56px', height: '56px', borderRadius: '50%',
          background: '#44475a', color: '#f8f8f2', border: 'none',
          fontSize: '1.5rem', cursor: 'pointer',
          boxShadow: '0 4px 12px rgba(0,0,0,0.4)',
          zIndex: 1010, display: 'flex', alignItems: 'center', justifyContent: 'center'
        }}
      ><Icon name="close" /></button>
      )}
    </div>
  );
}
