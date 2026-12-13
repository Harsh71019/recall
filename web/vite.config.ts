import { readFileSync } from 'node:fs'
import { createHash } from 'node:crypto'
import { defineConfig, type Plugin } from 'vite'

function offlineShell(): Plugin {
  return {
    name: 'recall-offline-shell',
    apply: 'build',
    enforce: 'post',
    generateBundle(_options, bundle) {
      const assets = ['/index.html', '/manifest.webmanifest', '/recall.svg', '/recall-scheduler.wasm',
        ...Object.keys(bundle).filter(path => path.startsWith('assets/')).map(path => '/' + path)]
      const wasm = readFileSync(new URL('./public/recall-scheduler.wasm', import.meta.url))
      const version = createHash('sha256').update(assets.join('\n')).update(wasm).digest('hex').slice(0, 16)
      const template = readFileSync(new URL('./scripts/service-worker.js', import.meta.url), 'utf8')
      const source = template.replace('__BUILD_VERSION__', JSON.stringify(version))
        .replace('__PRECACHE_ASSETS__', JSON.stringify(assets))
      this.emitFile({ type: 'asset', fileName: 'service-worker.js', source })
    },
  }
}

export default defineConfig({
  plugins: [offlineShell()],
  server: {
    host: '127.0.0.1',
    strictPort: true,
    proxy: { '/api': process.env.RECALL_DEV_API ?? 'http://127.0.0.1:8080' },
  },
})
