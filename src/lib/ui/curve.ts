/** A smooth SVG path through the points (monotone cubic: rounded, but it never rises above or dips
 *  below the real values between two measurements). */
export function curve(p: readonly (readonly [number, number])[]): string {
  if (p.length < 2) return ''
  const n = p.length, d: number[] = [], m: number[] = []
  for (let i = 0; i < n - 1; i++) d.push((p[i + 1][1] - p[i][1]) / (p[i + 1][0] - p[i][0] || 1))
  for (let i = 0; i < n; i++) {
    const a = d[Math.max(0, i - 1)], b = d[Math.min(n - 2, i)]
    m.push(a * b <= 0 ? 0 : (2 * a * b) / (a + b))
  }
  const f = (v: number) => v.toFixed(2)
  let s = `M${f(p[0][0])},${f(p[0][1])}`
  for (let i = 0; i < n - 1; i++) {
    const h = (p[i + 1][0] - p[i][0]) / 3
    s += ` C${f(p[i][0] + h)},${f(p[i][1] + m[i] * h)} ${f(p[i + 1][0] - h)},${f(p[i + 1][1] - m[i + 1] * h)} ${f(p[i + 1][0])},${f(p[i + 1][1])}`
  }
  return s
}
