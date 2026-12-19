import {
  Activity, ArrowUp, ArrowUpRight, Bug, Check, ChevronDown, ChevronRight, ChevronUp, Contrast,
  Clock3, Copy, Ellipsis, FileText, FolderClosed, GitBranch, GitPullRequest,
  Layers, MessageSquare, Mic, PanelLeft, PanelRight, Paperclip, Pencil, Pin,
  Plus, Puzzle, RotateCcw, Search, Settings2, SlidersHorizontal, Square, SquarePen, Terminal,
  Coins, Database, Gauge, Globe, RefreshCw, TrendingUp, Unlock, Wifi, WifiOff, WandSparkles, X, Zap, type LucideIcon,
} from 'lucide-react'

const symbols: Record<string, LucideIcon> = {
  plus: Plus, search: Search, folder: FolderClosed, file: FileText, prompt: Terminal,
  extension: Puzzle, skill: WandSparkles, settings: Settings2, chat: MessageSquare,
  panel: PanelLeft, context: PanelRight, clip: Paperclip, mic: Mic, up: ArrowUp,
  stop: Square, chevron: ChevronRight, down: ChevronDown, chevronUp: ChevronUp, more: Ellipsis, close: X,
  sliders: SlidersHorizontal,
  copy: Copy, reset: RotateCcw, edit: Pencil, check: Check, contrast: Contrast,
  layers: Layers, pulse: Activity, diagonal: ArrowUpRight, clock: Clock3,
  branch: GitBranch, pin: Pin, compose: SquarePen, debug: Bug, review: GitPullRequest,
  gauge: Gauge, globe: Globe, refresh: RefreshCw, wifi: Wifi, offline: WifiOff,
  unlock: Unlock, coins: Coins, trend: TrendingUp, zap: Zap, db: Database,
}

export function Icon({ name, size = 17 }: { name: string; size?: number }) {
  const Symbol = symbols[name] ?? FileText
  return <Symbol aria-hidden="true" size={size} strokeWidth={1.7} />
}

export function Logo({ size = 30 }: { size?: number }) {
  return <img className="logo" src="/snowman.svg" alt="" width={size} height={size} />
}
