import React, { useState, useEffect, useCallback, useRef } from "react";
import Icon from './Icon';
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { confirmDialog } from '../utils/confirmDialog';
import { withKeptPictures } from '../utils/keptPictures';
import SealedCopy from './SealedCopy';

// Section header colours (month groups fall back to the muted blue)
const GROUP_COLORS = {
  "Current thread": "#50fa7b",
  "Pinned": "#f1fa8c",
  "Today": "#8be9fd",
  "Yesterday": "#bd93f9",
  "This Week": "#ffb86c",
};

// Groups sessions by relative date for display
function dateLabel(dateStr) {
  const d = new Date(dateStr);
  const now = new Date();
  const todayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const yesterdayStart = new Date(todayStart - 86400000);
  const weekStart = new Date(todayStart - 6 * 86400000);

  if (d >= todayStart) return "Today";
  if (d >= yesterdayStart) return "Yesterday";
  if (d >= weekStart) return "This Week";
  return d.toLocaleDateString(undefined, { month: "long", year: "numeric" });
}

// The order the groups are drawn in; month groups follow, newest first.
const GROUP_ORDER = ["Current thread", "Pinned", "Today", "Yesterday", "This Week"];

function groupSessions(sessions, currentSessionId) {
  const groups = {};
  // The thread the user is in right now goes first, above Pinned. Without this it
  // sat unmarked under "Today", below every pinned thread, and the user could not
  // find it to pin it (2026-09-11). It only appears once its first exchange has
  // been saved — a thread with no messages yet has no row to show.
  const current = currentSessionId ? sessions.find((s) => s.session_id === currentSessionId) : null;
  if (current) groups["Current thread"] = [current];
  for (const s of sessions) {
    // Every thread is listed once. The current thread is only under "Current thread",
    // even when it is pinned; it goes back under Pinned when the user leaves it. A
    // pinned thread is only under Pinned, not under its date as well (Matt, 2026-11-18:
    // the same thread twice is confusing).
    if (current && s.session_id === current.session_id) continue;
    // A thread is listed from its first message, so one whose first reply failed
    // (or an empty one that arrived from another device) has no messages. Only the
    // current thread is worth showing in that state.
    if (!s.message_count) continue;
    const label = s.pinned ? "Pinned" : dateLabel(s.last_active);
    if (!groups[label]) groups[label] = [];
    groups[label].push(s);
  }
  // Draw the groups in a fixed order. They used to be drawn in the order they were
  // first met, and since pinned threads come first from the database their date
  // groups were created before Today, which then sat at the very bottom of the list,
  // below last month's threads (Matt's ice-maker thread, 2026-11-18).
  const ordered = {};
  for (const label of GROUP_ORDER) if (groups[label]) ordered[label] = groups[label];
  const newest = (group) => Math.max(...group.map((s) => new Date(s.last_active).getTime() || 0));
  Object.keys(groups)
    .filter((label) => !GROUP_ORDER.includes(label))
    .sort((a, b) => newest(groups[b]) - newest(groups[a]))
    .forEach((label) => { ordered[label] = groups[label]; });
  return ordered;
}

export default function ConversationHistoryPanel({ isOpen, onClose, userId, containmentMode, onResume, currentSessionId }) {
  const [sessions, setSessions] = useState([]);
  // Each group is a drop-down (Matt, 2026-11-18): the recent groups open, the months closed,
  // and a tap on the bar flips it. The set holds the labels flipped from their default.
  const [flippedGroups, setFlippedGroups] = useState(() => new Set());
  const groupOpenByDefault = (label) => GROUP_ORDER.includes(label) || label === "Results";
  const isGroupOpen = (label) => (flippedGroups.has(label) ? !groupOpenByDefault(label) : groupOpenByDefault(label));
  const toggleGroup = (label) => setFlippedGroups((prev) => {
    const next = new Set(prev);
    if (next.has(label)) next.delete(label); else next.add(label);
    return next;
  });
  const [selectedSession, setSelectedSession] = useState(null);
  const [messages, setMessages] = useState([]);
  const [searchQuery, setSearchQuery] = useState("");
  const [isLoading, setIsLoading] = useState(false);
  const [isLoadingMessages, setIsLoadingMessages] = useState(false);
  const [dateFrom, setDateFrom] = useState("");
  const [dateTo, setDateTo] = useState("");
  const [copiedMsgId, setCopiedMsgId] = useState(null);
  const [bigPicture, setBigPicture] = useState(null); // "<message id>:<n>" of the picture shown large
  const [renaming, setRenaming] = useState(null); // { id, value } while a title is being edited

  const copyMessage = async (id, text) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopiedMsgId(id);
      setTimeout(() => setCopiedMsgId(null), 2000);
    } catch (_) {}
  };
  const searchTimeout = useRef(null);

  const isHipaaMode = containmentMode === "hipaa";

  const loadSessions = useCallback(async () => {
    if (!userId || isHipaaMode) return;
    setIsLoading(true);
    try {
      const result = await invoke("list_conversation_sessions", {
        userId,
        limit: 100,
        offset: 0,
      });
      setSessions(result || []);
    } catch (e) {
      console.error("[ConvHistory] Failed to load sessions:", e);
    } finally {
      setIsLoading(false);
    }
  }, [userId, isHipaaMode]);

  // Threads changed by a sync (a deletion on another device, a renamed or new thread)
  // show up without reopening the panel.
  useEffect(() => {
    let unlisten = null;
    (async () => { unlisten = await listen("zynksync-threads-changed", () => { loadSessions(); }); })();
    return () => { if (unlisten) unlisten(); };
  }, [loadSessions]);


  const runSearch = useCallback(async (query, from, to) => {
    if (!userId) return;
    if (!query.trim() && !from && !to) {
      loadSessions();
      return;
    }
    setIsLoading(true);
    try {
      const result = await invoke("search_conversations", {
        userId,
        query: query.trim(),
        dateFrom: from || null,
        dateTo: to || null,
      });
      setSessions(result || []);
    } catch (e) {
      console.error("[ConvHistory] Search failed:", e);
    } finally {
      setIsLoading(false);
    }
  }, [userId, loadSessions]);

  // Debounced search
  useEffect(() => {
    if (!isOpen) return;
    clearTimeout(searchTimeout.current);
    searchTimeout.current = setTimeout(() => {
      runSearch(searchQuery, dateFrom, dateTo);
    }, 300);
    return () => clearTimeout(searchTimeout.current);
  }, [searchQuery, dateFrom, dateTo, isOpen, runSearch]);

  // Load on open
  useEffect(() => {
    if (isOpen && !isHipaaMode) {
      loadSessions();
      setSelectedSession(null);
      setMessages([]);
    }
  }, [isOpen, isHipaaMode, loadSessions]);

  // A thread opens at its last message, not its first (2026-11-01); the list
  // itself goes back to the top.
  const scrollRef = useRef(null);
  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    el.scrollTop = selectedSession && !isLoadingMessages ? el.scrollHeight : 0;
  }, [selectedSession, isLoadingMessages, messages]);

  const openSession = async (session) => {
    setSelectedSession(session);
    setIsLoadingMessages(true);
    try {
      const result = await invoke("get_conversation_messages", {
        sessionId: session.session_id,
      });
      let rows = result || [];
      // The pictures this device keeps for the thread (the five last written to) go under
      // their messages here as well, not only once the thread is resumed (2026-12-09).
      try {
        rows = withKeptPictures(rows, await invoke("thread_pictures", { sessionId: session.session_id }));
      } catch (e) {
        console.warn("[ConvHistory] could not read the pictures kept for this thread:", e);
      }
      setBigPicture(null);
      setMessages(rows);
    } catch (e) {
      console.error("[ConvHistory] Failed to load messages:", e);
    } finally {
      setIsLoadingMessages(false);
    }
  };

  const deleteSession = async (e, sessionId) => {
    e.stopPropagation();
    if (!await confirmDialog("Delete this conversation? This cannot be undone.")) return;
    try {
      await invoke("delete_conversation_session", { sessionId, userId });
      setSessions((prev) => prev.filter((s) => s.session_id !== sessionId));
      if (selectedSession?.session_id === sessionId) {
        setSelectedSession(null);
        setMessages([]);
      }
    } catch (e) {
      console.error("[ConvHistory] Delete failed:", e);
    }
  };

  const clearAllHistory = async () => {
    if (!await confirmDialog("Delete ALL conversation history? This cannot be undone.")) return;
    try {
      await invoke("clear_conversation_history", { userId });
      setSessions([]);
      setSelectedSession(null);
      setMessages([]);
    } catch (e) {
      console.error("[ConvHistory] Clear all failed:", e);
    }
  };

  if (!isOpen) return null;

  const panelStyle = {
    position: "fixed",
    top: 0,
    right: 0,
    width: "460px",
    height: "100vh",
    background: "#282a36",
    borderLeft: "1px solid #44475a",
    display: "flex",
    flexDirection: "column",
    zIndex: 1002,
    boxShadow: "-4px 0 20px rgba(0,0,0,0.5)",
  };

  // The X that closes the window sits in the upper right corner, where every other window
  // has it; "Clear All" is at the foot of the list, where it has to be looked for (Matt,
  // 2026-12-08: the two were the other way round, the red button where the X belongs).
  const closeX = (
    <button
      onClick={onClose}
      title="Close"
      aria-label="Close conversation history"
      style={{ background: "none", border: "1px solid #44475a", color: "#f8f8f2", width: "38px", height: "38px", borderRadius: "50%", fontSize: "1.2rem", cursor: "pointer", flexShrink: 0, display: "flex", alignItems: "center", justifyContent: "center" }}
    ><Icon name="close" /></button>
  );

  // HIPAA mode — show disabled state
  if (isHipaaMode) {
    return (
      <div className="conv-history-panel" style={panelStyle}>
        <div style={{ padding: "20px", paddingTop: "20px" /* status bar reserved natively (build27) */, borderBottom: "1px solid #44475a", display: "flex", justifyContent: "space-between", alignItems: "center" }}>
          <h2 style={{ margin: 0, color: "#f8f8f2", fontSize: "1rem" }}><Icon name="history" /> Conversation History</h2>
          {closeX}
        </div>
        <div style={{ flex: 1, display: "flex", alignItems: "center", justifyContent: "center", padding: "40px", textAlign: "center", color: "#6272a4" }}>
          <div>
            <div style={{ fontSize: "2rem", marginBottom: "12px" }}><Icon name="lock" size={32} /></div>
            <p>Conversation history is disabled in HIPAA mode.</p>
            <p style={{ fontSize: "0.85rem" }}>No conversation records are stored when HIPAA containment is active.</p>
          </div>
        </div>
      </div>
    );
  }

  const togglePin = async (e, session) => {
    e.stopPropagation();
    try {
      await invoke("set_session_pinned", { sessionId: session.session_id, userId, pinned: !session.pinned });
      await loadSessions();
    } catch (err) {
      console.error("[History] pin failed:", err);
    }
  };

  // Rename: the title turns into a text box in place; Enter, or the pencil again, saves;
  // Escape cancels. (Tapping the pencil a second time used to restart the edit with the
  // old title — Matt, OnePlus, 2026-10-06.)
  const startRename = (e, session) => {
    e.stopPropagation();
    setRenaming({ id: session.session_id, value: session.title || "" });
  };
  const commitRename = async () => {
    const { id, value } = renaming;
    setRenaming(null);
    try {
      await invoke("set_session_title", { sessionId: id, userId, title: value.trim() });
      setSessions((prev) => prev.map((s) => (s.session_id === id ? { ...s, title: value.trim() } : s)));
      // The title line above the messages follows a rename made here (App.jsx).
      window.dispatchEvent(new CustomEvent('zynk-session-renamed', { detail: { sessionId: id, title: value.trim() } }));
    } catch (err) {
      console.error("[History] rename failed:", err);
    }
  };

  // While searching, the list is one group in the backend's order: title matches
  // first, then by date, each with the text that matched (2026-11-01).
  const groups = searchQuery.trim() ? { "Results": sessions } : groupSessions(sessions, currentSessionId);
  // The matched text with the search word made bold.
  const snippetWithHit = (text) => {
    const q = searchQuery.trim();
    const i = q ? text.toLowerCase().indexOf(q.toLowerCase()) : -1;
    if (i < 0) return text;
    return <>{text.slice(0, i)}<b style={{ color: "#f8f8f2" }}>{text.slice(i, i + q.length)}</b>{text.slice(i + q.length)}</>;
  };

  return (
    <div className="conv-history-panel" style={panelStyle}>
      {/* Header */}
      <div style={{ padding: "16px 20px", paddingTop: "16px" /* status bar reserved natively (build27) */, borderBottom: "1px solid #44475a", display: "flex", justifyContent: "space-between", alignItems: "center", background: "#1e1f2e" }}>
        <h2 style={{ margin: 0, color: "#f8f8f2", fontSize: "1rem", fontWeight: "bold", flex: 1, minWidth: 0 }}>
          {selectedSession ? (
            <span style={{ display: "flex", alignItems: "center", gap: "8px" }}>
              <button
                onClick={() => { setSelectedSession(null); setMessages([]); }}
                style={{ background: "none", border: "none", color: "#8be9fd", cursor: "pointer", fontSize: "0.9rem", padding: 0, flexShrink: 0 }}
              >← Back</button>
              <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {selectedSession.title || "Conversation"}
              </span>
            </span>
          ) : <><Icon name="history" /> Conversation History</>}
        </h2>
        <div style={{ display: "flex", alignItems: "center", gap: "8px", flexShrink: 0 }}>
          {selectedSession && onResume && (
            <button
              onClick={() => {
                onResume({
                  sessionId: selectedSession.session_id,
                  messages: messages.map((m) => ({
                    id: m.id,
                    role: m.role,
                    content: m.content,
                    ...(Array.isArray(m.images) && m.images.length > 0 ? { images: m.images } : {}),
                    timestamp: m.created_at,
                    sources_json: m.sources_json, // the page turns it back into the sources list
                  })),
                });
                onClose();
              }}
              style={{
                background: "#50fa7b",
                border: "none",
                color: "#282a36",
                fontSize: "0.8rem",
                fontWeight: "bold",
                padding: "5px 12px",
                borderRadius: "5px",
                cursor: "pointer",
              }}
              title="Continue this conversation"
            >
              Resume
            </button>
          )}
          {closeX}
        </div>
      </div>

      {/* Search (session list view only) */}
      {!selectedSession && (
        <div style={{ padding: "12px 16px", borderBottom: "1px solid #44475a", background: "#21222c" }}>
          <input
            type="text"
            placeholder="Search conversations..."
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            style={{
              width: "100%",
              padding: "8px 12px",
              background: "#282a36",
              border: "1px solid #44475a",
              borderRadius: "6px",
              color: "#f8f8f2",
              fontSize: "0.9rem",
              boxSizing: "border-box",
              outline: "none",
            }}
          />
          <div style={{ display: "flex", gap: "8px", marginTop: "8px", alignItems: "center" }}>
            <input
              type="text"
              value={dateFrom}
              onChange={(e) => setDateFrom(e.target.value)}
              placeholder="YYYY-MM-DD"
              maxLength={10}
              style={{ flex: 1, padding: "5px 8px", background: "#282a36", border: "1px solid #44475a", borderRadius: "4px", color: "#6272a4", fontSize: "0.8rem" }}
            />
            <span style={{ color: "#6272a4", fontSize: "0.8rem" }}>to</span>
            <input
              type="text"
              value={dateTo}
              onChange={(e) => setDateTo(e.target.value)}
              placeholder="YYYY-MM-DD"
              maxLength={10}
              style={{ flex: 1, padding: "5px 8px", background: "#282a36", border: "1px solid #44475a", borderRadius: "4px", color: "#6272a4", fontSize: "0.8rem" }}
            />
            {(dateFrom || dateTo) && (
              <button
                onClick={() => { setDateFrom(""); setDateTo(""); }}
                title="Clear date filter"
                style={{ background: "none", border: "none", color: "#ff5555", cursor: "pointer", fontSize: "1.1rem", padding: "0 2px", flexShrink: 0 }}
                onMouseOver={(e) => e.target.style.opacity = "0.7"}
                onMouseOut={(e) => e.target.style.opacity = "1"}
              >×</button>
            )}
          </div>
        </div>
      )}

      {/* Content — direction:rtl moves scrollbar to left edge, away from main app scrollbar */}
      <div ref={scrollRef} style={{ flex: 1, overflowY: "auto", padding: "8px 0", direction: "rtl" }}>

        {/* Session list */}
        {!selectedSession && (
          <div style={{ direction: "ltr" }}>
            {isLoading && (
              <div style={{ padding: "20px", textAlign: "center", color: "#6272a4" }}>Loading...</div>
            )}
            {!isLoading && sessions.length === 0 && (
              <div style={{ padding: "40px 20px", textAlign: "center", color: "#6272a4" }}>
                <p>{searchQuery ? "No conversations match your search." : "No conversation history yet."}</p>
                <p style={{ fontSize: "0.85rem" }}>Conversations are saved automatically as you chat.</p>
              </div>
            )}
            {!isLoading && Object.entries(groups).map(([label, group]) => (
              <div key={label}>
                {/* The group's bar: a drop-down, except while searching (one flat list). */}
                <div
                  role={label === "Results" ? undefined : "button"}
                  onClick={label === "Results" ? undefined : () => toggleGroup(label)}
                  style={{
                    display: "flex", alignItems: "center", gap: "8px",
                    padding: "9px 16px", minHeight: "36px", boxSizing: "border-box",
                    fontSize: "0.75rem", fontWeight: 600, textTransform: "uppercase", letterSpacing: "0.05em",
                    color: GROUP_COLORS[label] || "#a4acd0",
                    background: "rgba(68,71,90,0.25)", borderBottom: "1px solid rgba(68,71,90,0.5)",
                    cursor: label === "Results" ? "default" : "pointer", userSelect: "none",
                  }}
                >
                  {label !== "Results" && (
                    <span style={{ width: "12px", display: "inline-block", fontSize: "0.7rem" }}>{isGroupOpen(label) ? "▾" : "▸"}</span>
                  )}
                  <span style={{ flex: 1 }}>{label}</span>
                  <span style={{ color: "#6272a4", fontWeight: 400, textTransform: "none", letterSpacing: 0 }}>{group.length}</span>
                </div>
                {isGroupOpen(label) && group.map((session) => (
                  <div
                    key={session.session_id}
                    onClick={() => openSession(session)}
                    style={{
                      padding: "10px 20px 10px 16px",
                      cursor: "pointer",
                      borderBottom: "1px solid rgba(68,71,90,0.4)",
                      borderLeft: session.session_id === currentSessionId ? "3px solid #8be9fd" : "3px solid transparent",
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "flex-start",
                      transition: "background 0.15s",
                    }}
                    onMouseOver={(e) => e.currentTarget.style.background = "rgba(68,71,90,0.3)"}
                    onMouseOut={(e) => e.currentTarget.style.background = "transparent"}
                  >
                    <div style={{ flex: 1, minWidth: 0 }}>
                      {renaming?.id === session.session_id ? (
                        <input
                          autoFocus
                          value={renaming.value}
                          maxLength={120}
                          placeholder="Name this conversation"
                          onClick={(e) => e.stopPropagation()}
                          onChange={(e) => setRenaming({ id: session.session_id, value: e.target.value })}
                          onKeyDown={(e) => {
                            if (e.key === "Enter") { e.preventDefault(); commitRename(); }
                            if (e.key === "Escape") { e.preventDefault(); setRenaming(null); }
                          }}
                          onBlur={commitRename}
                          style={{ width: "100%", boxSizing: "border-box", padding: "3px 6px", background: "#21222c", border: "1px solid #8be9fd", borderRadius: "4px", color: "#f8f8f2", fontSize: "0.9rem", outline: "none" }}
                        />
                      ) : (
                        <div style={{ color: "#f8f8f2", fontSize: "0.9rem", whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
                          {session.title || `Voice conversation · ${new Date(session.started_at).toLocaleDateString()}`}
                        </div>
                      )}
                      {session.match_snippet && (
                        <div style={{ color: "#a4acd0", fontSize: "0.78rem", marginTop: "2px", fontStyle: "italic", whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
                          …{snippetWithHit(session.match_snippet.replace(/\s+/g, " "))}…
                        </div>
                      )}
                      <div style={{ color: "#a4acd0", fontSize: "0.75rem", marginTop: "3px" }}>
                        {session.message_count} messages
                        {session.model_backend && ` · ${session.model_backend}`}
                        {" · "}{new Date(session.last_active).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}
                      </div>
                    </div>
                    <button
                      onPointerDown={(e) => { if (renaming?.id === session.session_id) e.preventDefault(); }}
                      onClick={(e) => { e.stopPropagation(); if (renaming?.id === session.session_id) { commitRename(); } else { startRename(e, session); } }}
                      title={renaming?.id === session.session_id ? "Save name" : "Rename"}
                      style={{ background: "none", border: "none", color: "#f8f8f2", cursor: "pointer", fontSize: "1.05rem", padding: "0 0 0 8px", flexShrink: 0 }}
                    >
                      <Icon name="edit" />
                    </button>
                    <button
                      onClick={(e) => togglePin(e, session)}
                      title={session.pinned ? "Unpin" : "Pin to top"}
                      style={{ background: "none", border: "none", cursor: "pointer", fontSize: "1rem", padding: "0 0 0 8px", flexShrink: 0, opacity: session.pinned ? 1 : 0.35, transform: session.pinned ? "none" : "rotate(45deg)" }}
                    >
                      <Icon name="pin" />
                    </button>
                    <button
                      onClick={(e) => deleteSession(e, session.session_id)}
                      title="Delete conversation"
                      style={{ background: "none", border: "none", color: "#6272a4", cursor: "pointer", fontSize: "1.4rem", lineHeight: 1, padding: "4px 4px 4px 12px", minWidth: "36px", flexShrink: 0 }}
                      onMouseOver={(e) => e.target.style.color = "#ff5555"}
                      onMouseOut={(e) => e.target.style.color = "#6272a4"}
                    >
                      ×
                    </button>
                  </div>
                ))}
              </div>
            ))}
            {/* "Clear All" at the foot of the list, not while a search or a date narrows it:
                it deletes everything, not what is showing. */}
            {!isLoading && sessions.length > 0 && !searchQuery.trim() && !dateFrom && !dateTo && (
              <div style={{ padding: "28px 16px 20px", textAlign: "center" }}>
                <button
                  onClick={clearAllHistory}
                  style={{ background: "none", border: "1px solid #ff5555", color: "#ff5555", fontSize: "0.75rem", padding: "5px 12px", borderRadius: "4px", cursor: "pointer" }}
                  title="Delete all conversation history"
                >
                  Clear All
                </button>
              </div>
            )}
          </div>
        )}

        {/* Message view */}
        {selectedSession && (
          <div style={{ padding: "12px 16px", direction: "ltr" }}>
            {isLoadingMessages && (
              <div style={{ textAlign: "center", color: "#6272a4", padding: "20px" }}>Loading...</div>
            )}
            {!isLoadingMessages && messages.map((msg) => (
              <div
                key={msg.id}
                style={{
                  marginBottom: "12px",
                  display: "flex",
                  flexDirection: "column",
                  alignItems: msg.role === "user" ? "flex-end" : "flex-start",
                }}
              >
                <div style={{
                  maxWidth: "85%",
                  padding: "10px 14px",
                  borderRadius: msg.role === "user" ? "14px 14px 4px 14px" : "14px 14px 14px 4px",
                  background: msg.role === "user" ? "#6272a4" : "#282a36",
                  border: msg.role === "assistant" ? "1px solid #44475a" : "none",
                  color: "#f8f8f2",
                  fontSize: "0.875rem",
                  lineHeight: "1.5",
                  whiteSpace: "pre-wrap",
                  wordBreak: "break-word",
                }}>
                  {Array.isArray(msg.images) && msg.images.length > 0 && (
                    <div style={{ display: "flex", gap: "6px", flexWrap: "wrap", marginBottom: "6px" }}>
                      {msg.images.map((img, i) => {
                        const key = `${msg.id}:${i}`;
                        return (
                          <img
                            key={key}
                            src={`data:${img.mimeType};base64,${img.base64}`}
                            alt=""
                            onClick={() => setBigPicture(bigPicture === key ? null : key)}
                            title={bigPicture === key ? "Tap to shrink" : "Tap to enlarge"}
                            style={bigPicture === key
                              ? { maxWidth: "100%", maxHeight: "60vh", borderRadius: "8px", cursor: "zoom-out" }
                              : { maxWidth: "120px", maxHeight: "120px", borderRadius: "8px", cursor: "zoom-in", objectFit: "cover" }}
                          />
                        );
                      })}
                    </div>
                  )}
                  {/* While the picture itself is shown, its one-line record is not (as on the page). */}
                  {Array.isArray(msg.images) && msg.images.length > 0 && typeof msg.content === "string"
                    ? msg.content.replace(/\n?\[Picture:[^\]]*\]\s*/g, "").trim()
                    : msg.content}
                </div>
                <div style={{ display: "flex", alignItems: "center", gap: "8px", marginTop: "3px", padding: "0 4px" }}>
                  <span style={{ fontSize: "0.7rem", color: "#44475a" }}>
                    {new Date(msg.created_at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}
                  </span>
                  <button
                    onClick={() => copyMessage(msg.id, msg.content)}
                    style={{ background: "none", border: "none", color: copiedMsgId === msg.id ? "#50fa7b" : "#6272a4", fontSize: "0.7rem", cursor: "pointer", padding: "0", lineHeight: 1 }}
                    title="Copy message"
                  >
                    {copiedMsgId === msg.id ? <><Icon name="check" /> Copied</> : <Icon name="copy" />}
                  </button>
                </div>
              </div>
            ))}
            {/* At the foot, where "Clear All" is in the list: a file of this conversation
                that shows if it is changed later (Matt, 2026-12-09). */}
            {!isLoadingMessages && messages.length > 0 && (
              <SealedCopy sessionId={selectedSession.session_id} userId={userId} />
            )}
          </div>
        )}
      </div>
    </div>
  );
}
