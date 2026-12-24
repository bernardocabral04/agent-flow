// The one way a view draws an icon (DS-9, CHIP-7; DESIGN "Icons"): Lucide,
// stroke 1.75 (`--icon-stroke`), round caps and joins, shipped with the page
// (DS-4). An icon is named by its Lucide name; ICONS lists every icon the
// views use, so a name not here fails the typecheck. DS-9's two other paths
// are ProjectMark's Lucide icon by name and EnvironmentIcon's three drawings.
//
// - An icon that only decorates a word beside it is `aria-hidden`.
// - An icon that carries meaning alone gets `label`: it is then
//   `role="img"` with its word as `aria-label`.
//
// Sizes are the tokens': 16 px in controls and rows, 12 px in Chips, 18 and
// 20 px for standalone actions.

import "./ui.css";
import {
  AppWindow,
  Archive,
  ArrowLeft,
  ArrowRight,
  ArrowUpRight,
  Ban,
  BookOpen,
  Check,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  ChevronsLeft,
  ChevronsRight,
  CircleAlert,
  CircleCheck,
  CircleQuestionMark,
  CircleX,
  Clock,
  Cloud,
  CodeXml,
  Copy,
  Eye,
  EyeOff,
  FileText,
  Folder,
  FolderCode,
  GitBranch,
  GitMerge,
  GitPullRequest,
  Hammer,
  Hand,
  History,
  Image,
  Info,
  KeyRound,
  Laptop,
  Link,
  Lock,
  type LucideIcon,
  Maximize2,
  MessageSquare,
  Monitor,
  Moon,
  Palette,
  PanelLeft,
  Pause,
  PenLine,
  Play,
  Plus,
  QrCode,
  RefreshCw,
  RotateCcw,
  Send,
  Server,
  Smartphone,
  Sun,
  Telescope,
  ThumbsUp,
  Trash2,
  TriangleAlert,
  Undo2,
  WifiOff,
  X,
} from "lucide-react";

/** Every icon the views use, by its Lucide name. */
const ICONS = {
  "app-window": AppWindow,
  archive: Archive,
  "arrow-left": ArrowLeft,
  "arrow-right": ArrowRight,
  "arrow-up-right": ArrowUpRight,
  ban: Ban,
  "book-open": BookOpen,
  check: Check,
  "chevron-down": ChevronDown,
  "chevron-left": ChevronLeft,
  "chevron-right": ChevronRight,
  "chevrons-left": ChevronsLeft,
  "chevrons-right": ChevronsRight,
  "circle-alert": CircleAlert,
  "circle-check": CircleCheck,
  "circle-question-mark": CircleQuestionMark,
  "circle-x": CircleX,
  clock: Clock,
  cloud: Cloud,
  "code-xml": CodeXml,
  copy: Copy,
  eye: Eye,
  "eye-off": EyeOff,
  "file-text": FileText,
  folder: Folder,
  "folder-code": FolderCode,
  "git-branch": GitBranch,
  "git-merge": GitMerge,
  "git-pull-request": GitPullRequest,
  hammer: Hammer,
  hand: Hand,
  history: History,
  image: Image,
  info: Info,
  "key-round": KeyRound,
  laptop: Laptop,
  link: Link,
  lock: Lock,
  "maximize-2": Maximize2,
  "message-square": MessageSquare,
  monitor: Monitor,
  moon: Moon,
  palette: Palette,
  "panel-left": PanelLeft,
  pause: Pause,
  "pen-line": PenLine,
  play: Play,
  plus: Plus,
  "qr-code": QrCode,
  "refresh-cw": RefreshCw,
  "rotate-ccw": RotateCcw,
  send: Send,
  server: Server,
  smartphone: Smartphone,
  sun: Sun,
  telescope: Telescope,
  "thumbs-up": ThumbsUp,
  "trash-2": Trash2,
  "triangle-alert": TriangleAlert,
  "undo-2": Undo2,
  "wifi-off": WifiOff,
  x: X,
} as const satisfies Readonly<Record<string, LucideIcon>>;

/** An icon's Lucide name. */
export type IconName = keyof typeof ICONS;

/** An icon's size: in a control or row (16), in a Chip (12), a standalone action (18 or 20). */
export type IconSize = "control" | "chip" | "action" | "action-lg";

export interface IconProps {
  readonly name: IconName;
  readonly size?: IconSize;
  /** Its word, when the icon carries meaning alone; without it the icon is decorative. */
  readonly label?: string;
  readonly className?: string;
}

export function Icon({ name, size = "control", label, className }: IconProps) {
  const Drawn = ICONS[name];
  const classes = ["icon", `icon-${size}`, className].filter(Boolean).join(" ");
  return label === undefined ? (
    <Drawn className={classes} aria-hidden="true" focusable="false" data-icon={name} />
  ) : (
    <Drawn className={classes} role="img" aria-label={label} focusable="false" data-icon={name} />
  );
}
