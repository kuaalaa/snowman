import { useState } from 'react'
import { Icon } from '../components/Icon'
import type { Profile, Project } from '../lib/model'
import { invoke, native } from '../lib/native'

export function Projects({ projects, profiles, active, select, importProject, change, remove, attach, onError }: {
  projects: Project[]; profiles: Profile[]; active?: Project; select: (project: Project) => void;
  importProject: (create: boolean) => void; change: (patch: Partial<Project>) => void;
  remove: (project: Project) => void; attach: (project: Project, path: string) => void; onError: (error: unknown) => void;
}) {
  return <section className="page">
    <header className="page-title"><h1>Projects</h1><div className="actions"><button disabled={!native} onClick={() => importProject(true)}>New folder</button><button className="primary" disabled={!native} onClick={() => importProject(false)}>Import folder</button></div></header>
    {!!projects.length ? <div className="split-list">
      <aside>{[...projects].sort((a, b) => Number(!!b.pinned) - Number(!!a.pinned)).map(project => <button className={'nav ' + (active?.id === project.id ? 'selected' : '')} onClick={() => select(project)} key={project.id}><Icon name={project.pinned ? 'pin' : 'folder'} />{project.name}</button>)}</aside>
      {active && <ProjectDetails key={active.id} project={active} profiles={profiles} change={change} remove={remove} attach={attach} onError={onError} />}
    </div> : <div className="empty-small"><Icon name="folder" size={24} /><p>Import a folder to group conversations and work with its files.</p></div>}
  </section>
}
function ProjectDetails({ project, profiles, change, remove, attach, onError }: {
  project: Project; profiles: Profile[]; change: (patch: Partial<Project>) => void; remove: (project: Project) => void;
  attach: (project: Project, path: string) => void; onError: (error: unknown) => void;
}) {
  const [query, setQuery] = useState('')
  const [matches, setMatches] = useState<{ path: string; line: number; text: string }[]>([])
  const [searched, setSearched] = useState(false)
  const [busy, setBusy] = useState(false)
  async function search() {
    setBusy(true)
    try {
      setMatches(await invoke('search_files', { projectId: project.id, query }))
      setSearched(true)
    } catch (error) { onError(error) }
    finally { setBusy(false) }
  }
  return <div className="form-pane">
    <label>Project name<input value={project.name} onChange={e => change({ name: e.target.value })} /></label>
    <p className="path muted">{project.path}</p>
    <div className="actions"><button onClick={() => change({ pinned: !project.pinned })}>{project.pinned ? 'Unpin' : 'Pin project'}</button><button onClick={() => remove(project)}>Remove from snowman</button></div>
    <label>Prompt profile<select value={project.profile || ''} onChange={e => change({ profile: e.target.value || undefined })}>
      <option value="">Use global default</option>{profiles.map(profile => <option key={profile.id} value={profile.id}>{profile.name}</option>)}
    </select></label>
    <label>Project instructions<textarea rows={5} value={project.instructions} onChange={e => change({ instructions: e.target.value })} /></label>
    <label>Ignored file or folder names, one per line<textarea rows={3} value={project.ignored} onChange={e => change({ ignored: e.target.value })} /></label>
    <h3>Search code</h3>
    <form className="actions" onSubmit={event => { event.preventDefault(); void search() }}><input aria-label="Search project text" value={query} onChange={e => setQuery(e.target.value)} placeholder="Search project text" /><button disabled={busy || !query.trim()}>Search</button></form>
    <div className="search-results">{matches.map(match => <button key={match.path + ':' + match.line} onClick={() => attach(project, match.path)}><strong>{match.path}:{match.line}</strong><code>{match.text}</code></button>)}{searched && !matches.length && <span className="muted">No matching lines.</span>}</div>
    {!!project.activity?.length && <><h3>Recent activity</h3><ul>{project.activity.map((entry, i) => <li key={i}>{entry}</li>)}</ul></>}
  </div>
}
