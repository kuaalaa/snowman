export type FileAccess = 'manual' | 'ask' | 'full' | 'manage' | 'computer'
export type FileChange = { action: 'create' | 'edit' | 'mkdir' | 'move' | 'delete'; path: string; text?: string; destination?: string; version?: string }
export type FileReview = { path: string; destination: string | null; diff: string; version: string; folder: boolean }
export type CodexAccount = { id: string; label: string; active: boolean; connected: boolean; legacy: boolean }
export type StreamEvent =
  | { type: 'text'; text: string }
  | { type: 'thinking'; text: string }
  | { type: 'status'; label: string }
  | { type: 'activity'; label: string; ok: boolean }
  | { type: 'reset' }
import type { Provider } from './providers'
import type { Attachment, Chat, ChatTurn, Document, Message, Theme, TokenUsage, Workspace } from './model'

export type LimitWindow = { usedPercent: number; resetsAt: number | null; windowDurationMins: number | null }
export type EgressProvider = 'warp' | 'mullvad'
export type WarpConfig = {
  enabled: boolean
  autoRotate: boolean
  routeFreeModel: boolean
  provider: EgressProvider
  proxyPort: number
  mullvadPort: number
  mullvadCountry: string
  mullvadCity: string
  mullvadServer: string
  maxRotations: number
  resetRegistration: boolean
  verifyIp: boolean
  timeoutSecs: number
}
export type WarpStatus = {
  available: boolean
  connected: boolean
  state: string
  reason: string | null
  mode: string | null
  proxyPort: number | null
  message: string | null
  provider: EgressProvider
  relay: string | null
  location: string | null
  systemRelay: string | null
  systemConnected: boolean | null
}
export type RotationOutcome = {
  success: boolean
  attempts: number
  oldIp: string | null
  newIp: string | null
  durationMs: number
  message: string
  relay: string | null
}
export type WarpProbe = { ip: string | null; viaProxy: boolean; error: string | null; relay: string | null }
export type MullvadRelay = { hostname: string; socksHost: string; ipv4: string | null }
export type MullvadCity = { cityCode: string; cityName: string; relays: MullvadRelay[] }
export type MullvadCountry = { countryCode: string; countryName: string; cities: MullvadCity[] }
export type MullvadCatalog = { countries: MullvadCountry[]; systemRelay: string | null; systemConnected: boolean }
export type WarpEvent = {
  id: number
  ts: number
  kind: string
  reason: string | null
  oldIp: string | null
  newIp: string | null
  success: boolean
  attempts: number
  durationMs: number
  message: string | null
}
export type TokenTotals = {
  requests: number
  succeeded: number
  failed: number
  inputTokens: number
  outputTokens: number
  cacheReadTokens: number
  cacheWriteTokens: number
  reasoningTokens: number
  totalTokens: number
  rotations: number
  totalDurationMs: number
  avgDurationMs: number
}
export type DayBucket = {
  day: string
  requests: number
  inputTokens: number
  outputTokens: number
  cacheReadTokens: number
  reasoningTokens: number
  totalTokens: number
  rotations: number
}
export type ModelStat = {
  provider: string
  model: string
  requests: number
  inputTokens: number
  outputTokens: number
  cacheReadTokens: number
  cacheWriteTokens: number
  reasoningTokens: number
  totalTokens: number
  rotations: number
  avgDurationMs: number
}
export type RecentRequest = {
  id: number
  ts: number
  chatId: string | null
  provider: string
  model: string
  status: string
  error: string | null
  inputTokens: number
  outputTokens: number
  cacheReadTokens: number
  cacheWriteTokens: number
  reasoningTokens: number
  durationMs: number
  rotations: number
}
export type AnalyticsSummary = {
  days: number
  since: number
  totals: TokenTotals
  daily: DayBucket[]
  models: ModelStat[]
  recent: RecentRequest[]
  warpEvents: WarpEvent[]
}
type ResultMap = {
  warp_config: WarpConfig
  warp_save_config: WarpConfig
  warp_status: WarpStatus
  warp_connect: WarpStatus
  warp_disconnect: WarpStatus
  warp_rotate: RotationOutcome
  warp_probe: WarpProbe
  warp_events: WarpEvent[]
  mullvad_relays: MullvadCatalog
  analytics_summary: AnalyticsSummary
  review_change: FileReview
  apply_change: void
  open_local_text: Document
  file_access: FileAccess
  set_file_access: void
  read_named_paths: Attachment[]
  set_background: void
  show_workspace: void
  quit_snowman: void
  island_context: Workspace | null
  island_chats: { id: string; title: string; updated: number; messages: number }[]
  island_chat: Chat
  codex_chats: { id: string; title: string; updated: string }[]
  codex_messages: Pick<Message, "role" | "content">[]
  workspace_command: void
  live_dictation: void
  finish_dictation: void
  transcribe_handy: string
  island_chat_action: void
  island_sync: void
  set_island: void
  resize_island: void
  codex_limits: LimitWindow[]
  codex_accounts: CodexAccount[]
  codex_account_add: CodexAccount[]
  codex_account_select: CodexAccount[]
  codex_account_remove: CodexAccount[]
  codex_account_connect: CodexAccount[]
  codex_account_disconnect: CodexAccount[]
  codex_account_check: boolean
  has_credential: boolean
  load_workspace: { revision: number; data: Workspace | null }
  save_workspace: number
  choose_project: string | null
  list_files: string[]
  search_files: { path: string; line: number; text: string }[]
  read_file: Document
  choose_text: Document[]
  choose_attachment: Attachment[]
  save_file: Document
  export_markdown: Document | null
  preview_edit: { diff: string; version: string | null }
  apply_edit: boolean
  run_task: { stdout: string; stderr: string; code: number | null } | null
  stream_chat: TokenUsage
  stop_operation: void
  transcribe: string
  account_connect: void
  account_check: boolean
  account_disconnect: void
  build_info: { version: string; os: string; arch: string; database: string }
}

type ChatRequest = { provider: Provider; model: string; instructions: string; turns: ChatTurn[]; projectId?: string }
type InputMap = {
  warp_config: undefined
  warp_save_config: { config: WarpConfig }
  warp_status: undefined
  warp_connect: undefined
  warp_disconnect: undefined
  warp_rotate: undefined
  warp_probe: undefined
  warp_events: { limit?: number }
  mullvad_relays: undefined
  analytics_summary: { days?: number }
  review_change: { change: FileChange }
  apply_change: { change: FileChange; expected: FileReview }
  open_local_text: { path: string }
  file_access: undefined
  set_file_access: { mode: FileAccess }
  read_named_paths: { paths: string[]; provider: string; confirm: boolean; writing: boolean }
  set_background: { enabled: boolean }
  show_workspace: undefined
  quit_snowman: undefined
  island_context: undefined
  island_chats: undefined
  island_chat: { id: string }
  codex_chats: undefined
  codex_messages: { id: string }
  workspace_command: { name: string; arg: string }
  live_dictation: { id: string; channel: unknown }
  finish_dictation: { id: string; discard: boolean }
  transcribe_handy: { audio: number[]; mime: string }
  island_chat_action: { action: string; payload?: unknown }
  island_sync: { event: 'chat-sync' | 'chat-progress'; payload: unknown }
  set_island: { enabled: boolean }
  resize_island: { expanded: boolean }
  codex_limits: undefined
  codex_accounts: undefined
  codex_account_add: { label: string }
  codex_account_select: { id: string }
  codex_account_remove: { id: string }
  codex_account_connect: { id: string }
  codex_account_disconnect: { id: string }
  codex_account_check: undefined
  has_credential: { provider: string }
  load_workspace: undefined
  save_workspace: { revision: number; data: Workspace }
  choose_project: { create: boolean }
  list_files: { projectId: string; query: string }
  search_files: { projectId: string; query: string }
  read_file: { project: string; path: string }
  choose_text: { markdown: boolean }
  choose_attachment: undefined
  save_file: Attachment & { project: string | null; expected: string | null }
  export_markdown: { name: string; text: string }
  preview_edit: Attachment & { project: string }
  apply_edit: Attachment & { project: string; expected: string | null }
  run_task: { id: string; project: string; task: string }
  stream_chat: { id: string; chatId?: string; request: ChatRequest; channel: unknown }
  stop_operation: { id: string }
  transcribe: { audio: number[]; mime: string }
  account_connect: { provider: string; secret: string }
  account_check: { provider: string }
  account_disconnect: { provider: string }
  build_info: undefined
}

export type ChatSync = { chat: Chat | null; modelName: string; theme: Theme; limits: LimitWindow[]; limitsError: string }
export type ChatProgress = {
  running: { id: string; chat?: string; label: string } | null
  streaming: string
  thinking: string
  liveActivity: string[]
  error: string
}

declare global {
  interface Window {
    __TAURI__?: { event?: { listen<T>(name: string, handler: (event: { payload: T }) => void): Promise<() => void> }; core: {
      invoke<T>(command: string, args?: Record<string, unknown>): Promise<T>
      Channel: new <T>(onmessage: (payload: T) => void) => unknown
    } }
  }
}

export const native = !!window.__TAURI__
export async function invoke<K extends keyof ResultMap>(command: K, args: InputMap[K]): Promise<ResultMap[K]> {
  if (!window.__TAURI__) throw new Error('Open the snowman desktop application to use this feature.')
  return window.__TAURI__.core.invoke<ResultMap[K]>(command, args)
}
export async function stream(id: string, request: ChatRequest, receive: (event: StreamEvent) => void, chatId?: string) {
  if (!window.__TAURI__) throw new Error('Open snowman desktop to send messages.')
  // Coalesce text bursts before parsing Markdown. Drain the last batch before other events.
  let pending = ''
  let timer: ReturnType<typeof setTimeout> | undefined
  const flush = () => {
    timer = undefined
    if (pending) { receive({ type: 'text', text: pending }); pending = '' }
  }
  const channel = new window.__TAURI__.core.Channel<StreamEvent>(event => {
    if (event.type === 'text') {
      pending += event.text
      timer ??= setTimeout(flush, 40)
      return
    }
    flush()
    receive(event)
  })
  try { return await invoke('stream_chat', { id, chatId, request, channel }) }
  finally { clearTimeout(timer); flush() }
}
export const errorText = (error: unknown) => error instanceof Error ? error.message : String(error)
