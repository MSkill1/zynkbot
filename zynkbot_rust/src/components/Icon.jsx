import React from 'react';
import {
  ShoppingCart, CookingPot, Salad, ScanBarcode, ListChecks, Puzzle, BookOpen, Paperclip, Image, Camera,
  Copy, Check, Save, RotateCw, Flag, Volume2, Square, Pencil, Globe, Search, X, FolderOpen, Clock, Lock, Pin,
  Zap, Bell, Timer, AlarmClock, Plus, Settings, KeyRound, Brain, Shield, Bot, Mic, RefreshCw, Link, Package,
  Ellipsis, Info, Handshake, Map, Microscope, TrendingUp, Wallet, MessageSquare, Lightbulb, User, ArrowUp,
  TriangleAlert, Receipt, IdCard, FlaskConical, Rocket, CircleCheck, Trash2, Folder, FileText, Target, Cloud,
  Repeat, Smartphone, NotebookPen, Eye, Gift, Star, Monitor, LockKeyhole, Newspaper, Radio, Files, Ruler,
  ChartColumn, Laptop, CreditCard, Hospital, Building2, Music, Clapperboard, Sprout, Send, Heart, PenLine,
  Scale, Crown, Baby, Drama, Megaphone, ChevronRight, Database, Download, Upload, Play, Pause, CircleX,
  CircleHelp,
} from 'lucide-react';

// The app's symbols, from Lucide (ISC licence; Matt, 2026-12-07: "Go ahead and do Lucide").
// One line weight and one grid for all of them, in place of the emoji that each platform
// drew its own way. A name here is used in the components and in a kit's `lucide` field.
// An emoji passed where a symbol is expected (an `icon` prop) is drawn by the EMOJI table
// below, so every page heading and menu row changed at once (Matt, 2026-12-07, looking at
// System Controls: "it's all still the old icons").
const ICONS = {
  grocery: ShoppingCart, kitchen: CookingPot, diet: Salad, scanner: ScanBarcode, todo: ListChecks,
  kits: Package, snapins: Puzzle, kb: BookOpen, attach: Paperclip, picture: Image, camera: Camera,
  copy: Copy, check: Check, save: Save, again: RotateCw, report: Flag, speak: Volume2, stop: Square,
  edit: Pencil, web: Globe, search: Search, close: X, folder: FolderOpen, history: Clock, lock: Lock,
  pin: Pin, quick: Zap, bell: Bell, timer: Timer, alarm: AlarmClock, new: Plus, settings: Settings,
  key: KeyRound, memory: Brain, shield: Shield, bot: Bot, mic: Mic, sync: RefreshCw, link: Link,
  more: Ellipsis, info: Info, handshake: Handshake, map: Map, microscope: Microscope, trend: TrendingUp,
  wallet: Wallet, chat: MessageSquare, idea: Lightbulb, user: User, up: ArrowUp, warning: TriangleAlert,
  receipt: Receipt, idcard: IdCard, flask: FlaskConical, rocket: Rocket, done: CircleCheck, trash: Trash2,
  folderShut: Folder, file: FileText, target: Target, cloud: Cloud, repeat: Repeat, phone: Smartphone,
  notes: NotebookPen, eye: Eye, gift: Gift, star: Star, monitor: Monitor, keyhole: LockKeyhole,
  news: Newspaper, radio: Radio, files: Files, ruler: Ruler, chart: ChartColumn, laptop: Laptop,
  card: CreditCard, hospital: Hospital, building: Building2, music: Music, film: Clapperboard,
  sprout: Sprout, send: Send, heart: Heart, pen: PenLine, scale: Scale, crown: Crown, baby: Baby,
  drama: Drama, megaphone: Megaphone, chevron: ChevronRight, database: Database, download: Download,
  upload: Upload, play: Play, pause: Pause, cross: CircleX, help: CircleHelp,
};

// Emoji that the pages still pass as symbols, and the name each is drawn as.
export const EMOJI = {
  '🛡️': 'shield', '🛡': 'shield', '🤖': 'bot', '🎤': 'mic', '🎙': 'mic', '🎙️': 'mic', '🔄': 'sync', '🔗': 'link',
  '📚': 'kb', '🧰': 'kits', '🧩': 'snapins', '▶': 'more', '⚙️': 'settings', '⚙': 'settings', 'ℹ️': 'info',
  '🤝': 'handshake', '🛒': 'grocery', '🗺️': 'map', '🔬': 'microscope', '📷': 'camera', '📖': 'kb', '❓': 'help', '📋': 'copy',
  '📈': 'trend', '📁': 'folderShut', '📂': 'folder', '💰': 'wallet', '💬': 'chat', '💡': 'idea', '👤': 'user',
  '⬆️': 'up', '⚡': 'quick', '⚠️': 'warning', '⚠': 'warning', '🧾': 'receipt', '🪪': 'idcard', '🧠': 'memory',
  '🧪': 'flask', '🚀': 'rocket', '✓': 'check', '✔': 'check', '✕': 'close', '✗': 'cross', '❌': 'cross', '✅': 'done',
  '🗑️': 'trash', '🗑': 'trash', '🔑': 'key', '➕': 'new', '💾': 'save', '🔒': 'lock', '🔐': 'keyhole', '📄': 'file',
  '🎯': 'target', '📎': 'attach', '🖼️': 'picture', '🍳': 'kitchen', '✏️': 'edit', '✎': 'edit', '✍️': 'pen',
  '☁️': 'cloud', '☁': 'cloud', '🥗': 'diet', '🔍': 'search', '🔁': 'repeat', '📱': 'phone', '📝': 'notes',
  '👁️': 'eye', '🎁': 'gift', '🌐': 'web', '⚑': 'report', '★': 'star', '☆': 'star', '🖥️': 'monitor', '🖥': 'monitor',
  '🔔': 'bell', '🔊': 'speak', '📰': 'news', '📦': 'kits', '📡': 'radio', '📑': 'files', '📐': 'ruler', '📊': 'chart',
  '💻': 'laptop', '💳': 'card', '🏥': 'hospital', '🏢': 'building', '🎵': 'music', '🎬': 'film', '🌱': 'sprout',
  '➤': 'send', '❤️': 'heart', '⚖️': 'scale', '👑': 'crown', '👶': 'baby', '🎭': 'drama', '📣': 'megaphone',
  '🕐': 'history', '📌': 'pin', '⏰': 'alarm', '⏱': 'timer', '⏱️': 'timer', '🔧': 'settings', '📥': 'download', '📤': 'upload',
};

const nameOf = (name) => (typeof name === 'string' ? (ICONS[name] ? name : EMOJI[name.trim()]) : undefined);
export const hasIcon = (name) => !!nameOf(name);

export default function Icon({ name, size = 16, style, ...rest }) {
  const C = ICONS[nameOf(name)];
  if (!C) return null;
  return <C size={size} strokeWidth={2} aria-hidden="true" focusable="false" style={{ flexShrink: 0, verticalAlign: '-3px', ...style }} {...rest} />;
}

/** A kit's symbol: its `lucide` name when it has one, else the emoji in its file. */
export function KitIcon({ kit, size = 16 }) {
  const name = kit?.lucide || kit?.id;
  return hasIcon(name) ? <Icon name={name} size={size} /> : <>{kit?.icon}</>;
}
