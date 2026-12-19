import { useEffect, useRef, useState } from 'react'
import type { Settings } from '../lib/model'
import { invoke } from '../lib/native'

type Recognition = {
  continuous: boolean; interimResults: boolean; lang: string;
  onresult: ((event: { resultIndex: number; results: ArrayLike<{ isFinal: boolean; 0: { transcript: string } }> }) => void) | null;
  onerror: ((event: { error: string }) => void) | null;
  onend: (() => void) | null;
  start(): void; stop(): void; abort(): void;
}

export function useDictation(settings: Settings, append: (text: string) => boolean, onError: (error: unknown) => void, scope?: string) {
  const [status, setStatus] = useState<'idle' | 'requesting' | 'recording' | 'transcribing'>('idle')
  const [partial, setPartial] = useState('')
  const stop = useRef<() => void>(() => {})
  const cleanup = useRef<() => void>(() => {})
  const generation = useRef(0)
  useEffect(() => {
    setStatus('idle'); setPartial('')
    const cancel = () => {
      generation.current++
      cleanup.current()
      cleanup.current = () => {}
    }
    const subscription = window.__TAURI__?.event?.listen('workspace-hidden', () => {
      cancel()
      setStatus('idle'); setPartial('')
    })
    return () => { cancel(); void subscription?.then(unlisten => unlisten()) }
  }, [scope])
  async function toggle() {
    if (status === 'recording') { stop.current(); return }
    if (status !== 'idle' || settings.voice === 'off') return
    const current = ++generation.current
    const valid = () => generation.current === current
    const finish = () => { if (valid()) { setPartial(''); setStatus('idle') } }
    try {
      if (settings.voice === 'browser') {
        const web = window as Window & { SpeechRecognition?: new () => Recognition; webkitSpeechRecognition?: new () => Recognition }
        const Constructor = web.SpeechRecognition || web.webkitSpeechRecognition
        if (!Constructor) throw new Error('Realtime Web Speech is unavailable in this WebView. Choose OpenAI recording in Voice settings.')
        const recognition = new Constructor()
        recognition.continuous = true
        recognition.interimResults = true
        recognition.lang = navigator.language
        recognition.onresult = event => {
          if (!valid()) return
          let interim = ''
          for (let i = event.resultIndex; i < event.results.length; i++) {
            const result = event.results[i]
            if (!result.isFinal) interim += result[0].transcript
            else if (append(result[0].transcript)) {
              finish()
              generation.current++
              recognition.abort()
              return
            }
          }
          setPartial(interim)
        }
        recognition.onerror = event => { if (valid()) { onError('Dictation: ' + event.error); finish() } }
        recognition.onend = finish
        recognition.start()
        stop.current = () => recognition.stop()
        cleanup.current = () => recognition.abort()
        setStatus('recording')
        return
      }
      if (!navigator.mediaDevices || !window.MediaRecorder) throw new Error('Microphone recording is unavailable in this WebView.')
      setStatus('requesting')
      const media = await navigator.mediaDevices.getUserMedia({ audio: settings.microphone ? { deviceId: { exact: settings.microphone } } : true })
      if (!valid()) { media.getTracks().forEach(track => track.stop()); return }
      cleanup.current = () => media.getTracks().forEach(track => track.stop())
      const recorder = new MediaRecorder(media)
      const chunks: Blob[] = []
      recorder.ondataavailable = event => { if (event.data.size) chunks.push(event.data) }
      const timer = window.setTimeout(() => { if (recorder.state === 'recording') recorder.stop() }, 60_000)
      stop.current = () => { if (recorder.state === 'recording') recorder.stop() }
      cleanup.current = () => { window.clearTimeout(timer); media.getTracks().forEach(track => track.stop()) }
      recorder.onerror = () => { cleanup.current(); if (valid()) { onError('Microphone recording failed.'); finish() } }
      recorder.onstop = () => {
        cleanup.current()
        if (!valid()) return
        setStatus('transcribing')
        const mime = recorder.mimeType || chunks[0]?.type || ''
        void new Blob(chunks, { type: mime }).arrayBuffer()
          .then(buffer => invoke('transcribe_handy', { audio: Array.from(new Uint8Array(buffer)), mime }))
          .then(text => { if (valid() && text.trim()) append(text.trim()) })
          .catch(error => { if (valid()) onError(error) })
          .finally(finish)
      }
      recorder.start(1000)
      setStatus('recording')
    } catch (error) { cleanup.current(); if (valid()) onError(error); finish() }
  }
  return { status, partial, toggle }
}
