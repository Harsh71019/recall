import { lazy, Suspense, useEffect, useState, type CSSProperties, type FormEvent, type ReactNode } from 'react'
import { createRoot } from 'react-dom/client'
import './style.css'

import { useReducedMotion } from 'motion/react'
import HomeSummary from './home-summary'
import AuthGate from './auth'
import Meditation from './meditation'
import { RubricEditor, SampleRubric, WeeklySamples } from './practice-rubric'
import DailyContext from './daily-context'
import Evidence from './evidence'
import Experiments from './experiments'
import Study from './study'
import Attention from './attention'
import Reviews from './reviews'
import CountUp from './components/react-bits/CountUp'
import PillNav from './components/react-bits/PillNav'
import ShinyText from './components/react-bits/ShinyText'
import SpotlightCard from './components/react-bits/SpotlightCard'
import Stepper, { Step } from './components/react-bits/Stepper'
import { requestJournal, type Journal } from './journal'

const AnalysisDashboard = lazy(() => import('./analysis'))

function clock(seconds: number) {
  return [Math.floor(seconds / 60), seconds % 60].map(value => String(value).padStart(2, '0')).join(':')
}

const pages = [
  { label: 'Practice', href: '#practice' },
  { label: 'Reviews', href: '#reviews' },
  { label: 'Attention', href: '#attention' },
  { label: 'Daily context', href: '#context' },
  { label: 'Meditation', href: '#meditation' },
  { label: 'Trends', href: '#analysis' },
  { label: 'Study log', href: '#study' },
  { label: 'Experiments', href: '#experiments' },
  { label: 'Evidence', href: '#evidence' },
  { label: 'Work samples', href: '#work-samples' },
]

function currentPage() {
  return pages.some(page => page.href === window.location.hash) ? window.location.hash : '#practice'
}

function App({ offline, account, reconnect }: { offline: boolean; account?: ReactNode; reconnect: () => void }) {
  const [cardSource, setCardSource] = useState<{ id: string; goal: string }>()
  const [selectedPage, setPage] = useState(currentPage)
  const page = offline ? '#reviews' : selectedPage
  const [journal, setJournal] = useState<Journal>()
  const [error, setError] = useState('')
  const [pending, setPending] = useState(false)
  const [editingGoal, setEditingGoal] = useState(false)
  const [now, setNow] = useState(Date.now)
  const [clockOffset, setClockOffset] = useState(0)
  const [minutes, setMinutes] = useState(30)
  const reducedMotion = useReducedMotion()
  const block = journal?.block
  const remaining = block ? Math.max(0, Math.ceil((block.endsAt - now - clockOffset) / 1000)) : minutes * 60
  const running = Boolean(block && !block.finishedAt && remaining > 0)

  useEffect(() => {
    const navigate = () => setPage(currentPage())
    window.addEventListener('hashchange', navigate)
    return () => window.removeEventListener('hashchange', navigate)
  }, [])

  useEffect(() => {
    if (!offline) void refresh()
  }, [offline])

  useEffect(() => {
    if (!running) return
    const ticker = window.setInterval(() => setNow(Date.now()), 250)
    return () => window.clearInterval(ticker)
  }, [running])

  async function update(path?: string, method?: string, body?: object) {
    setPending(true)
    setError('')
    try {
      const next = await requestJournal(path, method, body)
      const receivedAt = Date.now()
      setClockOffset(next.serverNow - receivedAt)
      setNow(receivedAt)
      setJournal(next)
      return true
    } catch (error) {
      setError(error instanceof Error ? error.message : 'Could not reach Recall.')
      return false
    } finally {
      setPending(false)
    }
  }

  async function refresh() {
    await update()
  }

  async function saveGoal(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const goal = String(new FormData(event.currentTarget).get('goal')).trim()
    if (goal && await update('/goals/current', 'PUT', { goal })) setEditingGoal(false)
  }

  function startBlock(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const task = String(new FormData(event.currentTarget).get('task')).trim()
    if (task && journal?.goal) void update('/blocks', 'POST', { task, minutes })
  }

  function saveSample(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (!block) return
    const fields = Object.fromEntries(new FormData(event.currentTarget))
    const confidence = fields.confidence === '' ? null : Number(fields.confidence)
    void update('/blocks/' + block.id + '/attempt', 'PUT', { ...fields, confidence })
  }

  const needsGoal = !journal?.goal || editingGoal
  const step = needsGoal ? 1 : block && !running ? 3 : 2
  const totalSeconds = (block?.minutes ?? minutes) * 60
  const elapsedRatio = block ? (running ? Math.max(0, 1 - remaining / totalSeconds) : 1) : 0

  return (
    <main className="workspace">
      <header className="masthead">
        <a className="wordmark" href="#practice">
          <ShinyText text="Recall" trigger="view" color="#f2f3f7" shineColor="#a6c6ff" speed={1.2} />
        </a>
        <div className="workspace-nav"><PillNav items={offline ? pages.filter(item => item.href === '#reviews') : pages} activeHref={page} collapse="auto" intro={false}
          hoverEffect="glide" highlightColor="#a6c6ff" highlightTextColor="#10182a"
          barColor="#10121a" ariaLabel="Recall sections" /></div>
      </header>

      {account}
      {offline && <div className="account-banner actions">
        <p className="muted">Offline access is available for cached reviews.</p>
        <button className="secondary" onClick={reconnect}>Reconnect</button>
      </div>}

      {page !== '#reviews' && error && <div className="recovery">
        <p role="alert">{error}</p>
        <button className="secondary" disabled={pending} onClick={refresh}>Refresh journal</button>
      </div>}

      {page !== '#reviews' && !journal && !error && <p className="loading" role="status">Loading your journal…</p>}

      <Reviews active={page === '#reviews'} offline={offline} source={cardSource} />
      {journal && <>
        <section id="practice" hidden={page !== '#practice'} aria-labelledby="practice-title">
          <div className="page-heading"><h1 id="practice-title">Practice</h1></div>
          <HomeSummary active={page === '#practice'} latest={journal.samples.find(sample => sample.assistance === 'Unaided')} />
          <fieldset disabled={pending} className="practice-grid">
            <SpotlightCard className="workbench" spotlightColor="#4f8dff" intensity={0.08} borderGlow={0.45}>
              <Stepper step={step} disableStepIndicators showFooter={false} width="100%"
                accentColor="#a6c6ff" transition={reducedMotion ? 'none' : 'fade'}>
                <Step title="Skill goal">
                  <form className="stage" onSubmit={saveGoal}>
                    <h2>Set your skill goal</h2>
                    <label htmlFor="goal">What do you want to be able to do unaided?</label>
                    <input id="goal" name="goal" required pattern=".*\S.*" maxLength={220}
                      defaultValue={journal.goal} placeholder="Explain when a sliding window can shrink safely" />
                    <div className="actions">
                      <button>Save goal</button>
                      {journal.goal && <button className="secondary" type="button" onClick={() => setEditingGoal(false)}>Cancel</button>}
                    </div>
                  </form>
                </Step>
                <Step title="Focus">
                  <div className="stage">
                    <div className="goal-line">
                      <div><span className="eyebrow">Skill goal</span><p>{block?.goal ?? journal.goal}</p></div>
                      {!block && <button className="secondary compact" onClick={() => setEditingGoal(true)}>Edit goal</button>}
                    </div>
                    {!block && journal.goalId !== null && <RubricEditor key={journal.goalId} rubric={journal.rubric} goal={journal.goalId} update={update} />}
                    {block ? <>
                      <h2>{block.task}</h2>
                      <div className="actions">
                        <button onClick={() => void update('/blocks/' + block.id + '/finish', 'PUT')}>Finish block</button>
                      </div>
                    </> : <form onSubmit={startBlock}>
                      <h2>Plan a focus block</h2>
                      <label htmlFor="task">What will you produce?</label>
                      <input id="task" name="task" required pattern=".*\S.*" maxLength={240}
                        placeholder="Solve a fresh problem and explain the invariant" />
                      <label htmlFor="minutes">Minutes</label>
                      <input id="minutes" className="minutes" type="number" min="1" max="120" required
                        value={minutes || ''} onChange={event => setMinutes(Number(event.target.value))} />
                      <div className="actions"><button>Start block</button></div>
                    </form>}
                  </div>
                </Step>
                <Step title="Work sample">
                  <form className="stage" onSubmit={saveSample}>
                    <h2>Record your work</h2>
                    <p className="muted">{block?.task}</p>
                    {block?.rubric && <p className="muted">Rubric version {block.rubric.version}. You can score the criteria after saving your first answer.</p>}
                    <label htmlFor="answer">First answer or work sample</label>
                    <textarea id="answer" name="answer" rows={4} maxLength={32000} required />
                    <div className="fields">
                      <label>Sample type<select name="kind"><option>Practice</option><option>Baseline</option><option>Fresh task</option></select></label>
                      <label>Assistance<select name="assistance"><option>Unaided</option><option>Used a hint</option><option>Checked a reference</option></select></label>
                      <label>Outcome<select name="outcome"><option>Completed</option><option>Partial</option><option>Unfinished</option></select></label>
                    </div>
                    <label htmlFor="confidence">Confidence in your first answer (0–100%) <small>Optional</small></label>
                    <input id="confidence" name="confidence" className="minutes" type="number" min={0} max={100} />
                    <label htmlFor="refocus">What helped you return to the task? <small>Optional</small></label>
                    <textarea id="refocus" name="refocus" rows={2} maxLength={4000} />
                    <div className="actions"><button>Save work sample</button></div>
                  </form>
                </Step>
              </Stepper>
            </SpotlightCard>

            <SpotlightCard className="timer-card" spotlightColor="#669dff" ambient={!running && !reducedMotion}
              intensity={0.16} borderGlow={0.6}>
              <h2>Focus timer</h2>
              <div className="timer-dial" style={{ '--elapsed': elapsedRatio + 'turn' } as CSSProperties}>
                <div className="timer-face">
                  <div className="timer" role="timer" aria-label="Time remaining">{clock(block && !running ? 0 : remaining)}</div>
                  <span className="timer-status">{running ? 'In progress' : block ? 'Ready to log' : 'Planned duration'}</span>
                </div>
              </div>
              {block && <p className="timer-task">{block.task}</p>}
            </SpotlightCard>
          </fieldset>
        </section>

        <Attention active={page === '#attention'} />
        <DailyContext active={page === '#context'} />
        <Meditation active={page === '#meditation'} />
        {page === '#analysis' && <Suspense fallback={<p>Loading analysis…</p>}><AnalysisDashboard /></Suspense>}
        <Study active={page === '#study'} />
        <Experiments active={page === '#experiments'} />
        <Evidence active={page === '#evidence'} />

        <section id="work-samples" hidden={page !== '#work-samples'} aria-labelledby="history-title">
          <div className="page-heading">
            <h1 id="history-title">Work samples</h1>
            <span className="sample-count">
              {reducedMotion || !journal.samples.length ? journal.samples.length : (
                <CountUp to={journal.samples.length} duration={0.35} />
              )}
              <span> saved</span>
            </span>
          </div>
          <WeeklySamples samples={journal.samples} />
          {journal.samples.length === 0 ? <SpotlightCard className="history-card" spotlightColor="#669dff">
            <p className="muted">Save a work sample to start comparing your practice sessions.</p>
            <a className="action-link" href="#practice">Go to practice <span aria-hidden="true">→</span></a>
          </SpotlightCard> : <div className="history-list">
            {journal.samples.map(sample => (
              <SpotlightCard className="history-card" key={sample.id} spotlightColor="#669dff">
                <details>
                  <summary>
                    <span className="sample-title">{sample.task}</span>
                    <span className="sample-meta">{new Date(sample.date).toLocaleDateString()} · {sample.kind} · {sample.outcome}</span>
                  </summary>
                  <div className="sample-body">
                    <p className="muted">{sample.goal} · {sample.assistance} · {clock(sample.seconds)}</p>
                    {sample.confidence != null && <p className="muted">First-answer confidence · {sample.confidence}%</p>}
                    <p className="answer">{sample.answer}</p>
                    <SampleRubric sample={sample} pending={pending} update={update} />
                    {sample.refocus && <p className="answer"><strong>Returning to work</strong><br />{sample.refocus}</p>}
                    <div className="actions"><button className="secondary" onClick={() => {
                      setCardSource(sample)
                      window.location.hash = '#reviews'
                    }}>Make a review card</button></div>
                  </div>
                </details>
              </SpotlightCard>
            ))}
          </div>}
        </section>
      </>}
    </main>
  )
}

createRoot(document.getElementById('root')!).render(
  <AuthGate>{access => <App {...access} />}</AuthGate>,
)


if (import.meta.env.PROD && 'serviceWorker' in navigator) {
  navigator.serviceWorker.register('/service-worker.js').catch(error => {
    console.warn('Could not register Recall’s offline shell.', error)
  })
}
