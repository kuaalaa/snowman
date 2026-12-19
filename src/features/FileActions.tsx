import { useMemo, useState } from 'react'
import { Dialog } from '../components/Dialog'
import { Markdown } from '../components/Markdown'
import { errorText, invoke, type FileChange, type FileReview } from '../lib/native'

const labels = { create: 'Create file', edit: 'Edit file', mkdir: 'Create folder', move: 'Move or rename', delete: 'Move to Trash' }

function parse(content: string) {
  const changes: FileChange[] = []
  const text = content.replace(/^```snowman-file[ \t]*\r?\n([\s\S]*?)^```[ \t]*\r?$/gm, (block, body) => {
    try {
      const value = JSON.parse(body)
      if (!value || !Object.hasOwn(labels, value.action) || typeof value.path !== 'string') return block
      if (['create', 'edit'].includes(value.action) && typeof value.text !== 'string') return block
      if (value.action === 'move' && typeof value.destination !== 'string') return block
      changes.push({ action: value.action, path: value.path, text: value.text, destination: value.destination })
      return ''
    } catch { return block }
  })
  return { text: text.trim(), changes }
}

export function AssistantReply({ content }: { content: string }) {
  const { text, changes } = useMemo(() => parse(content), [content])
  return <>
    {text && <Markdown text={text} />}
    {changes.map((change, i) => <ChangeCard key={i} change={change} />)}
  </>
}

function ChangeCard({ change, reset }: { change: FileChange; reset?: () => void }) {
  const [preview, setPreview] = useState<FileReview>()
  const [busy, setBusy] = useState(false)
  const [done, setDone] = useState(false)
  const [error, setError] = useState('')
  async function review() {
    setError(''); setBusy(true)
    try {
      if (!preview) setPreview(await invoke('review_change', { change }))
      else {
        await invoke('apply_change', { change, expected: preview })
        setDone(true)
      }
    } catch (e) { setPreview(undefined); setError(errorText(e)) }
    finally { setBusy(false) }
  }
  return <section className="file-change">
    <strong>{done ? 'Applied · ' : ''}{labels[change.action]}</strong>
    <code>{preview?.path ?? change.path}</code>
    {change.action === 'move' && <code>→ {preview?.destination ?? change.destination}</code>}
    {preview && !done && <>
      {preview.diff && <pre className="diff">{preview.diff}</pre>}
      {change.action === 'delete' && <p>{preview.folder ? 'This folder and everything inside it will move to Trash.' : 'You can restore this file from Trash.'}</p>}
    </>}
    {error && <p role="alert">{error}</p>}
    <div className="actions">
      {!done && <button className="primary" disabled={busy} onClick={() => void review()}>{preview ? labels[change.action] : 'Review change'}</button>}
      {preview && !done && <button disabled={busy} onClick={() => setPreview(undefined)}>Cancel</button>}
      {reset && <button disabled={busy} onClick={reset}>{done ? 'New action' : 'Back'}</button>}
    </div>
  </section>
}

export function FileActions({ close, initial }: { close: () => void; initial: string }) {
  const [action, setAction] = useState<FileChange['action']>(initial ? 'edit' : 'create')
  const [path, setPath] = useState(initial.replace(/^["']|["']$/g, ''))
  const [destination, setDestination] = useState('')
  const [text, setText] = useState('')
  const [version, setVersion] = useState<string>()
  const [change, setChange] = useState<FileChange>()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  async function load() {
    setBusy(true); setError('')
    try {
      const file = await invoke('open_local_text', { path })
      setText(file.text); setVersion(file.version)
    } catch (e) { setError(errorText(e)) }
    finally { setBusy(false) }
  }
  return <Dialog title="Local files" close={close}>
    {change ? <ChangeCard change={change} reset={() => { setChange(undefined); setVersion(undefined) }} /> :
      <div className="file-actions">
        <small>Local only. Enable Full file access in /permissions.</small>
        <select aria-label="File action" value={action} disabled={busy} onChange={e => { setAction(e.target.value as FileChange['action']); setVersion(undefined); setError(''); setText('') }}>
          {Object.entries(labels).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
        </select>
        <input autoFocus aria-label="File path" placeholder="~/Documents/notes.txt" disabled={busy} value={path} onChange={e => { setPath(e.target.value); setVersion(undefined); setError('') }} />
        {action === 'move' && <input aria-label="Destination" placeholder="New path including name" value={destination} onChange={e => setDestination(e.target.value)} />}
        {(action === 'create' || action === 'edit' && version) && <textarea aria-label="File contents" rows={7} value={text} onChange={e => setText(e.target.value)} />}
        {error && <p role="alert">{error}</p>}
        {action === 'edit' && !version ? <button disabled={!path || busy} onClick={() => void load()}>Load file</button> :
          <button disabled={!path || (action === 'move' && !destination)} onClick={() => setChange({ action, path, text, destination, version })}>Continue</button>}
      </div>}
  </Dialog>
}
