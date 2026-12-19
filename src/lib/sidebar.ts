import type { Settings, SidebarSection } from './model'

export type SidebarItem = { id: SidebarSection; label: string; icon: string }

export const sidebarItems: SidebarItem[] = [
  { id: 'WARP', label: 'WARP', icon: 'globe' },
  { id: 'Projects', label: 'Projects', icon: 'folder' },
  { id: 'Documents', label: 'Documents', icon: 'file' },
  { id: 'System prompts', label: 'System prompts', icon: 'prompt' },
  { id: 'Skills', label: 'Skills', icon: 'skill' },
  { id: 'Plugins', label: 'Plugins', icon: 'layers' },
  { id: 'Jailbreaks', label: 'Jailbreaks', icon: 'unlock' },
  { id: 'Extensions', label: 'Extensions', icon: 'extension' },
]

export const sidebarDefaults: SidebarSection[] = sidebarItems.map(item => item.id)
const byId = new Map(sidebarItems.map(item => [item.id, item]))
const known = new Set<SidebarSection>(sidebarDefaults)

export function sidebarItem(id: SidebarSection): SidebarItem {
  return byId.get(id) ?? { id, label: id, icon: 'file' }
}

export function sidebarOrder(settings: Pick<Settings, 'sidebarOrder'>): SidebarSection[] {
  const order: SidebarSection[] = []
  for (const id of settings.sidebarOrder || []) {
    if (known.has(id) && !order.includes(id)) order.push(id)
  }
  for (const id of sidebarDefaults) {
    if (!order.includes(id)) order.push(id)
  }
  return order
}

export function sidebarHidden(settings: Pick<Settings, 'sidebarHidden'>): SidebarSection[] {
  const hidden = new Set<SidebarSection>()
  for (const id of settings.sidebarHidden || []) {
    if (known.has(id)) hidden.add(id)
  }
  return sidebarDefaults.filter(id => hidden.has(id))
}

export function visibleSidebarItems(settings: Pick<Settings, 'sidebarOrder' | 'sidebarHidden'>): SidebarItem[] {
  const hidden = new Set(sidebarHidden(settings))
  return sidebarOrder(settings)
    .filter(id => !hidden.has(id))
    .map(sidebarItem)
}
