import { selectedModel, providers } from '../lib/providers'
import { ModelPicker } from '../components/ModelPicker'
import { useEffect, useState, type ReactNode } from 'react'
import { Logo } from '../components/Icon'
import { baseSettings, type Settings as Values } from '../lib/model'
import { errorText, invoke, native, type CodexAccount } from '../lib/native'
import { SidebarSettings } from './SidebarSettings'
import { WarpSettings } from './WarpSettings'

type Account = 'opencode' | 'anthropic' | 'openai' | 'codex'
const accounts: { id: Account; title: string; detail: string }[] = [
  { id: 'opencode', title: 'OpenCode Console', detail: 'Optional Console API key for paid DeepSeek V4.1 Flash. The default Free model needs no account.' },
  { id: 'anthropic', title: 'Anthropic', detail: 'Anthropic API key for Claude chat.' },
  { id: 'codex', title: 'Codex', detail: 'Sign in to one or more Codex accounts. Switch manually, or let Snowman fall back automatically when a usage limit is reached.' },
  { id: 'openai', title: 'OpenAI API', detail: 'Separate API key for recorded dictation.' },
]
const categories = ['General', 'Appearance', 'Sidebar', 'AI and models', 'Accounts', 'WARP', 'Voice', 'Agent', 'Keyboard shortcuts', 'Advanced', 'About']
export function Settings({ values, change, area, setArea, onError }: { values: Values; change: (patch: Partial<Values>) => void; area: string; setArea: (area: string) => void; onError?: (error: unknown) => void }) {
  const [devices, setDevices] = useState<MediaDeviceInfo[]>([])
  const [info, setInfo] = useState<{ version: string; os: string; arch: string; database: string }>()
  useEffect(() => {
    if (native) void invoke('build_info', undefined).then(setInfo).catch(() => {})
    void navigator.mediaDevices?.enumerateDevices().then(list => setDevices(list.filter(device => device.kind === 'audioinput'))).catch(() => {})
  }, [])
  const content: Record<string, ReactNode> = {
    General: <>
      <Row label="Time format"><select value={String(values.hour12)} onChange={e => change({ hour12: e.target.value === 'true' })}><option value="false">24-hour</option><option value="true">12-hour</option></select></Row>
      <Row label="Show date"><Toggle checked={values.date} change={date => change({ date })} /></Row>
      {native && <Row label="Keep running on close" detail="Hide the main window and keep the island available if enabled. Reopen Snowman from the launcher or tray."><Toggle checked={values.background} change={background => change({ background })} /></Row>}
      {native && <Row label="Dynamic Island" detail="Keep a quick chat above your windows. Hides in fullscreen on Hyprland. Turning it off clears the chat."><Toggle checked={values.island} change={island => change({ island })} /></Row>}
    </>,
    Appearance: <>
      <Row label="Theme"><select value={values.theme} onChange={e => change({ theme: e.target.value as Values['theme'] })}><option value="system">Follow system</option><option value="light">Light</option><option value="dark">Dark</option></select></Row>
      <Row label="Accent color"><input type="color" value={values.accent} onChange={e => change({ accent: e.target.value })} /></Row>
      <Row label="Interface density"><select value={values.density} onChange={e => change({ density: e.target.value as Values['density'] })}><option value="comfortable">Comfortable</option><option value="compact">Compact</option></select></Row>
      <Row label="Interface font size"><Range min={12} max={19} value={values.size} change={size => change({ size })} /></Row>
      <Row label="Monospace font"><select value={values.mono} onChange={e => change({ mono: e.target.value })}><option value="system">System monospace</option><option>JetBrains Mono</option><option>Consolas</option><option>IBM Plex Mono</option></select></Row>
      <Row label="Sidebar width"><Range min={190} max={360} value={values.sidebar} change={sidebar => change({ sidebar })} /></Row>
      <h3>Ambient visuals</h3>
      <Row label="Snowfall" detail="Uses the system’s reduced-motion setting."><Toggle checked={values.ambient !== 'off'} change={enabled => change({ ambient: enabled ? 'light' : 'off' })} /></Row>
      <Row label="Effect"><select value={values.ambient} onChange={e => change({ ambient: e.target.value as Values['ambient'] })}><option value="off">Off</option><option value="light">Light snowfall</option><option value="soft">Soft snow</option><option value="winter">Winter ambience</option></select></Row>
      <Row label="Intensity"><Range min={5} max={95} value={values.intensity} change={intensity => change({ intensity })} /></Row>
      <Row label="Speed"><Range min={0.25} max={2} step={0.05} value={values.speed} change={speed => change({ speed })} /></Row>
      <Row label="Opacity"><Range min={0.05} max={0.65} step={0.01} value={values.opacity} change={opacity => change({ opacity })} /></Row>
    </>,
    Sidebar: <SidebarSettings values={values} change={change} />,
    'AI and models': <>
      <Row label="Chat model" detail="Browse all providers. Access and billing depend on the selected account.">
        <ModelPicker settings={values} change={change} configure={() => setArea('Accounts')} />
      </Row>
      <Row label="Provider" detail={values.model}>{providers[selectedModel(values)?.provider ?? 'opencode']}</Row>
      {!selectedModel(values) && <p>Choose a new model. This previous OpenCode selection is no longer offered.</p>}
      <div className="actions"><button onClick={() => change({ model: baseSettings.model, selection: undefined })}>Restore default model</button><button onClick={() => setArea('Accounts')}>Manage accounts</button></div>
    </>,
    Accounts: <>{accounts.map(account => <div className="account" key={account.id}>
      <Row label={account.title} detail={account.detail}>
        {account.id === 'codex' ? <span className="account-status">Multi-account</span> : null}
      </Row>
      {account.id === 'codex' ? <CodexAccounts onError={onError} /> : <AccountRow account={account} />}
    </div>)}</>,
    WARP: <WarpSettings onError={onError} embedded />,
    Voice: <>
      <Row label="Live dictation" detail="The waveform button captures the system microphone and transcribes each phrase with Handy’s local voice model. Pause and say “submit” to send, or stop to review your draft."><kbd>Ctrl Shift M</kbd></Row>
      <Row label="Other microphone button"><select value={values.voice} onChange={e => change({ voice: e.target.value as Values['voice'] })}><option value="off">Off</option><option value="handy">Handy · local model</option><option value="browser">Web Speech · realtime where supported</option></select></Row>
      <Row label="Recording microphone"><select value={values.microphone} onChange={e => change({ microphone: e.target.value })}><option value="">System default</option>{devices.filter(device => device.deviceId).map((device, i) => <option key={device.deviceId} value={device.deviceId}>{device.label || 'Microphone ' + (i + 1)}</option>)}</select></Row>
    </>,
    Agent: <>
      <Row label="Project tasks" detail="Run a supported local build, test, or Git task after native approval."><Toggle checked={values.allowTasks} change={allowTasks => change({ allowTasks })} /></Row>
      <Row label="Include project instruction files" detail="Send AGENTS.md or CLAUDE.md from the project root as lower-trust context."><Toggle checked={values.includeInstructions} change={includeInstructions => change({ includeInstructions })} /></Row>
    </>,
    'Keyboard shortcuts': <>{Object.entries({ 'Quit Snowman': 'Ctrl/⌘ Q', 'Command palette': 'Ctrl/⌘ K', 'New chat': 'Ctrl/⌘ N', 'Find conversations': 'Ctrl/⌘ F', 'Save document': 'Ctrl/⌘ S', 'Live dictation': 'Ctrl/⌘ Shift M', 'Send': 'Enter', 'Line break': 'Shift Enter' }).map(([action, shortcut]) => <Row key={action} label={action}><kbd>{shortcut}</kbd></Row>)}</>,
    Advanced: <Row label="Workspace database" detail={info?.database || 'Available in the desktop application'}><span>{info?.os}</span></Row>,
    About: <div className="about"><Logo size={54} /><h2>snowman</h2><p>{info?.version || '0.1.0'}{info ? ' · ' + info.os + ' · ' + info.arch : ''}</p><p>Built with Rust, Tauri, React, and SQLite.</p></div>,
  }
  return <div className="settings-layout"><aside className="settings-nav" aria-label="Settings categories">
    {categories.map(category => <button className={category === area ? 'nav selected' : 'nav'} key={category} onClick={() => setArea(category)}>{category}</button>)}
  </aside><section className="settings-body"><h2>{area}</h2>{content[area]}</section></div>
}
function Row({ label, detail, children }: { label: string; detail?: string; children: ReactNode }) {
  return <div className="setting-row"><div><strong>{label}</strong>{detail && <small>{detail}</small>}</div><div>{children}</div></div>
}
function Range({ min, max, step, value, change }: { min: number; max: number; step?: number; value: number; change: (n: number) => void }) {
  return <label className="range"><input aria-label="Adjust value" type="range" min={min} max={max} step={step} value={value} onChange={e => change(Number(e.target.value))} /><output>{value}</output></label>
}
function Toggle({ checked, change }: { checked: boolean; change: (value: boolean) => void }) {
  return <input type="checkbox" className="switch" role="switch" aria-label="Toggle setting" checked={checked} onChange={e => change(e.target.checked)} />
}
function AccountRow({ account }: { account: typeof accounts[number] }) {
  const [secret, setSecret] = useState('')
  const [status, setStatus] = useState(native ? 'Unchecked' : 'Desktop required')
  const [busy, setBusy] = useState(false)
  async function act(action: 'check' | 'connect' | 'disconnect') {
    if (busy) return
    setBusy(true)
    const entered = secret
    setSecret('')
    try {
      const provider = account.id
      if (action === 'check') {
        setStatus(await invoke('account_check', { provider }) ? 'Connected' : 'Disconnected')
      } else if (action === 'connect') {
        await invoke('account_connect', { provider, secret: entered })
        setStatus('Connected')
      } else {
        await invoke('account_disconnect', { provider })
        setStatus('Disconnected')
      }
    } catch (error) { setStatus(errorText(error)) }
    finally { setBusy(false) }
  }
  return <>
    <div className="actions">
      <span className="account-status" role="status">{busy ? 'Working…' : status}</span>
      <input type="password" aria-label={account.title + ' API key'} autoComplete="off" value={secret} onChange={e => setSecret(e.target.value)} placeholder="API key" />
      <button disabled={busy || !native || !secret.trim()} onClick={() => void act('connect')}>{status === 'Connected' ? 'Reconnect' : 'Connect'}</button>
      <button disabled={busy || !native} onClick={() => void act('check')}>Check status</button>
      <button disabled={busy || !native} onClick={() => void act('disconnect')}>Disconnect</button>
    </div>
  </>
}

function CodexAccounts({ onError }: { onError?: (error: unknown) => void }) {
  const [items, setItems] = useState<CodexAccount[]>([])
  const [label, setLabel] = useState('')
  const [busy, setBusy] = useState('')
  const [status, setStatus] = useState(native ? '' : 'Desktop required')
  const [error, setError] = useState('')
  useEffect(() => {
    if (!native) return
    void invoke('codex_accounts', undefined).then(setItems).catch(e => setError(errorText(e)))
  }, [])
  async function run(key: string, statusText: string, work: () => Promise<CodexAccount[]>) {
    if (busy) return
    setBusy(key); setStatus(statusText); setError('')
    try { setItems(await work()); setStatus('') }
    catch (e) { setError(errorText(e)); setStatus(''); onError?.(e) }
    finally { setBusy('') }
  }
  function add() {
    const name = label.trim()
    if (!name) { setError('Enter a label for the new Codex account.'); return }
    void run('add', 'Adding account…', async () => {
      const next = await invoke('codex_account_add', { label: name })
      setLabel('')
      return next
    })
  }
  return <div className="codex-accounts">
    {items.map(item => <div className={'codex-account' + (item.active ? ' is-active' : '')} key={item.id}>
      <div className="codex-account-head">
        <strong>{item.label}</strong>
        <span className="codex-account-meta">
          {item.active && <span className="badge">Active</span>}
          <span className={'badge ' + (item.connected ? 'is-ok' : 'is-off')}>{item.connected ? 'Signed in' : 'Signed out'}</span>
          {item.legacy && <span className="badge">Default profile</span>}
        </span>
      </div>
      <small>{item.legacy ? 'Uses the default Codex sign-in on this computer.' : 'Isolated Codex profile for this account.'}</small>
      <div className="actions">
        {!item.active && <button disabled={!!busy || !native} onClick={() => void run('select-' + item.id, 'Switching account…', () => invoke('codex_account_select', { id: item.id }))}>Use account</button>}
        <button disabled={!!busy || !native} onClick={() => void run('connect-' + item.id, 'Waiting for browser sign-in…', () => invoke('codex_account_connect', { id: item.id }))}>{item.connected ? 'Sign in again' : 'Sign in'}</button>
        {item.connected && <button disabled={!!busy || !native} onClick={() => void run('disconnect-' + item.id, 'Signing out…', () => invoke('codex_account_disconnect', { id: item.id }))}>Sign out</button>}
        {items.length > 1 && <button disabled={!!busy || !native} onClick={() => {
          if (!window.confirm('Remove ' + item.label + '? Its local Codex sign-in will be deleted.')) return
          void run('remove-' + item.id, 'Removing account…', () => invoke('codex_account_remove', { id: item.id }))
        }}>Remove</button>}
      </div>
    </div>)}
    <div className="codex-account-form">
      <input aria-label="New Codex account label" placeholder="Account label (e.g. Work, Personal)" maxLength={60} value={label} disabled={!!busy || !native}
        onChange={e => setLabel(e.target.value)} onKeyDown={e => { if (e.key === 'Enter') { e.preventDefault(); add() } }} />
      <button disabled={!!busy || !native || !label.trim()} onClick={add}>Add account</button>
    </div>
    {(busy || status || error) && <p className={'account-status' + (error ? ' is-error' : '')} role="status">{error || (busy ? status : '')}</p>}
    <small>Each account keeps its own Codex sign-in. When the active account reaches a usage limit, Snowman switches to the next signed-in account automatically.</small>
  </div>
}
