import { useState } from 'react'
import useSWR from 'swr'
import { invoke, errorText } from '../lib/native'
import { Icon } from './Icon'

export function ProjectFiles({ id, flush, attach }: {
  id: string; flush: () => Promise<void>; attach: (file: string) => void
}) {
  const [open, setOpen] = useState(false)
  const { data, error, isValidating, mutate } = useSWR(open ? ['project-files', id] : null,
    async () => {
      await flush()
      return invoke('list_files', { projectId: id, query: '' })
    }, { shouldRetryOnError: false, revalidateOnFocus: true })
  return <div className="context-group">
    <strong>Project files</strong>
    <button className="context-link" aria-expanded={open} onClick={() => setOpen(!open)}>
      <Icon name="clip" />Browse and attach<Icon name={open ? 'down' : 'chevron'} size={14} />
    </button>
    {open && <>
      {!data && !error && <small role="status" className="live-wait"><i className="live-dot" />Reading project files…</small>}
      {error && <small role="alert">{errorText(error)}</small>}
      {data && <div className="context-files" aria-busy={isValidating}>
        {!data.length && <small>No files found</small>}
        {data.map(file => <button key={file} title={file} onClick={() => attach(file)}>{file}</button>)}
      </div>}
      <button disabled={isValidating} onClick={() => void mutate()}>{isValidating ? 'Checking files…' : 'Refresh'}</button>
    </>}
  </div>
}
