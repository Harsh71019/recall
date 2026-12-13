import { useEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { saveStageDraft, stageContext, stageDraft, type GuidedStep } from './guided-data'
import { AttentionContextFields, SavedTestContext, useTestContext, type TestContext } from './attention-context'
import { request } from './journal'
import { runPvt, type Capture, type Protocol } from './pvt'

export type Session = {
  context?: TestContext | null; id: string; protocol: Protocol; recordedAt: number; measuredHz: number
  invalidReason?: string; lapses: number; falseStarts: number; meanInverseRt: number | null
}
type Controller = ReturnType<typeof runPvt>

export default function Vigilance({ active, deviceId, guided }: {
  active: boolean; deviceId: () => string; guided?: GuidedStep
}) {
  const testContext = useTestContext(active && !guided)
  const [protocol, setProtocol] = useState<Protocol>('pvt-b-v1')
  const [sessions, setSessions] = useState<Session[]>([])
  const [capture, setCapture] = useState<Capture | undefined>(() => stageDraft(guided, 'pvt-b-v1'))
  const [running, setRunning] = useState(false)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  const stimulus = useRef<HTMLDivElement>(null)
  const controller = useRef<Controller>(null)

  useEffect(() => {
    if (!active) return
    if (!guided) request<Session[]>('/attention').then(setSessions).catch(error => setError(error.message))
    return () => {
      controller.current?.stop()
      controller.current = null
      setRunning(false)
      guided?.onRunning(false)
    }
  }, [active])

  function start() {
    try {
      const id = deviceId()
      const context = guided ? stageContext(guided) : testContext.snapshot()
      setError('')
      flushSync(() => { setRunning(true); guided?.onRunning(true) })
      stimulus.current?.focus()
      controller.current = runPvt(protocol, id, text => {
        if (stimulus.current) stimulus.current.textContent = text
      }, data => {
        const captured = data && { ...data, context, guidedRunId: guided?.id }
        saveStageDraft(guided, protocol, captured)
        setCapture(captured)
        setRunning(false)
        guided?.onRunning(false)
      })
    } catch (error) {
      setRunning(false)
      guided?.onRunning(false)
      setError(error instanceof Error ? error.message : 'Could not start the attention test.')
    }
  }

  async function save() {
    if (!capture) return
    setSaving(true)
    setError('')
    try {
      const saved = await request<Session>('/attention', 'POST', capture)
      if (guided && !saved.invalidReason) await guided.onSaved()
      saveStageDraft(guided, protocol)
      setSessions(history => [saved, ...history.filter(session => session.id !== saved.id)])
      setCapture(undefined)
    } catch (error) {
      setError(error instanceof Error ? error.message : 'Could not save the session.')
    } finally {
      setSaving(false)
    }
  }

  return <section hidden={!active} aria-label="Vigilance">
    {error && <div className="recovery"><p role="alert">{error}</p></div>}
    <div className="attention-panel">
      {running ? <>
        <div ref={stimulus} className="attention-stimulus" tabIndex={-1} role="region"
          aria-label="Visual stimulus. Press Space when the dot appears."
          onPointerDown={event => controller.current?.respond(event.timeStamp)} />
        <button className="secondary" onClick={() => { controller.current?.stop() }}>Stop test</button>
      </> : capture ? <>
        <p role="status">{capture.invalidReason ? 'Interrupted session' : 'Session complete'} · {capture.trials.length} trials</p>
        <div className="actions"><button disabled={saving} onClick={save}>Save session</button></div>
      </> : <>
        {guided ? <h2>3-minute vigilance</h2> : <>
        <label htmlFor="protocol">Vigilance test</label>
        <select id="protocol" value={protocol} onChange={event => setProtocol(event.target.value as Protocol)}>
          <option value="pvt-b-v1">3-minute PVT-B</option>
          <option value="pvt-10-v1">10-minute PVT</option>
        </select></>}
        <p className="muted">Press Space or tap when the dot appears. Keep this tab in focus. Browser timing varies by device.</p>
        {!guided && <AttentionContextFields form={testContext} id="pvt-caffeine" />}
        <div className="actions"><button disabled={testContext.loading} onClick={start}>Start test</button></div>
      </>}
    </div>
    {!guided && !running && <div className="attention-history">
      <h2>Sessions</h2>
      {sessions.length === 0 && <p className="muted">No saved sessions.</p>}
      {sessions.map(session => <p key={session.id}>
        <strong>{session.protocol === 'pvt-b-v1' ? '3-minute PVT-B' : '10-minute PVT'}</strong>
        {' · '}{new Date(session.recordedAt).toLocaleDateString()}{' · '}{Math.round(session.measuredHz)} Hz
        {' · '}{session.invalidReason
          ? 'Interrupted (' + session.invalidReason + ')'
          : session.lapses + ' lapses · ' + session.falseStarts + ' false starts · ' + (session.meanInverseRt?.toFixed(2) ?? '—') + ' s⁻¹'}
        {session.context && <><br /><SavedTestContext value={session.context} /></>}
      </p>)}
    </div>}
  </section>
}
