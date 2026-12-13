import type { TestContext } from './attention-context'
import { frameCadence } from './frame-cadence'

export type BatteryProtocol = 'sart-v1' | 'digit-span-v1' | 'n-back-v1'
export type InvalidReason = 'visibility' | 'focus' | 'stopped' | 'frame timing'

type SartTrial = { digit: number; onsetMs: number; responseMs?: number }
type DigitTrial = { digits: string; response: string; backward: boolean }
type NBackTrial = { letter: string; onsetMs: number; responseMs?: number }
type TrialData = { protocol: 'sart-v1'; trials: SartTrial[] } | { protocol: 'digit-span-v1'; trials: DigitTrial[] }
  | { protocol: 'n-back-v1'; trials: NBackTrial[] }

export type Assessment = {
  context?: TestContext
  id: string
  deviceId: string
  measuredHz: number
  frameJitterMs: number
  invalidReason?: InvalidReason
  data: TrialData
}

type Display = (text: string, mode?: 'forward' | 'backward') => void
type Finish = (result?: Assessment) => void
const SART_INTERVAL = 1150
const SART_VISIBLE = 250
const DIGIT_INTERVAL = 1000
const DIGIT_VISIBLE = 750
const MIN_SPAN = 2
const MAX_SPAN = 9
const NBACK_INTERVAL = 3000
const NBACK_VISIBLE = 500
const NBACK_TRIALS = 62
const NBACK_TARGETS = 20
const NBACK_LETTERS = 'BFHKMPRT'

/** 62 letters with exactly 20 two-back matches among trials 3–62 and no accidental ones. */
export function nbackSequence() {
  const positions = Array.from({ length: NBACK_TRIALS - 2 }, (_, index) => index + 2)
  for (let i = positions.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1))
    ;[positions[i], positions[j]] = [positions[j], positions[i]]
  }
  const targets = new Set(positions.slice(0, NBACK_TARGETS))
  const letters: string[] = []
  for (let index = 0; index < NBACK_TRIALS; index++) {
    if (targets.has(index)) {
      letters.push(letters[index - 2])
      continue
    }
    const choices = [...NBACK_LETTERS].filter(letter => letter !== letters[index - 2] && letter !== letters[index - 1])
    letters.push(choices[Math.floor(Math.random() * choices.length)])
  }
  return letters
}

function sequence(length: number) {
  const digits: number[] = []
  while (digits.length < length) {
    const last = digits.at(-1)
    const previous = digits.at(-2)
    const choices = Array.from({ length: 10 }, (_, digit) => digit).filter(digit =>
      digit !== last && !(last !== undefined && previous !== undefined
        && Math.abs(last - previous) === 1 && digit - last === last - previous),
    )
    digits.push(choices[Math.floor(Math.random() * choices.length)])
  }
  return digits.join('')
}

function sartSequence() {
  const go = [1, 2, 4, 5, 6, 7, 8, 9]
  const digits = Array.from({ length: 180 }, (_, index) => index < 21 ? 3 : go[index % go.length])
  for (let i = digits.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1))
    ;[digits[i], digits[j]] = [digits[j], digits[i]]
  }
  return digits
}

export function runBattery(protocol: BatteryProtocol, deviceId: string, display: Display, finish: Finish) {
  const id = crypto.randomUUID()
  const frames: number[] = []
  const sart: SartTrial[] = []
  const nback: NBackTrial[] = []
  const letters = protocol === 'n-back-v1' ? nbackSequence() : []
  const timed = protocol !== 'digit-span-v1'
  const interval = protocol === 'n-back-v1' ? NBACK_INTERVAL : SART_INTERVAL
  const digitSpan: DigitTrial[] = []
  const targets = protocol === 'sart-v1' ? sartSequence() : []
  let raf = 0
  let lastFrame: number | undefined
  let start: number | undefined
  let cadence: ReturnType<typeof frameCadence> | undefined
  let frameMean = 0
  let frameJitterMs = 0
  let dropped = 0
  let ended = false
  let previousDisplay = ''
  let length = MIN_SPAN
  let repeats = 0
  let anyCorrect = false
  let backward = false
  let digits = ''
  let digitStart: number | undefined
  let waitingForAnswer = false

  function show(text: string, mode?: 'forward' | 'backward') {
    const key = text + mode
    if (key === previousDisplay) return
    previousDisplay = key
    display(text, mode)
  }

  function stop(invalidReason?: InvalidReason) {
    if (ended) return
    ended = true
    cancelAnimationFrame(raf)
    document.removeEventListener('visibilitychange', hidden)
    window.removeEventListener('blur', blurred)
    document.removeEventListener('keydown', keydown)
    finish(start === undefined ? undefined : {
      id, deviceId, measuredHz: 1000 / frameMean, frameJitterMs, invalidReason,
      data: protocol === 'sart-v1' ? { protocol, trials: sart }
        : protocol === 'n-back-v1' ? { protocol, trials: nback } : { protocol, trials: digitSpan },
    })
  }

  function respond(timestamp: number) {
    if (!timed || start === undefined || ended) return
    const log: { onsetMs: number; responseMs?: number }[] = protocol === 'n-back-v1' ? nback : sart
    const trial = log.at(-1)
    const elapsed = timestamp - start
    if (trial && trial.responseMs === undefined && elapsed >= trial.onsetMs && elapsed < log.length * interval) {
      trial.responseMs = elapsed
    }
  }

  function answer(response: string) {
    if (!waitingForAnswer || ended || !/^\d{0,9}$/.test(response)) return
    digitSpan.push({ digits, response, backward })
    const expected = backward ? [...digits].reverse().join('') : digits
    anyCorrect ||= response === expected
    repeats++
    if (repeats === 2) {
      if (!anyCorrect || length === MAX_SPAN) {
        if (backward) return stop()
        backward = true
        length = MIN_SPAN
      } else {
        length++
      }
      repeats = 0
      anyCorrect = false
    }
    digits = sequence(length)
    waitingForAnswer = false
    digitStart = undefined
    show('Get ready')
  }

  const hidden = () => { if (document.hidden) stop('visibility') }
  const blurred = () => stop('focus')
  function keydown(event: KeyboardEvent) {
    if (timed && event.code === 'Space' && !event.repeat
      && !(event.target instanceof HTMLButtonElement)) {
      event.preventDefault()
      respond(event.timeStamp)
    }
  }

  function frame(now: number) {
    const gap = lastFrame === undefined ? 0 : now - lastFrame
    lastFrame = now
    if (start === undefined) {
      if (gap > 0) frames.push(gap)
      if (frames.length === 60) {
        frameMean = frames.reduce((sum, ms) => sum + ms, 0) / frames.length
        frameJitterMs = Math.sqrt(frames.reduce((sum, ms) => sum + (ms - frameMean) ** 2, 0) / frames.length)
        start = now
        cadence = frameCadence(frameMean, 150)
        if (frameMean > 40 || frameJitterMs > 8) return stop('frame timing')
        if (protocol === 'digit-span-v1') digits = sequence(length)
      }
    }
    if (start !== undefined) {
      if (!waitingForAnswer && gap > frameMean * 1.75) dropped++
      if (waitingForAnswer) cadence?.reset()
      else if (!cadence?.measurementValid(gap) || dropped > 25) return stop('frame timing')
      if (protocol === 'sart-v1') {
        const elapsed = now - start
        const index = Math.floor(elapsed / SART_INTERVAL)
        if (index >= targets.length) return stop()
        if (index === sart.length) sart.push({ digit: targets[index], onsetMs: elapsed })
        const trial = sart.at(-1)
        show(trial && elapsed - trial.onsetMs < SART_VISIBLE ? String(trial.digit) : '+')
      } else if (protocol === 'n-back-v1') {
        const elapsed = now - start
        const index = Math.floor(elapsed / NBACK_INTERVAL)
        if (index >= letters.length) return stop()
        if (index === nback.length) nback.push({ letter: letters[index], onsetMs: elapsed })
        const trial = nback.at(-1)
        show(trial && elapsed - trial.onsetMs < NBACK_VISIBLE ? trial.letter : '+')
      } else if (!waitingForAnswer) {
        digitStart ??= now
        const elapsed = now - digitStart
        const index = Math.floor(elapsed / DIGIT_INTERVAL)
        if (index >= digits.length) {
          waitingForAnswer = true
          show('', backward ? 'backward' : 'forward')
        } else {
          show(elapsed % DIGIT_INTERVAL < DIGIT_VISIBLE ? digits[index] : '+')
        }
      }
    }
    raf = requestAnimationFrame(frame)
  }

  show('Checking display timing…')
  document.addEventListener('visibilitychange', hidden)
  window.addEventListener('blur', blurred)
  document.addEventListener('keydown', keydown)
  raf = requestAnimationFrame(frame)
  return { respond, answer, stop: () => stop('stopped') }
}
