import { useState } from 'react'
import { Markdown } from '../components/Markdown'
import { id, type Profile, type Project, type Skill } from '../lib/model'
import { invoke, native } from '../lib/native'

export function Profiles({ title, profiles, selectedDefault, project, onChange, setDefault, inspect, onError }: {
  title: 'System prompts' | 'Skills'; profiles: (Profile | Skill)[]; selectedDefault?: string; project?: Project;
  onChange: (profiles: (Profile | Skill)[]) => void; setDefault?: (id: string) => void;
  inspect?: () => void; onError: (error: unknown) => void;
}) {
  const [selected, setSelected] = useState(profiles[0]?.id || '')
  const [preview, setPreview] = useState(false)
  const item = profiles.find(profile => profile.id === selected)
  const skill = item && 'enabled' in item ? item : undefined
  const skills = title === 'Skills'
  const patch = (change: Partial<Skill>) => onChange(profiles.map(profile => profile.id === selected ? { ...profile, ...change } : profile))
  const create = (name: string, text = '', source = 'Local') => {
    const key = id()
    const profile = { id: key, name, text }
    onChange([...profiles, skills ? { ...profile, enabled: false, description: '', source } : profile])
    setSelected(key)
  }
  async function importMarkdown() {
    try {
      const documents = await invoke('choose_text', { markdown: true })
      const imported = documents.map(document => {
        const name = document.path.split(/[/\\]/).at(-1)?.replace(/\.md$/i, '') || 'Imported'
        const profile = { id: id(), name, text: document.text }
        return skills ? { ...profile, enabled: false, description: '', source: 'Imported Markdown' } : profile
      })
      if (!imported.length) return
      onChange([...profiles, ...imported])
      setSelected(imported[0].id)
    } catch (error) { onError(error) }
  }
  return <section className="page">
    <header className="page-title"><h1>{title}</h1><div className="actions">{inspect && <button onClick={inspect}>Inspect instructions</button>}<button disabled={!native} onClick={() => void importMarkdown()}>Import Markdown</button><button className="primary" onClick={() => create(skills ? 'New skill' : 'New prompt')}>New {skills ? 'skill' : 'prompt'}</button></div></header>
    <div className="split-list">
      <aside aria-label={title}>{profiles.map(profile => <button className={'nav ' + (selected === profile.id ? 'selected' : '')} key={profile.id} onClick={() => setSelected(profile.id)}>{profile.name || 'Untitled'}{profile.id === selectedDefault && <small>Default</small>}{'enabled' in profile && profile.enabled && <small>On</small>}</button>)}</aside>
      {item ? <div className="form-pane">
        <input aria-label="Name" className="title-input" value={item.name} onChange={event => patch({ name: event.target.value })} />
        {skill && <><input aria-label="Description" value={skill.description} placeholder="Description" onChange={event => patch({ description: event.target.value })} /><small className="muted">{skill.source}</small>
          <label className="inline"><input type="checkbox" checked={skill.enabled} onChange={event => patch({ enabled: event.target.checked })} /> Enabled</label>
          <label className="inline">Scope <select value={skill.project || ''} onChange={event => patch({ project: event.target.value || undefined })}><option value="">Global</option>{skill.project && skill.project !== project?.id && <option value={skill.project}>Current project scope</option>}{project && <option value={project.id}>{project.name}</option>}</select></label></>}
        <div className="actions">
          <button onClick={() => setPreview(!preview)}>{preview ? 'Edit' : 'Preview'}</button>
          <button onClick={() => create(item.name + ' copy', item.text)}>Duplicate</button>
          <button disabled={!native} onClick={() => void invoke('export_markdown', { name: item.name.replace(/[^\w -]/g, '_') + '.md', text: item.text }).catch(onError)}>Export</button>
          {setDefault && item.id !== selectedDefault && <button onClick={() => setDefault(item.id)}>Set as default</button>}
          {item.id !== 'default' && item.id !== selectedDefault && <button onClick={() => { if (window.confirm('Delete ' + item.name + '?')) { onChange(profiles.filter(profile => profile.id !== selected)); setSelected('') } }}>Delete</button>}
        </div>
        {preview ? <Markdown text={item.text || '*Empty*'} /> : <textarea className="editor-input" aria-label="Instructions" value={item.text} onChange={event => patch({ text: event.target.value })} />}
      </div> : <p className="muted empty-small">{skills ? 'Create or import a reusable set of instructions.' : 'Select a prompt to edit it.'}</p>}
    </div>
  </section>
}
