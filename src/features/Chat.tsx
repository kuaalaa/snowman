import { Attachments, useAttachments } from '../components/Attachments'
import { AssistantReply } from './FileActions'
import { PathNotice } from './Permissions'
import { useVoiceDraft } from './useVoiceDraft'
import { useLiveVoice, LiveStatus, LiveButton } from './LiveVoice'
import { useSlash, type Command } from './Slash'
import { ModelPicker } from '../components/ModelPicker'
import { Winter } from '../components/Winter'
import { useEffect, useRef, useState } from 'react'
import { Icon, Logo } from '../components/Icon'
import { Copy, Markdown } from '../components/Markdown'
import type { Attachment, Chat as Conversation, Project, Settings } from '../lib/model'
import { invoke, native, type LimitWindow } from '../lib/native'
import { useDictation } from './useDictation'
import { UsageRing } from './UsageRing'

const examples = [
  { label: 'Understand a codebase', draft: 'Help me understand the structure of this codebase and where to start.' },
  { label: 'Debug an issue', draft: 'Help me debug this issue. I’ll provide the relevant code and error output.' },
  { label: 'Review a change', draft: 'Review the attached changes for correctness, regressions and missing tests.' },
]
type Props = {
  commands: Command[];
  chat?: Conversation; project?: Project; settings: Settings; busy: boolean; streaming?: string;
  thinking: string; liveActivity: string[]; status: string;
  attachments: Attachment[]; setAttachments: (files: Attachment[]) => void; draft: string; setDraft: (text: string | ((previous: string) => string)) => void;
  send: (text: string) => void; retry: (index: number) => void; branch: (index: number, content: string) => void;
  stop: () => void; onError: (error: unknown) => void; activity: (text: string) => void; accounts: () => void; changeSettings: (patch: Partial<Settings>) => void;
  limits: LimitWindow[]; limitsError: string;
}
export function Chat(props: Props) {
  const { chat, project, settings, busy, streaming, thinking, liveActivity, status, attachments, setAttachments, draft, setDraft, send, retry, branch, stop, onError, activity } = props
  const slash = useSlash(draft, setDraft, props.commands, onError)
  function submit() {
    if (live.active || upload.loading) return
    if (!slash.submit() && !busy && native && (draft.trim() || attachments.length)) send(draft.startsWith('//') ? draft.slice(1) : draft)
  }
  const [editing, setEditing] = useState<number | null>(null)
  const [edit, setEdit] = useState('')
  const tail = useRef<HTMLDivElement>(null)
  const history = useRef<HTMLDivElement>(null)
  const follow = useRef(true)
  const textarea = useRef<HTMLTextAreaElement>(null)
  const scope = chat?.id ?? project?.id
  const voiceDraft = useVoiceDraft(setDraft, scope)
  const live = useLiveVoice(voiceDraft, onError, scope)
  const voice = useDictation(settings, voiceDraft.receive, onError, scope)
  useEffect(() => {
    if (!live.active && voice.status === 'idle' && voiceDraft.consume() && draft.trim() && !busy) submit()
  }, [voiceDraft.request, live.active, voice.status])
  useEffect(() => { follow.current = true; setEditing(null) }, [chat?.id])
  useEffect(() => { if (follow.current) tail.current?.scrollIntoView({ block: 'end' }) }, [chat?.id, chat?.messages.length, streaming])
  useEffect(() => {
    const shortcut = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.shiftKey && event.key.toLowerCase() === 'm') { event.preventDefault(); if (!busy && !event.repeat && voice.status === 'idle') void live.toggle() }
    }
    window.addEventListener('keydown', shortcut)
    return () => window.removeEventListener('keydown', shortcut)
  }, [voice, live, busy])
  const upload = useAttachments(attachments, setAttachments, onError, scope, busy, () => textarea.current?.focus())
  const empty = !chat?.messages.length && streaming === undefined
  return <div className={'chat ' + (empty ? 'empty-chat' : '')} {...upload.handlers} data-file-drop={upload.dragging}>
    <div className="history" ref={history} onScroll={() => {
      const box = history.current
      if (box) follow.current = box.scrollHeight - box.scrollTop - box.clientHeight < 100
    }}>
      {empty ? <div className="session-heading">
        <Winter />
        <h1>What will we build?</h1>
        {project && <span><Icon name="folder" size={14} />{project.name}</span>}
      </div> : <div className="messages">
        {project && <div className="thread-heading"><span><Icon name="folder" size={14} />{project.name}</span></div>}
        {chat?.messages.map((message, i) => <article className={'message ' + message.role} key={message.id}>
          <div className="message-head">{message.role === 'assistant' ? <><Logo size={21} /> snowman</> : 'You'}</div>
          {editing === i ? <><textarea value={edit} aria-label="Edit message" onChange={event => setEdit(event.target.value)} /><div className="actions"><button disabled={!edit.trim() || busy} onClick={() => { branch(i, edit); setEditing(null) }}>Fork and send</button><button onClick={() => setEditing(null)}>Cancel</button></div></> : message.role === 'assistant' ? <AssistantReply content={message.content} /> : <Markdown text={message.content} />}
          <Attachments files={message.attachments} />
          {message.role === 'assistant' && project && proposals(message.content).map((proposal, index) => <Proposal key={index} project={project} proposal={proposal} onError={onError} activity={activity} />)}
          <div className="message-actions"><Copy text={message.content} onError={onError} />
            {message.role === 'user' && <><button className="icon" title="Edit on a new branch" aria-label="Edit on a new branch" disabled={busy} onClick={() => { setEditing(i); setEdit(message.content) }}><Icon name="edit" /></button>
              <button className="icon" title="Retry on a new branch" aria-label="Retry on a new branch" disabled={busy} onClick={() => retry(i)}><Icon name="reset" /></button></>}
          </div>
        </article>)}
        {streaming !== undefined && <article className="message assistant">
          <div className="message-head"><Logo size={21} /> snowman{status && <small className="live-status-label">{status}</small>}</div>
          {!!thinking && <details className="live-thinking" open><summary>Progress</summary><pre>{thinking}</pre></details>}
          {!!liveActivity.length && <ul className="live-activity">{liveActivity.map((item, index) => <li key={index}>{item}</li>)}</ul>}
          {streaming && <Markdown text={streaming} live />}
          {(!streaming || liveActivity.length > 0) && <p className="live-wait" role="status"><i className="live-dot" />{status || 'Preparing a response…'}</p>}
        </article>}
        <div ref={tail} />
      </div>}
    </div>
    <div className="compose-area">
      {!native && <div className="desktop-note">Desktop runtime required for chat and project files.</div>}
      <form className="composer" onSubmit={event => { event.preventDefault(); submit() }}>
        <Attachments files={attachments} remove={path => setAttachments(attachments.filter(file => file.path !== path))} />
        {upload.loading && <small role="status">Attaching files…</small>}
        <PathNotice draft={draft} />
        {slash.menu}
        <textarea aria-controls={slash.menu ? 'slash-list' : undefined} aria-activedescendant={slash.menu ? 'slash-' + slash.active : undefined} ref={textarea} aria-label="Message" placeholder="Describe a task or type / for commands…" rows={2} value={draft} onChange={event => setDraft(event.target.value)}
          onKeyDown={event => {
            if (slash.keydown(event)) return
            if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
              event.preventDefault()
              submit()
            }
          }} />
        <LiveStatus voice={live} />
        {voice.partial && <div className="partial" role="status">{voice.partial}</div>}
        {voice.status !== 'idle' && <div className="partial" role="status">{voice.status === 'recording' ? 'Recording…' : voice.status === 'transcribing' ? 'Transcribing…' : 'Requesting microphone…'}</div>}
        <div className="composer-tools">
          <ModelPicker settings={settings} change={props.changeSettings} configure={props.accounts} />
          <button className="icon attach" type="button" title="Attach files" aria-label="Attach files" disabled={!native || busy || upload.loading} onClick={() => void upload.pick()}><Icon name="clip" /></button>
          <UsageRing limits={props.limits} error={props.limitsError} size={18} />
          {native && <LiveButton voice={live} disabled={busy || voice.status !== 'idle'} />}
          <button className={'icon ' + (voice.status === 'recording' ? 'recording' : '')} type="button" aria-label={voice.status === 'recording' ? 'Stop dictation' : 'Start dictation'} title={settings.voice === 'off' ? 'Enable dictation in Voice settings' : 'Toggle dictation'} disabled={settings.voice === 'off' || live.active} onClick={() => void voice.toggle()}><Icon name="mic" /></button>
          {busy ? <button className="send" type="button" aria-label="Stop" title="Stop" onClick={stop}><Icon name="stop" /></button> : <button className="send" type="submit" aria-label="Send message" title="Send message" disabled={!native || live.active || upload.loading || (!draft.trim() && !attachments.length)}><Icon name="up" /></button>}
        </div>
      </form>
      {empty && <div className="suggestions">{examples.map((example, index) => <button key={example.label} type="button" onClick={() => { setDraft(example.draft); textarea.current?.focus() }}><Icon name={['branch', 'debug', 'review'][index]} size={16} /><span>{example.label}</span><Icon name="diagonal" size={13} /></button>)}</div>}
    </div>
  </div>
}
function proposals(content: string): Attachment[] {
  return [...content.matchAll(/^\s*```snowman-edit\s*\n([\s\S]*?)^\s*```\s*$/gm)].slice(0, 16).flatMap(match => {
    try {
      const value: unknown = JSON.parse(match[1])
      if (value && typeof value === 'object' && 'path' in value && 'text' in value && typeof value.path === 'string' && typeof value.text === 'string') return [{ path: value.path, text: value.text }]
    } catch { /* Incomplete or invalid proposals remain visible as code. */ }
    return []
  })
}
function Proposal({ project, proposal, onError, activity }: { project: Project; proposal: Attachment; onError: (error: unknown) => void; activity: (text: string) => void }) {
  const [preview, setPreview] = useState<{ diff: string; version: string | null }>()
  const [applied, setApplied] = useState(false)
  const [pending, setPending] = useState(false)
  async function review(apply: boolean) {
    setPending(true)
    try {
      if (apply && preview) {
        if (await invoke('apply_edit', { project: project.id, ...proposal, expected: preview.version })) {
          setApplied(true)
          activity('Edited ' + proposal.path)
        }
      } else setPreview(await invoke('preview_edit', { project: project.id, ...proposal }))
    } catch (error) { onError(error) }
    finally { setPending(false) }
  }
  return <div className="proposal"><div className="actions"><Icon name="edit" /><span>{proposal.path}</span>
    {applied ? <strong>Applied</strong> : preview ? <><button disabled={pending} onClick={() => void review(true)}>Apply change</button><button onClick={() => setPreview(undefined)}>Close diff</button></> : <button disabled={pending || !native} onClick={() => void review(false)}>Review diff</button>}
  </div>{preview && !applied && <pre className="diff">{preview.diff.split('\n').map((line, i) => <span key={i} className={line.startsWith('+') ? 'addition' : line.startsWith('-') ? 'deletion' : ''}>{line + '\n'}</span>)}</pre>}</div>
}
