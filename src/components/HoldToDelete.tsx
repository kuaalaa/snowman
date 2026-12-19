import { useCallback, useEffect, useRef, useState, type CSSProperties } from 'react'

const HOLD_MS = 1300

export function HoldToDelete({ disabled, onConfirm }: { disabled?: boolean; onConfirm: () => void }) {
  const [holding, setHolding] = useState(false)
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined)
  const active = useRef(false)

  const cancel = useCallback(() => {
    active.current = false
    clearTimeout(timer.current)
    timer.current = undefined
    setHolding(false)
  }, [])

  useEffect(() => () => clearTimeout(timer.current), [])
  useEffect(() => { if (disabled) cancel() }, [disabled, cancel])

  const begin = useCallback(() => {
    if (disabled || active.current) return
    active.current = true
    setHolding(true)
    clearTimeout(timer.current)
    timer.current = setTimeout(() => {
      active.current = false
      timer.current = undefined
      setHolding(false)
      onConfirm()
    }, HOLD_MS)
  }, [disabled, onConfirm])

  return <button type="button" className={'hold-delete' + (holding ? ' is-holding' : '')}
    style={{ '--hold-ms': HOLD_MS + 'ms' } as CSSProperties}
    disabled={disabled}
    aria-label={holding ? 'Keep holding to delete conversation' : 'Hold to delete conversation'}
    onPointerDown={event => { if (event.button === 0) begin() }}
    onPointerUp={cancel} onPointerLeave={cancel} onPointerCancel={cancel}
    onKeyDown={event => {
      if (event.repeat || (event.key !== 'Enter' && event.key !== ' ')) return
      event.preventDefault()
      begin()
    }}
    onKeyUp={event => { if (event.key === 'Enter' || event.key === ' ') cancel() }}
    onBlur={cancel}
    onContextMenu={event => event.preventDefault()}>
    <span>{holding ? 'Keep holding…' : 'Hold to delete'}</span>
  </button>
}
