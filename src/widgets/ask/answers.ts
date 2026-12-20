// Answers worked out on the spot, without any AI: sums, percentages, units, money, time in a city.

export type Answer = { text: string; sub: string; copy: string }
const num = (v: number) => { const a = Math.abs(v); return (a !== 0 && (a < 1e-6 || a >= 1e15)) ? v.toExponential(6) : v.toLocaleString('en-US', { maximumFractionDigits: a < 1 ? 6 : a < 1000 ? 4 : 2 }) }
const plain = (v: number) => String(+v.toPrecision(12))

/** Sums: + - * / ^ ( ) % "15% of 80" "200 + 10%", sqrt(), pi. null when it isn't one. */
export function calc(q: string): number | null {
  let s = q.toLowerCase().replace(/[=?\s]+$/, '').replace(/^(what is|what's|calculate|calc|how much is)\s+/, '')
    .replace(/×|·/g, '*').replace(/(\d)\s*x\s*(?=[\d(])/g, '$1*').replace(/÷|:(?=\s*\d)/g, '/').replace(/−|–/g, '-').replace(/\*\*/g, '^')
    .replace(/(\d),(?=\d{3}(\D|$))/g, '$1').replace(/(\d),(\d)/g, '$1.$2').replace(/%\s*of\b/g, '/100*')
  if (!/\d/.test(s) || !/[-+*/^%]|sqrt/.test(s) || /[^\d\s.+\-*/^()%a-z]/.test(s)) return null
  let i = 0
  const ws = () => { while (s[i] === ' ') i++ }
  const fail = (): never => { throw 0 }
  function atom(): number {
    ws()
    if (s[i] === '(') { i++; const v = add(); ws(); if (s[i++] !== ')') fail(); return v }
    if (s[i] === '-') { i++; return -pow() }
    if (s[i] === '+') { i++; return pow() }
    if (s.startsWith('sqrt', i)) { i += 4; const v = atom(); return Math.sqrt(v) }
    if (s.startsWith('pi', i)) { i += 2; return Math.PI }
    const m = /^\d*\.?\d+(?:e[+-]?\d+)?/.exec(s.slice(i))
    if (!m) return fail()
    i += m[0].length
    return +m[0]
  }
  function pow(): number { const b = atom(); ws(); if (s[i] === '^') { i++; return b ** pow() } return b }
  const pct = () => { ws(); if (s[i] === '%') { const r = s.slice(i + 1).trimStart()[0]; if (r === undefined || '+-*/)'.includes(r)) { i++; return true } } return false }
  function mul(): [number, boolean] {
    let v = pow(), p = pct()
    if (p) v /= 100
    for (;;) {
      ws()
      const o = s[i]
      if (o !== '*' && o !== '/') return [v, p]
      i++
      let r = pow()
      if (pct()) r /= 100
      v = o === '*' ? v * r : v / r
      p = false
    }
  }
  function add(): number {
    let [v] = mul()
    for (;;) {
      ws()
      const o = s[i]
      if (o !== '+' && o !== '-') return v
      i++
      const [r, p] = mul()
      const d = p ? v * r : r // "200 + 10%" adds 10 % of 200
      v = o === '+' ? v + d : v - d
    }
  }
  try { const v = add(); ws(); return i === s.length && Number.isFinite(v) ? v : null } catch { return null }
}

// Units: [factor to the base unit, names…]
const UNITS: Record<string, [number, ...string[]][]> = {
  length: [[1, 'm', 'meter', 'metre', 'meters', 'metres'], [1000, 'km', 'kilometer', 'kilometre', 'kilometers', 'kilometres'], [0.01, 'cm', 'centimeter', 'centimeters', 'centimetre', 'centimetres'], [0.001, 'mm', 'millimeter', 'millimeters'], [1609.344, 'mi', 'mile', 'miles'], [0.9144, 'yd', 'yard', 'yards'], [0.3048, 'ft', 'foot', 'feet'], [0.0254, 'in', 'inch', 'inches', '"']],
  weight: [[1, 'kg', 'kilo', 'kilos', 'kilogram', 'kilograms'], [0.001, 'g', 'gram', 'grams'], [1e-6, 'mg', 'milligram', 'milligrams'], [1000, 't', 'ton', 'tons', 'tonne', 'tonnes'], [0.45359237, 'lb', 'lbs', 'pound', 'pounds'], [0.028349523, 'oz', 'ounce', 'ounces'], [6.35029318, 'st', 'stone']],
  volume: [[1, 'l', 'liter', 'liters', 'litre', 'litres'], [0.001, 'ml', 'milliliter', 'milliliters'], [3.785411784, 'gal', 'gallon', 'gallons'], [0.473176473, 'pt', 'pint', 'pints'], [0.2365882365, 'cup', 'cups'], [0.0295735296, 'floz'], [0.01478676, 'tbsp', 'tablespoon', 'tablespoons'], [0.00492892, 'tsp', 'teaspoon', 'teaspoons']],
  speed: [[1, 'km/h', 'kmh', 'kph'], [1.609344, 'mph'], [3.6, 'm/s', 'mps'], [1.852, 'kn', 'knot', 'knots']],
  area: [[1, 'm2', 'sqm', 'm²'], [10000, 'ha', 'hectare', 'hectares'], [4046.8564224, 'acre', 'acres'], [0.09290304, 'ft2', 'sqft', 'ft²'], [1e6, 'km2', 'km²']],
  time: [[1, 's', 'sec', 'second', 'seconds'], [60, 'min', 'minute', 'minutes'], [3600, 'h', 'hr', 'hour', 'hours'], [86400, 'day', 'days'], [604800, 'week', 'weeks'], [31557600, 'year', 'years']],
  data: [[1, 'b', 'byte', 'bytes'], [1e3, 'kb'], [1e6, 'mb'], [1e9, 'gb'], [1e12, 'tb'], [1024, 'kib'], [1048576, 'mib'], [1073741824, 'gib'], [1099511627776, 'tib']],
  energy: [[1, 'kj'], [4.184, 'kcal', 'calorie', 'calories'], [3600, 'kwh']],
}
const TEMP: Record<string, string> = { c: 'C', '°c': 'C', celsius: 'C', f: 'F', '°f': 'F', fahrenheit: 'F', k: 'K', kelvin: 'K' }
const unit = (n: string) => { for (const [kind, l] of Object.entries(UNITS)) for (const u of l) if (u.slice(1).includes(n)) return { kind, f: u[0], name: u[1] }; return null }

/** "5 km to miles", "70 f in c" */
export function convert(q: string): Answer | null {
  const m = /^(?:convert\s+)?(-?[\d.,]+)\s*([^\d\s]\S*(?:\s\S+)??)\s+(?:to|in|into|as|=)\s+(\S+(?:\s\S+)?)\s*\??$/i.exec(q.trim())
  if (!m) return null
  const v = +m[1].replace(/,(?=\d{3}(\D|$))/g, '').replace(',', '.'), a = m[2].toLowerCase(), b = m[3].toLowerCase()
  if (!Number.isFinite(v)) return null
  if (TEMP[a] && TEMP[b]) {
    const c = TEMP[a] === 'C' ? v : TEMP[a] === 'F' ? ((v - 32) * 5) / 9 : v - 273.15
    const r = TEMP[b] === 'C' ? c : TEMP[b] === 'F' ? (c * 9) / 5 + 32 : c + 273.15
    const n = +r.toFixed(2), d = (u: string) => (u === 'K' ? ' K' : ` °${u}`)
    return { text: `${num(n)}${d(TEMP[b])}`, sub: `${num(v)}${d(TEMP[a])}`, copy: plain(n) }
  }
  const x = unit(a), y = unit(b)
  if (!x || !y || x.kind !== y.kind) return null
  const r = (v * x.f) / y.f
  return { text: `${num(r)} ${y.name}`, sub: `${num(v)} ${x.name}`, copy: plain(r) }
}

const MONEY: Record<string, string> = { $: 'USD', dollar: 'USD', dollars: 'USD', usd: 'USD', '€': 'EUR', euro: 'EUR', euros: 'EUR', '£': 'GBP', quid: 'GBP', sterling: 'GBP', lei: 'RON', leu: 'RON', yen: 'JPY', '¥': 'JPY', franc: 'CHF', francs: 'CHF', zloty: 'PLN', forint: 'HUF', rupee: 'INR', rupees: 'INR', won: 'KRW', lira: 'TRY' }
const CODES = new Set('AUD BGN BRL CAD CHF CNY CZK DKK EUR GBP HKD HUF IDR ILS INR ISK JPY KRW MXN MYR NOK NZD PHP PLN RON SEK SGD THB TRY USD ZAR'.split(' '))
const code = (s: string) => { const u = s.toUpperCase(); return CODES.has(u) ? u : MONEY[s.toLowerCase()] }
/** "100 usd to eur", "$20 in lei": amount and the two currencies. */
export function money(q: string): { amount: number; from: string; to: string } | null {
  const m = /^(?:convert\s+)?([$€£¥])?\s*([\d.,]+)\s*([a-z$€£¥]+)?\s+(?:to|in|into|=)\s+([a-z$€£¥]+)\s*\??$/i.exec(q.trim())
  if (!m) return null
  const from = code(m[1] ?? m[3] ?? ''), to = code(m[4]), amount = +m[2].replace(/,(?=\d{3}(\D|$))/g, '').replace(',', '.')
  return from && to && from !== to && Number.isFinite(amount) ? { amount, from, to } : null
}
export function moneyText(amount: number, from: string, to: string, rate: number): Answer {
  const f = (v: number, c: string) => v.toLocaleString('en-US', { style: 'currency', currency: c })
  return { text: f(amount * rate, to), sub: `${f(amount, from)} · 1 ${from} = ${+rate.toPrecision(5)} ${to}`, copy: (amount * rate).toFixed(2) }
}

/** "time in Tokyo" */
export function timeIn(q: string, now = new Date()): Answer | null {
  const m = /^(?:what(?:'s| is) the )?time (?:is it )?in (.+?)\??$/i.exec(q.trim())
  if (!m) return null
  const want = m[1].trim().toLowerCase().replace(/\s+/g, '_')
  const tz = Intl.supportedValuesOf('timeZone').find((z) => z.toLowerCase().endsWith('/' + want))
  if (!tz) return null
  const t = now.toLocaleTimeString([], { timeZone: tz, hour: '2-digit', minute: '2-digit' })
  return { text: t, sub: `${tz.split('/').pop()!.replace(/_/g, ' ')} · ${now.toLocaleDateString([], { timeZone: tz, weekday: 'long', day: 'numeric', month: 'long' })}`, copy: t }
}

export function instant(q: string): Answer | null {
  const c = calc(q)
  if (c !== null) return { text: num(+c.toPrecision(12)), sub: q.trim().replace(/[=?\s]+$/, ''), copy: plain(c) }
  return money(q) ? null : convert(q) ?? timeIn(q)
}
