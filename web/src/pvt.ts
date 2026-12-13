import type { TestContext } from './attention-context'
import { frameCadence } from './frame-cadence'

export const protocols = {
  'pvt-b-v1': { seconds: 180, minGap: 1000, maxGap: 4000 },
  'pvt-10-v1': { seconds: 600, minGap: 2000, maxGap: 10000 },
}

export type Protocol = keyof typeof protocols
type Reason = 'visibility' | 'focus' | 'stopped' | 'frame timing'
type Trial = { stimulusAtMs?: number; responseAtMs?: number }

export type Capture = {
  context?: TestContext
  id: string
  protocol: Protocol
  deviceId: string
  measuredHz: number
  frameJitterMs: number
  droppedFrames: number
  durationMs: number
  invalidReason?: Reason
  trials: Trial[]
}

export function runPvt(
  protocol: Protocol,
  deviceId: string,
  display: (text: string) => void,
  completed: (capture?: Capture) => void,
) {
  const settings = protocols[protocol]
  const frames: number[] = []
  const trials: Trial[] = []
  const id = crypto.randomUUID()
  let raf = 0
  let lastFrame: number | undefined
  let cadence: ReturnType<typeof frameCadence> | undefined
  let frameMean = 0
  let frameJitterMs = 0
  let droppedFrames = 0
  let start: number | undefined
  let deadline = 0
  let onset: number | undefined
  let done = false

  function nextStimulus(now: number) {
    deadline = now + settings.minGap + Math.random() * (settings.maxGap - settings.minGap)
    display('+')
  }

  function finish(now: number, invalidReason?: Reason) {
    if (done) return
    done = true
    cleanup()
    if (start === undefined) {
      completed()
      return
    }
    completed({
      id, protocol, deviceId, measuredHz: 1000 / frameMean, frameJitterMs,
      droppedFrames, durationMs: Math.max(0, now - start), invalidReason, trials,
    })
  }

  function frame(now: number) {
    const gap = lastFrame === undefined ? 0 : now - lastFrame
    lastFrame = now
    if (start === undefined) {
      if (gap > 0) frames.push(gap)
      if (frames.length === 60) {
        frameMean = frames.reduce((a, b) => a + b, 0) / frames.length
        frameJitterMs = Math.sqrt(frames.reduce((sum, ms) => sum + (ms - frameMean) ** 2, 0) / frames.length)
        start = now
        cadence = frameCadence(frameMean, 250)
        if (frameMean > 40 || frameJitterMs > 8) return finish(now, 'frame timing')
        nextStimulus(now)
      }
    } else {
      if (gap > frameMean * 1.75) droppedFrames++
      if (!cadence?.measurementValid(gap)) return finish(now, 'frame timing')
      if (onset !== undefined && now - onset >= 10_000) {
        trials.push({ stimulusAtMs: onset - start })
        onset = undefined
        nextStimulus(now)
      }
      if (now - start >= settings.seconds * 1000 && onset === undefined) return finish(now)
      if (onset === undefined && now >= deadline) {
        onset = now
        display('●')
      }
    }
    raf = requestAnimationFrame(frame)
  }

  function respond(timestamp: number) {
    if (start === undefined || done || timestamp < start || trials.length >= 1999) return
    if (onset !== undefined && timestamp >= onset) {
      trials.push({ stimulusAtMs: onset - start, responseAtMs: timestamp - start })
      onset = undefined
      nextStimulus(timestamp)
    } else if (onset === undefined) {
      trials.push({ responseAtMs: timestamp - start })
      nextStimulus(timestamp)
    }
  }

  function keydown(event: KeyboardEvent) {
    if (event.code === 'Space' && !event.repeat && !(event.target instanceof HTMLButtonElement)) {
      event.preventDefault()
      respond(event.timeStamp)
    }
  }

  function stop(reason: Reason) {
    if (start === undefined && !done) display('Stopped during timing calibration.')
    finish(performance.now(), reason)
  }

  const hidden = () => { if (document.hidden) stop('visibility') }
  const blurred = () => stop('focus')
  function cleanup() {
    cancelAnimationFrame(raf)
    document.removeEventListener('keydown', keydown)
    document.removeEventListener('visibilitychange', hidden)
    window.removeEventListener('blur', blurred)
  }

  display('Checking display timing…')
  document.addEventListener('keydown', keydown)
  document.addEventListener('visibilitychange', hidden)
  window.addEventListener('blur', blurred)
  raf = requestAnimationFrame(frame)

  return { respond, stop: () => stop('stopped'), cleanup }
}
