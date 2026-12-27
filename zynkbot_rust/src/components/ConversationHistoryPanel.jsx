import React, { useState, useEffect, useCallback, useRef, useMemo } from "react";
import Icon from './Icon';
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { confirmDialog } from '../utils/confirmDialog';
import { withKeptPictures } from '../utils/keptPictures';
import {
  phraseOf, matchingIds, matchAt, stepPlace, placeLabel, markedPieces, foundInLabel, resultGroups, scrollTopToShow,
} from '../utils/findInThread';
import SealedCopy from './SealedCopy';

// Section header colours (month groups fall back to the muted blue)
const GROUP_COLORS = {
  "Current thread": "#50fa7b",
  "Pinned": "#f1fa8c",
  "Today": "#8be9fd",
  "Yesterday": "#bd93f9",
  "This Week": "#ffb86c",
};

// The search text where it stands in an opened thread (2026-12-09): pale in every message
// that holds it, solid in the match the bar at the foot is on.
const MARK = { background: "rgba(241,250,140,0.32)", color: "inherit", borderRadius: "3px", padding: "0 1px" };
const MARK_SHOWN = { background: "#f1fa8c", color: "#282a36", borderRadius: "3px", padding: "0 1px" };
// The bar's three buttons, sized for a thumb.
const findButton = (off) => ({
  background: "none", border: "1px solid #44475a", color: off ? "#44475a" : "#f8f8f2", width: "44px", height: "44px",
  borderRadius: "50%", cursor: off ? "default" : "pointer", flexShrink: 0, padding: 0,
  display: "flex", alignItems: "center", justifyContent: "center",
});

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

// When a conversation was last used, as its row says it. Under Today and Yesterday the heading
// gives the day, so the row gives the time alone. Everywhere else the row gives the day too: a
// pinned conversation is listed only under Pinned, and with the time alone nothing told the
// ones used today from the rest (Matt, 2026-12-18, with every conversation of that day pinned:
// "I can't tell which threads were today").
// The model a conversation was answered by, as a row shows it. For the device's own model the
// app keeps the model file's whole path, and the row showed all of it, off the edge of the
// panel (seen in a practice copy, 2026-12-18). A path is shown as the file's name without
// ".gguf", the way the model menu names it; anything else as it is.
export const modelShown = (backend) => {
  const s = String(backend || '');
  if (!/[\\/]/.test(s) && !/\.gguf$/i.test(s)) return s;
  return s.split(/[\\/]/).pop().replace(/\.gguf$/i, '');
};

export function whenUsed(dateStr, group, now = new Date()) {
  const d = new Date(dateStr);
  if (Number.isNaN(d.getTime())) return "";
  const time = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  if (group === "Today" || group === "Yesterday") return time;
  const todayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const yesterdayStart = new Date(todayStart - 86400000);
  if (d >= todayStart) return `Today, ${time}`;
  if (d >= yesterdayStart) return `Yesterday, ${time}`;
  const sameYear = d.getFullYear() === now.getFullYear();
  const day = d.toLocaleDateString(undefined, sameYear ? { month: "short", day: "numeric" } : { month: "short", day: "numeric", year: "numeric" });
  return `${day}, ${time}`;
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

export default function ConversationHistoryPanel({ isOpen, onClose, onOpen, userId, containmentMode, onResume, currentSessionId }) {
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
  // Finding a word (2026-12-09; Matt, far down a long thread and looking for a recipe given
  // at its start: "I'd like to be able to search for chicken"). The search box finds the
  // threads, the one on screen among them. A thread opened from a result is searched too:
  // it opens at its newest message that holds the text, every such message has the text
  // marked, and a bar at the foot steps towards the older ones. `finding` is off for a
  // thread opened with nothing typed in the box, and after the bar's X.
  const [finding, setFinding] = useState(false);
  const [place, setPlace] = useState(0); // which match is shown, counted from the newest
  const matchIds = useMemo(() => (finding ? matchingIds(messages, searchQuery) : []), [finding, messages, searchQuery]);
  const shownMatch = matchAt(matchIds, place);
  // For the effect that puts a thread at its last message: it must know whether a match is
  // being shown without running again when the marking is cleared.
  const shownMatchRef = useRef(null);
  shownMatchRef.current = shownMatch;
  // A picture takes its room in the thread only once it is read in, which moves everything
  // under it after the thread was put at a match; each one that arrives counts here, and
  // the thread is put at the match again.
  const [picturesIn, setPicturesIn] = useState(0);
  const searchBoxRef = useRef(null);
  const focusSearchBox = useRef(false);
  const [focusTick, setFocusTick] = useState(0);
  const onOpenRef = useRef(onOpen);
  onOpenRef.current = onOpen;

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

  // The list as it stands, read again: the results while a text or a date narrows it, else
  // every thread. A sync, or a pin, used to load every thread over the results of a
  // search that was still in the box (2026-12-09).
  const searchNow = useRef({ query: "", from: "", to: "" });
  searchNow.current = { query: searchQuery, from: dateFrom, to: dateTo };
  const refreshList = useCallback(() => {
    const now = searchNow.current;
    return runSearch(now.query, now.from, now.to);
  }, [runSearch]);

  // Threads changed by a sync (a deletion on another device, a renamed or new thread)
  // show up without reopening the panel.
  useEffect(() => {
    if (isHipaaMode) return undefined;
    let unlisten = null;
    let gone = false;
    (async () => {
      const off = await listen("zynksync-threads-changed", () => { refreshList(); });
      if (gone) off(); else unlisten = off;
    })();
    return () => { gone = true; if (unlisten) unlisten(); };
  }, [refreshList, isHipaaMode]);

  // Debounced search
  useEffect(() => {
    if (!isOpen) return;
    clearTimeout(searchTimeout.current);
    searchTimeout.current = setTimeout(() => {
      runSearch(searchQuery, dateFrom, dateTo);
    }, 300);
    return () => clearTimeout(searchTimeout.current);
  }, [searchQuery, dateFrom, dateTo, isOpen, runSearch]);

  // Load on open. The list is read as the box stands (2026-12-09): a text left in it from
  // the last time used to sit above every thread for a moment, and a thread tapped in
  // that moment would have opened at a match of a search that was not showing.
  useEffect(() => {
    if (isOpen && !isHipaaMode) {
      refreshList();
      setSelectedSession(null);
      setMessages([]);
      setFinding(false);
    }
  }, [isOpen, isHipaaMode, refreshList]);

  // Ctrl+F on a computer (Cmd+F on a Mac keyboard) opens this panel with the search box
  // ready, from anywhere in the app (2026-12-09): the box is the one place a word is looked
  // for, in the conversation on screen as in every other. The webview has no find bar of
  // its own on Linux, and on Windows this takes the place of the browser's.
  useEffect(() => {
    if (isHipaaMode) return undefined;
    const onKey = (e) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey || String(e.key).toLowerCase() !== "f") return;
      // A page open over the app (settings, a kit's window, setup): this panel would open
      // underneath it, unseen. The key is left alone there.
      if (document.querySelector('[role="dialog"], .modal-overlay, .onboarding-modal-overlay')) return;
      e.preventDefault();
      focusSearchBox.current = true;
      setSelectedSession(null);
      setMessages([]);
      setFinding(false);
      setFocusTick((t) => t + 1);
      onOpenRef.current?.();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [isHipaaMode]);
  // The box takes the cursor once it is on screen, which is a draw after the key was pressed
  // when the panel was closed.
  useEffect(() => {
    if (!focusSearchBox.current || !isOpen || selectedSession) return;
    const box = searchBoxRef.current;
    if (!box) return;
    focusSearchBox.current = false;
    box.focus();
    if (box.select) box.select();
  }, [focusTick, isOpen, selectedSession]);

  // A thread opens at its last message, not its first (2026-11-01); the list
  // itself goes back to the top. A thread opened from a search result is put at its
  // newest match by the effect below instead (2026-12-09), and this one leaves it there.
  const scrollRef = useRef(null);
  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    if (selectedSession && !isLoadingMessages && shownMatchRef.current != null) return;
    el.scrollTop = selectedSession && !isLoadingMessages ? el.scrollHeight : 0;
  }, [selectedSession, isLoadingMessages, messages]);
  // The match the bar is on is scrolled to, on opening and at each step: the marked word in
  // the middle of what is seen. Clearing the marking moves nothing.
  useEffect(() => {
    const box = scrollRef.current;
    if (!box || !selectedSession || isLoadingMessages || shownMatch == null) return;
    const bubble = box.querySelector(`[data-msg-id="${shownMatch}"]`);
    if (!bubble) return;
    const target = bubble.querySelector("mark") || bubble;
    const b = box.getBoundingClientRect();
    const t = target.getBoundingClientRect();
    box.scrollTop = scrollTopToShow({ boxTop: b.top, boxHeight: box.clientHeight, scrollTop: box.scrollTop, targetTop: t.top, targetHeight: t.height });
  }, [selectedSession, isLoadingMessages, shownMatch, picturesIn]);

  const openSession = async (session) => {
    // On a phone the keyboard is still up from the search box, and would cover the thread.
    if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
    setFinding(!!phraseOf(searchQuery));
    setPlace(0);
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
  // With a conversation open the X closes that conversation, and the list is there again
  // with the search as it was; with the list showing it closes the window. Matt,
  // 2026-12-19: he opened a conversation from a search, saw it was the wrong one and pressed
  // X, and was put back in the main window with the search to do over. "← Back" on the left
  // did the right thing and was not where he looked.
  const backToList = () => { setSelectedSession(null); setMessages([]); setFinding(false); };
  const closeX = (
    <button
      onClick={selectedSession ? backToList : onClose}
      title={selectedSession ? "Back to the list" : "Close"}
      aria-label={selectedSession ? "Close this conversation and go back to the list" : "Close conversation history"}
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
      await refreshList();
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

  // While searching, the list is in the backend's order: title matches first, then by
  // date, each with the text that matched (2026-11-01). The conversation on screen, when
  // the text is in it, leads the list under its own heading (2026-12-09): it is the one
  // most often meant, and the search box is how a word is found in it.
  const searching = !!searchQuery.trim();
  const groups = searching ? resultGroups(sessions, currentSessionId) : groupSessions(sessions, currentSessionId);
  // The matched text with the search word made bold.
  const snippetWithHit = (text) => {
    const q = searchQuery.trim();
    const i = q ? text.toLowerCase().indexOf(q.toLowerCase()) : -1;
    if (i < 0) return text;
    // The word stands near the start of the line. The line is one row wide, and on a
    // phone the word, fifty letters in, fell off its end: a result showed text without
    // the word that found it (Matt, 2026-12-18).
    let from = Math.max(0, i - 24);
    if (from > 0) { const gap = text.indexOf(" ", from); if (gap >= 0 && gap < i) from = gap + 1; }
    return <>{text.slice(from, i)}<b style={{ color: "#f8f8f2" }}>{text.slice(i, i + q.length)}</b>{text.slice(i + q.length)}</>;
  };

  return (
    <div className="conv-history-panel" style={panelStyle}>
      {/* Header */}
      <div style={{ padding: "16px 20px", paddingTop: "16px" /* status bar reserved natively (build27) */, borderBottom: "1px solid #44475a", display: "flex", justifyContent: "space-between", alignItems: "center", background: "#1e1f2e" }}>
        <h2 style={{ margin: 0, color: "#f8f8f2", fontSize: "1rem", fontWeight: "bold", flex: 1, minWidth: 0 }}>
          {selectedSession ? (
            <span style={{ display: "flex", alignItems: "center", gap: "8px" }}>
              <button
                onClick={backToList}
                style={{ background: "none", border: "none", color: "#8be9fd", cursor: "pointer", fontSize: "0.9rem", padding: 0, flexShrink: 0 }}
              >← Back</button>
              <span style={{ whiteSpace: "normal", overflowWrap: "anywhere", minWidth: 0 }}>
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
                  // A found place on screen: the conversation opens there, not at its end.
                  ...(finding && shownMatch != null ? { atMessageId: shownMatch } : {}),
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
            ref={searchBoxRef}
            type="text"
            placeholder="Search conversations..."
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            enterKeyHint="search"
            // Enter (the phone keyboard's Search key) puts the keyboard away, off the results.
            onKeyDown={(e) => { if (e.key === "Enter") e.target.blur(); }}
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
            {/* What a tap on a result does, said once above the results (Matt, 2026-12-18:
                "it wasn't clear ... how I would open it to where it said that"). */}
            {searching && Object.values(groups).some((list) => Array.isArray(list) && list.some((s) => s.match_count > 0)) && (
              <div style={{ padding: "2px 20px 8px", color: "#a4acd0", fontSize: "0.8rem", lineHeight: 1.4 }}>
                Tap a conversation to open it at the newest place the word appears. The arrows at the bottom of the page then step to the other places.
              </div>
            )}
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
                {/* The group's bar: a drop-down, except while searching (a flat list, always open). */}
                <div
                  role={searching ? undefined : "button"}
                  onClick={searching ? undefined : () => toggleGroup(label)}
                  style={{
                    display: "flex", alignItems: "center", gap: "8px",
                    padding: "9px 16px", minHeight: "36px", boxSizing: "border-box",
                    fontSize: "0.75rem", fontWeight: 600, textTransform: "uppercase", letterSpacing: "0.05em",
                    color: GROUP_COLORS[label] || "#a4acd0",
                    background: "rgba(68,71,90,0.25)", borderBottom: "1px solid rgba(68,71,90,0.5)",
                    cursor: searching ? "default" : "pointer", userSelect: "none",
                  }}
                >
                  {!searching && (
                    <span style={{ width: "12px", display: "inline-block", fontSize: "0.7rem" }}>{isGroupOpen(label) ? "▾" : "▸"}</span>
                  )}
                  <span style={{ flex: 1 }}>{label}</span>
                  <span style={{ color: "#6272a4", fontWeight: 400, textTransform: "none", letterSpacing: 0 }}>{group.length}</span>
                </div>
                {(searching || isGroupOpen(label)) && group.map((session) => (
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
                        // The whole title, on as many lines as it takes (Matt, 2026-12-12: a title
                        // that lists a thread's topics ran off the edge of the row).
                        <div style={{ color: "#f8f8f2", fontSize: "0.9rem", whiteSpace: "normal", overflowWrap: "anywhere", lineHeight: 1.3 }}>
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
                        {/* In how many of them the searched text stands; the opened thread steps through these. */}
                        {foundInLabel(session.match_count) && <span style={{ color: "#f1fa8c" }}>{`, ${foundInLabel(session.match_count)}`}</span>}
                        {session.model_backend && ` · ${modelShown(session.model_backend)}`}
                        {" · "}{whenUsed(session.last_active, label)}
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
                <div data-msg-id={msg.id} style={{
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
                  // The match the bar is on: a line round the whole message, which also shows
                  // it when the text stands in a picture's record that is not drawn.
                  ...(finding && msg.id === shownMatch ? { outline: "2px solid #f1fa8c", outlineOffset: "2px" } : {}),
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
                            onLoad={finding ? () => setPicturesIn((n) => n + 1) : undefined}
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
                  {(() => {
                    // While the picture itself is shown, its one-line record is not (as on the page).
                    const shown = Array.isArray(msg.images) && msg.images.length > 0 && typeof msg.content === "string"
                      ? msg.content.replace(/\n?\[Picture:[^\]]*\]\s*/g, "").trim()
                      : msg.content;
                    if (!finding || typeof shown !== "string") return shown;
                    // The text here is plain, not drawn from markdown, so the marks are the text's own pieces.
                    return markedPieces(shown, searchQuery).map((piece, i) => (piece.hit
                      ? <mark key={i} style={msg.id === shownMatch ? MARK_SHOWN : MARK}>{piece.text}</mark>
                      : <React.Fragment key={i}>{piece.text}</React.Fragment>));
                  })()}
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
            {/* Behind one closed line: most people never need it (Matt, 2026-12-11). */}
            {!isLoadingMessages && messages.length > 0 && (
              // Opened, it is brought into view: the line sits at the very foot of the page, and what
              // it opened was below the edge of the screen (Matt, 2026-12-18: "I almost missed it").
              <details style={{ marginTop: '12px' }} data-testid="sealed-copy-line"
                onToggle={(e) => {
                  const el = e.currentTarget;
                  if (!el.open) return;
                  const show = () => { try { el.scrollIntoView({ block: 'end', behavior: 'smooth' }); } catch (_) {} };
                  if (typeof requestAnimationFrame === 'function') requestAnimationFrame(show); else show();
                }}>
                <summary style={{ cursor: 'pointer', color: '#9aa5c4', fontSize: '0.9rem' }}>Advanced: a sealed copy of this conversation</summary>
                <SealedCopy sessionId={selectedSession.session_id} userId={userId} />
              </details>
            )}
          </div>
        )}
      </div>

      {/* Finding a word in the opened thread: where the shown match stands among the
          messages that hold the text, the newest being 1, and the steps. At the foot, under
          the thumb on a phone. The up arrow goes to older matches, as the thread reads. */}
      {selectedSession && finding && !isLoadingMessages && matchIds.length > 0 && (
        <div role="group" aria-label="Matches in this conversation" style={{ display: "flex", alignItems: "center", gap: "6px", padding: "6px 10px 6px 16px", borderTop: "1px solid #44475a", background: "#1e1f2e" }}>
          <span style={{ flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", color: "#a4acd0", fontSize: "0.85rem" }}>
            <b style={{ color: "#f8f8f2" }}>{placeLabel(place, matchIds.length)}</b>{` · “${phraseOf(searchQuery)}”`}
          </span>
          <button
            onClick={() => setPlace((p) => stepPlace(p, matchIds.length, "older"))}
            disabled={place >= matchIds.length - 1}
            title="Older match"
            aria-label="Older match"
            style={findButton(place >= matchIds.length - 1)}
          ><Icon name="up" size={20} /></button>
          <button
            onClick={() => setPlace((p) => stepPlace(p, matchIds.length, "newer"))}
            disabled={place <= 0}
            title="Newer match"
            aria-label="Newer match"
            style={findButton(place <= 0)}
          ><Icon name="up" size={20} style={{ transform: "rotate(180deg)" }} /></button>
          <button
            onClick={() => setFinding(false)}
            title="Clear the marking"
            aria-label="Clear the marking"
            style={findButton(false)}
          ><Icon name="close" size={20} /></button>
        </div>
      )}
    </div>
  );
}
