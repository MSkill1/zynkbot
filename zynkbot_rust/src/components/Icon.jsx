import React from 'react';
import {
  ShoppingCart, CookingPot, Salad, ScanBarcode, ListChecks, Puzzle, BookOpen, Paperclip, Image, Camera,
  Copy, Check, Save, RotateCw, Flag, Volume2, Square, Pencil, Globe, Search, X, FolderOpen, Clock, Lock, Pin,
  Zap, Bell, Timer, AlarmClock, Plus, Settings, KeyRound, Brain,
} from 'lucide-react';

// The app's symbols, from Lucide (ISC licence; Matt, 2026-12-07: "Go ahead and do Lucide").
// One line weight and one grid for all of them, in place of the emoji that each platform
// drew its own way. A name here is used in the components and in a kit's `lucide` field.
const ICONS = {
  grocery: ShoppingCart, kitchen: CookingPot, diet: Salad, scanner: ScanBarcode, todo: ListChecks,
  kits: Puzzle, kb: BookOpen, attach: Paperclip, picture: Image, camera: Camera,
  copy: Copy, check: Check, save: Save, again: RotateCw, report: Flag, speak: Volume2, stop: Square,
  edit: Pencil, web: Globe, search: Search, close: X, folder: FolderOpen, history: Clock, lock: Lock,
  pin: Pin, quick: Zap, bell: Bell, timer: Timer, alarm: AlarmClock, new: Plus, settings: Settings,
  key: KeyRound, memory: Brain,
};

export const hasIcon = (name) => typeof name === 'string' && !!ICONS[name];

export default function Icon({ name, size = 16, style, ...rest }) {
  const C = ICONS[name];
  if (!C) return null;
  return <C size={size} strokeWidth={2} aria-hidden="true" focusable="false" style={{ flexShrink: 0, verticalAlign: '-3px', ...style }} {...rest} />;
}

/** A kit's symbol: its `lucide` name when it has one, else the emoji in its file. */
export function KitIcon({ kit, size = 16 }) {
  const name = kit?.lucide || kit?.id;
  return hasIcon(name) ? <Icon name={name} size={size} /> : <>{kit?.icon}</>;
}
