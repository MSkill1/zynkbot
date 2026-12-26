import React, { useState, useCallback } from 'react';
import Icon from './Icon';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { openUrl } from '@tauri-apps/plugin-opener';

const SYSTEM_MODELS = [
  { id: 'minilm',     name: 'all-MiniLM-L6-v2', desc: 'Semantic embeddings for memory search',         size: '~90MB'  },
  { id: 'bert-ner',   name: 'BERT NER',           desc: 'Extracts names, dates, and entities from text', size: '~440MB' },
  { id: 'toxic-bert', name: 'ToxicBERT',           desc: 'Local safety classifier for content filtering', size: '~440MB' },
];

const ZB_MODEL_ID = 'zb-qwen3-4b';
const USER_MODELS = [
  // The Zynkbot model (2026-10-27): the model the app is built around, phone-sized; offered
  // on every platform, the only one offered on a phone.
  { id: ZB_MODEL_ID,      name: 'Sophro 4B, the Zynkbot model',      desc: 'Zynkbot\'s own model, Qwen3 4B tuned for memory. Phone-sized, fast, no key needed', size: '2.4GB' },
  // The alternatives, measured on 2026-11-09 (docs/BENCHMARKS.md section 5): a line each on
  // what the bench showed, so the choice is informed rather than a list of names.
  { id: 'gemma4-12b',    name: 'Gemma 4 12B (Google)',            desc: 'The clear pick if you have the RAM: closest to the cloud models on replies and on linking memories. Needs about 10 GB free', size: '7.1GB' },
  { id: 'gemma4-e4b',    name: 'Gemma 4 E4B (Google)',            desc: 'Good replies at half the size; when a detail is not in your memories it offers a web search rather than guessing', size: '5.0GB' },
  { id: 'qwen35-9b',     name: 'Qwen3.5 9B (Alibaba)',            desc: 'Strong recall, never invents a missing detail; sometimes talks about saving things, and answers questions about China in Beijing\'s terms', size: '5.7GB' },
  { id: 'ministral3-8b', name: 'Ministral 3 8B (Mistral, France)', desc: 'Warm, natural conversation; in testing it sometimes made up a detail it did not have, and stored facts from text that held none', size: '5.2GB' },
];

// "2.4 to 7.1 GB": the smallest and the largest model offered, read from the list above
// (two sentences that gave the range by hand were both out of date on 2026-12-16).
const SIZES_GB = USER_MODELS.map(m => parseFloat(m.size)).filter(n => !Number.isNaN(n));
export const SIZE_RANGE = `${Math.min(...SIZES_GB)} to ${Math.max(...SIZES_GB)} GB`;

function formatBytes(bytes) {
  if (!bytes || bytes === 0) return '';
  const gb = bytes / 1024 / 1024 / 1024;
  if (gb >= 0.1) return gb.toFixed(2) + ' GB';
  const mb = bytes / 1024 / 1024;
  return mb.toFixed(1) + ' MB';
}

const S = {
  // The card sits in the middle when it fits. When the window is shorter than the card the
  // page scrolls and the card starts at the top. Centering alone cut the card at both ends:
  // on a short window the model list lost its title and its Download and Skip buttons, with
  // no way to scroll to them (seen 2026-12-16 at a height of 640).
  overlay: {
    position: 'fixed', inset: 0, background: '#0d0d0d',
    display: 'flex', zIndex: 9999, overflowY: 'auto', padding: '16px 0', boxSizing: 'border-box',
  },
  card: {
    background: '#1a1a1a', border: '1px solid #333', borderRadius: '12px',
    padding: '36px 40px', maxWidth: '520px', width: '90%', margin: 'auto',
    color: '#e0e0e0', fontFamily: 'monospace',
  },
  title:    { fontSize: '20px', fontWeight: 'bold', marginBottom: '12px', color: '#fff' },
  body:     { fontSize: '13px', color: '#999', lineHeight: '1.7', marginBottom: '20px' },
  label:    { fontSize: '11px', color: '#888', textTransform: 'uppercase', letterSpacing: '1px', marginBottom: '10px' },
  row:      { display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '14px' },
  name:     { fontSize: '13px', fontWeight: 'bold', color: '#ccc' },
  desc:     { fontSize: '11px', color: '#999', marginTop: '2px' },
  size:     { fontSize: '11px', color: '#888', whiteSpace: 'nowrap', marginLeft: '12px' },
  bar:      { width: '100%', height: '4px', background: '#2a2a2a', borderRadius: '2px', marginTop: '6px', overflow: 'hidden' },
  divider:  { border: 'none', borderTop: '1px solid #252525', margin: '20px 0' },
  btn:      { background: '#7c5cbf', color: '#fff', border: 'none', borderRadius: '6px', padding: '10px 24px', cursor: 'pointer', fontSize: '14px', marginTop: '24px' },
  btnGhost: { background: 'transparent', color: '#777', border: '1px solid #3a3a3a', borderRadius: '6px', padding: '10px 24px', cursor: 'pointer', fontSize: '14px', marginTop: '24px', marginLeft: '12px' },
  checkRow: (selected) => ({ display: 'flex', alignItems: 'flex-start', padding: '12px', border: `1px solid ${selected ? '#7c5cbf' : '#252525'}`, borderRadius: '8px', marginBottom: '8px', cursor: 'pointer', userSelect: 'none' }),
  errorBanner: {
    background: '#2a0a0a', border: '1px solid #c33', borderRadius: '6px',
    padding: '12px 14px', marginBottom: '18px', color: '#f77', fontSize: '13px', lineHeight: '1.6',
  },
  errorDismiss: {
    background: 'transparent', color: '#f77', border: '1px solid #c33',
    borderRadius: '4px', padding: '4px 10px', cursor: 'pointer', fontSize: '12px', marginTop: '8px',
  },
};

// Fresh-install bug (OnePlus, 2026-09-11): width alone misdetected Android. At module
// load the WebView has not applied width=device-width yet, so innerWidth reads the raw
// physical width (1264px OnePlus, 1080px Pixel) — both > 768 — and the phone was shown
// the desktop GGUF "optional local model" flow. The Android bridge global is the reliable
// platform signal; the width test stays only as the narrow-desktop-window fallback.
const isMobile = !!window.AndroidPaths || window.innerWidth <= 768;

export default function SetupWizard({ onComplete, onAddKey, onTour }) {
  const [screen, setScreen]           = useState('welcome');
  const [progress, setProgress]       = useState({ minilm: 0, 'bert-ner': 0, 'toxic-bert': 0 });
  const [done, setDone]               = useState({ minilm: false, 'bert-ner': false, 'toxic-bert': false });
  // The Zynkbot model's box is ticked from the start (Matt, 2026-12-26: "go ahead and tick the
  // Zynkbot model from the start"): a person who presses the main button gets a model, and
  // one who wants none unticks it or presses Skip.
  const [selected, setSelected]       = useState([ZB_MODEL_ID]);
  const [currentLLM, setCurrentLLM]   = useState(null);
  const [llmProgress, setLlmProgress] = useState(0);
  const [llmBytes, setLlmBytes]       = useState({ downloaded: 0, total: 0 });
  const [llmVerifying, setLlmVerifying] = useState(false);
  const [llmQueue, setLlmQueue]       = useState([]);
  const [error, setError]             = useState(null);
  const [gotModel, setGotModel]       = useState(false);   // a local model finished downloading: no key needed to start
  // The walk through one key (Matt, 2026-12-11): the pasted key, what the check is doing,
  // and what it found ('ok', 'no_credit', or a sentence when it failed).
  const [keyValue, setKeyValue]       = useState('');
  const [keyBusy, setKeyBusy]         = useState(false);
  const [keyResult, setKeyResult]     = useState(null);
  const [keyError, setKeyError]       = useState(null);

  const open = (url) => { openUrl(url).catch(() => { try { window.open(url, '_blank'); } catch (_) { /* nothing more to try */ } }); };

  // Check the key with OpenAI, and save it only when OpenAI accepts it. A right key on an
  // account with no credit is saved too: the person adds credit and nothing else is left.
  const checkAndSaveKey = useCallback(async () => {
    const value = keyValue.trim();
    if (!value) { setKeyError('Paste the key first.'); return; }
    setKeyBusy(true); setKeyError(null); setKeyResult(null);
    try {
      const verdict = await invoke('check_openai_key', { value });
      await invoke('set_api_key', { key: 'OPENAI_API_KEY', value });
      setKeyResult(verdict);
      setKeyValue('');
    } catch (e) {
      setKeyError(String(e));
    } finally {
      setKeyBusy(false);
    }
  }, [keyValue]);

  const startRequired = useCallback(async () => {
    setScreen('downloading_required');
    setError(null);
    const unlisteners = [];

    for (const m of SYSTEM_MODELS) {
      unlisteners.push(await listen(`setup:progress:${m.id}`, (e) =>
        setProgress(p => ({ ...p, [m.id]: e.payload.percent }))
      ));
      unlisteners.push(await listen(`setup:complete:${m.id}`, () =>
        setDone(d => ({ ...d, [m.id]: true }))
      ));
    }

    try {
      await invoke('download_system_models');
      setScreen(isMobile ? 'zb_offer' : 'llm_selection');
    } catch (e) {
      setError(String(e));
    } finally {
      unlisteners.forEach(fn => fn());
    }
  }, []);

  const startLLMs = useCallback(async (queue) => {
    if (queue.length === 0) { setScreen('complete'); return; }

    setLlmQueue(queue);
    setScreen('downloading_llm');
    setError(null);

    const ul1 = await listen('setup:llm_progress', (e) => {
      setLlmProgress(e.payload.percent);
      setLlmBytes({ downloaded: e.payload.downloaded, total: e.payload.total });
      setLlmVerifying(!!e.payload.verifying);
    });

    try {
      for (const modelId of queue) {
        setCurrentLLM(modelId);
        setLlmProgress(0);
        setLlmBytes({ downloaded: 0, total: 0 });
        setLlmVerifying(false);
        await invoke('download_user_model', { modelId });
      }
      setGotModel(true);
      setScreen('complete');
    } catch (e) {
      setError(String(e));
    } finally {
      ul1();
    }
  }, []);

  const toggle = (id) =>
    setSelected(prev => prev.includes(id) ? prev.filter(x => x !== id) : [...prev, id]);

  const fill = (pct) => ({
    height: '100%', width: `${pct}%`,
    background: pct >= 100 ? '#4caf50' : '#7c5cbf',
    transition: 'width 0.3s ease',
  });

  const ErrorBanner = ({ msg }) => (
    <div style={S.errorBanner}>
      <strong>Download failed</strong><br />{msg}
      <div><button style={S.errorDismiss} onClick={() => setError(null)}>Dismiss</button></div>
    </div>
  );

  if (screen === 'welcome') return (
    <div data-modal="" style={S.overlay}>
      <div style={S.card}>
        <div style={S.title}>Welcome to Zynkbot</div>
        <p style={S.body}>
          Before first use, Zynkbot needs to download several files.
          Everything runs on your device, and your messages and memories stay on it.
        </p>

        <div style={S.label}>Required — downloads automatically (~970MB total)</div>
        {SYSTEM_MODELS.map(m => (
          <div key={m.id} style={S.row}>
            <div><div style={S.name}>{m.name}</div><div style={S.desc}>{m.desc}</div></div>
            <div style={S.size}>{m.size}</div>
          </div>
        ))}

        <hr style={S.divider} />

        {isMobile ? (
          <p style={{ ...S.body, marginBottom: 0 }}>
            Next, Zynkbot offers its own model (2.4 GB): it runs on this phone with no key and nothing sent anywhere.
            A cloud model is the other choice; add its key after setup via{' '}
            <strong style={{ color: '#ccc' }}><Icon name="settings" /> Settings → Keys and servers</strong>.
          </p>
        ) : (
          <>
            <div style={S.label}>Optional — local LLM for offline chat</div>
            <p style={{ ...S.body, marginBottom: 0 }}>
              Choose one or more on the next screen ({SIZE_RANGE} each), or skip and connect
              an API key (OpenAI, Anthropic, xAI or Mistral) instead. Local models work without internet;
              API models require a connection. You can add local models at any time from Settings.
            </p>
          </>
        )}

        <div><button style={S.btn} onClick={startRequired}>Continue</button></div>
      </div>
    </div>
  );

  if (screen === 'downloading_required') return (
    <div data-modal="" style={S.overlay}>
      <div style={S.card}>
        <div style={S.title}>Downloading required models</div>
        <p style={S.body}>One-time download. Please keep the app open.</p>

        {error && <ErrorBanner msg={error} />}

        {SYSTEM_MODELS.map(m => (
          <div key={m.id} style={{ marginBottom: '18px' }}>
            <div style={S.row}>
              <div><div style={S.name}>{m.name}</div><div style={S.desc}>{m.desc}</div></div>
              <div style={{ ...S.size, color: done[m.id] ? '#4caf50' : '#888' }}>
                {done[m.id] ? '✓ Done' : `${progress[m.id]}%`}
              </div>
            </div>
            <div style={S.bar}><div style={fill(done[m.id] ? 100 : progress[m.id])} /></div>
          </div>
        ))}
      </div>
    </div>
  );

  if (screen === 'llm_selection') return (
    <div data-modal="" style={S.overlay}>
      <div style={S.card}>
        <div style={S.title}>Choose a local model (optional)</div>
        <p style={S.body}>
          Local models run entirely on your device with no internet needed.
          Select any you want to download now — {SIZE_RANGE} each.
          You can skip this and use an API key instead — add yours after setup
          via the <strong style={{ color: '#ccc' }}><Icon name="settings" /></strong> button in the bottom-left corner (System Controls).
          Local models can also be added from there at any time.
        </p>

        {USER_MODELS.map(m => (
          <div key={m.id} style={S.checkRow(selected.includes(m.id))} onClick={() => toggle(m.id)}>
            <input
              type="checkbox" checked={selected.includes(m.id)}
              onChange={() => toggle(m.id)} onClick={e => e.stopPropagation()}
              style={{ marginRight: '12px', marginTop: '2px', accentColor: '#7c5cbf' }}
            />
            <div>
              <div style={S.name}>{m.name} <span style={{ color: '#555', fontWeight: 'normal' }}>({m.size})</span></div>
              <div style={S.desc}>{m.desc}</div>
            </div>
          </div>
        ))}

        <div style={{ margin: '16px 0', padding: '12px 14px', background: '#1a1a2e', borderRadius: '8px', border: '1px solid #2a2a4a' }}>
          <div style={{ color: '#aaa', fontSize: '13px', marginBottom: '4px' }}>
            <strong style={{ color: '#ccc' }}>Prefer Ollama?</strong> Ollama is free, open-source, and gives you access to hundreds of models.
            Install it from <strong style={{ color: '#7c5cbf' }}>ollama.com</strong> before or after setup — once running, configure it in{' '}
            <strong style={{ color: '#ccc' }}><Icon name="settings" /> Settings → API Keys</strong>.
          </div>
        </div>

        <div>
          <button style={S.btn} onClick={() => startLLMs(selected)}>
            {selected.length > 0 ? `Download ${selected.length} model${selected.length > 1 ? 's' : ''}` : 'Skip — use API key instead'}
          </button>
          {selected.length > 0 && (
            <button style={S.btnGhost} onClick={() => startLLMs([])}>Skip</button>
          )}
        </div>
      </div>
    </div>
  );

  if (screen === 'zb_offer') {
    const zb = USER_MODELS.find(m => m.id === ZB_MODEL_ID);
    return (
      <div data-modal="" style={S.overlay}>
        <div style={S.card}>
          <div style={S.title}>Sophro, the Zynkbot model</div>
          <p style={S.body}>
            {zb.name}, {zb.size}. It answers on this phone with no key and nothing sent anywhere;
            a first question in a thread takes 10 to 20 seconds, later ones under 10.
            Download on Wi-Fi and keep the app open. If the download is interrupted it continues
            where it stopped next time, and the file is checked before it is used.
          </p>
          <p style={{ ...S.body, marginBottom: 0 }}>
            Choose Later to use a cloud model instead; the download stays on the Current Model page.
          </p>
          <div>
            <button style={S.btn} onClick={() => startLLMs([ZB_MODEL_ID])}>Download ({zb.size})</button>
            <button style={S.btnGhost} onClick={() => setScreen('complete')}>Later</button>
          </div>
        </div>
      </div>
    );
  }
  if (screen === 'downloading_llm') {
    const currentIdx = llmQueue.indexOf(currentLLM);
    return (
      <div data-modal="" style={S.overlay}>
        <div style={S.card}>
          <div style={S.title}>Downloading local models</div>
          <p style={S.body}>This may take a while. Please keep the app open.</p>

          {error && <ErrorBanner msg={error} />}

          {llmQueue.map((id, i) => {
            const m = USER_MODELS.find(x => x.id === id);
            const isDone = i < currentIdx;
            const isCurrent = id === currentLLM;
            const pct = isDone ? 100 : isCurrent ? llmProgress : 0;
            return (
              <div key={id} style={{ marginBottom: '18px' }}>
                <div style={S.row}>
                  <div>
                    <div style={S.name}>{m.name}</div>
                    {isCurrent && llmVerifying && <div style={S.desc}>Checking the file…</div>}
                    {isCurrent && !llmVerifying && llmBytes.total > 0 && (
                      <div style={S.desc}>{formatBytes(llmBytes.downloaded)} / {formatBytes(llmBytes.total)}</div>
                    )}
                  </div>
                  <div style={{ ...S.size, color: isDone ? '#4caf50' : '#888' }}>
                    {isDone ? '✓ Done' : isCurrent ? `${pct}%` : 'Waiting'}
                  </div>
                </div>
                <div style={S.bar}><div style={fill(pct)} /></div>
              </div>
            );
          })}

          {!error && (
            <button style={{ ...S.btnGhost, marginTop: '16px' }} onClick={() => setScreen('complete')}>
              Skip remaining downloads
            </button>
          )}
        </div>
      </div>
    );
  }

  // The walk through one key (Matt, 2026-12-11: "if they're going to get an API key, they
  // probably at least want to get OpenAI's ... it's billed monthly by usage"). OpenAI's
  // first, because that key also serves dictation, reading aloud and Child mode. The
  // amounts are OpenAI's own (help.openai.com, read 2026-12-11): 5 dollars is the least
  // that can be added, credit lasts a year, and refilling by itself is on unless
  // switched off.
  if (screen === 'key_walk') {
    const step = { ...S.body, marginBottom: '14px', color: '#bbb' };
    const link = { ...S.btnGhost, marginTop: '6px', marginLeft: 0, padding: '7px 14px', fontSize: '13px', color: '#c9b8f0', borderColor: '#7c5cbf' };
    return (
      <div data-modal="" style={S.overlay}>
        <div style={{ ...S.card, maxHeight: '92vh', overflowY: 'auto' }}>
          <div style={S.title}>A key for a cloud model</div>
          {keyResult ? (
            <>
              {keyResult === 'no_credit' ? (
                <p style={S.body}>
                  The key is right and it is saved on this device. The account has no credit
                  yet, so OpenAI will not answer. Add credit on its billing page, 5 dollars
                  is enough, and it works from then on.
                </p>
              ) : (
                <p style={S.body}>
                  The key works, and it is saved on this device and nowhere else. To use it,
                  open System Controls, then Current Model, and choose a GPT model. Keys
                  for other companies go in on that same page.
                </p>
              )}
              {keyResult === 'no_credit' && (
                <div><button style={link} onClick={() => open('https://platform.openai.com/settings/organization/billing/overview')}>Open OpenAI's billing page</button></div>
              )}
              <div><button style={S.btn} onClick={onComplete}>Launch Zynkbot</button></div>
            </>
          ) : (
            <>
              <p style={S.body}>
                A key is a line of letters that lets Zynkbot ask a company's model on your
                account. It is not a subscription. You put a little credit on the account
                and pay only for what you use; a model you never ask costs nothing. A few
                exchanges a day come to about 1.50 to 4 dollars a month.
              </p>
              <p style={step}>
                <strong>1. Make an account with OpenAI.</strong> It opens in your browser.
                This is OpenAI's page for developers, not the ChatGPT app, and a ChatGPT
                subscription does not include it.
                <br /><button style={link} onClick={() => open('https://platform.openai.com/api-keys')}>Open OpenAI's key page</button>
              </p>
              <p style={step}>
                <strong>2. Add credit.</strong> On its Billing page add a card and 5 dollars,
                the least it takes. It offers to refill by itself when the credit runs low:
                switch that off if you would rather decide each time. Credit you do not use
                within a year is lost.
                <br /><button style={link} onClick={() => open('https://platform.openai.com/settings/organization/billing/overview')}>Open OpenAI's billing page</button>
              </p>
              <p style={step}>
                <strong>3. Make the key.</strong> On the key page press "Create new secret
                key", then copy it. It is shown once.
              </p>
              <p style={{ ...step, marginBottom: '6px' }}>
                <strong>4. Paste it here.</strong> Zynkbot checks it with OpenAI by sending
                two words, then saves it on this device only.
              </p>
              <input
                type="password"
                aria-label="OpenAI key"
                placeholder="sk-..."
                value={keyValue}
                onChange={(e) => { setKeyValue(e.target.value); setKeyError(null); }}
                autoComplete="off"
                style={{ width: '100%', boxSizing: 'border-box', padding: '10px 12px', background: '#111', color: '#eee', border: '1px solid #3a3a3a', borderRadius: '6px', fontFamily: 'monospace', fontSize: '14px' }}
              />
              {keyError && <div style={{ ...S.errorBanner, marginTop: '12px', marginBottom: 0 }}>{keyError}</div>}
              <div>
                <button style={{ ...S.btn, opacity: keyBusy ? 0.6 : 1 }} disabled={keyBusy} onClick={checkAndSaveKey}>{keyBusy ? 'Checking…' : 'Check and save'}</button>
                <button style={S.btnGhost} disabled={keyBusy} onClick={() => setScreen('complete')}>Back</button>
              </div>
              <p style={{ ...S.body, marginTop: '18px', marginBottom: 0 }}>
                This key also turns on dictation by OpenAI, reading replies aloud, and Child mode.
              </p>
            </>
          )}
        </div>
      </div>
    );
  }

  // The last screen says first what works with nothing more (Matt, 2026-12-11): with a
  // model on the device a person can stop here, and a cloud model is an offer, not a
  // step. Without a local model nothing can answer until a key is added, so there the
  // key is the first button (Matt, 2026-12-03). Both lead into the walk above.
  if (screen === 'complete') return (
    <div data-modal="" style={S.overlay}>
      <div style={S.card}>
        <div style={S.title}>Setup complete</div>
        {gotModel ? (
          <>
            <p style={S.body}>
              Zynkbot is ready. It answers with the model on this device, and what you say
              to it goes to no AI company. That is all you need.
            </p>
            <p style={S.body}>
              A cloud model is stronger on hard questions. It needs a key from the company
              that runs it, about 5 dollars to begin and then only what you use. You can
              add one now or at any time later.
            </p>
            <div>
              <button style={S.btn} onClick={onComplete}>Launch Zynkbot</button>
              <button style={S.btnGhost} onClick={() => setScreen('key_walk')}>Add a cloud model</button>
            </div>
            {onTour && <div><button style={{ ...S.btnGhost, marginLeft: 0, marginTop: '10px' }} onClick={onTour}>Show me around first</button></div>}
          </>
        ) : (
          <>
            <p style={S.body}>
              Zynkbot is ready, but has no model to answer with yet. Add a key for a cloud
              model now, about 5 dollars to begin and then only what you use, or download
              a model for this device later from the Current Model page.
            </p>
            <div>
              <button style={S.btn} onClick={() => setScreen('key_walk')}>Add a key, step by step</button>
              <button style={S.btnGhost} onClick={onAddKey || onComplete}>I have a key already</button>
            </div>
            <div><button style={{ ...S.btnGhost, marginLeft: 0, marginTop: '10px' }} onClick={onComplete}>Launch without a key</button></div>
          </>
        )}
        {/* Matt, 2026-12-09: setup should say where the Report button is, for the day
            something goes wrong. */}
        <p style={{ ...S.body, marginTop: '18px', marginBottom: 0 }}>
          If something goes wrong, open {isMobile ? 'Settings' : 'the gear'} and press Report. It builds a report on
          your device for you to send.
        </p>
      </div>
    </div>
  );

  return null;
}
