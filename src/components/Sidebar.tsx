import { useRef, useState } from 'react'
import { Icon } from './Icon'
import type { Chat, Project, Section } from '../lib/model'

const primary: { title: Section; label: string }[] = [
  { title: 'Chat', label: 'Chat' },
  { title: 'Projects', label: 'Projects' },
  { title: 'Documents', label: 'Docs' },
]
const tools: Section[] = ['System prompts', 'Skills', 'Extensions', 'Settings']

export function WorkspaceNavigation({ section, navigate }: {
  section: Section; navigate: (section: Section) => void;
}) {
  const menu = useRef<HTMLDetailsElement>(null)
  const summary = useRef<HTMLElement>(null)
  function choose(section: Section) {
    if (menu.current) menu.current.open = false
    summary.current?.focus()
    navigate(section)
  }

  return <nav className="workspace-nav" aria-label="Workspace navigation">
    {primary.map(({ title, label }) => (
      <button className="workspace-tab" key={title} aria-label={title}
        aria-current={section === title ? 'page' : undefined} onClick={() => navigate(title)}>
        {label}
      </button>
    ))}
    <details className="workspace-tools" ref={menu}
      onBlur={event => {
        if (!event.currentTarget.contains(event.relatedTarget)) event.currentTarget.open = false
      }}
      onKeyDown={event => {
        if (event.key === 'Escape' && event.currentTarget.open) {
          event.currentTarget.open = false
          summary.current?.focus()
        }
      }}>
      <summary ref={summary} className={'workspace-tab' + (tools.includes(section) ? ' current' : '')}>
        Tools<Icon name="down" size={13} />
      </summary>
      <div className="tools-menu">
        {tools.map(title => (
          <button key={title} className="nav" aria-current={section === title ? 'page' : undefined}
            onClick={() => choose(title)}>{title}</button>
        ))}
      </div>
    </details>
  </nav>
}

export function Sidebar({ section, chats, projects, active, search, select, manage, resize, width }: {
  section: Section; chats: Chat[]; projects: Project[]; active?: string;
  search: () => void; select: (chat: Chat) => void;
  manage: (chat: Chat) => void; resize: (width: number) => void; width: number;
}) {
  const [archived, setArchived] = useState(false)
  const visible = chats.filter(chat => !!chat.archived === archived)
    .sort((a, b) => Number(!!b.pinned) - Number(!!a.pinned) || b.updated - a.updated)
  const groups = [...new Set(visible.map(chat => chat.project))]
  return <aside className="sidebar" id="conversation-history" style={{ width }} aria-label="Conversation history">
    <header className="history-header">
      <h2>Conversations</h2>
      <button className="icon" title="Search conversations (Ctrl+F)" aria-label="Search conversations" onClick={search}><Icon name="search" /></button>
    </header>
    <div className="history-tabs" role="group" aria-label="Conversation filters">
      <button aria-pressed={!archived} onClick={() => setArchived(false)}>Recent</button>
      <button aria-pressed={archived} onClick={() => setArchived(true)}>Archived</button>
    </div>
    <div className="recent">
      {groups.map(group => <div key={group || 'unassigned'}>
        {group && <div className="group-label">{projects.find(project => project.id === group)?.name || 'Removed project'}</div>}
        {visible.filter(chat => chat.project === group).map(chat => <div key={chat.id} className={'recent-item ' + (active === chat.id && section === 'Chat' ? 'selected' : '')}>
          <button className="nav" onClick={() => select(chat)} title={chat.title}><Icon name={chat.pinned ? 'pin' : 'chat'} size={15} /><span>{chat.title}</span></button>
          <button className="icon recent-action" title="Conversation options" aria-label={'Options for ' + chat.title} onClick={() => manage(chat)}><Icon name="more" size={15} /></button>
        </div>)}
      </div>)}
      {!visible.length && <p className="sidebar-empty">{archived ? 'No archived conversations' : 'No conversations yet'}</p>}
    </div>
    <div className="resize" role="separator" aria-label="Sidebar width" aria-orientation="vertical" aria-valuenow={width} aria-valuemin={190} aria-valuemax={360} tabIndex={0}
      onKeyDown={event => { if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') { event.preventDefault(); resize(width + (event.key === 'ArrowRight' ? 10 : -10)) } }}
      onPointerDown={event => {
        const start = event.clientX
        const divider = event.currentTarget
        divider.setPointerCapture(event.pointerId)
        const move = (next: PointerEvent) => { divider.parentElement!.style.width = Math.min(360, Math.max(190, width + next.clientX - start)) + 'px' }
        const release = (next: PointerEvent) => {
          divider.removeEventListener('pointermove', move)
          divider.removeEventListener('pointerup', release)
          divider.removeEventListener('pointercancel', release)
          if (next.type === 'pointerup') resize(width + next.clientX - start)
          else divider.parentElement!.style.width = width + 'px'
        }
        divider.addEventListener('pointermove', move)
        divider.addEventListener('pointerup', release)
        divider.addEventListener('pointercancel', release)
      }} />
  </aside>
}
