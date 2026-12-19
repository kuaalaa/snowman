import { memo, useEffect, useMemo, useRef, useState, type ClipboardEvent, type DragEvent } from 'react'
import type { Attachment } from '../lib/model'
import { errorText, invoke } from '../lib/native'
import { Dialog } from './Dialog'
import { Icon } from './Icon'

export const basename = (path: string) => path.split(/[/\\]/).at(-1) || path
const maxFiles = 8
const maxBytes = 512 * 1024
const maxImageBytes = 5 * 1024 * 1024

export function isImage(file: Attachment) {
  return Boolean(file.mime && file.data)
}

function sniffImage(bytes: Uint8Array) {
  if (bytes.length >= 4 && bytes[0] === 0x89 && bytes[1] === 0x50 && bytes[2] === 0x4e && bytes[3] === 0x47) return 'image/png'
  if (bytes.length >= 3 && bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) return 'image/jpeg'
  if (bytes.length >= 4 && bytes[0] === 0x47 && bytes[1] === 0x49 && bytes[2] === 0x46 && bytes[3] === 0x38) return 'image/gif'
  if (bytes.length >= 12 && bytes[0] === 0x52 && bytes[1] === 0x49 && bytes[2] === 0x46 && bytes[3] === 0x46
    && bytes[8] === 0x57 && bytes[9] === 0x45 && bytes[10] === 0x42 && bytes[11] === 0x50) return 'image/webp'
  return undefined
}

function toBase64(bytes: Uint8Array) {
  let binary = ''
  for (let i = 0; i < bytes.length; i += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000))
  }
  return btoa(binary)
}

export function mergeAttachments(old: Attachment[], next: Attachment[], report: (error: unknown) => void) {
  const distinct = [...new Map([...old, ...next].map(item => [item.path, item])).values()]
  if (distinct.length > maxFiles) report('A message can include up to eight attachments.')
  return distinct.slice(0, maxFiles)
}

function uniqueNames(next: Attachment[], existing: Attachment[]) {
  const taken = new Set(existing.map(item => item.path))
  return next.map(item => {
    if (!taken.has(item.path)) { taken.add(item.path); return item }
    const dot = item.path.lastIndexOf('.')
    const base = dot > 0 ? item.path.slice(0, dot) : item.path
    const ext = dot > 0 ? item.path.slice(dot) : ''
    let n = 2
    let path = `${base} (${n})${ext}`
    while (taken.has(path)) { n++; path = `${base} (${n})${ext}` }
    taken.add(path)
    return { ...item, path }
  })
}

async function readFiles(files: File[], report: (error: unknown) => void) {
  const result: Attachment[] = []
  const rejected: string[] = []
  for (const file of files.slice(0, maxFiles)) {
    let bytes: Uint8Array
    try {
      const head = new Uint8Array(await file.slice(0, 16).arrayBuffer())
      const mime = sniffImage(head)
      if (mime) {
        if (file.size > maxImageBytes) { rejected.push(file.name + ' exceeds 5 MiB'); continue }
        if (!file.size) { rejected.push(file.name + ' is empty'); continue }
        bytes = new Uint8Array(await file.arrayBuffer())
        result.push({ path: file.name, text: '', mime, data: toBase64(bytes) })
        continue
      }
      if (file.size > maxBytes) { rejected.push(file.name + ' exceeds 512 KiB'); continue }
      bytes = new Uint8Array(await file.arrayBuffer())
    } catch {
      rejected.push(file.name + ' could not be read')
      continue
    }
    try {
      const text = new TextDecoder('utf-8', { fatal: true }).decode(bytes)
      if (text.includes('\0')) throw new Error()
      result.push({ path: file.name, text })
    } catch {
      rejected.push(/\.(?:png|jpe?g|gif|webp)$/i.test(file.name)
        ? file.name + ' could not be read as a supported image'
        : file.name + ' could not be read as UTF-8 text')
    }
  }
  if (files.length > maxFiles) rejected.push('Only the first eight files were considered')
  if (rejected.length) report(rejected.join('. '))
  return result
}

export function useAttachments(items: Attachment[], update: (items: Attachment[]) => void,
  report: (error: unknown) => void, scope: string | undefined, busy: boolean, focus: () => void) {
  const [loading, setLoading] = useState(false)
  const [dragging, setDragging] = useState(false)
  const current = useRef(items)
  const generation = useRef(0)
  const depth = useRef(0)
  current.current = items
  useEffect(() => {
    setLoading(false)
    return () => { generation.current++ }
  }, [scope])
  async function add(files?: File[], paths?: string[]) {
    if (busy || loading) { report('Wait for the current operation before attaching files.'); return }
    const started = generation.current
    setLoading(true)
    try {
      const next = paths ? await invoke('read_named_paths', { paths, provider: 'the selected chat provider', confirm: true, writing: false })
        : files ? uniqueNames(await readFiles(files, report), current.current) : await invoke('choose_attachment', undefined)
      if (paths && !next.length) report('Use the paperclip to select this file in manual mode.')
      if (started !== generation.current || !next.length) return
      const merged = mergeAttachments(current.current, next, report)
      current.current = merged
      update(merged)
      focus()
    } catch (error) { if (started === generation.current) report(errorText(error)) }
    finally { if (started === generation.current) setLoading(false) }
  }
  function hasFiles(event: DragEvent) {
    return Array.from(event.dataTransfer.types).includes('Files') || event.dataTransfer.files.length > 0
  }
  // Linux file managers sometimes supply only a URI list. Require the
  // native path confirmation for these instead of trusting a drag source.
  function filePaths(data: DataTransfer) {
    if (data.files.length || !data.getData) return []
    const list = data.getData('text/uri-list') || data.getData('x-special/gnome-copied-files')
    return list.split(/\r?\n/).flatMap(line => {
      if (!line.startsWith('file:///')) return []
      try { return [decodeURIComponent(new URL(line).pathname)] } catch { return [] }
    })
  }
  const handlers = {
    onDragEnter(event: DragEvent) {
      if (!hasFiles(event)) return
      event.preventDefault()
      depth.current++
      setDragging(true)
    },
    onDragOver(event: DragEvent) {
      if (!hasFiles(event) && !Array.from(event.dataTransfer.types).includes('text/uri-list')) return
      event.preventDefault()
      event.dataTransfer.dropEffect = busy || loading ? 'none' : 'copy'
    },
    onDragLeave() {
      depth.current = Math.max(0, depth.current - 1)
      if (!depth.current) setDragging(false)
    },
    onDrop(event: DragEvent) {
      depth.current = 0
      setDragging(false)
      const paths = filePaths(event.dataTransfer)
      if (!hasFiles(event) && !paths.length) return
      event.preventDefault()
      event.stopPropagation()
      const files = Array.from(event.dataTransfer.files)
      if (paths.length) void add(undefined, paths)
      else if (files.length) void add(files)
      else report('Could not read this drop. Use the paperclip to select the file.')
    },
    onPaste(event: ClipboardEvent) {
      const files = Array.from(event.clipboardData.files)
      const paths = filePaths(event.clipboardData)
      if (!files.length && !paths.length) return
      event.preventDefault()
      void add(files, paths.length ? paths : undefined)
    },
  }
  return { handlers, dragging, loading, pick: () => add() }
}

const encoder = new TextEncoder()
function sizeOf(file: Attachment) {
  const bytes = file.data ? Math.floor(file.data.length * 3 / 4) : encoder.encode(file.text).length
  if (bytes < 1024) return bytes + ' B'
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + ' KiB'
  return (bytes / 1024 / 1024).toFixed(1) + ' MiB'
}

export const Attachments = memo(function Attachments({ files, remove }: {
  files?: Attachment[]; remove?: (path: string) => void
}) {
  const [preview, setPreview] = useState<Attachment>()
  if (!files?.length) return null
  return <div className="attachment-list" aria-label="Attachments">
    {files.map(file => <FileCard key={file.path} file={file} preview={setPreview} remove={remove} />)}
    {preview && <Dialog title={basename(preview.path)} close={() => setPreview(undefined)}>
      {isImage(preview)
        ? <img className="attachment-image-preview" src={`data:${preview.mime};base64,${preview.data}`} alt={basename(preview.path)} />
        : <pre className="attachment-preview">{preview.text}</pre>}
    </Dialog>}
  </div>
})

const FileCard = memo(function FileCard({ file, preview, remove }: {
  file: Attachment; preview: (file: Attachment) => void; remove?: (path: string) => void
}) {
  const size = useMemo(() => sizeOf(file), [file])
  const name = basename(file.path)
  const extension = file.mime?.split('/').at(-1)?.replace('jpeg', 'jpg').toUpperCase()
    || name.match(/\.([a-z0-9]{1,10})$/i)?.[1]?.toUpperCase() || 'Text'
  return <div className="attachment-card">
    <button type="button" className="attachment-open" title={file.path} aria-label={'Preview ' + name} onClick={() => preview(file)}>
      {isImage(file)
        ? <img className="attachment-thumb" src={`data:${file.mime};base64,${file.data}`} alt="" />
        : <Icon name="file" size={21} />}
      <span><strong>{name}</strong><small>{extension} · {size}</small></span>
    </button>
    {remove && <button type="button" className="icon" aria-label={'Remove ' + name} title="Remove attachment" onClick={() => remove(file.path)}><Icon name="close" size={14} /></button>}
  </div>
})
