import { useEffect, useRef, useState, type FormEvent } from 'react'
import { flushSync } from 'react-dom'
import { AttentionContextFields, SavedTestContext, useTestContext, type TestContext } from './attention-context'
import { saveStageDraft, stageContext, stageDraft, type GuidedStep } from './guided-data'
import { request } from './journal'
import { runBattery, type Assessment, type BatteryProtocol } from './battery-engine'

type Span = { maxCorrectSpan: number | null; correctTrials: number; totalTrials: number }
type Score =
  | { protocol: 'sart-v1'; commissionErrors: number; noGoTrials: number; omissionErrors: number; goTrials: number; meanGoRtMs: number | null; goRtCv: number | null }
  | { protocol: 'digit-span-v1'; forward: Span; backward: Span }
  | { protocol: 'n-back-v1'; hits: number; targets: number; falseAlarms: number; nonTargets: number; dPrime: number; meanHitRtMs: number | null }

export type Result = {
  context?: TestContext | null; id: string; protocol: BatteryProtocol; measuredHz: number; frameJitterMs: number
  invalidReason: string | null; recordedAt: number; score: Score | null
}

const names = { 'sart-v1': 'Go/No-Go (SART)', 'digit-span-v1': 'Digit span', 'n-back-v1': '2-back (optional)' }

export function ScoreText({ score }: { score: Score }) {
  if (score.protocol === 'sart-v1') {
    return <p>{score.commissionErrors} / {score.noGoTrials} commission errors
      {' · '}{score.omissionErrors} / {score.goTrials} omissions
      {' · '}{score.meanGoRtMs?.toFixed(0) ?? '—'} ms mean Go response
      {' · '}{score.goRtCv === null ? '—' : (score.goRtCv * 100).toFixed(1) + '%'} RT CV</p>
  }
  if (score.protocol === 'n-back-v1') {
    return <p>{score.hits} / {score.targets} matches detected
      {' · '}{score.falseAlarms} / {score.nonTargets} false alarms
      {' · '}d′ {score.dPrime.toFixed(2)}
      {' · '}{score.meanHitRtMs?.toFixed(0) ?? '—'} ms mean match response</p>
  }
  return <p>Forward: max {score.forward.maxCorrectSpan ?? '—'}, {score.forward.correctTrials}/{score.forward.totalTrials} correct
    {' · '}Backward: max {score.backward.maxCorrectSpan ?? '—'}, {score.backward.correctTrials}/{score.backward.totalTrials} correct</p>
}

export default function Battery({ active, deviceId, guided, fixedProtocol }: {
  active: boolean; deviceId: () => string; guided?: GuidedStep; fixedProtocol?: BatteryProtocol
}) {
  const testContext = useTestContext(active && !guided)
  const [protocol, setProtocol] = useState<BatteryProtocol>(fixedProtocol ?? 'sart-v1')
  const [running, setRunning] = useState(false)
  const [mode, setMode] = useState<'forward' | 'backward'>()
  const [capture, setCapture] = useState<Assessment | undefined>(() => stageDraft(guided, protocol))
  const [results, setResults] = useState<Result[]>([])
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  const region = useRef<HTMLDivElement>(null)
  const controller = useRef<ReturnType<typeof runBattery>>(null)

  useEffect(() => {
    if (!active) return
    if (!guided) request<Result[]>('/attention/battery').then(setResults).catch(error => setError(error.message))
    return () => { controller.current?.stop() }
  }, [active])

  function start() {
    try {
      const id = deviceId()
      const context = guided ? stageContext(guided) : testContext.snapshot()
      setError('')
      flushSync(() => { setRunning(true); guided?.onRunning(true) })
      region.current?.focus()
      controller.current = runBattery(protocol, id, (text, nextMode) => {
        if (region.current) region.current.textContent = text
        setMode(nextMode)
      }, result => {
        const captured = result && { ...result, context, guidedRunId: guided?.id }
        saveStageDraft(guided, protocol, captured)
        setCapture(captured)
        setRunning(false)
        guided?.onRunning(false)
        setMode(undefined)
        controller.current = null
      })
    } catch (error) {
      setRunning(false)
      guided?.onRunning(false)
      setError(error instanceof Error ? error.message : 'Could not start the test.')
    }
  }

  function submitAnswer(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const form = event.currentTarget
    const response = new FormData(form).get('digits')
    if (typeof response !== 'string') return
    form.reset()
    controller.current?.answer(response)
    region.current?.focus()
  }

  async function save() {
    if (!capture) return
    setSaving(true)
    setError('')
    try {
      const result = await request<Result>('/attention/battery', 'POST', capture)
      if (guided && !result.invalidReason) await guided.onSaved()
      saveStageDraft(guided, protocol)
      setResults(history => [result, ...history.filter(item => item.id !== result.id)])
      setCapture(undefined)
    } catch (error) {
      setError(error instanceof Error ? error.message : 'Could not save the result.')
    } finally {
      setSaving(false)
    }
  }

  return <section hidden={!active} aria-labelledby={guided ? "guided-assessment-title" : "battery-title"}>
    <div className="attention-panel">
      <h2 id={guided ? "guided-assessment-title" : "battery-title"}>{guided ? names[protocol] : "Inhibition and working memory"}</h2>
      {error && <p role="alert">{error}</p>}
      {running ? <>
        <div ref={region} className="attention-stimulus" tabIndex={-1} aria-label="Test stimulus"
          hidden={Boolean(mode)} onPointerDown={event => controller.current?.respond(event.timeStamp)} />
        {mode && <form onSubmit={submitAnswer}>
          <label htmlFor={guided ? "guided-digit-answer" : "digit-answer"}>Enter the digits {mode === 'forward' ? 'in the original order' : 'in reverse order'}</label>
          <input id={guided ? "guided-digit-answer" : "digit-answer"} name="digits" inputMode="numeric" autoFocus pattern="[0-9]{0,9}" maxLength={9} autoComplete="off" />
          <div className="actions"><button>Check response</button></div>
        </form>}
        <button className="secondary" onClick={() => controller.current?.stop()}>Stop assessment</button>
      </> : capture ? <>
        <p role="status">{capture.invalidReason ? 'Interrupted assessment' : 'Assessment complete'} · {capture.data.trials.length} trials</p>
        <div className="actions"><button disabled={saving} onClick={() => void save()}>Save assessment</button></div>
      </> : <>
        {!guided && <><label htmlFor="battery-protocol">Assessment</label>
        <select id="battery-protocol" value={protocol} onChange={event => setProtocol(event.target.value as BatteryProtocol)}>
          {Object.entries(names).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
        </select></>}
        <p className="muted">{protocol === 'sart-v1'
          ? 'Press Space or tap for every digit except 3. The test runs for about three and a half minutes.'
          : protocol === 'n-back-v1'
          ? 'A letter appears every three seconds. Press Space or tap when it matches the letter shown two before. The test runs for about three minutes. It is optional, tracked separately and not part of the daily battery.'
          : 'Remember the digits as they appear. Enter them in order for the first part and in reverse for the second part. Leave the answer empty if you cannot recall them.'}</p>
        {!guided && <AttentionContextFields form={testContext} id="battery-caffeine" />}
        <div className="actions"><button disabled={testContext.loading} onClick={start}>Start assessment</button></div>
      </>}
    </div>
    {!guided && !running && <div className="attention-history">
      <h2>Assessment history</h2>
      {!results.length && <p className="muted">No saved assessments.</p>}
      {results.map(result => <div key={result.id}>
        <p><strong>{names[result.protocol]}</strong>{' · '}{new Date(result.recordedAt).toLocaleDateString()}{' · '}{Math.round(result.measuredHz)} Hz</p>
        {result.score ? <ScoreText score={result.score} /> : <p>Interrupted ({result.invalidReason})</p>}
        <SavedTestContext value={result.context} />
      </div>)}
    </div>}
  </section>
}
