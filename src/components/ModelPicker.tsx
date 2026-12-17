import { useLayoutEffect, useRef, useState } from 'react'
import useSWR from 'swr'
import { Check, ChevronDown, Layers, RefreshCw, Search, Settings2 } from 'lucide-react'
import { errorText, invoke } from '../lib/native'
import { baseSettings, type Model, type Settings } from '../lib/model'
import { Skeleton } from './Winter'

type Props = {
  settings: Settings
  change: (patch: Partial<Settings>) => void
  configure?: () => void
}

function label(settings: Settings) {
  if (settings.model === baseSettings.model) return 'DeepSeek V4.1 Flash'
  return settings.selection?.id === settings.model ? settings.selection.name : settings.model || 'Select model'
}

export function ModelPicker(props: Props) {
  const [open, setOpen] = useState(false)
  const trigger = useRef<HTMLButtonElement>(null)
  return <>
    <button className="model-button" ref={trigger} type="button" aria-haspopup="dialog" aria-expanded={open}
      title={'Choose model · ' + props.settings.model} onClick={() => setOpen(true)}>
      <Layers size={15} /><span>{label(props.settings)}</span><ChevronDown size={13} />
    </button>
    {open && trigger.current && <ModelMenu {...props} anchor={trigger.current} close={() => setOpen(false)} />}
  </>
}

const normalize = (text: string) => text.toLowerCase().replace(/[^a-z0-9]/g, '')
const count = new Intl.NumberFormat('en', { notation: 'compact', maximumFractionDigits: 1 })

function ModelMenu({ anchor, close, settings, change, configure }: Props & {anchor: HTMLButtonElement; close: () => void}) {
  const dialog = useRef<HTMLDialogElement>(null)
  const input = useRef<HTMLInputElement>(null)
  const [query, setQuery] = useState('')
  const [index, setIndex] = useState(0)
  const { data, error, mutate, isValidating } = useSWR('opencode-chat-models', () => invoke('list_models', undefined),
    { revalidateOnFocus: false, dedupingInterval: 60000, shouldRetryOnError: false })
  const priority = [settings.model, ...(settings.recentModels ?? []), baseSettings.model]
  const rank = (m: Model) => priority.includes(m.id) ? priority.indexOf(m.id) : priority.length
  const matches = (data ?? []).filter(m => normalize(m.name + ' ' + m.id).includes(normalize(query)))
    .sort((a,b) => rank(a) - rank(b) || a.name.localeCompare(b.name, 'en', { numeric: true }))
  const current = Math.min(index, matches.length - 1)

  useLayoutEffect(() => {
    const panel = dialog.current!
    function position() {
      const box = anchor.getBoundingClientRect()
      const height = Math.min(422, window.innerHeight - 32)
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
        <button className="icon" type="button" title="Refresh models" aria-label="Refresh models" disabled={isValidating} onClick={() => void mutate()}><RefreshCw size={14} /></button>
      </div>
      {error && <p role="alert">{errorText(error)}</p>}
      {!data && !error && <Skeleton label="Loading models" />}
      <div id="models" role="listbox" aria-label="OpenCode chat models">
        {data && !matches.length && <p>No matching models</p>}
        {matches.map((model, i) => <button type="button" key={model.id} role="option" id={'model-' + i}
          className={i === current ? 'highlighted' : ''} tabIndex={-1} aria-selected={model.id === settings.model}
          title={model.id} onPointerMove={() => setIndex(i)} onClick={() => select(model)}>
          <span>{model.name}</span>
          {model.context && <small title={model.context.toLocaleString() + ' context tokens'}>{count.format(model.context)}</small>}
          {model.id === settings.model && <Check size={15} />}
        </button>)}
      </div>
      <footer><span>OpenCode{data && ' · ' + matches.length + ' models'}</span>
        {configure && <button type="button" className="plain" onClick={() => { close(); configure() }}><Settings2 size={14} />Model settings</button>}
      </footer>
    </div>
  </dialog>
}
