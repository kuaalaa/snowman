import { useState } from 'react'
import { Icon } from '../components/Icon'
import { id, type Extension } from '../lib/model'

export function Extensions({ extensions, change, onError }: {
  extensions: Extension[]; change: (extensions: Extension[]) => void; onError: (error: unknown) => void
}) {
  const [selected, setSelected] = useState(extensions[0]?.id || '')
  const item = extensions.find(extension => extension.id === selected)
  const patch = (update: Partial<Extension>) => change(extensions.map(extension => extension.id === selected ? { ...extension, ...update } : extension))
  async function install(file?: File) {
    if (!file) return
    try {
      if (file.size > 128 * 1024) throw new Error('Extension manifest exceeds 128 KiB.')
      const spec: unknown = JSON.parse(await file.text())
      if (!spec || typeof spec !== 'object' || !('format' in spec) || spec.format !== 1
        || !('name' in spec) || typeof spec.name !== 'string' || !spec.name.trim() || spec.name.length > 80
        || !('actions' in spec) || !Array.isArray(spec.actions) || spec.actions.length < 1 || spec.actions.length > 20) {
        throw new Error('Choose a format 1 snowman extension manifest.')
      }
      const actions = spec.actions.map((action: unknown) => {
        if (!action || typeof action !== 'object' || !('label' in action) || !('draft' in action)
          || typeof action.label !== 'string' || !action.label.trim() || action.label.length > 90
          || typeof action.draft !== 'string' || !action.draft.trim() || action.draft.length > 10_000) {
          throw new Error('Extension actions require a short label and draft text.')
        }
        return { label: action.label, draft: action.draft }
      })
      if (new Set(actions.map(action => action.label)).size !== actions.length) throw new Error('Give each action a unique label.')
      const extension = { id: id(), name: spec.name, description: 'description' in spec && typeof spec.description === 'string' ? spec.description.slice(0, 400) : '', enabled: false, composerAccess: false, actions }
      change([...extensions, extension])
      setSelected(extension.id)
    } catch (error) { onError(error) }
  }
  return <section className="page"><header className="page-title"><h1>Extensions</h1>
    <label className="upload primary">Install manifest<input aria-label="Install extension manifest" type="file" accept=".json,application/json" onChange={event => { const file = event.target.files?.[0]; event.target.value = ''; void install(file) }} /></label>
  </header>
    <div className="split-list"><aside aria-label="Installed extensions">{extensions.map(extension => <button key={extension.id} className={'nav ' + (selected === extension.id ? 'selected' : '')} onClick={() => setSelected(extension.id)}><Icon name="extension" />{extension.name}{extension.enabled && <small>On</small>}</button>)}</aside>
      {item ? <div className="form-pane"><h2>{item.name}</h2>{item.description && <p>{item.description}</p>}
        <label className="inline"><input type="checkbox" checked={item.enabled} onChange={event => patch({ enabled: event.target.checked })} /> Enabled</label>
        <label className="inline"><input type="checkbox" checked={item.composerAccess} onChange={event => patch({ composerAccess: event.target.checked })} /> Allow commands to fill the composer</label>
        <h3>Composer commands</h3>
        {item.actions.map(action => <label key={action.label}>{action.label}<textarea rows={3} value={action.draft}
          onChange={event => patch({ actions: item.actions.map(entry => entry === action ? { ...entry, draft: event.target.value } : entry) })} /></label>)}
        <div className="actions"><button onClick={() => { if (window.confirm('Remove ' + item.name + '?')) { change(extensions.filter(extension => extension.id !== item.id)); setSelected('') } }}>Remove extension</button></div>
      </div> : <div className="empty-small"><Icon name="extension" size={23} /><p>Install a manifest to add commands that prepare composer drafts.</p></div>}
    </div>
  </section>
}
