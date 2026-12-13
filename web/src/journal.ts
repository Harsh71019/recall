export type Rubric = { id: string; version: number; criteria: string[] }

export type Block = {
  rubric?: Rubric | null
  id: string
  goal: string
  task: string
  minutes: number
  endsAt: number
  finishedAt: number | null
}

export type Sample = {
  rubric?: Rubric | null
  confidence?: number | null
  met?: boolean[] | null
  id: string
  date: number
  goal: string
  task: string
  answer: string
  kind: string
  assistance: string
  outcome: string
  refocus: string
  seconds: number
}

export type Journal = { goalId: number | null; rubric?: Rubric | null; goal: string; block: Block | null; samples: Sample[]; serverNow: number }

export async function request<T>(path: string, method = 'GET', body?: object): Promise<T> {
  const response = await apiFetch(path, {
    method,
    headers: body && { 'Content-Type': 'application/json' },
    body: body && JSON.stringify(body),
  })
  if (!response.ok) {
    if (response.status >= 500) throw new Error('The Recall API is unavailable.')
    throw new Error((await response.text()) || 'Could not update the journal.')
  }
  return response.status === 204 ? undefined as T : response.json()
}

export function requestJournal(path = '/journal', method = 'GET', body?: object) {
  return request<Journal>(path, method, body)
}


export async function apiFetch(path: string, options?: RequestInit) {
  const response = await fetch('/api/v1' + path, options)
  if (response.status === 401 && !path.startsWith('/auth/')) {
    window.dispatchEvent(new Event('recall-session-rejected'))
  }
  return response
}
