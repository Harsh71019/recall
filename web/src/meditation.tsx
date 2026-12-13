import { useEffect, useRef, useState } from 'react'
import SpotlightCard from './components/react-bits/SpotlightCard'
import { localDay } from './context-data'
import { request } from './journal'

type Session = { id: string; day: string; startedAt: number; endsAt: number; finishedAt: number | null }
type State = { sessions: Session[]; serverNow: number }

function clock(seconds: number) {
  return [Math.floor(seconds / 60), seconds % 60].map(value => String(value).padStart(2, '0')).join(':')
}

export default function Meditation({ active }: { active: boolean }) {
  const [state, setState] = useState<State>()
  const [minutes, setMinutes] = useState(5)
  const [offset, setOffset] = useState(0)
  const [now, setNow] = useState(Date.now)
  const [error, setError] = useState('')
  const [pending, setPending] = useState(false)
  const id = useRef<string>(null)
  const session = state?.sessions.find(item => item.finishedAt === null)
  const left = session ? Math.max(0, Math.ceil((session.endsAt - now - offset) / 1000)) : minutes * 60

  async function update(path: string, method = 'GET', body?: object) {
    setPending(true)
    setError('')
    try {
      const next = await request<State>(path, method, body)
      const observed = Date.now()
      setNow(observed)
      setOffset(next.serverNow - observed)
      setState(next)
      return true
    } catch (error) {
      setError(error instanceof Error ? error.message : 'Could not update the timer.')
      return false
    } finally {
      setPending(false)
    }
  }

  useEffect(() => {
    if (active) void update('/meditation')
  }, [active])

  useEffect(() => {
    if (!active || !session || left === 0) return
    const interval = window.setInterval(() => setNow(Date.now()), 250)
    return () => window.clearInterval(interval)
  }, [active, session, left > 0])

  return <section id="meditation" hidden={!active} aria-labelledby="meditation-title">
    <div className="page-heading"><h1 id="meditation-title">Meditation</h1></div>
    {error && <div className="recovery"><p role="alert">{error}</p>
      <button className="secondary" disabled={pending} onClick={() => void update('/meditation')}>Refresh timer</button>
    </div>}
    <div className="practice-grid">
      <SpotlightCard className="review-card" spotlightColor="var(--accent)">
        <h2>Breath practice</h2>
        <p className="muted">Follow one natural breath. When attention wanders, gently return to the next one.</p>
        {session ? <div className="actions"><button disabled={pending}
          onClick={() => void update('/meditation/' + session.id + '/finish', 'PUT')}>
          {left ? 'Finish and log session' : 'Log completed session'}
        </button></div> : <form onSubmit={async event => {
          event.preventDefault()
          id.current ??= crypto.randomUUID()
          if (await update('/meditation', 'POST', { id: id.current, minutes, day: localDay() })) id.current = null
        }}>
          <label htmlFor="meditation-minutes">Minutes</label>
          <input id="meditation-minutes" className="minutes" type="number" value={minutes || ''} min={1} max={60} required
            onChange={event => setMinutes(Number(event.target.value))} />
          <div className="actions"><button disabled={pending || !state}>Start meditation</button></div>
        </form>}
      </SpotlightCard>
      <SpotlightCard className="timer-card" spotlightColor="var(--accent)">
        <h2>Session timer</h2>
        <div className="timer" role="timer" aria-label="Meditation time remaining">{clock(left)}</div>
        <p className="muted">{session ? left ? 'In progress' : 'Ready to log' : 'Planned duration'}</p>
      </SpotlightCard>
    </div>
    {state?.sessions.some(item => item.finishedAt !== null) && <div className="attention-history">
      <h2>Recent sessions</h2>
      {state.sessions.flatMap(item => item.finishedAt === null ? [] : <p key={item.id}>
        {item.day} · {Math.round((item.finishedAt - item.startedAt) / 1000)} seconds
      </p>)}
    </div>}
  </section>
}
