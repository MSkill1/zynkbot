import React, { useState, useEffect, useRef } from "react";
import Icon from './Icon';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { openUrl } from '@tauri-apps/plugin-opener';
import CostGuideModal from "./CostGuideModal";
import "../styles/APIKeyModal.css";
import { confirmDialog } from '../utils/confirmDialog';
import { withSiteLists, plainName, markTold, PROVIDER_OF_KEY } from '../utils/cloudModels';

const POPULAR_MODELS = [
  "llama3.2:3b",
  "llama3.1:8b",
  "mistral:7b",
  "phi4-mini:3.8b",
  "gemma3:4b",
  "codellama:7b",
];

// The lists built into this copy. Since 2026-12-31 the site's answer to the once-a-day
// version check may carry newer ones, which are laid over these (utils/cloudModels.js).
// When a list or a default changes here, bring BUILT_IN_CHECKED in
// src-tauri/src/cloud_models.rs to the same day: a test there reads this file.
export const PROVIDERS = [
  {
    name: "Anthropic (Claude)",
    key: "ANTHROPIC_API_KEY",
    modelKey: "ANTHROPIC_MODEL",
    placeholder: "sk-ant-...",
    link: "https://console.anthropic.com/settings/keys",
    billing: "https://console.anthropic.com/settings/billing",
    description: "Claude models. A Claude key also gives web search through Anthropic's own search.",
    models: [
      // Brought up to what Anthropic's own list of models offers on 2026-12-10, each new
      // one tried with a real call. Opus 4.1 and Sonnet 4.5 are switched off and left out.
      // The default is the newest Sonnet since 2026-12-10 (Matt: "the default should always be
      // the newest models"); measured against the one before it, docs/BENCHMARKS.md 5h.
      { id: "claude-sonnet-5-5", label: "Claude Sonnet 5.5" },
      { id: "claude-sonnet-5", label: "Claude Sonnet 5" },
      { id: "claude-opus-5-5", label: "Claude Opus 5.5" },
      { id: "claude-opus-5", label: "Claude Opus 5" },
      { id: "claude-haiku-5-5", label: "Claude Haiku 5.5 (fast, low cost)" },
      { id: "claude-fable-5-2", label: "Claude Fable 5.2 (most capable, costly)" },
      { id: "claude-fable-5-1", label: "Claude Fable 5.1" },
      { id: "claude-fable-5", label: "Claude Fable 5" },
      { id: "claude-opus-4-8", label: "Claude Opus 4.8" },
      { id: "claude-opus-4-7", label: "Claude Opus 4.7" },
      { id: "claude-opus-4-6", label: "Claude Opus 4.6" },
      { id: "claude-opus-4-5-20251101", label: "Claude Opus 4.5" },
      { id: "claude-sonnet-4-6", label: "Claude Sonnet 4.6" },
      { id: "claude-haiku-4-5-20251001", label: "Claude Haiku 4.5" },
    ],
    defaultModel: "claude-sonnet-5-5",
  },
  {
    name: "OpenAI (GPT)",
    key: "OPENAI_API_KEY",
    modelKey: "OPENAI_MODEL",
    placeholder: "sk-...",
    link: "https://platform.openai.com/api-keys",
    billing: "https://platform.openai.com/settings/organization/billing/overview",
    description: "GPT models. Recommended: an OpenAI key also gives Whisper dictation and web search through OpenAI's own search.",
    models: [
      // No "-pro" variants (gpt-5.x-pro, o1-pro) on purpose: OpenAI serves those only
      // through its Responses API, and every request here goes to /v1/chat/completions,
      // which answers 404 "This is not a chat model" (hit in ensemble mode, 2026-09-12).
      // A pro id that is still stored from an older build is mapped to its chat sibling
      // in src-tauri/src/llm/openai.rs (chat_model_for).
      // Brought up to OpenAI's own list on 2026-12-10, each new one tried with a real call
      // to /v1/chat/completions. GPT-6 comes in four sizes that OpenAI names Astra (the
      // most capable), Sol (everyday), Terra (fast) and Luna (smallest). GPT-4.1 Nano,
      // o4-mini and o1 are no longer offered and are left out. On 2026-12-17: GPT-6.3 Astra
      // added after a real call; GPT-5, GPT-5 Mini, GPT-5 Nano and o3 taken out, since OpenAI
      // withdrew them on 16 December (a stored one is answered by its neighbor, openai.rs).
      { id: "gpt-6.2-sol", label: "GPT-6.2 Sol (everyday)" },
      { id: "gpt-6.3-astra", label: "GPT-6.3 Astra (most capable, costly)" },
      { id: "gpt-6.2-astra", label: "GPT-6.2 Astra" },
      { id: "gpt-6.1-terra", label: "GPT-6.1 Terra (fast)" },
      { id: "gpt-6-luna", label: "GPT-6 Luna (smallest, low cost)" },
      { id: "gpt-5.6-sol", label: "GPT-5.6 Sol" },
      { id: "gpt-5.6-terra", label: "GPT-5.6 Terra" },
      { id: "gpt-5.6-luna", label: "GPT-5.6 Luna" },
      { id: "gpt-5.5", label: "GPT-5.5" },
      { id: "gpt-5.4", label: "GPT-5.4" },
      { id: "gpt-5.4-mini", label: "GPT-5.4 Mini" },
      { id: "gpt-5.4-nano", label: "GPT-5.4 Nano" },
      { id: "gpt-5.2", label: "GPT-5.2" },
      { id: "gpt-5.1", label: "GPT-5.1" },
      { id: "gpt-4.1", label: "GPT-4.1" },
      { id: "gpt-4.1-mini", label: "GPT-4.1 Mini" },
      { id: "gpt-4o", label: "GPT-4o (classic)" },
      { id: "gpt-4o-mini", label: "GPT-4o Mini" },
    ],
    defaultModel: "gpt-6.2-sol",
  },
  {
    name: "xAI (Grok)",
    key: "XAI_API_KEY",
    modelKey: "XAI_MODEL",
    placeholder: "xai-...",
    link: "https://console.x.ai/",
    billing: "https://console.x.ai/",
    description: "Grok models. A Grok key also gives web search through xAI's own search.",
    models: [
      // Grok 4.7 and 4.6 added 2026-12-10, each tried with a real call.
      { id: "grok-4.7", label: "Grok 4.7" },
      { id: "grok-4.6", label: "Grok 4.6" },
      { id: "grok-4.5", label: "Grok 4.5" },
      { id: "grok-4.3", label: "Grok 4.3" },
      { id: "grok-4.20-0309-reasoning", label: "Grok 4.20 Reasoning" },
      { id: "grok-4.20-0309-non-reasoning", label: "Grok 4.20 Non-Reasoning" },
    ],
    defaultModel: "grok-4.7",
  },
  {
    name: "Mistral",
    key: "MISTRAL_API_KEY",
    modelKey: "MISTRAL_MODEL",
    placeholder: "...",
    link: "https://console.mistral.ai/api-keys",
    billing: "https://console.mistral.ai/billing",
    description: "Mistral and Codestral models. A Mistral key also gives web search through Mistral's own search.",
    models: [
      { id: "mistral-large-latest", label: "Mistral Large" },
      { id: "mistral-medium-latest", label: "Mistral Medium" },
      { id: "mistral-small-latest", label: "Mistral Small" },
      { id: "codestral-latest", label: "Codestral (code)" },
      { id: "magistral-medium-latest", label: "Magistral Medium (reasoning)" },
      { id: "magistral-small-latest", label: "Magistral Small (reasoning)" },
      { id: "ministral-14b-latest", label: "Ministral 14B" },
      { id: "ministral-8b-latest", label: "Ministral 8B" },
      { id: "ministral-3b-latest", label: "Ministral 3B (fast)" },
    ],
    defaultModel: "mistral-large-latest",
  },
  // DeepSeek's cloud service was listed here from 7 to 9 December 2026 and taken out (Matt,
  // 2026-12-09). It worked: on 29 questions it gave the same answers as Claude and OpenAI on
  // general questions and refused on China's own topics. Its policy keeps what is sent on
  // servers in China for as long as it finds necessary, with no setting to stop training,
  // and every question to a cloud model carries memories with it. See the CHANGELOG.
];

/** `embedded`: rendered inside the Current Model page (ui-redo, 2026-10-24) without its own
 *  overlay, title or close button; `isOpen` is then ignored. `openGroup`: one company's box
 *  to show open from the start, for someone who came from the notice of a newer model. */
export default function APIKeyModal({ isOpen, onClose, onKeysChanged, embedded = false, openGroup = null }) {
  const [apiKeys, setApiKeys] = useState({});
  const [editingKey, setEditingKey] = useState(null);
  const [tempValue, setTempValue] = useState("");
  const [isSaving, setIsSaving] = useState(false);
  const [showKeys, setShowKeys] = useState({});
  const [showCostGuide, setShowCostGuide] = useState(false);
  const [modelSelections, setModelSelections] = useState({});
  // The site's lists of models, when it sent any this copy may use; null leaves the
  // built-in lists as they are.
  const [siteLists, setSiteLists] = useState(null);
  useEffect(() => {
    invoke('cloud_model_lists').then((lists) => setSiteLists(lists || null)).catch(() => {});
  }, []);
  const providers = withSiteLists(PROVIDERS, siteLists);
  // The box opened for the notice of a newer model sits far down the Current Model page on
  // a phone: it is brought into view once.
  useEffect(() => {
    if (!openGroup) return undefined;
    const t = setTimeout(() => {
      const box = document.querySelector(`[data-provider="${openGroup}"]`);
      if (box && box.scrollIntoView) box.scrollIntoView({ block: 'center' });
    }, 300);
    return () => clearTimeout(t);
  }, [openGroup]);
  const [pushingKeys, setPushingKeys] = useState(false);
  const [pushKeysMsg, setPushKeysMsg] = useState('');

  const PUSHABLE_KEYS = [
    'ANTHROPIC_API_KEY', 'ANTHROPIC_MODEL',
    'OPENAI_API_KEY',    'OPENAI_MODEL',
    'XAI_API_KEY',       'XAI_MODEL',
    'MISTRAL_API_KEY',   'MISTRAL_MODEL',
    // No CUSTOM_* here: the custom endpoint is machine-local. A phone reaches Ollama
    // through the desktop's proxy, which substitutes the desktop's selected model.
    // Backup storage (set in Memory Manager → Storage) rides along too.
    'R2_ENDPOINT',       'R2_ACCESS_KEY_ID', 'R2_SECRET_ACCESS_KEY', 'R2_BUCKET',
    'BRAVE_SEARCH_API_KEY', 'SEARXNG_URL',
  ];

  const handlePushAllKeys = async () => {
    setPushingKeys(true); setPushKeysMsg('');
    try {
      const keys = await invoke('get_api_keys');
      const entries = PUSHABLE_KEYS.map(k => [k, keys[k]]).filter(([, v]) => v && v.trim());
      if (entries.length === 0) { setPushKeysMsg('No keys configured.'); return; }
      // One call for all keys. Calling propagate_api_key per key re-ran the peer
      // loop each time, so a single unreachable peer cost its timeout once per
      // key and the button appeared to hang for minutes.
      const res = await invoke('propagate_api_keys', { entries });
      // Since the sync rebuild the keys are queued and delivered on each device's next
      // sync — within a minute when it is on, and when it next comes on otherwise.
      setPushKeysMsg(
        res.peers
          ? `✓ ${entries.length} key${entries.length !== 1 ? 's' : ''} queued for ${res.peers} device(s) — delivered on their next sync`
          : '✓ Saved — no paired devices to deliver to yet'
      );
      setTimeout(() => setPushKeysMsg(''), 4000);
    } catch (e) {
      setPushKeysMsg('Failed: ' + String(e));
    } finally {
      setPushingKeys(false);
    }
  };

  const [showOllama, setShowOllama] = useState(false);
  // Each group folds (Matt, 2026-10-29: the page got long). Closed on open; the header
  // still shows whether the key is set.
  const [openGroups, setOpenGroups] = useState(() => (openGroup ? { [openGroup]: true } : {}));
  const toggleGroup = (k) => setOpenGroups(g => ({ ...g, [k]: !g[k] }));
  const [ollamaLive, setOllamaLive] = useState(null); // {state, models} desktop-only live probe

  // Custom endpoint state
  const [customUrl, setCustomUrl] = useState("");
  // Web search for local models (2026-10-27): a Brave key or a SearXNG server address.
  const [braveKey, setBraveKey] = useState("");
  const [searxUrl, setSearxUrl] = useState("");
  const [savingWebSearch, setSavingWebSearch] = useState(false);
  const [webSearchStatus, setWebSearchStatus] = useState(null);
  const [customApiKey, setCustomApiKey] = useState("");
  const [customModel, setCustomModel] = useState("");
  const [availableCustomModels, setAvailableCustomModels] = useState([]);
  const [customStatus, setCustomStatus] = useState({ type: "idle", message: "" });
  const [isFetchingModels, setIsFetchingModels] = useState(false);
  const [isSavingCustom, setIsSavingCustom] = useState(false);
  const [syncPeers, setSyncPeers] = useState([]);
  const [isConnecting, setIsConnecting] = useState(false);

  const isAndroid = /Android/i.test(navigator.userAgent);

  // Pull model state
  const [pullModelName, setPullModelName] = useState("");
  const [isPulling, setIsPulling] = useState(false);
  const [pullLog, setPullLog] = useState([]);
  const pullLogRef = useRef(null);

  // Stop model state
  const [isStopping, setIsStopping] = useState(false);
  const [stopMsg, setStopMsg] = useState("");

  useEffect(() => {
    if (isOpen || embedded) {
      loadAPIKeys();
      if (!isAndroid) {
        invoke('ollama_status').then(setOllamaLive).catch(() => setOllamaLive(null));
      }
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isOpen, embedded]);

  // Refresh keys when a peer pushes one to this device
  useEffect(() => {
    let unlisten;
    listen('api-keys-updated', () => { loadAPIKeys(); })
      .then(fn => { unlisten = fn; })
      .catch(() => {});
    return () => { if (typeof unlisten === 'function') unlisten(); };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const loadAPIKeys = async () => {
    try {
      const keys = await invoke('get_api_keys');
      setApiKeys(keys);
      if (keys.CUSTOM_API_URL) setCustomUrl(keys.CUSTOM_API_URL);
      if (keys.CUSTOM_API_KEY) setCustomApiKey(keys.CUSTOM_API_KEY);
      if (keys.CUSTOM_MODEL) setCustomModel(keys.CUSTOM_MODEL);
      setBraveKey(keys.BRAVE_SEARCH_API_KEY || "");
      setSearxUrl(keys.SEARXNG_URL || "");

      const selections = {};
      for (const p of PROVIDERS) {
        if (p.modelKey) {
          selections[p.modelKey] = keys[p.modelKey] || p.defaultModel;
        }
      }
      setModelSelections(selections);

      // Pre-fill Ollama default URL on desktop if nothing configured yet
      if (!keys.CUSTOM_API_URL && !isAndroid) {
        setCustomUrl("http://localhost:11434/v1");
      }

      // Auto-populate model list if URL is already configured
      if (keys.CUSTOM_API_URL) {
        autoFetchModels(keys.CUSTOM_API_URL, keys.CUSTOM_API_KEY || "", keys.CUSTOM_MODEL || "");
      }
    } catch (error) {
      console.error("Error loading API keys:", error);
    }
    try {
      // Collect peer-aware Ollama buttons from both ZynkSync peers and ZynkLink-only devices
      const [syncPeers, linkedDevices] = await Promise.allSettled([
        invoke('get_zynksync_peers'),
        invoke('get_linked_devices'),
      ]);

      const seen = new Set();
      const merged = [];

      const addDevice = (d, host, port, name, id) => {
        if (!id || !host || seen.has(id)) return;
        seen.add(id);
        merged.push({ device_id: id, device_name: name, host, port });
      };

      if (syncPeers.status === 'fulfilled') {
        for (const p of (syncPeers.value || [])) {
          if (p.paired) addDevice(p, p.host, p.port, p.device_name, p.device_id);
        }
      }
      if (linkedDevices.status === 'fulfilled') {
        for (const d of (linkedDevices.value || [])) {
          addDevice(d, d.host, d.port, d.device_name, d.device_id);
        }
      }

      setSyncPeers(merged);
    } catch (_) {}
  };

  const autoFetchModels = async (url, apiKey, savedModel) => {
    try {
      const models = await invoke('fetch_custom_models', {
        baseUrl: url.trim(),
        apiKey: apiKey.trim()
      });
      setAvailableCustomModels(models);
      if (models.length > 0) {
        setCustomStatus({ type: "success", message: `✓ Connected — ${models.length} model(s) available` });
        if (!savedModel) setCustomModel(models[0]);
      }
    } catch (_) {
      // Silent — user can manually fetch if offline
    }
  };

  const handleSave = async (providerKey) => {
    if (!tempValue.trim()) {
      alert("API key cannot be empty");
      return;
    }

    setIsSaving(true);
    const savedValue = tempValue.trim();
    try {
      await invoke('set_api_key', { key: providerKey, value: savedValue });

      setApiKeys(prev => ({ ...prev, [providerKey]: savedValue }));
      setEditingKey(null);
      setTempValue("");
      console.log(`✅ Saved ${providerKey}`);

      if (onKeysChanged) onKeysChanged();

      // Offer to propagate to sync peers
      try {
        const peers = await invoke('get_zynksync_peers');
        const onlinePeers = (peers || []).filter(p => p.is_online);
        if (onlinePeers.length > 0) {
          const confirmed = await confirmDialog(
            `Send this key to your ${onlinePeers.length} other device${onlinePeers.length > 1 ? 's' : ''}?\n\n` +
            `Your API key travels encrypted, peer-to-peer, directly between your devices. ` +
            `It does not touch the internet.`
          );
          if (confirmed) {
            const result = await invoke('propagate_api_key', { key: providerKey, value: savedValue });
            console.log(`[API Key] Queued for ${result.peers} device(s)`);
          }
        }
      } catch (e) {
        // Propagation is best-effort — don't surface errors to user
        console.debug('[API Key] Propagation skipped:', e);
      }
    } catch (error) {
      console.error(`Error saving ${providerKey}:`, error);
      alert(`Failed to save API key: ${error}`);
    } finally {
      setIsSaving(false);
    }
  };

  const handleDelete = async (providerKey) => {
    const confirmed = await confirmDialog(
      `Remove ${providerKey}?\n\n` +
      `You can add it back later if needed.`
    );

    if (!confirmed) return;

    try {
      await invoke('remove_api_key', { key: providerKey });

      setApiKeys(prev => {
        const updated = { ...prev };
        delete updated[providerKey];
        return updated;
      });

      console.log(`🗑️ Removed ${providerKey}`);

      if (onKeysChanged) {
        onKeysChanged();
      }
    } catch (error) {
      console.error(`Error removing ${providerKey}:`, error);
      alert(`Failed to remove API key: ${error}`);
    }
  };

  const handleModelSelect = async (modelKey, value) => {
    setModelSelections(prev => ({ ...prev, [modelKey]: value }));
    try {
      await invoke('set_api_key', { key: modelKey, value });
    } catch (e) {
      console.error('Failed to save model preference:', e);
    }
  };

  const handleFetchCustomModels = async () => {
    if (!customUrl.trim()) {
      setCustomStatus({ type: "error", message: "Enter a base URL first (e.g. http://localhost:11434/v1)" });
      return;
    }
    setIsFetchingModels(true);
    setCustomStatus({ type: "idle", message: "" });
    try {
      const models = await invoke('fetch_custom_models', {
        baseUrl: customUrl.trim(),
        apiKey: customApiKey.trim()
      });
      setAvailableCustomModels(models);
      if (models.length === 0) {
        setCustomStatus({ type: "error", message: "Connected but no models found. Pull a model first (e.g. ollama pull llama3.1:8b)" });
      } else {
        setCustomStatus({ type: "success", message: `✓ Connected — ${models.length} model(s) available` });
        if (!customModel) setCustomModel(models[0]);
      }
    } catch (err) {
      setCustomStatus({ type: "error", message: String(err) });
      setAvailableCustomModels([]);
    } finally {
      setIsFetchingModels(false);
    }
  };

  const handleSaveWebSearch = async () => {
    setSavingWebSearch(true); setWebSearchStatus(null);
    try {
      const key = braveKey.trim();
      const url = searxUrl.trim();
      if (url && !/^https?:\/\//i.test(url)) throw new Error('The search server address must start with http:// or https://');
      if (key) await invoke('set_api_key', { key: 'BRAVE_SEARCH_API_KEY', value: key }); else await invoke('remove_api_key', { key: 'BRAVE_SEARCH_API_KEY' });
      if (url) await invoke('set_api_key', { key: 'SEARXNG_URL', value: url }); else await invoke('remove_api_key', { key: 'SEARXNG_URL' });
      setApiKeys(prev => ({ ...prev, BRAVE_SEARCH_API_KEY: key, SEARXNG_URL: url }));
      setWebSearchStatus({ type: 'success', message: key ? '✓ Saved. Local-model searches use Brave.' : url ? '✓ Saved. Local-model searches use your search server.' : '✓ Saved. Local-model searches use DuckDuckGo.' });
      if (onKeysChanged) onKeysChanged();
    } catch (err) {
      setWebSearchStatus({ type: 'error', message: `Failed to save: ${err.message || err}` });
    } finally {
      setSavingWebSearch(false);
    }
  };

  const handleSaveCustom = async () => {
    if (!customUrl.trim()) {
      setCustomStatus({ type: "error", message: "Base URL is required" });
      return;
    }
    if (!customModel.trim()) {
      setCustomStatus({ type: "error", message: "Select a model first" });
      return;
    }
    setIsSavingCustom(true);
    try {
      await invoke('set_api_key', { key: 'CUSTOM_API_URL', value: customUrl.trim() });
      if (customApiKey.trim()) {
        await invoke('set_api_key', { key: 'CUSTOM_API_KEY', value: customApiKey.trim() });
      } else {
        await invoke('remove_api_key', { key: 'CUSTOM_API_KEY' });
      }
      await invoke('set_api_key', { key: 'CUSTOM_MODEL', value: customModel.trim() });
      setApiKeys(prev => ({ ...prev, CUSTOM_API_URL: customUrl.trim(), CUSTOM_MODEL: customModel.trim() }));
      setCustomStatus({ type: "success", message: "✓ Saved — select \"Custom / Ollama\" from the model picker" });
      if (onKeysChanged) onKeysChanged();
    } catch (err) {
      setCustomStatus({ type: "error", message: `Failed to save: ${err}` });
    } finally {
      setIsSavingCustom(false);
    }
  };

  const handleRemoveCustom = async () => {
    if (!await confirmDialog("Remove custom endpoint configuration?")) return;
    try {
      await invoke('remove_api_key', { key: 'CUSTOM_API_URL' });
      await invoke('remove_api_key', { key: 'CUSTOM_API_KEY' });
      await invoke('remove_api_key', { key: 'CUSTOM_MODEL' });
      setCustomUrl("");
      setCustomApiKey("");
      setCustomModel("");
      setAvailableCustomModels([]);
      setCustomStatus({ type: "idle", message: "" });
      setApiKeys(prev => {
        const u = { ...prev };
        delete u.CUSTOM_API_URL; delete u.CUSTOM_API_KEY; delete u.CUSTOM_MODEL;
        return u;
      });
      if (onKeysChanged) onKeysChanged();
    } catch (err) {
      alert(`Failed to remove: ${err}`);
    }
  };

  const handleConnectToDesktop = async (peer) => {
    setIsConnecting(true);
    setCustomStatus({ type: "idle", message: "" });
    const proxyUrl = `https://${peer.host}:${peer.port}/api/ollama/v1`;
    // The phone never picks a model. The desktop's proxy replaces whatever model name
    // a request carries with the model selected on the desktop, so "desktop" here is
    // only a placeholder that keeps the backend's "custom endpoint configured" checks
    // (CUSTOM_API_URL + CUSTOM_MODEL) satisfied.
    const model = 'desktop';
    try {
      await invoke('set_api_key', { key: 'CUSTOM_API_URL', value: proxyUrl });
      await invoke('set_api_key', { key: 'CUSTOM_MODEL', value: model });
      await invoke('remove_api_key', { key: 'CUSTOM_API_KEY' });
      setCustomUrl(proxyUrl);
      setCustomModel(model);
      setApiKeys(prev => ({ ...prev, CUSTOM_API_URL: proxyUrl, CUSTOM_MODEL: model }));
      delete apiKeys.CUSTOM_API_KEY;
      setCustomStatus({ type: "success", message: `✓ Connected to ${peer.device_name} — uses whichever Ollama model is selected on that desktop` });
      // Auto-select the custom backend so the user doesn't have to change it manually
      // (especially important on Android where no local models exist to fall back to).
      localStorage.setItem('zynkbot_preferred_model', 'custom');
      if (onKeysChanged) onKeysChanged();
    } catch (err) {
      setCustomStatus({ type: "error", message: String(err) });
    } finally {
      setIsConnecting(false);
    }
  };

  const handlePullModel = async () => {
    const name = pullModelName.trim();
    if (!name) return;
    setIsPulling(true);
    setPullLog([]);

    const unlisten = await listen('ollama-pull-progress', (event) => {
      setPullLog(prev => {
        const next = [...prev, event.payload];
        setTimeout(() => {
          if (pullLogRef.current) {
            pullLogRef.current.scrollTop = pullLogRef.current.scrollHeight;
          }
        }, 0);
        return next;
      });
    });

    try {
      await invoke('pull_ollama_model', { modelName: name });
      // Refresh available models list if URL is set
      if (customUrl.trim()) {
        handleFetchCustomModels();
      }
    } catch (err) {
      setPullLog(prev => [...prev, `❌ ${err}`]);
    } finally {
      unlisten();
      setIsPulling(false);
    }
  };

  const handleStopModel = async () => {
    const model = customModel.trim();
    if (!model) return;
    setIsStopping(true);
    setStopMsg("");
    try {
      const msg = await invoke('stop_ollama_model', { modelName: model });
      setStopMsg(msg);
    } catch (err) {
      setStopMsg(`❌ ${err}`);
    } finally {
      setIsStopping(false);
    }
  };

  const maskKey = (key) => {
    if (!key) return "";
    if (key.length <= 4) return "•".repeat(key.length);
    return key.substring(0, 4) + "•".repeat(20);
  };

  const isConfigured = (providerKey) => {
    return apiKeys[providerKey] && apiKeys[providerKey].length > 0;
  };

  const isCustomConfigured = () => apiKeys.CUSTOM_API_URL && apiKeys.CUSTOM_MODEL;

  if (!isOpen && !embedded) return null;

  return (
    <>
    <CostGuideModal isOpen={showCostGuide} onClose={() => setShowCostGuide(false)} />
    <div className={embedded ? 'api-keys-embedded' : 'modal-overlay'} onClick={embedded ? undefined : onClose}>
      <div className={embedded ? 'api-keys-embedded-body' : 'api-key-modal-container'} onClick={(e) => e.stopPropagation()}>
        <div style={{ display: 'flex', alignItems: 'center', gap: '12px', flexWrap: 'wrap', marginBottom: '4px' }}>
          {embedded ? <b style={{ fontSize: '1rem' }}><Icon name="key" /> Keys and servers</b> : <h2 style={{ margin: 0 }}>API Key Management</h2>}
          <button
            onClick={handlePushAllKeys}
            disabled={pushingKeys}
            style={{ background: '#ffb86c', border: 'none', color: '#282a36', padding: '5px 12px', borderRadius: '4px', cursor: pushingKeys ? 'wait' : 'pointer', fontWeight: 'bold', fontSize: '0.8rem', opacity: pushingKeys ? 0.6 : 1, flexShrink: 0 }}
            title="Push all configured API keys to online ZynkSync devices"
          >
            {pushingKeys ? '…' : '🔑 Push to all devices'}
          </button>
          {pushKeysMsg && <span style={{ fontSize: '0.8rem', color: pushKeysMsg.startsWith('✓') ? '#50fa7b' : '#ff5555' }}>{pushKeysMsg}</span>}
        </div>
        <p className="modal-subtitle">
          Configure your AI provider API keys to enable cloud models.{' '}
          <button
            onClick={() => setShowCostGuide(true)}
            style={{ background: 'none', border: 'none', color: '#50fa7b', cursor: 'pointer', fontSize: 'inherit', padding: 0 }}
          ><Icon name="wallet" /><span style={{ textDecoration: 'underline' }}>What will this cost?</span></button>
        </p>

        <div className="api-keys-list">
          {providers.map(provider => (
            <div key={provider.key} className="api-key-item" data-provider={provider.key}>
              <div className="provider-header" onClick={() => toggleGroup(provider.key)} style={{ cursor: 'pointer', userSelect: 'none' }}>
                <div className="provider-info">
                  <span className="provider-name">{provider.name}</span>
                  <span className="provider-description">{provider.description}</span>
                </div>
                <div className="provider-status">
                  {isConfigured(provider.key) ? (
                    <span className="status-configured"><Icon name="done" /> Configured</span>
                  ) : (
                    <span className="status-missing"><Icon name="warning" /> Not set</span>
                  )}
                  <span style={{ color: '#9aa5c4', marginLeft: '8px' }}>{openGroups[provider.key] ? '▾' : '▸'}</span>
                </div>
              </div>

              {openGroups[provider.key] && (<>
              {editingKey === provider.key ? (
                <div className="key-edit-mode">
                  <input
                    type="text"
                    value={tempValue}
                    onChange={(e) => setTempValue(e.target.value)}
                    placeholder={provider.placeholder}
                    className="key-input"
                    autoFocus
                  />
                  <div className="key-actions">
                    <button
                      onClick={() => handleSave(provider.key)}
                      disabled={isSaving || !tempValue.trim()}
                      className="btn-save"
                    >
                      <Icon name="save" /> Save
                    </button>
                    <button
                      onClick={() => {
                        setEditingKey(null);
                        setTempValue("");
                      }}
                      className="btn-cancel"
                    >
                      <Icon name="close" /> Cancel
                    </button>
                  </div>
                </div>
              ) : (
                <div className="key-display-mode">
                  {isConfigured(provider.key) ? (
                    <>
                      <div className="key-value">
                        <span className={`key-value-text${showKeys[provider.key] ? ' revealed' : ''}`}>
                          {showKeys[provider.key]
                            ? apiKeys[provider.key]
                            : maskKey(apiKeys[provider.key])}
                        </span>
                        <button
                          onClick={() => setShowKeys(prev => ({
                            ...prev,
                            [provider.key]: !prev[provider.key]
                          }))}
                          className="btn-toggle-visibility"
                          title={showKeys[provider.key] ? "Hide key" : "Show key"}
                        >
                          👁️
                        </button>
                      </div>
                      <div className="key-actions">
                        <button
                          onClick={() => {
                            setEditingKey(provider.key);
                            setTempValue(apiKeys[provider.key] || "");
                          }}
                          className="btn-edit"
                        >
                          <Icon name="edit" /> Edit
                        </button>
                        <button
                          onClick={() => handleDelete(provider.key)}
                          className="btn-delete"
                        >
                          <Icon name="trash" /> Remove
                        </button>
                        {/* With a key already stored, the reason to open the provider's
                            site is almost always billing (topping up credits), not
                            another key — the button used to say "Get Key" either way
                            (2026-09-15). */}
                        <button
                          onClick={() => openUrl(provider.billing || provider.link)}
                          className="btn-get-key"
                          title="Open your account at the provider: plan, usage, credits"
                        >
                          <Icon name="card" /> Open website
                        </button>
                      </div>
                    </>
                  ) : (
                    <div className="key-actions">
                      <button
                        onClick={() => setEditingKey(provider.key)}
                        className="btn-add"
                      >
                        <Icon name="new" /> Add Key
                      </button>
                      <button
                        onClick={() => openUrl(provider.link)}
                        className="btn-get-key"
                      >
                        <Icon name="link" /> Get API key
                      </button>
                    </div>
                  )}
                </div>
              )}

              {provider.models && (
                <div style={{ marginTop: '10px' }}>
                  <div style={{ fontSize: '0.78rem', color: '#9aa5c4', marginBottom: '4px' }}>
                    Available models — your API key unlocks all of these. Select your default:
                  </div>
                  <select
                    value={modelSelections[provider.modelKey] || provider.defaultModel}
                    onChange={(e) => handleModelSelect(provider.modelKey, e.target.value)}
                    style={{
                      padding: '6px 8px', background: '#ffffff', color: '#000000',
                      border: '1px solid #44475a', borderRadius: '4px', fontSize: '0.85rem',
                      width: '100%', maxWidth: '320px'
                    }}
                  >
                    {/* A choice saved by an older build that has since left the list (2026-12-10)
                        is shown as what it is, not as the first model of the list. */}
                    {modelSelections[provider.modelKey] && !provider.models.some(m => m.id === modelSelections[provider.modelKey]) && (
                      <option value={modelSelections[provider.modelKey]}>{modelSelections[provider.modelKey]} (no longer in this list)</option>
                    )}
                    {provider.models.map(m => (
                      <option key={m.id} value={m.id}>{m.label}</option>
                    ))}
                  </select>
                  {/* The newest model the site names, offered and never chosen for the person
                      (2026-12-31). Shown while the key is saved and another model is in use. */}
                  {provider.newest && isConfigured(provider.key)
                    && (modelSelections[provider.modelKey] || provider.defaultModel) !== provider.newest
                    && provider.models.some(m => m.id === provider.newest) && (
                    <div className="newest-model" style={{ marginTop: '8px', fontSize: '0.82rem', color: '#c0caf5', display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: '8px' }}>
                      <span>The newest model from this company is {plainName(provider.models.find(m => m.id === provider.newest).label)}.</span>
                      <button
                        onClick={() => { markTold(PROVIDER_OF_KEY[provider.key], provider.newest); handleModelSelect(provider.modelKey, provider.newest); }}
                        style={{ background: '#7aa2f7', border: 'none', color: '#1a1b26', fontWeight: 'bold', padding: '6px 10px', borderRadius: '6px', cursor: 'pointer' }}
                      >Switch to it</button>
                    </div>
                  )}
                </div>
              )}
              </>)}
            </div>
          ))}

          {/* Web search (2026-10-27): only a local model needs this; a cloud model
              searches through its own provider on the user's key. */}
          <div className="api-key-item">
            <div className="provider-header" onClick={() => toggleGroup('websearch')} style={{ cursor: 'pointer', userSelect: 'none' }}>
              <div className="provider-info">
                <span className="provider-name">Web search</span>
                <span className="provider-description">For searches made with a local model. Cloud models search through their own provider.</span>
              </div>
              <div className="provider-status"><span style={{ color: '#9aa5c4' }}>{openGroups.websearch ? '▾' : '▸'}</span></div>
            </div>
            {openGroups.websearch && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: '8px', marginTop: '8px', maxWidth: '420px' }}>
              <input
                type="password"
                className="key-input"
                placeholder="Brave Search API key (optional)"
                value={braveKey}
                onChange={(e) => setBraveKey(e.target.value)}
              />
              <input
                type="text"
                className="key-input"
                placeholder="Search server address, e.g. https://search.example.org (SearXNG, optional)"
                value={searxUrl}
                onChange={(e) => setSearxUrl(e.target.value)}
              />
              <div style={{ fontSize: '0.78rem', color: '#9aa5c4', marginTop: '-4px' }}>
                With neither, DuckDuckGo is used; it blocks a burst of searches for a few minutes.
              </div>
              <div className="key-actions">
                <button onClick={handleSaveWebSearch} disabled={savingWebSearch} className="btn-save">
                  {savingWebSearch ? 'Saving…' : 'Save'}
                </button>
                {webSearchStatus && (
                  <span style={{ fontSize: '0.8rem', color: webSearchStatus.type === 'error' ? '#ff5555' : '#50fa7b' }}>{webSearchStatus.message}</span>
                )}
              </div>
            </div>
            )}
          </div>

          {/* Custom / Ollama section */}
          <div className="api-key-item">
            <div className="provider-header" onClick={() => setShowOllama(v => !v)} style={{ cursor: 'pointer', userSelect: 'none' }}>
              <div className="provider-info">
                <span className="provider-name">
                  {isAndroid ? "Ollama (Local AI)" : "Custom / Ollama"}
                </span>
                <span className="provider-description">
                  {isAndroid
                    ? "Use your desktop's Ollama models over your home network"
                    : "Any OpenAI-compatible server (Ollama, llama-server, LM Studio)"}
                </span>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '8px', flexShrink: 0 }}>
                {!isAndroid && ollamaLive && (
                  <span style={{ fontSize: '0.75rem', whiteSpace: 'nowrap',
                    color: ollamaLive.state === 'running' ? '#50fa7b'
                      : ollamaLive.state === 'installed_not_running' ? '#ffb86c' : '#6272a4' }}>
                    {ollamaLive.state === 'running' ? '🟢 Ollama running'
                      : ollamaLive.state === 'installed_not_running' ? '🟡 Ollama installed, not started'
                      : '⚪ Ollama not installed'}
                  </span>
                )}
                {isCustomConfigured() ? (
                  <span className="status-configured"><Icon name="done" /> Configured</span>
                ) : (
                  <span className="status-missing"><Icon name="warning" /> Not set</span>
                )}
                <span style={{ background: '#44475a', color: '#f8f8f2', fontSize: '0.75rem', padding: '3px 8px', borderRadius: '4px', fontWeight: 'bold', whiteSpace: 'nowrap' }}>
                  {showOllama ? 'Hide ▴' : 'Show ▾'}
                </span>
              </div>
            </div>

            {showOllama && (isAndroid ? (
              /* ── Android: one-tap connect, no manual fields ── */
              <div style={{ display: 'flex', flexDirection: 'column', gap: '10px', marginTop: '8px' }}>
                {syncPeers.length === 0 ? (
                  <div style={{ fontSize: '0.85rem', color: '#9aa5c4', padding: '10px', background: '#282a36', borderRadius: '6px' }}>
                    No paired desktops found. Open ZynkSync on your desktop and pair with this device to use Ollama.
                  </div>
                ) : (
                  <div style={{ display: 'flex', flexDirection: 'column', gap: '6px' }}>
                    {syncPeers.map(peer => (
                      <button
                        key={peer.device_id}
                        onClick={() => handleConnectToDesktop(peer)}
                        disabled={isConnecting}
                        style={{
                          padding: '12px 16px', background: '#2d2f3f', border: '1px solid #6272a4',
                          borderRadius: '8px', color: '#f8f8f2', cursor: isConnecting ? 'wait' : 'pointer',
                          fontSize: '0.9rem', textAlign: 'left', display: 'flex', alignItems: 'center', gap: '10px'
                        }}
                      >
                        <span style={{ fontSize: '1.3rem' }}><Icon name="monitor" /></span>
                        <span>
                          {isConnecting ? "Connecting..." : "Connect to Ollama on "}
                          <strong>{peer.device_name}</strong>
                        </span>
                      </button>
                    ))}
                  </div>
                )}

                {customStatus.message && (
                  <div style={{
                    fontSize: '0.85rem', padding: '8px 10px', borderRadius: '6px',
                    background: customStatus.type === 'success' ? '#1a3a1a' : '#3a1a1a',
                    color: customStatus.type === 'success' ? '#50fa7b' : '#ff5555',
                    border: `1px solid ${customStatus.type === 'success' ? '#50fa7b44' : '#ff555544'}`
                  }}>
                    {customStatus.message}
                  </div>
                )}

                {isCustomConfigured() && (
                  <button onClick={handleRemoveCustom} className="btn-delete" style={{ alignSelf: 'flex-start' }}>
                    <Icon name="trash" /> Disconnect
                  </button>
                )}
              </div>
            ) : (
              /* ── Desktop: full configuration form ── */
              <div style={{ display: 'flex', flexDirection: 'column', gap: '8px', marginTop: '8px', maxWidth: '420px' }}>
                <input
                  type="text"
                  className="key-input"
                  placeholder="http://localhost:11434/v1"
                  value={customUrl}
                  onChange={(e) => setCustomUrl(e.target.value)}
                />
                <input
                  type="text"
                  className="key-input"
                  placeholder="API key (leave blank for Ollama)"
                  value={customApiKey}
                  onChange={(e) => setCustomApiKey(e.target.value)}
                />
                <div style={{ fontSize: '0.78rem', color: '#9aa5c4', marginTop: '-4px' }}>
                  Ollama doesn't require an API key — leave it blank.
                  Other servers (LM Studio, vLLM) may require one.
                </div>
                <div style={{ fontSize: '0.78rem', color: '#6272a4', display: 'flex', gap: '12px', flexWrap: 'wrap' }}>
                  <span>Quick copy:</span>
                  <span
                    onClick={() => setCustomUrl("http://localhost:11434/v1")}
                    style={{ color: '#8be9fd', cursor: 'pointer', fontFamily: 'monospace' }}
                    title="Click to use"
                  >Ollama → http://localhost:11434/v1</span>
                  <span
                    onClick={() => setCustomUrl("http://localhost:1234/v1")}
                    style={{ color: '#8be9fd', cursor: 'pointer', fontFamily: 'monospace' }}
                    title="Click to use"
                  >LM Studio → http://localhost:1234/v1</span>
                </div>
                <button
                  onClick={handleFetchCustomModels}
                  disabled={isFetchingModels || !customUrl.trim()}
                  className="btn-save"
                  style={{ alignSelf: 'flex-start' }}
                >
                  {isFetchingModels ? "Connecting..." : "🔍 Fetch Models"}
                </button>

                {availableCustomModels.length > 0 && (
                  <select
                    value={customModel}
                    onChange={(e) => setCustomModel(e.target.value)}
                    style={{
                      padding: '8px', background: '#ffffff', color: '#000000',
                      border: '1px solid #44475a', borderRadius: '4px', fontSize: '0.9rem',
                      width: '100%'
                    }}
                  >
                    {availableCustomModels.map(m => (
                      <option key={m} value={m}>{m}</option>
                    ))}
                  </select>
                )}

                {customStatus.message && (
                  <div style={{
                    fontSize: '0.85rem', padding: '6px 8px', borderRadius: '4px',
                    background: customStatus.type === 'success' ? '#1a3a1a' : '#3a1a1a',
                    color: customStatus.type === 'success' ? '#50fa7b' : '#ff5555',
                    border: `1px solid ${customStatus.type === 'success' ? '#50fa7b44' : '#ff555544'}`
                  }}>
                    {customStatus.message}
                  </div>
                )}

                <div className="key-actions">
                  <button
                    onClick={handleSaveCustom}
                    disabled={isSavingCustom || !customUrl.trim() || !customModel.trim()}
                    className="btn-save"
                  >
                    {isSavingCustom ? "Saving..." : "💾 Save"}
                  </button>
                  {isCustomConfigured() && (
                    <button onClick={handleRemoveCustom} className="btn-delete">
                      <Icon name="trash" /> Remove
                    </button>
                  )}
                  {customModel.trim() && (
                    <button
                      onClick={handleStopModel}
                      disabled={isStopping}
                      style={{
                        padding: '6px 12px', background: '#3a1a1a',
                        border: '1px solid #ff555566', borderRadius: '4px',
                        color: '#ff5555', cursor: isStopping ? 'wait' : 'pointer',
                        fontSize: '0.85rem'
                      }}
                      title={`Unload ${customModel} from GPU/RAM`}
                    >
                      {isStopping ? "Stopping..." : "⏹ Stop Model"}
                    </button>
                  )}
                </div>
                {stopMsg && (
                  <div style={{
                    fontSize: '0.83rem', padding: '6px 8px', borderRadius: '4px', marginTop: '4px',
                    background: stopMsg.startsWith('✅') ? '#1a3a1a' : '#3a1a1a',
                    color: stopMsg.startsWith('✅') ? '#50fa7b' : '#ff5555',
                    border: `1px solid ${stopMsg.startsWith('✅') ? '#50fa7b44' : '#ff555544'}`
                  }}>
                    {stopMsg}
                  </div>
                )}

                {/* Pull Model — desktop only */}
                <div style={{ marginTop: '16px', paddingTop: '14px', borderTop: '1px solid #44475a' }}>
                  <div style={{ fontSize: '0.9rem', fontWeight: 600, color: '#f8f8f2', marginBottom: '6px' }}>
                    Pull a Model
                  </div>
                  <div style={{ fontSize: '0.78rem', color: '#9aa5c4', marginBottom: '10px' }}>
                    Ollama models are downloaded on demand. Type a model name and click Pull — it's the same as running{' '}
                    <code style={{ background: '#282a36', padding: '1px 4px', borderRadius: '3px', fontFamily: 'monospace' }}>
                      ollama pull &lt;name&gt;
                    </code>{' '}
                    in a terminal.
                  </div>
                  <div style={{ display: 'flex', flexWrap: 'wrap', gap: '5px', marginBottom: '8px' }}>
                    {POPULAR_MODELS.map(m => (
                      <button
                        key={m}
                        onClick={() => setPullModelName(m)}
                        style={{
                          padding: '3px 9px', fontSize: '0.78rem', background: pullModelName === m ? '#44475a' : '#282a36',
                          border: '1px solid #6272a4', borderRadius: '12px', color: '#f8f8f2',
                          cursor: 'pointer'
                        }}
                      >
                        {m}
                      </button>
                    ))}
                  </div>
                  <div style={{ display: 'flex', gap: '8px' }}>
                    <input
                      type="text"
                      className="key-input"
                      placeholder="llama3.1:8b"
                      value={pullModelName}
                      onChange={(e) => setPullModelName(e.target.value)}
                      onKeyDown={(e) => { if (e.key === 'Enter' && !isPulling) handlePullModel(); }}
                      style={{ flex: 1 }}
                    />
                    <button
                      onClick={handlePullModel}
                      disabled={isPulling || !pullModelName.trim()}
                      className="btn-save"
                    >
                      {isPulling ? "Pulling..." : "⬇ Pull"}
                    </button>
                  </div>
                  {pullLog.length > 0 && (
                    <div
                      ref={pullLogRef}
                      style={{
                        marginTop: '8px', padding: '8px', background: '#1e1f29',
                        border: '1px solid #44475a', borderRadius: '4px',
                        fontFamily: 'monospace', fontSize: '0.78rem', color: '#f8f8f2',
                        maxHeight: '160px', overflowY: 'auto', whiteSpace: 'pre-wrap',
                        wordBreak: 'break-all'
                      }}
                    >
                      {pullLog.map((line, i) => (
                        <div key={i}>{line}</div>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            ))}
          </div>
        </div>

        <div className="api-key-note">
          <strong>Privacy Note:</strong> API keys are stored locally in your .env file.
          They are never sent to any server except the respective AI provider when you use that model.
        </div>

        {!embedded && (<>
        {/* Close button - sticky inside the scrolling panel, so it hugs the
            panel's own bottom-right corner at every window size. The previous
            position:fixed pinned it to the VIEWPORT bottom-right, which looked
            attached on a full-width phone layout but floated far to the right
            of the centered 700px panel on desktop (reported 2026-09-11). */}
        <div style={{
          position: 'sticky', bottom: '0px',
          display: 'flex', justifyContent: 'flex-end',
          pointerEvents: 'none', marginTop: '8px',
        }}>
          <button
            onClick={onClose}
            style={{
              width: '56px', height: '56px', borderRadius: '50%',
              background: '#44475a', color: '#f8f8f2', border: 'none',
              fontSize: '1.5rem', cursor: 'pointer',
              boxShadow: '0 4px 12px rgba(0,0,0,0.4)',
              pointerEvents: 'auto',
              display: 'flex', alignItems: 'center', justifyContent: 'center'
            }}
          ><Icon name="close" /></button>
        </div>
        </>)}
      </div>
    </div>
    </>
  );
}
