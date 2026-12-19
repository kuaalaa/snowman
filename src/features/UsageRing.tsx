import { useCallback, useEffect, useRef, useState } from 'react'
import { errorText, invoke, native, type LimitWindow } from '../lib/native'

type Entry = {
  label: string
  remaining: number
  resets: number | null
}

const clamp = (value: number) => Math.max(0, Math.min(100, value))

function windowLabel(minutes: number | null | undefined, index: number) {
  if (minutes == null) return index === 0 ? '5 hr' : '7d'
  if (minutes >= 1440) {
    const days = Math.round(minutes / 1440)
    return days === 7 ? '7d' : days + 'd'
  }
  return Math.max(1, Math.round(minutes / 60)) + ' hr'
}

function entries(limits: LimitWindow[]): Entry[] {
  return limits.slice(0, 2).map((window, index) => ({
    label: windowLabel(window.windowDurationMins, index),
    remaining: clamp(100 - window.usedPercent),
    resets: window.resetsAt ? window.resetsAt * 1000 : null,
  }))
}

function formatReset(time: number) {
  return new Date(time).toLocaleString([], { weekday: 'short', hour: 'numeric', minute: '2-digit' })
}

export function usageSummary(limits: LimitWindow[], error = '') {
  const list = entries(limits)
  if (!list.length) return error || 'Checking Codex usage…'
  const lines = list.map(item => item.label + ' usage left: ' + Math.round(item.remaining) + '%' +
    (item.resets ? ' · resets ' + formatReset(item.resets) : ''))
  return lines.join('\n') + (error ? '\n' + error : '')
}

export function useCodexLimits(revision: number) {
  const [limits, setLimits] = useState<LimitWindow[]>([])
  const [error, setError] = useState('')
  const inFlight = useRef(false)
  const alive = useRef(true)
  const pending = useRef(false)

  const load = useCallback(async () => {
    if (!native) return
    if (inFlight.current) { pending.current = true; return }
    inFlight.current = true
    try {
      const next = await invoke('codex_limits', undefined)
      if (alive.current) { setLimits(Array.isArray(next) ? next : []); setError('') }
    } catch (failure) {
      if (alive.current) setError(errorText(failure))
    } finally {
      inFlight.current = false
      if (pending.current && alive.current) { pending.current = false; void load() }
    }
  }, [])

  useEffect(() => {
    alive.current = true
    void load()
    const timer = window.setInterval(() => { if (!document.hidden) void load() }, 60_000)
    const refresh = () => { if (!document.hidden) void load() }
    window.addEventListener('focus', refresh)
    document.addEventListener('visibilitychange', refresh)
    return () => {
      alive.current = false
      window.clearInterval(timer)
      window.removeEventListener('focus', refresh)
      document.removeEventListener('visibilitychange', refresh)
    }
  }, [load])

  useEffect(() => {
    if (revision > 0) void load()
  }, [revision, load])

  return { limits, error }
}

export function UsageRing({ limits, error = '', size = 20, bare = false }: {
  limits: LimitWindow[]; error?: string; size?: number; bare?: boolean
}) {
  const list = entries(limits)
  const low = list.some(item => item.remaining <= 15)
  const summary = usageSummary(limits, error)
  const outer = 2 * Math.PI * 8.4
  const inner = 2 * Math.PI * 5.1
  const outerArc = list[0] ? outer * list[0].remaining / 100 : 0
  const innerArc = list[1] ? inner * list[1].remaining / 100 : 0
  return <span className={'usage-meter' + (low ? ' low' : '') + (bare ? ' bare' : '')}
    role={bare ? undefined : 'img'} aria-label={summary} tabIndex={bare ? undefined : 0}>
    <svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true">
      <circle className="usage-track" cx="12" cy="12" r="8.4" strokeWidth="2.2" />
      {list[1] && <circle className="usage-track" cx="12" cy="12" r="5.1" strokeWidth="1.6" />}
      {list[1] && <circle className="usage-arc inner" cx="12" cy="12" r="5.1" strokeWidth="1.6"
        strokeDasharray={innerArc + ' ' + inner} />}
      {list[0] && <circle className="usage-arc outer" cx="12" cy="12" r="8.4" strokeWidth="2.2"
        strokeDasharray={outerArc + ' ' + outer} />}
    </svg>
    {!bare && <span className="usage-pop" role="tooltip">
      <strong>Codex usage</strong>
      {list.map((item, index) => <span className="usage-pop-row" key={item.label}>
        <i className={index === 0 ? 'outer' : 'inner'} />
        <span>{item.label} usage left</span>
        <b>{Math.round(item.remaining)}%</b>
        {item.resets && <small>resets {formatReset(item.resets)}</small>}
      </span>)}
      {!list.length && <span className="usage-pop-row">{error || 'Checking usage…'}</span>}
      {!!list.length && !!error && <small>{error}</small>}
    </span>}
  </span>
}
