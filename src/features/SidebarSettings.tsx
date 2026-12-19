import { Icon } from '../components/Icon'
import type { Settings as Values, SidebarSection } from '../lib/model'
import { sidebarDefaults, sidebarHidden, sidebarItem, sidebarOrder } from '../lib/sidebar'

export function SidebarSettings({ values, change }: { values: Values; change: (patch: Partial<Values>) => void }) {
  const order = sidebarOrder(values)
  const hidden = new Set(sidebarHidden(values))

  function move(index: number, delta: number) {
    const target = index + delta
    if (target < 0 || target >= order.length) return
    const next = [...order]
    ;[next[index], next[target]] = [next[target], next[index]]
    change({ sidebarOrder: next })
  }

  function toggle(id: SidebarSection, visible: boolean) {
    const next = new Set(hidden)
    if (visible) next.delete(id)
    else next.add(id)
    change({ sidebarHidden: sidebarDefaults.filter(item => next.has(item)) })
  }

  return <div className="sidebar-settings">
    <p className="muted sidebar-settings-intro">Choose which destinations appear in the sidebar and use the arrows to change their order. Settings stays pinned to the bottom of the sidebar.</p>
    <div className="sidebar-custom-list">
      {order.map((id, index) => {
        const item = sidebarItem(id)
        const shown = !hidden.has(id)
        return <div className={'sidebar-custom-row' + (shown ? '' : ' is-hidden')} key={id}>
          <span className="sidebar-custom-icon"><Icon name={item.icon} size={16} /></span>
          <div className="sidebar-custom-label">
            <strong>{item.label}</strong>
            <small>{shown ? 'Shown in sidebar' : 'Hidden from sidebar'}</small>
          </div>
          <div className="sidebar-custom-actions">
            <button className="icon" title="Move up" aria-label={'Move ' + item.label + ' up'} disabled={index === 0} onClick={() => move(index, -1)}><Icon name="chevronUp" size={15} /></button>
            <button className="icon" title="Move down" aria-label={'Move ' + item.label + ' down'} disabled={index === order.length - 1} onClick={() => move(index, 1)}><Icon name="down" size={15} /></button>
            <input type="checkbox" className="switch" role="switch" aria-label={'Show ' + item.label + ' in sidebar'} checked={shown} onChange={event => toggle(id, event.target.checked)} />
          </div>
        </div>
      })}
    </div>
    <div className="actions sidebar-custom-reset">
      <button onClick={() => change({ sidebarOrder: sidebarDefaults, sidebarHidden: [] })}>Reset sidebar to default</button>
    </div>
  </div>
}
