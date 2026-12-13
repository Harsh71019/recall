import SpotlightCard from './components/react-bits/SpotlightCard'

const evidence = [
  {
    title: 'Delayed recall',
    strength: 'Strong evidence for spaced practice',
    definition: 'The number of eligible due reviews you recalled after at least one day. Hard, Good, and Easy count as recall. Again counts as a miss.',
    interpretation: 'The approximate 95% Wilson interval appears after 30 eligible reviews. Reviews of the same card can be correlated, which may make the interval too narrow. FSRS schedules reviews from a model of recall.',
    sources: [{ label: 'Cepeda et al., spacing review', href: 'https://doi.org/10.1037/0033-2909.132.3.354' }],
  },
  {
    title: 'Vigilance',
    strength: 'Moderate evidence for this use',
    definition: 'The short test counts responses of at least 355 ms as lapses. The long test uses 500 ms. Missed responses count as lapses. Mean reciprocal response time averages response speed for valid responses in inverse seconds.',
    interpretation: 'Sleep-loss research found large effects on lapses and response speed under total sleep deprivation. Compare sessions on the same setup and keep the short and long protocols separate. Browser input and display delay still affect the measurements.',
    sources: [
      { label: 'Basner and Dinges, 10-minute PVT', href: 'https://pmc.ncbi.nlm.nih.gov/articles/PMC3079937/' },
      { label: 'Basner et al., 3-minute PVT', href: 'https://pmc.ncbi.nlm.nih.gov/articles/PMC3197786/' },
    ],
  },
  {
    title: 'Go/No-Go',
    strength: 'Moderate evidence for this use',
    definition: 'A commission error is a response to 3. An omission is a missing response to another digit. The response time coefficient of variation is the sample standard deviation divided by the mean for Go responses.',
    interpretation: 'Published test–retest ICC estimates for related Go/No-Go measures were about 0.76 for commission errors and 0.63–0.74 for Go time. Those estimates describe one study’s participants and protocols. Recall’s browser implementation still needs its own reliability checks.',
    sources: [{ label: 'Hedge et al., task reliability', href: 'https://doi.org/10.3758/s13428-017-0935-1' }],
  },
  {
    title: 'Digit span',
    strength: 'Moderate evidence for this use',
    definition: 'The longest sequence recalled correctly and total trials correct, reported separately for original and reverse order.',
    interpretation: 'Direction and presentation timing affect what you are measuring. Repeated test scores can also change as the procedure becomes familiar. Compare the same direction across sessions.',
    sources: [{ label: 'Bartels et al., repeat testing', href: 'https://doi.org/10.1186/1471-2202-11-118' }],
  },
  {
    title: '2-back',
    strength: 'Mixed evidence, optional task',
    definition: 'A match is a letter equal to the one shown two trials earlier. Sensitivity (d′) compares the match hit rate with the false-alarm rate on other letters, using a log-linear correction so perfect or zero rates stay finite.',
    interpretation: 'Published split-half reliability for n-back variants ranged from 0.26 to 0.86, and its correlations with other working-memory tasks were weak and inconsistent. Recall keeps it outside the daily battery and shows its own split-half consistency in Trends.',
    sources: [{ label: 'Jaeggi et al., n-back validity', href: 'https://doi.org/10.1080/09658211003702171' }],
  },
  {
    title: 'Practice-adjusted trends',
    strength: 'Exploratory personal evidence',
    definition: 'Recall fits a robust practice curve for one metric, test version, device and refresh-rate tier. It compares later sessions with the first 14 eligible sessions after the fitted gain levels off.',
    interpretation: 'The shaded band describes the spread of those baseline scores. The post-baseline trend uses Theil–Sen slopes and resamples whole calendar weeks for an exploratory interval. A split-half correlation describes consistency within the task across paired sessions. Different-day measurement error still needs separate validation.',
    sources: [
      { label: 'Bartels et al., repeat testing', href: 'https://doi.org/10.1186/1471-2202-11-118' },
      { label: 'Pronk et al., split-half reliability', href: 'https://doi.org/10.3758/s13423-021-01948-3' },
    ],
  },
  {
    title: 'Personal repeatability',
    strength: 'Exploratory personal evidence',
    definition: 'Repeat scores under comparable conditions describe day-to-day variation for one test and device. Recall compares changes between adjacent reference-week averages using a later set of weeks held out from fitting.',
    interpretation: 'The reference interval is shown after the held-out check passes. Those checks depend on the logged conditions and include day-to-day biological variation.',
    sources: [{ label: 'Reliable change and the error of a difference', href: 'https://doi.org/10.1017/S1754470X22000484' }],
  },
  {
    title: 'Learning and next-day attention',
    strength: 'Exploratory personal evidence',
    definition: 'The estimated difference in today’s practice-adjusted score per extra 30 minutes of learning yesterday. Recall uses one score per day after baseline and requires 84 days with a learning log and complete test context.',
    interpretation: 'The model adjusts for calendar trend and recorded sleep, caffeine, local test time, and exercise when they vary. The 95% interval resamples whole weeks. Unmeasured factors and missing logs can influence the association.',
    sources: [{ label: 'Newey–West and missing observations', href: 'https://www.federalreserve.gov/pubs/ifdp/2012/1060/IFDP1060.htm' }],
  },
  {
    title: 'Work samples and focus blocks',
    strength: 'Personal tracking measures',
    definition: 'Recorded duration, assistance, and task completion reflect the work you logged. A work sample can preserve your first answer and what helped you return to the task.',
    interpretation: 'Compare work on similarly difficult tasks with similar assistance. Your sample history gives you concrete examples to review.',
    sources: [],
  },
  {
    title: 'Paired experiment',
    strength: 'Exploratory personal evidence',
    definition: 'A fixed number of pairs compares task completion after breath practice and quiet sitting. The exact randomization test evaluates the paired differences when all planned outcomes are available.',
    interpretation: 'A small experiment has limited precision. You know the assignment before studying, so expectations can influence the outcome.',
    sources: [],
  },
]

export default function Evidence({ active }: { active: boolean }) {
  return <section id="evidence" hidden={!active} aria-labelledby="evidence-title">
    <div className="page-heading"><h1 id="evidence-title">Evidence</h1></div>
    <div className="evidence-grid">
      {evidence.map(item => <SpotlightCard className="review-card" key={item.title} spotlightColor="var(--accent)">
        <h2>{item.title}</h2>
        <p className="eyebrow">{item.strength}</p>
        <p>{item.definition}</p>
        <p className="muted">{item.interpretation}</p>
        {item.sources.length > 0 && <ul className="evidence-sources">{item.sources.map(source => <li key={source.href}>
          <a href={source.href}>{source.label}</a>
        </li>)}</ul>}
      </SpotlightCard>)}
    </div>
  </section>
}
