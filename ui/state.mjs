export const defaultImage =
  'vllm/vllm-openai@sha256:626d4b152473e627bf5e90e91e4e37a654e9e3701c27926e89acec55a6cc3c56'
export const versionTag = 'vLLM 0.35.0'
export function blankLibrary(language) {
  return {
    language: language.startsWith('de') ? 'de' : 'en',
    pinned: true,
    showLoad: true,
    showGpu: true,
    monitor: '',
    position: 0.5,
    active: '',
    profiles: [],
    bar: false,
    sparkBar: { compact: true, minimized: false, transparency: 10, hidden: [] },
  }
}
export function localKind(os) {
  return os === 'windows' ? 'wsl' : os === 'linux' ? 'linux' : null
}
export function blankProfile(kind, id) {
  return {
    id,
    kind,
    name: { wsl: 'WSL 2', linux: 'Linux', ssh: 'DGX Spark', endpoint: 'vLLM', spark: 'RTX Spark N1X' }[kind],
    ...(kind === 'spark' ? { sparkMode: 'standalone' } : {}),
    target: '',
    controller: null,
    service: '',
    serviceType: '',
    url: kind === 'endpoint' ? 'http://127.0.0.1:8000' : '',
    port: 8000,
    model: '',
    image: defaultImage,
    context: 8192,
    gpu: 80,
    parallel: 4,
    offload: 0,
    kv: 'auto',
  }
}
export function upsert(library, profile) {
  const has = library.profiles.some((p) => p.id === profile.id)
  const profiles = has
    ? library.profiles.map((p) => (p.id === profile.id ? { ...profile } : p))
    : [...library.profiles, { ...profile }]
  return { ...library, profiles, active: profile.id }
}
export function escape(text) {
  return String(text ?? '').replace(
    /[<>"'&]/g,
    (c) => ({ '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;', '&': '&amp;' })[c],
  )
}
export function canControl(p, status) {
  if (p?.kind === 'spark') return ''
  if (!p || !status || status.error || status.serviceError || status.container === 'foreign') return ''
  if (p.kind === 'endpoint') {
    if (!p.controller || !p.service) return ''
    if (['running', 'restarting'].includes(status.container)) return 'stop'
    return ['exited', 'created'].includes(status.container) ? 'start' : ''
  }
  if (['running', 'paused', 'restarting'].includes(status.container)) return 'stop'
  return status.state === 'offline' && status.docker !== false && p.model ? 'start' : ''
}
export function barWidth(lib) {
  return 482 + (lib.showGpu ? 81 : 0) + (lib.showLoad ? 96 : 0) + (lib.profiles.length > 1 ? 37 : 0)
}
export function promptTarget(p) {
  if (p.kind === 'spark')
    return p.sparkMode === 'supervisor' ? 'RTX Spark N1X · Supervisor' : 'RTX Spark N1X · ' + p.target
  return p.kind === 'endpoint'
    ? p.url
    : p.kind === 'ssh'
      ? p.target
      : p.kind === 'linux'
        ? 'Linux'
        : p.target || 'WSL 2'
}
export function asPercent(n) {
  return Number.isFinite(n) ? Math.min(100, Math.max(0, Math.round(n))) + '%' : '—'
}
