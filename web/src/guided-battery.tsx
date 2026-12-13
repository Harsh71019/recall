import { useEffect, useRef, useState } from 'react'
import { AttentionContextFields, SavedTestContext, useTestContext, type TestContext } from './attention-context'
import Battery, { ScoreText, type Result } from './battery'
import { localDay } from './context-data'
import { request } from './journal'
import Vigilance, { type Session } from './vigilance'

type Run = {
  id: string
  context: TestContext
  completedStages: number
  completedAt: string | null
  endedAt: string | null
  vigilance: Session | null
  goNoGo: Result | null
  digitSpan: Result | null
}

const stages = ['3-minute vigilance', 'Go/No-Go', 'Digit span']
const weekdays = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun']

/** ISO weekday (1 = Monday) of a local YYYY-MM-DD day. */
function isoWeekday(day: string) {
  return ((new Date(day + 'T12:00:00').getDay() + 6) % 7) + 1
}

function BatteryDays({ days, onChange, disabled }: { days: number[]; onChange: (days: number[]) => void; disabled: boolean }) {
  return <fieldset className="battery-days" disabled={disabled}>
    <legend>Battery days</legend>
    {weekdays.map((label, index) => {
      const day = index + 1
      const on = days.includes(day)
      return <button type="button" key={label} className={on ? '' : 'secondary'} aria-pressed={on}
        disabled={on && days.length === 1}
        onClick={() => onChange(on ? days.filter(item => item !== day) : [...days, day].sort())}>{label}</button>
    })}
  </fieldset>
}

export default function GuidedBattery({ active, deviceId }: { active: boolean; deviceId: () => string }) {
  const [run, setRun] = useState<Run | null>()
  const [running, setRunning] = useState(false)
  const [pending, setPending] = useState(false)
  const [error, setError] = useState('')
  const [days, setDays] = useState<number[]>()
  const newId = useRef<string>(null)
  const open = Boolean(run && !run.completedAt && !run.endedAt)
  const testContext = useTestContext(active && !open)

  async function load() {
    const [latest, schedule] = await Promise.all([
      request<Run | null>('/attention/guided/latest/' + deviceId()),
      request<number[]>('/battery/schedule'),
    ])
    setRun(latest)
    setDays(schedule)
  }

  useEffect(() => {
    if (active) void runAction(load)
  }, [active])

  async function runAction(fn: () => Promise<void>) {
    setError('')
    setPending(true)
    try {
      await fn()
    } catch (error) {
      setError(error instanceof Error ? error.message : 'Could not update the daily battery.')
    } finally {
      setPending(false)
    }
  }

  function start() {
    void runAction(async () => {
      newId.current ??= crypto.randomUUID()
      const next = await request<Run>('/attention/guided', 'POST', {
        id: newId.current, deviceId: deviceId(), context: testContext.snapshot(),
      })
      setRun(next)
      newId.current = null
    })
  }

  const step = run && { id: run.id, context: run.context, onSaved: load, onRunning: setRunning }
  const today = run?.context.day === localDay()
  const restDay = days !== undefined && !days.includes(isoWeekday(localDay()))
  return <section hidden={!active} aria-labelledby="daily-battery-title">
    <div className="attention-panel guided-overview">
      <h2 id="daily-battery-title">Daily battery</h2>
      {error && <p role="alert">{error}</p>}
      <ol className="guided-stages">
        {stages.map((label, index) => <li key={label} data-completed={index < (run?.completedStages ?? 0)}
          aria-current={open && index === run?.completedStages ? 'step' : undefined}>{label}
          {index < (run?.completedStages ?? 0) && <span className="muted"> · Saved</span>}
        </li>)}
      </ol>
      {run && <p className="muted">{run.context.day} · {run.completedStages} of 3 saved
        {run.endedAt && ' · Ended early'}</p>}
      {run?.completedAt && <p role="status">Daily battery complete.</p>}
      {open && today && <p className="muted">Start the next test when you’re ready. Progress is saved between tests.</p>}
      {open && !today && <p>End this earlier battery to start today’s tests. Its saved results stay in your history.</p>}
      {!open && run !== undefined && restDay && !(run?.completedAt && today) &&
        <p className="muted">Rest day: no battery is planned today. You can still take one.</p>}
      {!open && run !== undefined && <>
        <AttentionContextFields form={testContext} id="guided-caffeine" />
        <div className="actions"><button disabled={pending || testContext.loading} onClick={start}>
          {run ? 'Start a new battery' : 'Start daily battery'}
        </button></div>
      </>}
      {open && <div className="actions"><button className="secondary" disabled={pending || running} onClick={() => void runAction(async () => {
        if (!run) return
        setRun(await request<Run>('/attention/guided/' + run.id + '/end', 'POST'))
      })}>End this battery</button></div>}
      {days && <BatteryDays days={days} disabled={pending} onChange={next => void runAction(async () => {
        setDays(await request<number[]>('/battery/schedule', 'PUT', { weekdays: next }))
      })} />}
      {run === undefined && <div className="actions"><button className="secondary" disabled={pending}
        onClick={() => void runAction(load)}>{pending ? 'Checking progress…' : 'Load daily battery'}</button></div>}
    </div>
    {open && today && run && step && <div className="guided-runner" key={run.id + ':' + run.completedStages}>
      {run.completedStages === 0 ? <Vigilance active={active} deviceId={deviceId} guided={step} />
        : <Battery active={active} deviceId={deviceId} guided={step} fixedProtocol={run.completedStages === 1 ? 'sart-v1' : 'digit-span-v1'} />}
    </div>}
    {run && run.completedStages > 0 && <div className="attention-history">
      <h2>Saved battery results</h2>
      <SavedTestContext value={run.context} />
      {run.vigilance && <p><strong>3-minute vigilance</strong> · {run.vigilance.lapses} lapses
        {' · '}{run.vigilance.falseStarts} false starts · {run.vigilance.meanInverseRt?.toFixed(2) ?? '—'} s⁻¹</p>}
      {run.goNoGo?.score && <div><strong>Go/No-Go</strong><ScoreText score={run.goNoGo.score} /></div>}
      {run.digitSpan?.score && <div><strong>Digit span</strong><ScoreText score={run.digitSpan.score} /></div>}
    </div>}
  </section>
}
