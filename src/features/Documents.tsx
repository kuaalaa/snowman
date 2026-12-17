import { useEffect, useRef, useState } from 'react'
import { Icon } from '../components/Icon'
import { Markdown } from '../components/Markdown'
import type { Document, Project } from '../lib/model'
import { invoke, native } from '../lib/native'

type Tab = { key: string; path: string; text: string; original: string; version: string | null; project: string | null }
export function Documents({ project, onError }: { project?: Project; onError: (error: unknown) => void }) {
  const [tabs, setTabs] = useState<Tab[]>([])
  const [selected, setSelected] = useState('')
  const [mode, setMode] = useState('Split')
  const [full, setFull] = useState(false)
  const [find, setFind] = useState('')
  const [replace, setReplace] = useState('')
  const [filename, setFilename] = useState('')
  const [files, setFiles] = useState<string[]>([])
  const [saving, setSaving] = useState(false)
  const editor = useRef<HTMLTextAreaElement>(null)
  const tab = tabs.find(item => item.key === selected)
  const dirty = tabs.some(item => item.text !== item.original || !item.version)
  useEffect(() => {
    let valid = true
    if (project && native) void invoke('list_files', { projectId: project.id, query: '.md' })
      .then(paths => { if (valid) setFiles(paths.filter(path => /\.(md|markdown)$/i.test(path))) })
      .catch(onError)
    else setFiles([])
    return () => { valid = false }
  }, [project, onError])
  useEffect(() => {
    const confirm = (event: BeforeUnloadEvent) => { if (dirty) event.preventDefault() }
    window.addEventListener('beforeunload', confirm)
    return () => window.removeEventListener('beforeunload', confirm)
  }, [dirty])
  function add(doc: Pick<Document, 'path' | 'text'> & { version: string | null }, projectId: string | null) {
    const key = (projectId || '') + ':' + doc.path
    setTabs(items => items.some(item => item.key === key) ? items : [...items, { ...doc, project: projectId, key, original: doc.text }])
    setSelected(key)
  }
  async function open() {
    try {
      for (const doc of await invoke('choose_text', { markdown: true })) add(doc, null)
    } catch (error) { onError(error) }
  }
  async function openProject(path: string) {
    if (!project) return
    try { add(await invoke('read_file', { project: project.id, path }), project.id) }
    catch (error) { onError(error) }
  }
  function create() {
    const path = filename.trim()
    if (!path) return
    add({ path: /\.(md|markdown)$/i.test(path) ? path : path + '.md', text: '', version: null }, project?.id || null)
    setFilename('')
  }
  async function save() {
    if (!tab || saving) return
    setSaving(true)
    try {
      const result = !tab.project && !tab.version
        ? await invoke('export_markdown', { name: tab.path, text: tab.text })
        : await invoke('save_file', { project: tab.project, path: tab.path, text: tab.text, expected: tab.version })
      if (result) setTabs(items => items.map(item => item.key === tab.key ? { ...item, path: result.path, version: result.version, original: result.text } : item))
    } catch (error) { onError(error) }
    finally { setSaving(false) }
  }
  function next() {
    if (!editor.current || !tab || !find) return
    const first = tab.text.indexOf(find, editor.current.selectionEnd)
    const index = first >= 0 ? first : tab.text.indexOf(find)
    if (index >= 0) {
      editor.current.focus()
      editor.current.setSelectionRange(index, index + find.length)
    }
  }
  const changeText = (text: string) => setTabs(items => items.map(item => item.key === selected ? { ...item, text } : item))
  return <section className={'page documents' + (full ? ' full-editor' : '')}
    onKeyDown={event => { if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 's') { event.preventDefault(); void save() } }}
    onDragOver={event => event.preventDefault()} onDrop={event => {
      event.preventDefault()
      for (const file of event.dataTransfer.files) {
        if (!/\.(md|markdown)$/i.test(file.name) || file.size > 512 * 1024) continue
        void file.text().then(text => add({ path: file.name, text, version: null }, null)).catch(onError)
      }
    }}>
    <header className="page-title"><h1>Documents</h1><div className="actions">
      <button disabled={!native} onClick={() => void open()}>Open Markdown</button>
      <button onClick={() => setFull(!full)}>{full ? 'Exit fullscreen' : 'Fullscreen'}</button>
      <button className="primary" disabled={!tab || !native || saving || (tab.version !== null && tab.text === tab.original)} onClick={() => void save()}>{saving ? 'Saving…' : 'Save'}</button>
    </div></header>
    <div className="actions document-tools">
      <input aria-label="New filename" placeholder="New file name" value={filename} onChange={event => setFilename(event.target.value)} onKeyDown={event => { if (event.key === 'Enter') create() }} />
      <button disabled={!filename.trim()} onClick={create}>Create</button>
      {!!files.length && <select aria-label="Project Markdown files" value="" onChange={event => void openProject(event.target.value)}><option value="">Project Markdown files</option>{files.map(path => <option key={path}>{path}</option>)}</select>}
    </div>
    {!!tabs.length && <div className="tabs">{tabs.map(item => <div className={'tab ' + (item.key === selected ? 'selected' : '')} key={item.key}>
      <button className="plain" onClick={() => setSelected(item.key)}>{item.path.split(/[/\\]/).at(-1)}{(item.original !== item.text || !item.version) && ' •'}</button>
      <button className="icon" title="Close document" aria-label={'Close ' + item.path} onClick={() => {
        if ((item.original !== item.text || !item.version) && !window.confirm('Discard unsaved changes?')) return
        const remaining = tabs.filter(other => other.key !== item.key)
        setTabs(remaining)
        if (item.key === selected) setSelected(remaining.at(-1)?.key || '')
      }}><Icon name="close" size={13} /></button>
    </div>)}</div>}
    {tab ? <><div className="actions editor-tools">
      {['Edit', 'Split', 'Preview'].map(value => <button className={mode === value ? 'selected' : ''} key={value} onClick={() => setMode(value)}>{value}</button>)}
      {mode !== 'Preview' && <><input aria-label="Find" placeholder="Find text" value={find} onChange={event => setFind(event.target.value)} onKeyDown={event => { if (event.key === 'Enter') next() }} />
        <button disabled={!find} onClick={next}>Find next</button><input aria-label="Replace with" placeholder="Replace with" value={replace} onChange={event => setReplace(event.target.value)} />
        <button disabled={!find} onClick={() => changeText(tab.text.split(find).join(replace))}>Replace all</button></>}
    </div><div className={'editor-view editor-mode-' + mode.toLowerCase()}>
      {mode !== 'Preview' && <textarea spellCheck={false} ref={editor} aria-label="Markdown editor" value={tab.text} onChange={event => changeText(event.target.value)} />}
      {mode !== 'Edit' && <div className="markdown-preview"><Markdown text={tab.text || '*Empty document*'} /></div>}
    </div></> : <div className="empty-small"><Icon name="file" size={22} /><p>Open or drop a Markdown file to start editing.</p></div>}
  </section>
}
