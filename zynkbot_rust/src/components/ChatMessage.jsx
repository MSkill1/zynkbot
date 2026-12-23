import React, { useState, useEffect } from "react";
import Icon from './Icon';
import { openUrl } from '@tauri-apps/plugin-opener';
import { invoke } from '@tauri-apps/api/core';
import { searchAsksFirst, setSearchAsksFirst, onSearchPrefChange } from '../utils/searchPref';
import RecipeButtons from './RecipeButtons';
import "../styles/ChatMessage.css";

// One tick box, shown on the search card and always in the bar of sources under an
// answer: whether a search waits to be looked at before it runs (Matt, 2026-12-11).
// Under an answer, while it is ticked, it also shows the search that was sent, when
// this message still has it.
function SearchAskFirstToggle({ query }) {
  const [on, setOn] = useState(searchAsksFirst());
  useEffect(() => onSearchPrefChange(() => setOn(searchAsksFirst())), []);
  return (
    <>
      <label style={{ display: 'flex', alignItems: 'center', gap: '8px', margin: '10px 0 4px', color: '#9aa5c4', fontSize: '0.85rem', cursor: 'pointer' }}>
        <input type="checkbox" checked={on} onChange={(e) => setSearchAsksFirst(e.target.checked)} />
        Show me the search before it runs
      </label>
      {on && query && (
        <div style={{ color: '#9aa5c4', fontSize: '0.85rem', margin: '0 0 4px 26px', overflowWrap: 'anywhere' }}>
          Searched for: {query}
        </div>
      )}
    </>
  );
}

// A button under a message is its symbol alone (Matt, 2026-12-08: "go ahead and change the
// icons, dropping the text"; with the words, five buttons wrapped on a phone). The word is
// still there for whoever wants it: the tooltip on a desktop, a small label above the button
// when it is held on a phone (the hold does not press it), and the name a screen reader says.
export function ActionButton({ icon, word, label, onClick }) {
  const [hint, setHint] = useState(false);
  const hold = React.useRef(null);
  const hide = React.useRef(null);
  const held = React.useRef(false);
  useEffect(() => () => { clearTimeout(hold.current); clearTimeout(hide.current); }, []);
  const start = () => {
    held.current = false; clearTimeout(hold.current);
    hold.current = setTimeout(() => { held.current = true; setHint(true); clearTimeout(hide.current); hide.current = setTimeout(() => setHint(false), 1800); }, 450);
  };
  const end = () => clearTimeout(hold.current);
  return (
    <button className="message-action-btn" title={label || word} aria-label={label || word}
      onTouchStart={start} onTouchEnd={end} onTouchMove={end} onTouchCancel={end}
      onContextMenu={(e) => e.preventDefault()}
      onClick={(e) => { if (held.current) { held.current = false; return; } onClick?.(e); }}>
      <Icon name={icon} size={18} />
      {hint && <span className="message-action-hint" role="tooltip">{word}</span>}
    </button>
  );
}

// The day a memory was stored, as a person reads it ("December 10, 2026"); nothing when the
// memory carries no date.
export const storedOn = (mem) => {
  const t = mem?.created_at ? new Date(mem.created_at) : null;
  return t && !Number.isNaN(t.getTime()) ? t.toLocaleDateString('en-US', { month: 'long', day: 'numeric', year: 'numeric' }) : '';
};

export default function ChatMessage({ message, metadata, onExecuteWebSearch, sessionId, userId, onEdit, onRegenerate, isEditing, onSaveEdit, onCancelEdit, onReport, onSpeak, isSpeaking, onStop, onSomethingElse, onChooseDinners, kitchenOn, askedBefore, onMadeIt, actionsShown = true, elder = false }) {
  const [editDraft, setEditDraft] = useState(message.content || "");
  // The buttons under a message (Copy, Edit, Regenerate, Report, Read aloud) show on the latest
  // exchange only; an older message shows them on a tap, and hides them on the next (Matt, 2026-11-29).
  const [revealed, setRevealed] = useState(false);
  const actionsVisible = actionsShown || revealed;
  const reveal = actionsShown ? undefined : (e) => { if (e.target.closest('button, a, input, textarea, summary, details, img')) return; setRevealed((v) => !v); };
  const [copied, setCopied] = useState(false);
  useEffect(() => { if (isEditing) setEditDraft(message.content || ""); }, [isEditing, message.content]);

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(content || "");
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch (_) {}
  };
  // Save under a reply (Matt, 2026-12-06): the reply as a Markdown file in the Zynkbot
  // folder (documents.rs). The line under the buttons says where it went.
  const [docNote, setDocNote] = useState('');
  const handleSaveDoc = async () => {
    try {
      const saved = await invoke('save_reply_document', { text: content || '', title: null });
      setDocNote(saved.on_phone
        ? `Saved as ${saved.name} in the Zynkbot folder, which the Files app shows as "Zynkbot".`
        : `Saved as ${saved.path}`);
    } catch (e) { setDocNote(`Not saved: ${e}`); }
  };
  // Handle both old format {user, bot} and new format {role, content}
  const isUserMessage = message.role === 'user';
  // While a reply streams, its last line may be the hidden "PICTURE:" or "MEMORY:" marker
  // the backend cuts from the final text; keep it off the screen meanwhile (2026-10-28).
  // Pictures sent with this message, held while the thread is open; tap one to see it large,
  // hold it to save it to the gallery (Android).
  const images = isUserMessage && Array.isArray(message.images) ? message.images : [];
  const [bigImage, setBigImage] = useState(null);
  const [saveNote, setSaveNote] = useState('');
  const holdTimer = React.useRef(null);
  let content = message.content;
  if (message.isStreaming && typeof content === 'string') {
    content = content.replace(/\n[*_`# ]*(PICTURE|MEMORY)\s*:[^\n]*$/i, '');
  }
  // The "[Picture: …]" record stays in the stored text for History, sync and the model;
  // while the picture itself is on screen the line is not shown (Matt, 2026-10-28).
  if (images.length > 0 && typeof content === 'string') {
    content = content.replace(/\n?\[Picture:[^\]]*\]\s*/g, '').trim();
  }
  // A kit's action lines ("[kit:grocery add | milk | dairy]") are taken off the stored
  // reply by the backend; while the reply streams they are hidden here (2026-11-27).
  if (typeof content === 'string' && content.includes('[kit:')) {
    content = content.replace(/\n?\**\[kit:[^\]\n]*(\]|$)\**\s*/g, '').trim();
  }
  const saveToGallery = (img) => {
    if (!window.AndroidPaths?.saveImageBase64ToGallery) return;
    if (!window.confirm('Save this picture to the gallery (Pictures/Zynkbot)?')) return;
    const r = window.AndroidPaths.saveImageBase64ToGallery(img.base64, img.mimeType || 'image/jpeg');
    setSaveNote(r ? `Could not save: ${r}` : 'Saved to the gallery.');
    setTimeout(() => setSaveNote(''), 4000);
  };
  const holdStart = (img) => { clearTimeout(holdTimer.current); holdTimer.current = setTimeout(() => { holdTimer.current = null; saveToGallery(img); }, 600); };
  const holdEnd = () => { clearTimeout(holdTimer.current); };
  const recalled_memories = message.recalled_memories || metadata?.recalled_memories || [];
  const schema = metadata?.schema;
  // Set by the backend when the KB button was on but the search found no real
  // match: the answer is not grounded in the user's documents.
  const kbNote = metadata?.kb_note;
  const webSearchNeeded = message.web_search_needed;
  const webSearchQuery = message.web_search_query;
  const originalQuery = message.original_query;
  const webSearchResults = message.web_search_results;

  // State for editable search query
  const [editedQuery, setEditedQuery] = useState(webSearchQuery || "");
  // The card is drawn in the same pass as the message that asks for it. It used to be
  // switched on one pass later, after the conversation had already scrolled to its
  // end, so the card's button sat below the screen (Matt, 2026-12-11).
  const [searchPromptClosed, setSearchPromptClosed] = useState(false);
  const showSearchPrompt = !!webSearchNeeded && !searchPromptClosed;
  const setShowSearchPrompt = (show) => setSearchPromptClosed(!show);

  // Sync when the message object is replaced (e.g. streaming placeholder → final web-search message)
  useEffect(() => {
    setSearchPromptClosed(false);
    if (webSearchQuery) setEditedQuery(webSearchQuery);
  }, [webSearchNeeded, webSearchQuery]);

  if (isUserMessage) {
    return (
      <div className="chat-message" id={message?.id != null ? `message-${message.id}` : undefined} onClick={reveal}>
        <div className="message-user">
          <div className="message-header">
            <strong>You:</strong>
            {schema && (
              <span className={`schema-badge badge-${schema}`}>
                {schema}
              </span>
            )}
          </div>
          {isEditing ? (
            <div className="message-edit-container">
              <textarea
                value={editDraft}
                onChange={(e) => setEditDraft(e.target.value)}
                autoFocus
                rows={Math.min(8, Math.max(2, editDraft.split('\n').length + 1))}
                className="message-edit-textarea"
              />
              <div className="message-edit-actions">
                <button
                  onClick={onCancelEdit}
                  className="message-edit-btn message-edit-cancel"
                >
                  Cancel
                </button>
                <button
                  onClick={() => onSaveEdit && onSaveEdit(editDraft.trim())}
                  disabled={!editDraft.trim() || editDraft.trim() === (message.content || "").trim()}
                  className="message-edit-btn message-edit-save"
                >
                  Save & regenerate
                </button>
              </div>
            </div>
          ) : (
            <>
              {images.length > 0 && (
                <div style={{ display: 'flex', gap: '6px', flexWrap: 'wrap', marginBottom: '6px' }}>
                  {images.map((img, i) => (
                    <img
                      key={i}
                      src={`data:${img.mimeType};base64,${img.base64}`}
                      alt=""
                      onClick={() => setBigImage(bigImage === i ? null : i)}
                      onTouchStart={() => holdStart(img)}
                      onTouchEnd={holdEnd}
                      onTouchMove={holdEnd}
                      onContextMenu={(e) => { e.preventDefault(); saveToGallery(img); }}
                      title={bigImage === i ? 'Tap to shrink' : 'Tap to enlarge; hold to save to the gallery'}
                      style={bigImage === i
                        ? { maxWidth: '100%', maxHeight: '70vh', borderRadius: '8px', cursor: 'zoom-out' }
                        : { maxWidth: '160px', maxHeight: '160px', borderRadius: '8px', cursor: 'zoom-in', objectFit: 'cover' }}
                    />
                  ))}
                  {saveNote
                    ? <div style={{ width: '100%', fontSize: '0.75rem', color: '#8be9fd' }}>{saveNote}</div>
                    : window.AndroidPaths?.saveImageBase64ToGallery && (
                      // The hold gesture is invisible, so say it once under the pictures (phones only).
                      <div style={{ width: '100%', fontSize: '0.7rem', color: 'rgba(255,255,255,0.4)' }}>Hold a picture to save it to the gallery</div>
                    )}
                </div>
              )}
              <div className="message-content">{content}</div>
              {actionsVisible && (
              <div className="message-action-row">
                <ActionButton icon={copied ? 'check' : 'copy'} word={copied ? 'Copied' : 'Copy'} label={copied ? 'Copied' : 'Copy message'} onClick={handleCopy} />
                {onEdit && <ActionButton icon="edit" word="Edit" label="Edit last message" onClick={onEdit} />}
              </div>
              )}
            </>
          )}
        </div>
      </div>
    );
  }

  // Bot message
  return (
    <div className="chat-message" id={message?.id != null ? `message-${message.id}` : undefined} onClick={reveal}>
      <div className="message-bot">
        <div className="message-header">
          <strong>Zynkbot:</strong>
          {kbNote && (
            <span className="memory-indicator" title="This reply is not grounded in your Knowledge Base documents">
              <Icon name="folder" /> {kbNote}
            </span>
          )}
        </div>
        <div className="message-content">{content}</div>

        {/* Show web search confirmation with editable query */}
        {showSearchPrompt && onExecuteWebSearch && (
          <div style={{
            marginTop: '15px',
            padding: '15px',
            background: 'rgba(139, 233, 253, 0.1)',
            border: '1px solid rgba(139, 233, 253, 0.3)',
            borderRadius: '8px'
          }}>
            <p style={{ margin: '0 0 10px 0', color: '#f8f8f2', fontSize: '0.9rem' }}>
              <Icon name="web" /> <strong>Web Search Required</strong>
            </p>
            <p style={{ margin: '0 0 10px 0', color: '#9aa5c4', fontSize: '0.85rem' }}>
              To answer this question, I need to search the web for current information.
            </p>

            {/* Editable search query input */}
            <div style={{ marginBottom: '12px' }}>
              <label style={{
                display: 'block',
                marginBottom: '6px',
                color: '#8be9fd',
                fontSize: '0.85rem',
                fontWeight: '500'
              }}>
                Search query:
              </label>
              <input
                type="text"
                value={editedQuery}
                onChange={(e) => setEditedQuery(e.target.value)}
                placeholder="Edit search query..."
                style={{
                  width: '100%',
                  padding: '10px',
                  background: '#282a36',
                  border: '1px solid #44475a',
                  borderRadius: '6px',
                  color: '#f8f8f2',
                  fontSize: '0.9rem',
                  fontFamily: 'inherit',
                  boxSizing: 'border-box'
                }}
              />
            </div>

            {/* Action buttons */}
            <div style={{ display: 'flex', gap: '10px' }}>
              <button
                onClick={() => {
                  if (editedQuery.trim()) {
                    onExecuteWebSearch(message.id, editedQuery.trim(), originalQuery, undefined, message.content);
                    setShowSearchPrompt(false);
                  }
                }}
                disabled={!editedQuery.trim()}
                style={{
                  flex: 1,
                  padding: '10px 20px',
                  background: editedQuery.trim()
                    ? 'linear-gradient(135deg, #8be9fd 0%, #50fa7b 100%)'
                    : '#44475a',
                  border: 'none',
                  borderRadius: '6px',
                  color: editedQuery.trim() ? '#282a36' : '#6272a4',
                  fontWeight: '600',
                  cursor: editedQuery.trim() ? 'pointer' : 'not-allowed',
                  fontSize: '0.9rem',
                  transition: 'all 0.2s',
                  opacity: editedQuery.trim() ? 1 : 0.6
                }}
                onMouseEnter={(e) => {
                  if (editedQuery.trim()) {
                    e.target.style.transform = 'scale(1.05)';
                    e.target.style.boxShadow = '0 4px 12px rgba(139, 233, 253, 0.4)';
                  }
                }}
                onMouseLeave={(e) => {
                  e.target.style.transform = 'scale(1)';
                  e.target.style.boxShadow = 'none';
                }}
              >
                <Icon name="search" /> Search the Web
              </button>

              <button
                onClick={() => setShowSearchPrompt(false)}
                style={{
                  padding: '10px 20px',
                  background: 'rgba(255, 85, 85, 0.2)',
                  border: '1px solid rgba(255, 85, 85, 0.4)',
                  borderRadius: '6px',
                  color: '#ff5555',
                  fontWeight: '600',
                  cursor: 'pointer',
                  fontSize: '0.9rem',
                  transition: 'all 0.2s'
                }}
                onMouseEnter={(e) => {
                  e.target.style.background = 'rgba(255, 85, 85, 0.3)';
                  e.target.style.transform = 'scale(1.05)';
                }}
                onMouseLeave={(e) => {
                  e.target.style.background = 'rgba(255, 85, 85, 0.2)';
                  e.target.style.transform = 'scale(1)';
                }}
              >
                <Icon name="close" /> Cancel
              </button>
            </div>
            <SearchAskFirstToggle />
          </div>
        )}

        {/* Show web search sources below the answer */}
        {webSearchResults && webSearchResults.results && webSearchResults.results.length > 0 && (
          <div className="recalled-memories-detail" style={{
            marginTop: '10px',
            padding: '10px',
            background: 'rgba(139, 233, 253, 0.05)',
            borderRadius: '6px',
            border: '1px solid rgba(139, 233, 253, 0.2)'
          }}>
            <details>
              <summary style={{ cursor: 'pointer', color: '#8be9fd', fontWeight: '500' }}>
                <Icon name="web" /> View {webSearchResults.results.length} search source{webSearchResults.results.length !== 1 ? 's' : ''}
              </summary>
              <div style={{ marginTop: '10px' }}>
                {webSearchResults.results.map((result, idx) => (
                  <div key={idx} style={{
                    marginBottom: '15px',
                    paddingBottom: '15px',
                    borderBottom: idx < webSearchResults.results.length - 1 ? '1px solid rgba(139, 233, 253, 0.1)' : 'none'
                  }}>
                    <div style={{ fontWeight: '600', color: '#f8f8f2', marginBottom: '5px' }}>
                      {idx + 1}. {result.title}
                    </div>
                    <div style={{ fontSize: '0.85rem', color: '#8be9fd', marginBottom: '5px', wordBreak: 'break-all' }}>
                      <span
                        onClick={() => openUrl(result.url)}
                        style={{ color: '#8be9fd', textDecoration: 'underline', cursor: 'pointer' }}
                      >
                        {result.url}
                      </span>
                    </div>
                    {result.snippet && (
                      <div style={{ fontSize: '0.85rem', color: '#9aa5c4', fontStyle: 'italic' }}>
                        {result.snippet}
                      </div>
                    )}
                  </div>
                ))}
              </div>
            </details>
            <SearchAskFirstToggle query={webSearchQuery} />
          </div>
        )}

        {/* Elder mode (2026-12-22): what the reply could draw on stands open under it, each
            line with the day it was stored, so the person can check an answer against their
            own record. Three lines, the rest behind one line. */}
        {elder && recalled_memories.length > 0 && (
          <div className="elder-memories">
            <div>From what you have told me:</div>
            <ul>
              {recalled_memories.slice(0, 3).map((mem, idx) => (
                <li key={idx}>{storedOn(mem) && <b>{storedOn(mem)}: </b>}{mem.content || mem.fact || ''}</li>
              ))}
            </ul>
            {recalled_memories.length > 3 && (
              <details>
                <summary>{recalled_memories.length - 3} more</summary>
                <ul>
                  {recalled_memories.slice(3).map((mem, idx) => (
                    <li key={idx}>{storedOn(mem) && <b>{storedOn(mem)}: </b>}{mem.content || mem.fact || ''}</li>
                  ))}
                </ul>
              </details>
            )}
          </div>
        )}
        {/* The memories recalled for this reply, with their number in the line that opens them.
            The number stood a second time beside the name until 2026-12-21 (Matt: "redundant"). */}
        {!elder && recalled_memories.length > 0 && (
          <div className="recalled-memories-detail">
            <details>
              <summary>View {recalled_memories.length} recalled {recalled_memories.length === 1 ? 'memory' : 'memories'}</summary>
              <ul>
                {recalled_memories.map((mem, idx) => (
                  <li key={idx}>
                    {mem.content || mem.fact || JSON.stringify(mem)}
                  </li>
                ))}
              </ul>
            </details>
          </div>
        )}
        {/* Under a recipe, while the Kitchen kit is on: Save recipe and I made it (RecipeButtons.jsx). */}
        {kitchenOn && !message.isStreaming && typeof content === 'string' && content.length >= 80 && (
          <RecipeButtons text={content} asked={askedBefore} userId={userId} onMadeIt={onMadeIt} />
        )}
        {/* Under a dinner suggestion: one press asks for a different dinner (Matt, 2026-12-17:
            "make it a button that says something else"). App.jsx decides when (utils/dinnerAsk.js). */}
        {onSomethingElse && (
          <div style={{ marginTop: '10px' }}>
            <button type="button" onClick={onSomethingElse} title="Ask for a different dinner"
              style={{ background: 'transparent', border: '1px solid #50fa7b', color: '#50fa7b', borderRadius: '8px', padding: '8px 14px', fontSize: '0.9rem', fontWeight: 'bold', cursor: 'pointer' }}>
              Something else
            </button>
          </div>
        )}
        {/* Under a week of suggested dinners: opens the Kitchen, where each is kept or dropped (2026-12-18). */}
        {onChooseDinners && (
          <div style={{ marginTop: '10px' }}>
            <button type="button" onClick={onChooseDinners} title="Open the Kitchen and keep the dinners you want"
              style={{ background: 'transparent', border: '1px solid #50fa7b', color: '#50fa7b', borderRadius: '8px', padding: '8px 14px', fontSize: '0.9rem', fontWeight: 'bold', cursor: 'pointer' }}>
              Choose your dinners
            </button>
          </div>
        )}
        {actionsVisible && (
        <div className="message-action-row">
          <ActionButton icon={copied ? 'check' : 'copy'} word={copied ? 'Copied' : 'Copy'} label={copied ? 'Copied' : 'Copy message'} onClick={handleCopy} />
          <ActionButton icon="save" word="Save as a document" label="Save this reply as a document" onClick={handleSaveDoc} />
          {onRegenerate && <ActionButton icon="again" word="Regenerate" label="Regenerate last response" onClick={onRegenerate} />}
          {onReport && <ActionButton icon="report" word="Report a problem" label="Report a problem with this reply" onClick={() => onReport(content)} />}
          {/* Reading aloud: the symbol starts it; while it reads, the red Stop keeps its word. */}
          {onSpeak && !isSpeaking && <ActionButton icon="speak" word="Read aloud" label="Read this reply aloud" onClick={onSpeak} />}
          {onSpeak && isSpeaking && (
            <button className="message-action-btn message-stop-btn" onClick={onSpeak} title="Stop reading" aria-label="Stop reading">
              <Icon name="stop" /> Stop
            </button>
          )}
          {/* While this reply is arriving, its Stop is here (2026-11-10). */}
          {onStop && (
            <button
              className="message-action-btn message-stop-btn"
              onClick={onStop}
              title="Stop this reply"
              aria-label="Stop this reply"
            >
              ■ Stop
            </button>
          )}
        </div>
        )}
        {docNote && <div role="status" style={{ fontSize: '0.75rem', color: '#8be9fd', marginTop: '4px', overflowWrap: 'anywhere' }}>{docNote}</div>}
      </div>
    </div>
  );
}
