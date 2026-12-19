import DOMPurify from 'dompurify'
import { marked } from 'marked'
import { memo, useEffect, useMemo, useRef } from 'react'
import { Icon } from './Icon'

let syntax: Promise<typeof import('../lib/highlight')> | undefined
export const Markdown = memo(function Markdown({ text, live = false }: { text: string; live?: boolean }) {
  const ref = useRef<HTMLDivElement>(null)
  const html = useMemo(() => DOMPurify.sanitize(marked.parse(text, { async: false, gfm: true }), {
    USE_PROFILES: { html: true },
    FORBID_TAGS: ['style', 'form', 'button', 'iframe', 'audio', 'video', 'object', 'embed'],
    FORBID_ATTR: ['style', 'srcset', 'target', 'id', 'name'],
  }), [text])
  useEffect(() => {
    const node = ref.current
    if (!node || live) return
    let done = false
    for (const code of node.querySelectorAll<HTMLElement>('pre > code')) {
      const language = code.className.match(/language-([\w+-]+)/)?.[1]
      if (!language || language === 'snowman-edit') continue
      const value = code.textContent || ''
      if (value.length > 24_000) continue
      syntax ??= import('../lib/highlight')
      void syntax.then(async module => {
        const markup = await module.formatCode(value, language)
        if (markup && !done && code.isConnected) {
          const temporary = document.createElement('div')
          temporary.innerHTML = DOMPurify.sanitize(markup)
          const highlighted = temporary.querySelector('code')
          if (highlighted) code.replaceChildren(...highlighted.childNodes)
        }
      }).catch(() => {})
    }
    return () => { done = true }
  }, [html, live])
  return <div className="markdown" ref={ref} dangerouslySetInnerHTML={{ __html: html }}
    onClick={event => {
      const link = (event.target as HTMLElement).closest('a')
      if (link) event.preventDefault()
    }} />
})
export function Copy({ text, onError }: { text: string; onError: (error: unknown) => void }) {
  return <button className="icon" title="Copy message" aria-label="Copy message" onClick={() => void navigator.clipboard.writeText(text).catch(onError)}><Icon name="copy" /></button>
}
