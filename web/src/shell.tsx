import { HugeiconsIcon } from '@hugeicons/react'
import {
  Activity01Icon, BookOpen01Icon, Brain02Icon, Calendar03Icon, Cancel01Icon, Cards01Icon, ChartLineData02Icon,
  Analytics01Icon, FileEditIcon, FileImportIcon, Leaf01Icon, MoreHorizontalIcon, SidebarLeft01Icon, Target02Icon, TestTube01Icon,
} from '@hugeicons/core-free-icons'
import { useEffect, useState, type CSSProperties, type ReactNode } from 'react'
import Aurora from './components/react-bits/Aurora'
import GradientText from './components/react-bits/GradientText'
import LineSidebar, { type LineSidebarGroup } from './components/react-bits/LineSidebar'

type Icon = typeof Target02Icon
type Page = { href: string; label: string; icon: Icon; blurb: string }
type Group = { id: string; label: string; accent: string; aurora: [string, string, string]; pages: Page[] }

export const groups: Group[] = [
  {
    id: 'today', label: 'Today', accent: '#4f8dff', aurora: ['#2b4cff', '#13d1a0', '#7b4dff'], pages: [
      { href: '#practice', label: 'Practice', icon: Target02Icon, blurb: 'Plan a focus block and record what you produced.' },
      { href: '#reviews', label: 'Reviews', icon: Cards01Icon, blurb: 'Recall due cards before revealing the answer.' },
      { href: '#attention', label: 'Attention', icon: Brain02Icon, blurb: 'Run the daily battery under steady conditions.' },
    ],
  },
  {
    id: 'learn', label: 'Learn', accent: '#2dd4a0', aurora: ['#047857', '#13d1a0', '#164e63'], pages: [
      { href: '#study', label: 'Study log', icon: BookOpen01Icon, blurb: 'Turn sources into questions and graded explanations.' },
      { href: '#work-samples', label: 'Work samples', icon: FileEditIcon, blurb: 'Compare first answers across practice sessions.' },
      { href: '#meditation', label: 'Meditation', icon: Leaf01Icon, blurb: 'Practise noticing and returning.' },
      { href: '#weekly', label: 'Weekly report', icon: Analytics01Icon, blurb: 'What you covered, recalled and applied this week.' },
      { href: '#imports', label: 'Import', icon: FileImportIcon, blurb: 'Bring in Anki decks and past DSA solves.' },
    ],
  },
  {
    id: 'measure', label: 'Measure', accent: '#9b7bff', aurora: ['#7b4dff', '#ff3d8b', '#2b4cff'], pages: [
      { href: '#context', label: 'Daily context', icon: Calendar03Icon, blurb: 'Sleep, caffeine and activity alongside each day.' },
      { href: '#analysis', label: 'Trends', icon: ChartLineData02Icon, blurb: 'Practice curves, baselines and associations.' },
      { href: '#experiments', label: 'Experiments', icon: TestTube01Icon, blurb: 'Pre-registered crossover trials on yourself.' },
    ],
  },
  {
    id: 'reference', label: 'Reference', accent: '#ffb347', aurora: ['#ff8a3d', '#ff3d8b', '#7b4dff'], pages: [
      { href: '#evidence', label: 'Evidence', icon: Activity01Icon, blurb: 'What the research supports and how strongly.' },
    ],
  },
]

export const pages = groups.flatMap(group => group.pages)
const primary = ['#practice', '#reviews', '#attention', '#analysis']
const COMPACT_KEY = 'recall.sidebar-compact'

function icon(value: Icon, size = 18) {
  return <HugeiconsIcon icon={value} size={size} strokeWidth={1.8} />
}

export function groupFor(href: string) {
  return groups.find(group => group.pages.some(page => page.href === href)) ?? groups[0]
}

export default function Shell({ page, offline, account, children }: {
  page: string
  offline: boolean
  account?: ReactNode
  children: ReactNode
}) {
  const group = groupFor(page)
  const current = pages.find(item => item.href === page) ?? pages[0]
  const [compact, setCompact] = useState(() => localStorage.getItem(COMPACT_KEY) === 'true')
  const [sheet, setSheet] = useState(false)
  const visible = offline ? groups.map(item => ({ ...item, pages: item.pages.filter(entry => entry.href === '#reviews') }))
    .filter(item => item.pages.length) : groups
  const navGroups: LineSidebarGroup[] = visible.map(item => ({
    id: item.id, label: item.label, accent: item.accent,
    items: item.pages.map(entry => ({ href: entry.href, label: entry.label, icon: icon(entry.icon) })),
  }))
  // Attention tests time frames with requestAnimationFrame; keep the GPU backdrop still there.
  const ambient = page !== '#attention'

  useEffect(() => { localStorage.setItem(COMPACT_KEY, String(compact)) }, [compact])
  useEffect(() => { setSheet(false) }, [page])
  useEffect(() => {
    if (!sheet) return
    const close = (event: KeyboardEvent) => { if (event.key === 'Escape') setSheet(false) }
    window.addEventListener('keydown', close)
    return () => window.removeEventListener('keydown', close)
  }, [sheet])

  return <div className="shell" style={{ '--accent': group.accent } as CSSProperties}>
    <div className="shell__sky" aria-hidden="true" data-still={!ambient || undefined}>
      {ambient && <Aurora key={group.id} colorStops={group.aurora} amplitude={0.9} blend={0.6} speed={0.5} />}
    </div>

    <aside className="sidebar glass" data-compact={compact || undefined}>
      <div className="sidebar__brand">
        <a href="#practice" className="brand">
          <span className="brand__mark">R</span>
          {!compact && <GradientText className="brand__word">recall.log</GradientText>}
        </a>
        <button className="icon-button" onClick={() => setCompact(value => !value)}
          aria-label={compact ? 'Expand sidebar' : 'Collapse sidebar'} title={compact ? 'Expand sidebar' : 'Collapse sidebar'}>
          {icon(SidebarLeft01Icon, 16)}
        </button>
      </div>
      <div className="sidebar__nav"><LineSidebar groups={navGroups} activeHref={current.href} compact={compact} /></div>
    </aside>

    <div className="shell__main">
      <header className="topbar">
        <a href="#practice" className="brand">
          <span className="brand__mark">R</span>
          <GradientText className="brand__word">recall.log</GradientText>
        </a>
      </header>

      <main className="content">
        <p className="section-eyebrow"><span aria-hidden="true" />{group.label}<span className="section-eyebrow__blurb">{current.blurb}</span></p>
        {account && <div className="utility-bar">{account}</div>}
        {children}
      </main>
    </div>

    {!offline && <nav className="bottom-nav glass" aria-label="Quick sections">
      {primary.map(href => {
        const item = pages.find(entry => entry.href === href)!
        return <a key={href} href={href} aria-current={page === href ? 'page' : undefined}
          style={{ '--item-accent': groupFor(href).accent } as CSSProperties}>
          {icon(item.icon, 20)}<span>{item.label}</span>
        </a>
      })}
      <button onClick={() => setSheet(true)} aria-haspopup="dialog" aria-expanded={sheet}
        aria-current={!primary.includes(page) ? 'page' : undefined}>
        {icon(MoreHorizontalIcon, 20)}<span>More</span>
      </button>
    </nav>}

    {sheet && <div className="sheet" role="dialog" aria-modal="true" aria-label="All sections" onClick={() => setSheet(false)}>
      <div className="sheet__panel glass" onClick={event => event.stopPropagation()}>
        <div className="sheet__head">
          <span className="eyebrow">All sections</span>
          <button className="icon-button" onClick={() => setSheet(false)} aria-label="Close" autoFocus>{icon(Cancel01Icon, 16)}</button>
        </div>
        <LineSidebar groups={navGroups} activeHref={current.href} label="All sections" />
      </div>
    </div>}
  </div>
}
