import { useEffect, useState, type FormEvent } from 'react'
import IntegrationTokens from './integration-tokens'
import SpotlightCard from './components/react-bits/SpotlightCard'
import { contextForDay, effectiveContext, localDay, type DayContext } from './context-data'
import { request } from './journal'

const metricLabels: Record<string, [string, string]> = {
  sleepMinutes: ['Time asleep', ' min'], wakeAt: ['Sleep ended', ''],
  inBedMinutes: ['Time in bed', ' min'], awakeMinutes: ['Awake', ' min'],
  coreMinutes: ['Core stage', ' min'], deepMinutes: ['Deep stage', ' min'],
  remMinutes: ['REM stage', ' min'], exerciseMinutes: ['Exercise', ' min'],
  mindfulMinutes: ['Mindful time', ' min'], restingHeartRateBpm: ['Resting heart rate', ' bpm'],
  hrvSdnnMs: ['Heart-rate variability (SDNN)', ' ms'],
}

function numberField(value: FormDataEntryValue | null) {
  return typeof value === 'string' && value !== '' ? Number(value) : null
}

function optionalBoolean(value: FormDataEntryValue | null) {
  return value === 'yes' ? true : value === 'no' ? false : null
}

function booleanChoice(value: boolean | null | undefined) {
  return value == null ? '' : value ? 'yes' : 'no'
}

function timeOfDay(iso: string | null | undefined) {
  if (!iso) return ''
  const date = new Date(iso)
  return [date.getHours(), date.getMinutes()].map(part => String(part).padStart(2,'0')).join(':')
}

export default function DailyContext({ active }: { active: boolean }) {
  const [date, setDate] = useState(localDay)
  const [refreshVersion, setRefreshVersion] = useState(0)
  const [data, setData] = useState<DayContext>()
  const [pending, setPending] = useState(false)
  const [error, setError] = useState('')
  const [message, setMessage] = useState('')

  useEffect(() => {
    if (!active || !date) return
    let canceled = false
    setError('')
    setMessage('')
    contextForDay(date).then(next => {
      if (!canceled) setData(next)
    }).catch(error => {
      if (!canceled) setError(error.message)
    })
    return () => { canceled = true }
  }, [active, date, refreshVersion])

  const selected = data?.day === date ? data : undefined
  const manual = selected?.manual
  const effective = effectiveContext(selected)

  async function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (!selected) return
    setPending(true)
    setError('')
    setMessage('')
    const fields = new FormData(event.currentTarget)
    const waking = fields.get('wakeAt')
    const datetime = waking ? new Date(date + 'T' + waking).toISOString() : null
    try {
      const result = await request<DayContext>('/context/' + date, 'PUT', {
        revision: selected.revision,
        manual: {
          sleepMinutes: numberField(fields.get('sleepMinutes')),
          wakeAt: waking === timeOfDay(manual?.wakeAt) ? manual?.wakeAt ?? null : datetime,
          sleepQuality: fields.get('sleepQuality') || null,
          learningMinutes: numberField(fields.get('learningMinutes')),
          exerciseMinutes: numberField(fields.get('exerciseMinutes')),
          exerciseKind: String(fields.get('exerciseKind') ?? '').trim() || null,
          meditationMinutes: numberField(fields.get('meditationMinutes')),
          caffeineMg: numberField(fields.get('caffeineMg')),
          caffeineBeforeTest: optionalBoolean(fields.get('caffeineBeforeTest')),
          screenHeavy: optionalBoolean(fields.get('screenHeavy')),
          note: String(fields.get('note') ?? '').trim() || null,
        },
      })
      setData(result)
      setMessage('Daily context saved.')
    } catch (error) {
      setError(error instanceof Error ? error.message : 'Could not save daily context.')
    } finally {
      setPending(false)
    }
  }

  return <section id="context" hidden={!active} aria-labelledby="context-title">
    <div className="page-heading"><h1 id="context-title">Daily context</h1></div>
    <div className="health-date">
      <label htmlFor="context-date">Day</label>
      <input id="context-date" type="date" max={localDay()} value={date} disabled={pending}
        onChange={event => setDate(event.target.value)} />
      <button className="secondary" disabled={pending || !date}
        onClick={() => setRefreshVersion(version => version + 1)}>Refresh</button>
    </div>
    {error && <div className="recovery"><p role="alert">{error}</p></div>}
    {message && <p className="muted" role="status">{message}</p>}
    <fieldset className="practice-grid" disabled={pending}>
      <SpotlightCard className="review-card" spotlightColor="var(--accent)">
        <h2>Your log</h2>
        <p className="muted">Manual entries override imported estimates. Leave a field blank to use an available import.</p>
        {selected && <form key={selected.day + ':' + selected.revision} onSubmit={save}>
          <div className="fields">
            <label>Sleep (minutes)<input name="sleepMinutes" type="number" min="0" max="1440" step="any"
              defaultValue={manual?.sleepMinutes ?? ''} placeholder={effective.sleepMinutes?.toFixed(1)} /></label>
            <label>Wake time<input name="wakeAt" type="time" defaultValue={timeOfDay(manual?.wakeAt)} />
              {!manual?.wakeAt && effective.wakeAt && <small>Imported {timeOfDay(effective.wakeAt)}</small>}</label>
            <label>Sleep quality<select name="sleepQuality" defaultValue={manual?.sleepQuality ?? ''}>
              <option value="">Unknown</option><option value="poor">Poor</option><option value="fair">Fair</option><option value="good">Good</option>
            </select></label>
            <label>Exercise (minutes)<input name="exerciseMinutes" type="number" min="0" max="1440" step="any"
              defaultValue={manual?.exerciseMinutes ?? ''} placeholder={effective.exerciseMinutes?.toFixed(1)} /></label>
            <label>Learning minutes<input name="learningMinutes" type="number" min="0" max="1440" step="any"
              defaultValue={manual?.learningMinutes ?? ''} /><small>Enter 0 on a rest day. Leave blank to use timed logs.</small></label>
            <label>Exercise type<input name="exerciseKind" maxLength={100} defaultValue={manual?.exerciseKind ?? ''} placeholder={effective.exerciseKind || undefined} /></label>
            <label>Meditation (minutes)<input name="meditationMinutes" type="number" min="0" max="1440" step="any"
              defaultValue={manual?.meditationMinutes ?? ''} placeholder={effective.meditationMinutes?.toFixed(1)} /></label>
            <label>Caffeine (mg)<input name="caffeineMg" type="number" min="0" max="2000" step="any"
              defaultValue={manual?.caffeineMg ?? ''} /></label>
            <label>Caffeine before testing<select name="caffeineBeforeTest" defaultValue={booleanChoice(manual?.caffeineBeforeTest)}>
              <option value="">Unknown</option><option value="yes">Yes</option><option value="no">No</option>
            </select></label>
            <label>Screen-heavy day<select name="screenHeavy" defaultValue={booleanChoice(manual?.screenHeavy)}>
              <option value="">Unknown</option><option value="yes">Yes</option><option value="no">No</option>
            </select></label>
          </div>
          <label htmlFor="context-note">Note <small>Optional</small></label>
          <textarea id="context-note" name="note" maxLength={2000} rows={3} defaultValue={manual?.note ?? ''} />
          <div className="actions"><button>Save context</button></div>
        </form>}
      </SpotlightCard>
      <SpotlightCard className="review-card" spotlightColor="var(--accent)">
        <h2>Imported estimates</h2>
        {selected && !selected.imported.length && !selected.workouts.length && <p className="muted">No imports for this day.</p>}
        {selected?.timedMeditationMinutes != null && <p className="muted">
          Recall timer: {selected.timedMeditationMinutes.toFixed(1)} min. Used when no manual or imported mindful time is available.
        </p>}
        {selected && <dl className="context-metrics">
          {selected.imported.map(item => {
            const [label, unit] = metricLabels[item.metric] ?? [item.metric, '']
            return <div key={item.metric}>
              <dt>{label} <small>{item.source === 'health-auto-export' ? 'Health Auto Export' : 'Apple Health'}</small></dt><dd>{typeof item.value === 'number'
                ? Math.round(item.value * 10) / 10 + unit : timeOfDay(item.value)}</dd>
            </div>
          })}
          {selected.workouts.map(item => <div key={item.id}>
            <dt>{item.kind}</dt><dd>{Math.round(item.durationSeconds / 60)} min</dd>
          </div>)}
        </dl>}
        <IntegrationTokens active={active} scope="apple-health" />
      </SpotlightCard>
    </fieldset>
  </section>
}
