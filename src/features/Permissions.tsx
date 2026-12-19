import { useEffect, useState } from 'react'
import { Dialog } from '../components/Dialog'
import type { Attachment, Message } from '../lib/model'
import { errorText, invoke, type FileAccess } from '../lib/native'

const choices: [FileAccess, string, string][] = [
  ['manual', 'Manual attachments', 'Only share files you attach yourself.'],
  ['ask', 'Ask first', 'Confirm the paths and provider before sharing.'],
  ['manage', 'Full file access', 'Directly read and edit files inside the active project, and propose reviewed changes for files outside it.'],
  ['computer', 'Full computer access', 'Let Snowman read and change any file, run shell commands, apply file actions directly, and edit the active project in place without review.'],
  ['full', 'Full read access', 'Automatically attach named text files and folder listings your account can read. Sensitive paths still ask.'],
]

export function Permissions({ close }: { close: () => void }) {
  const [mode, setMode] = useState<FileAccess>()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  useEffect(() => { void invoke('file_access', undefined).then(setMode).catch(e => setError(errorText(e))) }, [])
  async function change(next: FileAccess) {
    setBusy(true)
    setError('')
    try { await invoke('set_file_access', { mode: next }); setMode(next) }
    catch (e) { setError(errorText(e)) }
    finally { setBusy(false) }
  }
  return <Dialog title="File permissions" close={close}>
    <div className="access-options">
      <p>Applies to Snowman and the island. Use an absolute path or ~/ and quote paths with spaces.</p>
      {choices.map(([key, label, detail]) => <label key={key}>
        <input type="radio" name="file-access" checked={mode === key} disabled={busy || !mode} onChange={() => void change(key)} />
        <span><strong>{label}</strong><small>{detail}</small></span>
      </label>)}
      <p>Full computer access runs shell commands and edits files directly when the model requests them, including inside the selected project. Attached content goes to the selected provider and stays in the conversation. Project tasks keep their existing approvals.</p>
      {error && <p role="alert">{error}</p>}
    </div>
  </Dialog>
}

// Resolve references in the freshly submitted user message only, never in
// model replies, prior messages, command outputs or attachment contents.
export function namedPaths(text: string) {
  const result = new Set<string>()
  const pattern = /(?:^|[\s(])@?(?:(["'`])((?:~?\/)[^\r\n]+?)\1|(~?\/[^\s"'<>|`]+))/gu
  for (const match of text.matchAll(pattern)) {
    const path = match[2] || match[3].replace(/[.,?!;:)\]}]+$/, '')
    if (!path || path.startsWith('//') || /^\/[\w-]+$/.test(path) && !match[2] && !match[0].includes('@')) continue
    result.add(path)
  }
  return [...result]
}

function askFirst(text: string) {
  return /[\r\n]/.test(text) || /\b(?:do not|don['’]t|never|without)\b/i.test(text) ||
    !/\b(?:read|review|check|look|debug|analy[sz]e|inspect|list|show|open|summari[sz]e|explain|attach|load|scan)\b/i.test(text) && !text.trim().startsWith('@')
}

export async function resolveMessage(message: Message, provider: string): Promise<Message> {
  const paths = namedPaths(message.content)
  if (!paths.length) return message
  // Moving and trashing only require paths, including for binary files.
  if (/^(?:please\s+)?(?:delete|remove|trash|move|rename|mkdir)\s/i.test(message.content.trim())
    && ['manage', 'computer'].includes(await invoke('file_access', undefined))) return message
  const writing = /\b(?:create|make|new|write|add|rename|move|save|generate|mkdir|build)\b/i.test(message.content)
  const files = await invoke('read_named_paths', { paths, provider, confirm: askFirst(message.content), writing })
  if (!files.length) return message
  const combined = new Map<string, Attachment>()
  for (const file of [...message.attachments ?? [], ...files]) combined.set(file.path, file)
  if (combined.size > 8) throw new Error('Send at most eight attachments per message.')
  return { ...message, attachments: [...combined.values()] }
}

export function PathNotice({ draft }: { draft: string }) {
  const paths = namedPaths(draft)
  const [mode, setMode] = useState<FileAccess>()
  const active = paths.length > 0
  useEffect(() => {
    if (!active) return
    let current = true
    const sync = () => { void invoke('file_access', undefined).then(value => { if (current) setMode(value) }).catch(() => {}) }
    sync()
    window.addEventListener('focus', sync)
    return () => { current = false; window.removeEventListener('focus', sync) }
  }, [active])
  if (!active || !mode || mode === 'manual') return null
  return <div className="path-notice" title={paths.join('\n')}>{mode === 'ask' || askFirst(draft) ? 'Confirm before sharing' : 'Share with model'} · {paths.map(path => path.split('/').filter(Boolean).pop()).join(', ')}</div>
}
