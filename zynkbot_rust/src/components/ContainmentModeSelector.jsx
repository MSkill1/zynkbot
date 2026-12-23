import React, { useState } from "react";
import Icon from './Icon';
import { invoke } from '@tauri-apps/api/core';
import "../styles/ControlsPage.css";
import { confirmDialog } from '../utils/confirmDialog';

const MODES = [
  { value: "witness", label: "Witness", description: "No filtering" },
  { value: "sovereign", label: "Sovereign", description: "Warnings only" },
  { value: "guardian", label: "Guardian", description: "Block dangerous content" },
  { value: "child", label: "Child", description: "⚠️ Strongest safety - requires OpenAI API + internet" },
  // Elder mode (2026-12-22, branch `elder`; Matt's plan in the roadmap): the patient voice
  // (the same calm answer to a repeated question, a memory named with its date, a difference
  // from a memory asked about), the simple first screen (ElderMode.jsx), and three kinds of
  // number kept back from a cloud model. The description's wording waits for Matt's word.
  { value: "elder", label: "Elder", description: "Patient answers; memories named with their date" },
  { value: "hipaa", label: "HIPAA", description: "PHI protection (see documentation)" }
];

export default function ContainmentModeSelector({ currentMode, onModeChange }) {
  const [isChanging, setIsChanging] = useState(false);

  const handleModeChange = async (newMode) => {
    // Show warning when switching to Child mode
    if (newMode === 'child') {
      const confirmed = await confirmDialog(
        `Child Safety Mode\n\n` +
        `This mode turns on the strongest content filtering available — designed for households where children will be using Zynkbot.\n\n` +
        `What it does:\n` +
        `Blocks inappropriate content more aggressively than other modes, including attempts to work around the filter.\n\n` +
        `What it requires:\n` +
        `• An OpenAI API key (added in System Controls → Current Model)\n` +
        `• An internet connection when chatting\n\n` +
        `If you don't have an OpenAI API key, Child Safety Mode will still apply basic filtering, but protection will be reduced. For the strongest protection, the API key is recommended.\n\n` +
        `Note: A dedicated local model trained specifically for child safety may be available in the future if there is enough interest.\n\n` +
        `Enable Child Safety Mode?`
      );

      if (!confirmed) {
        return; // User cancelled
      }
    }

    setIsChanging(true);
    try {
      // Use Tauri invoke instead of fetch
      await invoke('set_containment_mode', { mode: newMode });
      console.log(`✅ Containment mode changed to: ${newMode}`);
      onModeChange(newMode);
    } catch (error) {
      console.error("Error changing containment mode:", error);
      alert(`Failed to change containment mode: ${error}`);
    } finally {
      setIsChanging(false);
    }
  };

  const currentModeObj = MODES.find(m => m.value === currentMode) || MODES[2];

  // A row on the System Controls list, not a page of its own: the mode is one
  // drop-down, so a page for it was a tap too many (Matt, 2026-10-25).
  return (
    <div className="controls-menu-btn controls-menu-row" style={{ borderColor: '#ff5555' }}>
      <span className="controls-menu-icon"><Icon name="shield" /></span>
      <span className="controls-menu-text">
        <b>Containment Mode</b>
        <small>{currentModeObj.description}</small>
      </span>
      <select
        id="mode-select"
        aria-label="Containment mode"
        value={currentMode}
        onChange={(e) => handleModeChange(e.target.value)}
        disabled={isChanging}
        className="controls-menu-select"
      >
        {MODES.map(mode => (
          <option key={mode.value} value={mode.value}>
            {mode.label}
          </option>
        ))}
      </select>
    </div>
  );
}
