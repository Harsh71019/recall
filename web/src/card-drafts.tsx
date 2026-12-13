import { useEffect, useState } from 'react'
import SpotlightCard from './components/react-bits/SpotlightCard'
import { request } from './journal'

type Draft = {
  id: string
  kind: 'basic' | 'cloze'
  front: string
  back: string
  sourceAnchor: string
  source: string
  locator: string
}

/** Review cards the study agent drafted from saved passages, approved one tap at a time. */
export default function CardDrafts({ active, online, onAccepted }: { active: boolean; online: boolean; onAccepted: () => void }) {
  const [drafts, setDrafts] = useState<Draft[]>([])
  const [editing, setEditing] = useState<string>()
  const [pending, setPending] = useState(false)
  const [error, setError] = useState('')

  useEffect(() => {
    if (!active || !online) return
    request<Draft[]>('/card-drafts').then(setDrafts, () => setError('Could not load suggested cards.'))
  }, [active, online])

  async function decide(draft: Draft, accept: boolean, form?: HTMLFormElement) {
    setPending(true)
    setError('')
    try {
      const fields = form && new FormData(form)
      const edited = (name: string, original: string) => {
        const value = String(fields?.get(name) ?? '').trim()
        return value && value !== original ? value : undefined
      }
      await request('/card-drafts/' + draft.id, 'POST', {
        accept,
        front: accept ? edited('front', draft.front) : undefined,
        back: accept ? edited('back', draft.back) : undefined,
      })
      setDrafts(current => current.filter(item => item.id !== draft.id))
      setEditing(undefined)
      if (accept) onAccepted()
    } catch (error) {
      setError(error instanceof Error ? error.message : 'Could not save that decision.')
    } finally {
      setPending(false)
    }
  }

  if (!online || (drafts.length === 0 && !error)) return null
  return <SpotlightCard className="review-card card-drafts" spotlightColor="var(--accent)">
    <h2>Suggested cards <span className="muted">· {drafts.length}</span></h2>
    <p className="muted">Drafted from your study passages. Keep the ones worth remembering.</p>
    {error && <p role="alert">{error}</p>}
    <ul className="card-draft-list">
      {drafts.slice(0, 5).map(draft => <li key={draft.id}>
        <p className="muted">{draft.source} · {draft.locator} · {draft.kind === 'cloze' ? 'Cloze' : 'Question'}</p>
        {editing === draft.id
          ? <form onSubmit={event => { event.preventDefault(); void decide(draft, true, event.currentTarget) }}>
            <label>Front<textarea name="front" defaultValue={draft.front} maxLength={1000} required /></label>
            <label>Back<textarea name="back" defaultValue={draft.back} maxLength={3000} required /></label>
            <div className="actions">
              <button disabled={pending}>Save card</button>
              <button type="button" className="secondary" disabled={pending} onClick={() => setEditing(undefined)}>Cancel</button>
            </div>
          </form>
          : <>
            <p className="card-draft-front">{draft.front}</p>
            <p>{draft.back}</p>
            <blockquote className="muted">“{draft.sourceAnchor}”</blockquote>
            <div className="actions">
              <button disabled={pending} onClick={() => void decide(draft, true)}>Keep</button>
              <button className="secondary" disabled={pending} onClick={() => setEditing(draft.id)}>Edit</button>
              <button className="secondary" disabled={pending} onClick={() => void decide(draft, false)}>Skip</button>
            </div>
          </>}
      </li>)}
    </ul>
    {drafts.length > 5 && <p className="muted">{drafts.length - 5} more after these.</p>}
  </SpotlightCard>
}
