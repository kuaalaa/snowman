import { useEffect, useState } from 'react'
import { Icon } from '../components/Icon'
import { errorText, native } from '../lib/native'
import '../styles/plugins.css'

type Plugin = {
  id: string
  name: string
  description: string
  marketplace: string
  installed: boolean
  enabled: boolean
  category: string
}
type Catalog = { account: string; accountId: string; plugins: Plugin[] }

export function Plugins() {
  const [catalog, setCatalog] = useState<Catalog>()
  const [query, setQuery] = useState('')
  const [installed, setInstalled] = useState(false)
  const [category, setCategory] = useState('All')
  const [pending, setPending] = useState('')
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')

  async function load() {
    if (!window.__TAURI__) return
    setPending('catalog')
    setError('')
    try {
      setCatalog(await window.__TAURI__.core.invoke<Catalog>('codex_plugins'))
    } catch (e) { setError(errorText(e)) }
    finally { setPending('') }
  }

  useEffect(() => {
    void load()
    const subscription = window.__TAURI__?.event?.listen('codex-account-changed', () => { setCatalog(undefined); void load() })
    return () => { void subscription?.then(remove => remove()) }
  }, [])

  async function change(plugin: Plugin, action: 'install' | 'uninstall' | 'enable' | 'disable') {
    if (!window.__TAURI__ || !catalog || pending) return
    if (action === 'install' && !window.confirm('Install ' + plugin.name + ' from ' + plugin.marketplace + '? Plugins may include additional tools and instructions. Only install plugins you trust.')) return
    if (action === 'uninstall' && !window.confirm('Uninstall ' + plugin.name + '?')) return
    setPending(plugin.id)
    setError('')
    setNotice('')
    try {
      const result = await window.__TAURI__.core.invoke<Catalog>('codex_plugin_change', { accountId: catalog.accountId, pluginId: plugin.id, marketplace: plugin.marketplace, action })
      setCatalog(result)
      setNotice(plugin.name + ' ' + ({ install: 'installed', uninstall: 'uninstalled', enable: 'enabled', disable: 'disabled' })[action] + '.')
    } catch (e) { setError(errorText(e)) }
    finally { setPending('') }
  }

  const plugins = catalog?.plugins ?? []
  const categories = ['All', ...new Set(plugins.map(p => p.category).filter(Boolean))]
  const needle = query.trim().toLowerCase()
  const results = plugins.filter(p => (!installed || p.installed) && (category === 'All' || p.category === category) && [p.name, p.description, p.marketplace, p.category].join(' ').toLowerCase().includes(needle))
  const count = plugins.filter(p => p.installed).length

  return <section className="page plugin-page">
    <header className="page-title"><div><h1>Plugins</h1><p className="muted">Discover tools and skills for Codex.</p></div>
      <button className="inline" disabled={!!pending || !native} onClick={() => void load()}><Icon name="refresh" size={15} />Refresh</button>
    </header>
    {catalog && <div className="plugin-account"><Icon name="layers" size={15} />{catalog.account}<span>{count} installed</span></div>}
    <div className="plugin-toolbar">
      <label className="plugin-search"><Icon name="search" size={16} /><input aria-label="Search plugins" placeholder="Search plugins…" value={query} onChange={e => setQuery(e.target.value)} /></label>
      <select aria-label="Plugin category" value={category} onChange={e => setCategory(e.target.value)}>{categories.map(c => <option key={c}>{c}</option>)}</select>
    </div>
    <div className="plugin-tabs" role="group" aria-label="Plugin filter">
      <button aria-pressed={!installed} onClick={() => setInstalled(false)}>Discover</button>
      <button aria-pressed={installed} onClick={() => setInstalled(true)}>Installed <small>{count}</small></button>
    </div>
    {!native && <p className="plugin-feedback">Open Snowman desktop to manage Codex plugins.</p>}
    {error && <div className="plugin-feedback" role="alert">{error}<button disabled={!!pending} onClick={() => void load()}>Try again</button></div>}
    {notice && <p className="plugin-feedback" role="status">{notice}</p>}
    {pending === 'catalog' && <p className="live-wait" role="status"><i className="live-dot" />Loading Codex marketplaces…</p>}
    {!pending && catalog && !results.length && <div className="empty-small"><Icon name="extension" size={30} /><p>{query || category !== 'All' ? 'No matching plugins.' : installed ? 'No plugins installed yet.' : 'No plugins were returned by your Codex marketplaces.'}</p>{installed && <button onClick={() => setInstalled(false)}>Discover plugins</button>}</div>}
    <div className="plugin-grid">{results.map(plugin => <article className="plugin-card" key={plugin.marketplace + ':' + plugin.id}>
      <header><span className="plugin-symbol"><Icon name="extension" size={22} /></span><div><h2>{plugin.name}</h2><small>{plugin.marketplace}</small></div></header>
      <p>{plugin.description || 'No description available.'}</p>
      <footer>{plugin.category && <span className="badge">{plugin.category}</span>}
        <div className="actions">
          {pending === plugin.id ? <span className="live-wait"><i className="live-dot" />Updating…</span> : plugin.installed ? <>
            <label className="inline"><input className="switch" type="checkbox" aria-label={'Enable ' + plugin.name} checked={plugin.enabled} disabled={!!pending} onChange={e => void change(plugin, e.target.checked ? 'enable' : 'disable')} /></label>
            <button disabled={!!pending} onClick={() => void change(plugin, 'uninstall')}>Uninstall</button>
          </> : <button className="primary inline" disabled={!!pending} onClick={() => void change(plugin, 'install')}><Icon name="plus" size={14} />Install</button>}
        </div>
      </footer>
    </article>)}</div>
  </section>
}
