import { useEffect, useState, type FormEvent } from 'react'
import SpotlightCard from './components/react-bits/SpotlightCard'
import CardDrafts from './card-drafts'
import { request } from './journal'
import ReviewCalibration, { type Calibration } from './review-calibration'
import ReviewTopics, { type TopicPolicy } from './review-topics'
import { OcclusionEditor, OcclusionView } from './occlusion'
import { acknowledgeConflict, dueCards, queueRating, readVault, syncReviews, type Vault } from './offline-reviews'

type Retention = { topic: string; recalled: number; reviewed: number; wilson95: [number, number] | null }
const percent = new Intl.NumberFormat(undefined, { style: 'percent' })


export default function Reviews({ active, offline, source }: { active: boolean; offline: boolean; source?: { id: string; goal: string } }) {
  const [vault, setVault] = useState<Vault>()
  const [hasNetwork, setOnline] = useState(navigator.onLine)
  const online = hasNetwork && !offline
  const [, setTick] = useState(0)
  const [calibration, setCalibration] = useState<Calibration>()
  const [topics, setTopics] = useState<TopicPolicy[]>([])
  const [retention, setRetention] = useState<Retention[]>([])
  const [revealedCard, setRevealedCard] = useState<string>()
  const [pending, setPending] = useState(false)
  const [error, setError] = useState('')
  const [message, setMessage] = useState('')
  const [topic, setTopic] = useState(source?.goal.slice(0, 120) ?? '')
  const [kind, setKind] = useState('basic')
  const queue = vault ? dueCards(vault) : []
  const card = queue.find(item => item.id === revealedCard) ?? queue[0]

  useEffect(() => {
    setTopic(source?.goal.slice(0, 120) ?? '')
    if (source) setKind(current => current === 'image_occlusion' ? 'basic' : current)
  }, [source?.id])

  async function load() {
    setVault(await readVault())
    if (offline || !navigator.onLine) return
    try {
      setVault(await syncReviews())
      const [counts, policies, status] = await Promise.all([
        request<Retention[]>('/retention'), request<TopicPolicy[]>('/review-topics'), request<Calibration>('/fsrs/calibration'),
      ])
      setRetention(counts)
      setTopics(policies)
      setCalibration(status)
    } catch (error) {
      setVault(await readVault())
      throw error
    }
  }

  async function run(action: () => Promise<void>) {
    setError('')
    setPending(true)
    try {
      await action()
    } catch (error) {
      setError(error instanceof Error ? error.message : 'Could not update reviews.')
    } finally {
      setPending(false)
    }
  }

  useEffect(() => {
    if (active) void run(load)
  }, [active, offline])

  useEffect(() => {
    const reconnect = () => {
      setOnline(true)
      void readVault().then(state => {
        if (active || state.pending.length) void run(load)
      }).catch(() => {
        if (active) void run(load)
      })
    }
    const disconnect = () => setOnline(false)
    window.addEventListener('online', reconnect)
    window.addEventListener('offline', disconnect)
    return () => {
      window.removeEventListener('online', reconnect)
      window.removeEventListener('offline', disconnect)
    }
  }, [active, offline])

  useEffect(() => {
    if (!active) return
    const timer = window.setInterval(() => setTick(tick => tick + 1), 1000)
    return () => clearInterval(timer)
  }, [active])

  function add(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const form = event.currentTarget
    const fields = Object.fromEntries(new FormData(form))
    void run(async () => {
      await request<string>('/cards', 'POST', { ...fields, topic, kind, sourceAttemptId: source?.id })
      form.reset()
      setMessage('Card added to the review queue.')
      await load()
    })
  }

  function importCards(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const form = event.currentTarget
    const fields = Object.fromEntries(new FormData(form))
    void run(async () => {
      const count = await request<number>('/cards/import', 'POST', fields)
      form.reset()
      setMessage(`${count} cards imported.`)
      await load()
    })
  }

  function rate(grade: number) {
    if (!card) return
    void run(async () => {
      const result = await queueRating(card, grade)
      setVault(result.vault)
      setRevealedCard(undefined)
      setMessage('Next review ' + new Date(result.dueAt).toLocaleString())
      if (online) await load()
    })
  }

  return <section id="reviews" hidden={!active} aria-labelledby="reviews-title">
    <div className="page-heading"><h1 id="reviews-title">Reviews</h1></div>
    {error && <div className="recovery"><p role="alert">{error}</p>
      <button className="secondary" disabled={pending} onClick={() => void run(load)}>Reload queue</button>
    </div>}
    {vault && <p className="muted review-message" role="status">
      {online ? 'Online' : 'Offline'} · {vault.pending.length} ratings waiting to sync
      {vault.snapshot?.truncated && ' · The offline deck contains the next 1,000 cards.'}
    </p>}
    {vault?.conflicts.map(conflict => <div className="recovery" key={conflict.rating.clientId}>
      <p>Could not sync the {["Again", "Hard", "Good", "Easy"][conflict.rating.grade - 1]} rating for “{conflict.prompt}”. {conflict.reason}</p>
      <button className="secondary" disabled={pending} onClick={() => void run(async () => {
        setVault(await acknowledgeConflict(conflict.rating.clientId))
      })}>Dismiss</button>
    </div>)}
    {message && <p className="muted review-message" role="status">{message}</p>}
    <CardDrafts active={active} online={online} onAccepted={() => void run(load)} />
    <fieldset className="practice-grid" disabled={pending}>
      <SpotlightCard className="review-card" spotlightColor="var(--accent)">
        <h2>Due review</h2>
        {card ? <>
          <p className="eyebrow">{card.topic}</p>
          <p className="answer">{card.front}</p>
          {card.imageId && card.occlusion && <OcclusionView key={card.id} imageId={card.imageId} occlusion={card.occlusion}
            revealed={revealedCard === card.id} />}
          {revealedCard === card.id ? <>
            <div className="review-answer"><h3>Reference answer</h3><p className="answer">{card.back}</p></div>
            <div className="actions">
              {['Again', 'Hard', 'Good', 'Easy'].map((label, index) => (
                <button key={label} type="button"
                  onClick={() => rate(index + 1)}>{label}</button>
              ))}
            </div>
          </> : <div className="actions"><button onClick={() => setRevealedCard(card.id)}>Reveal answer</button></div>}
        </> : <p className="muted">{!vault ? 'Loading the review queue…' : vault.snapshot
          ? 'No cards due.' : 'Open Reviews while online to save your deck on this device.'}</p>}
      </SpotlightCard>
      <SpotlightCard className="review-card" spotlightColor="var(--accent)">
        <h2>Add a card</h2>
        {source && <p className="muted">Linked to a sample for {source.goal}.</p>}
        <label htmlFor="topic">Topic</label>
        <input name="topic" id="topic" required maxLength={120} value={topic} onChange={event => setTopic(event.target.value)} />
        <label htmlFor="card-kind">Card type</label>
        <select name="kind" id="card-kind" value={kind} onChange={event => setKind(event.target.value)}>
          <option value="basic">Basic</option><option value="cloze">Fill in the blank</option>
          <option value="free_recall">Free recall</option>{!source && <option value="image_occlusion">Image occlusion</option>}
        </select>
        {kind === 'image_occlusion' ? <OcclusionEditor topic={topic} disabled={!online} onCreated={count => {
          setMessage(count === 1 ? 'Card added to the review queue.' : `${count} cards added to the review queue.`)
          void run(load)
        }} /> : <form id="add-card" key={source?.id} onSubmit={add}>
          <label htmlFor="front">Prompt</label>
          <textarea name="front" id="front" rows={2} required maxLength={8000} />
          <label htmlFor="back">Reference answer</label>
          <textarea name="back" id="back" rows={2} required maxLength={16000} />
          <div className="actions"><button disabled={!online}>Add card</button></div>
        </form>}
      </SpotlightCard>
    </fieldset>
    <SpotlightCard className="review-card retention-card" spotlightColor="var(--accent)">
      <details>
        <summary>Import Markdown cards</summary>
        <form className="sample-body" onSubmit={importCards}>
          <label htmlFor="import-topic">Import topic</label>
          <input id="import-topic" name="topic" maxLength={120} required />
          <label htmlFor="import-markdown">Markdown</label>
          <textarea id="import-markdown" name="markdown" rows={5} maxLength={100000} required />
          <p className="muted">Separate cards with a blank line. Use Q: and A: on separate lines, or wrap one missing phrase in {'{{double braces}}'}.</p>
          <div className="actions"><button disabled={pending || !online}>Import cards</button></div>
        </form>
      </details>
    </SpotlightCard>
    <ReviewTopics topics={topics} online={online} pending={pending} onSave={save => void run(async () => {
      await save()
      setMessage('Topic review settings saved.')
      await load()
    })} />
    {retention.length > 0 && <SpotlightCard className="review-card retention-card" spotlightColor="var(--accent)">
      <h2>Delayed recall by topic</h2>
      <p className="muted">Counts use due reviews after at least one day. Repeated reviews of a card can make intervals look more precise than they are.</p>
      <ul>
        {retention.map(row => <li key={row.topic}>
          <strong>{row.topic}</strong> · {row.recalled} of {row.reviewed} recalled
          {row.wilson95 ? ` · approximate 95% interval ${row.wilson95.map(value => percent.format(value)).join('–')}`
            : ' · collecting data'}
        </li>)}
      </ul>
    </SpotlightCard>}
    {online && calibration && <ReviewCalibration value={calibration} />}
  </section>
}
