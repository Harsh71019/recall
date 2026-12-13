import { motion, useReducedMotion } from 'motion/react'
import { useId, useState, type CSSProperties, type ReactNode } from 'react'

export type LineSidebarItem = { href: string; label: string; icon: ReactNode }
export type LineSidebarGroup = { id: string; label: string; accent: string; items: LineSidebarItem[] }

/**
 * React Bits–style line sidebar: a cursor-proximity accent line, a small hover shift
 * and a spring-animated active capsule.
 */
export default function LineSidebar({ groups, activeHref, compact = false, label = 'Recall sections' }: {
  groups: LineSidebarGroup[]
  activeHref: string
  compact?: boolean
  label?: string
}) {
  const pillId = useId()
  const reduced = useReducedMotion()
  const [hovered, setHovered] = useState<string | null>(null)
  const keys = groups.flatMap(group => group.items.map(item => item.href))
  const hoveredIndex = hovered === null ? -1 : keys.indexOf(hovered)

  return <nav aria-label={label} className="line-sidebar" data-compact={compact || undefined} onPointerLeave={() => setHovered(null)}>
    {groups.map(group => <div key={group.id} className="line-sidebar__group">
      {compact
        ? <div className="line-sidebar__rule" aria-hidden="true" />
        : <p className="line-sidebar__label"><span style={{ background: group.accent }} aria-hidden="true" />{group.label}</p>}
      {group.items.map(item => {
        const active = item.href === activeHref
        const distance = hoveredIndex === -1 ? 99 : Math.abs(keys.indexOf(item.href) - hoveredIndex)
        const proximity = distance === 0 ? 1 : distance === 1 ? 0.55 : distance === 2 ? 0.25 : 0
        const shift = !reduced && proximity > 0 ? { transform: `translateX(${(proximity * 3).toFixed(1)}px)` } : undefined
        return <a key={item.href} href={item.href} className="line-sidebar__item"
          aria-current={active ? 'page' : undefined}
          aria-label={compact ? item.label : undefined} title={compact ? item.label : undefined}
          onPointerEnter={() => setHovered(item.href)}
          style={{ '--item-accent': group.accent } as CSSProperties}>
          {!compact && <span className="line-sidebar__line" aria-hidden="true" style={{
            width: active ? 3 : proximity > 0 ? 2.5 : 2,
            height: active ? 20 : Math.round(8 + proximity * 12),
            opacity: active ? 1 : proximity,
          }} />}
          {active && <motion.span layoutId={pillId} className="line-sidebar__pill" aria-hidden="true"
            transition={reduced ? { duration: 0 } : { type: 'spring', stiffness: 420, damping: 34, mass: 0.8 }} />}
          <span className="line-sidebar__icon" aria-hidden="true" style={shift}>{item.icon}</span>
          {!compact && <span className="line-sidebar__text" style={shift}>{item.label}</span>}
        </a>
      })}
    </div>)}
  </nav>
}
