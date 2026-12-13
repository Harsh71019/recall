import { useEffect, useState } from 'react'
import SpotlightCard from './components/react-bits/SpotlightCard'
import { request } from './journal'

type Source = {
  title: string; sessions: number; minutes: number | null; kinds: string[]; locators: string[]
  recallAnswered: number; applicationAnswered: number; confirmedAllMet: number; unconfirmed: number
}
type Topic = {
  topic: string; dueReviews: number; recalled: number; cardsAdded: number; awaitingFirstCheck: number
  totalDueReviews: number; totalRecalled: number; retention95: [number, number] | null
}
type Attempt = {
  id: string; task: string; kind: string; assistance: string; outcome: string; recordedAt: number
  criteriaMet: number | null; criteriaTotal: number | null
}
type Goal = { goal: string; attempts: Attempt[]; repeatedPractice: number; freshTasks: number; freshUnaidedCompleted: number }
type Report = { weekStart: string; weekEnd: string; sources: Source[]; topics: Topic[]; goals: Goal[] }

const kindNames: Record<string, string> = { reading: 'reading', course: 'course', building: 'building', problem: 'problem' }
const percent = new Intl.NumberFormat(undefined, { style: 'percent', maximumFractionDigits: 0 })

function plural(count: number, one: string, many = one + 's') {
  return `${count} ${count === 1 ? one : many}`
}

function shift(day: string, days: number) {
  const date = new Date(day + 'T12:00:00Z')
  date.setUTCDate(date.getUTCDate() + days)
  return date.toISOString().slice(0, 10)
}

function range(report: Report) {
  const format = (day: string) => new Date(day + 'T12:00:00Z').toLocaleDateString(undefined, { day: 'numeric', month: 'short', timeZone: 'UTC' })
  return `${format(report.weekStart)} – ${format(report.weekEnd)}`
}

function sourceLine(source: Source) {
  const parts = []
  if (source.sessions) {
    const kinds = source.kinds.map(kind => kindNames[kind] ?? kind).join(', ')
    parts.push(`${plural(source.sessions, 'session')} (${kinds})${source.minutes ? `, ${source.minutes} min` : ''}`)
  }
  const answered = source.recallAnswered + source.applicationAnswered
  if (answered) {
    parts.push(`${plural(source.recallAnswered, 'recall answer')} and ${plural(source.applicationAnswered, 'application answer')}`)
    const confirmed = answered - source.unconfirmed
    parts.push(confirmed
      ? `${source.confirmedAllMet} of ${confirmed} confirmed answers met every criterion`
      : 'grades awaiting your confirmation')
  }
  return parts.join(' · ')
}

function retentionLine(topic: Topic) {
  if (topic.retention95) {
    const [low, high] = topic.retention95
    return `All-time retention ${percent.format(topic.totalRecalled / topic.totalDueReviews)} (95% interval ${percent.format(low)}–${percent.format(high)}) over ${topic.totalDueReviews} due reviews`
  }
  return `Retention percentage appears after 30 due reviews (${topic.totalDueReviews} so far)`
}

export default function WeeklyReport({ active }: { active: boolean }) {
  const [day, setDay] = useState<string>()
  const [report, setReport] = useState<Report>()
  const [error, setError] = useState('')
  const [loading, setLoading] = useState(false)

  useEffect(() => {
    if (!active) return
    let current = true
    setLoading(true)
    setError('')
    request<Report>('/reports/weekly' + (day ? '?day=' + day : '')).then(value => {
      if (current) setReport(value)
    }).catch(error => {
      if (current) setError(error.message)
    }).finally(() => {
      if (current) setLoading(false)
    })
    return () => { current = false }
  }, [active, day])

  const thisWeek = !day
  const empty = report && !report.sources.length && !report.topics.length && !report.goals.length

  return <section id="weekly" hidden={!active} aria-labelledby="weekly-title">
    <div className="page-heading"><h1 id="weekly-title">Weekly report</h1></div>
    <div className="week-nav">
      <button className="secondary compact" disabled={!report || loading}
        onClick={() => report && setDay(shift(report.weekStart, -7))} aria-label="Previous week">← Previous</button>
      <strong aria-live="polite">{report ? range(report) : 'Loading…'}</strong>
      <button className="secondary compact" disabled={!report || loading || thisWeek}
        onClick={() => report && setDay(shift(report.weekStart, 7))} aria-label="Next week">Next →</button>
      {!thisWeek && <button className="secondary compact" disabled={loading} onClick={() => setDay(undefined)}>This week</button>}
    </div>
    {error && <div className="recovery"><p role="alert">{error}</p></div>}
    {empty && <SpotlightCard className="review-card" spotlightColor="var(--accent)">
      <p className="muted">Nothing was recorded this week. Study sessions, reviews and work samples appear here as you log them.</p>
    </SpotlightCard>}
    {report && !empty && <div className="report-grid">
      <SpotlightCard className="review-card" spotlightColor="var(--accent)">
        <p className="eyebrow">Sources covered</p>
        {report.sources.length ? <ul className="report-list">{report.sources.map(source => <li key={source.title}>
          <h3>{source.title}</h3>
          <p>{sourceLine(source) || 'Questions answered from an earlier session'}</p>
          {source.locators.length > 0 && <p className="muted">Reached: {source.locators.join(' · ')}</p>}
        </li>)}</ul> : <p className="muted">No study sessions this week.</p>}
        <a className="home-link" href="#study">Open study log</a>
      </SpotlightCard>

      <SpotlightCard className="review-card" spotlightColor="var(--accent)">
        <p className="eyebrow">Delayed recall</p>
        {report.topics.length ? <ul className="report-list">{report.topics.map(topic => <li key={topic.topic}>
          <h3>{topic.topic}</h3>
          <p>{topic.dueReviews
            ? `${topic.recalled} of ${topic.dueReviews} due prompts recalled this week`
            : 'No due reviews this week'}
            {topic.cardsAdded > 0 && ` · ${plural(topic.cardsAdded, 'card')} added`}</p>
          {topic.awaitingFirstCheck > 0 && <p className="report-flag">{plural(topic.awaitingFirstCheck, 'card')} awaiting a first check</p>}
          <p className="muted">{retentionLine(topic)}</p>
        </li>)}</ul> : <p className="muted">No due reviews or new cards this week.</p>}
        <a className="home-link" href="#reviews">Open reviews</a>
      </SpotlightCard>

      <SpotlightCard className="review-card report-wide" spotlightColor="var(--accent)">
        <p className="eyebrow">Application</p>
        {report.goals.length ? <ul className="report-list">{report.goals.map(goal => <li key={goal.goal}>
          <h3>{goal.goal}</h3>
          <p>{goal.freshTasks
            ? `${goal.freshUnaidedCompleted} of ${plural(goal.freshTasks, 'fresh task')} completed unaided`
            : 'No fresh tasks attempted'}
            {goal.repeatedPractice > 0 && ` · ${plural(goal.repeatedPractice, 'repeated practice attempt')}`}</p>
          <ul className="report-attempts">{goal.attempts.map(attempt => <li key={attempt.id}>
            <a href="#work-samples">{attempt.task}</a>
            <span className="muted"> · {attempt.kind} · {attempt.assistance} · {attempt.outcome}
              {attempt.criteriaTotal !== null && ` · ${attempt.criteriaMet} of ${attempt.criteriaTotal} criteria met`}
              {' · '}{new Date(attempt.recordedAt).toLocaleDateString(undefined, { weekday: 'short' })}</span>
          </li>)}</ul>
        </li>)}</ul> : <p className="muted">No work samples this week.</p>}
        <p className="muted">Only a first attempt at a fresh task counts toward independent application. Hinted attempts stay in the count.</p>
      </SpotlightCard>
    </div>}
  </section>
}
