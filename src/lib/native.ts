import type { Provider } from './providers'
import type { Attachment, Document, Message, TokenUsage, Workspace } from './model'

export type LimitWindow = { usedPercent: number; resetsAt: number | null; windowDurationMins: number | null }
type ResultMap = {
  codex_limits: LimitWindow[]
  has_credential: boolean
  load_workspace: { revision: number; data: Workspace | null }
  save_workspace: number
  choose_project: string | null
  list_files: string[]
  search_files: { path: string; line: number; text: string }[]
  read_file: Document
  choose_text: Document[]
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
  codex_account: boolean
  build_info: { version: string; os: string; arch: string; database: string }
}

type ChatRequest = { provider: Provider; model: string; instructions: string; turns: Pick<Message, 'role' | 'content'>[] }
type InputMap = {
  codex_limits: undefined
  has_credential: { provider: string }
  load_workspace: undefined
  save_workspace: { revision: number; data: Workspace }
  choose_project: { create: boolean }
  list_files: { projectId: string; query: string }
  search_files: { projectId: string; query: string }
  read_file: { project: string; path: string }
  choose_text: { markdown: boolean }
  save_file: Attachment & { project: string | null; expected: string | null }
  export_markdown: { name: string; text: string }
  preview_edit: Attachment & { project: string }
  apply_edit: Attachment & { project: string; expected: string | null }
  run_task: { id: string; project: string; task: string }
  stream_chat: { id: string; request: ChatRequest; channel: unknown }
  stop_operation: { id: string }
  transcribe: { audio: number[]; mime: string }
  account_connect: { provider: string; secret: string }
  account_check: { provider: string }
  account_disconnect: { provider: string }
  codex_account: { action: 'check' | 'connect' | 'disconnect' }
  build_info: undefined
}

declare global {
  interface Window {
    __TAURI__?: { core: {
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
export async function stream(id: string, request: ChatRequest, receive: (token: string) => void) {
  if (!window.__TAURI__) throw new Error('Open snowman desktop to send messages.')
  return invoke('stream_chat', { id, request, channel: new window.__TAURI__.core.Channel(receive) })
}
export const errorText = (error: unknown) => error instanceof Error ? error.message : String(error)
