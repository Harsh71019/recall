import { useState } from 'react'
import Battery from './battery'
import GuidedBattery from './guided-battery'
import Vigilance from './vigilance'

function deviceId() {
  const key = 'recall.attention-device'
  const id = localStorage.getItem(key) ?? crypto.randomUUID()
  localStorage.setItem(key, id)
  return id
}

const tabs = [
  ['guided', 'Daily battery'],
  ['pvt', 'Vigilance'],
  ['battery', 'Go/No-Go, digit span and 2-back'],
] as const

export default function Attention({ active }: { active: boolean }) {
  const [tab, setTab] = useState<(typeof tabs)[number][0]>('guided')
  return <section id="attention" hidden={!active} aria-labelledby="attention-title">
    <div className="page-heading"><h1 id="attention-title">Attention</h1></div>
    <div className="actions attention-tabs">
      {tabs.map(([id, label]) => <button key={id} aria-pressed={tab === id} className={tab === id ? '' : 'secondary'}
        onClick={() => setTab(id)}>{label}</button>)}
    </div>
    <GuidedBattery active={active && tab === 'guided'} deviceId={deviceId} />
    <Vigilance active={active && tab === 'pvt'} deviceId={deviceId} />
    <Battery active={active && tab === 'battery'} deviceId={deviceId} />
  </section>
}
