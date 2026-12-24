// Public RTX Spark N1X presets. Keep in sync with spark/recipes.py.
export const Q = 'qwen4',
  M = 'mistral-5-nano',
  D = 'nemotron-decision',
  SHORT = 'nvfp4-256k',
  LONG = 'nvfp4'
export const families = [Q, M, D]
export const names = { [Q]: 'Qwen 4', [M]: 'Mistral 5 Nano', [D]: 'NVIDIA Decision' }
export const meters = ['vram', 'shared', 'ram']
export const optional = [...families, ...meters, 'skyuse']
export const windows = [8192, 32768, 65536, 131072, 262144, 1048576]
export const gib = 2 ** 30
export const family = (variant) => ([LONG, SHORT, Q].includes(variant) ? Q : variant)
export const size = (n) => (n === 1048576 ? '1M' : n / 1024 + 'K')
export const precision = (v) => (v === M ? 'MXFP4' : 'NVFP4')
export const qwenVariant = (r) =>
  [r?.qwen_variant, r?.variant].find((v) => [SHORT, LONG].includes(v)) || SHORT
export const variantFor = (key, r) => (key === Q ? qwenVariant(r) : key)
export const inUse = (r, v) =>
  !!r &&
  r.desired === 'on' &&
  r.profile !== 'gaming' &&
  (v === D ? r.decision_ready || r.variant === D || r.settings?.with_decision : r.variant === v)
export const ready = (r, v) => (v === D ? r?.decision_ready : r?.chat_ready && r?.variant === v)
export function defaults(v) {
  if (v === D) return { precision: 'nvfp4', ssd_offload: false }
  const common = { context_window: v === LONG ? 1048576 : 262144, ssd_offload: false, with_decision: false }
  return v === M
    ? { ...common, reasoning_effort: 'low', max_num_seqs: 0, vision: true, acceleration: 'mtp3' }
    : { ...common, reasoning_effort: 'auto', max_num_seqs: 16, mtp: v === LONG ? 1 : 3 }
}
export function saved(r, v) {
  if (v === D) return defaults(D)
  const base = defaults(v)
  const values = { ...r?.model_options?.[v], ...(r?.variant === v ? r.settings : {}) }
  for (const field of Object.keys(base)) if (values[field] !== undefined) base[field] = values[field]
  return base
}
export function changed(a, b, launch = false) {
  return Object.keys(a).some((k) => (!launch || k !== 'reasoning_effort') && a[k] !== b[k])
}
export function adjust(v, settings, key, value) {
  let next = v
  if (key === 'context_window' && family(v) === Q) next = value === 1048576 ? LONG : SHORT
  const values = { ...settings, [key]: value }
  if (next === LONG) values.mtp = Math.min(1, values.mtp)
  return [next, values]
}
export function sequences(v, x) {
  return x.max_num_seqs || (v === M && (x.context_window === 1048576 || x.acceleration === 'eager') ? 2 : 4)
}
// A comparison estimate. A full-context KV allocation is part of the engine
// budget. The shared segment belongs to the same physical pool as system RAM.
export function estimate(v, x, dedicated = 72) {
  const long = x.context_window === 1048576,
    disk = x.ssd_offload
  const kv = v === D ? 0 : x.context_window * (v === M ? 8.07 / 1194211 : 18.5 / 1625904)
  let budget
  if (v === D) budget = 8.5
  else if (v === M) {
    budget = x.acceleration === 'mtp3' ? (long ? 69 : 68) : 72
    if (x.with_decision) budget = Math.min(long ? 69 : 67, budget)
    if (x.context_window < 262144) budget = Math.min(budget, Math.ceil(62 + 1.1 * kv * sequences(v, x)))
    budget -= (disk ? 1.5 : 0) + (x.vision ? 0 : 3)
  } else {
    budget = disk ? (long ? 48 : 42) : 65
    if (x.context_window < 262144)
      budget = Math.min(budget, Math.ceil((disk ? 32 : 51) + 1.1 * kv * x.max_num_seqs))
  }
  if (x.with_decision) budget += 8.5
  return { budget, kv, shared: Math.max(0, budget + 4 - dedicated) }
}
export function needsFiles(r, v, opts) {
  return !r?.prepared?.[v] || (opts.with_decision && !r?.prepared?.[D])
}
export function memory(r, device) {
  const gpu = device?.gpu_segments?.dedicated_bytes ? device.gpu_segments : r?.gpu_segments || {}
  return {
    vram: [gpu.dedicated_used_bytes, gpu.dedicated_bytes],
    shared: [gpu.shared_used_bytes, gpu.shared_bytes],
    ram: [device?.ram_used_bytes, device?.ram_bytes],
  }
}
export function importBar(lib, prefs, screens) {
  const { compact, minimized, transparency, hidden, position, pinned, screen } = prefs
  return {
    ...lib,
    pinned,
    position,
    monitor: screens.find((m) => m.key === screen || m.legacyKey === screen)?.key || '',
    sparkBar: { compact, minimized, transparency, hidden: optional.filter((k) => hidden?.includes(k)) },
  }
}
export function stripWidth(lib, sky = null) {
  const { compact, hidden } = lib.sparkBar
  const widths = compact
    ? [127, 144, 122, 68, 68, 68, sky ? 105 : 0]
    : [140, 173, 158, 83, 83, 83, sky ? 125 : 0]
  const sum = optional.reduce((n, k, ix) => n + (hidden.includes(k) ? 0 : widths[ix]), 0)
  const chat = [Q, M].some((k) => !hidden.includes(k))
  const decision = !hidden.includes(D) || (sky && !hidden.includes('skyuse'))
  return Math.max(
    350,
    (compact ? 264 : 305) + sum + (chat ? 32 : 0) + (decision ? 54 : 0) + (lib.profiles.length > 1 ? 39 : 0),
  )
}
export function label(r, t) {
  if (!r) return t('Checking', 'Prüfe')
  if (r.error) return t('Offline', 'Offline')
  if (r.profile === 'gaming') return 'Gaming'
  if (r.state === 'failed' && r.clean_exit) return t('Stopped', 'Beendet')
  if (r.state === 'starting' && r.waiting_for_vision) return t('Waiting', 'Wartet')
  if (r.ready || r.state === 'ready') {
    if (r.active > 0) return r.active + t(' active', ' aktiv')
    if (r.queued > 0) return t('Queued', 'Wartet')
    return t('Ready', 'Bereit')
  }
  return (
    {
      starting: t('Loading', 'Lädt'),
      stopping: t('Stopping', 'Stoppt'),
      failed: t('Failed', 'Fehler'),
      battery: t('Paused', 'Pausiert'),
      maintenance: t('Maintenance', 'Wartung'),
      checking: t('Checking', 'Prüfe'),
      off: t('Off', 'Aus'),
      offline: t('Offline', 'Offline'),
      unavailable: t('Unavailable', 'Nicht verfügbar'),
    }[r.state] || t('Checking', 'Prüfe')
  )
}
export const isSpark = (p) => p?.kind === 'spark'
