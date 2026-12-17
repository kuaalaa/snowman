import {
  Activity, ArrowUp, ArrowUpRight, Bug, Check, ChevronDown, ChevronRight, Contrast,
  Clock3, Copy, Ellipsis, FileText, FolderClosed, GitBranch, GitPullRequest,
  Layers, MessageSquare, Mic, PanelLeft, PanelRight, Paperclip, Pencil, Pin,
  Plus, Puzzle, RotateCcw, Search, Settings2, Square, SquarePen, Terminal,
  WandSparkles, X, type LucideIcon,
} from 'lucide-react'

const symbols: Record<string, LucideIcon> = {
  plus: Plus, search: Search, folder: FolderClosed, file: FileText, prompt: Terminal,
  extension: Puzzle, skill: WandSparkles, settings: Settings2, chat: MessageSquare,
  panel: PanelLeft, context: PanelRight, clip: Paperclip, mic: Mic, up: ArrowUp,
  stop: Square, chevron: ChevronRight, down: ChevronDown, more: Ellipsis, close: X,
  copy: Copy, reset: RotateCcw, edit: Pencil, check: Check, contrast: Contrast,
  layers: Layers, pulse: Activity, diagonal: ArrowUpRight, clock: Clock3,
  branch: GitBranch, pin: Pin, compose: SquarePen, debug: Bug, review: GitPullRequest,
}

export function Icon({ name, size = 17 }: { name: string; size?: number }) {
  const Symbol = symbols[name] ?? FileText
  return <Symbol aria-hidden="true" size={size} strokeWidth={1.7} />
}

export function Logo({ size = 30 }: { size?: number }) {
  return <img className="logo" src="/snowman.svg" alt="" width={size} height={size} />
}
