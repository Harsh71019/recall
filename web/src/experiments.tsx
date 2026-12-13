import { useEffect, useState, type FormEvent } from 'react'
import SpotlightCard from './components/react-bits/SpotlightCard'
import { request } from './journal'

type Condition = { label: string; instructions: string }
type Metric = { kind: 'completion' } | { kind: 'numeric'; label: string; unit: string }
type Protocol = {
  startDay: string; phaseDays: number; washoutDays: number
  conditionA: Condition; conditionB: Condition; taskPlan: string; metric: Metric
}
type Experiment = { id: string; title: string; completionRule: string; pairCount: number; protocol: Protocol | null }
type Session = {
  seq: number; condition: string; scheduledDay: string | null; task: string | null
  outcome: string | null; measuredValue: number | null; resumptionSeconds: number | null
}
type Outcomes = {
  scoredDays: number; completions: number; mean: number | null
  resumptionObservations: number; meanResumptionSeconds: number | null
}
type Order = { pairs: number; meanDifference: number | null }
type Detail = {
  experiment: Experiment
  completedSessions: number
  totalSessions: number
  history: Session[]
  next: {
    seq: number; task: string | null; condition: string | null; scheduledDay: string | null
    phaseDay: number; available: boolean; overdue: boolean; washout: boolean
  } | null
  summary: {
    completePairs: number; skippedPairs: number
    pairedDifference: number | null; exactP: number | null
    exactInterval95: [number | null, number | null] | null
    pairedBlockInterval95: [number, number] | null
    conditionA: Outcomes; conditionB: Outcomes
    washoutSessions: number; skippedSessions: number
    aFirst: Order; bFirst: Order
  } | null
}

const legacyProtocol = {
  conditionA: { label: 'Breath practice', instructions: 'Spend five minutes noticing and returning to your breath.' },
  conditionB: { label: 'Quiet sitting', instructions: 'Spend five minutes sitting quietly.' },
}

function localDay(date = new Date()) {
  const offset = date.getTimezoneOffset() * 60_000
  return new Date(date.getTime() - offset).toISOString().slice(0, 10)
}

function conditionFor(experiment: Experiment, condition: string): Condition {
  const source = experiment.protocol ?? legacyProtocol
  return condition === 'a' || condition === 'breath' ? source.conditionA : source.conditionB
}

function format(value: number | null | undefined, metric: Metric, signed = false) {
  if (value === null || value === undefined) return '—'
  const sign = signed && value > 0 ? '+' : ''
  if (metric.kind === 'completion') return `${sign}${(value * 100).toFixed(1)}${signed ? ' points' : '%'}`
  return `${sign}${value.toPrecision(3)} ${metric.unit}`
}

export default function Experiments({ active }: { active: boolean }) {
  const [items, setItems] = useState<Experiment[]>([])
  const [detail, setDetail] = useState<Detail>()
  const [error, setError] = useState('')
  const [pending, setPending] = useState(false)
  const [metricKind, setMetricKind] = useState<Metric['kind']>('completion')
  const path = detail && '/experiments/' + detail.experiment.id
  const session = detail?.next
  const metric: Metric = detail?.experiment.protocol?.metric ?? { kind: 'completion' }

  useEffect(() => {
    if (active) {
      request<Experiment[]>('/experiments').then(setItems).catch(error => setError(error.message))
    }
  }, [active])

  async function show(next: Detail) {
    // Days that passed without a recorded outcome count as skipped, as registered.
    setDetail(next.next?.overdue ? await request<Detail>(`/experiments/${next.experiment.id}/advance`, 'POST') : next)
  }

  async function run(action: () => Promise<void>) {
    setPending(true)
    setError('')
    try {
      await action()
    } catch (error) {
      setError(error instanceof Error ? error.message : 'Could not update the experiment.')
    } finally {
      setPending(false)
    }
  }

  function create(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const form = event.currentTarget
    const field = (name: string) => String(new FormData(form).get(name) ?? '')
    const protocol: Protocol = {
      startDay: field('startDay'),
      phaseDays: Number(field('phaseDays')),
      washoutDays: Number(field('washoutDays')),
      conditionA: { label: field('aLabel'), instructions: field('aInstructions') },
      conditionB: { label: field('bLabel'), instructions: field('bInstructions') },
      taskPlan: field('taskPlan'),
      metric: metricKind === 'numeric'
        ? { kind: 'numeric', label: field('metricLabel'), unit: field('metricUnit') }
        : { kind: 'completion' },
    }
    void run(async () => {
      const created = await request<Detail>('/experiments', 'POST', {
        clientId: crypto.randomUUID(),
        title: field('title'),
        completionRule: field('completionRule'),
        pairCount: Number(field('pairCount')),
        protocol,
      })
      await show(created)
      setItems(current => [created.experiment, ...current])
      form.reset()
    })
  }

  function lockTask(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (!session || !path) return
    const task = new FormData(event.currentTarget).get('task')
    void run(async () => setDetail(await request<Detail>(`${path}/sessions/${session.seq}/task`, 'PUT', { task })))
  }

  function record(outcome: 'complete' | 'incomplete' | 'skipped' | 'measured', form?: HTMLFormElement) {
    if (!session || !path) return
    const data = form ? new FormData(form) : undefined
    const resumption = String(data?.get('resumption') ?? '')
    const value = String(data?.get('value') ?? '')
    if (outcome === 'measured' && value === '') {
      setError('Enter the measured value.')
      return
    }
    void run(async () => setDetail(await request<Detail>(`${path}/sessions/${session.seq}/outcome`, 'PUT', {
      outcome,
      value: outcome === 'measured' ? Number(value) : null,
      resumptionSeconds: outcome !== 'skipped' && resumption !== '' ? Math.round(Number(resumption)) : null,
    })))
  }

  function outcomeForm(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const submitter = (event.nativeEvent as SubmitEvent).submitter as HTMLButtonElement | null
    record((submitter?.value ?? 'measured') as Parameters<typeof record>[0], event.currentTarget)
  }

  function renderSession() {
    if (!detail || !session) return null
    const protocol = detail.experiment.protocol
    if (!session.available) {
      return <p className="muted">Next session is scheduled for {session.scheduledDay}. Come back on that day to choose its task.</p>
    }
    const phaseNote = protocol && <p className="muted">
      Phase day {session.phaseDay} of {protocol.phaseDays}{session.washout ? ' · washout day, recorded but excluded from analysis' : ''}
    </p>
    if (!session.task) {
      return <form key={session.seq} onSubmit={lockTask} className="session-task">
        {phaseNote}
        {protocol && <p className="muted">Task plan: {protocol.taskPlan}</p>}
        <label htmlFor="experiment-task">Choose today’s task before seeing the assignment</label>
        <input id="experiment-task" name="task" required maxLength={500} />
        <div className="actions">
          <button>Lock task and reveal assignment</button>
          {session.scheduledDay && <button type="button" className="secondary" onClick={() => record('skipped')}>Skip today</button>}
        </div>
      </form>
    }
    const condition = session.condition ? conditionFor(detail.experiment, session.condition) : null
    return <form key={session.seq} onSubmit={outcomeForm} className="session-task">
      {phaseNote}
      <p><strong>Task:</strong> {session.task}</p>
      {condition && <p><strong>{condition.label}:</strong> {condition.instructions}</p>}
      {metric.kind === 'numeric' && <>
        <label htmlFor="experiment-value">{metric.label} ({metric.unit})</label>
        <input id="experiment-value" name="value" type="number" step="any" className="minutes" />
      </>}
      <label htmlFor="experiment-resumption">Seconds to resume after a distraction (optional)</label>
      <input id="experiment-resumption" name="resumption" type="number" min="0" max="86400" className="minutes" />
      <div className="actions">
        {metric.kind === 'numeric'
          ? <button value="measured">Save measurement</button>
          : <>
            <button value="complete">Completed</button>
            <button className="secondary" value="incomplete">Incomplete</button>
          </>}
        <button className="secondary" type="button" onClick={() => record('skipped')}>Skipped</button>
      </div>
    </form>
  }

  function renderSummary() {
    const summary = detail?.summary
    if (!detail || !summary) return null
    const a = conditionFor(detail.experiment, 'a').label
    const b = conditionFor(detail.experiment, 'b').label
    const [low, high] = summary.exactInterval95 ?? [null, null]
    return <div className="analysis-table">
      <table>
        <tbody>
          <tr><th scope="row">Pairs analyzed</th><td>{summary.completePairs} of {detail.experiment.pairCount} · {summary.skippedPairs} with a missing session</td></tr>
          <tr><th scope="row">{a}</th><td>{format(summary.conditionA.mean, metric)} over {summary.conditionA.scoredDays} days</td></tr>
          <tr><th scope="row">{b}</th><td>{format(summary.conditionB.mean, metric)} over {summary.conditionB.scoredDays} days</td></tr>
          <tr><th scope="row">Paired difference ({a} − {b})</th><td>{format(summary.pairedDifference, metric, true)}</td></tr>
          <tr><th scope="row">Exact randomization p</th><td>{summary.exactP === null ? 'Needs every planned pair' : summary.exactP.toPrecision(3)}</td></tr>
          <tr><th scope="row">Exact 95% interval</th><td>{low === null || high === null
            ? 'Too few pairs for a 95% interval'
            : `${format(low, metric, true)} to ${format(high, metric, true)}`}</td></tr>
          <tr><th scope="row">Paired block bootstrap 95%</th><td>{summary.pairedBlockInterval95
            ? `${format(summary.pairedBlockInterval95[0], metric, true)} to ${format(summary.pairedBlockInterval95[1], metric, true)}`
            : 'Needs at least 6 pairs'}</td></tr>
          <tr><th scope="row">{a} first</th><td>{summary.aFirst.pairs} pairs · {format(summary.aFirst.meanDifference, metric, true)}</td></tr>
          <tr><th scope="row">{b} first</th><td>{summary.bFirst.pairs} pairs · {format(summary.bFirst.meanDifference, metric, true)}</td></tr>
          <tr><th scope="row">Mean resumption</th><td>{a}: {summary.conditionA.meanResumptionSeconds?.toFixed(0) ?? '—'} s ({summary.conditionA.resumptionObservations}) · {b}: {summary.conditionB.meanResumptionSeconds?.toFixed(0) ?? '—'} s ({summary.conditionB.resumptionObservations})</td></tr>
          <tr><th scope="row">Excluded</th><td>{summary.washoutSessions} washout sessions · {summary.skippedSessions} skipped sessions</td></tr>
        </tbody>
      </table>
      <p className="muted">A large gap between the two order rows suggests carryover. The assignment is known before each session, so expectations can influence the outcome.</p>
    </div>
  }

  return <section id="experiments" hidden={!active} aria-labelledby="experiments-title">
    <div className="page-heading"><h1 id="experiments-title">Experiments</h1></div>
    {error && <div className="recovery"><p role="alert">{error}</p></div>}
    <fieldset className="practice-grid" disabled={pending}>
      <SpotlightCard className="review-card" spotlightColor="var(--accent)">
        {detail ? <>
          <h2>{detail.experiment.title}</h2>
          <p className="muted">{detail.completedSessions} of {detail.totalSessions} sessions recorded</p>
          <p>{metric.kind === 'numeric' ? `Primary measure: ${metric.label} (${metric.unit}). ` : ''}Rule: {detail.experiment.completionRule}</p>
          {detail.experiment.protocol && <p className="muted">
            Starts {detail.experiment.protocol.startDay} · {detail.experiment.pairCount} pairs of {detail.experiment.protocol.phaseDays}-day phases · {detail.experiment.protocol.washoutDays} washout {detail.experiment.protocol.washoutDays === 1 ? 'day' : 'days'} per phase
          </p>}
          {renderSession()}
          {renderSummary()}
        </> : <form onSubmit={create}>
          <h2>Register a crossover experiment</h2>
          <p className="muted">Fix the design before the first session. Each pair runs both conditions in random order. Days you miss count as skipped.</p>
          <label htmlFor="experiment-title">Experiment name</label>
          <input name="title" id="experiment-title" required maxLength={160} defaultValue="Breath practice vs quiet sitting" />
          <label htmlFor="completion-rule">Primary outcome rule</label>
          <textarea name="completionRule" id="completion-rule" required maxLength={2000} rows={3} />
          <div className="fields">
            <label>Pairs<input name="pairCount" type="number" min="2" max="16" defaultValue="12" required /></label>
            <label>Start day<input name="startDay" type="date" min={localDay()} defaultValue={localDay()} required /></label>
            <label>Days per phase<input name="phaseDays" type="number" min="1" max="14" defaultValue="1" required /></label>
            <label>Washout days<input name="washoutDays" type="number" min="0" max="13" defaultValue="0" required /></label>
          </div>
          <div className="fields">
            <label>Condition A<input name="aLabel" required maxLength={80} defaultValue={legacyProtocol.conditionA.label} /></label>
            <label>Condition B<input name="bLabel" required maxLength={80} defaultValue={legacyProtocol.conditionB.label} /></label>
          </div>
          <label htmlFor="a-instructions">Condition A instructions</label>
          <textarea name="aInstructions" id="a-instructions" required maxLength={1000} rows={2} defaultValue={legacyProtocol.conditionA.instructions} />
          <label htmlFor="b-instructions">Condition B instructions</label>
          <textarea name="bInstructions" id="b-instructions" required maxLength={1000} rows={2} defaultValue={legacyProtocol.conditionB.instructions} />
          <label htmlFor="task-plan">How you will choose comparable tasks</label>
          <textarea name="taskPlan" id="task-plan" required maxLength={2000} rows={2} />
          <div className="fields">
            <label>Primary measure
              <select value={metricKind} onChange={event => setMetricKind(event.target.value as Metric['kind'])}>
                <option value="completion">Completed or not</option>
                <option value="numeric">Numeric value</option>
              </select>
            </label>
            {metricKind === 'numeric' && <>
              <label>Measure name<input name="metricLabel" required maxLength={80} /></label>
              <label>Unit<input name="metricUnit" required maxLength={24} /></label>
            </>}
          </div>
          <div className="actions"><button>Register design</button></div>
        </form>}
      </SpotlightCard>
      <SpotlightCard className="review-card" spotlightColor="var(--accent)">
        <h2>Saved experiments</h2>
        <div className="experiment-list">
          {items.map(item => <button className="secondary" key={item.id}
            onClick={() => void run(async () => show(await request<Detail>('/experiments/' + item.id)))}>{item.title}</button>)}
          {detail && <button className="secondary" onClick={() => setDetail(undefined)}>New experiment</button>}
        </div>
      </SpotlightCard>
    </fieldset>
  </section>
}
