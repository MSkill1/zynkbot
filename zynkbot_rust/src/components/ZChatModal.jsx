import React, { useState, useEffect, useRef, useCallback } from 'react';
import Icon from './Icon';
import ReactDOM from 'react-dom';
import { invoke } from '@tauri-apps/api/core';
import VoiceButton from './VoiceButton';
import { confirmDialog } from '../utils/confirmDialog';
import ControlsPage from './ControlsPage';
import { attachSelectionPin } from '../utils/selectionPin';

// The poll brings the same list back every three seconds. Keeping the old list then means
// nothing is redrawn and nothing scrolls under a finger that is selecting text.
export const sameMessages = (a, b) => JSON.stringify(a) === JSON.stringify(b);

export default function ZChatModal({
  isOpen,
  onClose,
  apiBaseUrl,
  device,
  currentDeviceId
}) {
  const isAndroid = !!window.AndroidPaths;
  const [messages, setMessages] = useState([]);
  const [input, setInput] = useState('');
  const [isSending, setIsSending] = useState(false);
  const [showEmoticons, setShowEmoticons] = useState(false);
  const [clearActive, setClearActive] = useState(false);
  const [copiedIdx, setCopiedIdx] = useState(null);   // the message whose Copy was just pressed
  const messagesEndRef = useRef(null);
  const messagesContainerRef = useRef(null);
  const userScrolledUpRef = useRef(false);
  const inputRef = useRef(null);

  const insertTranscriptAtCursor = (text) => {
    const el = inputRef.current;
    if (!el) { setInput(v => v ? v + ' ' + text : text); return; }
    const start = el.selectionStart;
    const end = el.selectionEnd;
    const before = input.slice(0, start);
    const after = input.slice(end);
    const joined = before + (before && !before.endsWith(' ') ? ' ' : '') + text + (after && !after.startsWith(' ') ? ' ' : '') + after;
    setInput(joined);
    requestAnimationFrame(() => {
      const pos = (before + (before && !before.endsWith(' ') ? ' ' : '') + text).length + (after && !after.startsWith(' ') ? 1 : 0);
      el.setSelectionRange(pos, pos);
      el.focus();
    });
  };

  // Standard emoji
  const emoticons = [
    '😊', '😢', '😉', '😄', '😛', '😮', '😐',
    '😕', '😎', '🤓', '😈', '😭', '😆', '❤️'
  ];

  // Attach scroll listener when modal opens; reset intent flag each open.
  // Uses [isOpen] deps because the modal returns null when closed — containerRef
  // is only populated after the portal renders, which happens when isOpen becomes true.
  useEffect(() => {
    if (!isOpen) return;
    userScrolledUpRef.current = false;
    const el = messagesContainerRef.current;
    if (!el) return;
    const onScroll = () => {
      userScrolledUpRef.current = el.scrollHeight - el.scrollTop - el.clientHeight > 80;
    };
    el.addEventListener('scroll', onScroll);
    // A selection that runs past the edge of this list took every message with it, as
    // it did in the conversation (KI-184): the same guard, on this list.
    const stopSelectionPin = attachSelectionPin(el);
    return () => { el.removeEventListener('scroll', onScroll); stopSelectionPin(); };
  }, [isOpen]);

  // Auto-scroll to bottom on new messages — but not if the user has scrolled up to read history.
  // The 3-second poll replaces messages on every tick; without this guard it force-scrolls every 3s.
  useEffect(() => {
    if (userScrolledUpRef.current) return;
    // Not while text in the list is selected: the list would move under the selection.
    const sel = document.getSelection ? document.getSelection() : null;
    if (sel && !sel.isCollapsed && messagesContainerRef.current?.contains(sel.anchorNode)) return;
    messagesEndRef.current?.scrollIntoView({ behavior: 'smooth' });
  }, [messages]);

  const copyMessage = async (idx, text) => {
    try {
      await navigator.clipboard.writeText(text || '');
      setCopiedIdx(idx);
      setTimeout(() => setCopiedIdx(cur => (cur === idx ? null : cur)), 2000);
    } catch (error) {
      console.error('[ZChat] Could not copy:', error);
    }
  };

  const fetchMessages = useCallback(async () => {
    if (!device || !currentDeviceId) return;

    try {
      // Note: Tauri converts Rust snake_case params to JS camelCase automatically
      const data = await invoke('zchat_get_messages', {
        deviceId: device.device_id,
        since: null
      });

      if (data.messages) {
        setMessages(prev => (sameMessages(prev, data.messages) ? prev : data.messages));
      }
    } catch (error) {
      console.error('[ZChat] Failed to fetch messages:', error);
    }
  }, [device, currentDeviceId]);

  // Mark all messages from this device as read when chat opens
  const markMessagesAsRead = useCallback(async () => {
    if (!device) return;

    try {
      // Note: Tauri converts Rust snake_case params to JS camelCase automatically
      await invoke('zchat_mark_all_read_from_device', {
        fromDeviceId: device.device_id
      });
    } catch (error) {
      console.debug('[ZChat] Failed to mark messages as read:', error);
    }
  }, [device]);

  // Fetch messages on open
  useEffect(() => {
    if (isOpen && device) {
      fetchMessages();
      markMessagesAsRead(); // Mark as read when opening chat
      // Poll every 3 seconds; mark read each cycle so messages arriving mid-chat are cleared
      const interval = setInterval(() => { fetchMessages(); markMessagesAsRead(); }, 3000);
      return () => clearInterval(interval);
    }
  }, [isOpen, device, fetchMessages, markMessagesAsRead]);

  const handleSend = async () => {
    if (!input.trim() || isSending) return;

    userScrolledUpRef.current = false; // user wants to see their sent message
    setIsSending(true);
    const messageText = input.trim();
    setInput(''); // Clear immediately for responsiveness

    try {
      // Note: Tauri converts Rust snake_case params to JS camelCase automatically
      const data = await invoke('zchat_send_message', {
        toDeviceId: device.device_id,
        messageText: messageText
      });

      if (data.success) {
        // Immediately fetch messages to show sent message
        await fetchMessages();
      } else {
        console.error('[ZChat] Failed to send:', data.error || 'Unknown error');
        // Restore message on failure
        setInput(messageText);
      }
    } catch (error) {
      console.error('[ZChat] Send error:', error);
      // Restore message on failure
      setInput(messageText);
    } finally {
      setIsSending(false);
    }
  };

  const handleClearHistory = async () => {
    if (!await confirmDialog('Clear all chat history with this user?')) return;
    try {
      await invoke('zchat_clear_history', { withDeviceId: device.device_id });
      setMessages([]);
    } catch (error) {
      console.error('[ZChat] Failed to clear history:', error);
    }
  };

  const handleEmoticonClick = (emoticon) => {
    setInput(prev => prev + emoticon);
    setShowEmoticons(false);
  };

  const handleKeyPress = (e) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      handleSend();
    }
  };

  if (!isOpen || !device) return null;

  // Rendered into document.body so a parent container (the ZynkLink panel) cannot clip it.
  // The contents are a column of a fixed height so the message list scrolls on its own
  // (the shell's head and padding take about 110px of the card).
  return ReactDOM.createPortal(
    <ControlsPage
      icon="💬"
      title={`Chat with ${device.device_name}`}
      accent="#8be9fd"
      onClose={onClose}
      closeLabel="Close"
      zIndex={3000}
    >
      {/* The shared page shell (ui-redo, 2026-11-18). */}
      <div style={{ display: 'flex', flexDirection: 'column', height: 'min(600px, calc(92vh - 110px))' }}>
        <div style={{ display: 'flex', justifyContent: 'flex-end', marginBottom: '10px' }}>
          <button
            onClick={handleClearHistory}
            onMouseDown={() => setClearActive(true)}
            onMouseUp={() => setClearActive(false)}
            onMouseLeave={() => setClearActive(false)}
            onTouchStart={() => setClearActive(true)}
            onTouchEnd={() => setClearActive(false)}
            style={{
              background: clearActive ? '#6272a4' : '#44475a',
              color: clearActive ? '#f8f8f2' : '#9aa5c4',
              border: 'none',
              borderRadius: '4px',
              padding: '6px 12px',
              cursor: 'pointer',
              fontSize: '0.85rem',
              transition: 'background 0.1s, color 0.1s'
            }}
            title="Clear chat history"
          >
            <Icon name="trash" /> Clear
          </button>
        </div>

        {/* Messages Area */}
        <div ref={messagesContainerRef} style={{
          flex: 1,
          overflowY: 'auto',
          marginBottom: '15px',
          padding: '10px',
          background: '#282a36',
          borderRadius: '8px',
          border: '1px solid #44475a'
        }}>
          {messages.length === 0 ? (
            <div style={{
              color: '#9aa5c4',
              textAlign: 'center',
              padding: '40px 20px',
              fontSize: '0.9rem'
            }}>
              No messages yet. Start the conversation!
            </div>
          ) : (
            messages.map((msg, idx) => {
              const isSent = msg.from_device_id === currentDeviceId;
              return (
                <div
                  key={idx}
                  style={{
                    display: 'flex',
                    justifyContent: isSent ? 'flex-end' : 'flex-start',
                    marginBottom: '12px'
                  }}
                >
                  <div style={{
                    maxWidth: '70%',
                    padding: '10px 14px',
                    borderRadius: '12px',
                    background: isSent ? '#8be9fd' : '#44475a',
                    color: isSent ? '#282a36' : '#f8f8f2',
                    fontSize: '0.9rem',
                    wordWrap: 'break-word'
                  }}>
                    <div style={{ marginBottom: '4px' }}>
                      {msg.message_text}
                    </div>
                    <div style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: '12px',
                      fontSize: '0.7rem'
                    }}>
                      {/* Copy this one message, as under a message in the conversation (Matt, 2026-12-16). */}
                      <button
                        onClick={() => copyMessage(idx, msg.message_text)}
                        title={copiedIdx === idx ? 'Copied' : 'Copy message'}
                        aria-label={copiedIdx === idx ? 'Copied' : 'Copy message'}
                        style={{
                          background: 'none', border: 'none', color: 'inherit', cursor: 'pointer',
                          padding: '8px', margin: '-8px 0 -8px -8px', opacity: 0.75,
                          display: 'inline-flex', alignItems: 'center', userSelect: 'none', WebkitUserSelect: 'none'
                        }}
                      >
                        <Icon name={copiedIdx === idx ? 'check' : 'copy'} size={16} />
                      </button>
                      <span style={{ opacity: 0.7 }}>
                        {new Date(msg.sent_at).toLocaleTimeString([], {
                          hour: '2-digit',
                          minute: '2-digit'
                        })}
                      </span>
                    </div>
                  </div>
                </div>
              );
            })
          )}
          <div ref={messagesEndRef} />
        </div>

        {/* Emoticons Popup */}
        {showEmoticons && (
          <div style={{
            background: '#282a36',
            border: '1px solid #44475a',
            borderRadius: '8px',
            padding: '10px',
            marginBottom: '10px',
            display: 'grid',
            // KI-018: a fixed 7 columns overflowed on ~360dp phones. At that width the
            // grid gets ~260px of inner space, giving each of 7 columns ~30px against a
            // ~35px min-content button, and `1fr` (= minmax(auto, 1fr)) will not shrink
            // below min-content — so the row ran past the modal. auto-fit reflows to
            // however many columns actually fit (6 at 360dp, 7 above ~390dp).
            gridTemplateColumns: 'repeat(auto-fit, minmax(36px, 1fr))',
            gap: '8px'
          }}>
            {emoticons.map((emo, idx) => (
              <button
                key={idx}
                onClick={() => handleEmoticonClick(emo)}
                style={{
                  background: '#44475a',
                  border: 'none',
                  borderRadius: '4px',
                  padding: '8px',
                  cursor: 'pointer',
                  fontSize: '1.2rem',
                  color: '#f8f8f2',
                  transition: 'all 0.2s'
                }}
                onMouseOver={(e) => e.target.style.background = '#6272a4'}
                onMouseOut={(e) => e.target.style.background = '#44475a'}
              >
                {emo}
              </button>
            ))}
          </div>
        )}

        {/* Input Area */}
        <div style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
          <div style={{ display: 'flex', gap: '8px', alignItems: 'flex-end' }}>
            <button
              onClick={() => setShowEmoticons(!showEmoticons)}
              style={{
                padding: '10px',
                background: '#44475a',
                color: '#f8f8f2',
                border: 'none',
                borderRadius: '6px',
                cursor: 'pointer',
                fontSize: '1.2rem',
                minWidth: '45px',
                height: '45px'
              }}
              title="Toggle emoticons"
            >
              😊
            </button>

            <VoiceButton
              onTranscript={insertTranscriptAtCursor}
              disabled={isSending}
              style={{
                minWidth: '45px',
                minHeight: '45px',
                height: '45px'
              }}
            />

            <input
              ref={inputRef}
              type="text"
              value={input}
              onChange={(e) => setInput(e.target.value)}
              onKeyPress={handleKeyPress}
              placeholder="Type a message..."
              disabled={isSending}
              style={{
                flex: 1,
                padding: '12px',
                background: '#282a36',
                border: '1px solid #44475a',
                borderRadius: '6px',
                color: '#f8f8f2',
                fontSize: '0.95rem',
                outline: 'none'
              }}
            />

            {!isAndroid && (
              <button
                onClick={handleSend}
                disabled={isSending || !input.trim()}
                style={{
                  padding: '12px 20px',
                  background: isSending || !input.trim() ? '#44475a' : '#50fa7b',
                  color: isSending || !input.trim() ? '#6272a4' : '#282a36',
                  border: 'none',
                  borderRadius: '6px',
                  cursor: isSending || !input.trim() ? 'not-allowed' : 'pointer',
                  fontWeight: 'bold',
                  fontSize: '0.95rem',
                  minWidth: '80px',
                  height: '45px'
                }}
              >
                {isSending ? '...' : 'Send'}
              </button>
            )}
          </div>

          {isAndroid && (
            <button
              onClick={handleSend}
              disabled={isSending || !input.trim()}
              style={{
                width: '100%',
                padding: '12px',
                background: isSending || !input.trim() ? '#44475a' : '#50fa7b',
                color: isSending || !input.trim() ? '#6272a4' : '#282a36',
                border: 'none',
                borderRadius: '6px',
                cursor: isSending || !input.trim() ? 'not-allowed' : 'pointer',
                fontWeight: 'bold',
                fontSize: '0.95rem',
                height: '45px'
              }}
            >
              {isSending ? '...' : '➤ Send'}
            </button>
          )}
        </div>
      </div>
    </ControlsPage>,
    document.body
  );
}
