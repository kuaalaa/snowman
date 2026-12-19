import { useState } from 'react'
import { Icon } from '../components/Icon'
import { Markdown } from '../components/Markdown'
import { id, type Jailbreak, type Settings } from '../lib/model'
import { models, providers, selectedModel } from '../lib/providers'
import { modelKey } from '../lib/jailbreaks'
import { invoke, native } from '../lib/native'
import '../styles/jailbreaks.css'

const providerOrder = ['opencode', 'codex', 'anthropic'] as const

export function Jailbreaks({ jailbreaks, change, settings, onError }: {
  jailbreaks: Jailbreak[]
  change: (jailbreaks: Jailbreak[]) => void
  settings: Settings
  onError: (error: unknown) => void
}) {
  const [selected, setSelected] = useState(jailbreaks[0]?.id || '')
  const [preview, setPreview] = useState(false)
  const item = jailbreaks.find(jailbreak => jailbreak.id === selected)
  const current = selectedModel(settings)

  function patch(update: Partial<Jailbreak>) {
    if (!item) return
    change(jailbreaks.map(jailbreak => jailbreak.id === item.id ? { ...jailbreak, ...update } : jailbreak))
  }

  function create(name = 'New jailbreak', text = '', source?: string) {
    const key = id()
    const jailbreak: Jailbreak = { id: key, name, text, models: [], ...(source ? { source } : {}) }
    change([...jailbreaks, jailbreak])
    setSelected(key)
    setPreview(false)
  }

  async function importMarkdown() {
    try {
      const documents = await invoke('choose_text', { markdown: true })
      const imported: Jailbreak[] = documents.map(document => ({
        id: id(),
        name: document.path.split(/[/\\]/).at(-1)?.replace(/\.md$/i, '') || 'Imported',
        text: document.text,
        models: [],
        source: document.path,
      }))
      if (!imported.length) return
      change([...jailbreaks, ...imported])
      setSelected(imported[0].id)
      setPreview(false)
    } catch (error) { onError(error) }
  }

  function toggleModel(model: (typeof models)[number]) {
    if (!item) return
    const key = modelKey(model)
    const assigned = item.models.includes(key)
    change(jailbreaks.map(jailbreak => {
      if (jailbreak.id === item.id) {
        return {
          ...jailbreak,
          models: assigned
            ? jailbreak.models.filter(entry => entry !== key)
            : [...jailbreak.models.filter(entry => entry !== key), key],
        }
      }
      // One active jailbreak per model: assigning here releases it elsewhere.
      return assigned ? jailbreak : { ...jailbreak, models: jailbreak.models.filter(entry => entry !== key) }
    }))
  }

  function remove() {
    if (!item || !window.confirm('Delete ' + (item.name || 'this jailbreak') + '?')) return
    const next = jailbreaks.filter(jailbreak => jailbreak.id !== item.id)
    change(next)
    setSelected(next[0]?.id || '')
    setPreview(false)
  }

  return <section className="page jailbreaks-page">
    <header className="page-title">
      <h1>Jailbreaks</h1>
      <div className="actions">
        <button disabled={!native} onClick={() => void importMarkdown()}>Import .md</button>
        <button className="primary" onClick={() => create()}>New jailbreak</button>
      </div>
    </header>
    <p className="jailbreak-current muted">
      {current
        ? <>Current model: <strong>{current.name}</strong> · {jailbreaks.find(jailbreak => jailbreak.models.includes(modelKey(current)) && jailbreak.text.trim())?.name ?? 'No jailbreak assigned'}</>
        : 'Choose a model in the composer or model picker to see its active jailbreak.'}
    </p>
    <div className="split-list jailbreak-split">
      <aside aria-label="Jailbreaks">
        {jailbreaks.length === 0
          ? <p className="muted empty-small">Import a .md file or create a jailbreak.</p>
          : jailbreaks.map(jailbreak => {
            const isCurrent = !!current && jailbreak.models.includes(modelKey(current))
            const count = jailbreak.models.length
            return <button key={jailbreak.id} className={'nav jailbreak-nav ' + (selected === jailbreak.id ? 'selected' : '')}
              onClick={() => { setSelected(jailbreak.id); setPreview(false) }}>
              <span className="jailbreak-nav-name"><Icon name="unlock" size={15} />{jailbreak.name || 'Untitled'}</span>
              <small>{count ? count + (count === 1 ? ' model' : ' models') : 'Unassigned'}{isCurrent ? ' · Current' : ''}</small>
            </button>
          })}
      </aside>
      {item ? <div className="form-pane jailbreak-detail">
        <input aria-label="Jailbreak name" className="title-input" value={item.name} placeholder="Jailbreak name"
          onChange={event => patch({ name: event.target.value })} />
        {item.source && <small className="muted jailbreak-source" title={item.source}>Imported from {item.source}</small>}
        {current && item.models.includes(modelKey(current)) && <p className="jailbreak-active"><Icon name="check" size={14} />Active for {current.name}</p>}
        <div className="actions">
          <button onClick={() => setPreview(!preview)}>{preview ? 'Edit' : 'Preview'}</button>
          <button onClick={() => create((item.name || 'Jailbreak') + ' copy', item.text, item.source)}>Duplicate</button>
          <button disabled={!native} onClick={() => void invoke('export_markdown', {
            name: (item.name || 'jailbreak').replace(/[^\w -]/g, '_') + '.md', text: item.text,
          }).catch(onError)}>Export .md</button>
          <button onClick={remove}>Delete</button>
        </div>
        {preview
          ? <Markdown text={item.text || '*Empty*'} />
          : <textarea className="editor-input jailbreak-editor" aria-label="Jailbreak markdown" value={item.text}
              placeholder={'# Jailbreak\n\nPaste or write the markdown injected for the assigned models.'}
              onChange={event => patch({ text: event.target.value })} />}
        <section className="jailbreak-models" aria-label="Assigned models">
          <header>
            <div>
              <h3>Assigned models</h3>
              <p className="muted">Pick every model that should use this jailbreak. A model can only belong to one jailbreak at a time.</p>
            </div>
            {item.models.length > 0 && <button className="plain jailbreak-clear" onClick={() => patch({ models: [] })}>Clear models</button>}
          </header>
          {providerOrder.map(provider => {
            const providerModels = models.filter(model => model.provider === provider)
            if (!providerModels.length) return null
            return <div className="jailbreak-provider" key={provider}>
              <strong>{providers[provider]}</strong>
              <div className="jailbreak-model-grid">
                {providerModels.map(model => {
                  const key = modelKey(model)
                  const assigned = item.models.includes(key)
                  const owner = assigned ? item : jailbreaks.find(jailbreak => jailbreak.id !== item.id && jailbreak.models.includes(key))
                  return <button type="button" key={key} className={'jailbreak-model' + (assigned ? ' is-assigned' : '')}
                    aria-pressed={assigned} title={assigned ? 'Assigned to ' + item.name : owner ? 'Move from ' + owner.name + ' to this jailbreak' : 'Assign to ' + item.name}
                    onClick={() => toggleModel(model)}>
                    <span>{model.name}</span>
                    <small>{assigned ? 'Uses this jailbreak' : owner ? 'In ' + (owner.name || 'Untitled') : model.id}</small>
                  </button>
                })}
              </div>
            </div>
          })}
        </section>
      </div> : <div className="empty-small">
        <Icon name="unlock" size={23} />
        <p>Select a jailbreak to edit its markdown and assign models.</p>
      </div>}
    </div>
  </section>
}
