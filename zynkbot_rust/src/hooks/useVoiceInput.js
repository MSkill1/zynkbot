import { useState, useRef } from 'react';
import { dictationInUse } from '../utils/hipaaVoice';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export function useVoiceInput() {
  const [isRecording, setIsRecording] = useState(false);
  const [isTranscribing, setIsTranscribing] = useState(false);
  const audioContextRef = useRef(null);
  const processorRef = useRef(null);
  const streamRef = useRef(null);
  const audioBufferRef = useRef([]);
  // Live text (2026-10-20): while Vosk is listening, the words recognised so far are
  // handed to `onLive(text)` as they change — Android through window.__voskLive from
  // the Kotlin bridge, desktop through the "dictation-live" Tauri event. Since
  // 2026-10-28 the Linux OpenAI path streams the audio to OpenAI's Realtime session
  // and sends the same event, and Android's OpenAI dictation goes through the Kotlin
  // bridge (OpenAiRealtime.kt) with the same window.__voskLive callback, so both
  // engines show words as they are spoken there too. The browser-audio OpenAI path
  // (Windows, macOS) still hears the whole clip only when recording stops.
  const onLiveRef = useRef(null);
  const liveUnlistenRef = useRef(null);
  // A recording can end by itself (2026-11-15): the mic button's own timers, 20 s
  // after the last new word, 30 s with nothing said, 3 minutes at most, on every
  // platform (Rust: vosk_desktop::BUTTON_*; Android: Dictation.BUTTON_*; the browser
  // path below has the same numbers in selfStopReason). The words so far are handed to
  // `onEnded(text)` exactly as a tap on Stop would hand them over, so the caller puts
  // them in the box and lets go of the microphone.
  const onEndedRef = useRef(null);
  const endedUnlistenRef = useRef(null);
  const stopLive = () => {
    window.__voskLive = null;
    try { liveUnlistenRef.current?.(); } catch (_) {}
    liveUnlistenRef.current = null;
    onLiveRef.current = null;
    try { endedUnlistenRef.current?.(); } catch (_) {}
    endedUnlistenRef.current = null;
  };
  const endedBySelf = (text) => {
    stopLive();
    setIsRecording(false);
    setIsTranscribing(false);
    const cb = onEndedRef.current;
    onEndedRef.current = null;
    cb?.(text || '');
  };
  // 60 s both since 2026-12-07 (20 s and 30 s before; a pause to think cut Matt off).
  const SELF_STOP_SILENCE_MS = 60000, SELF_STOP_NO_SPEECH_MS = 60000, SELF_STOP_CAP_MS = 180000;
  const selfStopReason = (sinceStartMs, sinceActivityMs) => {
    if (sinceActivityMs === null && sinceStartMs >= SELF_STOP_NO_SPEECH_MS) return 'nothing said in 60 s';
    if (sinceActivityMs !== null && sinceActivityMs >= SELF_STOP_SILENCE_MS) return 'quiet for 60 s';
    if (sinceStartMs >= SELF_STOP_CAP_MS) return 'listening cap, 3 minutes';
    return null;
  };

  const isAndroid = () => !!window.VoskBridge;
  // 'vosk' (offline, no punctuation) or 'openai' (cloud Whisper). Persists in localStorage.
  // In HIPAA mode it is 'vosk' whatever was chosen (utils/hipaaVoice.js).
  const getSource = () => dictationInUse();

  // ── Android path (both engines, through the Kotlin bridge) ───────────────

  // The bridge picks Vosk or OpenAI from the Voice settings selector (mirrored to the
  // Kotlin side by setVoiceInputSource); the window.__vosk* callbacks serve both.
  const startRecordingVosk = () => {
    window.__voskPartial = null; // clear any stale wake-word callback before dictation
    window.__voskLive = (text) => { onLiveRef.current?.(text || ''); };
    setIsRecording(true);
    window.__voskError = (msg) => {
      endedBySelf('');
      console.error('[VoiceInput] Vosk start error:', msg);
      if (!msg.includes('not downloaded')) alert('Voice input error: ' + msg);
    };
    // Set before any tap on Stop (which installs its own resolver below): the text
    // arriving here means the dictation ended by itself.
    window.__voskResult = (text) => {
      window.__voskResult = null;
      window.__voskError = null;
      endedBySelf(text);
    };
    window.VoskBridge.startListening();
  };

  const stopRecordingVosk = () => {
    setIsRecording(false);
    setIsTranscribing(true);
    return new Promise((resolve) => {
      window.__voskResult = (text) => {
        window.__voskResult = null;
        window.__voskError = null;
        setIsTranscribing(false);
        resolve(text || '');
      };
      window.__voskError = (msg) => {
        window.__voskResult = null;
        window.__voskError = null;
        setIsTranscribing(false);
        console.error('[VoiceInput] Vosk transcription error:', msg);
        resolve('');
      };
      window.VoskBridge.stopListening();
    });
  };

  // ── Desktop / Web Audio path ─────────────────────────────────────────────

  const floatTo16BitPCM = (float32Array) => {
    const buffer = new ArrayBuffer(float32Array.length * 2);
    const view = new DataView(buffer);
    for (let i = 0; i < float32Array.length; i++) {
      const s = Math.max(-1, Math.min(1, float32Array[i]));
      view.setInt16(i * 2, s < 0 ? s * 0x8000 : s * 0x7FFF, true);
    }
    return buffer;
  };

  const encodeWAV = (samples, sampleRate) => {
    const buffer = new ArrayBuffer(44 + samples.byteLength);
    const view = new DataView(buffer);
    const writeString = (offset, string) => {
      for (let i = 0; i < string.length; i++) view.setUint8(offset + i, string.charCodeAt(i));
    };
    writeString(0, 'RIFF');
    view.setUint32(4, 36 + samples.byteLength, true);
    writeString(8, 'WAVE');
    writeString(12, 'fmt ');
    view.setUint32(16, 16, true);
    view.setUint16(20, 1, true);
    view.setUint16(22, 1, true);
    view.setUint32(24, sampleRate, true);
    view.setUint32(28, sampleRate * 2, true);
    view.setUint16(32, 2, true);
    view.setUint16(34, 16, true);
    writeString(36, 'data');
    view.setUint32(40, samples.byteLength, true);
    const wavData = new Uint8Array(buffer);
    wavData.set(new Uint8Array(samples), 44);
    return wavData;
  };

  // Let go of the microphone and the audio graph. Every failure path calls this:
  // a stream left open after an error kept the Pixel's native wake-word listener
  // paused for 13 minutes (2026-09-19) — it pauses whenever anything else records.
  const releaseMic = () => {
    try { processorRef.current?.disconnect(); } catch (_) {}
    processorRef.current = null;
    try { streamRef.current?.getTracks().forEach(t => t.stop()); } catch (_) {}
    streamRef.current = null;
    try { audioContextRef.current?.close(); } catch (_) {}
    audioContextRef.current = null;
  };

  const browserStartRef = useRef(0);
  const browserLoudRef = useRef(0);
  const browserEndingRef = useRef(false);

  const startRecordingDesktop = async () => {
    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        audio: { channelCount: 1, sampleRate: 16000, echoCancellation: true, noiseSuppression: true, autoGainControl: true }
      });
      streamRef.current = stream;
      // Android ends the track itself when the capture pipe breaks; treat that as a
      // stop so nothing is left holding the microphone.
      stream.getTracks().forEach(track => { track.onended = () => { if (streamRef.current === stream) { releaseMic(); setIsRecording(false); } }; });
      audioBufferRef.current = [];
      const audioContext = new (window.AudioContext || window.webkitAudioContext)({ sampleRate: 16000 });
      audioContextRef.current = audioContext;
      const source = audioContext.createMediaStreamSource(stream);
      const processor = audioContext.createScriptProcessor(4096, 1, 1);
      processorRef.current = processor;
      browserStartRef.current = Date.now();
      browserLoudRef.current = 0;
      browserEndingRef.current = false;
      processor.onaudioprocess = (e) => {
        const data = e.inputBuffer.getChannelData(0);
        audioBufferRef.current.push(new Float32Array(data));
        // No words arrive before stop on this path, so the timers watch loudness
        // instead (the mic runs with automatic gain here, so one level serves).
        let acc = 0;
        for (let i = 0; i < data.length; i++) acc += data[i] * data[i];
        const now = Date.now();
        if (Math.sqrt(acc / data.length) > 0.02) browserLoudRef.current = now;
        const reason = selfStopReason(now - browserStartRef.current, browserLoudRef.current ? now - browserLoudRef.current : null);
        if (reason && !browserEndingRef.current) {
          browserEndingRef.current = true;
          console.log('[VoiceInput] Recording ended by itself: ' + reason);
          stopRecordingDesktop().then(endedBySelf);
        }
      };
      source.connect(processor);
      processor.connect(audioContext.destination);
      setIsRecording(true);
    } catch (error) {
      releaseMic();
      console.error('[VoiceInput] Failed to start recording:', error);
      const isLinux = navigator.platform.toLowerCase().includes('linux') && !window.AndroidPaths;
      alert(isLinux
        ? 'Microphone access is not available in the desktop app yet.\n\nOffline dictation via Vosk is coming in v0.9.5. For now, please type your message.'
        : 'Microphone access denied. Please grant microphone permission to Zynkbot in your system settings.');
    }
  };

  // WebAudio → WAV → OpenAI Whisper. Used by Windows and macOS when source === 'openai'.
  // Android used it too until 2026-10-28 (now the Kotlin bridge); Linux uses the Rust
  // mic path for both engines.
  const stopRecordingDesktop = async () => {
    setIsRecording(false);
    setIsTranscribing(true);
    try {
      releaseMic();

      const totalLength = audioBufferRef.current.reduce((acc, chunk) => acc + chunk.length, 0);
      const audioData = new Float32Array(totalLength);
      let offset = 0;
      for (const chunk of audioBufferRef.current) { audioData.set(chunk, offset); offset += chunk.length; }

      const pcmData = floatTo16BitPCM(audioData);
      const wavData = encodeWAV(pcmData, 16000);
      const audioArray = Array.from(wavData);
      const text = await invoke('transcribe_audio', { audioData: audioArray });
      return text;
    } catch (error) {
      releaseMic();
      console.error('[VoiceInput] Transcription failed:', error);
      alert('Transcription failed: ' + error);
      return '';
    } finally {
      setIsTranscribing(false);
      audioBufferRef.current = [];
    }
  };

  // ── Public API ───────────────────────────────────────────────────────────

  // Desktop dictation: both engines capture mic via Rust (cpal), bypassing the
  // WebView getUserMedia problem on Linux. Only the stop command differs.
  const startRecordingDesktopRust = async (source) => {
    const cmd = source === 'openai' ? 'start_openai_recording' : 'start_vosk_recording';
    try {
      if (onLiveRef.current) {
        liveUnlistenRef.current = await listen('dictation-live', (e) => { onLiveRef.current?.(e.payload || ''); });
      }
      endedUnlistenRef.current = await listen('dictation-ended', (e) => { endedBySelf(e.payload || ''); });
      await invoke(cmd);
      setIsRecording(true);
    } catch (error) {
      console.error('[VoiceInput] Desktop start failed:', error);
      alert('Voice input failed to start: ' + error);
    }
  };

  const stopRecordingDesktopRust = async (source) => {
    const cmd = source === 'openai' ? 'stop_openai_recording' : 'stop_vosk_recording';
    setIsRecording(false);
    setIsTranscribing(true);
    try {
      return await invoke(cmd);
    } catch (error) {
      console.error('[VoiceInput] Desktop stop failed:', error);
      alert('Transcription failed: ' + error);
      return '';
    } finally {
      setIsTranscribing(false);
    }
  };

  // Desktop mic capture: Linux must use the Rust cpal path because the WebKitGTK
  // WebView can't do getUserMedia. Windows/macOS WebViews support getUserMedia, so
  // they use the browser-audio path → transcribe_audio (OpenAI Whisper). Offline
  // Vosk has no Windows/macOS library, so a 'vosk' selection there transparently
  // falls back to OpenAI Whisper (browser audio).
  const isDesktopLinux = () => navigator.platform.toLowerCase().includes('linux');
  // navigator.platform reports "Win32" on 64-bit Windows too.
  const isDesktopWindows = () => navigator.platform.toLowerCase().includes('win');

  const startRecording = async ({ onLive, onEnded } = {}) => {
    const source = getSource();
    onLiveRef.current = typeof onLive === 'function' ? onLive : null;
    onEndedRef.current = typeof onEnded === 'function' ? onEnded : null;
    if (isAndroid()) {
      // Both engines go through the Kotlin bridge, which reads the selector itself:
      // Vosk offline, or OpenAI streamed live (2026-10-28; before that OpenAI recorded
      // here through getUserMedia and heard the whole clip only on stop).
      return startRecordingVosk();
    }
    if (isDesktopLinux()) {
      // Linux: both engines go through Rust mic capture (bypasses WebKitGTK getUserMedia bug).
      return startRecordingDesktopRust(source);
    }
    // Windows: offline Vosk uses the Rust mic path (cpal + vosk). OpenAI Whisper stays on
    // browser audio, because start_openai_recording is still Linux-only — routing it
    // through Rust here would return "not available on this platform".
    if (isDesktopWindows() && source !== 'openai') {
      return startRecordingDesktopRust(source);
    }
    // macOS, and Windows with OpenAI selected: browser audio → OpenAI Whisper.
    return startRecordingDesktop();
  };

  const stopRecording = async () => {
    if (!isRecording) return '';
    const source = getSource();
    onEndedRef.current = null;
    stopLive();
    if (isAndroid()) return stopRecordingVosk();
    if (isDesktopLinux()) {
      return stopRecordingDesktopRust(source);
    }
    // Mirror the start routing: Windows + Vosk stopped via the Rust mic path.
    if (isDesktopWindows() && source !== 'openai') {
      return stopRecordingDesktopRust(source);
    }
    // Windows/macOS: browser audio → OpenAI Whisper.
    return stopRecordingDesktop();
  };

  return { isRecording, isTranscribing, startRecording, stopRecording };
}
