import { useEffect, useState, type FormEvent } from 'react'
import SpotlightCard from './components/react-bits/SpotlightCard'
import IntegrationTokens from './integration-tokens'
import { apiFetch, request } from './journal'
import StudyQuestions, { SourceMaterial } from './study-questions'

const kinds = { reading: 'Reading', course: 'Course', building: 'Building', problem: 'Problem practice' }
type GradeSummary = { awaitingReview: number; ownerReviewed: number }
type Entry = {
  id: string; source: string; goal: string | null; locator: string; kind: keyof typeof kinds
  minutes: number | null; firstAttempt: string; recordedAt: number
}

export default function Study({ active }: { active: boolean }) {
  const [expanded, setExpanded] = useState<string | null>(null)
  const [gradeSummary, setGradeSummary] = useState<GradeSummary>()
  const [entries, setEntries] = useState<Entry[]>([])
  const [error, setError] = useState('')
  const [pending, setPending] = useState(false)
  const [submissionId, setSubmissionId] = useState(() => crypto.randomUUID())

  async function reload() {
    setEntries(await request<Entry[]>('/study'))
  }

  function refreshGradeSummary() {
    void request<GradeSummary>('/study/grade-summary').then(setGradeSummary).catch(error => setError(error.message))
  }

  useEffect(() => {
    if (active) {
      void reload().catch(error => setError(error.message))
      refreshGradeSummary()
    }
  }, [active])

  async function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const form = event.currentTarget
    const { minutes, passage, provenance, ...values } = Object.fromEntries(new FormData(form))
    setPending(true)
    setError('')
    try {
      const response = await apiFetch('/study', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ ...values, id: submissionId, minutes: minutes ? Number(minutes) : null, material: typeof passage === 'string' && passage.trim() ? { passage, provenance } : null }),
      })
      if (!response.ok) throw new Error((await response.text()) || 'Could not save study session.')
      form.reset()
      setSubmissionId(crypto.randomUUID())
      await reload()
    } catch (error) {
      setError(error instanceof Error ? error.message : 'Could not save study session.')
    } finally {
      setPending(false)
    }
  }

  return <section id="study" hidden={!active} aria-labelledby="study-title">
    <div className="page-heading"><h1 id="study-title">Study log</h1></div>
    {error && <div className="recovery"><p role="alert">{error}</p></div>}
    <fieldset className="practice-grid" disabled={pending}>
      <SpotlightCard className="review-card" spotlightColor="var(--accent)">
        <form onSubmit={save}>
          <h2>Log a study session</h2>
          <label htmlFor="study-source">Source</label>
          <input id="study-source" name="source" required maxLength={240} placeholder="Book, course, project, or problem collection" />
          <label htmlFor="study-locator">Section or problem <small>Optional</small></label>
          <input id="study-locator" name="locator" maxLength={500} />
          <div className="fields">
            <label>Activity<select name="kind">{Object.entries(kinds).map(([value, label]) => <option value={value} key={value}>{label}</option>)}</select></label>
            <label>Minutes <small>Optional</small><input name="minutes" type="number" min="1" max="1440" /></label>
          </div>
          <label htmlFor="study-attempt">First attempt or what you learned <small>Optional</small></label>
          <textarea id="study-attempt" name="firstAttempt" maxLength={8000} rows={3} />
          <details className="study-entry">
            <summary>Attach source material</summary>
            <p className="muted">Supply a passage or problem statement once. Recall can match it to later sessions with the same source and section.</p>
            <SourceMaterial prefix="study-material" />
          </details>
          <div className="actions"><button>Save study session</button></div>
        </form>
      </SpotlightCard>
      <SpotlightCard className="review-card" spotlightColor="var(--accent)">
        <h2>Recent sessions</h2>
        {gradeSummary && (gradeSummary.awaitingReview > 0 || gradeSummary.ownerReviewed > 0) &&
          <p className="muted">{gradeSummary.awaitingReview} awaiting review · {gradeSummary.ownerReviewed} owner reviewed</p>}
        {entries.length === 0 && <p className="muted">No saved study sessions.</p>}
        {entries.map(entry => <details key={entry.id} className="study-entry" open={expanded === entry.id} onToggle={event => {
          if (event.currentTarget.open) setExpanded(entry.id)
          else setExpanded(current => current === entry.id ? null : current)
        }}>
          <summary>{entry.source} · {kinds[entry.kind]}</summary>
          <p className="muted">{new Date(entry.recordedAt).toLocaleDateString()}{entry.minutes ? ' · ' + entry.minutes + ' min' : ''}</p>
          {entry.locator && <p>{entry.locator}</p>}
          {entry.goal && <p className="muted">{entry.goal}</p>}
          {entry.firstAttempt && <p className="answer">{entry.firstAttempt}</p>}
          {expanded === entry.id && <StudyQuestions sessionId={entry.id} active={active} onReviewChange={refreshGradeSummary} />}
        </details>)}
      </SpotlightCard>
    </fieldset>
    <SpotlightCard className="review-card retention-card" spotlightColor="var(--accent)">
      <IntegrationTokens active={active} scope="study-agent" />
    </SpotlightCard>
  </section>
}
