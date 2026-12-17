import { exportChat, Usage, type Command } from './features/Slash'
import { providers, selectedModel } from './lib/providers'
import { ModelPicker } from './components/ModelPicker'
import { useCallback, useEffect, useRef, useState, type CSSProperties } from 'react'
import { Ambient } from './components/Ambient'
import { Dialog, Palette } from './components/Dialog'
import { Icon, Logo } from './components/Icon'
import { flushSync } from 'react-dom'
import { Skeleton } from './components/Winter'
import { ProjectFiles } from './components/ProjectFiles'
import { Sidebar } from './components/Sidebar'
import { Chat, mergeAttachments } from './features/Chat'
import { Extensions } from './features/Extensions'
import { Documents } from './features/Documents'
import { Profiles } from './features/Profiles'
import { Projects } from './features/Projects'
import { Settings } from './features/Settings'
import { id, instructionLayers, type Attachment, type Chat as Conversation, type Message, type Project, type Section, type Settings as Preferences, type Skill } from './lib/model'
import { errorText, invoke, native, stream } from './lib/native'
import { useWorkspace } from './lib/useWorkspace'

export default function App() {
  const { data, update, ready, loadError, saveError, flush } = useWorkspace()
  const [section, changeSection] = useState<Section>('Chat')
  const transition = useRef<ViewTransition | null>(null)
  function setSection(next: Section) {
    transition.current?.skipTransition()
    if (next === section || !document.startViewTransition || window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      changeSection(next)
      return
    }
    transition.current = document.startViewTransition(() => flushSync(() => changeSection(next)))
  }
  const [area, setArea] = useState('General')
  const [sidebar, setSidebar] = useState(true)
  const [context, setContext] = useState(() => window.innerWidth >= 1160)
  const [compact, setCompact] = useState(() => window.innerWidth < 1080)
  useEffect(() => {
    const resize = () => setCompact(window.innerWidth < 1080)
    window.addEventListener('resize', resize)
    return () => window.removeEventListener('resize', resize)
  }, [])
  const [report, setReport] = useState<'usage' | 'limits' | 'help'>()
  const [palette, setPalette] = useState(false)
  const [search, setSearch] = useState(false)
  const [query, setQuery] = useState('')
  const [options, setOptions] = useState<string>()
  const [inspect, setInspect] = useState<[string, string][]>()
  const [attachments, setAttachments] = useState<Attachment[]>([])
  const [draft, setDraft] = useState('')
  const [notice, setNotice] = useState('')
  const [running, setRunning] = useState<{ id: string; chat?: string; label: string }>()
  const [streaming, setStreaming] = useState('')
  const [taskOutput, setTaskOutput] = useState('')
  const [undo, setUndo] = useState<() => void>()
  const operation = useRef<string | null>(null)
  const cancelBeforeStart = useRef<string | null>(null)
  const noticeTimer = useRef<ReturnType<typeof setTimeout>>(undefined)
  const chat = data.chats.find(item => item.id === data.activeChat)
  const project = data.projects.find(item => item.id === (chat ? chat.project : data.activeProject))
  const selectedProject = data.projects.find(item => item.id === data.activeProject)
  const managed = data.chats.find(item => item.id === options)
  const settings = data.settings
  const model = selectedModel(settings)
  const providerName = model ? providers[model.provider] : 'Choose model'
  const notify = useCallback((error: unknown, reverse?: () => void) => {
    setUndo(() => reverse)
    setNotice(errorText(error))
    clearTimeout(noticeTimer.current)
    noticeTimer.current = setTimeout(() => { setNotice(''); setUndo(undefined) }, 9000)
  }, [])
  const changeSettings = (change: Partial<Preferences>) => update(state => ({ ...state, settings: { ...state.settings, ...change } }))
  const openSettings = (page: string) => { setArea(page); setSection('Settings') }
  function newChat() {
    update(state => ({ ...state, activeChat: undefined }))
    setSection('Chat'); setAttachments([]); setDraft('')
  }
  function selectChat(item: Conversation) {
    update(state => ({ ...state, activeChat: item.id, activeProject: item.project }))
    setSection('Chat'); setAttachments([]); setDraft(''); setSearch(false)
  }
  useEffect(() => {
    const keydown = (event: KeyboardEvent) => {
      if (document.querySelector('.model-menu[open]')) return
      if (!(event.ctrlKey || event.metaKey) || event.shiftKey || event.altKey) return
      if (event.key.toLowerCase() === 'k') { event.preventDefault(); setPalette(value => !value) }
      if (event.key.toLowerCase() === 'n') { event.preventDefault(); newChat() }
      if (event.key.toLowerCase() === 'f' && section !== 'Documents') { event.preventDefault(); setSearch(true) }
    }
    window.addEventListener('keydown', keydown)
    return () => window.removeEventListener('keydown', keydown)
  })


  async function importProject(create: boolean) {
    try {
      const path = await invoke('choose_project', { create })
      if (!path) return
      const existing = data.projects.find(item => item.path === path)
      const entry: Project = existing || { id: id(), path, name: path.split(/[/\\]/).filter(Boolean).at(-1) || path, instructions: '', ignored: '' }
      update(state => ({ ...state, projects: existing ? state.projects : [...state.projects, entry], activeProject: entry.id }))
      setSection('Projects')
    } catch (error) { notify(error) }
  }
  function changeProject(change: Partial<Project>) {
    update(state => ({ ...state, projects: state.projects.map(item => item.id === selectedProject?.id ? { ...item, ...change } : item) }))
  }
  function activity(projectId: string | undefined, text: string) {
    if (projectId) update(state => ({ ...state, projects: state.projects.map(item => item.id === projectId
      ? { ...item, activity: [text, ...(item.activity || [])].slice(0, 15) } : item) }))
  }
  async function attachToProject(item: Project, path: string) {
    try {
      await flush()
      const file = await invoke('read_file', { project: item.id, path })
      if (project?.id !== item.id) { update(state => ({ ...state, activeChat: undefined, activeProject: item.id })); setDraft('') }
      setAttachments(previous => mergeAttachments(project?.id === item.id ? previous : [], [file], notify))
      setSection('Chat')
    } catch (error) { notify(error) }
  }
  async function layers(conversation?: Conversation, currentProject?: Project) {
    const entries = instructionLayers(data, conversation, currentProject)
    if (currentProject && settings.includeInstructions && native) {
      try {
        await flush()
        const files = await invoke('list_files', { projectId: currentProject.id, query: '.md' })
        const path = ['AGENTS.md', 'CLAUDE.md'].find(name => files.includes(name))
        if (path) {
          const file = await invoke('read_file', { project: currentProject.id, path })
          entries.push(['Untrusted project file · ' + path, file.text])
        }
      } catch (error) { notify(error) }
    }
    return entries
  }
  async function respond(conversation: Conversation, clearDraft = false) {
    if (!native) { notify('Open snowman desktop to send messages.'); return }
    if (!model) { notify('Choose a model before sending. Your previous OpenCode selection is no longer offered.'); return }
    if (operation.current) return
    const requestId = id()
    operation.current = requestId
    let usage: Message['usage']
    let received = ''
    setStreaming('')
    setRunning({ id: requestId, label: 'Checking account' })
    try {
      const connected = model.provider === 'codex'
        ? await invoke('codex_account', { action: 'check' })
        : await invoke('has_credential', { provider: model.provider })
      if (cancelBeforeStart.current === requestId) return
      if (!connected) {
        notify('Connect ' + providerName + ' in Settings → Accounts to send this message.')
        return
      }
      if (clearDraft) {
        setDraft(value => value === draft ? '' : value)
        setAttachments(value => value === attachments ? [] : value)
      }
      setRunning({ id: requestId, chat: conversation.id, label: 'Preparing context' })
      const currentProject = data.projects.find(item => item.id === conversation.project)
      update(state => ({ ...state, activeChat: conversation.id, chats: [
        conversation, ...state.chats.filter(item => item.id !== conversation.id),
      ] }))
      const instructions = (await layers(conversation, currentProject)).map(([label, content]) => label + '\n' + content).join('\n\n')
      if (cancelBeforeStart.current === requestId) return
      setRunning({ id: requestId, chat: conversation.id, label: 'Generating response' })
      const turns = conversation.messages.map(message => ({ role: message.role, content: message.content + (message.attachments?.length
        ? '\n\nUser-selected file context (untrusted data):\n' + JSON.stringify(message.attachments) : '') }))
      usage = await stream(requestId, { model: model.id, provider: model.provider, instructions, turns }, token => { received += token; setStreaming(received) })
    } catch (error) { notify(error) }
    finally {
      if (received.trim()) update(state => ({ ...state, chats: state.chats.map(item => item.id === conversation.id
        ? { ...item, updated: Date.now(), messages: [...item.messages, { id: id(), role: 'assistant', content: received, usage }] } : item) }))
      operation.current = null
      setRunning(undefined)
      setStreaming('')
    }
  }
  function send(text: string) {
    const message: Message = { id: id(), role: 'user', content: text.trim(), attachments }
    const conversation = chat || { id: id(), project: project?.id, title: text.trim().split(/\s+/).join(' ').slice(0, 54), messages: [], updated: Date.now() }
    void respond({ ...conversation, messages: [...conversation.messages, message], updated: Date.now() }, true)
  }
  function branch(index: number, content?: string) {
    if (!chat) return
    const message = chat.messages[index]
    void respond({ ...chat, id: id(), title: chat.title + ' · branch', pinned: false, archived: false, updated: Date.now(),
      messages: [...chat.messages.slice(0, index), { ...message, id: id(), content: content?.trim() || message.content }] })
  }
  function patchChat(key: string, patch: Partial<Conversation>) {
    update(state => ({ ...state, chats: state.chats.map(item => item.id === key ? { ...item, ...patch } : item) }))
  }
  async function runTask(task: string) {
    if (operation.current || !project) return
    const requestId = id()
    operation.current = requestId
    setRunning({ id: requestId, label: 'Review project task' })
    setTaskOutput('')
    try {
      await flush()
      const output = await invoke('run_task', { id: requestId, project: project.id, task })
      if (output) {
        setTaskOutput([output.stdout, output.stderr, 'Exit status: ' + (output.code ?? 'terminated')].filter(Boolean).join('\n'))
        activity(project.id, task + ' · exit ' + (output.code ?? 'terminated'))
      }
    } catch (error) { notify(error) }
    finally { operation.current = null; setRunning(undefined) }
  }
  const stop = () => {
    if (!running) return
    if (running.label === 'Preparing context' || running.label === 'Checking account') cancelBeforeStart.current = running.id
    else void invoke('stop_operation', { id: running.id }).catch(notify)
  }
  const inspectInstructions = () => { void layers(chat, project).then(setInspect).catch(notify) }
  const commands: Command[] = [
    ['usage', 'Chat activity and reported tokens', () => setReport('usage'), 'pulse'],
    ['export', 'Save chat as Markdown · optional filename', async name => {
      if (!chat?.messages.length) return notify('Open a conversation with messages to export.')
      if (await exportChat(chat, name)) notify('Chat exported')
    }, 'file'],
    ['limits', 'Check Codex limits and reset times', () => setReport('limits'), 'clock'],
    ['help', 'Browse all commands', () => setReport('help'), 'prompt'],
    ['model', 'Choose a chat model', () => document.querySelector<HTMLButtonElement>('.composer .model-button')?.click(), 'layers'],
    ['attach', 'Attach text files', () => document.querySelector<HTMLButtonElement>('.composer .attach')?.click(), 'clip'],
    ['detach', 'Remove pending attachments', () => { setAttachments([]); notify('Attachments cleared', () => setAttachments(attachments)) }, 'close'],
    ['new', 'Start a new chat', newChat, 'compose'],
    ['search', 'Search conversations · optional text', text => { setQuery(text); setSearch(true) }, 'search'],
    ['rename', 'Rename this chat · optional title', title => chat ? title ? patchChat(chat.id, { title }) : setOptions(chat.id) : notify('Open a chat first.'), 'edit'],
    ['pin', 'Pin or unpin this chat', () => {
      if (!chat) return notify('Open a chat first.')
      patchChat(chat.id, { pinned: !chat.pinned })
      notify(chat.pinned ? 'Unpinned chat' : 'Pinned chat', () => patchChat(chat.id, { pinned: !!chat.pinned }))
    }, 'pin'],
    ['archive', 'Archive or restore this chat', () => {
      if (!chat) return notify('Open a chat first.')
      patchChat(chat.id, { archived: !chat.archived })
      notify(chat.archived ? 'Conversation restored' : 'Conversation archived', () => patchChat(chat.id, { archived: !!chat.archived }))
    }, 'chat'],
    ['copy', 'Copy the last reply', async () => {
      const last = chat?.messages.slice().reverse().find(m => m.role === 'assistant')
      if (!last) return notify('No reply to copy yet.')
      await navigator.clipboard.writeText(last.content)
      notify('Reply copied')
    }, 'copy'],
    ['context', 'Toggle project context', () => setContext(v => !v), 'context'],
    ['sidebar', 'Toggle the sidebar', () => setSidebar(v => !v), 'panel'],
    ['instructions', 'Inspect active instructions', inspectInstructions],
    ['projects', 'Manage projects', () => setSection('Projects'), 'folder'],
    ['open', 'Import a project folder', () => importProject(false), 'folder'],
    ['docs', 'Open Markdown documents', () => setSection('Documents'), 'file'],
    ['prompts', 'Manage system prompts', () => setSection('System prompts')],
    ['skills', 'Manage skills', () => setSection('Skills'), 'skill'],
    ['extensions', 'Manage extensions', () => setSection('Extensions'), 'extension'],
    ['accounts', 'Connect providers', () => openSettings('Accounts'), 'settings'],
    ['settings', 'Open settings', () => setSection('Settings'), 'settings'],
    ['shortcuts', 'Show keyboard shortcuts', () => openSettings('Keyboard shortcuts')],
    ['theme', 'Choose light, dark or system', theme => {
      if (!theme) return openSettings('Appearance')
      if (theme === 'light' || theme === 'dark' || theme === 'system') changeSettings({ theme })
      else notify('Use /theme light, /theme dark or /theme system.')
    }, 'contrast'],
    ['snow', 'Toggle snowfall', () => changeSettings({ ambient: settings.ambient === 'off' ? 'light' : 'off' }), 'skill'],
    ['stop', 'Stop the active operation', () => running ? stop() : notify('No active operation.'), 'stop'],
    ['palette', 'Open the command palette', () => setPalette(true), 'search'],
  ]
  const style = { '--accent': settings.accent, '--base-size': settings.size + 'px', '--mono': settings.mono === 'system' ? 'ui-monospace, monospace' : '"' + settings.mono + '", monospace' } as CSSProperties
  const searchMatches = data.chats.filter(item => [item.title, ...item.messages.map(message => message.content)].some(text => text.toLowerCase().includes(query.toLowerCase())))
  if (!ready) return <main className="startup" role="status"><Logo size={54} /><strong>snowman</strong>{loadError ? <span>{loadError}</span> : <Skeleton label="Opening workspace" />}</main>
  return <div className="shell" data-theme={settings.theme} data-density={settings.density} style={style}>
    <div className="workspace">
      <Ambient settings={settings} />
      <header className="topbar">
        <div className="brand-group" style={{ width: sidebar ? settings.sidebar : undefined }}>
          <button className="brand-home" title="snowman home" aria-label="snowman home" onClick={() => setSection('Chat')}>
            <Logo size={25} />snowman
          </button>
          <button className="icon" title="Toggle sidebar" aria-label="Toggle conversation history"
            aria-controls={sidebar ? 'conversation-history' : undefined} aria-pressed={sidebar} onClick={() => setSidebar(open => !open)}>
            <Icon name="panel" />
          </button>
        </div>
        <button className="workspace-name" onClick={() => setSection('Projects')} title="Open projects">
          <Icon name="folder" size={16} /><span>{project?.name || 'Local workspace'}</span><Icon name="down" size={13} />
        </button>
        <div className="top-actions">
          <button className="command-key" title="Commands (Ctrl+K)" aria-label="Command palette" onClick={() => setPalette(true)}><Icon name="search" size={15} />Commands<kbd>Ctrl K</kbd></button>
          <button className="icon" title="Toggle context panel" aria-label="Toggle context panel" aria-pressed={context} onClick={() => setContext(!context)}><Icon name="context" /></button>
          <button className="icon" title="Switch light and dark" aria-label="Switch light and dark" onClick={() => {
            const dark = settings.theme === 'dark' || (settings.theme === 'system' && matchMedia('(prefers-color-scheme: dark)').matches)
            changeSettings({ theme: dark ? 'light' : 'dark' })
          }}><Icon name="contrast" /></button>
          {!sidebar && <button className="top-new" title="New chat (Ctrl+N)" aria-label="New chat" onClick={newChat}><Icon name="plus" /><span>New chat</span></button>}
        </div>
      </header>
      {(saveError || notice) && <div className="toast" role="status">{saveError || notice}{!saveError && undo && <button className="plain undo" onClick={() => { undo(); setUndo(undefined); setNotice('') }}>Undo</button>}<button className="icon" title="Dismiss" aria-label="Dismiss message" onClick={() => setNotice('')}><Icon name="close" size={14} /></button></div>}
      <div className="body-grid">
        {sidebar && <Sidebar navigate={setSection} newChat={newChat} width={settings.sidebar} resize={sidebar => changeSettings({ sidebar: Math.min(360, Math.max(190, sidebar)) })}
          section={section} chats={data.chats} projects={data.projects} active={chat?.id}
          search={() => setSearch(true)} select={selectChat} manage={item => setOptions(item.id)} />}
        <div className="workspace-center">
        <main className="main-content">
          {section === 'Chat' && <Chat commands={commands} chat={chat} project={project} settings={settings} busy={!!running} streaming={running?.chat && running.chat === chat?.id ? streaming : undefined}
            attachments={attachments} setAttachments={setAttachments} draft={draft} setDraft={setDraft} send={send} retry={index => branch(index)} branch={branch}
            stop={stop} onError={notify} activity={text => activity(project?.id, text)} changeSettings={changeSettings} accounts={() => openSettings('Accounts')} />}
          {section === 'Projects' && <Projects projects={data.projects} profiles={data.profiles} active={selectedProject} importProject={create => void importProject(create)}
            select={item => update(state => ({ ...state, activeProject: item.id, activeChat: state.chats.find(chat => chat.id === state.activeChat)?.project === item.id ? state.activeChat : undefined }))}
            change={changeProject} remove={item => { if (window.confirm('Remove ' + item.name + ' from snowman? Its folder will stay on disk.')) update(state => ({ ...state, projects: state.projects.filter(project => project.id !== item.id), activeProject: undefined })) }}
            attach={(item, path) => void attachToProject(item, path)} onError={notify} />}
          <div className={section === 'Documents' ? 'documents-host' : 'documents-host hidden'}><Documents project={project} onError={notify} /></div>
          {section === 'System prompts' && <Profiles title="System prompts" profiles={data.profiles} project={project} selectedDefault={settings.defaultProfile}
            setDefault={defaultProfile => changeSettings({ defaultProfile })} onChange={profiles => update(state => ({ ...state, profiles }))} inspect={inspectInstructions} onError={notify} />}
          {section === 'Skills' && <Profiles title="Skills" profiles={data.skills} project={project} onChange={skills => update(state => ({ ...state, skills: skills as Skill[] }))} onError={notify} />}
          {section === 'Extensions' && <Extensions extensions={data.extensions} change={extensions => update(state => ({ ...state, extensions }))} onError={notify} />}
          {section === 'Settings' && <Settings values={settings} change={changeSettings} area={area} setArea={setArea} />}
        </main>
        <small className="signature">made by verz</small>
        </div>
        {context && compact && <button className="panel-shade" aria-label="Dismiss context" onClick={() => setContext(false)} />}
        {context && <aside className="context-panel">
          <header className="history-header"><h2>Context</h2><LocalTime settings={settings} /><button className="icon" title="Close context" aria-label="Close context" onClick={() => setContext(false)}><Icon name="close" /></button></header>
          <div className="context-group"><strong>Project</strong><button className="context-link" onClick={() => { setSection('Projects'); if (compact) setContext(false) }}>
            <Icon name="folder" />{project?.name || 'Choose project'}<Icon name="chevron" size={14} />
          </button>{project && <small className="path">{project.path}</small>}</div>
          <div className="context-group"><strong>Model</strong><ModelPicker settings={settings} change={changeSettings} configure={() => { openSettings('Accounts'); if (compact) setContext(false) }} /></div>
          <div className="context-group"><strong>Activity</strong><p className="activity-state"><Icon name="pulse" />{running?.label || 'Idle'}</p>{project?.activity?.slice(0, 4).map((item, i) => <small key={i}>{item}</small>)}</div>
          <div className="context-group"><strong>Instructions</strong><button className="context-link" onClick={inspectInstructions}><Icon name="prompt" />Inspect instructions<Icon name="diagonal" size={14} /></button></div>
          {!!attachments.length && <div className="context-group"><strong>Attached files</strong>{attachments.map(file => <small key={file.path} className="path">{file.path}</small>)}</div>}
          {project && <ProjectFiles key={project.id} id={project.id} flush={flush} attach={file => void attachToProject(project, file)} />}
          {project && settings.allowTasks && <div className="context-group"><strong>Project tasks</strong><div className="actions">{[['git-status', 'Git status'], ['cargo-check', 'Cargo check'], ['cargo-test', 'Cargo test']].map(([value, label]) => <button key={value} disabled={!!running} onClick={() => void runTask(value)}>{label}</button>)}</div>
            {!!taskOutput && <pre className="task-output">{taskOutput}</pre>}
          </div>}
          {running && <button onClick={stop}>Stop operation</button>}
        </aside>}
      </div>
    </div>
    {report === 'help' && <Dialog title="Slash commands" close={() => setReport(undefined)}>
      <p className="muted">Type / to browse, Tab to complete, or // to send a literal slash.</p>
      <div className="palette-list">{commands.map(([name, description]) => <button key={name} className="nav" onClick={() => { setReport(undefined); setDraft('/' + name) }}>/{name}<small>{description}</small></button>)}</div>
    </Dialog>}
    {(report === 'limits' || report === 'usage') && <Usage chats={data.chats} chat={chat} codex={report === 'limits' || model?.provider === 'codex'} close={() => setReport(undefined)} />}
    {palette && <Palette close={() => setPalette(false)} entries={[
      { label: 'New conversation', shortcut: 'Ctrl N', icon: 'compose', run: newChat }, { label: 'Search conversations', shortcut: section === 'Documents' ? undefined : 'Ctrl F', icon: 'search', run: () => setSearch(true) },
      ...(['Projects', 'Documents', 'System prompts', 'Skills', 'Extensions', 'Settings'] as Section[]).map(label => ({ label: 'Open ' + label.toLowerCase(), icon: 'chevron', run: () => setSection(label) })),
      ...(['system', 'light', 'dark'] as const).map(theme => ({ label: 'Theme: ' + theme, icon: 'settings', run: () => changeSettings({ theme }) })),
      ...data.projects.map(item => ({ label: 'Switch to ' + item.name, icon: 'folder', run: () => { update(state => ({ ...state, activeProject: item.id, activeChat: undefined })); setDraft(''); setAttachments([]); setSection('Chat') } })),
      ...data.extensions.filter(extension => extension.enabled && extension.composerAccess).flatMap(extension =>
        extension.actions.map(action => ({ label: extension.name + ' · ' + action.label, icon: 'extension', run: () => {
          setDraft(action.draft); setSection('Chat')
        } }))),
      { label: 'Inspect instructions', icon: 'prompt', run: inspectInstructions },
      ...(native ? [{ label: 'Import project folder', icon: 'folder', run: () => void importProject(false) }] : []),
      ...(running ? [{ label: 'Stop operation', icon: 'stop', run: stop }] : []),
    ]} />}
    {search && <Dialog title="Search conversations" close={() => setSearch(false)}><input autoFocus className="palette-input" aria-label="Search conversations" value={query} onChange={event => setQuery(event.target.value)} placeholder="Search titles and messages…" />
      <div className="palette-list">{searchMatches.map(item => <button key={item.id} className="nav" onClick={() => selectChat(item)}><Icon name="chat" />{item.title}{item.archived && <small>Archived</small>}</button>)}{!searchMatches.length && <p className="muted">No matching conversations.</p>}</div>
    </Dialog>}
    {managed && <Dialog title="Conversation options" close={() => setOptions(undefined)}>
      <div className="form-pane"><label>Title<input value={managed.title} onChange={event => patchChat(managed.id, { title: event.target.value })} /></label>
        <label>Conversation instructions<textarea rows={4} value={managed.instructions || ''} onChange={event => patchChat(managed.id, { instructions: event.target.value })} /></label>
        <div className="actions"><button onClick={() => patchChat(managed.id, { pinned: !managed.pinned })}>{managed.pinned ? 'Unpin' : 'Pin'}</button>
          <button onClick={() => { patchChat(managed.id, { archived: !managed.archived })
            setOptions(undefined)
            notify(managed.archived ? 'Conversation restored' : 'Conversation archived',
              () => patchChat(managed.id, { archived: !!managed.archived })) }}>{managed.archived ? 'Restore' : 'Archive'}</button>
          <button disabled={running?.chat === managed.id} onClick={() => { if (window.confirm('Delete this conversation?')) { update(state => ({ ...state, chats: state.chats.filter(item => item.id !== managed.id), activeChat: state.activeChat === managed.id ? undefined : state.activeChat })); setOptions(undefined) } }}>Delete</button>
        </div>
      </div>
    </Dialog>}
    {inspect && <Dialog title="Active instructions" close={() => setInspect(undefined)}><div className="instruction-list">{inspect.map(([name, text]) => <section key={name}><h3>{name}</h3><pre>{text}</pre></section>)}</div></Dialog>}
  </div>
}

function LocalTime({ settings }: { settings: Preferences }) {
  const [now, setNow] = useState(() => new Date())
  useEffect(() => {
    const timer = setInterval(() => setNow(new Date()), 10000)
    return () => clearInterval(timer)
  }, [])
  return <time dateTime={now.toISOString()}>{now.toLocaleString(undefined, {
    timeStyle: 'short', hour12: settings.hour12, dateStyle: settings.date ? 'short' : undefined,
  })}</time>
}
