import { useLayoutEffect, useRef, useState } from 'react'
import { Fragment } from 'react'
import { Check, ChevronDown, Layers, Search, Settings2 } from 'lucide-react'
import { models, providers, selectedModel, type Model, type Provider } from '../lib/providers'
import type { Settings } from '../lib/model'

type Props = {
  settings: Settings
  change: (patch: Partial<Settings>) => void
  configure?: () => void
}

export function ModelPicker(props: Props) {
  const [open, setOpen] = useState(false)
  const trigger = useRef<HTMLButtonElement>(null)
  return <>
    <button className="model-button" ref={trigger} type="button" aria-haspopup="dialog" aria-expanded={open}
      title={'Choose model · ' + props.settings.model} onClick={() => setOpen(true)}>
      <Layers size={15} /><span>{selectedModel(props.settings)?.name ?? 'Choose model'}</span><ChevronDown size={13} />
    </button>
    {open && trigger.current && <ModelMenu {...props} anchor={trigger.current} close={() => setOpen(false)} />}
  </>
}

const normalize = (text: string) => text.toLowerCase().replace(/[^a-z0-9]/g, '')
const filters = ['all', 'opencode', 'codex', 'anthropic'] as const

function ModelMenu({ anchor, close, settings, change, configure }: Props & {anchor: HTMLButtonElement; close: () => void}) {
  const dialog = useRef<HTMLDialogElement>(null)
  const input = useRef<HTMLInputElement>(null)
  const [query, setQuery] = useState('')
  const [index, setIndex] = useState(0)
  const [filter, setFilter] = useState<Provider | 'all'>('all')
  const selected = selectedModel(settings)
  const priority = [settings.model, ...(settings.recentModels ?? [])]
  const rank = (m: Model) => priority.includes(m.id) ? priority.indexOf(m.id) : priority.length
  const matches = models.filter(m => (filter === 'all' || filter === m.provider)
    && query.trim().split(/\s+/).every(word => normalize([providers[m.provider], m.name, m.id].join(' ')).includes(normalize(word))))
    .sort((a,b) => filters.indexOf(a.provider) - filters.indexOf(b.provider) || rank(a) - rank(b))
  const current = Math.min(index, matches.length - 1)

  useLayoutEffect(() => {
    const panel = dialog.current!
    function position() {
      const box = anchor.getBoundingClientRect()
      const height = Math.min(478, window.innerHeight - 32)
      const above = box.top - 10
      const below = window.innerHeight - box.bottom - 10
      const space = Math.max(above, below)
      const h = space < 280 ? height : Math.min(height, space - 12)
      panel.style.height = h + 'px'
      panel.style.top = (space < 280 ? (window.innerHeight - h) / 2 : above > below ? above - h : box.bottom + 10) + 'px'
      panel.style.left = Math.max(12, Math.min(box.left, window.innerWidth - panel.offsetWidth - 12)) + 'px'
    }
    panel.showModal()
    position()
    input.current?.focus()
    window.addEventListener('resize', position)
    return () => { window.removeEventListener('resize', position); panel.close(); anchor.focus() }
  }, [anchor])

  function select(model: Model) {
    change({ model: model.id, selection: model, recentModels: [...new Set([model.id, settings.model, ...settings.recentModels ?? []])].filter(Boolean).slice(0, 5) })
    close()
  }

  return <dialog ref={dialog} className="model-menu" aria-label="Choose model"
    onCancel={e => { e.preventDefault(); close() }} onClick={e => { if (e.target === dialog.current) close() }}>
    <div className="model-inner">
      <div className="model-search"><Search size={16} />
        <input ref={input} placeholder="Search models" aria-label="Search models" role="combobox" aria-expanded="true" aria-controls="models"
          aria-activedescendant={current >= 0 ? 'model-' + current : undefined} value={query}
          onChange={e => { setQuery(e.target.value); setIndex(0); document.getElementById('models')?.scrollTo(0, 0) }}
          onKeyDown={e => {
            if (e.nativeEvent.isComposing) return
            if (e.key === 'Enter' && matches[current]) { e.preventDefault(); select(matches[current]) }
            if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && matches.length) {
              e.preventDefault()
              const next = (current + (e.key === 'ArrowDown' ? 1 : -1) + matches.length) % matches.length
              setIndex(next)
              document.getElementById('model-' + next)?.scrollIntoView({ block: 'nearest' })
            }
          }} />
        <kbd>Esc</kbd>
      </div>
      <div className="provider-filters" role="group" aria-label="Filter by provider">
        {filters.map(id => <button type="button" key={id} aria-pressed={filter === id} onClick={() => {
          setFilter(id); setIndex(0); setQuery(''); input.current?.focus(); document.getElementById('models')?.scrollTo(0, 0)
        }}>{id === 'all' ? 'All' : providers[id]}</button>)}
      </div>
      <div id="models" role="listbox" aria-label="Chat models">
        {!matches.length && <p>No matching models</p>}
        {matches.map((model, i) => <Fragment key={model.id}>
          {matches[i - 1]?.provider !== model.provider && <div className="provider-heading" role="presentation">{providers[model.provider]}</div>}
          <button type="button" role="option" id={'model-' + i} aria-label={providers[model.provider] + ' ' + model.name}
            className={i === current ? 'highlighted' : ''} tabIndex={-1} aria-selected={model.id === selected?.id}
            title={model.id} onPointerMove={() => setIndex(i)} onClick={() => select(model)}>
            <span>{model.name}</span>
            {model.id === selected?.id && <Check size={15} />}
          </button>
        </Fragment>)}
      </div>
      <footer><span>{matches.length} {matches.length === 1 ? 'model' : 'models'}</span>
        {configure && <button type="button" className="plain" onClick={() => { close(); configure() }}><Settings2 size={14} />Manage accounts</button>}
      </footer>
    </div>
  </dialog>
}
