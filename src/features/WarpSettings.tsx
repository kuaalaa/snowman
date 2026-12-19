import { useCallback, useEffect, useMemo, useState } from 'react'
import { Icon } from '../components/Icon'
import { errorText, invoke, native, type EgressProvider, type MullvadCatalog, type RotationOutcome, type WarpConfig, type WarpEvent, type WarpProbe, type WarpStatus } from '../lib/native'
import '../styles/warp.css'

const emptyConfig: WarpConfig = {
  enabled: true, autoRotate: true, routeFreeModel: true, provider: 'warp',
  proxyPort: 40000, mullvadPort: 40010, mullvadCountry: '', mullvadCity: '', mullvadServer: '',
  maxRotations: 3, resetRegistration: true, verifyIp: true, timeoutSecs: 45,
}

type WarpStage = {
  stage: string
  provider?: EgressProvider
  reason?: string
  attempt?: number
  attempts?: number
  maxRotations?: number
  success?: boolean
  oldIp?: string | null
  newIp?: string | null
  relay?: string | null
  message?: string
}

function when(ts: number) {
  return new Date(ts).toLocaleString(undefined, {
    month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit',
  })
}

function latency(ms: number) {
  if (!ms) return '—'
  if (ms < 1000) return Math.round(ms) + ' ms'
  return (ms / 1000).toFixed(ms < 10_000 ? 2 : 1) + ' s'
}

function providerLabel(provider: EgressProvider | undefined) {
  return provider === 'mullvad' ? 'Mullvad VPN' : 'Cloudflare WARP'
}

function providerShort(provider: EgressProvider | undefined) {
  return provider === 'mullvad' ? 'Mullvad' : 'WARP'
}

function canProbe(status: WarpStatus | undefined, config: WarpConfig | undefined) {
  if (!status?.available || !status.connected || !config || status.provider !== config.provider) return false
  if (config.provider === 'mullvad') return status.mode === 'socks5' && status.proxyPort === config.mullvadPort
  return status.mode === 'proxy' && status.proxyPort === config.proxyPort
}

export function WarpSettings({ onError, embedded = false }: { onError?: (error: unknown) => void; embedded?: boolean }) {
  const [config, setConfig] = useState<WarpConfig>()
  const [draft, setDraft] = useState<WarpConfig>(emptyConfig)
  const [status, setStatus] = useState<WarpStatus>()
  const [events, setEvents] = useState<WarpEvent[]>([])
  const [probe, setProbe] = useState<WarpProbe>()
  const [outcome, setOutcome] = useState<RotationOutcome>()
  const [busy, setBusy] = useState('')
  const [error, setError] = useState('')
  const [activity, setActivity] = useState('')
  const [notice, setNotice] = useState('')
  const [catalog, setCatalog] = useState<MullvadCatalog>()
  const [catalogLoading, setCatalogLoading] = useState(false)
  const [catalogError, setCatalogError] = useState('')

  const fail = useCallback((cause: unknown) => {
    setError(errorText(cause))
    onError?.(cause)
  }, [onError])

  const loadEvents = useCallback(async () => {
    if (!native) return
    try { setEvents(await invoke('warp_events', { limit: 30 })) } catch (cause) { fail(cause) }
  }, [fail])

  const loadCatalog = useCallback(async () => {
    if (!native) return
    setCatalogLoading(true)
    try {
      const next = await invoke('mullvad_relays', undefined)
      setCatalog(next)
      setCatalogError('')
    } catch (cause) {
      setCatalogError(errorText(cause))
    } finally {
      setCatalogLoading(false)
    }
  }, [])

  const safeProbe = useCallback(async () => {
    if (!native) return
    try {
      setProbe(await invoke('warp_probe', undefined))
    } catch (cause) {
      setProbe({ ip: null, viaProxy: true, error: errorText(cause), relay: null })
    }
  }, [])

  const refreshStatus = useCallback(async () => {
    if (!native) return undefined
    try {
      const next = await invoke('warp_status', undefined)
      setStatus(next)
      return next
    } catch (cause) {
      fail(cause)
      return undefined
    }
  }, [fail])

  const loadAll = useCallback(async () => {
    if (!native) return
    setBusy('loading')
    try {
      const [nextConfig, nextStatus, nextEvents] = await Promise.all([
        invoke('warp_config', undefined),
        invoke('warp_status', undefined),
        invoke('warp_events', { limit: 30 }),
      ])
      setConfig(nextConfig)
      setDraft(nextConfig)
      setStatus(nextStatus)
      setEvents(nextEvents)
      setError('')
      if (nextConfig.provider === 'mullvad') void loadCatalog()
      if (canProbe(nextStatus, nextConfig)) void safeProbe()
      else setProbe(undefined)
    } catch (cause) { fail(cause) }
    finally { setBusy('') }
  }, [fail, safeProbe, loadCatalog])

  useEffect(() => { void loadAll() }, [loadAll])

  // Never keep an old egress IP visible after the active route disconnects or leaves its proxy mode.
  useEffect(() => {
    if (!canProbe(status, config)) setProbe(undefined)
  }, [status, config])

  useEffect(() => {
    const listen = window.__TAURI__?.event?.listen
    if (!listen) return
    let disposed = false
    const stops: (() => void)[] = []
    const track = (promise: Promise<() => void>) => {
      void promise.then(fn => { if (disposed) fn(); else stops.push(fn) }).catch(() => {})
    }
    track(listen<WarpStage>('warp-status', ({ payload }) => {
      if (disposed) return
      const stageProvider = payload.provider ?? config?.provider
      const short = providerShort(stageProvider)
      if (payload.stage === 'rotating') {
        setActivity(`Rotating ${short} for free-limit retry (${payload.attempt ?? 1}/${payload.maxRotations ?? 1})…`)
      } else if (payload.stage === 'fallback') {
        setActivity(payload.message || 'Mullvad exits rate-limited — free-model traffic switched to Cloudflare WARP')
        void loadEvents()
      } else if (payload.stage === 'rotated') {
        setActivity(payload.success
          ? `Rotated ${short}${payload.relay ? ' via ' + payload.relay : ''}${payload.oldIp && payload.newIp ? ' · ' + payload.oldIp + ' → ' + payload.newIp : payload.newIp ? ' to ' + payload.newIp : payload.oldIp ? ' from ' + payload.oldIp : ''}`
          : `${short} rotation failed: ` + (payload.message || 'unknown error'))
        setOutcome({
          success: !!payload.success,
          attempts: payload.attempts ?? 1,
          oldIp: payload.oldIp ?? null,
          newIp: payload.newIp ?? null,
          durationMs: 0,
          message: payload.message ?? '',
          relay: payload.relay ?? null,
        })
        void refreshStatus().then(next => {
          if (disposed) return
          if (canProbe(next, config)) void safeProbe()
          else setProbe(undefined)
        })
        void loadEvents()
      }
    }))
    return () => { disposed = true; for (const stop of stops) stop() }
  }, [refreshStatus, loadEvents, safeProbe, config])

  const dirty = useMemo(() => !!config && JSON.stringify(config) !== JSON.stringify(draft), [config, draft])
  const update = (patch: Partial<WarpConfig>) => setDraft(previous => ({ ...previous, ...patch }))

  function chooseProvider(provider: EgressProvider) {
    if (draft.provider === provider) return
    update({ provider })
    if (provider === 'mullvad' && !catalog && !catalogLoading) void loadCatalog()
  }

  async function save() {
    if (busy) return
    setBusy('save'); setError(''); setNotice(''); setActivity('')
    try {
      const saved = await invoke('warp_save_config', { config: draft })
      setConfig(saved)
      setDraft(saved)
      setNotice(`${providerLabel(saved.provider)} settings saved`)
      if (saved.provider === 'mullvad' && !catalog) void loadCatalog()
      const next = await refreshStatus()
      if (canProbe(next, saved)) void safeProbe()
      else setProbe(undefined)
    } catch (cause) { fail(cause) }
    finally { setBusy('') }
  }

  async function act(name: 'connect' | 'disconnect' | 'rotate' | 'probe') {
    if (busy) return
    setBusy(name); setError(''); setNotice(''); setActivity('')
    try {
      if (name === 'connect') {
        const next = await invoke('warp_connect', undefined)
        setStatus(next)
        setNotice(next.connected
          ? next.provider === 'mullvad'
            ? `Mullvad route connected${next.relay ? ' via ' + next.relay : ''}${next.location ? ' (' + next.location + ')' : ''}`
            : 'Cloudflare WARP connected'
          : next.message || next.state)
        if (canProbe(next, config)) await safeProbe()
        else setProbe(undefined)
      } else if (name === 'disconnect') {
        setProbe(undefined)
        const next = await invoke('warp_disconnect', undefined)
        setStatus(next)
        setProbe(undefined)
        setNotice(next.provider === 'mullvad'
          ? 'Snowman Mullvad route stopped · Mullvad VPN stays connected'
          : next.connected ? next.message || next.state : 'Cloudflare WARP disconnected')
      } else if (name === 'rotate') {
        setProbe(undefined); setOutcome(undefined)
        const result = await invoke('warp_rotate', undefined)
        setOutcome(result)
        setNotice(result.success ? result.message : `${providerLabel(config?.provider)} rotation failed: ${result.message}`)
        const next = await refreshStatus()
        if (canProbe(next, config)) await safeProbe()
        else setProbe(undefined)
      } else {
        const result = await invoke('warp_probe', undefined)
        setProbe(result)
        setNotice(result.ip
          ? `Egress IP checked through ${config?.provider === 'mullvad' ? 'Mullvad' : 'WARP'}`
          : 'Egress IP stays hidden')
      }
      void loadEvents()
    } catch (cause) { fail(cause) }
    finally { setBusy('') }
  }

  const running = (key: string) => busy === key
  const provider = draft.provider
  const providerName = providerLabel(provider)
  const savedProvider = config?.provider ?? provider
  const statusProvider = status?.provider ?? savedProvider
  const statusName = providerLabel(statusProvider)
  const statusIsMullvad = statusProvider === 'mullvad'
  const shownIp = probe?.ip && probe.viaProxy ? probe.ip : null
  const checkReady = canProbe(status, config)
  const stateTitle = status
    ? (status.available ? (status.connected ? 'Connected' : status.state) : 'Unavailable')
    : `Checking ${statusName}…`
  const stateDetail = status
    ? status.available
      ? statusIsMullvad
        ? status.connected
          ? `SOCKS5 bridge${status.proxyPort ? ' · 127.0.0.1:' + status.proxyPort : ''}${status.relay ? ' · ' + status.relay : ''}${status.location ? ' · ' + status.location : ''}`
          : [status.state, status.message].filter(Boolean).join(' · ')
        : `${status.mode ? status.mode + ' mode' : 'Mode unknown'}${status.proxyPort ? ' · 127.0.0.1:' + status.proxyPort : ''}${status.reason ? ' · ' + status.reason : ''}`
      : status.message || (statusIsMullvad ? 'mullvad CLI is required on this machine.' : 'warp-cli is required on this machine.')
    : `Reading ${statusName} status…`
  const ipDetail = shownIp
    ? statusIsMullvad
      ? `Via Mullvad relay${probe?.relay ? ' · ' + probe.relay : ''}`
      : 'Via local WARP proxy'
    : !status
      ? `Waiting for ${statusName} status…`
      : !status.available
        ? status.message || `${statusName} is unavailable`
        : status.provider !== config?.provider
          ? `Hidden · ${providerLabel(status.provider)} route not active`
          : !status.connected
            ? statusIsMullvad ? `Hidden · ${status.state}` : 'Hidden · WARP disconnected'
            : statusIsMullvad
              ? !checkReady
                ? 'Hidden · proxy port mismatch'
                : 'Hidden until checked through Mullvad'
              : status.mode !== 'proxy'
                ? 'Hidden · requires Proxy mode'
                : !checkReady
                  ? 'Hidden · proxy port mismatch'
                  : 'Hidden until checked through WARP'

  const countries = catalog?.countries ?? []
  const selectedCountry = countries.find(country => country.countryCode === draft.mullvadCountry)
  const cities = selectedCountry?.cities ?? []
  const selectedCity = cities.find(city => city.cityCode === draft.mullvadCity)
  const relayChoices = (selectedCity ? selectedCity.relays : selectedCountry ? selectedCountry.cities.flatMap(city => city.relays) : [])
    .slice()
    .sort((left, right) => left.hostname.localeCompare(right.hostname))
  const knownServers = relayChoices.some(relay => relay.hostname === draft.mullvadServer)
  const mullvadStatus = status?.provider === 'mullvad' ? status : undefined
  const systemConnected = mullvadStatus?.systemConnected ?? catalog?.systemConnected ?? null
  const systemRelay = mullvadStatus?.systemRelay ?? catalog?.systemRelay ?? null
  const outcomeSummary = outcome
    ? outcome.success
      ? outcome.relay && !outcome.newIp
        ? `Switched to ${outcome.relay} in ${latency(outcome.durationMs)} (${outcome.attempts} attempt${outcome.attempts === 1 ? '' : 's'})`
        : `Rotated${outcome.oldIp ? ' ' + outcome.oldIp : ''}${outcome.newIp ? ' → ' + outcome.newIp : ''}${outcome.relay ? ' via ' + outcome.relay : ''} in ${latency(outcome.durationMs)} (${outcome.attempts} attempt${outcome.attempts === 1 ? '' : 's'})`
      : `Last rotation failed after ${outcome.attempts} attempt${outcome.attempts === 1 ? '' : 's'}: ${outcome.message}`
    : ''

  return <div className={embedded ? 'warp-settings is-embedded' : 'warp-settings'}>
    {!embedded && <header className="warp-head">
      <span className="warp-eyebrow"><Icon name="globe" size={14} />WARP / Mullvad egress</span>
      <h1>WARP settings</h1>
      <p className="muted">Route the free model through Cloudflare WARP or Mullvad VPN and rotate the egress IP when the free usage limit is reached.</p>
    </header>}

    {!native && <p className="warp-notice-box">Open the Snowman desktop application to control WARP and Mullvad egress.</p>}
    {error && <p className="warp-notice-box is-error">{error}</p>}

    <section className="warp-card">
      <div className="warp-connection">
        <div className={`warp-state ${status?.connected ? 'is-online' : status?.available ? 'is-idle' : 'is-offline'}`}>
          <span className="warp-state-icon"><Icon name={status?.connected ? 'wifi' : 'offline'} size={20} /></span>
          <div>
            <span className="warp-label">Connection · {statusName}</span>
            <strong>{stateTitle}</strong>
            <small>{stateDetail}</small>
          </div>
        </div>
        <div className="warp-egress">
          <span className="warp-label">Egress IP</span>
          <strong className="tabular">{shownIp ?? 'Hidden'}</strong>
          <small>{ipDetail}</small>
          {probe?.error && !shownIp && <small className="warp-egress-error">{probe.error}</small>}
        </div>
      </div>

      <div className="warp-actions">
        <button disabled={!native || !!busy || status?.connected} onClick={() => void act('connect')}><Icon name="wifi" size={14} />{running('connect') ? 'Connecting…' : 'Connect'}</button>
        <button disabled={!native || !!busy || (status ? !status.connected : true)} onClick={() => void act('disconnect')}><Icon name="offline" size={14} />{running('disconnect') ? 'Disconnecting…' : 'Disconnect'}</button>
        <button className="primary" disabled={!native || !!busy} onClick={() => void act('rotate')}><Icon name="refresh" size={14} />{running('rotate') ? 'Rotating…' : 'Rotate IP now'}</button>
        <button disabled={!native || !!busy || !checkReady} title={checkReady ? (statusIsMullvad ? 'Check the egress IP through the local Mullvad bridge' : 'Check the egress IP through the local WARP proxy') : (statusIsMullvad ? 'Connect Mullvad first' : 'Connect WARP in Proxy mode first')} onClick={() => void act('probe')}><Icon name="search" size={14} />{running('probe') ? 'Checking…' : 'Check IP'}</button>
      </div>

      {(activity || notice) && <div className="warp-feed" role="status">
        {activity && <p className="warp-activity"><Icon name="pulse" size={14} />{activity}</p>}
        {notice && <p className="warp-notice"><Icon name="check" size={14} />{notice}</p>}
      </div>}
    </section>

    <section className="warp-card">
      <header className="warp-card-head">
        <div>
          <h2>Rotation settings</h2>
          <p className="muted">Free-model traffic stays on the selected egress path. IP checks never fall back to a direct connection, and a stopped route leaves the egress IP hidden.</p>
        </div>
        {dirty && <span className="warp-unsaved">Unsaved changes</span>}
      </header>

      <div className="warp-provider">
        <div className="warp-provider-head">
          <div>
            <strong>Egress provider</strong>
            <small>Choose where Snowman routes the accountless free model. Paid Console models keep their normal connection.</small>
          </div>
        </div>
        <div className="warp-segmented" role="radiogroup" aria-label="Egress provider">
          <button type="button" role="radio" aria-checked={draft.provider === 'warp'} onClick={() => chooseProvider('warp')}>
            <Icon name="globe" size={16} />
            <span><strong>Cloudflare WARP</strong><small>Local WARP proxy · proxy mode</small></span>
          </button>
          <button type="button" role="radio" aria-checked={draft.provider === 'mullvad'} onClick={() => chooseProvider('mullvad')}>
            <Icon name="globe" size={16} />
            <span><strong>Mullvad VPN</strong><small>Snowman-only SOCKS5 relay bridge</small></span>
          </button>
        </div>
      </div>

      <div className="warp-options">
        <WarpToggle label={`Enable ${providerName} integration`} detail={`Allow Snowman to manage ${providerName} for free-model traffic.`} checked={draft.enabled} change={enabled => update({ enabled })} />
        <WarpToggle label="Route free model through selected VPN" detail={provider === 'mullvad' ? "Send the accountless OpenCode CLI through Snowman's local Mullvad SOCKS5 bridge." : 'Send the accountless OpenCode CLI through the local WARP proxy.'} checked={draft.routeFreeModel} disabled={!draft.enabled} change={routeFreeModel => update({ routeFreeModel })} />
        <WarpToggle label="Auto-rotate on usage limit" detail={provider === 'mullvad' ? "On a free usage limit, switch Snowman's Mullvad exit relay and retry the request automatically." : 'On a free usage limit, rotate the WARP egress IP and retry the request automatically.'} checked={draft.autoRotate} disabled={!draft.enabled} change={autoRotate => update({ autoRotate })} />
        {provider === 'warp' && <WarpToggle label="Reset WARP registration on rotate" detail="Recreate the WARP registration for a fresh tunnel identity. Slower, but more reliable for changing the egress IP." checked={draft.resetRegistration} disabled={!draft.enabled} change={resetRegistration => update({ resetRegistration })} />}
        <WarpToggle label="Verify egress IP changed" detail={provider === 'mullvad' ? 'Check the IP through the Mullvad bridge before and after switching relays and retry until it differs.' : 'Check the IP through the WARP proxy before and after rotation and retry until it differs.'} checked={draft.verifyIp} disabled={!draft.enabled} change={verifyIp => update({ verifyIp })} />
      </div>

      <div className="warp-fields">
        {provider === 'warp'
          ? <label className="warp-field">
              <span>Proxy port</span>
              <input type="number" min={1} max={65535} value={draft.proxyPort} onChange={event => update({ proxyPort: Number(event.target.value) })} />
              <small>Local WARP proxy port</small>
            </label>
          : <label className="warp-field">
              <span>Snowman proxy port</span>
              <input type="number" min={1} max={65535} value={draft.mullvadPort} onChange={event => update({ mullvadPort: Number(event.target.value) })} />
              <small>Local Mullvad bridge port</small>
            </label>}
        <label className="warp-field">
          <span>Max rotations per limit</span>
          <input type="number" min={0} max={10} value={draft.maxRotations} onChange={event => update({ maxRotations: Number(event.target.value) })} />
          <small>Between 0 and 10 attempts</small>
        </label>
        <label className="warp-field">
          <span>Timeout (seconds)</span>
          <input type="number" min={5} max={300} value={draft.timeoutSecs} onChange={event => update({ timeoutSecs: Number(event.target.value) })} />
          <small>Connection and rotation wait</small>
        </label>
      </div>

      {provider === 'mullvad' && <div className="warp-mullvad-panel">
        <div className="warp-mullvad-head">
          <div>
            <strong>Snowman exit location</strong>
            <small>Applies only to Snowman's loopback bridge. Changing this never alters your system-wide Mullvad relay location.</small>
          </div>
          <button type="button" disabled={catalogLoading} onClick={() => void loadCatalog()}><Icon name="refresh" size={13} />{catalogLoading ? 'Loading…' : 'Reload relays'}</button>
        </div>
        <div className="warp-fields warp-fields-mullvad">
          <label className="warp-field">
            <span>Country</span>
            <select value={draft.mullvadCountry} disabled={!catalog || catalogLoading} onChange={event => update({ mullvadCountry: event.target.value, mullvadCity: '', mullvadServer: '' })}>
              <option value="">{catalog ? 'Select country' : catalogLoading ? 'Loading relays…' : 'Relays unavailable'}</option>
              {countries.map(country => <option key={country.countryCode} value={country.countryCode}>{country.countryName}</option>)}
            </select>
            <small>Country for Snowman's exit relay</small>
          </label>
          <label className="warp-field">
            <span>City</span>
            <select value={draft.mullvadCity} disabled={!selectedCountry || catalogLoading} onChange={event => update({ mullvadCity: event.target.value, mullvadServer: '' })}>
              <option value="">Any city</option>
              {cities.map(city => <option key={city.cityCode} value={city.cityCode}>{city.cityName}</option>)}
            </select>
            <small>Leave on Any city to rotate across the country</small>
          </label>
          <label className="warp-field">
            <span>Server</span>
            <select value={draft.mullvadServer} disabled={!selectedCountry || catalogLoading} onChange={event => update({ mullvadServer: event.target.value })}>
              <option value="">Any relay in selection</option>
              {draft.mullvadServer && !knownServers && <option value={draft.mullvadServer}>{draft.mullvadServer}</option>}
              {relayChoices.map(relay => <option key={relay.hostname} value={relay.hostname}>{relay.hostname}{relay.ipv4 ? ' · ' + relay.ipv4 : ''}</option>)}
            </select>
            <small>Pin exact relay; set Any relay to rotate</small>
          </label>
        </div>
        {catalogError && <p className="warp-inline-error"><Icon name="close" size={13} /><span>{catalogError}</span></p>}
        {!draft.mullvadCountry && !catalogError && !catalogLoading && <p className="warp-mullvad-hint">Pick a country first. A pinned server stays fixed and must be cleared before rotation; Any relay lets rotation switch inside the selection.</p>}
        <p className="warp-mullvad-hint">OpenCode's free gateway can rate-limit Mullvad's shared SOCKS5 exit IPs. If the selected exit returns the free limit, Snowman retries once through the system connection, then rotates or falls back to Cloudflare WARP and logs it under Egress activity below.</p>
        <p className={'warp-mullvad-system' + (systemConnected === false ? ' is-offline' : '')}>
          <Icon name={systemConnected ? 'wifi' : 'offline'} size={14} />
          <span>{systemConnected === true
            ? `System Mullvad VPN is connected${systemRelay ? ' via ' + systemRelay : ''}. Snowman routes only its own bridge through the exit selected above.`
            : systemConnected === false
              ? 'System Mullvad VPN is disconnected. Connect brings the tunnel up without changing its configured location, then routes only Snowman through the exit selected above.'
              : 'Reload relays to read the system Mullvad status. Snowman never changes your system-wide Mullvad location.'}</span>
        </p>
      </div>}

      <div className="warp-save-row">
        <div className="actions">
          <button className="primary" disabled={!native || !!busy || !dirty} onClick={() => void save()}>{running('save') ? 'Saving…' : 'Save settings'}</button>
          <button disabled={!native || !!busy || !dirty} onClick={() => config && setDraft(config)}>Reset changes</button>
        </div>
        <small className="muted">{dirty ? 'Save to apply' : config ? 'Settings saved' : ''}</small>
      </div>
      <p className="warp-hint muted">{provider === 'mullvad'
        ? <>Free model requests route through <code>http://127.0.0.1:{draft.mullvadPort}</code> when Snowman's Mullvad bridge is connected. The system-wide Mullvad relay stays untouched; rotation switches only Snowman's SOCKS5 exit relay. Paid Console models keep their normal connection.</>
        : <>Free model requests route through <code>http://127.0.0.1:{draft.proxyPort}</code> when WARP is connected in Proxy mode. Paid Console models keep their normal connection. The proxy port is applied automatically on Connect, Rotate IP, and free-model requests.</>}</p>
    </section>

    <section className="warp-card">
      <header className="warp-card-head">
        <div>
          <h2>Egress activity</h2>
          <p className="muted">Recent connect, disconnect, manual rotation, and free-limit retry events stored locally.</p>
        </div>
      </header>
      {outcome && <p className={'warp-outcome ' + (outcome.success ? 'is-ok' : 'is-bad')}>
        <Icon name={outcome.success ? 'check' : 'close'} size={14} />
        {outcomeSummary}
      </p>}
      {events.length === 0
        ? <p className="warp-empty muted">No egress events recorded yet. Connect, rotate, or hit the free-model limit to see activity here.</p>
        : <div className="warp-table-scroll"><table className="warp-table">
          <thead><tr><th>When</th><th>Kind</th><th>Result</th><th>IP change</th><th className="num">Att.</th><th className="num">Time</th><th>Detail</th></tr></thead>
          <tbody>
            {events.slice(0, 15).map(event => <tr key={event.id}>
              <td className="nowrap">{when(event.ts)}</td>
              <td><strong>{event.kind}</strong>{event.reason && <small>{event.reason}</small>}</td>
              <td><span className={'warp-result ' + (event.success ? 'is-ok' : 'is-bad')}>{event.success ? 'ok' : 'failed'}</span></td>
              <td className="tabular nowrap">{event.oldIp && event.newIp ? `${event.oldIp} → ${event.newIp}` : event.newIp || '—'}</td>
              <td className="num tabular">{event.attempts}</td>
              <td className="num tabular">{latency(event.durationMs)}</td>
              <td className="warp-message" title={event.message ?? undefined}>{event.message || '—'}</td>
            </tr>)}
          </tbody>
        </table></div>}
      {events.length > 15 && <small className="muted warp-more">Showing 15 of {events.length} recent events.</small>}
    </section>
  </div>
}

function WarpToggle({ label, detail, checked, disabled, change }: { label: string; detail: string; checked: boolean; disabled?: boolean; change: (value: boolean) => void }) {
  return <div className="warp-toggle">
    <div className="warp-toggle-copy"><strong>{label}</strong><small>{detail}</small></div>
    <input type="checkbox" className="switch" role="switch" aria-label={label} checked={checked} disabled={disabled} onChange={event => change(event.target.checked)} />
  </div>
}
