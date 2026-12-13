import { useEffect, useState, type FormEvent } from 'react'
import { request } from './journal'

const verdictLabels = { met: 'Met', missing: 'Missing', contradicted: 'Contradicted', uncertain: 'Uncertain' }
type Verdict = keyof typeof verdictLabels
type Feedback = { verdict: Verdict; quote: string | null; explanation: string }
type Grade = {
  revision: number; status: 'queued' | 'running' | 'provisional' | 'unscored'
  model: string | null; promptVersion: string | null; verdicts: Feedback[] | null
}
type Resolution = { revision: number; gradeRevision: number; verdicts: Verdict[]; reason: string }

const statuses = {
  needsMaterial: 'Add source material to prepare questions.',
  queued: 'Question preparation queued',
  running: 'Preparing questions',
  review: 'Drafts need a source check',
  ready: 'Questions ready',
  revision: 'Drafts need revision',
}

type Question = {
  id: string
  kind: 'recall' | 'application'
  prompt: string | null
  sourceAnchor: string | null
  answerKey: string | null
  criteria: string[] | null
  answer: string | null
  priorExposure: boolean | null
  disputed: boolean
  grade: Grade | null
  resolution: Resolution | null
}
type Preparation = {
  status: keyof typeof statuses
  questions: Question[]
  material?: { provenance: 'sourceExcerpt' | 'learnerNotes'; passage: string }
}

export function SourceMaterial({ prefix }: { prefix: string }) {
  return <>
    <label htmlFor={prefix + '-type'}>Material type</label>
    <select id={prefix + '-type'} name="provenance">
      <option value="sourceExcerpt">Source excerpt or checked problem statement</option>
      <option value="learnerNotes">My notes</option>
    </select>
    <label htmlFor={prefix + '-passage'}>Excerpt or notes</label>
    <textarea id={prefix + '-passage'} name="passage" rows={4} maxLength={12000} />
  </>
}

export default function StudyQuestions({ sessionId, active, onReviewChange }: { sessionId: string; active: boolean; onReviewChange: () => void }) {
  const root = '/study/' + sessionId
  const [value, setValue] = useState<Preparation>()
  const [preview, setPreview] = useState<Preparation>()
  const [error, setError] = useState('')
  const [pending, setPending] = useState(false)

  async function refresh() {
    setValue(await request<Preparation>(root + '/preparation'))
  }

  const gradingPending = value?.questions.some(question => isPending(question.grade))

  useEffect(() => {
    if (!active) return
    let cancelled = false
    let timer: number | undefined
    const update = async () => {
      try {
        const next = await request<Preparation>(root + '/preparation')
        if (cancelled) return
        setValue(next)
        if (next.status === 'queued' || next.status === 'running' || next.questions.some(question => isPending(question.grade))) {
          timer = window.setTimeout(update, 4000)
        }
      } catch (error) {
        if (!cancelled) setError(error instanceof Error ? error.message : 'Could not load study questions.')
      }
    }
    void update()
    return () => {
      cancelled = true
      clearTimeout(timer)
    }
  }, [active, root, value?.status, gradingPending])

  async function act(action: () => Promise<void>) {
    setPending(true)
    setError('')
    try {
      await action()
      await refresh()
    } catch (error) {
      setError(error instanceof Error ? error.message : 'Could not update study questions.')
    } finally {
      setPending(false)
    }
  }

  function attach(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const { passage, provenance } = Object.fromEntries(new FormData(event.currentTarget))
    void act(() => request(root + '/preparation', 'POST', { passage, provenance }))
  }

  return <fieldset className="study-questions" disabled={pending}>
    {error && <p role="alert">{error}</p>}
    <p className="muted" role="status">{value ? statuses[value.status] : 'Loading question preparation…'}</p>
    {value?.status === 'needsMaterial' && <form onSubmit={attach}>
      <SourceMaterial prefix={'material-' + sessionId} />
      <div className="actions"><button className="secondary">Attach and prepare</button></div>
    </form>}
    {value?.status === 'revision' && <button className="secondary" onClick={() => void act(() => request(root + '/preparation/revise', 'POST'))}>Try drafting again</button>}
    {value?.status === 'review' && (!preview?.questions.length
      ? <button className="secondary" onClick={() => void act(async () => {
        setPreview(await request<Preparation>(root + '/preparation/review'))
      })}>Preview drafts and answer keys</button>
      : <>
        <p className="muted">Review the wording, quote and key against the source. Previewing exposes these questions.</p>
        {preview.material && <details className="study-entry">
          <summary>{preview.material.provenance === 'sourceExcerpt' ? 'Source excerpt' : 'Learner notes'}</summary>
          <blockquote>{preview.material.passage}</blockquote>
        </details>}
        {preview.questions.map(draft => <div key={draft.id}>
          <h3>{draft.kind === 'recall' ? 'Recall draft' : 'Application draft'}</h3>
          <p>{draft.prompt}</p>
          <AnswerKey question={draft} />
        </div>)}
        <div className="actions">
          {[true, false].map(accepted => <button key={String(accepted)} className={accepted ? undefined : 'secondary'} onClick={() => void act(async () => {
            await request(root + '/preparation/review', 'PUT', { accepted })
            setPreview(undefined)
          })}>{accepted ? 'Approve both questions' : 'Mark for revision'}</button>)}
        </div>
      </>)}
    {value?.status === 'ready' && value.questions.map(question => {
      const path = root + '/questions/' + question.id
      return <div key={question.id}>
        <h3>{question.kind === 'recall' ? 'Recall question' : 'Application question'}</h3>
        {question.prompt ? <>
          <p>{question.prompt}</p>
          {question.answer ? <>
            <p className="answer">{question.answer}</p>
            <AnswerKey question={question} />
            {question.grade && <GradeReview question={question} submit={input => void act(async () => {
              await request(path + '/resolution', 'PUT', input)
              onReviewChange()
            })} regrade={revision => void act(() => request(path + '/regrade', 'POST', { revision }))} />}
            {question.disputed ? <p className="muted">Disputed · awaiting owner review</p>
              : <button className="secondary compact" onClick={() => void act(async () => {
                await request(path + '/dispute', 'PUT')
                onReviewChange()
              })}>Dispute grade or flag question</button>}
          </> : <form onSubmit={event => {
            event.preventDefault()
            const answer = new FormData(event.currentTarget).get('answer')
            void act(async () => {
              await request(path + '/answer', 'PUT', { answer })
              onReviewChange()
            })
          }}>
            <label htmlFor={question.id + '-answer'}>First answer</label>
            <textarea name="answer" id={question.id + '-answer'} rows={4} maxLength={8000} required />
            <div className="actions"><button>Save answer</button></div>
          </form>}
        </> : value.questions.some(item => item.kind === 'recall' && item.answer) ? <form onSubmit={event => {
          event.preventDefault()
          const exposure = new FormData(event.currentTarget).get('exposure')
          void act(() => request(path + '/open', 'PUT', { priorExposure: exposure === 'seen' }))
        }}>
          <label htmlFor={question.id + '-exposure'}>Did you preview the draft or see a related solution?</label>
          <select id={question.id + '-exposure'} name="exposure" defaultValue="" required>
            <option value="" disabled>Choose an answer</option>
            <option value="seen">Yes</option>
            <option value="unseen">No</option>
          </select>
          <div className="actions"><button>Reveal application question</button></div>
        </form> : <p className="muted">Save the recall answer to unlock the application question.</p>}
      </div>
    })}
  </fieldset>
}

function AnswerKey({ question }: { question: Question }) {
  return <>
    <blockquote>{question.sourceAnchor}</blockquote>
    <p className="answer">{question.answerKey}</p>
    <ul>{question.criteria?.map((criterion, index) => <li key={index}>{criterion}</li>)}</ul>
  </>
}

function isPending(grade: Grade | null) {
  return grade?.status === 'queued' || grade?.status === 'running'
}

function GradeReview({ question, submit, regrade }: {
  question: Question
  submit: (input: { expectedRevision: number; gradeRevision: number; verdicts: Verdict[]; reason: string }) => void
  regrade: (revision: number) => void
}) {
  const { grade, resolution } = question
  if (!grade) return null
  const criteria = question.criteria ?? []
  const formKey = [grade.revision, grade.status, resolution?.revision, question.disputed].join('-')
  const prefix = question.id + '-grade-'

  function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (!grade) return
    const values = new FormData(event.currentTarget)
    const verdicts = criteria.map((_, index) => values.get('criterion-' + index) as Verdict)
    submit({
      expectedRevision: resolution?.revision ?? 0,
      gradeRevision: grade.revision,
      verdicts,
      reason: String(values.get('reason') ?? ''),
    })
  }

  return <section className="study-grade" aria-label="Rubric grading">
    {isPending(grade) && <p role="status" className="muted">Rubric feedback {grade.status === 'queued' ? 'queued' : 'in progress'}</p>}
    {grade.status === 'unscored' && <p className="muted">Unscored · the grader returned insufficient evidence.</p>}
    {grade.verdicts && <>
      <h4>Provisional feedback</h4>
      <ul className="study-verdicts">{grade.verdicts.map((item, index) => <li key={index}>
        <strong>{verdictLabels[item.verdict]}</strong> · {criteria[index]}
        {item.quote && <blockquote>{item.quote}</blockquote>}
        <p>{item.explanation}</p>
      </li>)}</ul>
    </>}
    {grade.model && <p className="muted">{grade.model} · {grade.promptVersion} · Revision {grade.revision}</p>}
    {resolution && <p><strong>Owner review</strong> · {resolution.verdicts.map(value => verdictLabels[value]).join(', ')}
      {resolution.reason && <span className="answer">{resolution.reason}</span>}
    </p>}
    <details className="study-entry">
      <summary>{resolution ? 'Update owner review' : 'Review rubric yourself'}</summary>
      <form key={formKey} onSubmit={save}>
        {criteria.map((criterion, index) => <div key={index}>
          <label htmlFor={prefix + index}>{criterion}</label>
          <select id={prefix + index} name={'criterion-' + index} required
            defaultValue={resolution?.verdicts[index] ?? ''}>
            <option value="" disabled>Choose a verdict</option>
            {Object.entries(verdictLabels).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
          </select>
        </div>)}
        <label htmlFor={prefix + 'reason'}>Notes <small>Optional</small></label>
        <textarea id={prefix + 'reason'} name="reason" rows={2} maxLength={1500} defaultValue={resolution?.reason} />
        <div className="actions"><button>Save owner review</button></div>
      </form>
    </details>
    {!isPending(grade) && (question.disputed || grade.status === 'unscored') && <div className="actions">
      <button className="secondary compact" onClick={() => regrade(grade.revision)}>Queue another grade</button>
    </div>}
  </section>
}
