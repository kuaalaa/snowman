import { useEffect, useState } from 'react'
import { Dialog } from '../components/Dialog'
import { Icon } from '../components/Icon'
import { errorText, invoke } from '../lib/native'
import type { Chat } from '../lib/model'

type Row = { id: string; title: string; updated: number; messages: number }

export function ResumeChats({ query = '', close, load }: { query?: string; close: () => void; load: (chat: Chat) => void }) {
  const [rows, setRows] = useState<Row[]>([])
  const [search, setSearch] = useState(query)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState('')
  useEffect(() => {
    void invoke('island_chats', undefined).then(setRows).catch(e => setError(errorText(e))).finally(() => setLoading(false))
  }, [])
  async function resume(row: Row) {
    setLoading(true)
    setError('')
    try {
      load(await invoke('island_chat', { id: row.id }))
    } catch (e) {
      setError(errorText(e))
      setLoading(false)
    }
  }
  const needle = search.trim().toLowerCase()
  const matches = rows.filter(row => row.title.toLowerCase().includes(needle))
  return <Dialog title="Resume chat" close={close}>
    <input autoFocus className="palette-input" placeholder="Search saved chats…" aria-label="Search saved chats" value={search}
      onChange={event => setSearch(event.target.value)} />
    <div className="palette-list">{matches.map(row => <button type="button" className="nav" key={row.id} disabled={loading} onClick={() => void resume(row)}>
      <Icon name="chat" /><span>{row.title}</span><small>{row.messages} msg · {new Date(row.updated).toLocaleDateString()}</small>
    </button>)}</div>
    {loading ? <p>Loading saved chats…</p> : !error && !matches.length && <p className="muted">No saved chats match.</p>}
    {error && <p role="alert">{error}</p>}
  </Dialog>
}
