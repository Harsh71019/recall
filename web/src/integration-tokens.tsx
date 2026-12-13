import { useEffect, useId, useState, type FormEvent } from 'react'
import { request } from './journal'

type Token = { id: string; label: string; createdAt: string; lastUsedAt: string | null; revokedAt: string | null }

export default function IntegrationTokens({ active, scope }: { active: boolean; scope: 'apple-health' | 'hud' }) {
  const uid = useId()
  const isHud = scope === 'hud'
  const tokensPath = '/integrations/' + scope + '/tokens'
  const endpoint = isHud ? '/stats/hud' : '/ingest/apple-health'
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
    <summary>{isHud ? 'Homelab display integration' : 'Apple Health integration'}</summary>
    <p className="muted">{isHud ? 'This token reads due counts, fading cards, and battery progress.' : 'Use a dedicated token for each Shortcut or Health Auto Export automation.'}</p>
    <code className="health-endpoint">{location.origin}/api/v1{endpoint}</code>
    {error && <p role="alert">{error}</p>}
    <form onSubmit={create}>
      <label htmlFor={uid + '-label'}>Integration name</label>
      <input id={uid + '-label'} name="label" maxLength={100} required placeholder={isHud ? 'Portable display' : 'Morning Apple Health export'} />
      <div className="actions"><button disabled={pending}>{isHud ? 'Create HUD read token' : 'Create import token'}</button></div>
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

