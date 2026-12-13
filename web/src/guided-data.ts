import type { TestContext } from './attention-context'
import { localDay } from './context-data'

export type GuidedStep = {
  id: string
  context: TestContext
  onSaved: () => Promise<void>
  onRunning: (running: boolean) => void
}

export function stageContext(step: GuidedStep): TestContext {
  const now = new Date()
  if (localDay(now) !== step.context.day) throw new Error('Start a new daily battery for today.')
  return { ...step.context, startedAt: now.toISOString(), localOffsetMinutes: -now.getTimezoneOffset() }
}

export function stageDraft<T>(step: GuidedStep | undefined, protocol: string): T | undefined {
  if (!step) return undefined
  try {
    const raw = sessionStorage.getItem(`recall.battery.${step.id}.${protocol}`)
    return raw ? JSON.parse(raw) as T : undefined
  } catch {
    return undefined
  }
}

export function saveStageDraft(step: GuidedStep | undefined, protocol: string, draft?: unknown) {
  if (!step) return
  const key = `recall.battery.${step.id}.${protocol}`
  try {
    if (draft === undefined) sessionStorage.removeItem(key)
    else sessionStorage.setItem(key, JSON.stringify(draft))
  } catch {
    // The current screen can still retry saving if browser storage is unavailable.
  }
}
