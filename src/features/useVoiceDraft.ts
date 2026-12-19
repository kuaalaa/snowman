import { useEffect, useRef, useState, type Dispatch, type SetStateAction } from 'react'

// Only a complete final phrase can send. Never act on interim speech.
export function useVoiceDraft(setDraft: Dispatch<SetStateAction<string>>, scope?: string) {
  const pending = useRef(false)
  const [request, setRequest] = useState(0)
  useEffect(() => { pending.current = false }, [scope])
  function receive(text: string) {
    const phrase = text.trim()
    const command = /(?:^|[.!?…]\s+|\n+)submit[.!?…,]*$/i.exec(phrase)
    const words = command ? phrase.slice(0, command.index + (command.index > 0 ? 1 : 0)).trim() : phrase
    if (words) setDraft(previous => previous + (previous && !/\s$/.test(previous) ? ' ' : '') + words)
    if (!command) return false
    pending.current = true
    setRequest(value => value + 1)
    return true
  }
  function consume() {
    if (!pending.current) return false
    pending.current = false
    return true
  }
  return { receive, request, consume, cancel: () => { pending.current = false } }
}
