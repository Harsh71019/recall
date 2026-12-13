import { lazy, Suspense, useEffect, useState } from 'react'
import SpotlightCard from './components/react-bits/SpotlightCard'
import { calendarBursts, cohortKey, cohortName, estimate, formatDay, number, type Cohort, type LearningAssociation, type ReferenceCalibration, type Series } from './analysis-data'
import { request } from './journal'

const Chart = lazy(() => import('./analysis-chart'))

export default function AnalysisDashboard() {
  const [cohorts, setCohorts] = useState<Cohort[]>()
  const [cohort, setCohort] = useState('')
  const [metric, setMetric] = useState('')
  const [series, setSeries] = useState<Series>()
  const [adjusted, setAdjusted] = useState(false)
  const [error, setError] = useState('')
  const [refresh, setRefresh] = useState(0)
  const selected = cohorts?.find(item => cohortKey(item) === cohort)

  useEffect(() => {
    let canceled = false
    request<Cohort[]>('/analysis').then(result => {
      if (canceled) return
      setCohorts(result)
      setCohort(current => result.some(item => cohortKey(item) === current)
        ? current : result[0] ? cohortKey(result[0]) : '')
    }).catch(error => {
      if (!canceled) setError(error.message)
    })
    return () => { canceled = true }
  }, [refresh])

  useEffect(() => {
    if (!selected) return
    const chosen = selected.metrics.find(item => item.id === metric) ?? selected.metrics[0]
    if (!chosen) return
    let canceled = false
    setSeries(undefined)
    setError('')
    setAdjusted(false)
    request<Series>('/analysis/' + cohort + '/' + chosen.id).then(result => {
      if (!canceled) setSeries(result)
    }).catch(error => {
      if (!canceled) setError(error.message)
    })
    return () => { canceled = true }
  }, [cohort, metric, selected])

  const analysis = series?.analysis
  const excluded = analysis ? analysis.points.length - analysis.anchorCount : 0
  const plateau = analysis?.points.find(row => row.session === analysis.plateauSession)

  return <section id="analysis" aria-labelledby="analysis-title">
    <div className="page-heading"><h1 id="analysis-title">Attention trends</h1></div>
    {error && <div className="recovery"><p role="alert">{error}</p>
      <button className="secondary" onClick={() => {setError('');setRefresh(value => value+1)}}>Retry</button>
    </div>}
    <SpotlightCard className="review-card" spotlightColor="var(--accent)">
      {!cohorts && !error && <p role="status">Loading assessments…</p>}
      {cohorts?.length === 0 && <>
        <h2>Collecting data</h2>
        <p className="muted">Save attention assessments to see results by protocol, device and refresh-rate tier.</p>
        <a href="#attention" className="action-link">Go to Attention</a>
      </>}
      {selected && <div className="analysis-selects fields">
        <div><label htmlFor="analysis-cohort">Testing setup</label><select id="analysis-cohort" value={cohort} onChange={event => {
          setCohort(event.target.value)
          setMetric('')
          setSeries(undefined)
        }}>
          {cohorts?.map(item => <option key={cohortKey(item)} value={cohortKey(item)}>{cohortName(item)}</option>)}
        </select></div>
        <div><label htmlFor="analysis-metric">Metric</label><select id="analysis-metric" value={selected.metrics.some(item => item.id === metric) ? metric : selected.metrics[0]?.id}
          onChange={event => {setMetric(event.target.value); setSeries(undefined)}}>
          {selected.metrics.map(item => <option key={item.id} value={item.id}>{item.label}</option>)}
        </select></div>
      </div>}
      {selected && <p className="muted">{selected.validSessions} valid {selected.validSessions === 1 ? 'session' : 'sessions'} · {selected.referenceSessions > 0 && selected.referenceSessions + ' reference · '}{selected.interruptions} interrupted · device {selected.deviceId.slice(0, 8)}</p>}
      {selected && !analysis && !error && <p role="status">Computing this series…</p>}
      {analysis && series && <>
        <div className="analysis-message">
          {!analysis.curve && <p><strong>Collecting data:</strong> {analysis.anchorCount} of 8 eligible sessions for a practice fit.</p>}
          {analysis.curve && !plateau && <p><strong>Learning the test.</strong> A baseline starts after the practice curve levels off.</p>}
          {analysis.curve && <p className="muted">
            {analysis.curve.model.kind === 'boundedExponential'
              ? `Robust exponential fit · time constant ${analysis.curve.model.tau} sessions`
              : 'Robust log-linear fit'}
            {' · '}Residual noise estimate {number(analysis.curve.residualNoise)} {series.metric.unit}
          </p>}
          {plateau && <p>Practice plateau confirmed at session {plateau.session} ({formatDay(plateau.day)}).</p>}
          {plateau && !analysis.baseline && <p><strong>Collecting baseline:</strong> {analysis.baselineEligible} of 14 eligible post-plateau sessions.</p>}
          {analysis.baseline && <p><strong>Personal baseline:</strong> {number(analysis.baseline.center)} {series.metric.unit}
            {' · '}descriptive spread ±{number(analysis.baseline.standardDeviation)} · {analysis.baseline.count} sessions</p>}
          {excluded > 0 && <p className="muted">
            {excluded} {excluded === 1 ? 'session' : 'sessions'} excluded from fitting due to under six hours of sleep or under 20 minutes since waking.
          </p>}
        </div>
        {analysis.baseline && <label className="analysis-toggle">
          <input type="checkbox" checked={adjusted} onChange={event => setAdjusted(event.target.checked)} />
          Show practice-adjusted scores and baseline band
        </label>}
        {analysis.points.length > 0 && <Suspense fallback={<p>Loading chart…</p>}>
          <Chart series={series} adjusted={adjusted} />
        </Suspense>}
        {!analysis.points.length && <p className="muted">No usable observations for this metric.</p>}
        {series.metric.splitSupported && <div className="analysis-details">
          <h3>Split-half consistency</h3>
          <p className="muted">{analysis.splitHalf.correlation === null
            ? `${analysis.splitHalf.pairedSessions} paired post-plateau sessions. The estimate needs at least 14 and variation in both halves.`
            : `${analysis.splitHalf.pairedSessions} paired post-plateau sessions · correlation ${number(analysis.splitHalf.correlation)}${analysis.splitHalf.spearmanBrown === null
              ? '' : ` · Spearman–Brown ${number(analysis.splitHalf.spearmanBrown)}`}`}</p>
        </div>}
        {analysis.baseline && <div className="analysis-details">
          <h3>Exploratory post-baseline trend</h3>
          {analysis.trend ? <p>
            {estimate(analysis.trend.slopePerWeek)} {series.metric.unit} per week · 95% weekly-block interval
            {' '}{analysis.trend.interval95.map(estimate).join(' to ')}
            {' · '}{analysis.trend.days} distinct days in {analysis.trend.weeks} weeks
          </p> : <p className="muted">
            Collecting data: {analysis.trendDays} of 28 distinct post-baseline days, with at least six calendar weeks needed for a block interval.
          </p>}
        </div>}
        <ReferencePanel value={series.reference} unit={series.metric.unit} />
        <AssociationPanel value={series.learningAssociation} unit={series.metric.unit} />
        {analysis.bursts.length > 0 && <details className="analysis-details">
          <summary>Weekly means</summary>
          <p className="muted">Each day has equal weight. A weekly mean needs at least four distinct testing days.</p>
          <div className="analysis-table"><table>
            <thead><tr><th scope="col">Week of</th><th scope="col">Days tested</th><th scope="col">Mean ({series.metric.unit})</th></tr></thead>
            <tbody>{calendarBursts(analysis.bursts).map(week => <tr key={week.startDay}>
              <td>{formatDay(week.startDay)}</td><td>{week.distinctDays}</td><td>{week.mean === null ? '—' : number(week.mean)}</td>
            </tr>)}</tbody>
          </table></div>
        </details>}
        {analysis.points.length > 0 && <details className="analysis-details">
          <summary>Session data</summary>
          <div className="analysis-table"><table>
            <thead><tr><th scope="col">Session</th><th scope="col">Date</th><th scope="col">Observed</th><th scope="col">Fitted</th><th scope="col">Adjusted</th><th scope="col">Included in fit</th></tr></thead>
            <tbody>{analysis.points.map(row => <tr key={row.session}>
              <td>{row.session}</td><td>{formatDay(row.day)}</td><td>{number(row.value)}</td>
              <td>{row.fitted === null ? '—' : number(row.fitted)}</td>
              <td>{row.adjusted === null ? '—' : number(row.adjusted)}</td><td>{row.anchor ? 'Yes' : 'No'}</td>
            </tr>)}</tbody>
          </table></div>
        </details>}
      </>}
    </SpotlightCard>
  </section>
}


const adjustmentLabels: Record<string, string> = {
  sleep: 'sleep', caffeine: 'caffeine before the test', timeOfDay: 'local test time', exercise: 'logged exercise',
}

function AssociationPanel({ value, unit }: { value: LearningAssociation; unit: string }) {
  const analysis = value.estimate
  return <div className="analysis-details">
    <h3>Yesterday’s learning and today’s score</h3>
    {value.state === 'baselinePending' && <p className="muted">Pairing starts after your testing baseline.</p>}
    {value.state === 'collecting' && <p><strong>Collecting data:</strong> {value.pairedDays} of {value.minimumDays} paired days.</p>}
    {value.state === 'insufficientVariation' && <p>
      {value.pairedDays} paired days. The data do not support a stable estimate with these adjustments.
    </p>}
    {!analysis && value.testedDays > 0 && <p className="muted">
      {value.testedDays} days tested after baseline · {value.missingLearning} missing the previous day’s learning log
      {' · '}{value.missingContext} missing test context
    </p>}
    {analysis && <>
      <p><strong>{estimate(analysis.perThirtyMinutes)} {unit}</strong> per additional 30 minutes of logged learning yesterday
        {' · 95% weekly-block interval '}{analysis.interval95.map(estimate).join(' to ')} {unit}</p>
      <p className="muted">{value.pairedDays} paired days over {analysis.weeks} calendar weeks. This association cannot establish cause.</p>
      <details className="analysis-details">
        <summary>Model and uncertainty</summary>
        <p>Practice-adjusted scores and learning minutes with a linear calendar trend removed. Adjusted for calendar time
          {analysis.adjustedFor.length > 0 && ', ' + analysis.adjustedFor.map(item => adjustmentLabels[item] ?? item).join(', ')}.</p>
        {analysis.heldConstant.length > 0 && <p>Constant across these days{' '}{analysis.heldConstant.map(item => adjustmentLabels[item] ?? item).join(', ')}.</p>}
        <p>Newey–West standard error {estimate(analysis.neweyWestSe)} {unit} at {analysis.lagDays} calendar-day lags
          {' · '}{analysis.validResamples} usable weekly resamples.</p>
      </details>
    </>}
  </div>
}


const percentage = new Intl.NumberFormat(undefined, {style: 'percent', maximumFractionDigits: 1})

function ReferencePanel({ value, unit }: { value: ReferenceCalibration; unit: string }) {
  return <details className="analysis-details">
    <summary>Personal repeatability and weekly interval checks</summary>
    {!value.baselineReady && <p className="muted">Reference checks start after a regular testing baseline is available.</p>}
    {value.baselineReady && !value.conditions.length && <p className="muted">
      Use the stable reference option before testing on comparable days. The check uses recorded sleep, wake time and caffeine.
    </p>}
    {value.baselineReady && value.excluded > 0 && <p className="muted">
      {value.excluded} tagged sessions fell before the baseline or outside the reference conditions.
    </p>}
    {value.conditions.map(({ caffeine, results }) => {
      const weekly = results.weekly
      return <div key={String(caffeine)} className="analysis-details">
        <h4>{caffeine ? 'Caffeine before testing' : 'No caffeine before testing'}</h4>
        {results.dailySpread === null ? <p>Collecting data: {results.days} of {results.minimumDays} reference days.</p>
          : <p>{results.days} reference days · daily score spread {number(results.dailySpread)} {unit}</p>}
        {results.adjacentDifferenceSpread !== null && results.meanAdjacentDifference !== null && <p>
          {results.adjacentPairs} consecutive-day pairs · difference spread {number(results.adjacentDifferenceSpread)} {unit}
          {' · '}mean difference {number(results.meanAdjacentDifference)} {unit}
        </p>}
        {weekly && <>
          <p>{weekly.trainingPairs} of {weekly.minimumTrainingPairs} training week pairs needed for a candidate interval
            {' · '}{weekly.heldOutPairs} held-out week pairs, minimum {weekly.minimumHeldOutPairs}.</p>
          {weekly.coverage !== null && <p>{percentage.format(weekly.coverage)} observed coverage · {weekly.outside} outside the candidate interval
            {' · '}holdout began {formatDay(weekly.holdoutStartDay)}.</p>}
          {weekly.falseAlertInterval95 && <p className="muted">
            Approximate 95% interval for the fraction outside the candidate interval{' '}
            {weekly.falseAlertInterval95.map(rate => percentage.format(rate)).join(' to ')}.
          </p>}
          {weekly.validatedHalfWidth !== null ? <p><strong>Reference interval passed the holdout check.</strong>
            {' ±'}{number(weekly.validatedHalfWidth)} {unit} for a difference between consecutive reference-week averages.</p>
            : <p className="muted">{weekly.status === 'failed'
              ? 'The candidate interval did not meet the held-out coverage criteria.'
              : weekly.status === 'zeroSpread' ? 'The training week differences have too little spread to set an interval.'
              : 'Weekly comparison interval awaiting validation.'}</p>}
        </>}
      </div>
    })}
    <p className="muted">These spreads include changes between days. Each week needs at least four scored days. Reference checks do not trigger alerts.</p>
  </details>
}
