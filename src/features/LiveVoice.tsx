import { useEffect, useRef, useState } from 'react'
import type { useVoiceDraft } from './useVoiceDraft'
import { Icon } from '../components/Icon'
import { id } from '../lib/model'
import { invoke } from '../lib/native'

type Event = { level?: number; text?: string; finishing?: boolean }
export function useLiveVoice(voiceDraft: ReturnType<typeof useVoiceDraft>, report: (error: unknown) => void, scope?: string) {
  const [phase, setPhase] = useState<'idle' | 'starting' | 'listening' | 'finishing'>('idle')
  const [levels, setLevels] = useState<number[]>([])
  const ignore = useRef(false)
  const current = useRef<string | null>(null)
  useEffect(() => () => {
    const key = current.current
    current.current = null
    setPhase('idle')
    if (key) void invoke('finish_dictation', { id: key, discard: true }).catch(() => {})
  }, [scope])
  function stop(discard = false) {
    const key = current.current
    if (!key) return
    if (discard) { ignore.current = true; voiceDraft.cancel() }
    setPhase('finishing')
    void invoke('finish_dictation', { id: key, discard }).catch(report)
  }
  async function toggle() {
    if (current.current) { stop(phase === 'finishing'); return }
    if (!window.__TAURI__) return
    const key = id()
    ignore.current = false
    current.current = key
    setPhase('starting')
    setLevels(Array(17).fill(0))
    const channel = new window.__TAURI__.core.Channel<Event>(event => {
      if (current.current !== key || ignore.current) return
      if (event.level !== undefined) {
        setPhase(prev => prev === 'starting' ? 'listening' : prev)
        setLevels(prev => [...prev.slice(1), event.level!])
      }
      if (event.finishing) setPhase('finishing')
      if (event.text && voiceDraft.receive(event.text)) {
        // The trigger ends the utterance. Drop anything queued after it.
        ignore.current = true
        setPhase('finishing')
        void invoke('finish_dictation', { id: key, discard: true }).catch(report)
      }
    })
    try { await invoke('live_dictation', { id: key, channel }) }
    catch (error) { if (current.current === key) { voiceDraft.cancel(); report(error) } }
    finally {
      if (current.current === key) { current.current = null; setPhase('idle') }
    }
  }
  return { phase, levels, toggle, stop, active: phase !== 'idle' }
}
type Voice = ReturnType<typeof useLiveVoice>
export function Wave({ levels }: { levels?: number[] }) {
  return <span className={'snow-wave' + (levels ? ' live' : '')} aria-hidden="true">
    {(levels || [.15, .5, .85, .42, .68, .28, .12]).map((level, i) =>
      <i key={i} style={{ height: 3 + level * 16, animationDelay: i * -0.13 + 's' }} />)}
  </span>
}
export function LiveStatus({ voice }: { voice: Voice }) {
  if (!voice.active) return null
  return <div className="live-status"><Wave levels={voice.levels} /><span role="status">
    {voice.phase === 'starting' ? 'Starting microphone…' : voice.phase === 'listening' ? 'Say “submit” to send' : 'Finishing transcript…'}
  </span><button type="button" onClick={() => voice.stop(true)}>Cancel</button></div>
}
export function LiveButton({ voice, disabled }: { voice: Voice; disabled: boolean }) {
  const label = voice.phase === 'finishing' ? 'Cancel transcription' : voice.active ? 'Stop live dictation' : 'Live dictation'
  return <button type="button" className={'live-mic' + (voice.active ? ' active' : '')} disabled={disabled}
    title={label + ' · Handy local voice · Ctrl+Shift+M'} aria-label={label} aria-pressed={voice.active} onClick={() => void voice.toggle()}>
    {voice.active ? <Icon name="stop" size={15} /> : <Wave />}
  </button>
}
