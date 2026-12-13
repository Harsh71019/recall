import { useEffect, useState } from 'react'
import { contextForDay, effectiveContext, localDay, type DayContext } from './context-data'

export type TestContext = {
  day: string
  startedAt: string
  wakeAt: string | null
  sleepMinutes: number | null
  caffeineBeforeTest: boolean | null
  stableReference?: boolean
  localOffsetMinutes?: number | null
  exerciseMinutes?: number | null
}

export function useTestContext(active: boolean) {
  const [daily, setDaily] = useState<DayContext>()
  const [override, setOverride] = useState<string>()
  const [stableReference, setStableReference] = useState(false)
  const [loading, setLoading] = useState(false)
  const [unavailable, setUnavailable] = useState(false)

  useEffect(() => {
    if (!active) return
    let canceled = false
    setLoading(true)
    setUnavailable(false)
    setOverride(undefined)
    setStableReference(false)
    contextForDay().then(result => {
      if (!canceled) setDaily(result)
    }).catch(() => {
      if (!canceled) {
        setDaily(undefined)
        setUnavailable(true)
      }
    }).finally(() => {
      if (!canceled) setLoading(false)
    })
    return () => { canceled = true }
  }, [active])

  const context = effectiveContext(daily?.day === localDay() ? daily : undefined)
  const choice = override ?? (context.caffeineBeforeTest === null ? '' : context.caffeineBeforeTest ? 'yes' : 'no')

  function snapshot(): TestContext {
    const started = new Date()
    const day = localDay(started)
    const values = effectiveContext(daily?.day === day ? daily : undefined)
    const wakeTime = values.wakeAt ? Date.parse(values.wakeAt) : NaN
    const elapsed = started.getTime() - wakeTime
    return {
      day, startedAt: started.toISOString(), sleepMinutes: values.sleepMinutes,
      localOffsetMinutes: -started.getTimezoneOffset(),
      stableReference,
      exerciseMinutes: values.exerciseMinutes == null ? null : Math.min(values.exerciseMinutes, 1440),
      wakeAt: elapsed >= 0 && elapsed <= 2 * 86400_000 ? values.wakeAt : null,
      caffeineBeforeTest: choice === 'yes' ? true : choice === 'no' ? false : null,
    }
  }

  return { context, choice, setOverride, snapshot, loading, unavailable, stableReference, setStableReference }
}

export function AttentionContextFields({ form, id }: { form: ReturnType<typeof useTestContext>; id: string }) {
  const sleep = form.context.sleepMinutes
  const wake = form.context.wakeAt
  const exercise = form.context.exerciseMinutes
  return <>
    <label htmlFor={id}>Caffeine before this test</label>
    <select id={id} value={form.choice} onChange={event => form.setOverride(event.target.value)}>
      <option value="">Unknown</option><option value="no">No</option><option value="yes">Yes</option>
    </select>
    <p className="muted">{form.unavailable ? 'Daily context is unavailable. Your caffeine selection will still be saved.'
      : [sleep === null ? 'Sleep unknown' : Math.round(sleep) + ' min sleep',
        wake === null ? 'Wake time unknown' : 'Wake time ' + new Date(wake).toLocaleTimeString([], {hour:'numeric', minute:'2-digit'}),
        exercise === null ? 'Exercise unknown' : Math.round(exercise) + ' min exercise logged'].join(' · ')}</p>
    <label className="analysis-toggle">
      <input type="checkbox" checked={form.stableReference}
        onChange={event => form.setStableReference(event.target.checked)} />
      Stable reference session
    </label>
    {form.stableReference && <p className="muted">Use your usual setup and routine. Reference sessions use known caffeine status, at least six hours of logged sleep, and a start 30–90 minutes after waking.</p>}
  </>
}

export function SavedTestContext({ value }: { value: TestContext | null | undefined }) {
  if (!value) return null
  const wake = value.wakeAt && Math.floor((Date.parse(value.startedAt) - Date.parse(value.wakeAt)) / 60000)
  return <span className="muted">
    {value.sleepMinutes === null ? 'Sleep unknown' : Math.round(value.sleepMinutes) + ' min sleep'}
    {typeof wake === 'number' && ' · ' + wake + ' min since waking'}
    {value.stableReference && ' · Stable reference'}
    {' · '}{value.caffeineBeforeTest === null ? 'Caffeine unknown'
      : value.caffeineBeforeTest ? 'Caffeine before test' : 'No caffeine before test'}
  </span>
}
