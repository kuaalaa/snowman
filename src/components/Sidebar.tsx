import { useState } from 'react'
import { Icon, Logo } from './Icon'
import type { Chat, Project, Section } from '../lib/model'

const links: { title: Section; icon: string }[] = [
  { title: 'Projects', icon: 'folder' }, { title: 'Documents', icon: 'file' },
  { title: 'System prompts', icon: 'prompt' }, { title: 'Skills', icon: 'skill' }, { title: 'Extensions', icon: 'extension' },
]
export function Sidebar({ section, chats, projects, active, navigate, newChat, search, select, manage, resize, toggle, width }: {
  section: Section; chats: Chat[]; projects: Project[]; active?: string;
  navigate: (title: Section) => void; newChat: () => void; search: () => void; select: (chat: Chat) => void;
  manage: (chat: Chat) => void; resize: (width: number) => void; toggle: () => void; width: number;
}) {
  const [archived, setArchived] = useState(false)
  const visible = chats.filter(chat => !!chat.archived === archived)
    .sort((a, b) => Number(!!b.pinned) - Number(!!a.pinned) || b.updated - a.updated)
  const groups = [...new Set(visible.map(chat => chat.project))]
  return <aside className="sidebar" style={{ width }} aria-label="Workspace sidebar">
    <div className="brand-row"><div className="brand"><Logo size={26} /><span>snowman</span></div><button className="icon" title="Collapse sidebar" aria-label="Collapse sidebar" onClick={toggle}><Icon name="panel" /></button></div>
    <div className="side-main">
      <button className="new-chat" onClick={newChat}><Icon name="plus" />New chat<kbd>Ctrl N</kbd></button>
      <button className="nav" onClick={search}><Icon name="search" />Search chats<kbd>Ctrl F</kbd></button>
      <div className="nav-label">Workspace</div>
      {links.map(link => <button key={link.title} className={'nav ' + (section === link.title ? 'selected' : '')} onClick={() => navigate(link.title)}><Icon name={link.icon} />{link.title}</button>)}
      <div className="nav-label recent-label"><span>{archived ? 'Archived' : 'Recent'}</span><button className="plain" title={archived ? 'Show recent chats' : 'Show archived chats'} onClick={() => setArchived(!archived)}>{archived ? 'Recent' : 'Archive'}</button></div>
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
    <div className="side-footer"><button className={'nav ' + (section === 'Settings' ? 'selected' : '')} onClick={() => navigate('Settings')}><Icon name="settings" />Settings</button></div>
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
