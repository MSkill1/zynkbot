import React, { useState } from "react";
import Icon from './Icon';
import "../styles/ConflictResolutionModal.css";
import VoiceButton from "./VoiceButton";
import ControlsPage from "./ControlsPage";

export default function ConflictResolutionModal({ isOpen, conflict, onResolve, onClose }) {
  const [selectedOption, setSelectedOption] = useState(null);
  const [explanation, setExplanation] = useState("");

  if (!isOpen || !conflict) return null;

  const { memoryA, memoryB, sharedEntities } = conflict;
  // On a phone the local model's "updates" answers arrive as a question for the user,
  // with the reason prefixed "Possibly an update" (lib.rs filter_local_links, 2026-10-23).
  // The same card then asks the real question instead of calling it a contradiction.
  const isUpdate = typeof conflict.reason === 'string' && conflict.reason.startsWith('Possibly an update');

  if (!memoryA || !memoryB) return null;

  const oldMemory = memoryA;
  const newMemory = memoryB;

  const keepOldValue = "memoryA";
  const keepNewValue = "memoryB";

  const handleOptionChange = (option) => {
    setSelectedOption(option);
    if (option !== "both_with_explanation") {
      setExplanation("");
    }
  };

  const handleConfirm = () => {
    if (!selectedOption) {
      alert("Please select how to resolve this conflict");
      return;
    }
    if (selectedOption === "both_with_explanation" && !explanation.trim()) {
      alert("Please provide an explanation, or choose a different option");
      return;
    }
    onResolve({
      option: selectedOption,
      memoryA,
      memoryB,
      explanation: selectedOption === "both_with_explanation" ? explanation : null,
    });
    setSelectedOption(null);
    setExplanation("");
  };

  const handleCancel = () => {
    setSelectedOption(null);
    setExplanation("");
    onClose();
  };

  return (
    <ControlsPage
      icon={isUpdate ? '🔁' : '⚠️'}
      title={isUpdate ? 'Is this an update?' : 'Possible Conflict Detected'}
      accent="#ffb86c"
      onClose={handleCancel}
      closeLabel="Close"
      zIndex={3000}
      dismissOnOutside={false}
      size="wide"
    >
      {/* The shared page shell (ui-redo, 2026-11-18). The user must answer, so a tap on
          the background does nothing; ✕ cancels as the old × did. */}
      <div className="conflict-resolution">
        <p className="conflict-subtitle">
          {isUpdate ? 'The new statement may replace an older memory' : 'Two memories may contradict each other'}
          {sharedEntities && sharedEntities.length > 0 && <> about <strong>{sharedEntities.join(", ")}</strong></>}.
          {isUpdate ? ' Say which it is.' : ' Choose how to resolve it.'}
        </p>

        <div className="conflict-layout">
          {/* Left column: memory boxes */}
          <div className="conflict-left">
            <h3>{isUpdate ? 'Older and newer' : 'Conflicting Memories'}</h3>
            <div className="conflict-memories">
              <div className="conflict-memory memory-a">
                <div className="memory-header">
                  <span className="memory-label">Memory #{oldMemory.id} <strong>(OLD)</strong></span>
                  {oldMemory.title && <span className="memory-title">{oldMemory.title}</span>}
                </div>
                <div className="memory-content">{oldMemory.content}</div>
              </div>

              <div className="conflict-divider">
                <span className="vs-text">VS</span>
              </div>

              <div className="conflict-memory memory-b">
                <div className="memory-header">
                  <span className="memory-label"><strong>(NEW)</strong></span>
                  {newMemory.title && <span className="memory-title">{newMemory.title}</span>}
                </div>
                <div className="memory-content">{newMemory.content}</div>
              </div>
            </div>
          </div>

          {/* Right column: resolution options */}
          <div className="conflict-right">
            <div className="resolution-options">
              <h3>How should I handle this?</h3>

              {/* Option 1: Keep old */}
              <label className="resolution-option">
                <input
                  type="radio"
                  name="resolution"
                  value={keepOldValue}
                  checked={selectedOption === keepOldValue}
                  onChange={() => handleOptionChange(keepOldValue)}
                />
                <span className="option-label">
                  <strong>{isUpdate ? 'No, the old memory still stands' : `Keep old memory #${oldMemory.id}`}</strong>
                  <span className="option-description">{isUpdate ? 'Drop the new statement' : 'Discard the new statement — the older memory is correct'}</span>
                </span>
              </label>

              {/* Option 2: Keep new */}
              <label className="resolution-option">
                <input
                  type="radio"
                  name="resolution"
                  value={keepNewValue}
                  checked={selectedOption === keepNewValue}
                  onChange={() => handleOptionChange(keepNewValue)}
                />
                <span className="option-label">
                  <strong>{isUpdate ? 'Yes, the new one replaces it' : 'Keep new memory'}</strong>
                  <span className="option-description">The new statement replaces the older memory, which is kept as history; "Undo replacement" in Memory Manager brings it back</span>
                </span>
              </label>

              {/* Option 3: Not a contradiction */}
              <label className="resolution-option">
                <input
                  type="radio"
                  name="resolution"
                  value="not_a_contradiction"
                  checked={selectedOption === "not_a_contradiction"}
                  onChange={() => handleOptionChange("not_a_contradiction")}
                />
                <span className="option-label">
                  <strong>{isUpdate ? 'Not related' : 'Not a contradiction'}</strong>
                  <span className="option-description">{isUpdate ? 'Keep the new memory with no link to the old one' : 'Both are true and unrelated — keep both, remove the contradiction edge'}</span>
                </span>
              </label>

              {/* Option 4: Accept contradiction */}
              <label className="resolution-option">
                <input
                  type="radio"
                  name="resolution"
                  value="keep_both"
                  checked={selectedOption === "keep_both"}
                  onChange={() => handleOptionChange("keep_both")}
                />
                <span className="option-label">
                  <strong>{isUpdate ? 'No, keep both as they are' : 'Accept the contradiction'}</strong>
                  <span className="option-description">{isUpdate ? 'Both stay current, linked as related' : 'Keep both memories with the contradiction edge intact'}</span>
                </span>
              </label>

              {selectedOption === "keep_both" && (
                <div className="contradiction-warning">
                  <strong>{isUpdate ? 'ℹ️ What happens' : '⚠️ Heads up'}</strong>
                  <p>
                    {isUpdate
                      ? 'Both memories stay current and are linked as related. Nothing is recorded as a contradiction.'
                      : 'Both memories will be kept, linked as a contradiction (the red arrow in your memory graph). When both are recalled together the model may be confused by them. You can resolve the pair later in the Memory Manager.'}
                  </p>
                </div>
              )}

              {/* Option 5: Resolve with explanation */}
              <label className="resolution-option">
                <input
                  type="radio"
                  name="resolution"
                  value="both_with_explanation"
                  checked={selectedOption === "both_with_explanation"}
                  onChange={() => handleOptionChange("both_with_explanation")}
                />
                <span className="option-label">
                  <strong>Resolve with explanation</strong>
                  <span className="option-description">Both are true — explain why, and store it as a resolving memory</span>
                </span>
              </label>

              {selectedOption === "both_with_explanation" && (
                <div className="explanation-container">
                  <div className="explanation-help">
                    <strong>Explain how both can be true:</strong>
                    <p>
                      Your explanation will be stored as a new memory with a <em>resolves</em> relationship
                      to both, so I understand the full picture in the future.
                    </p>
                  </div>
                  {/* Dictation: the same 🎤 button as the chat box; spoken text is added
                      after whatever is already typed (Matt 2026-10-17, beta 5). */}
                  <div style={{ display: 'flex', gap: '8px', alignItems: 'flex-start' }}>
                    <textarea
                      className="explanation-input"
                      placeholder="Example: I have two dogs — Max is my golden retriever and Wendy is my new puppy"
                      value={explanation}
                      onChange={(e) => setExplanation(e.target.value)}
                      rows={4}
                      style={{ flex: 1 }}
                    />
                    <VoiceButton
                      onTranscript={(text) => setExplanation((prev) => (prev && !prev.endsWith(' ') ? prev + ' ' : prev) + text)}
                      style={{ minWidth: '45px', minHeight: '45px', height: '45px' }}
                    />
                  </div>
                  <div className="explanation-note">
                    <Icon name="idea" /> Be specific about the context that makes both memories true
                  </div>
                </div>
              )}
            </div>
          </div>
        </div>

        <div className="modal-actions">
          <button
            className="btn-confirm"
            onClick={handleConfirm}
            disabled={!selectedOption || (selectedOption === "both_with_explanation" && !explanation.trim())}
          >
            Confirm Resolution
          </button>
          <button className="btn-cancel" onClick={handleCancel}>
            Cancel
          </button>
        </div>

        <div className="conflict-note">
          <strong>Note:</strong> This helps me learn and remember correctly. Your choice will be recorded
          and I'll reference it in the future.
        </div>
      </div>
    </ControlsPage>
  );
}
