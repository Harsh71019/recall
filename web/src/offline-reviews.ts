import { apiFetch } from './journal'

export type Card = {
  id: string
  topic: string
  kind: string
  front: string
  back: string
  dueAt: number
  revision: number
  lastReviewAt: number | null
  stability: number | null
  difficulty: number | null
  retentionPercent?: number
  topicPolicyRevision?: number
  interleaveFamily?: string | null
  imageId?: string
  occlusion?: Occlusion
}

export type Rect = { x: number; y: number; w: number; h: number }
export type Occlusion = { masks: Rect[]; active: number }

const imageCache = 'recall-review-images'

export function imageUrl(id: string) {
  return '/api/v1/images/' + id
}

/** Keeps the images of cards in the offline deck, so occlusion cards work offline. */
async function cacheImages(cards: Card[]) {
  if (!('caches' in window)) return
  const cache = await caches.open(imageCache)
  const wanted = new Set(cards.flatMap(card => card.imageId ? [new URL(imageUrl(card.imageId), location.origin).href] : []))
  for (const request of await cache.keys()) {
    if (!wanted.has(request.url)) await cache.delete(request)
  }
  for (const url of wanted) {
    if (await cache.match(url)) continue
    const response = await fetch(url)
    if (response.ok) await cache.put(url, response)
  }
}

type Deck = { cards: Card[]; serverNow: number; paramsId: string; weights?: number[] | null; truncated: boolean; familyLastTopics?: Record<string, string> }
type Snapshot = Deck & { clockOffset: number }

type Rating = {
  clientId: string
  revision: number
  grade: number
  offline: { reviewedAt: number; paramsId: string; topicPolicyRevision?: number }
}

type QueuedRating = { itemId: string; prompt: string; rating: Rating; resultingCard: Card }
type Conflict = Pick<QueuedRating, 'itemId' | 'prompt' | 'rating'> & { reason: string }

export type Vault = { snapshot?: Snapshot; pending: QueuedRating[]; conflicts: Conflict[] }
type ScheduledReview = { itemId: string; revision: number; dueAt: number; reviewedAt: number }
type SchedulerExports = {
  memory?: WebAssembly.Memory
  parameter_buffer?: () => number
  review_value_with_parameters?: (
    stability: number, difficulty: number, last: number, now: number, grade: number, field: number, retention: number,
  ) => number
  review_value: (
    stability: number, difficulty: number, last: number, now: number, grade: number, field: number,
  ) => number
  review_value_at_target?: (
    stability: number, difficulty: number, last: number, now: number, grade: number, field: number, retention: number,
  ) => number
}

const DEFAULT_PARAMS = 'fsrs-rs-6.6.2-default-portable-v1'
const DEFAULT_RETENTION_PERCENT = 90
const key = 'review-state'
const storeName = 'vault'
let database: Promise<IDBDatabase> | undefined
let scheduler: Promise<SchedulerExports> | undefined

function openDatabase() {
  database ??= new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open('recall-offline', 1)
    request.onupgradeneeded = () => request.result.createObjectStore(storeName)
    request.onsuccess = () => resolve(request.result)
    request.onerror = () => reject(request.error)
  }).catch(error => {
    database = undefined
    throw error
  })
  return database
}

function emptyVault(): Vault {
  return { pending: [], conflicts: [] }
}

export async function readVault() {
  const db = await openDatabase()
  return new Promise<Vault>((resolve, reject) => {
    const request = db.transaction(storeName).objectStore(storeName).get(key)
    request.onsuccess = () => resolve(request.result ?? emptyVault())
    request.onerror = () => reject(request.error)
  })
}

async function updateVault(update: (vault: Vault) => void) {
  const db = await openDatabase()
  return new Promise<Vault>((resolve, reject) => {
    const tx = db.transaction(storeName, 'readwrite')
    const store = tx.objectStore(storeName)
    const read = store.get(key)
    let vault: Vault
    let failure: unknown
    read.onsuccess = () => {
      vault = read.result ?? emptyVault()
      try {
        update(vault)
        store.put(vault, key)
      } catch (error) {
        failure = error
        tx.abort()
      }
    }
    tx.oncomplete = () => resolve(vault)
    tx.onabort = () => reject(failure ?? tx.error ?? new Error('Could not save offline reviews.'))
  })
}

export function adjustedNow(vault: Vault) {
  return Date.now() + (vault.snapshot?.clockOffset ?? 0)
}

export function dueCards(vault: Vault, now = adjustedNow(vault)) {
  const cards = new Map(vault.snapshot?.cards.map(card => [card.id, card]))
  const lastTopics = new Map(Object.entries(vault.snapshot?.familyLastTopics ?? {}))
  for (const entry of vault.pending) {
    const cached = cards.get(entry.itemId)
    if (!cached || cached.revision <= entry.resultingCard.revision) {
      cards.set(entry.itemId, entry.resultingCard)
      if (entry.resultingCard.interleaveFamily) {
        lastTopics.set(entry.resultingCard.interleaveFamily, entry.resultingCard.topic)
      }
    } else {
      cards.delete(entry.itemId)
    }
  }
  const due = [...cards.values()].filter(card => card.dueAt <= now)
    .sort((left, right) => left.dueAt - right.dueAt || left.id.localeCompare(right.id))
  const families = new Map<string, number[]>()
  for (const [index, card] of due.entries()) {
    if (!card.interleaveFamily) continue
    const slots = families.get(card.interleaveFamily) ?? []
    slots.push(index)
    families.set(card.interleaveFamily, slots)
  }
  for (const [family, slots] of families) {
    let last = lastTopics.get(family)
    const remaining = slots.map(index => due[index])
    for (const slot of slots) {
      const index = remaining.findIndex(card => card.topic !== last)
      const [selected] = remaining.splice(Math.max(index, 0), 1)
      due[slot] = selected
      last = selected.topic
    }
  }
  return due
}

function getScheduler() {
  scheduler ??= fetch('/recall-scheduler.wasm')
    .then(async response => {
      if (!response.ok) throw new Error('The offline scheduler could not load.')
      const result = await WebAssembly.instantiate(await response.arrayBuffer())
      return result.instance.exports as unknown as SchedulerExports
    }).catch(error => {
      scheduler = undefined
      throw error
    })
  return scheduler
}

export async function queueRating(card: Card, grade: number) {
  const engine = await getScheduler()
  let dueAt = 0
  const vault = await updateVault(state => {
    const previous = dueCards(state).find(item => item.id === card.id)
    if (!previous || previous.revision !== card.revision) {
      throw new Error('This card changed in another tab. Refresh the review queue.')
    }
    const paramsId = state.snapshot?.paramsId
    if (!paramsId) throw new Error('Reconnect to refresh the scheduling parameters.')
    if (paramsId !== DEFAULT_PARAMS) {
      const weights = state.snapshot?.weights
      if (weights?.length !== 21 || !weights.every(Number.isFinite) || !engine.memory ||
          !engine.parameter_buffer || !engine.review_value_with_parameters) {
        throw new Error('Reconnect to update the personalized offline scheduler.')
      }
      const offset = engine.parameter_buffer()
      new Float32Array(engine.memory.buffer, offset, 21).set(weights)
    }
    const reviewedAt = adjustedNow(state)
    const target = previous.retentionPercent ?? DEFAULT_RETENTION_PERCENT
    if (paramsId === DEFAULT_PARAMS && !engine.review_value_at_target && target !== DEFAULT_RETENTION_PERCENT) {
      throw new Error('Reconnect to update the offline scheduler for this topic.')
    }
    const value = (field: number) => {
      const args = [previous.stability ?? 0, previous.difficulty ?? 0, previous.lastReviewAt ?? -1, reviewedAt, grade, field] as const
      if (paramsId !== DEFAULT_PARAMS && engine.review_value_with_parameters) {
        return engine.review_value_with_parameters(...args, target)
      }
      return engine.review_value_at_target?.(...args, target) ?? engine.review_value(...args)
    }
    dueAt = value(0)
    const stability = value(1)
    const difficulty = value(2)
    if (![dueAt, stability, difficulty].every(Number.isFinite) || dueAt <= reviewedAt) {
      throw new Error('Could not schedule this review.')
    }
    const rating = {
      clientId: crypto.randomUUID(), revision: previous.revision, grade,
      offline: { reviewedAt, paramsId, topicPolicyRevision: previous.topicPolicyRevision ?? 0 },
    }
    const resultingCard = {
      ...previous, revision: previous.revision + 1, lastReviewAt: reviewedAt, dueAt, stability, difficulty,
    }
    state.pending.push({ itemId: card.id, prompt: card.front, rating, resultingCard })
  })
  return { vault, dueAt }
}

async function sync() {
  if (!navigator.onLine) return readVault()
  const initial = await readVault()
  for (const entry of initial.pending) {
    const fresh = await readVault()
    if (!fresh.pending.some(item => item.rating.clientId === entry.rating.clientId)) continue
    const response = await apiFetch('/cards/' + entry.itemId + '/reviews', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(entry.rating),
    })
    if ([404, 409, 422].includes(response.status)) {
      await updateVault(vault => {
        const rejected = vault.pending.filter(item => item.itemId === entry.itemId && item.rating.revision >= entry.rating.revision)
        const reason = response.status === 409
          ? 'The card changed on the server or its saved timestamp is outside the accepted window.'
          : 'The server could not apply this rating.'
        vault.conflicts.push(...rejected.map(({ itemId, prompt, rating }) => ({ itemId, prompt, rating, reason })))
        vault.pending = vault.pending.filter(item => !rejected.includes(item))
      })
      continue
    }
    if (!response.ok) throw new Error('Recall could not sync pending ratings. They are still saved here.')
    const result: ScheduledReview = await response.json()
    await updateVault(vault => {
      const cards = vault.snapshot?.cards
      if (cards) {
        const existing = cards.findIndex(item => item.id === result.itemId)
        const updated = { ...entry.resultingCard, dueAt: result.dueAt, lastReviewAt: result.reviewedAt, revision: result.revision }
        if (existing === -1) cards.push(updated)
        else if (cards[existing].revision <= result.revision) cards[existing] = updated
        if (vault.snapshot && updated.interleaveFamily && result.reviewedAt >= vault.snapshot.serverNow) {
          vault.snapshot.familyLastTopics = {
            ...vault.snapshot.familyLastTopics, [updated.interleaveFamily]: updated.topic,
          }
        }
      }
      vault.pending = vault.pending.filter(item => item.rating.clientId !== entry.rating.clientId)
    })
  }

  const response = await apiFetch('/cards/offline', { cache: 'no-store' })
  if (!response.ok) throw new Error('Could not refresh the local review queue.')
  const snapshot: Deck = await response.json()
  // A missing image only affects that card; the deck itself is still saved.
  await cacheImages(snapshot.cards).catch(() => undefined)
  return updateVault(vault => {
    if (!vault.snapshot || snapshot.serverNow >= vault.snapshot.serverNow) {
      vault.snapshot = { ...snapshot, clockOffset: snapshot.serverNow - Date.now() }
    }
  })
}

export function syncReviews() {
  if ('locks' in navigator) return navigator.locks.request('recall-review-sync', sync)
  return sync()
}

export async function acknowledgeConflict(clientId: string) {
  return updateVault(vault => {
    vault.conflicts = vault.conflicts.filter(entry => entry.rating.clientId !== clientId)
  })
}


export async function clearOfflineReviews(signOut: () => Promise<void>) {
  async function finish() {
    await updateVault(vault => {
      if (vault.pending.length || vault.conflicts.length) {
        throw new Error('Resolve the saved ratings on the Reviews screen before signing out.')
      }
      delete vault.snapshot
    })
    if ('caches' in window) await caches.delete(imageCache)
    await signOut()
  }
  if ('locks' in navigator) await navigator.locks.request('recall-review-sync', finish)
  else await finish()
}
