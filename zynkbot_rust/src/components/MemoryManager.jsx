import React, { useState, useEffect, useCallback, forwardRef, useImperativeHandle } from "react";
import Icon from './Icon';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import MemoryManagerModal from "./MemoryManagerModal";
import "../styles/MemoryManager.css";

const MemoryManager = forwardRef(({ user_id, apiBaseUrl, containmentMode, onOpenConversation, onOpenChange }, ref) => {
  const isHipaaMode = containmentMode === 'hipaa';
  const [showModal, setShowModal] = useState(false);
  // The page hides its floating ⚙️ while the window is open (2026-11-12: the ⚙️ and
  // the ✕ sat over the Storage panel's last row on the phone).
  useEffect(() => { onOpenChange?.(showModal); }, [showModal, onOpenChange]);
  const [memories, setMemories] = useState([]);
  const [isLoading, setIsLoading] = useState(true);
  const [isExpanded, setIsExpanded] = useState(false);
  const [pendingCount, setPendingCount] = useState(0);

  const fetchMemories = useCallback(async () => {
    setIsLoading(true);
    try {
      console.log('[MemoryManager] Fetching memories for user_id:', user_id);

      // Use Rust backend via Tauri invoke
      const result = await invoke('list_memories', {
        userId: user_id,
        sessionId: null,
        namespace: null  // Get all namespaces
      });

      console.log('[MemoryManager] Raw result from Tauri:', result);
      console.log('[MemoryManager] Result length:', result?.length);

      // Which of these were stored with "Remember: ..." (marked at write time since 2026-09-09)
      let requestedIds = new Set();
      try {
        requestedIds = new Set(await invoke('list_requested_memory_ids', { userId: user_id }));
      } catch (e) { console.warn('[MemoryManager] requested-ids lookup failed:', e); }

      const userMemories = (result || [])
        .filter(mem => (mem.user_id || '').toLowerCase() !== 'system')
        .map(mem => ({ ...mem, requested: requestedIds.has(mem.id) }))
        .sort((a, b) => new Date(b.created_at) - new Date(a.created_at));

      console.log('[MemoryManager] Filtered user memories:', userMemories.length);
      console.log('[MemoryManager] First memory:', userMemories[0]);

      setMemories(userMemories);
    } catch (error) {
      console.error("[MemoryManager] Failed to fetch memories:", error);
    } finally {
      setIsLoading(false);
    }
  }, [user_id]);

  useEffect(() => {
    fetchMemories();
  }, [fetchMemories]);

  // Re-fetch whenever a peer pushes new memories to this device
  useEffect(() => {
    let unlisten;
    listen('zynksync-memories-updated', () => {
      fetchMemories();
    }).then(fn => { unlisten = fn; });
    return () => { if (unlisten) unlisten(); };
  }, [fetchMemories]);

  // Show spinner placeholder while background memory processing is running
  useEffect(() => {
    let unlistenStart, unlistenComplete;
    listen('memory-processing-started', () => {
      setPendingCount(n => n + 1);
    }).then(fn => { unlistenStart = fn; });
    listen('memory-processing-complete', (e) => {
      setPendingCount(n => Math.max(0, n - 1));
      if (e.payload?.status === 'stored') fetchMemories();
    }).then(fn => { unlistenComplete = fn; });
    return () => {
      if (unlistenStart) unlistenStart();
      if (unlistenComplete) unlistenComplete();
    };
  }, [fetchMemories]);

  // Expose imperative methods to parent component via ref
  // Counts the times the app said the memories changed, so that the Memory Manager's
  // own window loads its list again when it is open (2026-12-26).
  const [reloadKey, setReloadKey] = useState(0);
  useImperativeHandle(ref, () => ({
    refresh: () => { fetchMemories(); setReloadKey(k => k + 1); },
    open: () => setShowModal(true),
    close: () => setShowModal(false),
  }));

  // Only the first load shows the placeholder. Every background store refreshes this
  // list, and returning the placeholder here unmounted the Memory Manager window too:
  // it reopened at the top with a flash each time a memory landed (Matt, 2026-10-24).
  if (isLoading && memories.length === 0) {
    return (
      <div className="memory-manager">
        <h3>Recent Memories</h3>
        <div className="loading-state">Loading...</div>
      </div>
    );
  }

  return (
    <>
      <div className="memory-manager">
        <div style={{
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          marginBottom: '12px',
          cursor: 'pointer',
          padding: '8px',
          background: 'rgba(139, 233, 253, 0.05)',
          borderRadius: '6px',
          border: '1px solid rgba(139, 233, 253, 0.2)'
        }}
        onClick={() => setIsExpanded(!isExpanded)}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: '10px' }}>
            <span style={{ fontSize: '1.2rem', transition: 'transform 0.2s', transform: isExpanded ? 'rotate(90deg)' : 'rotate(0deg)' }}>
              ▶
            </span>
            <h3 style={{ margin: 0 }}>Recent Memories {!isExpanded && `(${memories.length}${pendingCount > 0 ? ` +${pendingCount}` : ''})`}</h3>
          </div>
          <div style={{ display: 'flex', gap: '8px' }}>
            {/* The Memory Manager opens in every mode (Matt, 2026-12-21: it stays open in
                HIPAA mode). Until then this button was grayed in HIPAA mode, with "Memory
                storage is disabled in HIPAA mode", while the Memory Manager line in System
                Controls opened the same window; a phone has only that line. */}
            <button
              onClick={(e) => {
                e.stopPropagation();
                setShowModal(true);
              }}
              title="Open Memory Manager"
              style={{
                padding: '6px 12px',
                borderRadius: '4px',
                border: 'none',
                background: '#bd93f9',
                color: '#fff',
                cursor: 'pointer',
                fontSize: '0.85rem',
                fontWeight: 'bold'
              }}
            >
              <Icon name="memory" /> Memory Manager
            </button>
          </div>
        </div>

      {isExpanded && (
        <>
          {isHipaaMode ? (
            <div style={{
              fontSize: '0.85rem',
              color: '#6272a4',
              padding: '12px',
              background: 'rgba(98, 114, 164, 0.1)',
              borderRadius: '6px',
              border: '1px solid rgba(98, 114, 164, 0.3)',
              textAlign: 'center'
            }}>
              <Icon name="lock" /> Personal memory storage is disabled in HIPAA mode
            </div>
          ) : (
          <>
          {memories.length === 0 ? (
            <div className="empty-state">
              <p>No memories yet. Start a conversation and Zynkbot will remember important details.</p>
            </div>
          ) : (
            <div className="memory-list" style={{ maxHeight: '400px', overflowY: 'auto' }}>
              {pendingCount > 0 && Array.from({ length: pendingCount }).map((_, i) => (
                <div key={`pending-${i}`} style={{
                  background: 'rgba(139, 233, 253, 0.04)',
                  padding: '12px',
                  borderRadius: '6px',
                  marginBottom: '10px',
                  border: '1px dashed rgba(139, 233, 253, 0.25)',
                  display: 'flex',
                  alignItems: 'center',
                  gap: '10px',
                  animation: 'zynk-pulse 1.4s ease-in-out infinite'
                }}>
                  <span style={{
                    display: 'inline-block',
                    width: '13px',
                    height: '13px',
                    border: '2px solid rgba(139,233,253,0.2)',
                    borderTopColor: '#8be9fd',
                    borderRadius: '50%',
                    animation: 'zynk-spin 0.7s linear infinite',
                    flexShrink: 0
                  }} />
                  <span style={{ color: '#6272a4', fontSize: '0.85rem' }}>Saving memory…</span>
                </div>
              ))}
              {memories.map((mem) => (
                <div key={mem.id} className="memory-item" style={{
                  background: '#282a36',
                  padding: '12px',
                  borderRadius: '6px',
                  marginBottom: '10px',
                  border: '1px solid #44475a'
                }}>
                  <div style={{
                    display: 'flex',
                    justifyContent: 'space-between',
                    alignItems: 'center',
                    marginBottom: '8px'
                  }}>
                    <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                      <span style={{
                        background: '#8b5cf6',
                        color: '#fff',
                        padding: '2px 8px',
                        borderRadius: '4px',
                        fontSize: '0.7rem',
                        fontWeight: 'bold'
                      }}>
                        {(mem.namespace || 'personal').toUpperCase()}
                      </span>
                      {mem.title && (
                        <span style={{
                          color: '#f1fa8c',
                          fontSize: '0.85rem',
                          fontWeight: 'bold'
                        }}>
                          {mem.title}
                        </span>
                      )}
                    </div>
                    <span style={{
                      color: '#9aa5c4',
                      fontSize: '0.75rem'
                    }}>
                      {new Date(mem.created_at).toLocaleDateString()}
                    </span>
                  </div>
                  <div style={{
                    color: '#f8f8f2',
                    fontSize: '0.9rem',
                    lineHeight: '1.5',
                    maxHeight: '60px',
                    overflow: 'hidden',
                    textOverflow: 'ellipsis'
                  }}>
                    {mem.content}
                  </div>
                </div>
              ))}
            </div>
          )}
          </>
          )}
        </>
      )}
      </div>

      {/* Full Memory Manager Modal */}
      <MemoryManagerModal
        isOpen={showModal}
        onClose={() => setShowModal(false)}
        userId={user_id}
        onMemoriesChanged={fetchMemories}
        onOpenConversation={onOpenConversation}
        reloadKey={reloadKey}
      />
    </>
  );
});

MemoryManager.displayName = 'MemoryManager';

export default MemoryManager;
