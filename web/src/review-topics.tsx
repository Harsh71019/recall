import { useState, type FormEvent } from 'react'
import SpotlightCard from './components/react-bits/SpotlightCard'
import { request } from './journal'

export type TopicPolicy = {
  topic: string
  revision: number
  retentionPercent: number | null
  family: string | null
  interleave: boolean
}

export default function ReviewTopics({ topics, online, pending, onSave }: {
  topics: TopicPolicy[]
  online: boolean
  pending: boolean
  onSave: (save: () => Promise<void>) => void
}) {
  const [selected, select] = useState('')
  const topic = topics.find(item => item.topic === selected) ?? topics[0]
  if (!topic) return null

  function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const form = new FormData(event.currentTarget)
    const retention = String(form.get('retention') ?? '').trim()
    const family = String(form.get('family') ?? '').trim()
    onSave(async () => {
      await request<TopicPolicy>('/review-topics', 'PUT', {
        topic: topic.topic, expectedRevision: topic.revision,
        retentionPercent: retention ? Number(retention) : null,
        family: family || null, interleave: form.has('interleave'),
      })
    })
  }

  return <SpotlightCard className="review-card retention-card" spotlightColor="var(--accent)">
    <details>
      <summary>Topic review settings</summary>
      <div className="sample-body">
        <label htmlFor="review-settings-topic">Review topic</label>
        <select id="review-settings-topic" value={topic.topic} onChange={event => select(event.target.value)}>
          {topics.map(item => <option key={item.topic}>{item.topic}</option>)}
        </select>
        <form key={topic.topic + '\0' + topic.revision} onSubmit={save}>
          <label htmlFor="topic-retention">Target retention (%)</label>
          <input id="topic-retention" name="retention" type="number" min="70" max="99" step="1"
            placeholder="90" defaultValue={topic.retentionPercent ?? ''} />
          <p className="muted">Leave blank to use 90%. Changes apply the next time you rate a card.</p>
          <label htmlFor="topic-family">Related topic family</label>
          <input id="topic-family" name="family" maxLength={120} defaultValue={topic.family ?? ''} />
          <p className="muted">Give related topics the same family name to alternate their due cards.</p>
          <label className="review-topic-toggle"><input type="checkbox" name="interleave" defaultChecked={topic.interleave} />
            Interleave this topic
          </label>
          <div className="actions"><button disabled={pending || !online}>Save review settings</button></div>
        </form>
      </div>
    </details>
  </SpotlightCard>
}
