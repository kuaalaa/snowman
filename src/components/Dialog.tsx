import { useEffect, useRef, useState, type ReactNode } from 'react'
import { Icon } from './Icon'

export function Dialog({ title, children, close }: { title: string; children: ReactNode; close: () => void }) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => { ref.current?.showModal() }, [])
  return <dialog ref={ref} className="dialog" aria-label={title} onCancel={event => { event.preventDefault(); close() }}
    onClick={event => { if (event.target === ref.current) close() }}>
    <div className="dialog-body"><header><strong>{title}</strong><button type="button" className="icon" title="Close dialog" aria-label="Close dialog" onClick={close}><Icon name="close" /></button></header>{children}</div>
  </dialog>
}

export function Palette({ entries, close }: { entries: { label: string; shortcut?: string; icon: string; run: () => void }[]; close: () => void }) {
  const [query, setQuery] = useState('')
  const [current, setCurrent] = useState(0)
  const matches = entries.filter(entry => entry.label.toLowerCase().includes(query.toLowerCase()))
  function run(index: number) {
    const entry = matches[index]
    if (entry) { close(); entry.run() }
  }
  return <Dialog title="Command palette" close={close}>
    <input autoFocus className="palette-input" aria-label="Find a command" placeholder="Type a command…" value={query}
      onChange={event => { setQuery(event.target.value); setCurrent(0) }}
      onKeyDown={event => {
        if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
          event.preventDefault()
          const next = Math.min(Math.max(current + (event.key === 'ArrowDown' ? 1 : -1), 0), Math.max(matches.length - 1, 0))
          setCurrent(next)
          document.getElementById('command-' + next)?.scrollIntoView({ block: 'nearest' })
        }
        if (event.key === 'Enter') run(current)
      }} />
    <div className="palette-list">
      {matches.map((entry, index) => <button id={'command-' + index} className={'nav ' + (index === current ? 'selected' : '')} key={index} onPointerMove={() => setCurrent(index)} onClick={() => run(index)}><Icon name={entry.icon} />{entry.label}{entry.shortcut && <kbd>{entry.shortcut}</kbd>}</button>)}
      {!matches.length && <p className="muted">No matching commands.</p>}
    </div>
    <footer className="command-help"><kbd>↑ ↓</kbd> Navigate <kbd>Enter</kbd> Run <kbd>Esc</kbd> Close</footer>
  </Dialog>
}
