import { useSlash, type Command } from './Slash'
import { ModelPicker } from '../components/ModelPicker'
import { Winter, Skeleton } from '../components/Winter'
import { useEffect, useRef, useState } from 'react'
import { Icon, Logo } from '../components/Icon'
import { Copy, Markdown } from '../components/Markdown'
import type { Attachment, Chat as Conversation, Project, Settings } from '../lib/model'
import { invoke, native } from '../lib/native'
import { useDictation } from './useDictation'

const examples = [
  { label: 'Understand a codebase', draft: 'Help me understand the structure of this codebase and where to start.' },
  { label: 'Debug an issue', draft: 'Help me debug this issue. I’ll provide the relevant code and error output.' },
  { label: 'Review a change', draft: 'Review the attached changes for correctness, regressions and missing tests.' },
]
type Props = {
  commands: Command[];
  chat?: Conversation; project?: Project; settings: Settings; busy: boolean; streaming?: string;
  attachments: Attachment[]; setAttachments: (files: Attachment[]) => void; draft: string; setDraft: (text: string | ((previous: string) => string)) => void;
  send: (text: string) => void; retry: (index: number) => void; branch: (index: number, content: string) => void;
  stop: () => void; onError: (error: unknown) => void; activity: (text: string) => void; accounts: () => void; changeSettings: (patch: Partial<Settings>) => void;
}
export function Chat(props: Props) {
  const { chat, project, settings, busy, streaming, attachments, setAttachments, draft, setDraft, send, retry, branch, stop, onError, activity } = props
  const slash = useSlash(draft, setDraft, props.commands, onError)
  function submit() {
    if (!slash.submit() && !busy && native && draft.trim()) send(draft.startsWith('//') ? draft.slice(1) : draft)
  }
  const [editing, setEditing] = useState<number | null>(null)
  const [edit, setEdit] = useState('')
  const tail = useRef<HTMLDivElement>(null)
  const history = useRef<HTMLDivElement>(null)
  const follow = useRef(true)
  const textarea = useRef<HTMLTextAreaElement>(null)
  const voice = useDictation(settings, text => setDraft(previous => previous ? previous + ' ' + text : text), onError)
  useEffect(() => { follow.current = true; setEditing(null) }, [chat?.id])
  useEffect(() => { if (follow.current) tail.current?.scrollIntoView({ block: 'end' }) }, [chat?.id, chat?.messages.length, streaming])
  useEffect(() => {
    const shortcut = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.shiftKey && event.key.toLowerCase() === 'm') { event.preventDefault(); void voice.toggle() }
    }
    window.addEventListener('keydown', shortcut)
    return () => window.removeEventListener('keydown', shortcut)
  }, [voice])
  async function attach() {
    try {
      const files = await invoke('choose_text', { markdown: false })
      setAttachments(mergeAttachments(attachments, files, onError))
    } catch (error) { onError(error) }
  }
  const empty = !chat?.messages.length && streaming === undefined
  return <div className={'chat ' + (empty ? 'empty-chat' : '')}
    onDragOver={event => event.preventDefault()}
    onDrop={event => {
      event.preventDefault()
      const files = [...event.dataTransfer.files]
      if (files.some(file => file.type.startsWith('image/'))) onError('This model accepts text context. Choose a text file.')
      void Promise.all(files.filter(file => !file.type.startsWith('image/') && file.size <= 512 * 1024).slice(0, 8)
        .map(async file => ({ path: file.name, text: await file.text() }))).then(items => setAttachments(mergeAttachments(attachments, items.filter(item => !item.text.includes('\0')), onError))).catch(onError)
    }}>
    <div className="history" ref={history} onScroll={() => {
      const box = history.current
      if (box) follow.current = box.scrollHeight - box.scrollTop - box.clientHeight < 100
    }}>
      {empty ? <div className="session-heading">
        <Winter />
        <h1>What will we build?</h1>
        {project && <span><Icon name="folder" size={14} />{project.name}</span>}
      </div> : <div className="messages">
        <div className="thread-heading">
          <h1>{chat?.title || 'Chat'}</h1>
          {project && <span><Icon name="folder" size={14} />{project.name}</span>}
        </div>
        {chat?.messages.map((message, i) => <article className={'message ' + message.role} key={message.id}>
          <div className="message-head">{message.role === 'assistant' ? <><Logo size={21} /> snowman</> : 'You'}</div>
          {editing === i ? <><textarea value={edit} aria-label="Edit message" onChange={event => setEdit(event.target.value)} /><div className="actions"><button disabled={!edit.trim() || busy} onClick={() => { branch(i, edit); setEditing(null) }}>Fork and send</button><button onClick={() => setEditing(null)}>Cancel</button></div></> : <Markdown text={message.content} />}
          {!!message.attachments?.length && <div className="chips">{message.attachments.map(file => <span key={file.path}>{basename(file.path)}</span>)}</div>}
          {message.role === 'assistant' && project && proposals(message.content).map((proposal, index) => <Proposal key={index} project={project} proposal={proposal} onError={onError} activity={activity} />)}
          <div className="message-actions"><Copy text={message.content} onError={onError} />
            {message.role === 'user' && <><button className="icon" title="Edit on a new branch" aria-label="Edit on a new branch" disabled={busy} onClick={() => { setEditing(i); setEdit(message.content) }}><Icon name="edit" /></button>
              <button className="icon" title="Retry on a new branch" aria-label="Retry on a new branch" disabled={busy} onClick={() => retry(i)}><Icon name="reset" /></button></>}
          </div>
        </article>)}
        {streaming !== undefined && <article className="message assistant"><div className="message-head"><Logo size={21} /> snowman</div>{streaming ? <Markdown text={streaming} live /> : <Skeleton label="Thinking" />}</article>}
        <div ref={tail} />
      </div>}
    </div>
    <div className="compose-area">
      {!native && <div className="desktop-note">Desktop runtime required for chat and project files.</div>}
      <form className="composer" onSubmit={event => { event.preventDefault(); submit() }}>
        {!!attachments.length && <div className="chips">{attachments.map(item => <span key={item.path}>{basename(item.path)}<button type="button" className="icon" title="Remove attachment" aria-label={'Remove ' + basename(item.path)} onClick={() => setAttachments(attachments.filter(file => file.path !== item.path))}><Icon name="close" size={12} /></button></span>)}</div>}
        {slash.menu}
        <textarea aria-controls={slash.menu ? 'slash-list' : undefined} aria-activedescendant={slash.menu ? 'slash-' + slash.active : undefined} ref={textarea} aria-label="Message" placeholder="Describe a task or type / for commands…" rows={2} value={draft} onChange={event => setDraft(event.target.value)}
          onKeyDown={event => {
            if (slash.keydown(event)) return
            if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
              event.preventDefault()
              submit()
            }
          }} />
        {voice.partial && <div className="partial" role="status">{voice.partial}</div>}
        {voice.status !== 'idle' && <div className="partial" role="status">{voice.status === 'recording' ? 'Recording…' : voice.status === 'transcribing' ? 'Transcribing…' : 'Requesting microphone…'}</div>}
        <div className="composer-tools">
          <ModelPicker settings={settings} change={props.changeSettings} configure={props.accounts} />
          <button className="icon attach" type="button" title="Attach text files" aria-label="Attach text files" disabled={!native || busy} onClick={() => void attach()}><Icon name="clip" /></button>
          <button className={'icon ' + (voice.status === 'recording' ? 'recording' : '')} type="button" aria-label={voice.status === 'recording' ? 'Stop dictation' : 'Start dictation'} title={settings.voice === 'off' ? 'Enable dictation in Voice settings' : 'Toggle dictation'} disabled={settings.voice === 'off'} onClick={() => void voice.toggle()}><Icon name="mic" /></button>
          {busy ? <button className="send" type="button" aria-label="Stop" title="Stop" onClick={stop}><Icon name="stop" /></button> : <button className="send" type="submit" aria-label="Send message" title="Send message" disabled={!native || !draft.trim()}><Icon name="up" /></button>}
        </div>
      </form>
      {empty && <div className="suggestions">{examples.map((example, index) => <button key={example.label} type="button" onClick={() => { setDraft(example.draft); textarea.current?.focus() }}><Icon name={['branch', 'debug', 'review'][index]} size={16} /><span>{example.label}</span><Icon name="diagonal" size={13} /></button>)}</div>}
    </div>
  </div>
}
const basename = (path: string) => path.split(/[/\\]/).at(-1) || path
export function mergeAttachments(old: Attachment[], next: Attachment[], onError: (error: unknown) => void) {
  const distinct = [...new Map([...old, ...next].map(item => [item.path, item])).values()]
  if (distinct.length > 8) onError('A message can include up to eight text attachments.')
  return distinct.slice(0, 8)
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
