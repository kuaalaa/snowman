import { useCallback, useEffect, useRef, useState } from 'react'
import { initial, loadData, type Workspace } from './model'
import { errorText, invoke, native } from './native'

export function useWorkspace() {
  const [data, setData] = useState<Workspace>(initial)
  const [ready, setReady] = useState(false)
  const [loadError, setLoadError] = useState('')
  const [saveError, setSaveError] = useState('')
  const current = useRef(initial)
  const revision = useRef(0)
  const pending = useRef<Promise<void>>(Promise.resolve())
  useEffect(() => {
    let mounted = true
    const load = native ? invoke('load_workspace', undefined) : Promise.resolve({
      revision: 0, data: null,
    })
    load.then(snapshot => {
      if (!mounted) return
      const stored = loadData(snapshot.data)
      // Dictation now runs through Handy. Migrate the old Web Speech-era
      // selection so the microphone button does not stay on the retired provider.
      const loaded = stored.settings.voice as string === 'openai'
        ? { ...stored, settings: { ...stored.settings, voice: 'handy' as const } }
        : stored
      revision.current = snapshot.revision
      current.current = loaded
      setData(loaded)
      setReady(true)
    }).catch(error => { if (mounted) setLoadError(errorText(error)) })
    return () => { mounted = false }
  }, [])
  const update = useCallback((change: (state: Workspace) => Workspace) => {
    const updated = change(current.current)
    current.current = updated
    setData(updated)
    if (native) {
      pending.current = pending.current.then(async () => {
        revision.current = await invoke('save_workspace', { revision: revision.current, data: updated })
        setSaveError('')
      }).catch(error => setSaveError(errorText(error)))
    }
  }, [])
  return { data, update, ready, loadError, saveError, flush: () => pending.current }
}
