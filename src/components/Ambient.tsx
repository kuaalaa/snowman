import { useEffect, useState, type CSSProperties } from 'react'
import type { Settings } from '../lib/model'

const particles = Array.from({ length: 65 }, (_, i) => {
  const sample = (n: number) => ((i * n + 19) % 113) / 113
  return { x: sample(37), delay: sample(49), size: sample(79), speed: sample(31), drift: sample(11) }
})

export function Ambient({ settings }: { settings: Settings }) {
  const [visible, setVisible] = useState(!document.hidden)
  useEffect(() => {
    const change = () => setVisible(!document.hidden)
    document.addEventListener('visibilitychange', change)
    return () => document.removeEventListener('visibilitychange', change)
  }, [])
  if (settings.ambient === 'off' || !visible) return null
  const density = { light: 0.32, soft: 0.53, winter: 0.65 }[settings.ambient]
  return <div aria-hidden="true" className={'ambient ambient-' + settings.ambient} style={{ opacity: settings.opacity }}>
    {particles.slice(0, 3 + Math.round(settings.intensity * density)).map((p, i) => {
      const seconds = (18 + p.speed * 22) / settings.speed
      return <span key={i} className={i % 7 === 0 ? 'flake' : 'particle'} style={{
        left: p.x * 100 + '%', width: 2 + p.size * 4, height: 2 + p.size * 4,
        animationDuration: seconds + 's', animationDelay: -seconds * p.delay + 's',
        '--drift': (p.drift - 0.5) * 90 + 'px', opacity: 0.2 + p.size * 0.7,
      } as CSSProperties}>{i % 7 === 0 ? '✳' : ''}</span>
    })}
  </div>
}
