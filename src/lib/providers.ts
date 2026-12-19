import type { Settings } from './model'

export const providers = { opencode: 'OpenCode', codex: 'Codex', anthropic: 'Anthropic' } as const
export type Provider = keyof typeof providers
export type Model = { id: string; name: string; provider: Provider }

export const OPENCODE_FREE_MODEL = 'deepseek-v4.1-flash-free'

// A local catalog keeps browsing independent of login, network and account entitlements.
export const models: Model[] = [
  { provider: 'opencode', id: OPENCODE_FREE_MODEL, name: 'DeepSeek V4.1 Flash Free' },
  { provider: 'opencode', id: 'deepseek-v4.1-flash', name: 'DeepSeek V4.1 Flash' },
  ...[
    ['gpt-6.3-astra', 'GPT-6.3 Astra'], ['gpt-6.2-astra', 'GPT-6.2 Astra'],
    ['gpt-6.2-sol', 'GPT-6.2 Sol'], ['gpt-6.1-terra', 'GPT-6.1 Terra'],
    ['gpt-6.1-sol', 'GPT-6.1 Sol'], ['gpt-6-astra', 'GPT-6 Astra'],
    ['gpt-6-sol', 'GPT-6 Sol'], ['gpt-6-luna', 'GPT-6 Luna'], ['gpt-5.6-luna', 'GPT-5.6 Luna'],
  ].map(([id, name]) => ({ provider: 'codex' as const, id, name })),
  ...[
    ['claude-fable-5-2', 'Claude Fable 5.2'], ['claude-opus-5-5', 'Claude Opus 5.5'],
    ['claude-sonnet-5-5', 'Claude Sonnet 5.5'], ['claude-haiku-5-5', 'Claude Haiku 5.5'],
    ['claude-opus-5', 'Claude Opus 5'], ['claude-sonnet-5', 'Claude Sonnet 5'],
    ['claude-opus-4-8', 'Claude Opus 4.8'], ['claude-sonnet-4-6', 'Claude Sonnet 4.6'],
  ].map(([id, name]) => ({ provider: 'anthropic' as const, id, name })),
]

export function selectedModel(settings: Settings) {
  // Old selections were routed via OpenCode. Never silently send those chats to a different service.
  return models.find(m => m.id === settings.model && m.provider === (settings.selection?.provider ?? 'opencode'))
}

export function needsCredential(model: Model) {
  return !(model.provider === 'opencode' && model.id === OPENCODE_FREE_MODEL)
}
