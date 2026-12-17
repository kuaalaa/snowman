import { createHighlighterCore } from 'shiki/core'
import { createJavaScriptRegexEngine } from 'shiki/engine/javascript'
import githubLight from '@shikijs/themes/github-light'
import githubDark from '@shikijs/themes/github-dark'

const languages = {
  rust: () => import('@shikijs/langs/rust'),
  javascript: () => import('@shikijs/langs/javascript'),
  typescript: () => import('@shikijs/langs/typescript'),
  tsx: () => import('@shikijs/langs/tsx'),
  jsx: () => import('@shikijs/langs/jsx'),
  python: () => import('@shikijs/langs/python'),
  shellscript: () => import('@shikijs/langs/shellscript'),
  powershell: () => import('@shikijs/langs/powershell'),
  json: () => import('@shikijs/langs/json'),
  toml: () => import('@shikijs/langs/toml'),
  yaml: () => import('@shikijs/langs/yaml'),
  css: () => import('@shikijs/langs/css'),
  diff: () => import('@shikijs/langs/diff'),
}
const aliases: Record<string, string> = { js: 'javascript', ts: 'typescript', rs: 'rust', py: 'python', sh: 'shellscript', bash: 'shellscript', ps1: 'powershell', yml: 'yaml' }
const highlighter = createHighlighterCore({ themes: [githubLight, githubDark], engine: createJavaScriptRegexEngine() })
const loading = new Map<string, Promise<void>>()

export async function formatCode(text: string, language: string) {
  const name = Object.hasOwn(aliases, language) ? aliases[language] : language
  if (!Object.hasOwn(languages, name)) return undefined
  const instance = await highlighter
  if (!instance.getLoadedLanguages().includes(name)) {
    let ready = loading.get(name)
    if (!ready) {
      ready = languages[name as keyof typeof languages]().then(module => instance.loadLanguage(module.default))
      loading.set(name, ready)
    }
    await ready
  }
  return instance.codeToHtml(text, { lang: name, themes: { light: 'github-light', dark: 'github-dark' } })
}
