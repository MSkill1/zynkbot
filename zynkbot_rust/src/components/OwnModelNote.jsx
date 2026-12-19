import React from 'react';

// At the top of the Kitchen and Diet windows while the model on this device is the chosen
// one (Matt, 2026-12-19, after the phone's own model suggested a sports drink as a
// flavoring and named a spice that was marked as out: "have ample warning that the local
// model isn't as good", "only when it's chosen"). The kits stay usable with it: lists,
// counts and the food table are the app's own work.
export const KITCHEN_NOTE = 'You are using the model on this device. It is small, and its cooking suggestions can be wrong. For better answers, choose a larger model.';
// Checked against commands/kits.rs (estimate_backend): the device's model is never asked
// for numbers, and what the food table is unsure of is estimated only by a cloud model.
export const DIET_NOTE = 'You are using the model on this device. It is small and is never asked for calories. A dish the built-in food table does not know, such as a restaurant meal, can be logged without numbers. With a cloud model chosen, those are estimated for you.';

export const isOwnModel = (modelType) => !!modelType && (modelType.endsWith('.gguf') || modelType.startsWith('local'));

export default function OwnModelNote({ children }) {
  return (
    <div role="note" style={{ border: '1px solid #f1fa8c', borderRadius: '8px', padding: '8px 12px', marginBottom: '12px', color: '#f8f8f2', fontSize: '0.85rem', lineHeight: 1.4 }}>
      <b>Note:</b> {children}
    </div>
  );
}
