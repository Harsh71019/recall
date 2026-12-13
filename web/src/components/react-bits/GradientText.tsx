import type { ReactNode } from 'react'

/** Animated multi-stop gradient text for the wordmark. */
export default function GradientText({ children, colors = ['#9fc2ff', '#5eead4', '#c4b5fd', '#9fc2ff'], className = '' }: {
  children: ReactNode
  colors?: string[]
  className?: string
}) {
  return <span className={'gradient-text ' + className} style={{ backgroundImage: `linear-gradient(95deg, ${colors.join(', ')})` }}>
    {children}
  </span>
}
