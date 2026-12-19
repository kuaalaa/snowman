import { AssistantReply, FileActions } from './FileActions'
import { Permissions, PathNotice } from './Permissions'
import { useVoiceDraft } from './useVoiceDraft'
import { catalog } from './commands'
import { CodexChats } from './CodexChats'
import { ResumeChats } from './ResumeChats'
import { exportChat, useSlash, Usage, type Command } from './Slash'
import { Dialog } from '../components/Dialog'
import { Attachments, useAttachments } from '../components/Attachments'
import type { Attachment } from '../lib/model'
import { LiveButton, LiveStatus, useLiveVoice, Wave } from './LiveVoice'
import { useEffect, useRef, useState } from 'react'
import { Icon, Logo } from '../components/Icon'
import { Copy, Markdown } from '../components/Markdown'
import { instructionLayers, loadData } from '../lib/model'
import { errorText, invoke, native, type ChatProgress, type ChatSync } from '../lib/native'
import { UsageRing } from './UsageRing'
import '../styles/island.css'

const emptyProgress: ChatProgress = { running: null, streaming: '', thinking: '', liveActivity: [], error: '' }

export function Island() {
  const [open, setOpen] = useState(false)
  const [draft, setDraft] = useState('')
  const [error, setError] = useState('')
  const [unread, setUnread] = useState(false)
  const [sync, setSync] = useState<ChatSync>({ chat: null, modelName: '', theme: 'system', limits: [], limitsError: '' })
  const [progress, setProgress] = useState<ChatProgress>(emptyProgress)
  const input = useRef<HTMLTextAreaElement>(null)
  const log = useRef<HTMLDivElement>(null)
  const follow = useRef(true)
  const visible = useRef(false)

  const chat = sync.chat ?? undefined
  const messages = chat?.messages ?? []
  const theme = sync.theme
  const modelName = sync.modelName
  const busy = !!progress.running
  const status = progress.running?.label || ''
  const thinking = progress.thinking
  const liveActivity = progress.liveActivity
  const partial = progress.streaming
  const shownError = error || progress.error
  const scope = chat?.id ?? 'island'

  const voiceDraft = useVoiceDraft(setDraft, scope)
  const live = useLiveVoice(voiceDraft, e => setError(errorText(e)), scope)
  const [filePath, setFilePath] = useState<string>()
  const [permissions, setPermissions] = useState(false)
  const [codex, setCodex] = useState<string>()
  const [resume, setResume] = useState<string>()
  const [report, setReport] = useState<'usage' | 'limits' | 'instructions' | 'rename'>()
  const [instructions, setInstructions] = useState('')
  const [attachments, setAttachments] = useState<Attachment[]>([])

  const upload = useAttachments(attachments, setAttachments, e => setError(errorText(e)), scope, busy, () => {
    if (!visible.current) void resize(true)
    else input.current?.focus()
  })

  useEffect(() => {
    setAttachments([])
    setError('')
  }, [scope])

  useEffect(() => {
    if (!native) return
    let cancelled = false
    let unlisten: (() => void) | undefined
    void Promise.all([
      window.__TAURI__?.event?.listen<ChatSync>('chat-sync', event => setSync(event.payload)),
      window.__TAURI__?.event?.listen<ChatProgress>('chat-progress', event => setProgress(event.payload)),
    ]).then(listeners => {
      if (cancelled) { for (const stop of listeners) stop?.(); return }
      unlisten = () => { for (const stop of listeners) stop?.() }
      return invoke('island_chat_action', { action: 'ready', payload: null })
    }).catch(e => { if (!cancelled) setError(errorText(e)) })
    return () => { cancelled = true; unlisten?.() }
  }, [])

  const seen = useRef<{ chat?: string; count: number }>({ count: 0 })
  useEffect(() => {
    if (seen.current.chat !== chat?.id) {
      seen.current = { chat: chat?.id, count: messages.length }
      setUnread(false)
      return
    }
    if (open) {
      setUnread(false)
    } else if (messages.length > seen.current.count && messages.at(-1)?.role === 'assistant' && !busy) {
      setUnread(true)
    }
    seen.current.count = messages.length
  }, [chat?.id, messages.length, open, busy])

  async function resize(expanded: boolean) {
    if (!expanded && live.active) live.stop()
    try {
      await invoke('resize_island', { expanded })
      visible.current = expanded
      setOpen(expanded)
      if (expanded) {
        setUnread(false)
        void invoke('island_chat_action', { action: 'request-sync', payload: null }).catch(e => setError(errorText(e)))
      }
    } catch (e) { setError(errorText(e)) }
  }
  useEffect(() => {
    if (!open) return
    input.current?.focus()
  }, [open])
  useEffect(() => {
    if (!open) return
    const key = (e: KeyboardEvent) => {
      if (e.defaultPrevented || document.querySelector('dialog[open]')) return
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 'm' && !busy && !e.repeat) {
        e.preventDefault()
        void live.toggle()
      }
      if (e.key === 'Escape') void resize(false)
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  })
  useEffect(() => {
    if (follow.current && log.current) log.current.scrollTop = log.current.scrollHeight
  }, [messages, partial, shownError, open, busy])

  async function command(name: string, arg: string) {
    setError('')
    switch (name) {
      case 'help': setDraft('/'); input.current?.focus(); return
      case 'files': setFilePath(arg); return
      case 'permissions': setPermissions(true); return
      case 'codex': setCodex(arg); return
      case 'resume':
        if (busy) throw new Error('Stop the current reply before resuming another chat.')
        setResume(arg); return
      case 'new':
        await invoke('island_chat_action', { action: 'new', payload: null }); return
      case 'usage': case 'limits': setReport(name); return
      case 'instructions': {
        const data = loadData(await invoke('island_context', undefined))
        setInstructions(instructionLayers(data).map(pair => pair.join('\n')).join('\n\n'))
        setReport('instructions'); return
      }
      case 'attach': return upload.pick()
      case 'detach': setAttachments([]); return
      case 'copy': {
        const last = messages.slice().reverse().find(m => m.role === 'assistant')
        if (!last) throw new Error('No reply to copy yet.')
        await navigator.clipboard.writeText(last.content); return
      }
      case 'export':
        if (!chat?.messages.length) throw new Error('No messages to export.')
        await exportChat(chat, arg); return
      case 'rename':
        if (!arg) { setReport('rename'); return }
        await invoke('island_chat_action', { action: 'rename', payload: { title: arg } }); return
      case 'pin': case 'archive': {
        if (!messages.length) throw new Error('Start a conversation first.')
        await invoke('island_chat_action', { action: name, payload: null }); return
      }
      case 'stop': if (busy) stop(); else if (live.active) live.stop(); else setError('No active operation.'); return
      case 'theme':
        if (arg && !['light', 'dark', 'system'].includes(arg)) throw new Error('Use /theme light, dark or system.')
        break
    }
    await invoke('workspace_command', { name, arg })
    if (name !== 'snow' && !(name === 'theme' && arg)) await resize(false)
  }
  const commands: Command[] = catalog.map(([name, description, icon]) =>
    [name, description, arg => command(name, arg), icon])
  const slash = useSlash(draft, setDraft, commands, e => setError(errorText(e)))
  async function send() {
    if (busy || live.active || upload.loading || (!draft.trim() && !attachments.length)) return
    if (slash.submit()) return
    setError('')
    follow.current = true
    const text = draft.trim().replace(/^\/\//, '/')
    const files = attachments
    try {
      await invoke('island_chat_action', { action: 'send', payload: { text, attachments: files } })
      setDraft('')
      setAttachments([])
    } catch (e) { setError(errorText(e)) }
  }

  useEffect(() => {
    if (!live.active && voiceDraft.consume()) void send()
  }, [voiceDraft.request, live.active])

  function stop() {
    setError('')
    void invoke('island_chat_action', { action: 'stop', payload: null }).catch(e => setError(errorText(e)))
  }

  const state = live.active ? 'voice' : busy ? 'busy' : unread ? 'unread' : 'idle'
  if (!open) return <div className="island-pill" data-theme={theme} data-state={state} {...upload.handlers} data-file-drop={upload.dragging}>
    <button aria-label="Open Snowman quick chat" title={shownError || 'Open quick chat'} onClick={() => void resize(true)}>
      <Logo size={20} />{live.active ? live.phase === 'finishing' ? 'Finishing' : <Wave levels={live.levels} /> :
        busy ? (status || 'Working…') : shownError ? 'Check chat' : unread ? 'Reply ready' : draft ? 'Draft' : 'snowman'}
    </button>
    <LiveButton voice={live} disabled={busy} />
  </div>
  return <main className="island-panel" data-theme={theme} data-state={state} {...upload.handlers} data-file-drop={upload.dragging}>
    <header><Logo size={21} /><strong>{chat?.title || 'snowman'}</strong><small>{modelName}</small>
      <button title="Show Snowman" aria-label="Show Snowman" onClick={() => {
        void invoke('show_workspace', undefined).then(() => resize(false)).catch(e => setError(errorText(e)))
      }}><Icon name="diagonal" /></button>
      <button title="New chat" aria-label="New chat" disabled={busy || live.active} onClick={() => {
        void invoke('island_chat_action', { action: 'new', payload: null }).catch(e => setError(errorText(e)))
      }}><Icon name="plus" /></button>
      <button title="Collapse (Esc)" aria-label="Collapse" onClick={() => void resize(false)}><Icon name="down" /></button>
    </header>
    <div ref={log} className="island-log" role="log" onScroll={e => {
      const node = e.currentTarget
      follow.current = node.scrollHeight - node.scrollTop - node.clientHeight < 45
    }}>
      {!messages.length && !busy && !shownError && <div className="island-empty">
        <Logo size={36} />
        <strong>{live.active ? 'Dictating…' : 'Quick chat'}</strong>
        <span>Type / for commands</span>
      </div>}
      {messages.map(m => <article className={m.role} key={m.id}>{m.role === 'assistant' ? <AssistantReply content={m.content} /> : <Markdown text={m.content} />}
        <Attachments files={m.attachments} />
        {m.role === 'assistant' && !busy && <Copy text={m.content} onError={e => setError(errorText(e))} />}</article>)}
      {!!partial && <article className="assistant"><Markdown text={partial} live /></article>}
      {busy && <div className="island-live" aria-live="polite">
        <small className="live-wait"><i className="live-dot" />{status || (messages.at(-1)?.role === 'assistant' ? 'Writing…' : 'Preparing a response…')}</small>
        {!!thinking && <details className="live-thinking" open><summary>Progress</summary><pre>{thinking}</pre></details>}
        {!!liveActivity.length && <ul className="live-activity">{liveActivity.map((item, index) => <li key={index}>{item}</li>)}</ul>}
      </div>}
      {shownError && <p role="alert">{shownError}</p>}
    </div>
    <LiveStatus voice={live} />
    <Attachments files={attachments} remove={path => setAttachments(attachments.filter(file => file.path !== path))} />
    {upload.loading && <small role="status">Attaching files…</small>}
    <PathNotice draft={draft} />
    <form onSubmit={e => { e.preventDefault(); void send() }}>
      {!busy && !live.active && slash.menu}
      <textarea ref={input} rows={1} aria-label="Message Snowman" placeholder="Ask snowman…" value={draft} readOnly={busy}
        onChange={e => setDraft(e.target.value)} onKeyDown={e => {
          if (!busy && !live.active && slash.keydown(e)) return
          if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); if (!busy) void send() }
        }} />
      <button type="button" className="attach" title="Attach files" aria-label="Attach files" disabled={busy || upload.loading} onClick={() => void upload.pick()}><Icon name="clip" size={16} /></button>
      <UsageRing limits={sync.limits} error={sync.limitsError} size={18} />
      <LiveButton voice={live} disabled={busy} />
      {busy ? <button key="stop" type="button" aria-label="Stop" onClick={stop}><Icon name="stop" size={14} /></button>
        : <button key="send" disabled={live.active || upload.loading || (!draft.trim() && !attachments.length)} aria-label="Send"><Icon name="up" /></button>}
    </form>
    {filePath !== undefined && <FileActions initial={filePath} close={() => setFilePath(undefined)} />}
    {permissions && <Permissions close={() => setPermissions(false)} />}
    {codex !== undefined && <CodexChats query={codex} close={() => setCodex(undefined)} load={item => {
      setCodex(undefined)
      void invoke('island_chat_action', { action: 'open-chat', payload: { chat: item } }).catch(e => setError(errorText(e)))
    }} />}
    {resume !== undefined && <ResumeChats query={resume} close={() => setResume(undefined)} load={item => {
      setResume(undefined)
      void invoke('island_chat_action', { action: 'open-chat', payload: { chat: item } }).catch(e => setError(errorText(e)))
    }} />}
    {(report === 'usage' || report === 'limits') && <Usage chats={chat ? [chat] : []} chat={chat} codex={report === 'limits'} close={() => setReport(undefined)} />}
    {report === 'instructions' && <Dialog title="Active instructions" close={() => setReport(undefined)}><div className="instruction-list"><pre>{instructions}</pre></div></Dialog>}
    {report === 'rename' && <Dialog title="Rename quick chat" close={() => setReport(undefined)}><input autoFocus className="palette-input" defaultValue={chat?.title || ''}
      onKeyDown={e => { if (e.key === 'Enter') {
        const title = e.currentTarget.value.trim()
        setReport(undefined)
        if (title) void invoke('island_chat_action', { action: 'rename', payload: { title } }).catch(err => setError(errorText(err)))
      } }} /></Dialog>}
  </main>
}
