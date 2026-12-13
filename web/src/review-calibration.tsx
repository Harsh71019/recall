import SpotlightCard from './components/react-bits/SpotlightCard'

type Bin = { count: number; predicted: number; observed: number }
type Metrics = { logLoss: number; rmseBins: number; bins: Bin[] }
type Report = {
  cutoff: number
  trainCount: number
  holdoutCount: number
  defaults: Metrics
  active: Metrics
  candidate: Metrics
}
type Fit = {
  eligibleReviews: number
  evaluatedAt: string
  status: 'accepted' | 'rejected' | 'insufficient'
  report: Report | null
}

export type Calibration = {
  activeModelId: string
  eligibleReviews: number
  nextFitAt: string | null
  latest: Fit | null
}

const styles = [
  { name: 'Default weights', color: '#b4b9c7', key: 'defaults' },
  { name: 'Active at evaluation', color: '#dec18d', key: 'active' },
  { name: 'Candidate weights', color: '#85b9ff', key: 'candidate' },
] as const

const percentage = new Intl.NumberFormat(undefined, { style: 'percent', maximumFractionDigits: 1 })
const score = new Intl.NumberFormat(undefined, { minimumFractionDigits: 3, maximumFractionDigits: 4 })

export default function ReviewCalibration({ value }: { value: Calibration }) {
  const latest = value.latest
  const report = latest?.report

  return <SpotlightCard className="review-card retention-card" spotlightColor="var(--accent)">
    <h2>FSRS calibration</h2>
    <p className="muted">{value.eligibleReviews} eligible due reviews · {value.activeModelId.startsWith('fsrs-6-personal-')
      ? 'Personal weights active' : 'Default weights active'}</p>
    {!latest && <p>{value.eligibleReviews < 400 ? 'The initial fit requires 400 due reviews.' : 'Eligible for an initial fit.'}</p>}
    {latest?.status === 'insufficient' && <p>The last evaluation did not have a usable chronological split.</p>}
    {value.nextFitAt ? <p className="muted">{Date.parse(value.nextFitAt) <= Date.now()
      ? 'Eligible for a monthly fit.' : 'Next monthly fit eligible ' + new Date(value.nextFitAt).toLocaleDateString() + '.'}</p>
      : latest && value.eligibleReviews < 1000 && <p className="muted">Monthly fits begin at 1,000 due reviews.</p>}
    {latest && report && <details className="study-entry">
      <summary>{latest.status === 'accepted' ? 'Last candidate activated' : 'Last candidate did not qualify'}</summary>
      <p className="muted">{report.trainCount} training · {report.holdoutCount} holdout reviews from {new Date(report.cutoff).toLocaleDateString()}</p>
      <svg className="calibration-plot" role="img" aria-label="Calibration chart of predicted recall against observed recall"
        viewBox="0 0 310 243">
        <path d="M52 15v172h224 M52 187L276 15" stroke="#78839a" strokeWidth="1" fill="none" />
        {[0, 25, 50, 75, 100].map(tick => <g key={tick} fill="#b4b9c7" fontSize="10">
          <text x={52 + tick * 2.24} y="204" textAnchor="middle">{tick}%</text>
          <text x="43" y={190 - tick * 1.72} textAnchor="end">{tick}%</text>
        </g>)}
        <text x="164" y="225" fill="#b4b9c7" fontSize="12" textAnchor="middle">Predicted recall</text>
        <text transform="translate(12,101) rotate(-90)" fill="#b4b9c7" fontSize="12" textAnchor="middle">Observed recall</text>
        {styles.flatMap(series => report[series.key].bins.map((bin, index) =>
          <circle key={series.key + index} cx={52 + bin.predicted * 224} cy={187 - bin.observed * 172}
            r={3 + Math.min(3, Math.sqrt(bin.count) / 2)} fill={series.color} fillOpacity=".68" stroke={series.color}>
            <title>{series.name} · {bin.count} reviews · {percentage.format(bin.predicted)} predicted · {percentage.format(bin.observed)} observed</title>
          </circle>
        ))}
      </svg>
      <ul className="calibration-results">
        {styles.map(series => <li key={series.key}>
          <strong style={{ color: series.color }}>{series.name}</strong>
          {' · Log loss ' + score.format(report[series.key].logLoss) + ' · RMSE(bins) ' + score.format(report[series.key].rmseBins)}
          <details>
            <summary>Probability bins</summary>
            <ul>{report[series.key].bins.map((bin, index) =>
              <li key={index}>{percentage.format(bin.predicted)} predicted · {percentage.format(bin.observed)} observed · {bin.count} reviews</li>
            )}</ul>
          </details>
        </li>)}
      </ul>
    </details>}
  </SpotlightCard>
}
