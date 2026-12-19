import type { Jailbreak } from './model'
import type { Model } from './providers'

export function modelKey(model: Pick<Model, 'provider' | 'id'>): string {
  return model.provider + ':' + model.id
}

export function assignedJailbreak(jailbreaks: Jailbreak[] | undefined, model: Model | undefined): Jailbreak | undefined {
  if (!model || !jailbreaks?.length) return undefined
  const key = modelKey(model)
  return jailbreaks.find(item => item.text?.trim() && item.models?.includes(key))
}
