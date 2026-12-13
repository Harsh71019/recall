import { useState, type FormEvent } from 'react'
import type { Rubric, Sample } from './journal'

type Update = (path: string, method: string, body: object) => Promise<boolean>

export function RubricEditor({ rubric, goal, update }: {
  rubric?: Rubric | null; goal: number; update: Update
}) {
  const [open, setOpen] = useState(false)

  async function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const criteria = String(new FormData(event.currentTarget).get('criteria')).split('\n')
      .map(criterion => criterion.trim()).filter(Boolean)
    if (await update('/rubric', 'PUT', { goal, version: rubric?.version ?? 0, criteria })) {
      setOpen(false)
    }
  }

  return <div className="rubric-editor">
    {rubric && !open && <><p className="muted">Scoring rubric · Version {rubric.version}</p>
      <ol>{rubric.criteria.map((criterion,index) => <li key={index}>{criterion}</li>)}</ol></>}
    {open ? <form onSubmit={save}>
      <label htmlFor="rubric-criteria">One criterion per line, up to eight</label>
      <textarea id="rubric-criteria" name="criteria" rows={3} required maxLength={1927}
        defaultValue={rubric?.criteria.join('\n')} />
      <div className="actions">
        <button>Save rubric version</button>
        <button type="button" className="secondary" onClick={() => setOpen(false)}>Cancel</button>
      </div>
    </form> : <button type="button" className="secondary" onClick={() => setOpen(true)}>
      {rubric ? 'Edit scoring rubric' : 'Add scoring rubric'}
    </button>}
  </div>
}

export function SampleRubric({ sample, update, pending }: { sample: Sample; update: Update; pending: boolean }) {
  const rubric = sample.rubric
  if (!rubric) return null
  const score = sample.met
  return <div className="rubric-editor">
    <p><strong>Rubric version {rubric.version}</strong>{score && ' · ' + score.filter(Boolean).length + ' / ' + rubric.criteria.length + ' met'}</p>
    {score ? <ul>{rubric.criteria.map((criterion, index) =>
      <li key={index}>{score[index] ? 'Met' : 'Missed'} · {criterion}</li>)}</ul> :
      <form onSubmit={event => {
        event.preventDefault()
        const data = new FormData(event.currentTarget)
        const met = rubric.criteria.map((_, index) => data.has('criterion-' + index))
        void update('/work-samples/' + sample.id + '/score', 'PUT', { met })
      }}>
        <p className="muted">Mark every criterion your saved answer met. Unchecked criteria count as missed.</p>
        {rubric.criteria.map((criterion,index) => <label className="analysis-toggle" key={index}>
          <input type="checkbox" name={'criterion-' + index} />{criterion}
        </label>)}
        <div className="actions"><button disabled={pending}>Save rubric score</button></div>
      </form>}
  </div>
}

export function WeeklySamples({ samples }: { samples: Sample[] }) {
  const date = new Date()
  date.setHours(0,0,0,0)
  date.setDate(date.getDate() - (date.getDay() + 6) % 7)
  return <details className="weekly-samples">
    <summary>Weekly unaided samples</summary>
    <p className="muted">Fresh tasks attempted without hints or references. Each sample keeps the rubric version used to score it.</p>
    <ul>{Array.from({ length: 4 }, (_, index) => {
      const start = new Date(date)
      start.setDate(start.getDate()-7*index)
      const end = new Date(start)
      end.setDate(end.getDate()+7)
      const week = samples.filter(sample => sample.kind === 'Fresh task' && sample.assistance === 'Unaided'
        && sample.date >= start.getTime() && sample.date < end.getTime())
      return <li key={start.getTime()}><strong>Week of {start.toLocaleDateString()}</strong>
        {week.length === 0 ? ' · No saved unaided samples' : <ul>{week.map(sample => <li key={sample.id}>
          {sample.task} · {sample.goal}{sample.met && sample.rubric
            ? ` · ${sample.met.filter(Boolean).length}/${sample.rubric.criteria.length} · rubric version ${sample.rubric.version}`
            : ' · Unscored'}
        </li>)}</ul>}
      </li>
    })}</ul>
  </details>
}
