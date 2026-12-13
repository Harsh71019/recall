import { useEffect, useRef, useState, type FormEvent, type PointerEvent } from 'react'
import { apiFetch, request } from './journal'
import { imageUrl, type Occlusion, type Rect } from './offline-reviews'

const MAX_BYTES = 5 * 1024 * 1024
const MAX_MASKS = 40

type Mask = Rect & { label: string }

function style(rect: Rect) {
  return { left: `${rect.x * 100}%`, top: `${rect.y * 100}%`, width: `${rect.w * 100}%`, height: `${rect.h * 100}%` }
}

/** Every mask covers its region; the one being asked about is highlighted until revealed. */
export function OcclusionView({ imageId, occlusion, revealed }: { imageId: string; occlusion: Occlusion; revealed: boolean }) {
  const [failed, setFailed] = useState(false)
  return <div className="occlusion">
    {failed ? <p className="muted">The image for this card is not available on this device yet.</p> : <>
      <img src={imageUrl(imageId)} alt="Diagram with covered regions" onError={() => setFailed(true)} draggable={false} />
      {occlusion.masks.map((rect, index) => {
        const active = index === occlusion.active
        if (active && revealed) return <span key={index} className="occlusion-mask revealed" style={style(rect)} aria-hidden="true" />
        return <span key={index} className={active ? 'occlusion-mask active' : 'occlusion-mask'} style={style(rect)} aria-hidden="true">
          {active ? '?' : ''}
        </span>
      })}
    </>}
  </div>
}

/** Shrinks oversized images in the browser so they fit the upload limit. */
async function fitted(file: File): Promise<Blob> {
  if (file.size <= MAX_BYTES && ['image/png', 'image/jpeg', 'image/webp'].includes(file.type)) return file
  const bitmap = await createImageBitmap(file)
  const scale = Math.min(1, 2400 / Math.max(bitmap.width, bitmap.height))
  const canvas = document.createElement('canvas')
  canvas.width = Math.round(bitmap.width * scale)
  canvas.height = Math.round(bitmap.height * scale)
  canvas.getContext('2d')!.drawImage(bitmap, 0, 0, canvas.width, canvas.height)
  bitmap.close()
  const blob = await new Promise<Blob | null>(resolve => canvas.toBlob(resolve, 'image/webp', 0.9))
  if (!blob || blob.size > MAX_BYTES) throw new Error('This image is too large even after resizing.')
  return blob
}

export function OcclusionEditor({ topic, disabled, onCreated }: { topic: string; disabled: boolean; onCreated: (count: number) => void }) {
  const [file, setFile] = useState<File>()
  const [preview, setPreview] = useState<string>()
  const [masks, setMasks] = useState<Mask[]>([])
  const [draft, setDraft] = useState<Rect>()
  const [error, setError] = useState('')
  const [saving, setSaving] = useState(false)
  const start = useRef<{ x: number; y: number } | undefined>(undefined)
  const surface = useRef<HTMLDivElement>(null)

  useEffect(() => () => { if (preview) URL.revokeObjectURL(preview) }, [preview])

  function point(event: PointerEvent) {
    const box = surface.current!.getBoundingClientRect()
    return {
      x: Math.min(1, Math.max(0, (event.clientX - box.left) / box.width)),
      y: Math.min(1, Math.max(0, (event.clientY - box.top) / box.height)),
    }
  }

  function between(from: { x: number; y: number }, to: { x: number; y: number }): Rect {
    return { x: Math.min(from.x, to.x), y: Math.min(from.y, to.y), w: Math.abs(to.x - from.x), h: Math.abs(to.y - from.y) }
  }

  function begin(event: PointerEvent<HTMLDivElement>) {
    if (masks.length >= MAX_MASKS || (event.target as HTMLElement).closest('.occlusion-mask')) return
    event.currentTarget.setPointerCapture(event.pointerId)
    start.current = point(event)
    setDraft({ ...start.current, w: 0, h: 0 })
  }

  function move(event: PointerEvent<HTMLDivElement>) {
    if (start.current) setDraft(between(start.current, point(event)))
  }

  function end(event: PointerEvent<HTMLDivElement>) {
    if (!start.current) return
    const rect = between(start.current, point(event))
    start.current = undefined
    setDraft(undefined)
    if (rect.w >= 0.01 && rect.h >= 0.01) setMasks(current => [...current, { ...rect, label: '' }])
  }

  function choose(chosen?: File) {
    setError('')
    setMasks([])
    setFile(chosen)
    setPreview(chosen ? URL.createObjectURL(chosen) : undefined)
  }

  async function save(event: FormEvent) {
    event.preventDefault()
    if (!file || !masks.length) return
    const form = event.currentTarget as HTMLFormElement
    const prompt = String(new FormData(form).get('prompt') ?? '')
    setSaving(true)
    setError('')
    try {
      const body = await fitted(file)
      const response = await apiFetch('/images', { method: 'POST', headers: { 'Content-Type': 'application/octet-stream' }, body })
      if (!response.ok) throw new Error(response.status >= 500 ? 'The Recall API is unavailable.' : await response.text())
      const { id } = await response.json() as { id: string }
      const count = await request<number>('/cards/occlusion', 'POST', {
        topic, imageId: id, prompt,
        masks: masks.map(({ label, ...rect }) => ({ ...rect, label })),
      })
      form.reset()
      choose(undefined)
      onCreated(count)
    } catch (error) {
      setError(error instanceof Error ? error.message : 'Could not save the cards.')
    } finally {
      setSaving(false)
    }
  }

  return <form className="occlusion-editor" onSubmit={save}>
    <label htmlFor="occlusion-image">Image</label>
    <input id="occlusion-image" type="file" accept="image/png,image/jpeg,image/webp" required
      onChange={event => choose(event.target.files?.[0])} />
    {preview && <>
      <p className="muted">Drag across each region to hide. Every region becomes its own card.</p>
      <div className="occlusion drawing" ref={surface} onPointerDown={begin} onPointerMove={move} onPointerUp={end}
        onPointerCancel={() => { start.current = undefined; setDraft(undefined) }}>
        <img src={preview} alt="Image to cover" draggable={false} />
        {masks.map((mask, index) => <span key={index} className="occlusion-mask" style={style(mask)}>{index + 1}</span>)}
        {draft && <span className="occlusion-mask active" style={style(draft)} />}
      </div>
      {masks.length > 0 && <ol className="occlusion-labels">{masks.map((mask, index) => <li key={index}>
        <input aria-label={`Answer for region ${index + 1}`} placeholder={`Region ${index + 1} answer`} value={mask.label}
          maxLength={16000} required
          onChange={event => setMasks(current => current.map((item, at) => at === index ? { ...item, label: event.target.value } : item))} />
        <button type="button" className="secondary compact" aria-label={`Remove region ${index + 1}`}
          onClick={() => setMasks(current => current.filter((_, at) => at !== index))}>Remove</button>
      </li>)}</ol>}
    </>}
    <label htmlFor="occlusion-prompt">Prompt</label>
    <input id="occlusion-prompt" name="prompt" defaultValue="Name the highlighted region" maxLength={8000} required />
    {error && <p role="alert">{error}</p>}
    <div className="actions">
      <button disabled={disabled || saving || !topic.trim() || !masks.length}>
        {saving ? 'Saving…' : masks.length > 1 ? `Add ${masks.length} cards` : 'Add card'}
      </button>
    </div>
  </form>
}
