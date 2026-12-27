import React, { useState, useEffect, useCallback, useRef } from "react";
import Icon from './Icon';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import MemoryReportModal from './MemoryReportModal';
import MemoryGraphModal from "./MemoryGraphModal";
import CloudBackupSettings from "./CloudBackupSettings";
import ControlsPage from "./ControlsPage";
import "../styles/MemoryManagerModal.css";
import { confirmDialog } from '../utils/confirmDialog';
import { suggestPassphrase } from '../utils/passphraseWords';

// Auto-masks MM/DD/YYYY input and converts to YYYY-MM-DD for the filter
function maskDate(value) {
  const digits = value.replace(/\D/g, '').substring(0, 8);
  if (digits.length <= 2) return digits;
  if (digits.length <= 4) return `${digits.substring(0, 2)}/${digits.substring(2)}`;
  return `${digits.substring(0, 2)}/${digits.substring(2, 4)}/${digits.substring(4)}`;
}
function displayToISO(display) {
  const m = display.match(/^(\d{2})\/(\d{2})\/(\d{4})$/);
  if (!m) return '';
  return `${m[3]}-${m[1]}-${m[2]}`;
}

// Canonical namespace list mirrors nlp_enhancer.rs detect_namespace() patterns
const CANONICAL_NAMESPACES = [
  'personal', 'work', 'career', 'health', 'family', 'education',
  'technology', 'science', 'philosophy', 'politics', 'travel',
  'achievements', 'biography', 'kitchen', 'hobbies', 'grocery'
];

// Facts that came from one message share its text in original_text (call 2 stores one
// memory per fact, 2026-10-24). The list shows them as one card per message under a day
// header, so a couple of hundred facts read as the conversations they came from instead
// of a pile of fragments (Matt, 2026-10-26). Same key as the prompt builder uses.
function groupByDay(list) {
  const normalise = (t) => t.split(/\s+/).join(' ').toLowerCase();
  const days = [];
  for (const mem of list) {
    const d = new Date(mem.created_at);
    const dayKey = isNaN(d) ? 'unknown' : d.toDateString();
    let day = days.length && days[days.length - 1].key === dayKey ? days[days.length - 1] : null;
    if (!day) { day = { key: dayKey, date: d, groups: [] }; days.push(day); }
    const said = (mem.original_text || '').trim();
    const gkey = said ? normalise(said) : `id:${mem.id}`;
    let group = said ? day.groups.find(g => g.key === gkey) : null;
    if (!group) { group = { key: gkey, said, items: [] }; day.groups.push(group); }
    group.items.push(mem);
  }
  return days;
}
function dayLabel(date) {
  if (isNaN(date)) return '';
  return date.toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric', year: 'numeric' });
}
function oneLine(text, max) {
  const t = text.split(/\s+/).join(' ');
  return t.length > max ? t.substring(0, max).trimEnd() + '…' : t;
}

export default function MemoryManagerModal({ isOpen, onClose, userId, onMemoriesChanged, onOpenConversation, reloadKey = 0 }) {
  // On the on-device model, memories arrive minutes after the reply (the phone's queue,
  // 2026-10-24); the header says so. Read when the window opens.
  const onDeviceModel = (() => { try { return (localStorage.getItem('zynkbot_preferred_model') || '').endsWith('.gguf'); } catch (_) { return false; } })();
  const onDeviceNote = 'With the on-device model, new memories can take a few minutes to appear.';
  const [memories, setMemories] = useState([]);
  const [selectedMemory, setSelectedMemory] = useState(null);
  // Whether the conversation the opened memory came from still exists (see below).
  const [hasConversation, setHasConversation] = useState(false);
  const [relationships, setRelationships] = useState([]);
  const [isLoading, setIsLoading] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [filterNamespace, setFilterNamespace] = useState("all");
  const [namespaces, setNamespaces] = useState(CANONICAL_NAMESPACES);
  const [showGraphModal, setShowGraphModal] = useState(false);
  const [filterEventType, setFilterEventType] = useState("all");
  const [filterDateFrom, setFilterDateFrom] = useState("");
  const [filterDateTo, setFilterDateTo] = useState("");
  const [dateFromDisplay, setDateFromDisplay] = useState("");
  const [dateToDisplay, setDateToDisplay] = useState("");
  const [isEditing, setIsEditing] = useState(false);
  const [backupStatus, setBackupStatus] = useState(null); // null | 'busy' | 'ok' | 'error'
  const [showStorage, setShowStorage] = useState(false); // backup storage details, folded under the header
  const [openSaid, setOpenSaid] = useState(() => new Set()); // message groups whose full text is shown (tap the quote)
  const toggleSaid = (key) => setOpenSaid(prev => { const n = new Set(prev); if (n.has(key)) n.delete(key); else n.add(key); return n; });
  const [backupMsg, setBackupMsg] = useState('');
  // One timer for the line under the buttons, so a newer message is never wiped by an older
  // message's timer. A result stays twenty seconds; a refusal stays two minutes, long enough
  // to read and act on (2026-12-09: the wrong-key message at Restore says where to tap).
  const msgTimer = useRef(null);
  const clearMsgAfter = (ms) => {
    if (msgTimer.current) clearTimeout(msgTimer.current);
    msgTimer.current = setTimeout(() => { msgTimer.current = null; setBackupStatus(null); setBackupMsg(''); }, ms);
  };
  useEffect(() => () => { if (msgTimer.current) clearTimeout(msgTimer.current); }, []);
  const [keyStatus, setKeyStatus] = useState(null); // null | { key: string, acknowledged: boolean }
  const [showKeySaveModal, setShowKeySaveModal] = useState(false);
  const [keyCopied, setKeyCopied] = useState(false);
  const [passphraseMode, setPassphraseMode] = useState(false);
  const [passphraseInput, setPassphraseInput] = useState('');
  const [passphraseConfirm, setPassphraseConfirm] = useState('');
  const [passphraseStatus, setPassphraseStatus] = useState('');
  // "Suggest one" (2026-12-09): five everyday words offered as a passphrase, on show in
  // plain text because the boxes hide what they hold. '' until the link is pressed.
  // suggestionKey is '' while the words are only an offer; once they have been set as the
  // passphrase it is the key they made. makingKey counts the presses on Set Passphrase
  // still waiting for their key: the three links wait meanwhile, so the words on show
  // cannot be swapped, or put in the boxes, while a key is on its way.
  const [suggestion, setSuggestion] = useState('');
  const [suggestionKey, setSuggestionKey] = useState('');
  const [makingKey, setMakingKey] = useState(0);
  // "I have a saved key" (KI-157): the long key, kept somewhere safe, typed back into a new device.
  const [savedMode, setSavedMode] = useState(false);
  const [savedInput, setSavedInput] = useState('');
  const [savedStatus, setSavedStatus] = useState('');
  const [pendingBackup, setPendingBackup] = useState(false);
  const [showReport, setShowReport] = useState(false);
  const [reportSection, setReportSection] = useState(''); // section to open when About me is reopened from the tag banner (2026-09-09: no way back after tapping a tag)
  const [cameFromReport, setCameFromReport] = useState(false); // Back from a memory opened via About me returns to About me
  const [tagFilter, setTagFilter] = useState(''); // set when a tag was tapped in About me; shown as a banner over the list
  // The ✕ steps back before it closes (Matt, 2026-11-18): on a memory opened from About me
  // it returns to About me, which is what a reflex tap means there; on the phone's memory
  // detail it does what Back does; only from the list does it close the Memory Manager.
  const closeOrBack = () => {
    if (selectedMemory && (cameFromReport || isMobile)) {
      setSelectedMemory(null); setIsEditing(false);
      if (cameFromReport) { setCameFromReport(false); setShowReport(true); }
      return;
    }
    onClose();
  };
  // Reopening starts fresh (Matt, 2026-11-18): a Memory Manager closed by accident deep
  // inside About me came back on that screen; now it forgets its place when it closes.
  useEffect(() => {
    if (isOpen) return;
    setSelectedMemory(null); setIsEditing(false); setShowReport(false); setReportSection('');
    setCameFromReport(false); setTagFilter(''); setSearchQuery(''); setShowGraphModal(false);
  }, [isOpen]);
  const [onlyRequested, setOnlyRequested] = useState(false); // "Remembered on request": only memories stored with "Remember: ..."

  // True while this device is signed in to Zynk Backup (ZynkBackupPanel): a passphrase is
  // then made with the account's own salt and is at least four words (zynk_backup.rs).
  // Asked for when the window opens, told by the Storage panel when a person signs in or
  // out there, and asked for again whenever the key window opens (in the trial of
  // 2026-12-09 the key window still spoke of "min 8 characters" after signing in).
  const [zynkOn, setZynkOn] = useState(false);
  // Changes after every backup or restore that was tried, so the Storage panel asks Zynk
  // Backup again what the account holds.
  const [backupStamp, setBackupStamp] = useState(0);
  const loadKeyStatus = async () => {
    try {
      const status = await invoke('get_backup_key_status');
      setKeyStatus(status);
    } catch (_) {}
    try { setZynkOn(Boolean((await invoke('get_r2_config_status'))?.zynk)); } catch (_) {}
  };
  useEffect(() => {
    if (!showKeySaveModal) return;
    invoke('get_r2_config_status').then((r) => setZynkOn(Boolean(r?.zynk))).catch(() => {});
  }, [showKeySaveModal]);
  // Where no backup storage is arranged, Backup and Restore say what to do about it. Where
  // Zynk Backup is offered the sentence names it alone (Matt, 2026-12-09: no reference to
  // another way; since 2026-12-21 the Storage panel offers no other way either).
  const notSetUp = (r2) => (r2?.offered
    ? 'Cloud backup is not set up on this device. Tap Storage above, then sign in to Zynk Backup.'
    : 'Cloud backup is not set up on this device. Tap Storage above and add the storage details.');

  const handleCopyKeyFromModal = async () => {
    if (!keyStatus?.key) return;
    try {
      await navigator.clipboard.writeText(keyStatus.key);
      setKeyCopied(true);
    } catch (_) {}
  };

  // "Suggest one" and "Another": five new words on show, and both boxes empty. The boxes
  // hide what they hold, so Set Passphrase stays off until the person presses "Use it" or
  // types again: it cannot take words that were swapped away, or a sentence typed before,
  // while the words on show are the ones being written down.
  const handleSuggest = () => {
    setSuggestion(suggestPassphrase()); setSuggestionKey('');
    setPassphraseInput(''); setPassphraseConfirm(''); setPassphraseStatus('');
  };
  // "Use it": the words on show go into both boxes, and stay on show to be copied down.
  const handleUseSuggestion = () => {
    setPassphraseInput(suggestion); setPassphraseConfirm(suggestion); setPassphraseStatus('');
  };

  const handleSetPassphrase = async () => {
    if (passphraseInput.trim().length < 8) {
      setPassphraseStatus('Passphrase must be at least 8 characters.');
      return;
    }
    if (passphraseInput !== passphraseConfirm) {
      setPassphraseStatus('Passphrases do not match.');
      return;
    }
    setPassphraseStatus('Deriving key…');
    setMakingKey((n) => n + 1);
    try {
      const derivedKey = await invoke('derive_key_from_passphrase', { passphrase: passphraseInput });
      setKeyStatus({ key: derivedKey, acknowledged: true });
      setPassphraseStatus('');
      setKeyCopied(true); // counts as confirmed
      // Were these the suggested words? Then they are the passphrase now, and the words on
      // show from here on. That holds also when the window was closed meanwhile (Cancel
      // does not stop a key on its way, and never did): the words then wait for the next
      // visit, or the passphrase now in force would be one nobody saw as set.
      // Any other passphrase takes the suggestion off the screen: after Set Passphrase the
      // only words a person is told to write down are the ones that were set.
      if (passphraseInput === suggestion) { setSuggestion(passphraseInput); setSuggestionKey(derivedKey); }
      else { setSuggestion(''); setSuggestionKey(''); }
    } catch (err) {
      setPassphraseStatus(String(err));
    } finally {
      setMakingKey((n) => n - 1);
    }
  };

  const handleUseSavedKey = async () => {
    setSavedStatus('');
    try {
      const key = await invoke('use_saved_backup_key', { key: savedInput });
      setKeyStatus({ key, acknowledged: true });
      setKeyCopied(true); // counts as confirmed
      setSavedInput('');
      setSavedStatus('ok');
    } catch (err) {
      setSavedStatus(String(err));
    }
  };

  const handleConfirmKeySaved = async () => {
    try {
      await invoke('acknowledge_backup_key');
      setKeyStatus(prev => prev ? { ...prev, acknowledged: true } : prev);
    } catch (_) {}
    setShowKeySaveModal(false);
    setKeyCopied(false);
    setPassphraseMode(false);
    setPassphraseInput('');
    setPassphraseConfirm(''); setSavedMode(false); setSavedInput(''); setSavedStatus('');
    setSuggestion(''); setSuggestionKey('');
    if (pendingBackup) {
      setPendingBackup(false);
      doBackup();
    }
  };

  const doBackup = async () => {
    setBackupStatus('busy'); setBackupMsg('Backing up…');
    let refused = false;
    try {
      // Nowhere to put it: say so in plain words (until 2026-12-09 this was "R2 backup not
      // configured — add R2_ENDPOINT in Settings → API Keys", a place that no longer has it).
      const r2 = await invoke('get_r2_config_status');
      if (r2 && r2.configured === false) {
        setBackupStatus('error'); setBackupMsg(notSetUp(r2));
        clearMsgAfter(20000);
        return;
      }
      const res = await invoke('backup_memories_to_r2', { userId });
      setBackupStatus('ok'); setBackupMsg(res.message);
    } catch (err) { refused = true; setBackupStatus('error'); setBackupMsg(String(err)); }
    setBackupStamp((n) => n + 1);
    // The line with the counts stays long enough to be read (it was gone in four seconds;
    // tester Mike, beta 2, did not see the links in it: KI-139).
    clearMsgAfter(refused ? 120000 : 20000);
  };

  const handleBackup = async () => {
    if (!keyStatus?.acknowledged) {
      setPendingBackup(true);
      setShowKeySaveModal(true);
      return;
    }
    doBackup();
  };

  // Restore means one thing: bring back the memories and history from the most recent
  // cloud backup. It has nothing to do with adding a device — a fresh install, reinstall
  // or new phone, pairs with a code and receives everything from its peers (Matt,
  // 2026-10-07, KI-092). The "Which device is this?" picker that briefly lived here is gone.
  const doRestoreData = async () => {
    const res = await invoke('restore_memories_from_r2', { userId });
    fetchMemories();
    return res;
  };
  const handleRestore = async () => {
    setBackupStatus('busy'); setBackupMsg('Checking the backup…');
    try {
      const r2 = await invoke('get_r2_config_status');
      if (!r2?.configured) {
        setBackupStatus('error');
        setBackupMsg(`${notSetUp(r2)} Or pair this device with one that has your memories.`);
        clearMsgAfter(20000);
        return;
      }
      if (!await confirmDialog('Restore memories from your most recent cloud backup? Memories already on this device are skipped, and anything deleted since the backup stays deleted.')) { setBackupStatus(null); setBackupMsg(''); return; }
      setBackupMsg('Restoring…');
      const res = await doRestoreData();
      setBackupStatus('ok'); setBackupMsg(res.message);
      clearMsgAfter(20000);
    } catch (err) {
      // A key that does not open the backup is answered with where to tap (backup.rs,
      // WRONG_KEY): it stays while the person goes to Storage and the key window.
      setBackupStatus('error'); setBackupMsg(String(err));
      clearMsgAfter(120000);
    }
    setBackupStamp((n) => n + 1);
  };

  const handleCopyKey = async () => {
    try {
      const status = await invoke('get_backup_key_status');
      setKeyStatus(status);
      setKeyCopied(false);
      setPassphraseMode(false);
      setPassphraseInput('');
      setPassphraseConfirm(''); setSavedMode(false); setSavedInput(''); setSavedStatus('');
      setShowKeySaveModal(true);
    } catch (err) { setBackupStatus('error'); setBackupMsg('Could not load key: ' + String(err)); clearMsgAfter(20000); }
    // (Until 2026-12-09 a timer ran here whether or not anything failed, and wiped whatever
    // message stood under the buttons five seconds after the key window was opened.)
  };
  const [editFormData, setEditFormData] = useState({
    title: '',
    content: '',
    namespace: 'personal'
  });
  const [selectedMemoryIds, setSelectedMemoryIds] = useState([]);
  const [selectAll, setSelectAll] = useState(false);
  const [isMobile, setIsMobile] = useState(() => typeof window !== 'undefined' && window.innerWidth <= 768);

  useEffect(() => {
    const onResize = () => setIsMobile(window.innerWidth <= 768);
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, []);

  // Fetch all memories for this user
  const fetchMemories = useCallback(async (quiet) => {
    // `quiet`: the list is already on the screen and is loaded again in place.
    if (quiet !== true) setIsLoading(true);
    try {
      const result = await invoke('list_memories', {
        userId: userId,
        sessionId: null,
        namespace: filterNamespace === "all" ? null : filterNamespace,
        eventType: filterEventType === "all" ? null : filterEventType,
        dateFrom: filterDateFrom || null,
        dateTo: filterDateTo || null
      });
      console.log('Fetched memories:', result);
      // KI-059: the "Remembered on request" filter reads mem.requested, which this
      // fetch never set (only the sidebar list asked for the ids), so it matched nothing.
      let requestedIds = new Set();
      try { requestedIds = new Set(await invoke('list_requested_memory_ids', { userId })); } catch (_) {}
      const fresh = (result || []).map(m => ({ ...m, requested: requestedIds.has(m.id) }));
      setMemories(fresh);
      // The opened memory shows its new state too, for example "replaced".
      if (quiet === true) setSelectedMemory(prev => (prev && fresh.find(m => m.id === prev.id)) || prev);
    } catch (error) {
      console.error('Failed to fetch memories:', error);
      alert(`Error fetching memories: ${error}`);
    } finally {
      setIsLoading(false);
    }
  }, [userId, filterNamespace, filterEventType, filterDateFrom, filterDateTo]);

  // Fetch all distinct namespaces
  const fetchNamespaces = useCallback(async () => {
    try {
      const result = await invoke('get_namespaces', {
        userId: userId
      });
      console.log('Fetched namespaces:', result.namespaces);
      // Extract namespace strings from objects [{namespace: "personal", count: 5}]
      const namespaceStrings = (result.namespaces || []).map(ns =>
        typeof ns === 'string' ? ns : ns.namespace
      );
      // Merge DB namespaces with canonical list, preserving order, adding any novel ones at end
      const merged = [
        ...CANONICAL_NAMESPACES,
        ...namespaceStrings.filter(ns => !CANONICAL_NAMESPACES.includes(ns))
      ];
      setNamespaces(merged);
    } catch (error) {
      console.error('Failed to fetch namespaces:', error);
      // Keep default namespaces on error
    }
  }, [userId]);

  // Fetch relationships for selected memory
  const fetchRelationships = async (memoryId) => {
    console.log('[MemoryManagerModal] fetchRelationships called for memory:', memoryId);
    try {
      console.log('[MemoryManagerModal] Invoking get_memory_links...');
      const result = await invoke('get_memory_links', {
        memoryId: memoryId
      });
      console.log('[MemoryManagerModal] Raw result from get_memory_links:', result);

      // Extract links array - now includes full memory details from backend
      const links = result.links || [];
      console.log('[MemoryManagerModal] Extracted links with embedded memory details:', links);
      console.log('[MemoryManagerModal] Number of links:', links.length);

      // Add direction field based on whether this memory is source or target
      const transformedLinks = links.map((link) => {
        const isOutgoing = link.source_memory_id === memoryId;

        return {
          ...link,
          direction: isOutgoing ? 'outgoing' : 'incoming',
          // related_memory_id and related_memory are already included from backend
        };
      });

      console.log('[MemoryManagerModal] Transformed links with direction:', transformedLinks);
      setRelationships(transformedLinks);
    } catch (error) {
      console.error('[MemoryManagerModal] ERROR fetching relationships:', error);
      setRelationships([]);
    }
  };

  // Load memories, namespaces, and backup key status when modal opens
  useEffect(() => {
    if (isOpen) {
      fetchMemories();
      fetchNamespaces();
      loadKeyStatus();
    }
  }, [isOpen, fetchMemories, fetchNamespaces]);

  // The app says the memories changed while this window is open: a card about two
  // memories that contradict each other was answered, or memories arrived from a paired
  // device. Until 2026-12-26 the list stayed as it was until the window was closed and
  // opened again (Matt that day: "I agree with number 4").
  useEffect(() => {
    if (isOpen && reloadKey > 0) fetchMemories(true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [reloadKey]);

  // "Open conversation" is offered only for a memory whose conversation still exists. A
  // memory of the Einstein demo never had one, and the button answered "That conversation
  // has been deleted" (Matt, 2026-12-26: "No such button on a memory that has no
  // conversation.").
  useEffect(() => {
    let current = true;
    setHasConversation(false);
    if (selectedMemory?.id != null && selectedMemory.session_id) {
      invoke('find_memory_source', { memoryId: selectedMemory.id })
        .then((src) => { if (current) setHasConversation(!!(src && src.session_id && src.session_exists)); })
        .catch(() => {});
    }
    return () => { current = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectedMemory?.id]);

  // Keys pushed from a paired device land while the app is running: the backend
  // installs them and emits these events. Without listening, this modal kept the
  // key status it loaded on mount and showed the "set up your backup key" prompt
  // until an app restart, even though backup.key and the R2 credentials were
  // already on disk (OnePlus, 2026-09-11).
  useEffect(() => {
    const unsubs = [];
    (async () => {
      unsubs.push(await listen('backup-key-updated', () => loadKeyStatus()));
      unsubs.push(await listen('api-keys-updated', () => loadKeyStatus()));
    })();
    return () => { unsubs.forEach((u) => u()); };
  }, []);

  // Load relationships when memory is selected
  useEffect(() => {
    if (selectedMemory) {
      fetchRelationships(selectedMemory.id);
    } else {
      setRelationships([]);
    }
  }, [selectedMemory]);

  // Exit edit mode when a new memory is selected
  useEffect(() => {
    if (isEditing) {
      setIsEditing(false);
      setEditFormData({
        title: '',
        content: '',
        namespace: 'personal'
      });
    }
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectedMemory?.id]); // Only trigger when memory ID changes, not when isEditing changes

  // Delete memory
  const handleDelete = async (memoryId) => {
    if (!await confirmDialog('Are you sure you want to delete this memory?')) {
      return;
    }

    try {
      await invoke('delete_memory', { memoryId });
      // Refresh list
      await fetchMemories();
      // Clear selection if deleted memory was selected
      if (selectedMemory && selectedMemory.id === memoryId) {
        setSelectedMemory(null);
      }
      // No success alert - the memory disappearing from the list is confirmation enough

      // Trigger refresh in parent component (Recent Memories)
      if (onMemoriesChanged) {
        onMemoriesChanged();
      }
    } catch (error) {
      console.error('Failed to delete memory:', error);
      alert(`Error deleting memory: ${error}`);
    }
  };

  // Delete relationship
  // A replaced memory becomes current again; both memories then stand (2026-10-23).
  const handleMakeCurrent = async (memoryId) => {
    try {
      await invoke('restore_memory', { memoryId });
      await fetchMemories();
      setSelectedMemory(prev => (prev && prev.id === memoryId) ? { ...prev, temporal_status: null } : prev);
      if (onMemoriesChanged) {
        onMemoriesChanged();
      }
    } catch (error) {
      console.error('Failed to restore memory:', error);
      alert(`Error restoring memory: ${error}`);
    }
  };

  // A passing fact (an errand, a parking level, a trip) expires two weeks after its day
  // and leaves recall; it stays here with a Keep button (2026-10-26).
  const expiryDate = (mem) => {
    if (!mem || !mem.expires_at) return null;
    const d = new Date(String(mem.expires_at).replace(' UTC', 'Z').replace(' ', 'T'));
    return isNaN(d.getTime()) ? null : d;
  };
  const passingState = (mem) => {
    const d = expiryDate(mem);
    if (!d) return null;
    return d.getTime() < Date.now() ? 'expired' : 'passing';
  };
  const passingText = (mem) => {
    const d = expiryDate(mem);
    if (!d) return '';
    return passingState(mem) === 'expired'
      ? `a passing fact; expired on ${d.toLocaleDateString()} and left out of recall.`
      : `a passing fact; leaves recall after ${d.toLocaleDateString()}.`;
  };
  const handleKeep = async (memoryId) => {
    try {
      await invoke('keep_memory', { memoryId });
      await fetchMemories();
      setSelectedMemory(prev => (prev && prev.id === memoryId) ? { ...prev, expires_at: null, is_ephemeral: false } : prev);
      if (onMemoriesChanged) onMemoriesChanged();
    } catch (error) {
      console.error('Failed to keep memory:', error);
      alert(`Error keeping memory: ${error}`);
    }
  };

  const handleDeleteRelationship = async (linkId) => {
    if (!await confirmDialog('Are you sure you want to delete this relationship?')) {
      return;
    }

    try {
      await invoke('delete_memory_link', { linkId });
      // Refresh relationships
      if (selectedMemory) {
        await fetchRelationships(selectedMemory.id);
      }
      // No success alert - the relationship disappearing from the list is confirmation enough
    } catch (error) {
      console.error('Failed to delete relationship:', error);
      alert(`Error deleting relationship: ${error}`);
    }
  };

  // Toggle individual memory selection
  const toggleMemorySelection = (memoryId) => {
    setSelectedMemoryIds(prev => {
      if (prev.includes(memoryId)) {
        return prev.filter(id => id !== memoryId);
      } else {
        return [...prev, memoryId];
      }
    });
  };

  // The search box (2026-12-19). A changed search drops every check mark, so what Delete
  // removes is always what the list shows: until then, memories checked under one search
  // stayed checked, out of sight, under the next.
  const changeSearch = (text) => { setSearchQuery(text); setTagFilter(''); setSelectedMemoryIds([]); setSelectAll(false); };
  // How to forget a whole subject, said under the search box (Matt, 2026-12-19: "add select
  // all to the memory manager with a little explanation. You could search all for something
  // like your keto diet to get rid of it"). `how` names the delete button of the layout.
  const forgetHint = (how) => (
    <div style={{ color: '#9aa5c4', fontSize: '0.8rem', lineHeight: 1.4, margin: '0 0 8px' }}>
      To forget a whole subject, search for a word (keto, for example), check Select All, then {how}.
    </div>
  );

  // Toggle select all
  const handleSelectAll = () => {
    if (selectAll) {
      setSelectedMemoryIds([]);
      setSelectAll(false);
    } else {
      const allIds = filteredMemories.map(m => m.id);
      setSelectedMemoryIds(allIds);
      setSelectAll(true);
    }
  };

  // Bulk delete selected memories
  const handleBulkDelete = async () => {
    if (selectedMemoryIds.length === 0) {
      return;
    }

    const count = selectedMemoryIds.length;
    if (!await confirmDialog(`Are you sure you want to delete ${count} ${count === 1 ? 'memory' : 'memories'}?`)) {
      return;
    }

    try {
      // Delete all selected memories
      for (const memoryId of selectedMemoryIds) {
        await invoke('delete_memory', { memoryId });
      }

      // Refresh list
      await fetchMemories();

      // Clear selections
      setSelectedMemoryIds([]);
      setSelectAll(false);

      // Clear detail view if selected memory was deleted
      if (selectedMemory && selectedMemoryIds.includes(selectedMemory.id)) {
        setSelectedMemory(null);
      }

      // Trigger refresh in parent component
      if (onMemoriesChanged) {
        onMemoriesChanged();
      }
    } catch (error) {
      console.error('Failed to delete memories:', error);
      alert(`Error deleting memories: ${error}`);
    }
  };

  const handleUpdateRelationType = async (linkId, newRelationType) => {
    try {
      await invoke('update_memory_link', {
        linkId,
        relationType: newRelationType,
        strength: null,
        notes: null
      });

      // Refresh relationships
      if (selectedMemory) {
        await fetchRelationships(selectedMemory.id);
      }
    } catch (error) {
      console.error('Failed to update relationship:', error);
      alert(`Error updating relationship: ${error}`);
    }
  };

  // Start editing a memory
  const handleStartEdit = (memory) => {
    console.log('[MemoryManager] Starting edit mode for memory:', memory.id);
    setIsEditing(true);
    setEditFormData({
      title: memory.title || '',
      content: memory.content || '',
      namespace: memory.namespace || 'personal',
      original: memory.original_text || ''
    });
    console.log('[MemoryManager] Edit mode enabled, form data set');
  };

  // Cancel editing
  const handleCancelEdit = () => {
    setIsEditing(false);
    setEditFormData({
      title: '',
      content: '',
      namespace: 'personal'
    });
  };

  // Save edited memory
  const handleSaveEdit = async () => {
    if (!selectedMemory) {
      console.error('[Save] No memory selected');
      alert('No memory selected to save');
      return;
    }

    console.log('[Save] Saving memory:', selectedMemory.id);
    console.log('[Save] Edit form data:', editFormData);

    try {
      console.log('[Save] Sending update request with data:', editFormData);

      await invoke('update_memory', {
        memoryId: selectedMemory.id,
        title: editFormData.title || null,
        content: editFormData.content,
        namespace: editFormData.namespace
      });

      console.log('[Save] Update successful');

      // "What you said" is shared by every fact from that message; the command rewrites all of them.
      const newOriginal = (editFormData.original || '').trim();
      if (newOriginal !== (selectedMemory.original_text || '').trim()) {
        await invoke('update_memory_original_text', { memoryId: selectedMemory.id, originalText: newOriginal });
      }

      // Update the selected memory locally with the new data
      setSelectedMemory({
        ...selectedMemory,
        title: editFormData.title || null,
        content: editFormData.content,
        namespace: editFormData.namespace,
        original_text: newOriginal || null
      });

      // Exit edit mode
      setIsEditing(false);

      // Refresh memories list in background
      fetchMemories();

      // Trigger refresh in parent component
      if (onMemoriesChanged) {
        onMemoriesChanged();
      }
    } catch (error) {
      console.error('[Save] Failed to update memory:', error);
      const errorMessage = typeof error === 'string' ? error : (error.message || 'Unknown error');
      alert(`Error updating memory: ${errorMessage}`);
    }
  };

  // Clear all memories for this user
  const handleClearAllMemories = async () => {
    // Double confirmation with strong warning
    const firstConfirm = await confirmDialog(
      '⚠️ WARNING: This will DELETE ALL memories for this user!\n\n' +
      'They are deleted on your paired devices too, and a backup will not bring them back.\n\n' +
      'This includes:\n' +
      '- All memory content\n' +
      '- All relationships/links\n' +
      '- All embeddings\n\n' +
      'This action CANNOT be undone!\n\n' +
      'Are you sure you want to continue?'
    );

    if (!firstConfirm) {
      return;
    }

    // Second confirmation - make them type to confirm
    const secondConfirm = await confirmDialog(
      '⚠️ FINAL CONFIRMATION ⚠️\n\n' +
      'You are about to permanently delete ALL memories.\n\n' +
      'Click OK to proceed with deletion, or Cancel to abort.'
    );

    if (!secondConfirm) {
      return;
    }

    try {
      const result = await invoke('clear_all_memories', {
        userId: userId
      });

      const clearHistory = await confirmDialog(
        `Cleared ${result.deleted_count} memories.\n\nWould you also like to clear your conversation history for a complete fresh start?`
      );
      if (clearHistory) {
        await invoke('clear_conversation_history', { userId });
      }

      // Refresh the memory list
      await fetchMemories();
      setSelectedMemory(null);
      setRelationships([]);

      // Trigger refresh in parent component (Recent Memories)
      if (onMemoriesChanged) {
        onMemoriesChanged();
      }
    } catch (error) {
      console.error('Failed to clear memories:', error);
      alert(`Error clearing memories: ${error}`);
    }
  };

  // Filter memories by search query
  // Tags count as searchable text: "#keto" or "keto" both find a memory tagged keto,
  // which is what tapping a tag in the About-me report does.
  const filteredMemories = memories.filter(mem => (!onlyRequested || mem.requested) && (
    mem.content.toLowerCase().includes(searchQuery.toLowerCase()) ||
    (mem.title && mem.title.toLowerCase().includes(searchQuery.toLowerCase())) ||
    (mem.tags && searchQuery && mem.tags.toLowerCase().includes(searchQuery.toLowerCase().replace(/^#/, '')))
  ));
  const groupedDays = groupByDay(filteredMemories);
  const requestedToggle = (
    <label style={{ display: 'flex', alignItems: 'center', gap: '6px', fontSize: '0.85rem', color: '#bd93f9', cursor: 'pointer', margin: '0 0 8px 0' }}
      title='Only memories you stored with "Remember this" or "Remember:" (typed or spoken)'>
      <input type="checkbox" checked={onlyRequested} onChange={(e) => setOnlyRequested(e.target.checked)} />
      Remembered on request
    </label>
  );

  if (!isOpen) return null;

  // ── Key Save window ────────────────────────────────────────────────────────
  // Cancel and the shell's ✕ do the same thing; a tap outside does nothing, the user
  // must answer. It sits over the Memory Manager (2000) and the map (2500).
  const closeKeySave = () => { setShowKeySaveModal(false); setPendingBackup(false); setKeyCopied(false); setPassphraseMode(false); setPassphraseInput(''); setPassphraseConfirm(''); setSavedMode(false); setSavedInput(''); setSavedStatus(''); setSuggestion(''); setSuggestionKey(''); };
  // Words that were set as the passphrase lose "Use it" and "Another", so they cannot be
  // swapped for others that were not set. They are on show only while the key in force is
  // the one they made: if another key takes over (a saved key, one from a paired device)
  // they leave the screen, because the line under them says to write them down.
  const suggestionSet = Boolean(suggestionKey);
  const suggestionOnShow = Boolean(suggestion) && (!suggestionSet || keyStatus?.key === suggestionKey);
  const suggestWaits = makingKey > 0;
  const suggestLink = { background: 'none', border: 'none', padding: '4px 0', cursor: suggestWaits ? 'not-allowed' : 'pointer', color: '#bd93f9', fontSize: '0.8rem', textDecoration: 'underline', opacity: suggestWaits ? 0.5 : 1 };
  const KeySaveModal = showKeySaveModal ? (
    /* The shared page shell (ui-redo, 2026-11-18). */
    <ControlsPage icon="⚠️" title="Save your backup key" accent="#ffb86c" onClose={closeKeySave}
      zIndex={2600} size="small" dismissOnOutside={false} closeLabel="Close">
        <p style={{ color: '#9aa5c4', fontSize: '0.85rem', margin: '0 0 16px', lineHeight: 1.5 }}>
          Your memories are encrypted client-side — Zynkbot never sees your key.
          If you lose this device without saving the key, your backup cannot be recovered.
        </p>

        {savedMode ? (
          <>
            <div data-testid="saved-key-how" style={{ color: '#9aa5c4', fontSize: '0.83rem', margin: '0 0 12px', lineHeight: 1.5 }}>
              <p style={{ margin: '0 0 8px' }}>This is for a new device, when no other device of yours is left to pair with. Paste or type the long key you saved from an earlier device: 64 characters, the digits 0 to 9 and the letters a to f.</p>
              <p style={{ margin: 0 }}>It becomes this device's key, in place of the one shown before, and your paired devices receive it. Then press Restore.</p>
            </div>
            <textarea
              aria-label="Your saved backup key"
              placeholder="Paste your saved key here"
              value={savedInput}
              onChange={e => { setSavedInput(e.target.value); setSavedStatus(''); }}
              rows={3} autoCapitalize="off" autoCorrect="off" spellCheck={false}
              style={{ width: '100%', boxSizing: 'border-box', padding: '8px', background: '#1e1f29', border: '1px solid #44475a', borderRadius: '4px', color: '#f1fa8c', fontFamily: 'monospace', fontSize: '0.82rem', marginBottom: '8px', resize: 'vertical' }}
            />
            {savedStatus && (
              <div style={{ fontSize: '0.8rem', color: savedStatus === 'ok' ? '#50fa7b' : '#ff5555', marginBottom: '8px' }}>
                {savedStatus === 'ok' ? 'This device now uses your saved key. Close this, then press Restore to bring your memories back.' : savedStatus}
              </div>
            )}
            <div style={{ display: 'flex', gap: '8px', marginBottom: '12px' }}>
              <button
                onClick={handleUseSavedKey}
                disabled={!savedInput.trim()}
                style={{ padding: '8px 16px', borderRadius: '4px', border: 'none', cursor: savedInput.trim() ? 'pointer' : 'not-allowed', background: '#8be9fd', color: '#282a36', fontWeight: 'bold', fontSize: '0.85rem', opacity: savedInput.trim() ? 1 : 0.5 }}
              >
                Use this key
              </button>
              <button
                onClick={() => { setSavedMode(false); setSavedInput(''); setSavedStatus(''); }}
                style={{ padding: '8px 16px', borderRadius: '4px', border: '1px solid #44475a', cursor: 'pointer', background: 'none', color: '#9aa5c4', fontSize: '0.85rem' }}
              >
                ← Back
              </button>
            </div>
          </>
        ) : !passphraseMode ? (
          <>
            <div style={{ background: '#1e1f29', border: '1px solid #44475a', borderRadius: '6px', padding: '12px', marginBottom: '12px' }}>
              <div style={{ fontSize: '0.75rem', color: '#6272a4', marginBottom: '4px' }}>Your encryption key (64-char hex):</div>
              <code style={{ fontSize: '0.78rem', color: '#f1fa8c', wordBreak: 'break-all', lineHeight: 1.6, display: 'block' }}>
                {keyStatus?.key || '—'}
              </code>
            </div>
            <div style={{ display: 'flex', gap: '8px', flexWrap: 'wrap', marginBottom: '12px' }}>
              <button
                onClick={handleCopyKeyFromModal}
                style={{
                  padding: '8px 16px', borderRadius: '4px', border: 'none', cursor: 'pointer',
                  background: keyCopied ? '#50fa7b' : '#ffb86c', color: '#282a36', fontWeight: 'bold', fontSize: '0.85rem'
                }}
              >
                {keyCopied ? '✓ Copied!' : '📋 Copy Key'}
              </button>
              <button
                onClick={() => setPassphraseMode(true)}
                style={{ padding: '8px 16px', borderRadius: '4px', border: '1px solid #6272a4', cursor: 'pointer', background: 'none', color: '#bd93f9', fontSize: '0.85rem' }}
              >
                <Icon name="keyhole" /> Use passphrase instead
              </button>
              <button
                onClick={() => { setSavedMode(true); setSavedStatus(''); }}
                style={{ padding: '8px 16px', borderRadius: '4px', border: '1px solid #6272a4', cursor: 'pointer', background: 'none', color: '#8be9fd', fontSize: '0.85rem' }}
              >
                <Icon name="key" /> I have a saved key
              </button>
            </div>
            <p style={{ fontSize: '0.78rem', color: '#6272a4', margin: '0 0 16px' }}>
              A passphrase is the easier way: a sentence you choose, which you can type again on a new device. Press "Use passphrase instead" to see how. Or store this key in a password manager or on paper: on a new device, "I have a saved key" takes it back.
            </p>
          </>
        ) : (
          <>
            <div data-testid="passphrase-how" style={{ color: '#9aa5c4', fontSize: '0.83rem', margin: '0 0 12px', lineHeight: 1.5 }}>
              <p style={{ margin: '0 0 8px' }}>A passphrase is a sentence of your own that stands in for the long key. Zynkbot makes the key from it, the same way every time, so the same sentence opens your backup on any device.</p>
              <p style={{ margin: '0 0 8px' }}><b style={{ color: '#f8f8f2' }}>To use one:</b> type it twice below and press Set Passphrase. Your paired devices receive the new key by themselves. Then press Backup, because a backup made before this is still locked with the old key.</p>
              <p style={{ margin: '0 0 8px' }}><b style={{ color: '#f8f8f2' }}>If you lose every device:</b> install Zynkbot, {zynkOn ? 'sign in to Zynk Backup under Storage' : 'set up Storage again'}, open this window, choose "Use passphrase instead", type the same sentence, and press Restore.</p>
              {zynkOn && <p style={{ margin: '0 0 8px' }}><b style={{ color: '#f8f8f2' }}>With Zynk Backup</b> a passphrase is at least four words. On a device that cannot open your stored backup yet, the sentence you type has to open it, so a slip is caught here and nothing is changed.</p>}
              <p style={{ margin: 0 }}>Make it long, and one you will not forget. Nobody can recover it for you, not even us.</p>
            </div>
            <input
              type="password"
              placeholder={zynkOn ? 'Passphrase (at least four words)' : 'Passphrase (min 8 characters)'}
              value={passphraseInput}
              onChange={e => { setPassphraseInput(e.target.value); setPassphraseStatus(''); }}
              style={{ width: '100%', boxSizing: 'border-box', padding: '8px', background: '#1e1f29', border: '1px solid #44475a', borderRadius: '4px', color: '#f8f8f2', fontSize: '0.85rem', marginBottom: '8px' }}
            />
            {/* "Suggest one" (2026-12-09): five everyday words, in plain text because the boxes
                hide what they hold. They stay on show after "Use it", and after Set Passphrase
                until this window is closed (words whose key arrives after the window was closed
                are on show the next time: see handleSetPassphrase). The links are not Tab stops
                (tabIndex -1), so Tab still goes from the first box to the second as it did before. */}
            <div style={{ fontSize: '0.8rem', color: '#9aa5c4', margin: '0 0 8px', lineHeight: 1.5 }}>
              {!suggestionOnShow ? (
                <button tabIndex={-1} disabled={suggestWaits} onClick={handleSuggest} style={suggestLink}>Suggest one</button>
              ) : (
                <>
                  <div style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'baseline', gap: '0 16px' }}>
                    <span data-testid="passphrase-suggestion" style={{ color: '#f1fa8c', fontSize: '0.85rem' }}>{suggestion}</span>
                    {!suggestionSet && (
                      <span style={{ display: 'flex', gap: '16px' }}>
                        <button tabIndex={-1} disabled={suggestWaits} onClick={handleUseSuggestion} style={suggestLink}>Use it</button>
                        <button tabIndex={-1} disabled={suggestWaits} onClick={handleSuggest} style={suggestLink}>Another</button>
                      </span>
                    )}
                  </div>
                  {/* Offered on a device being set up again too, where the old sentence is the
                      one that opens the stored backup: said while the words are only an offer. */}
                  {!suggestionSet && <div>These are new words. If you already set a passphrase on another device, type that one instead.</div>}
                  <div>Write it down before you go on. Nobody can recover it for you.</div>
                </>
              )}
            </div>
            <input
              type="password"
              placeholder="Confirm passphrase"
              value={passphraseConfirm}
              onChange={e => { setPassphraseConfirm(e.target.value); setPassphraseStatus(''); }}
              style={{ width: '100%', boxSizing: 'border-box', padding: '8px', background: '#1e1f29', border: '1px solid #44475a', borderRadius: '4px', color: '#f8f8f2', fontSize: '0.85rem', marginBottom: '8px' }}
            />
            {passphraseStatus && (
              <div style={{ fontSize: '0.8rem', color: passphraseStatus.includes('Deriving') ? '#9aa5c4' : '#ff5555', marginBottom: '8px' }}>
                {passphraseStatus}
              </div>
            )}
            <div style={{ display: 'flex', gap: '8px', marginBottom: '12px' }}>
              <button
                onClick={handleSetPassphrase}
                disabled={passphraseInput.length < 8}
                style={{ padding: '8px 16px', borderRadius: '4px', border: 'none', cursor: passphraseInput.length < 8 ? 'not-allowed' : 'pointer', background: '#bd93f9', color: '#282a36', fontWeight: 'bold', fontSize: '0.85rem', opacity: passphraseInput.length < 8 ? 0.5 : 1 }}
              >
                Set Passphrase
              </button>
              <button
                onClick={() => { setPassphraseMode(false); setPassphraseStatus(''); setPassphraseInput(''); setPassphraseConfirm(''); }}
                style={{ padding: '8px 16px', borderRadius: '4px', border: '1px solid #44475a', cursor: 'pointer', background: 'none', color: '#9aa5c4', fontSize: '0.85rem' }}
              >
                ← Back
              </button>
            </div>
          </>
        )}

        <div style={{ display: 'flex', gap: '8px' }}>
          <button
            onClick={handleConfirmKeySaved}
            disabled={!keyCopied}
            style={{
              flex: 1, padding: '10px', borderRadius: '4px', border: 'none',
              background: keyCopied ? '#50fa7b' : '#3a3b4a',
              color: keyCopied ? '#282a36' : '#6272a4',
              fontWeight: 'bold', fontSize: '0.9rem',
              cursor: keyCopied ? 'pointer' : 'not-allowed'
            }}
          >
            {keyCopied ? "✓ I've saved my key — continue" : "Copy the key, set a passphrase, or enter a saved key to continue"}
          </button>
          <button
            onClick={closeKeySave}
            style={{ padding: '10px 14px', borderRadius: '4px', border: '1px solid #44475a', background: 'none', color: '#9aa5c4', cursor: 'pointer', fontSize: '0.85rem' }}
          >
            Cancel
          </button>
        </div>
    </ControlsPage>
  ) : null;

  // ── Mobile layout ─────────────────────────────────────────────────────────
  // One fact as a card (alone) or as a row inside its message's card (inGroup).
  const renderPhoneFact = (mem, inGroup) => (
    <div key={mem.id} style={inGroup
      ? { borderTop: '1px solid #44475a', padding: '8px 0 6px' }
      : { background: '#1e1f29', border: `1px solid ${selectedMemoryIds.includes(mem.id) ? '#ff5555' : '#44475a'}`, borderRadius: '8px', padding: '12px', marginBottom: '10px' }}>
      <div style={{ display: 'flex', alignItems: 'center', marginBottom: '6px', gap: '8px' }}>
        <span style={{ background: '#bd93f9', color: '#fff', padding: '2px 8px', borderRadius: '4px', fontSize: '0.7rem', fontWeight: 'bold', flexShrink: 0 }}>
          {mem.namespace.toUpperCase()}
        </span>
        {mem.temporal_status === 'superseded' && (
          <span title="A newer memory replaced this one; it is kept as history" style={{ background: '#44475a', color: '#f8f8f2', padding: '2px 8px', borderRadius: '4px', fontSize: '0.7rem', flexShrink: 0 }}>
            REPLACED
          </span>
        )}
        {mem.temporal_status === 'completed' && (
          <span title="You said this was done; it is kept as history and left out of recall" style={{ background: '#44475a', color: '#f8f8f2', padding: '2px 8px', borderRadius: '4px', fontSize: '0.7rem', flexShrink: 0 }}>
            DONE
          </span>
        )}
        {passingState(mem) === 'expired' && (
          <span title="A passing fact whose time has passed; it is left out of recall" style={{ background: '#44475a', color: '#f8f8f2', padding: '2px 8px', borderRadius: '4px', fontSize: '0.7rem', flexShrink: 0 }}>
            EXPIRED
          </span>
        )}
        <span style={{ color: '#6272a4', fontSize: '0.75rem', flex: 1 }}>
          <span title="Memory ID" style={{ marginRight: '8px' }}>#{mem.id}</span>
          {inGroup ? '' : new Date(mem.created_at).toLocaleDateString()}
        </span>
        <input
          type="checkbox"
          checked={selectedMemoryIds.includes(mem.id)}
          onChange={() => toggleMemorySelection(mem.id)}
          onClick={(e) => e.stopPropagation()}
          style={{ width: '20px', height: '20px', cursor: 'pointer', flexShrink: 0, accentColor: '#ff5555' }}
        />
      </div>
      <div onClick={() => setSelectedMemory(mem)} style={{ cursor: 'pointer' }}>
        {mem.title && (
          <div style={{ color: '#8be9fd', fontWeight: '600', fontSize: '0.95rem', marginBottom: '4px' }}>
            {mem.title}
          </div>
        )}
        <div style={{ color: '#a0a0a0', fontSize: '0.85rem', lineHeight: '1.4' }}>
          {mem.content.substring(0, 100)}{mem.content.length > 100 ? '…' : ''}
        </div>
      </div>
    </div>
  );

  // Desktop: the same fact as a list item or as a row inside its message's card.
  const renderDesktopFact = (mem, inGroup) => (
    <div
      key={mem.id}
      className={`memory-list-item ${inGroup ? 'in-group' : ''} ${selectedMemory?.id === mem.id ? 'selected' : ''}`}
    >
      <div className="memory-list-item-header">
        <label
          style={{ display: 'flex', alignItems: 'center', cursor: 'pointer', marginRight: '8px' }}
          onClick={(e) => e.stopPropagation()}
        >
          <input
            type="checkbox"
            checked={selectedMemoryIds.includes(mem.id)}
            onChange={() => toggleMemorySelection(mem.id)}
            style={{ cursor: 'pointer', marginRight: '8px' }}
          />
        </label>
        <div style={{ flex: 1 }} onClick={() => setSelectedMemory(mem)}>
          <div style={{ display: 'flex', justifyContent: 'space-between' }}>
            <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
              <span className="memory-namespace-badge">
                {mem.namespace.toUpperCase()}
              </span>
              {mem.temporal_status === 'superseded' && (
                <span className="memory-namespace-badge" title="A newer memory replaced this one; it is kept as history" style={{ background: '#44475a' }}>
                  REPLACED
                </span>
              )}
              {mem.temporal_status === 'completed' && (
                <span className="memory-namespace-badge" title="You said this was done; it is kept as history and left out of recall" style={{ background: '#44475a' }}>
                  DONE
                </span>
              )}
              {passingState(mem) === 'expired' && (
                <span className="memory-namespace-badge" title="A passing fact whose time has passed; it is left out of recall" style={{ background: '#44475a' }}>
                  EXPIRED
                </span>
              )}
            </div>
            <span className="memory-date">
              <span title="Memory ID" style={{ marginRight: '8px' }}>#{mem.id}</span>
              {!inGroup && new Date(mem.created_at).toLocaleDateString()}
            </span>
          </div>
        </div>
      </div>
      <div onClick={() => setSelectedMemory(mem)} style={{ cursor: 'pointer' }}>
        {mem.title && (
          <div className="memory-list-item-title">
            {mem.title.length > 60 ? mem.title.substring(0, 60) + '...' : mem.title}
          </div>
        )}
        <div className="memory-list-item-content">
          {mem.content.substring(0, mem.title ? 80 : 100)}
          {mem.content.length > (mem.title ? 80 : 100) && '...'}
        </div>
      </div>
    </div>
  );

  // The windows that open on top of this one (About me, the key prompt, the map) are
  // rendered beside the shell, not inside it, so their own layers count.
  const reportModal = (
    <MemoryReportModal isOpen={showReport} openSection={reportSection} onClose={() => { setShowReport(false); setReportSection(''); }} userId={userId}
      onOpenMemory={(id) => { const m = memories.find((x) => x.id === id); if (m) { setShowReport(false); setSearchQuery(''); setCameFromReport(true); setSelectedMemory(m); } }}
      onFilterTag={(tag) => { setShowReport(false); setSelectedMemory(null); setSearchQuery(tag); setTagFilter(tag); }} />
  );

  if (isMobile) {
    return (
      <>
      {/* The shared page shell (ui-redo, 2026-11-18). */}
      <ControlsPage icon="🧠" title="Memory Manager" tour="memory" subtitle={onDeviceModel ? onDeviceNote : undefined} accent="#bd93f9" onClose={closeOrBack} zIndex={2000} closeLabel="Close">
        {/* Buttons row (the Storage panel can be taller than the screen; the page scrolls, Matt, 2026-11-12) */}
        <div style={{ padding: '12px 16px', borderBottom: backupMsg ? 'none' : '1px solid #44475a', background: '#1e1f2e', display: 'flex', alignItems: 'center', gap: '8px', flexWrap: 'wrap', flexShrink: 0 }}>
          {selectedMemory ? (
            <>
              <button
                onClick={() => { setSelectedMemory(null); setIsEditing(false); if (cameFromReport) { setCameFromReport(false); setShowReport(true); } }}
                style={{ background: 'none', border: 'none', color: '#8be9fd', fontSize: '0.9rem', cursor: 'pointer', padding: '8px 4px', fontWeight: 'bold', flexShrink: 0 }}
              >← Back</button>
              <span style={{ color: '#f8f8f2', fontWeight: 'bold', fontSize: '0.9rem', flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                {selectedMemory.title || 'Memory Detail'}
              </span>
            </>
          ) : (
            <>
              {/* About me across the top; Backup, Restore and Storage on one row under it.
                  The key and Clear All live inside the Storage panel, out of the way of a
                  stray tap (Matt, 2026-10-25). */}
              <button onClick={() => setShowReport(true)} title="What Zynkbot knows about you, read from this device"
                style={{ width: '100%', background: '#bd93f9', border: 'none', color: '#282a36', fontSize: '0.9rem', fontWeight: 'bold', padding: '10px', borderRadius: '6px', cursor: 'pointer', minHeight: '44px' }}>
                <Icon name="memory" /> About me
              </button>
              <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)', gap: '6px', width: '100%' }}>
                <button onClick={handleBackup} disabled={backupStatus === 'busy'}
                  style={{ background: backupStatus === 'ok' ? '#50fa7b' : '#6272a4', border: 'none', color: backupStatus === 'ok' ? '#282a36' : '#fff', fontSize: '0.8rem', padding: '5px 10px', borderRadius: '4px', cursor: backupStatus === 'busy' ? 'wait' : 'pointer', minWidth: '44px', minHeight: '44px' }}>
                  {backupStatus === 'busy' ? '…' : '☁ Backup'}
                </button>
                <button onClick={handleRestore} disabled={backupStatus === 'busy'}
                  style={{ background: '#44475a', border: 'none', color: '#fff', fontSize: '0.8rem', padding: '5px 10px', borderRadius: '4px', cursor: backupStatus === 'busy' ? 'wait' : 'pointer', minWidth: '44px', minHeight: '44px' }}>
                  Restore
                </button>
                <button onClick={() => setShowStorage(v => !v)}
                  style={{ background: showStorage ? '#8be9fd' : '#44475a', border: 'none', color: showStorage ? '#282a36' : '#fff', fontSize: '0.8rem', padding: '5px 10px', borderRadius: '4px', cursor: 'pointer', minWidth: '44px', minHeight: '44px' }}
                  title="Where the cloud backup is stored, the key, and clearing memories">
                  Storage {showStorage ? '▴' : '▾'}
                </button>
              </div>
              {showStorage && (
                <div style={{ flex: '1 1 100%', marginTop: '8px' }}>
                  <CloudBackupSettings onShowKey={handleCopyKey} onClearAll={handleClearAllMemories} stamp={backupStamp} onZynk={(z) => setZynkOn(Boolean(z?.signedIn))} />
                </div>
              )}
            </>
          )}
        </div>

        {/* Key save reminder — mobile */}
        {keyStatus && !keyStatus.acknowledged && !selectedMemory && (
          <div
            onClick={() => setShowKeySaveModal(true)}
            style={{ padding: '6px 16px', background: '#3a2800', borderBottom: '1px solid #ffb86c44', flexShrink: 0, fontSize: '0.78rem', color: '#ffb86c', textAlign: 'center', cursor: 'pointer' }}
          >
            <Icon name="warning" /> Backup key not saved — tap to secure it
          </div>
        )}

        {/* Backup status message — separate row so overflow:hidden on parent doesn't clip it */}
        {backupMsg && !selectedMemory && (
          <div style={{ padding: '6px 16px', borderBottom: '1px solid #44475a', background: '#1e1f2e', flexShrink: 0, fontSize: '0.8rem', color: backupStatus === 'error' ? '#ff5555' : '#50fa7b', textAlign: 'center' }}>
            {backupMsg}
          </div>
        )}

        {/* LIST VIEW */}
        {!selectedMemory && (
          <>
            {/* Filter controls */}
            <div style={{ padding: '12px 16px', borderBottom: '1px solid #44475a', background: '#21222c', flexShrink: 0 }}>
              <input
                type="text"
                placeholder="Search memories..."
                value={searchQuery}
                onChange={(e) => changeSearch(e.target.value)}
                className="search-input"
                style={{ width: '100%', boxSizing: 'border-box', marginBottom: '8px' }}
              />
              {forgetHint('tap the trash can')}
              {requestedToggle}
              <div style={{ display: 'flex', gap: '8px' }}>
                <select value={filterNamespace} onChange={(e) => setFilterNamespace(e.target.value)} className="filter-select" style={{ flex: 1 }}>
                  <option value="all">Categories</option>
                  {namespaces.map((ns) => (
                    <option key={ns} value={ns}>{ns.charAt(0).toUpperCase() + ns.slice(1)}</option>
                  ))}
                </select>
                <select value={filterEventType} onChange={(e) => setFilterEventType(e.target.value)} className="filter-select" style={{ flex: 1 }}>
                  <option value="all">All Events</option>
                  <option value="marriage">Marriage</option>
                  <option value="birth">Birth</option>
                  <option value="death">Death</option>
                  <option value="job_change">Job Change</option>
                  <option value="job_loss">Job Loss</option>
                  <option value="moving">Moving</option>
                  <option value="purchase">Purchase</option>
                  <option value="graduation">Graduation</option>
                  <option value="travel">Travel</option>
                  <option value="illness">Illness</option>
                  <option value="achievement">Achievement</option>
                </select>
                <button onClick={fetchMemories} style={{ padding: '8px 14px', background: '#50fa7b', color: '#282a36', border: 'none', borderRadius: '6px', fontWeight: 'bold', cursor: 'pointer', flexShrink: 0, fontSize: '1rem' }}><Icon name="sync" /></button>
              </div>
            </div>

            {/* Count row + Graph + Delete buttons */}
            <div style={{ padding: '8px 16px', flexShrink: 0, display: 'flex', alignItems: 'center', gap: '8px' }}>
{tagFilter && (
                <div style={{ display: 'flex', alignItems: 'center', gap: '8px', margin: '0 0 8px 0', padding: '6px 10px', background: 'rgba(189,147,249,0.15)', border: '1px solid #bd93f9', borderRadius: '6px', fontSize: '0.85rem', color: '#f8f8f2' }}>
                  <span>Showing memories tagged <strong>{tagFilter}</strong></span>
                  <button onClick={() => { setReportSection('tags'); setShowReport(true); }} title="Return to the About me report to pick another tag" style={{ marginLeft: 'auto', background: 'none', border: '1px solid #8be9fd', color: '#8be9fd', borderRadius: '4px', padding: '2px 8px', cursor: 'pointer', fontSize: '0.8rem' }}>← About me</button>
                  <button onClick={() => { setTagFilter(''); setSearchQuery(''); }} style={{ background: 'none', border: '1px solid #bd93f9', color: '#bd93f9', borderRadius: '4px', padding: '2px 8px', cursor: 'pointer', fontSize: '0.8rem' }}>Show all</button>
                </div>
              )}
              <span style={{ color: '#8be9fd', fontWeight: 'bold', fontSize: '0.9rem', flex: 1 }}>
                Memories ({filteredMemories.length})
              </span>
              {/* Select All, as on a computer (2026-12-19): until then a phone had a check box
                  on each memory and nothing for all that a search found. */}
              {filteredMemories.length > 0 && (
                <label style={{ display: 'flex', alignItems: 'center', gap: '5px', fontSize: '0.85rem', color: '#f8f8f2', cursor: 'pointer', whiteSpace: 'nowrap' }}>
                  <input type="checkbox" checked={selectAll} onChange={handleSelectAll} style={{ width: '18px', height: '18px', margin: 0, cursor: 'pointer' }} />
                  Select All
                </label>
              )}
              <button
                onClick={() => setShowGraphModal(true)}
                style={{ padding: '5px 12px', background: '#bd93f9', color: '#282a36', border: 'none', borderRadius: '6px', fontWeight: 'bold', fontSize: '0.8rem', cursor: 'pointer' }}
              ><Icon name="map" /> Map</button>
              <button
                onClick={handleBulkDelete}
                disabled={selectedMemoryIds.length === 0}
                style={{
                  padding: '5px 12px',
                  background: selectedMemoryIds.length > 0 ? '#ff5555' : '#3a2a2a',
                  color: selectedMemoryIds.length > 0 ? '#fff' : '#6272a4',
                  border: 'none', borderRadius: '6px', fontWeight: 'bold',
                  fontSize: '0.8rem',
                  cursor: selectedMemoryIds.length > 0 ? 'pointer' : 'default'
                }}
              >🗑️{selectedMemoryIds.length > 0 ? ` (${selectedMemoryIds.length})` : ''}</button>
            </div>

            {/* Scrollable list */}
            <div style={{ flex: 1, overflowY: 'auto', padding: '0 16px 16px', WebkitOverflowScrolling: 'touch' }}>
              {isLoading ? (
                <div className="loading">Loading...</div>
              ) : filteredMemories.length === 0 ? (
                <div className="empty-state">
                  {searchQuery ? 'No memories match your search' : 'No memories found'}
                </div>
              ) : (
                groupedDays.map((day) => (
                  <div key={day.key}>
                    <div style={{ color: '#bd93f9', fontSize: '0.8rem', fontWeight: 'bold', margin: '6px 0 8px', textTransform: 'uppercase', letterSpacing: '0.03em' }}>{dayLabel(day.date)}</div>
                    {day.groups.map((group) => group.items.length < 2 ? (
                      group.items.map((mem) => renderPhoneFact(mem, false))
                    ) : (
                      <div key={group.key} style={{ background: '#1e1f29', border: '1px solid #44475a', borderRadius: '8px', padding: '10px 12px', marginBottom: '10px' }}>
                        <div style={{ color: '#6272a4', fontSize: '0.75rem', marginBottom: '2px' }}>What you said · {group.items.length} memories</div>
                        <div onClick={() => toggleSaid(group.key)} title={openSaid.has(group.key) ? 'Tap to shorten' : 'Tap to read the whole message'} style={{ color: '#f8f8f2', fontSize: '0.9rem', fontStyle: 'italic', lineHeight: 1.35, marginBottom: '8px', cursor: 'pointer', whiteSpace: openSaid.has(group.key) ? 'pre-wrap' : 'normal' }}>“{openSaid.has(group.key) ? group.said : oneLine(group.said, 110)}”</div>
                        {group.items.map((mem) => renderPhoneFact(mem, true))}
                      </div>
                    ))}
                  </div>
                ))
              )}
            </div>
          </>
        )}

        {/* DETAIL SHEET */}
        {selectedMemory && (
          <>
            {/* Edit / Delete action bar */}
            <div style={{ padding: '10px 16px', background: '#21222c', borderBottom: '1px solid #44475a', display: 'flex', gap: '8px', flexShrink: 0 }}>
              {isEditing ? (
                <>
                  <button onClick={handleSaveEdit} className="save-button" style={{ flex: 1, height: '42px' }}><Icon name="save" /> Save</button>
                  <button onClick={handleCancelEdit} className="cancel-button" style={{ flex: 1, height: '42px' }}><Icon name="close" /> Cancel</button>
                </>
              ) : (
                <>
                  <button onClick={() => handleStartEdit(selectedMemory)} className="edit-button" style={{ flex: 1, height: '42px' }}><Icon name="edit" /> Edit</button>
                  <button onClick={() => handleDelete(selectedMemory.id)} className="delete-button" style={{ flex: 1, height: '42px' }}><Icon name="trash" /> Delete</button>
                </>
              )}
            </div>

            {/* Scrollable detail content */}
            <div style={{ flex: 1, overflowY: 'auto', WebkitOverflowScrolling: 'touch' }}>
              <div style={{ padding: '16px' }}>

                {/* Fields: edit or view */}
                {isEditing ? (
                  <div className="memory-details-content">
                    <div className="detail-row">
                      <strong>Title:</strong>
                      <input type="text" className="edit-input" value={editFormData.title}
                        onChange={(e) => setEditFormData({ ...editFormData, title: e.target.value })}
                        placeholder="Enter title (optional)" />
                    </div>
                    <div className="detail-row">
                      <strong>Namespace:</strong>
                      <select className="edit-select" value={editFormData.namespace}
                        onChange={(e) => setEditFormData({ ...editFormData, namespace: e.target.value })}>
                        {namespaces.map((ns) => (
                          <option key={ns} value={ns}>{ns.charAt(0).toUpperCase() + ns.slice(1)}</option>
                        ))}
                      </select>
                    </div>
                    <div className="detail-section">
                      <strong>Content:</strong>
                      <textarea className="edit-textarea" value={editFormData.content}
                        onChange={(e) => setEditFormData({ ...editFormData, content: e.target.value })}
                        rows={8} />
                    </div>
                    <div className="detail-section">
                      <strong>What you said:</strong>
                      <div style={{ color: '#6272a4', fontSize: '0.8rem', margin: '2px 0 4px' }}>Shared by every memory from this message; a change applies to all of them.</div>
                      <textarea className="edit-textarea" value={editFormData.original}
                        onChange={(e) => setEditFormData({ ...editFormData, original: e.target.value })}
                        rows={4} />
                    </div>
                  </div>
                ) : (
                  <div className="memory-details-content">
                    <div className="detail-row">
                      <strong>ID:</strong> {selectedMemory.id}
                    </div>
                    <div className="detail-row">
                      <strong>Namespace:</strong> {selectedMemory.namespace}
                    </div>
                    <div className="detail-row">
                      <strong>Created:</strong> {new Date(selectedMemory.created_at).toLocaleString()}
                    </div>
                    {selectedMemory.temporal_status === 'completed' && (
                      <div className="detail-row">
                        <strong>Status:</strong> done, by your answer to a check-in question. Kept as history and left out of recall.{' '}
                        <button type="button" onClick={() => handleMakeCurrent(selectedMemory.id)} className="edit-button" style={{ marginLeft: '8px' }} title="Not done after all: this memory is current again">
                          Not done after all
                        </button>
                      </div>
                    )}
                    {selectedMemory.temporal_status === 'superseded' && (
                      <div className="detail-row">
                        <strong>Status:</strong> replaced by a newer memory. Kept as history and left out of recall.
                        <div style={{ marginTop: '6px' }}>
                          <button type="button" className="edit-button" style={{ height: '36px', padding: '0 14px' }} title="This memory becomes current again; both are kept" onClick={() => handleMakeCurrent(selectedMemory.id)}>
                            Undo replacement
                          </button>
                        </div>
                      </div>
                    )}
                    {selectedMemory.expires_at && !selectedMemory.temporal_status && (
                      <div className="detail-row">
                        <strong>Status:</strong> {passingText(selectedMemory)}
                        <div style={{ marginTop: '6px' }}>
                          <button type="button" className="edit-button" style={{ height: '36px', padding: '0 14px' }} title="This memory stops expiring and stays in recall for good" onClick={() => handleKeep(selectedMemory.id)}>
                            Keep as a long-term memory
                          </button>
                        </div>
                      </div>
                    )}
                    {hasConversation && onOpenConversation && (
                      <div className="detail-row">
                        <button
                          type="button"
                          className="edit-button"
                          style={{ height: '36px', padding: '0 14px' }}
                          title="Open the conversation this memory came from, at the exchange that produced it"
                          onClick={() => onOpenConversation(selectedMemory)}
                        ><Icon name="chat" /> Open conversation</button>
                      </div>
                    )}
                    <div className="detail-section">
                      <strong>Content:</strong>
                      <div className="content-box">{selectedMemory.content}</div>
                    </div>
                    {selectedMemory.original_text && (
                      <div className="detail-section">
                        <strong>What you said:</strong>
                        <div className="content-box" style={{ color: '#9aa5c4', fontStyle: 'italic' }}>
                          {selectedMemory.original_text}
                        </div>
                      </div>
                    )}
                    {selectedMemory.entities_detected && selectedMemory.entities_detected.length > 0 && (
                      <div className="detail-row">
                        <strong>Entities:</strong>
                        <div className="tags-container">
                          {selectedMemory.entities_detected.map((entity, i) => (
                            <span key={i} className="tag"
                              style={{ background: '#8be9fd', color: '#282a36', fontFamily: 'monospace', fontSize: '0.85rem' }}
                              title={`${entity.label || 'ENTITY'} (${(entity.score * 100).toFixed(0)}%)`}>
                              {entity.word}
                            </span>
                          ))}
                        </div>
                      </div>
                    )}
                    {selectedMemory.event_type && (
                      <div className="detail-row">
                        <strong>Event:</strong> {selectedMemory.event_type}
                      </div>
                    )}
                  </div>
                )}

                {/* Relationships */}
                <div style={{ marginTop: '20px', borderTop: '1px solid #44475a', paddingTop: '16px' }}>
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '12px' }}>
                    <span style={{ color: '#8be9fd', fontWeight: 'bold', fontSize: '0.95rem' }}>
                      Relationships ({relationships.length})
                    </span>
                    <button onClick={() => setShowGraphModal(true)} className="graph-button" style={{ padding: '6px 12px', fontSize: '0.85rem' }}>
                      <Icon name="map" /> View on the map
                    </button>
                  </div>
                  {relationships.length === 0 ? (
                    <div style={{ color: '#6272a4', fontSize: '0.9rem', textAlign: 'center', padding: '16px 0' }}>No relationships yet</div>
                  ) : (
                    relationships.map((rel, i) => (
                      <div key={i} style={{ background: '#1e1f29', border: '1px solid #44475a', borderRadius: '8px', padding: '10px', marginBottom: '8px' }}>
                        <div style={{ display: 'flex', alignItems: 'center', gap: '6px', marginBottom: '6px' }}>
                          <span style={{ background: '#50fa7b', color: '#282a36', padding: '2px 8px', borderRadius: '4px', fontSize: '0.78rem', fontWeight: 'bold' }}>
                            {rel.relation_type}
                          </span>
                          <span style={{ color: '#f1fa8c', fontWeight: 'bold' }}>{rel.direction === 'outgoing' ? '→' : '←'}</span>
                          {rel.relation_type === 'updates' && rel.direction === 'outgoing' && (
                            <button
                              type="button"
                              className="edit-button"
                              style={{ height: '26px', padding: '0 10px', fontSize: '0.78rem' }}
                              title="The memory this one replaced becomes current again; both are kept"
                              onClick={() => handleMakeCurrent(rel.related_memory_id)}
                            >Revert to previous</button>
                          )}
                          <button
                            onClick={() => handleDeleteRelationship(rel.id)}
                            style={{ marginLeft: 'auto', background: '#ff5555', border: 'none', color: '#fff', borderRadius: '4px', width: '26px', height: '26px', cursor: 'pointer', fontSize: '0.85rem', display: 'flex', alignItems: 'center', justifyContent: 'center', flexShrink: 0 }}
                          ><Icon name="close" /></button>
                        </div>
                        {rel.related_memory ? (
                          <>
                            <div
                              style={{ color: '#8be9fd', fontWeight: '600', fontSize: '0.85rem', marginBottom: '4px', cursor: 'pointer' }}
                              onClick={async () => {
                                try {
                                  const full = await invoke('get_memory', { memoryId: rel.related_memory.id });
                                  if (full) { setSelectedMemory(full); fetchRelationships(full.id); }
                                } catch { setSelectedMemory(rel.related_memory); }
                              }}
                            >{rel.related_memory.title || 'Untitled'}</div>
                            <div style={{ color: '#a0a0a0', fontSize: '0.8rem', lineHeight: '1.4' }}>
                              {rel.related_memory.content.substring(0, 80)}…
                            </div>
                          </>
                        ) : (
                          <div style={{ color: '#ff5555', fontSize: '0.85rem' }}>Memory ID: {rel.related_memory_id}</div>
                        )}
                        <div style={{ color: '#6272a4', fontSize: '0.75rem', marginTop: '4px' }}>
                          {(rel.confidence * 100).toFixed(0)}% confidence
                        </div>
                      </div>
                    ))
                  )}
                </div>

              </div>
            </div>
          </>
        )}
      </ControlsPage>
      {reportModal}
      {KeySaveModal}

      {/* Graph modal */}
      {showGraphModal && (
        <MemoryGraphModal
          isOpen={showGraphModal}
          onClose={() => setShowGraphModal(false)}
          memoryId={selectedMemory?.id}
          userId={userId}
          onNavigate={async (newMemoryId) => {
            try {
              const memory = await invoke('get_memory', { memoryId: newMemoryId });
              if (!memory) throw new Error(`Failed to fetch memory ${newMemoryId}`);
              setSelectedMemory(memory);
              setShowGraphModal(false);
              fetchRelationships(newMemoryId);
            } catch (error) {
              console.error('Failed to navigate to memory:', error);
              alert(`Error loading memory: ${error.message}`);
            }
          }}
        />
      )}
      </>
    );
  }
  // ── End mobile layout ──────────────────────────────────────────────────────

  return (
    <>
    {/* The shared page shell (ui-redo, 2026-11-18). Wide: the body is three columns. */}
    <ControlsPage icon="🧠" title="Memory Manager" tour="memory" subtitle={onDeviceModel ? onDeviceNote : undefined} accent="#bd93f9" onClose={closeOrBack} zIndex={2000} size="wide" closeLabel="Close">
        {/* Buttons row under the shell head. Wraps so the Storage panel (flex-basis 100%)
            drops under the buttons instead of sitting beside them (2026-11-01). */}
        <div style={{ display: 'flex', gap: '8px', alignItems: 'center', flexWrap: 'wrap', marginBottom: '10px' }}>
          <div style={{ display: 'flex', gap: '8px', alignItems: 'center', flexWrap: 'wrap' }}>
            <button onClick={() => setShowReport(true)} title="What Zynkbot knows about you, read from this device"
              style={{ background: '#bd93f9', border: 'none', color: '#282a36', padding: '8px 14px', borderRadius: '4px', cursor: 'pointer', fontWeight: 'bold', fontSize: '14px' }}>
              <Icon name="memory" /> About me
            </button>
            <button onClick={handleBackup} disabled={backupStatus === 'busy'}
              title="Lock every memory on this device and store the copy in your cloud backup"
              style={{ background: backupStatus === 'ok' ? '#50fa7b' : '#6272a4', border: 'none', color: backupStatus === 'ok' ? '#282a36' : '#fff', padding: '8px 14px', borderRadius: '4px', cursor: backupStatus === 'busy' ? 'wait' : 'pointer', fontWeight: 'bold', fontSize: '14px' }}>
              {backupStatus === 'busy' ? '…' : '☁ Backup'}
            </button>
            <button onClick={handleRestore} disabled={backupStatus === 'busy'}
              title="Bring back the memories in your most recent cloud backup"
              style={{ background: '#44475a', border: 'none', color: '#fff', padding: '8px 14px', borderRadius: '4px', cursor: backupStatus === 'busy' ? 'wait' : 'pointer', fontWeight: 'bold', fontSize: '14px' }}>
              Restore
            </button>
            <button onClick={() => setShowStorage(v => !v)}
              title="Where the cloud backup is stored, the key, and clearing memories"
              style={{ background: showStorage ? '#8be9fd' : '#44475a', border: 'none', color: showStorage ? '#282a36' : '#fff', padding: '8px 14px', borderRadius: '4px', cursor: 'pointer', fontWeight: 'bold', fontSize: '14px' }}>
              Storage {showStorage ? '▴' : '▾'}
            </button>
            {backupMsg && (
              <span style={{ fontSize: '0.8rem', color: backupStatus === 'error' ? '#ff5555' : '#50fa7b' }}>
                {backupMsg}
              </span>
            )}
          </div>
          {showStorage && (
            <div style={{ flex: '1 1 100%', marginTop: '10px' }}>
              <CloudBackupSettings onShowKey={handleCopyKey} onClearAll={handleClearAllMemories} stamp={backupStamp} onZynk={(z) => setZynkOn(Boolean(z?.signedIn))} />
            </div>
          )}
        </div>

        {/* Controls */}
        <div className="modal-controls">
          <input
            type="text"
            placeholder="Search memories..."
            value={searchQuery}
            onChange={(e) => changeSearch(e.target.value)}
            className="search-input"
          />
          {requestedToggle}
          <select
            value={filterNamespace}
            onChange={(e) => setFilterNamespace(e.target.value)}
            className="filter-select"
          >
            <option value="all">Categories</option>
            {namespaces.map((ns) => (
              <option key={ns} value={ns}>
                {ns.charAt(0).toUpperCase() + ns.slice(1)}
              </option>
            ))}
          </select>
          <select
            value={filterEventType}
            onChange={(e) => setFilterEventType(e.target.value)}
            className="filter-select"
            title="Filter by event type"
          >
            <option value="all">All Events</option>
            <option value="marriage">Marriage</option>
            <option value="birth">Birth</option>
            <option value="death">Death</option>
            <option value="job_change">Job Change</option>
            <option value="job_loss">Job Loss</option>
            <option value="moving">Moving</option>
            <option value="purchase">Purchase</option>
            <option value="graduation">Graduation</option>
            <option value="travel">Travel</option>
            <option value="illness">Illness</option>
            <option value="achievement">Achievement</option>
          </select>
          <input
            type="text"
            value={dateFromDisplay}
            onChange={(e) => {
              const masked = maskDate(e.target.value);
              setDateFromDisplay(masked);
              setFilterDateFrom(displayToISO(masked));
            }}
            className="date-input"
            placeholder="From: MM/DD/YYYY"
            title="Filter from date (MM/DD/YYYY)"
            maxLength={10}
          />
          <input
            type="text"
            value={dateToDisplay}
            onChange={(e) => {
              const masked = maskDate(e.target.value);
              setDateToDisplay(masked);
              setFilterDateTo(displayToISO(masked));
            }}
            className="date-input"
            placeholder="To: MM/DD/YYYY"
            title="Filter to date (MM/DD/YYYY)"
            maxLength={10}
          />
          <button onClick={fetchMemories} className="refresh-button">
            <Icon name="sync" /> Refresh
          </button>
        </div>

        {/* Main Content - 3 Columns */}
        <div className="modal-content">
          {/* Left: Memory List */}
          <div className="memory-list-panel">
{tagFilter && (
                <div style={{ display: 'flex', alignItems: 'center', gap: '8px', margin: '0 0 8px 0', padding: '6px 10px', background: 'rgba(189,147,249,0.15)', border: '1px solid #bd93f9', borderRadius: '6px', fontSize: '0.85rem', color: '#f8f8f2' }}>
                  <span>Showing memories tagged <strong>{tagFilter}</strong></span>
                  <button onClick={() => { setReportSection('tags'); setShowReport(true); }} title="Return to the About me report to pick another tag" style={{ marginLeft: 'auto', background: 'none', border: '1px solid #8be9fd', color: '#8be9fd', borderRadius: '4px', padding: '2px 8px', cursor: 'pointer', fontSize: '0.8rem' }}>← About me</button>
                  <button onClick={() => { setTagFilter(''); setSearchQuery(''); }} style={{ background: 'none', border: '1px solid #bd93f9', color: '#bd93f9', borderRadius: '4px', padding: '2px 8px', cursor: 'pointer', fontSize: '0.8rem' }}>Show all</button>
                </div>
              )}
            {forgetHint('press Delete')}
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '10px' }}>
              <h3>Memories ({filteredMemories.length})</h3>
              {filteredMemories.length > 0 && (
                <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                  <label style={{ display: 'flex', alignItems: 'center', gap: '4px', fontSize: '0.9rem', cursor: 'pointer' }}>
                    <input
                      type="checkbox"
                      checked={selectAll}
                      onChange={handleSelectAll}
                      style={{ cursor: 'pointer' }}
                    />
                    Select All
                  </label>
                  {selectedMemoryIds.length > 0 && (
                    <button
                      onClick={handleBulkDelete}
                      className="delete-button"
                      style={{ padding: '4px 10px', fontSize: '0.85rem' }}
                    >
                      <Icon name="trash" /> Delete ({selectedMemoryIds.length})
                    </button>
                  )}
                </div>
              )}
            </div>
            {isLoading ? (
              <div className="loading">Loading...</div>
            ) : filteredMemories.length === 0 ? (
              <div className="empty-state">
                {searchQuery ? 'No memories match your search' : 'No memories found'}
              </div>
            ) : (
              <div className="memory-list-scroll">
                {groupedDays.map((day) => (
                  <div key={day.key} className="memory-day">
                    <div className="memory-day-label">{dayLabel(day.date)}</div>
                    {day.groups.map((group) => group.items.length < 2 ? (
                      group.items.map((mem) => renderDesktopFact(mem, false))
                    ) : (
                      <div key={group.key} className="memory-group">
                        <div className="memory-group-said-label">What you said · {group.items.length} memories</div>
                        <div className={`memory-group-said ${openSaid.has(group.key) ? 'open' : ''}`} onClick={() => toggleSaid(group.key)} title={openSaid.has(group.key) ? 'Click to shorten' : 'Click to read the whole message'}>“{openSaid.has(group.key) ? group.said : oneLine(group.said, 140)}”</div>
                        {group.items.map((mem) => renderDesktopFact(mem, true))}
                      </div>
                    ))}
                  </div>
                ))}
              </div>
            )}
          </div>

          {/* Center: Memory Details */}
          <div className="memory-details-panel">
            {selectedMemory ? (
              <>
                <div className="memory-details-header">
                  <h3>{isEditing ? 'Edit Memory' : 'Memory Details'}</h3>
                  <div style={{ display: 'flex', gap: '8px' }}>
                    {isEditing ? (
                      <>
                        <button
                          onClick={handleSaveEdit}
                          className="save-button"
                        >
                          <Icon name="save" /> Save
                        </button>
                        <button
                          onClick={handleCancelEdit}
                          className="cancel-button"
                        >
                          <Icon name="close" /> Cancel
                        </button>
                      </>
                    ) : (
                      <>
                        <button
                          onClick={() => handleStartEdit(selectedMemory)}
                          className="edit-button"
                        >
                          <Icon name="edit" /> Edit
                        </button>
                        <button
                          onClick={() => handleDelete(selectedMemory.id)}
                          className="delete-button"
                        >
                          <Icon name="trash" /> Delete
                        </button>
                      </>
                    )}
                  </div>
                </div>

                {isEditing ? (
                  <div className="memory-details-content">
                    <div className="detail-row">
                      <strong>ID:</strong> {selectedMemory.id}
                    </div>
                    <div className="detail-row">
                      <strong>Title:</strong>
                      <input
                        type="text"
                        className="edit-input"
                        value={editFormData.title}
                        onChange={(e) => setEditFormData({ ...editFormData, title: e.target.value })}
                        placeholder="Enter title (optional)"
                      />
                    </div>
                    <div className="detail-row">
                      <strong>Namespace:</strong>
                      <select
                        className="edit-select"
                        value={editFormData.namespace}
                        onChange={(e) => setEditFormData({ ...editFormData, namespace: e.target.value })}
                      >
                        {namespaces.map((ns) => (
                          <option key={ns} value={ns}>
                            {ns.charAt(0).toUpperCase() + ns.slice(1)}
                          </option>
                        ))}
                      </select>
                    </div>
                    <div className="detail-section">
                      <strong>Content:</strong>
                      <textarea
                        className="edit-textarea"
                        value={editFormData.content}
                        onChange={(e) => setEditFormData({ ...editFormData, content: e.target.value })}
                        rows={8}
                      />
                    </div>
                    <div className="detail-section">
                      <strong>What you said:</strong>
                      <div style={{ color: '#6272a4', fontSize: '0.8rem', margin: '2px 0 4px' }}>Shared by every memory from this message; a change applies to all of them.</div>
                      <textarea
                        className="edit-textarea"
                        value={editFormData.original}
                        onChange={(e) => setEditFormData({ ...editFormData, original: e.target.value })}
                        rows={4}
                      />
                    </div>
                  </div>
                ) : (
                  <div className="memory-details-content">
                    <div className="detail-row">
                      <strong>ID:</strong> {selectedMemory.id}
                    </div>
                    {selectedMemory.title && (
                      <div className="detail-row">
                        <strong>Title:</strong> {selectedMemory.title}
                      </div>
                    )}
                    <div className="detail-row">
                      <strong>Namespace:</strong> {selectedMemory.namespace}
                    </div>
                    <div className="detail-row">
                      <strong>Created:</strong>{' '}
                      {new Date(selectedMemory.created_at).toLocaleString()}
                    </div>
                    <div className="detail-row">
                      <strong>Source:</strong> {selectedMemory.source_type || 'N/A'}
                    </div>
                    {selectedMemory.temporal_status === 'completed' && (
                      <div className="detail-row">
                        <strong>Status:</strong> done, by your answer to a check-in question. Kept as history and left out of recall.{' '}
                        <button type="button" onClick={() => handleMakeCurrent(selectedMemory.id)} className="edit-button" style={{ marginLeft: '8px' }} title="Not done after all: this memory is current again">
                          Not done after all
                        </button>
                      </div>
                    )}
                    {selectedMemory.temporal_status === 'superseded' && (
                      <div className="detail-row">
                        <strong>Status:</strong> replaced by a newer memory. Kept as history and left out of recall.{' '}
                        <button type="button" onClick={() => handleMakeCurrent(selectedMemory.id)} className="edit-button" style={{ marginLeft: '8px' }} title="This memory becomes current again; both are kept">
                          Undo replacement
                        </button>
                      </div>
                    )}
                    {selectedMemory.expires_at && !selectedMemory.temporal_status && (
                      <div className="detail-row">
                        <strong>Status:</strong> {passingText(selectedMemory)}{' '}
                        <button type="button" onClick={() => handleKeep(selectedMemory.id)} className="edit-button" style={{ marginLeft: '8px' }} title="This memory stops expiring and stays in recall for good">
                          Keep as a long-term memory
                        </button>
                      </div>
                    )}
                    {hasConversation && onOpenConversation && (
                      <div className="detail-row">
                        <button
                          type="button"
                          className="edit-button"
                          style={{ height: '36px', padding: '0 14px' }}
                          title="Open the conversation this memory came from, at the exchange that produced it"
                          onClick={() => onOpenConversation(selectedMemory)}
                        ><Icon name="chat" /> Open conversation</button>
                      </div>
                    )}
                    <div className="detail-section">
                      <strong>Content:</strong>
                      <div className="content-box">
                        {selectedMemory.content}
                      </div>
                    </div>
                    {selectedMemory.original_text && (
                      <div className="detail-section">
                        <strong>What you said:</strong>
                        <div className="content-box" style={{ color: '#9aa5c4', fontStyle: 'italic' }}>
                          {selectedMemory.original_text}
                        </div>
                      </div>
                    )}
                    {selectedMemory.entities_detected && selectedMemory.entities_detected.length > 0 && (
                      <div className="detail-row">
                        <strong>Entities:</strong>
                        <div className="tags-container">
                          {selectedMemory.entities_detected.map((entity, i) => (
                            <span
                              key={i}
                              className="tag"
                              style={{
                                background: '#8be9fd',
                                color: '#282a36',
                                fontFamily: 'monospace',
                                fontSize: '0.85rem'
                              }}
                              title={`${entity.label || 'ENTITY'} (confidence: ${(entity.score * 100).toFixed(0)}%)`}
                            >
                              {entity.word}
                            </span>
                          ))}
                        </div>
                      </div>
                    )}
                    {selectedMemory.event_type && (
                      <div className="detail-row">
                        <strong>Event Type:</strong> {selectedMemory.event_type}
                        {selectedMemory.event_date && (() => {
                          // The event date is a day, stored as midnight UTC; read as an instant and
                          // shown in local time it came out a day early west of Greenwich (2026-11-09).
                          const m = /^(\d{4})-(\d{2})-(\d{2})/.exec(String(selectedMemory.event_date));
                          const d = m ? new Date(+m[1], +m[2] - 1, +m[3]) : new Date(selectedMemory.event_date);
                          return !isNaN(d.getTime()) ? (
                            <span style={{ marginLeft: '8px', color: '#9aa5c4' }}>
                              ({d.toLocaleDateString()})
                            </span>
                          ) : null;
                        })()}
                      </div>
                    )}
                  </div>
                )}
              </>
            ) : (
              <div className="empty-state">
                Select a memory to view details
              </div>
            )}
          </div>

          {/* Right: Relationships */}
          <div className="relationships-panel">
            {selectedMemory ? (
              <>
                <div className="relationships-header">
                  <h3>Relationships ({relationships.length})</h3>
                  <button
                    onClick={() => setShowGraphModal(true)}
                    className="graph-button"
                    disabled={!selectedMemory}
                    title={selectedMemory ? "View interactive knowledge graph" : "Select a memory first"}
                  >
                    <Icon name="map" /> View on the map
                  </button>
                </div>
                {relationships.length === 0 ? (
                  <div className="empty-state">
                    No relationships yet
                  </div>
                ) : (
                  <div className="relationships-list">
                    {relationships.map((rel, i) => (
                      <div key={i} className="relationship-item">
                        <div className="relationship-header">
                          <select
                            className="relationship-type-select"
                            value={rel.relation_type}
                            onChange={(e) => handleUpdateRelationType(rel.id, e.target.value)}
                            title="Change relationship type"
                          >
                            <option value="related">related</option>
                            <option value="contradicts">contradicts</option>
                            <option value="updates">updates</option>
                            <option value="resolves">resolves</option>
                          </select>
                          <span className="relationship-direction">
                            {rel.direction === 'outgoing' ? '→' : '←'}
                          </span>
                          {rel.relation_type === 'updates' && rel.direction === 'outgoing' && (
                            <button
                              type="button"
                              className="edit-button"
                              style={{ height: '28px', padding: '0 10px', fontSize: '0.8rem' }}
                              title="The memory this one replaced becomes current again; both are kept"
                              onClick={() => handleMakeCurrent(rel.related_memory_id)}
                            >
                              Revert to previous
                            </button>
                          )}
                          <button
                            onClick={() => handleDeleteRelationship(rel.id)}
                            className="delete-rel-button"
                            title="Delete this relationship"
                          >
                            ✕
                          </button>
                        </div>
                        <div className="relationship-details">
                          {rel.related_memory ? (
                            <>
                              <div style={{ marginBottom: '8px', borderBottom: '1px solid #44475a', paddingBottom: '8px' }}>
                                <strong
                                  style={{
                                    color: '#8be9fd',
                                    cursor: 'pointer',
                                    textDecoration: 'underline'
                                  }}
                                  onClick={async () => {
                                    try {
                                      const full = await invoke('get_memory', { memoryId: rel.related_memory.id });
                                      if (full) { setSelectedMemory(full); fetchRelationships(full.id); }
                                    } catch { setSelectedMemory(rel.related_memory); }
                                  }}
                                  title="Click to view this memory"
                                >
                                  {rel.related_memory.title || 'Untitled'}
                                </strong>
                                <div style={{
                                  fontSize: '0.85rem',
                                  color: '#f8f8f2',
                                  marginTop: '4px',
                                  maxHeight: '60px',
                                  overflow: 'hidden',
                                  textOverflow: 'ellipsis'
                                }}>
                                  {rel.related_memory.content.substring(0, 100)}...
                                </div>
                              </div>
                            </>
                          ) : (
                            <div style={{ color: '#ff5555', fontSize: '0.85rem' }}>
                              <strong>Failed to load memory</strong> (ID: {rel.related_memory_id})
                            </div>
                          )}
                          <div>
                            <strong>Confidence:</strong> {(rel.confidence * 100).toFixed(0)}%
                          </div>
                          <div>
                            <strong>Created:</strong>{' '}
                            {new Date(rel.created_at).toLocaleDateString()}
                          </div>
                          {rel.notes && (
                            <div>
                              <strong>Notes:</strong> {rel.notes}
                            </div>
                          )}
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </>
            ) : (
              <div className="empty-state">
                Select a memory to view relationships
              </div>
            )}
          </div>
        </div>

    </ControlsPage>
    {reportModal}
    {KeySaveModal}

    {/* Graph Modal */}
    {showGraphModal && selectedMemory && (
      <MemoryGraphModal
        isOpen={showGraphModal}
        onClose={() => setShowGraphModal(false)}
        memoryId={selectedMemory.id}
        userId={userId}
        onNavigate={async (newMemoryId) => {
          // Fetch the memory by ID from API (not just cached list)
          // This ensures we can navigate to ANY memory in the graph, not just the 8 recent ones
          try {
            const memory = await invoke('get_memory', { memoryId: newMemoryId });
            if (!memory) {
              throw new Error(`Failed to fetch memory ${newMemoryId}`);
            }

            setSelectedMemory(memory);
            setShowGraphModal(false);
            // Fetch relationships for the new memory
            fetchRelationships(newMemoryId);
          } catch (error) {
            console.error('Failed to navigate to memory:', error);
            alert(`Error loading memory: ${error.message}`);
          }
        }}
      />
    )}
    </>
  );
}
