import { useState } from 'react'
import { Icon, Logo } from './Icon'
import type { Chat, Project, Section } from '../lib/model'

const links: { title: Section; icon: string }[] = [
  { title: 'Projects', icon: 'folder' }, { title: 'Documents', icon: 'file' },
  { title: 'System prompts', icon: 'prompt' }, { title: 'Skills', icon: 'skill' }, { title: 'Extensions', icon: 'extension' },
]
export function NavigationRail({ section, navigate, newChat, historyOpen, toggleHistory }: {
  section: Section; navigate: (section: Section) => void; newChat: () => void;
  historyOpen: boolean; toggleHistory: () => void;
}) {
  return <nav className="rail" aria-label="Workspace navigation">
    <button className="rail-home" title="snowman home" aria-label="snowman home" onClick={() => navigate('Chat')}><Logo size={34} /></button>
    <button className="rail-new" title="New chat (Ctrl+N)" aria-label="New chat" onClick={newChat}><Icon name="plus" size={21} /></button>
    <div className="rail-links">
      {[{ title: 'Chat' as const, icon: 'chat' }, ...links].map(link => (
        <button key={link.title} className="rail-button" title={link.title} aria-label={link.title}
          aria-current={section === link.title ? 'page' : undefined} onClick={() => navigate(link.title)}>
          <Icon name={link.icon} size={19} />
        </button>
      ))}
    </div>
    <div className="rail-footer">
      <button className="rail-button" title="Toggle conversation history" aria-label="Toggle conversation history"
        aria-controls={historyOpen ? 'conversation-history' : undefined} aria-pressed={historyOpen} onClick={toggleHistory}><Icon name="panel" size={19} /></button>
      <button className="rail-button" title="Settings" aria-label="Settings" aria-current={section === 'Settings' ? 'page' : undefined}
        onClick={() => navigate('Settings')}><Icon name="settings" size={19} /></button>
    </div>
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
