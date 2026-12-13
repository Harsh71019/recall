import { useEffect, useId, useState, type FormEvent } from 'react'
import { request } from './journal'

type Token = { id: string; label: string; createdAt: string; lastUsedAt: string | null; revokedAt: string | null }

const copy = {
  'apple-health': {
    title: 'Apple Health integration', endpoint: '/ingest/apple-health', placeholder: 'Morning Apple Health export',
    button: 'Create import token', about: 'Use a dedicated token for each Shortcut or Health Auto Export automation.',
  },
  hud: {
    title: 'Homelab display integration', endpoint: '/stats/hud', placeholder: 'Portable display',
    button: 'Create HUD read token', about: 'This token reads due counts, fading cards, and battery progress.',
  },
  'study-agent': {
    title: 'Study question agent', endpoint: '/agent/study/status', placeholder: 'Scheduled Claude task',
    button: 'Create agent token',
    about: 'A scheduled agent uses this token to draft study questions from your saved passages and grade your answers. It can read those passages and answers, and nothing else.',
  },
} as const

export default function IntegrationTokens({ active, scope }: { active: boolean; scope: keyof typeof copy }) {
  const uid = useId()
  const text = copy[scope]
  const tokensPath = '/integrations/' + scope + '/tokens'
  const endpoint = text.endpoint
  const [tokens, setTokens] = useState<Token[]>([])
  const [secret, setSecret] = useState('')
  const [error, setError] = useState('')
  const [pending, setPending] = useState(false)

  async function load() {
    setTokens(await request<Token[]>(tokensPath))
  }

  useEffect(() => {
    if (active) void load().catch(error => setError(error.message))
    else setSecret('')
  }, [active])

  async function run(action: () => Promise<void>) {
    setPending(true)
    setError('')
    try {
      await action()
    } catch (error) {
      setError(error instanceof Error ? error.message : 'Could not update the integration.')
    } finally {
      setPending(false)
    }
  }

  function create(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const form = event.currentTarget
    const label = new FormData(form).get('label')
    void run(async () => {
      const created = await request<{ secret: string; token: Token }>(tokensPath, 'POST', { label })
      setSecret(created.secret)
      setTokens(list => [created.token, ...list])
      form.reset()
    })
  }

  return <details className="health-integration">
    <summary>{text.title}</summary>
    <p className="muted">{text.about}</p>
    <code className="health-endpoint">{location.origin}/api/v1{endpoint}</code>
    {error && <p role="alert">{error}</p>}
    <form onSubmit={create}>
      <label htmlFor={uid + '-label'}>Integration name</label>
      <input id={uid + '-label'} name="label" maxLength={100} required placeholder={text.placeholder} />
      <div className="actions"><button disabled={pending}>{text.button}</button></div>
    </form>
    {secret && <div className="health-secret">
      <label htmlFor={uid + '-secret'}>Copy this token now. Recall shows it once.</label>
      <input id={uid + '-secret'} readOnly value={secret} onFocus={event => event.currentTarget.select()} />
      <div className="actions">
        <button className="secondary" onClick={() => setSecret('')}>Hide token</button>
      </div>
    </div>}
    {tokens.filter(token => !token.revokedAt).map(token => <div className="integration-token" key={token.id}>
      <div><strong>{token.label}</strong><p className="muted">{token.lastUsedAt ? 'Last used ' + new Date(token.lastUsedAt).toLocaleString() : 'Unused'}</p></div>
      <button className="secondary compact" disabled={pending} onClick={() => void run(async () => {
        await request(tokensPath + '/' + token.id, 'DELETE')
        setSecret('')
        await load()
      })}>Revoke</button>
    </div>)}
  </details>
}

