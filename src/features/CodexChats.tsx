import { useEffect, useState } from 'react'
import { Dialog } from '../components/Dialog'
import { Icon } from '../components/Icon'
import { errorText, invoke } from '../lib/native'
import { id, type Chat } from '../lib/model'

export function CodexChats({ close, load, query = '' }: { close: () => void; load: (chat: Chat) => void; query?: string }) {
  const [rows, setRows] = useState<{ id: string; title: string; updated: string }[]>([])
  const [search, setSearch] = useState(query)
  const [preview, setPreview] = useState<Chat>()
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState('')
  useEffect(() => {
    void invoke('codex_chats', undefined).then(setRows).catch(e => setError(errorText(e))).finally(() => setLoading(false))
  }, [])
  async function select(row: typeof rows[number]) {
    setLoading(true)
    setError('')
    try {
      const messages = await invoke('codex_messages', { id: row.id })
      setPreview({ id: id(), title: row.title, updated: Date.now(), messages: messages.map(m => ({ ...m, id: id() })) })
    } catch (e) { setError(errorText(e)) }
    finally { setLoading(false) }
  }
  const matches = rows.filter(row => row.title.toLowerCase().includes(search.trim().toLowerCase()))
  return <Dialog title="Codex chats" close={close}>
    {preview ? <>
      <div className="codex-preview">{preview.messages.map(m => <article key={m.id}>
        <strong>{m.role === 'user' ? 'You' : 'Codex'}</strong><p>{m.content}</p>
      </article>)}</div>
      <p className="muted">Sending a follow-up shares this copy with your selected chat model. The original stays in Codex.</p>
      <div className="actions"><button onClick={() => setPreview(undefined)}>Back</button>
        <button className="primary" onClick={() => { load(preview); close() }}>Continue a copy</button></div>
    </> : <>
      <input autoFocus className="palette-input" placeholder="Search local Codex chats…" aria-label="Search Codex chats" value={search} onChange={e => setSearch(e.target.value)} />
      <div className="palette-list">{matches.map(row => <button type="button" className="nav" key={row.id} disabled={loading} onClick={() => void select(row)}>
        <Icon name="chat" /><span>{row.title}</span><small>{new Date(row.updated).toLocaleDateString()}</small>
      </button>)}</div>
      {loading ? <p>Loading chats…</p> : !error && !matches.length && <p>No matching local chats.</p>}
      {error && <p role="alert">{error}</p>}
    </>}
  </Dialog>
}
