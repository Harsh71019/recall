import { useEffect, useState } from 'react'
import { useReducedMotion } from 'motion/react'
import CountUp from './components/react-bits/CountUp'
import SpotlightCard from './components/react-bits/SpotlightCard'
import IntegrationTokens from './integration-tokens'
import { request, type Sample } from './journal'

type Summary = {
  dueReviews: number
  fadingCards: number
  day: string
  battery: { status: 'notStarted' | 'inProgress' | 'complete' | 'endedEarly'; completedTests: number; totalTests: number }
  topics: Record<string, { studyCards: number; reviewedCards: number; averageRecall: number | null }>
}

const batteryLabels = { notStarted: 'Not started', inProgress: 'In progress', complete: 'Complete', endedEarly: 'Ended early' }
const percentage = new Intl.NumberFormat(undefined, { style: 'percent', maximumFractionDigits: 0 })

export default function HomeSummary({ active, latest }: { active: boolean; latest?: Sample }) {
  const [summary, setSummary] = useState<Summary>()
  const [error, setError] = useState('')
  const [refresh, setRefresh] = useState(0)
  const reduced = useReducedMotion()
  useEffect(() => {
    if (!active) return
    let current = true
    setError('')
    request<Summary>('/home-summary').then(value => {
      if (current) setSummary(value)
    }).catch(error => {
      if (current) setError(error.message)
    })
    return () => { current = false }
  }, [active, refresh])

  return <SpotlightCard className="review-card home-summary" spotlightColor="var(--accent)" hidden={!active}>
    <div className="home-summary-heading">
      <h2>Today</h2>
      <button className="secondary compact" onClick={() => setRefresh(value => value + 1)}>Refresh overview</button>
    </div>
    {error && <p role="alert">{error}</p>}
    {!summary && !error && <p role="status" className="muted">Loading overview…</p>}
    {summary && <div className="home-metrics">
      <a href="#reviews"><strong>{reduced || summary.dueReviews === 0 ? summary.dueReviews : <CountUp to={summary.dueReviews} duration={0.35} />}</strong>Due reviews</a>
      <a href="#reviews"><strong>{summary.fadingCards}</strong>Fading cards</a>
      <a href="#attention"><strong>{summary.battery.completedTests}/{summary.battery.totalTests}</strong>
        Daily battery · {batteryLabels[summary.battery.status]}</a>
    </div>}
    {latest && <p className="muted">Latest unaided sample · <a className="home-link" href="#work-samples">{latest.task}</a></p>}
    {summary && Object.keys(summary.topics).length > 0 && <details className="health-integration">
      <summary>Predicted recall by topic</summary>
      <p className="muted">FSRS estimates on reviewed cards. Fading cards have predicted recall below 80%.</p>
      <dl className="context-metrics">{Object.entries(summary.topics).map(([topic, estimate]) => <div key={topic}>
        <dt>{topic}</dt><dd>{estimate.averageRecall === null ? 'No reviews yet' : percentage.format(estimate.averageRecall)}
          <small> · {estimate.reviewedCards}/{estimate.studyCards} reviewed</small></dd>
      </div>)}</dl>
    </details>}
    <IntegrationTokens active={active} scope="hud" />
  </SpotlightCard>
}
