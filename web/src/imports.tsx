import { useState, type ChangeEvent, type FormEvent } from 'react'
import SpotlightCard from './components/react-bits/SpotlightCard'
import { apiFetch, request } from './journal'

type AnkiSummary = {
  imported: number; withHistory: number; reviews: number; alreadyImported: number
  suspendedSkipped: number; tooLong: number; empty: number
}
type Solve = { problem: string; url?: string; day: string }

const MAX_PACKAGE = 200 * 1024 * 1024

function plural(count: number, one: string, many = one + 's') {
  return `${count.toLocaleString()} ${count === 1 ? one : many}`
}

function ankiLine(summary: AnkiSummary) {
  const parts = [`${plural(summary.imported, 'card')} imported`]
  if (summary.withHistory) parts.push(`${plural(summary.reviews, 'past review')} replayed on ${plural(summary.withHistory, 'card')}`)
  if (summary.alreadyImported) parts.push(`${plural(summary.alreadyImported, 'card')} already here`)
  if (summary.suspendedSkipped) parts.push(`${plural(summary.suspendedSkipped, 'suspended card')} skipped`)
  if (summary.empty) parts.push(`${plural(summary.empty, 'card')} with an empty side skipped`)
  if (summary.tooLong) parts.push(`${plural(summary.tooLong, 'card')} too long to import`)
  return parts.join(' · ')
}

function title(slug: string) {
  return slug.split('-').map(word => word && word[0].toUpperCase() + word.slice(1)).join(' ')
}

function validDay(value: string) {
  const day = value.trim().slice(0, 10)
  return /^\d{4}-\d{2}-\d{2}$/.test(day) && !Number.isNaN(Date.parse(day + 'T12:00:00Z')) ? day : undefined
}

/** A tracker export keyed by LeetCode slug, such as `{ "two-sum": { "lastReviewed": "2026-11-02" } }`. */
function fromProgress(data: unknown): Solve[] {
  if (!data || typeof data !== 'object' || Array.isArray(data)) throw new Error('Expected an object keyed by problem slug.')
  const solves: Solve[] = []
  for (const [slug, entry] of Object.entries(data as Record<string, unknown>)) {
    if (!entry || typeof entry !== 'object') continue
    const record = entry as Record<string, unknown>
    const raw = record.lastReviewed ?? record.solvedAt ?? record.date
    const day = typeof raw === 'string' ? validDay(raw) : undefined
    if (!day) continue
    solves.push({ problem: title(slug), url: `https://leetcode.com/problems/${encodeURIComponent(slug)}/`, day })
  }
  return solves
}

function cells(line: string) {
  const values: string[] = []
  let value = ''
  let quoted = false
  for (let index = 0; index < line.length; index++) {
    const char = line[index]
    if (quoted && char === '"' && line[index + 1] === '"') { value += '"'; index++ }
    else if (char === '"') quoted = !quoted
    else if (char === ',' && !quoted) { values.push(value.trim()); value = '' }
    else value += char
  }
  values.push(value.trim())
  return values
}

/** CSV with a header naming `problem` and `date` (or `day`), and optionally `url`. */
function fromCsv(text: string): Solve[] {
  const lines = text.split(/\r?\n/).filter(line => line.trim())
  const header = cells(lines.shift() ?? '').map(name => name.toLowerCase())
  const problem = header.findIndex(name => ['problem', 'title', 'name'].includes(name))
  const date = header.findIndex(name => ['date', 'day', 'solved', 'solved_at'].includes(name))
  const url = header.findIndex(name => ['url', 'link'].includes(name))
  if (problem < 0 || date < 0) throw new Error('The CSV header needs a problem column and a date column.')
  return lines.flatMap((line, index) => {
    const row = cells(line)
    const day = validDay(row[date] ?? '')
    if (!row[problem]) return []
    if (!day) throw new Error(`Row ${index + 2} has no YYYY-MM-DD date.`)
    return [{ problem: row[problem], day, ...(url >= 0 && row[url] ? { url: row[url] } : {}) }]
  })
}

export default function Imports({ active }: { active: boolean }) {
  const [pending, setPending] = useState(false)
  const [ankiError, setAnkiError] = useState('')
  const [ankiResult, setAnkiResult] = useState<AnkiSummary>()
  const [solves, setSolves] = useState<Solve[]>()
  const [dsaError, setDsaError] = useState('')
  const [dsaMessage, setDsaMessage] = useState('')

  async function importAnki(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const element = event.currentTarget
    const form = new FormData(element)
    const file = form.get('package')
    if (!(file instanceof File) || !file.size) return
    setAnkiError('')
    setAnkiResult(undefined)
    if (file.size > MAX_PACKAGE) { setAnkiError('Packages up to 200 MB can be imported. Export without media to shrink it.'); return }
    setPending(true)
    try {
      const query = form.get('suspended') ? '?includeSuspended=true' : ''
      const response = await apiFetch('/imports/anki' + query, {
        method: 'POST', headers: { 'Content-Type': 'application/octet-stream' }, body: file,
      })
      if (!response.ok) throw new Error(response.status >= 500 ? 'The Recall API is unavailable.' : await response.text())
      setAnkiResult(await response.json())
      element.reset()
    } catch (error) {
      setAnkiError(error instanceof Error ? error.message : 'The import failed.')
    } finally {
      setPending(false)
    }
  }

  async function readSolves(event: ChangeEvent<HTMLInputElement>) {
    setSolves(undefined)
    setDsaError('')
    setDsaMessage('')
    const file = event.target.files?.[0]
    if (!file) return
    try {
      const text = await file.text()
      const parsed = file.name.toLowerCase().endsWith('.json') ? fromProgress(JSON.parse(text)) : fromCsv(text)
      if (!parsed.length) throw new Error('No solved problems with dates were found in this file.')
      if (parsed.length > 5000) throw new Error('Import up to 5,000 solves at a time.')
      setSolves(parsed.sort((left, right) => left.day.localeCompare(right.day)))
    } catch (error) {
      setDsaError(error instanceof SyntaxError ? 'This file is not valid JSON.' : error instanceof Error ? error.message : 'Could not read the file.')
    }
  }

  async function importSolves(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (!solves) return
    const element = event.currentTarget
    const source = String(new FormData(element).get('source') ?? '')
    setPending(true)
    setDsaError('')
    try {
      const result = await request<{ imported: number; alreadyImported: number }>('/imports/dsa', 'POST', { source, solves })
      setDsaMessage(`${plural(result.imported, 'solve')} imported${result.alreadyImported ? ` · ${result.alreadyImported} already here` : ''}.`)
      setSolves(undefined)
      element.reset()
    } catch (error) {
      setDsaError(error instanceof Error ? error.message : 'The import failed.')
    } finally {
      setPending(false)
    }
  }

  return <section id="imports" hidden={!active} aria-labelledby="imports-title">
    <div className="page-heading"><h1 id="imports-title">Import</h1></div>
    <div className="report-grid">
      <SpotlightCard className="review-card" spotlightColor="var(--accent)">
        <p className="eyebrow">Anki deck</p>
        <h2>Bring cards and their history</h2>
        <p className="muted">Export a deck from Anki as a .apkg package. Each card keeps its deck as its topic, and past
          reviews are replayed through FSRS so due dates continue from where Anki left off. Images become [image];
          sound and media are not imported. Importing the same deck again skips cards already here.</p>
        <form onSubmit={importAnki}>
          <label htmlFor="anki-package">Anki package</label>
          <input id="anki-package" name="package" type="file" accept=".apkg,.colpkg" required />
          <label className="analysis-toggle"><input type="checkbox" name="suspended" /> Include suspended cards</label>
          <div className="actions"><button disabled={pending}>{pending ? 'Importing…' : 'Import deck'}</button></div>
        </form>
        {ankiError && <p role="alert">{ankiError}</p>}
        {ankiResult && <p role="status">{ankiLine(ankiResult)}. <a href="#reviews">Open reviews</a></p>}
      </SpotlightCard>

      <SpotlightCard className="review-card" spotlightColor="var(--accent)">
        <p className="eyebrow">DSA history</p>
        <h2>Record past solves</h2>
        <p className="muted">Use a progress.json keyed by LeetCode slug with a lastReviewed date, or a CSV with problem,
          date and optional url columns. Each solve becomes a problem session on its day. Assistance and familiarity
          are unknown, so these show as coverage until you log a scored attempt.</p>
        <form onSubmit={importSolves}>
          <label htmlFor="dsa-file">Solve history</label>
          <input id="dsa-file" type="file" accept=".json,.csv,text/csv,application/json" onChange={readSolves} required />
          <label htmlFor="dsa-source">Source</label>
          <input id="dsa-source" name="source" defaultValue="DSA practice" maxLength={240} required />
          {solves && <p className="muted" role="status">{plural(solves.length, 'solve')} from {solves[0].day} to {solves[solves.length - 1].day}
            {' '}· e.g. {solves.slice(0, 3).map(solve => solve.problem).join(', ')}</p>}
          <div className="actions"><button disabled={pending || !solves}>Import solves</button></div>
        </form>
        {dsaError && <p role="alert">{dsaError}</p>}
        {dsaMessage && <p role="status">{dsaMessage} <a href="#weekly">Open weekly report</a></p>}
      </SpotlightCard>
    </div>
  </section>
}
