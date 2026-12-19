import { useEffect, useState, type KeyboardEvent } from 'react'
import { Dialog } from '../components/Dialog'
import { Icon } from '../components/Icon'
import type { Chat, Message } from '../lib/model'
import { invoke, errorText, type CodexAccount, type LimitWindow } from '../lib/native'

export type Command = [name: string, description: string, action: (arg: string) => unknown, icon?: string]

export function useSlash(draft: string, setDraft: (text: string) => void, commands: Command[], notify: (e: unknown) => void) {
  const [index, setIndex] = useState(0)
  const [dismissed, dismiss] = useState(false)
  const match = /^\/([a-z-]*)(?:\s+(.*))?$/i.exec(draft)
  const name = match?.[1].toLowerCase() ?? ''
  const arg = match?.[2]?.trim() ?? ''
  const options = match && !dismissed ? commands.filter(([key]) => key.startsWith(name)) : []
  const active = Math.min(index, options.length - 1)
  useEffect(() => { setIndex(0); dismiss(false) }, [draft])

  function run(command?: Command) {
    if (!command) { notify('Unknown command. Type /help or use // to send a literal slash.'); return }
    if (arg && !['files','codex','resume','search','rename','export','theme'].includes(command[0])) {
      notify('/' + command[0] + ' takes no arguments. Use // to send a literal slash.'); return
    }
    setDraft('')
    try { Promise.resolve(command[2](arg)).catch(notify) } catch (error) { notify(error) }
  }
  function submit() {
    if (!match) return false
    if (!name && options.length) return true
    run(commands.find(([key]) => key === name) ?? (options.length === 1 ? options[0] : undefined))
    return true
  }
  function keydown(e: KeyboardEvent<HTMLTextAreaElement>) {
    if (!options.length || e.nativeEvent.isComposing || e.shiftKey) return false
    if (e.key === 'Escape') dismiss(true)
    else if (e.key === 'Tab') setDraft('/' + options[active][0])
    else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      const next = (active + (e.key === 'ArrowDown' ? 1 : -1) + options.length) % options.length
      setIndex(next)
      document.getElementById('slash-' + next)?.scrollIntoView({ block: 'nearest' })
    } else if (e.key === 'Enter') run(options[active])
    else return false
    e.preventDefault()
    return true
  }
  const menu = options.length > 0 && <div className="slash-menu" role="listbox" id="slash-list" aria-label="Slash commands">
    {options.map((command, i) => <button key={command[0]} id={'slash-' + i} role="option" aria-selected={i === active}
      type="button" onMouseDown={e => e.preventDefault()} onClick={() => run(command)}>
      <Icon name={command[3] ?? 'prompt'} size={15} /><strong>/{command[0]}</strong><span>{command[1]}</span>
    </button>)}
  </div>
  return { menu, keydown, submit, active }
}

export async function exportChat(chat: Chat, name: string) {
  const filename = (name || chat.title).replace(/\.md$/i, '').replace(/[^\p{L}\p{N} _.-]/gu, '_').trim().slice(0, 90)
  const sections = chat.messages.map(m => '## ' + (m.role === 'user' ? 'You' : 'snowman') + '\n\n' + m.content)
  return invoke('export_markdown', { name: (filename || 'chat') + '.md', text: ['# ' + chat.title, ...sections].join('\n\n') + '\n' })
}

function Stats({ title, messages }: { title: string; messages: Message[] }) {
  const replies = messages.filter(m => m.role === 'assistant')
  const counted = replies.filter(m => m.usage?.input != null && m.usage.output != null)
  const total = (key: 'input' | 'output') => counted.reduce((sum, m) => sum + (m.usage?.[key] ?? 0), 0).toLocaleString()
  return <section><strong>{title}</strong>
    <p>{messages.length} messages · {replies.length} replies</p>
    {counted.length > 0 && <p>{total('input')} input tokens · {total('output')} output tokens</p>}
    <small>Token counts available for {counted.length} of {replies.length} replies</small>
  </section>
}

export function Usage({ chats, chat, codex, close }: { chats: Chat[]; chat?: Chat; codex: boolean; close: () => void }) {
  const [windows, setWindows] = useState<LimitWindow[]>()
  const [accounts, setAccounts] = useState<CodexAccount[]>([])
  const [error, setError] = useState('')
  useEffect(() => {
    if (!codex) return
    let current = true
    void Promise.all([invoke('codex_limits', undefined), invoke('codex_accounts', undefined)])
      .then(([limits, list]) => { if (current) { setWindows(limits); setAccounts(list) } })
      .catch(e => { if (current) setError(errorText(e)) })
    return () => { current = false }
  }, [codex])
  const active = accounts.find(account => account.active)
  const signedIn = accounts.filter(account => account.connected).length
  const unique = new Map(chats.flatMap(c => c.messages.map(m => [m.id, m] as const)))
  return <Dialog title="Usage" close={close}><div className="usage">
    {codex && <section><strong>Codex account limits{active ? ' · ' + active.label : ''}</strong>
      {!windows && <p>{error || 'Checking limits…'}</p>}
      {windows?.map((w,i) => <p key={i}>{w.windowDurationMins ? (w.windowDurationMins >= 1440 ? w.windowDurationMins / 1440 + 'd' : w.windowDurationMins / 60 + 'h') : 'Window ' + (i+1)} · {w.usedPercent}% used
        {w.resetsAt && ' · Resets ' + new Date(w.resetsAt * 1000).toLocaleString()}</p>)}
      {!!accounts.length && <small>{signedIn} of {accounts.length} account{accounts.length === 1 ? '' : 's'} signed in. When the active account hits a limit, Snowman switches to the next signed-in account automatically; manage accounts in Settings → Accounts.</small>}
    </section>}
    <Stats title="This chat" messages={chat?.messages ?? []} />
    <Stats title={'All saved chats (' + chats.length + ')'} messages={[...unique.values()]} />
    <small>Local counts exclude deleted chats and count shared messages once. Billing and account quotas are separate.</small>
  </div></Dialog>
}
