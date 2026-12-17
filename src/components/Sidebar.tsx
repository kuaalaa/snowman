import { useState } from 'react'
import { Icon } from './Icon'
import type { Chat, Project, Section } from '../lib/model'

const destinations: [Section, string][] = [
  ['Projects', 'folder'], ['Documents', 'file'],
  ['System prompts', 'prompt'], ['Skills', 'skill'], ['Extensions', 'extension'],
]

export function Sidebar({ section, chats, projects, active, search, select, manage, resize, width, navigate, newChat }: {
  section: Section; chats: Chat[]; projects: Project[]; active?: string;
  navigate: (section: Section) => void; newChat: () => void; search: () => void; select: (chat: Chat) => void;
  manage: (chat: Chat) => void; resize: (width: number) => void; width: number;
}) {
  const [archived, setArchived] = useState(false)
  const visible = chats.filter(chat => !!chat.archived === archived)
    .sort((a, b) => Number(!!b.pinned) - Number(!!a.pinned) || b.updated - a.updated)
  const groups = [...new Set(visible.map(chat => chat.project))]
  return <aside className="sidebar" id="conversation-history" style={{ width }} aria-label="Conversation history">
    <button className="nav create-chat" aria-current={section === 'Chat' && !active ? 'page' : undefined} onClick={newChat}><Icon name="compose" />New chat<kbd>Ctrl N</kbd></button>
    <nav className="destinations" aria-label="Workspace navigation">
      {destinations.map(([title, icon]) => <button className="nav" key={title}
        aria-current={section === title ? 'page' : undefined} onClick={() => navigate(title)}>
        <Icon name={icon} />{title}
      </button>)}
    </nav>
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
    <button className="nav preferences" aria-current={section === 'Settings' ? 'page' : undefined}
      onClick={() => navigate('Settings')}><Icon name="settings" />Settings</button>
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
