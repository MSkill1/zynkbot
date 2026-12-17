import React, { useEffect, useState } from 'react';
import { LANGUAGES, translateTo, setTranslateTo, onTranslateToChange, otherWay } from '../utils/translate';

// The "To: Spanish" picker shown while Translate is on, in the conversation and in the
// Quick window (Matt, 2026-12-12). One choice for both, kept on this device.
export default function TranslateTo({ disabled, showOtherWay = true }) {
  const [language, setLanguage] = useState(translateTo);
  useEffect(() => onTranslateToChange(() => setLanguage(translateTo())), []);
  return (
    <span style={{ display: 'inline-flex', alignItems: 'center', gap: '6px', flexWrap: 'wrap' }}>
      <label style={{ display: 'inline-flex', alignItems: 'center', gap: '6px', color: '#c8d0e0' }}>
        To:
        <select
          className="dark-select"
          aria-label="Translate to"
          value={language}
          disabled={disabled}
          onChange={(e) => setTranslateTo(e.target.value)}
          style={{ background: '#282a36', color: '#f8f8f2', border: '1px solid #44475a', borderRadius: '6px', padding: '6px 8px', fontSize: '0.9rem', minHeight: '34px' }}
        >
          {LANGUAGES.map((l) => <option key={l} value={l}>{l}</option>)}
        </select>
      </label>
      {showOtherWay && otherWay(language) && <span style={{ color: '#9aa5c4' }}>{otherWay(language)}</span>}
    </span>
  );
}
