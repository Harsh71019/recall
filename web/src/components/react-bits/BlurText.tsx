import { motion, useReducedMotion } from 'motion/react'

/** Word-by-word blur-to-crisp entrance for headings. Plain text under reduced motion. */
export default function BlurText({ text, className, delay = 0.06 }: { text: string; className?: string; delay?: number }) {
  const reduced = useReducedMotion()
  if (reduced) return <span className={className}>{text}</span>
  return <span className={className} aria-label={text}>
    {text.split(' ').map((word, index) => <motion.span key={word + index} aria-hidden="true"
      style={{ display: 'inline-block', whiteSpace: 'pre' }}
      initial={{ opacity: 0, filter: 'blur(8px)', y: -10 }}
      animate={{ opacity: 1, filter: 'blur(0px)', y: 0 }}
      transition={{ duration: 0.45, delay: index * delay, ease: [0.16, 1, 0.3, 1] }}>
      {word}{index < text.split(' ').length - 1 ? ' ' : ''}
    </motion.span>)}
  </span>
}
