import { selectedModel, providers } from '../lib/providers'
import { ModelPicker } from '../components/ModelPicker'
import { useEffect, useState, type ReactNode } from 'react'
import { Logo } from '../components/Icon'
import { baseSettings, type Settings as Values } from '../lib/model'
import { errorText, invoke, native } from '../lib/native'

type Account = 'opencode' | 'anthropic' | 'openai' | 'codex'
const accounts: { id: Account; title: string; detail: string }[] = [
  { id: 'opencode', title: 'OpenCode Console', detail: 'Console API key for DeepSeek V4.1 Flash.' },
  { id: 'anthropic', title: 'Anthropic', detail: 'Anthropic API key for Claude chat.' },
  { id: 'codex', title: 'Codex', detail: 'Sign in through the Codex CLI to use GPT models.' },
  { id: 'openai', title: 'OpenAI API', detail: 'Separate API key for recorded dictation.' },
]
const categories = ['General', 'Appearance', 'AI and models', 'Accounts', 'Voice', 'Agent', 'Keyboard shortcuts', 'Advanced', 'About']
export function Settings({ values, change, area, setArea }: { values: Values; change: (patch: Partial<Values>) => void; area: string; setArea: (area: string) => void }) {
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
    'AI and models': <>
      <Row label="Chat model" detail="Browse all providers. Access and billing depend on the selected account.">
        <ModelPicker settings={values} change={change} configure={() => setArea('Accounts')} />
      </Row>
      <Row label="Provider" detail={values.model}>{providers[selectedModel(values)?.provider ?? 'opencode']}</Row>
      {!selectedModel(values) && <p>Choose a new model. This previous OpenCode selection is no longer offered.</p>}
      <div className="actions"><button onClick={() => change({ model: baseSettings.model, selection: undefined })}>Restore default model</button><button onClick={() => setArea('Accounts')}>Manage accounts</button></div>
    </>,
    Accounts: <>{accounts.map(account => <AccountRow key={account.id} account={account} />)}</>,
    Voice: <>
      <Row label="Transcription backend"><select value={values.voice} onChange={e => change({ voice: e.target.value as Values['voice'] })}><option value="off">Off</option><option value="browser">Web Speech · realtime where supported</option><option value="openai">OpenAI API · after recording</option></select></Row>
      <Row label="Recording microphone"><select value={values.microphone} onChange={e => change({ microphone: e.target.value })}><option value="">System default</option>{devices.filter(device => device.deviceId).map((device, i) => <option key={device.deviceId} value={device.deviceId}>{device.label || 'Microphone ' + (i + 1)}</option>)}</select></Row>
    </>,
    Agent: <>
      <Row label="Project tasks" detail="Run a supported local build, test, or Git task after native approval."><Toggle checked={values.allowTasks} change={allowTasks => change({ allowTasks })} /></Row>
      <Row label="Include project instruction files" detail="Send AGENTS.md or CLAUDE.md from the project root as lower-trust context."><Toggle checked={values.includeInstructions} change={includeInstructions => change({ includeInstructions })} /></Row>
    </>,
    'Keyboard shortcuts': <>{Object.entries({ 'Command palette': 'Ctrl/⌘ K', 'New chat': 'Ctrl/⌘ N', 'Find conversations': 'Ctrl/⌘ F', 'Save document': 'Ctrl/⌘ S', 'Toggle dictation': 'Ctrl/⌘ Shift M', 'Send': 'Enter', 'Line break': 'Shift Enter' }).map(([action, shortcut]) => <Row key={action} label={action}><kbd>{shortcut}</kbd></Row>)}</>,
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
  return <input type="checkbox" className="switch" aria-label="Toggle setting" checked={checked} onChange={e => change(e.target.checked)} />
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
      if (provider === 'codex') {
        const connected = await invoke('codex_account', { action })
        setStatus(connected ? 'Connected' : 'Signed out')
      } else if (action === 'check') {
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
  return <div className="account">
    <Row label={account.title} detail={account.detail}><span className="account-status" role="status">{busy ? 'Working…' : status}</span></Row>
    <div className="actions">
      {account.id !== 'codex' && <input type="password" aria-label={account.title + ' API key'} autoComplete="off" value={secret} onChange={e => setSecret(e.target.value)} placeholder="API key" />}
      <button disabled={busy || !native || (!secret.trim() && account.id !== 'codex')} onClick={() => void act('connect')}>{status === 'Connected' ? 'Reconnect' : 'Connect'}</button>
      <button disabled={busy || !native} onClick={() => void act('check')}>Check status</button>
      <button disabled={busy || !native} onClick={() => void act('disconnect')}>Disconnect</button>
    </div>
  </div>
}
