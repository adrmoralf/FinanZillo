// Gráficas en SVG, con el dibujo de las del PC adaptado al dedo: en vez de un
// globo que el dedo taparía, la lectura sale en una línea fija encima.
import { CORTOS, DIAS, diaSemana, estado, eur, eurSigno, h, mayus, mesLargo, num, oculta, partes, pct, s } from './base.js';

const ANCHO = 360;
const lienzo = (alto, etiqueta, ...hijos) => s('svg', { class: 'grafica', viewBox: `0 0 ${ANCHO} ${alto}`, role: 'img', 'aria-label': etiqueta }, hijos);
const linea = (x1, y1, x2, y2, color = 'var(--line)', ancho = 1, resto) => s('line', { x1, y1, x2, y2, stroke: color, 'stroke-width': ancho, ...resto });
const trazo = (pts, color, ancho, resto) => s('polyline', { points: pts.map((p) => `${p[0].toFixed(1)},${p[1].toFixed(1)}`).join(' '), fill: 'none', stroke: color, 'stroke-width': ancho, 'stroke-linejoin': 'round', 'stroke-linecap': 'round', ...resto });
const rotulo = (x, y, t, ancla = 'middle', resto) => s('text', { x, y, 'text-anchor': ancla, ...resto }, t);
const euros = (c) => num(c).replace(/,\d\d$/, '');

/** Marcas redondas: 1, 2, 5 × 10ⁿ. */
function paso(rango, marcas = 3) {
  const bruto = Math.max(1, rango / marcas);
  const mag = 10 ** Math.floor(Math.log10(bruto));
  const n = bruto / mag;
  return (n <= 1 ? 1 : n <= 2 ? 2 : n <= 5 ? 5 : 10) * mag;
}

/** Seguir el dedo (o el ratón) por el eje horizontal. */
function sigue(svg, alMover, alSoltar) {
  const x = (e) => { const r = svg.getBoundingClientRect(); return ((e.clientX - r.left) / r.width) * ANCHO; };
  svg.addEventListener('pointerdown', (e) => alMover(x(e)));
  svg.addEventListener('pointermove', (e) => { if (e.pointerType === 'mouse' || e.pressure > 0) alMover(x(e)); });
  for (const t of ['pointerup', 'pointercancel', 'pointerleave']) svg.addEventListener(t, () => alSoltar?.());
}

const suaviza = (v) => v.map((_, i) => {
  let a = 0; let b = 0;
  for (let k = -3; k <= 3; k++) {
    if (v[i + k] === undefined) continue;
    const w = Math.exp(-(k * k) / 1.62);
    a += v[i + k] * w; b += w;
  }
  return a / b;
});

/** El gasto diario de 12 meses, una línea por mes. Tocar una abre ese mes. */
export function pulso(meses, elegido, alElegir) {
  const alto = 330; const izq = 46; const der = ANCHO - 74; const abajo = alto - 20;
  const max = Math.max(1, ...meses.flatMap((m) => m.daily));
  const v = meses.map((m) => suaviza(Array.from({ length: 31 }, (_, d) => ((m.daily[d] || 0) / max) ** 0.7)));
  const picos = v.map((l) => Math.max(...l));
  const amp = abajo * 0.42;
  let arriba = amp; let salto = 0;
  for (let k = 0; k < 5; k++) {
    salto = (abajo - arriba) / Math.max(1, meses.length - 1);
    arriba = Math.max(14, ...picos.map((p, i) => p * amp - i * salto));
  }
  const hoyMes = estado.hoy.slice(0, 7);
  const svg = lienzo(alto, `Gasto diario de los últimos 12 meses. ${meses.map((m) => `${mesLargo(m.month)}: ${oculta(eur(m.total))}`).join('; ')}`);
  meses.forEach((m, i) => {
    const base = arriba + salto * i;
    const hasta = m.month === hoyMes ? Number(estado.hoy.slice(8)) : m.daily.length;
    const pts = [];
    for (let d = 0; d < hasta; d++) pts.push([izq + ((der - izq) * d) / 30, base - v[i][d] * amp]);
    if (pts.length === 1) pts.push([pts[0][0] + 1, pts[0][1]]);
    const sel = m.month === elegido;
    // El fondo tapa las líneas de detrás, como en la funda.
    svg.append(s('polygon', { points: `${pts.map((p) => p.join()).join(' ')} ${pts.at(-1)[0]},${base + 1.5} ${pts[0][0]},${base + 1.5}`, fill: 'var(--bg)' }));
    svg.append(trazo(pts, 'var(--ink)', sel ? 2.4 : 1, { opacity: sel ? 1 : 0.62 }));
    if (m.month === hoyMes) svg.append(s('circle', { cx: pts.at(-1)[0], cy: pts.at(-1)[1], r: 4, fill: 'var(--signal)' }));
    const [a, x] = partes(m.month);
    const color = sel ? 'fill:var(--ink)' : null;
    const etq = rotulo(0, base - 1, (CORTOS[x - 1] + (x === 1 || i === 0 ? ` ${a % 100}` : '')).toUpperCase(), 'start');
    const tot = rotulo(ANCHO, base - 1, oculta(num(m.total)), 'end');
    if (color) { etq.style.fill = 'var(--ink)'; tot.style.fill = 'var(--ink)'; }
    svg.append(etq, tot);
  });
  for (const d of [1, 8, 15, 22, 29]) svg.append(rotulo(izq + ((der - izq) * (d - 1)) / 30, alto - 4, String(d)));
  // Una banda por mes para tocar con el dedo.
  meses.forEach((m, i) => svg.append(s('rect', { x: 0, y: arriba + salto * (i - 0.75), width: ANCHO, height: salto, fill: 'transparent', onclick: () => alElegir(m.month) })));
  return svg;
}

/** Reparto por categoría: anillo y leyenda con importes. */
export function anillo(filas, total, palabra, alAbrir) {
  const R = 88; const r = 60; const suma = filas.reduce((a, f) => a + f.valor, 0) || 1;
  const svg = s('svg', { viewBox: '-100 -100 200 200', role: 'img', 'aria-label': `${palabra}: ${oculta(eur(total))}. Detalle en la lista.` });
  const grande = s('text', { class: 'grande', 'text-anchor': 'middle', y: -1 });
  const chico = s('text', { class: 'chico', 'text-anchor': 'middle', y: 17 });
  const arcos = []; const botones = [];
  let elegida = -1;
  const marca = (i) => {
    elegida = i;
    arcos.forEach((a, k) => a.setAttribute('opacity', i < 0 || i === k ? 1 : 0.32));
    const f = filas[i];
    grande.textContent = oculta(eur(f ? f.valor : total));
    chico.textContent = f ? `${f.nombre.slice(0, 16)} · ${pct(f.valor, suma)}%` : palabra;
  };
  let a0 = -Math.PI / 2;
  filas.forEach((f, i) => {
    const giro = Math.min((f.valor / suma) * Math.PI * 2, Math.PI * 2 - 0.0001);
    const a1 = a0 + giro; const g = giro > Math.PI ? 1 : 0;
    const p = (rad, a) => `${(rad * Math.cos(a)).toFixed(2)} ${(rad * Math.sin(a)).toFixed(2)}`;
    const arco = s('path', { d: `M${p(R, a0)}A${R} ${R} 0 ${g} 1 ${p(R, a1)}L${p(r, a1)}A${r} ${r} 0 ${g} 0 ${p(r, a0)}Z`, fill: f.color, stroke: 'var(--bg)', 'stroke-width': filas.length > 1 ? 2 : 0, onclick: () => marca(elegida === i ? -1 : i) });
    arcos.push(arco);
    svg.append(arco);
    a0 = a1;
    const fila = h(f.id === null ? 'div' : 'button', { class: 'porcion', type: f.id === null ? null : 'button', onclick: f.id === null ? null : () => alAbrir(f.id) },
      h('span', { class: 'cuadro', estilo: { background: f.color } }), h('span', { class: 'crece corta' }, f.nombre), h('span', { class: 'mono' }, oculta(num(f.valor))), h('span', { class: 'mono pc' }, `${pct(f.valor, suma)}%`));
    botones.push(fila);
  });
  svg.append(grande, chico);
  marca(-1);
  return [h('div', { class: 'anillo' }, svg), botones];
}

/** Serie en el tiempo con lectura al pasar el dedo. */
export function serie(etiquetas, valores, color = 'var(--ink)', alto = 170) {
  if (valores.length < 2) return h('p', { class: 'pista' }, 'Aún no hay datos suficientes para la gráfica.');
  const izq = estado.privado ? 6 : 50; const der = ANCHO - 6; const arriba = 8; const abajo = alto - 18;
  const min = Math.min(...valores) / 100; const max = Math.max(...valores) / 100;
  const p = paso(Math.max(1, max - min)); const lo = Math.floor(min / p) * p; const hi = Math.max(lo + p, Math.ceil(max / p) * p);
  const y = (e) => abajo - ((e - lo) / (hi - lo)) * (abajo - arriba);
  const n = valores.length; const x = (i) => izq + ((der - izq) * i) / (n - 1);
  const lect = h('div', { class: 'lectura', 'aria-hidden': 'true' });
  const svg = lienzo(alto, `Evolución: de ${etiquetas[0]} (${oculta(eur(valores[0]))}) a ${etiquetas[n - 1]} (${oculta(eur(valores[n - 1]))})`, linea(izq, arriba, izq, abajo), linea(izq, abajo, der, abajo));
  for (let t = lo; t <= hi + p / 100; t += p) {
    svg.append(linea(izq - 4, y(t), izq, y(t), 'var(--line-strong)'));
    if (!estado.privado) svg.append(rotulo(izq - 7, y(t) + 3.5, euros(t * 100), 'end'));
  }
  svg.append(trazo(valores.map((v, i) => [x(i), y(v / 100)]), color, 1.6));
  [0, Math.floor(n / 2), n - 1].forEach((i, k) => svg.append(rotulo(k === 0 ? izq : k === 2 ? der : x(i), alto - 4, etiquetas[i], ['start', 'middle', 'end'][k])));
  const guia = linea(0, arriba, 0, abajo, 'var(--line-strong)', 1, { opacity: 0 });
  const punto = s('circle', { r: 4, fill: 'var(--signal)' });
  svg.append(guia, punto);
  const lee = (i, dedo) => {
    guia.setAttribute('x1', x(i)); guia.setAttribute('x2', x(i)); guia.setAttribute('opacity', dedo ? 1 : 0);
    punto.setAttribute('cx', x(i)); punto.setAttribute('cy', y(valores[i] / 100));
    lect.replaceChildren(h('span', null, etiquetas[i]), h('span', { class: 'fuerte' }, oculta(eur(valores[i]))));
  };
  lee(n - 1);
  sigue(svg, (px) => lee(Math.min(n - 1, Math.max(0, Math.round(((px - izq) / (der - izq)) * (n - 1)))), true), () => lee(n - 1));
  return h('div', null, lect, svg);
}

/** Gasto acumulado del mes frente al anterior y al presupuesto. */
export function ritmo(r, nombreAnterior) {
  const acum = (v) => { let t = 0; return v.map((x) => (t += x)); };
  const c = acum(r.daily).slice(0, r.elapsed_days); const a = acum(r.prev_daily);
  const dias = Math.max(28, r.daily.length, r.prev_daily.length); const tope = r.global_budget_cents;
  const max = Math.max(1, tope, ...c, ...a) * 1.08;
  const alto = 170; const izq = estado.privado ? 6 : 50; const der = ANCHO - 4; const arriba = 6; const abajo = alto - 18;
  const x = (d) => izq + ((der - izq) * d) / (dias - 1); const y = (v) => abajo - (v / max) * (abajo - arriba);
  const svg = lienzo(alto, `Gasto acumulado: ${oculta(eur(c.at(-1) || 0))} este mes; ${oculta(eur(a.at(-1) || 0))} en ${nombreAnterior}`, linea(izq, arriba, izq, abajo), linea(izq, abajo, der, abajo));
  const p = paso(max / 100);
  for (let t = 0; t * 100 <= max; t += p) { svg.append(linea(izq - 4, y(t * 100), izq, y(t * 100), 'var(--line-strong)')); if (!estado.privado) svg.append(rotulo(izq - 7, y(t * 100) + 3.5, euros(t * 100), 'end')); }
  for (const d of [1, 8, 15, 22, 29]) if (d <= dias) svg.append(rotulo(x(d - 1), alto - 4, String(d)));
  if (tope > 0) svg.append(linea(izq, y(tope), der, y(tope), 'var(--signal)', 1, { 'stroke-dasharray': '5 4' }));
  svg.append(trazo(a.map((v, i) => [x(i), y(v)]), 'var(--muted)', 1.2));
  if (c.length) svg.append(trazo(c.map((v, i) => [x(i), y(v)]), 'var(--ink)', 2.2), s('circle', { cx: x(c.length - 1), cy: y(c.at(-1)), r: 4, fill: 'var(--signal)' }));
  const lect = h('div', { class: 'lectura', 'aria-hidden': 'true' });
  const lee = (d) => lect.replaceChildren(h('span', null, `Día ${d + 1}`), h('span', null, c[d] === undefined ? '' : h('b', { class: 'fuerte' }, oculta(eur(c[d])))), h('span', { class: 'apagado' }, a[d] === undefined ? '' : `${nombreAnterior.slice(0, 3)} ${oculta(eur(a[d]))}`));
  const fin = Math.max(0, c.length - 1);
  lee(fin);
  sigue(svg, (px) => lee(Math.min(dias - 1, Math.max(0, Math.round(((px - izq) / (der - izq)) * (dias - 1))))), () => lee(fin));
  const muestra = (color, ancho, raya) => s('svg', { width: 18, height: 8, 'aria-hidden': 'true' }, linea(0, 4, 18, 4, color, ancho, raya && { 'stroke-dasharray': '5 3' }));
  return h('div', null, h('div', { class: 'leyenda' }, h('span', null, muestra('var(--ink)', 2.2), 'este mes'), h('span', null, muestra('var(--muted)', 1.2), nombreAnterior), tope > 0 && h('span', null, muestra('var(--signal)', 1, true), 'presupuesto')), lect, svg);
}

const leyenda = (pares) => h('div', { class: 'leyenda' }, pares.map(([c, t]) => h('span', null, h('i', { class: 'cuadro', estilo: { background: c } }), t)));

/** Barras apiladas; tocar una la elige y la segunda vez la abre. */
export function barras({ etiquetas, pilas, colores, nombres, lecturas, alAbrir, juntas = false, alto = 180, inicial = -1 }) {
  const izq = estado.privado ? 0 : 46; const arriba = 6; const abajo = alto - 18; const n = pilas.length;
  const max = Math.max(1, ...pilas.map((p) => (juntas ? Math.max(...p) : p.reduce((a, b) => a + b, 0))));
  const hueco = (ANCHO - izq) / n; const y = (v) => abajo - (v / max) * (abajo - arriba);
  const svg = lienzo(alto, `${nombres.join(', ')} por mes. ${lecturas.map((l) => l.join(' ')).join('; ')}`, linea(izq, abajo, ANCHO, abajo, 'var(--line-strong)'));
  if (!estado.privado) {
    const p = paso(max / 100) * 100;
    for (let t = p; t <= max; t += p) svg.append(linea(izq, y(t), ANCHO, y(t)), rotulo(izq - 6, y(t) + 3.5, euros(t), 'end'));
  }
  const lect = h('div', { class: 'lectura', 'aria-hidden': 'true' });
  const cols = pilas.map((p, i) => {
    const g = s('g'); const cx = izq + hueco * (i + 0.5);
    if (juntas) {
      const w = Math.min(9, hueco * 0.36);
      p.forEach((v, k) => v > 0 && g.append(s('rect', { x: cx + (k - 1) * (w + 1) + 0.5, y: y(v), width: w, height: abajo - y(v), fill: colores[k] })));
    } else {
      const w = Math.min(34, hueco * 0.62); let b = abajo;
      p.forEach((v, k) => { if (v <= 0) return; const t = abajo - y(v); g.append(s('rect', { x: cx - w / 2, y: b - t, width: w, height: Math.max(0.5, t - 1), fill: colores[k] })); b -= t; });
    }
    const etq = rotulo(cx, alto - 4, etiquetas[i].toUpperCase());
    svg.append(g, etq);
    return { g, etq };
  });
  let elegida = -1;
  const elige = (i) => {
    elegida = i;
    cols.forEach((c, k) => { c.g.setAttribute('opacity', i < 0 || i === k ? 1 : 0.4); c.etq.style.fill = i === k ? 'var(--ink)' : ''; });
    lect.replaceChildren(...(i < 0 ? [h('span', { class: 'apagado' }, 'Toca un mes para ver sus cifras')] : lecturas[i].map((t) => h('span', null, t))));
  };
  cols.forEach((_, i) => svg.append(s('rect', { x: izq + hueco * i, y: 0, width: hueco, height: alto, fill: 'transparent', onclick: () => (elegida === i ? alAbrir?.(i) : elige(i)) })));
  elige(inicial);
  return h('div', null, leyenda(nombres.map((t, k) => [colores[k], t])), lect, svg);
}

export function meses12(datos, elegido, alAbrir) {
  return barras({
    juntas: true, etiquetas: datos.map((m) => CORTOS[partes(m.month)[1] - 1].slice(0, 1)), pilas: datos.map((m) => [m.ingresos_cents, m.gastos_cents]),
    colores: ['var(--ingreso)', 'var(--gasto)'], nombres: ['ingresos', 'gastos'],
    lecturas: datos.map((m) => [mayus(CORTOS[partes(m.month)[1] - 1]), `+${oculta(euros(m.ingresos_cents))}`, `−${oculta(euros(m.gastos_cents))}`, `= ${oculta(eurSigno(m.ingresos_cents - m.gastos_cents))}`]),
    alAbrir: (i) => alAbrir(datos[i].month), inicial: datos.findIndex((m) => m.month === elegido),
  });
}

/** Calendario del mes: más intenso cuanto más se gastó. */
export function calendario(mes, diario, alAbrir) {
  const max = Math.max(1, ...diario); const c = h('div', { class: 'calendario' }, ['L', 'M', 'X', 'J', 'V', 'S', 'D'].map((d) => h('span', { 'aria-hidden': 'true' }, d)));
  diario.forEach((v, i) => {
    const d = `${mes}-${String(i + 1).padStart(2, '0')}`; const parte = v / max;
    const clase = `${d > estado.hoy ? 'futuro' : ''} ${d === estado.hoy ? 'hoy' : ''} ${parte > 0.45 ? 'fuerte-dia' : ''}`;
    const b = h('button', { type: 'button', class: clase, 'aria-label': `Día ${i + 1}: ${oculta(eur(v))}`, onclick: () => alAbrir(d) },
      v > 0 && h('i', { estilo: { opacity: 0.18 + 0.82 * Math.sqrt(parte) } }), h('b', null, String(i + 1)));
    if (i === 0) b.style.gridColumnStart = diaSemana(d) + 1;
    c.append(b);
  });
  return c;
}

export function semana(medias) {
  const alto = 96; const max = Math.max(1, ...medias); const hueco = ANCHO / 7;
  return lienzo(alto, `Gasto medio: ${medias.map((v, i) => `${DIAS[i]} ${oculta(eur(v))}`).join(', ')}`, medias.map((v, i) => {
    const t = (v / max) * (alto - 36); const cx = hueco * (i + 0.5);
    return [s('rect', { x: cx - 11, y: alto - 16 - t, width: 22, height: t, fill: 'var(--ink)', opacity: 0.8 }), rotulo(cx, alto - 3, DIAS[i].toUpperCase()), rotulo(cx, alto - 21 - t, oculta(euros(v)))];
  }));
}

/** Línea pequeña de 30 días, sin ejes. */
export function chispa(valores) {
  if (valores.length < 2) return null;
  const min = Math.min(...valores); const r = Math.max(1e-9, Math.max(...valores) - min);
  const pts = valores.map((v, i) => [(i / (valores.length - 1)) * 62 + 1, 23 - ((v - min) / r) * 22]);
  return s('svg', { viewBox: '0 0 64 24', width: 64, height: 24, 'aria-hidden': 'true' }, trazo(pts, valores.at(-1) >= valores[0] ? 'var(--positive)' : 'var(--gasto)', 1.4));
}
