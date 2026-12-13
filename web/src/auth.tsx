import { useEffect, useRef, useState, type FormEvent, type ReactNode } from 'react'
import SpotlightCard from './components/react-bits/SpotlightCard'
import { request } from './journal'
import { clearOfflineReviews, readVault, syncReviews } from './offline-reviews'

type AuthStatus = {
  mode: 'development' | 'passkey'
  signedIn: boolean
  enrolled: boolean
  expiresAt: number | null
}

type BrowserAccess = { offline: boolean; account?: ReactNode; reconnect: () => void }

const leaseKey = 'recall.passkey-expiry'
const SIGNED_OUT: AuthStatus = { mode: 'passkey', signedIn: false, enrolled: true, expiresAt: null }

function storedLease() {
  try {
    return Number(localStorage.getItem(leaseKey))
  } catch {
    return 0
  }
}

function storeLease(expires: number | null) {
  try {
    if (expires === null) localStorage.removeItem(leaseKey)
    else localStorage.setItem(leaseKey, String(expires))
  } catch {
    // Authentication still works when the browser disallows persistent storage.
  }
}

async function enroll(token?: string) {
  const challenge = await request<{ publicKey: PublicKeyCredentialCreationOptionsJSON }>(
    '/auth/register/start', 'POST', { enrollmentToken: token },
  )
  const credential = await navigator.credentials.create({
    publicKey: PublicKeyCredential.parseCreationOptionsFromJSON(challenge.publicKey),
  })
  if (!(credential instanceof PublicKeyCredential)) throw new Error('No passkey was created.')
  await request('/auth/register/finish', 'POST', credential.toJSON())
}

async function signIn() {
  const challenge = await request<{ publicKey: PublicKeyCredentialRequestOptionsJSON }>(
    '/auth/sign-in/start', 'POST',
  )
  const credential = await navigator.credentials.get({
    publicKey: PublicKeyCredential.parseRequestOptionsFromJSON(challenge.publicKey),
  })
  if (!(credential instanceof PublicKeyCredential)) throw new Error('No passkey was selected.')
  await request('/auth/sign-in/finish', 'POST', credential.toJSON())
}

export default function AuthGate({ children }: { children: (access: BrowserAccess) => ReactNode }) {
  const [status, setStatus] = useState<AuthStatus>()
  const [offline, setOffline] = useState(false)
  const [pending, setPending] = useState(false)
  const [error, setError] = useState('')
  const [message, setMessage] = useState('')
  const refreshVersion = useRef(0)
  const lock = useRef(false)

  async function refresh() {
    const version = ++refreshVersion.current
    try {
      const state = await request<AuthStatus>('/auth/status')
      if (version !== refreshVersion.current) return
      setStatus(state)
      setOffline(false)
      storeLease(state.signedIn ? state.expiresAt : null)
    } catch (error) {
      if (version !== refreshVersion.current) return
      const expiresAt = storedLease()
      if (expiresAt > Date.now()) {
        setStatus({ ...SIGNED_OUT, signedIn: true, expiresAt })
        setOffline(true)
      } else {
        setStatus(undefined)
        setOffline(false)
        setError(error instanceof Error ? error.message : 'Recall is unavailable.')
      }
    }
  }

  useEffect(() => {
    void refresh()
    const reconnect = () => { void refresh() }
    const invalidate = () => {
      refreshVersion.current++
      storeLease(null)
      setStatus(SIGNED_OUT)
      setOffline(false)
      setMessage('')
    }
    const storageChanged = (event: StorageEvent) => {
      if (event.key === leaseKey && event.newValue === null) invalidate()
    }
    window.addEventListener('online', reconnect)
    window.addEventListener('offline', reconnect)
    window.addEventListener('focus', reconnect)
    window.addEventListener('recall-session-rejected', invalidate)
    window.addEventListener('storage', storageChanged)
    return () => {
      window.removeEventListener('online', reconnect)
      window.removeEventListener('offline', reconnect)
      window.removeEventListener('focus', reconnect)
      window.removeEventListener('recall-session-rejected', invalidate)
      window.removeEventListener('storage', storageChanged)
    }
  }, [])

  useEffect(() => {
    if (!status?.expiresAt) return
    const timeout = window.setTimeout(() => void refresh(), Math.max(0, status.expiresAt - Date.now() + 25))
    return () => window.clearTimeout(timeout)
  }, [status?.expiresAt])

  useEffect(() => {
    if (!offline) return
    let delay = 3000
    let timer: number
    let cancelled = false
    async function checkConnection() {
      if (navigator.onLine) await refresh()
      if (cancelled) return
      delay = Math.min(delay * 2, 30_000)
      timer = window.setTimeout(checkConnection, delay)
    }
    timer = window.setTimeout(checkConnection, delay)
    return () => {
      cancelled = true
      window.clearTimeout(timer)
    }
  }, [offline])

  async function run(action: () => Promise<void>) {
    if (lock.current) return
    lock.current = true
    setPending(true)
    setError('')
    setMessage('')
    try {
      await action()
    } catch (error) {
      setError(error instanceof Error ? error.message : 'Could not complete the passkey request.')
    } finally {
      lock.current = false
      setPending(false)
    }
  }

  function makePasskey(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const form = event.currentTarget
    const token = new FormData(form).get('token')
    void run(async () => {
      await enroll(typeof token === 'string' ? token.trim() : undefined)
      form.reset()
      await refresh()
      setMessage('Passkey added.')
    })
  }

  async function signOut() {
    let vault = await readVault()
    if (vault.pending.length) vault = await syncReviews()
    if (vault.pending.length || vault.conflicts.length) {
      throw new Error('Resolve the saved ratings on the Reviews screen before signing out.')
    }
    await clearOfflineReviews(async () => { await request('/auth/sign-out', 'POST') })
    refreshVersion.current++
    storeLease(null)
    setStatus(SIGNED_OUT)
    setOffline(false)
  }

  if (status?.signedIn) {
    return children({
      offline,
      reconnect: () => void refresh(),
      account: status.mode === 'passkey' && !offline ? <details className="account-menu">
        <summary>Account</summary>
        <div className="account-actions actions">
          <button className="secondary" disabled={pending} onClick={() => void run(async () => {
            await enroll()
            await refresh()
            setMessage('Backup passkey added.')
          })}>Add backup passkey</button>
          <button className="secondary" disabled={pending} onClick={() => void run(signOut)}>Sign out</button>
        </div>
        {error && <p role="alert">{error}</p>}
        {message && <p role="status">{message}</p>}
      </details> : undefined,
    })
  }

  const supported = typeof PublicKeyCredential !== 'undefined'
    && typeof PublicKeyCredential.parseCreationOptionsFromJSON === 'function'
    && typeof PublicKeyCredential.parseRequestOptionsFromJSON === 'function'

  return <main className="workspace auth-workspace">
    <div className="page-heading"><h1>Recall</h1></div>
    <SpotlightCard className="review-card auth-card" spotlightColor="var(--accent)">
      {!status && !error && <p role="status">Checking your session…</p>}
      {error && <p className="auth-error" role="alert">{error}</p>}
      {!status && error && <div className="actions"><button onClick={() => void run(refresh)}>Retry</button></div>}
      {status && !supported && <p>Open Recall in a current passkey-capable browser at its configured address.</p>}
      {status && supported && (status.enrolled ? <>
        <h2>Sign in</h2>
        <div className="actions"><button disabled={pending} onClick={() => void run(async () => {
          await signIn()
          await refresh()
        })}>Sign in with a passkey</button></div>
      </> : <form onSubmit={makePasskey}>
        <h2>Set up your owner passkey</h2>
        <label htmlFor="owner-enrollment">Enrollment token</label>
        <input id="owner-enrollment" type="password" name="token" required autoComplete="off" />
        <div className="actions"><button disabled={pending}>Create passkey</button></div>
      </form>)}
    </SpotlightCard>
  </main>
}
