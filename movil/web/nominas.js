// Nóminas: lista por año, ficha e importación de PDF. El PDF se lee en el
// propio iPhone y no se guarda ni se envía a ningún sitio.
import {
  accion, aviso, bloque, boton, botonIcono, campo, cifra, confirma, CORTOS, dato, dec, dia, editable, elige, estado, eur, fecha, h, hoja, ic, lista, listaCuentas,
  mesLargo, mayus, nav, navAnio, nota, num, numero, oculta, par, partes, pct, texto, vacio,
} from './base.js';
import { hojaMovimiento, nombreDe } from './formularios.js';
import { barras } from './graficas.js';
import { leePdf, pide } from './motor.js';
import { botonOculta, rentaVista } from './secciones.js';

export const vista = { anio: null };
const pista = (t, resto) => h('p', { class: 'pista', ...resto }, t);
const nombreTipo = (k) => estado.tiposNomina.find(([x]) => x === k)?.[1] || k;
const titulo = (mes, kind) => (kind === 'mensual' ? mayus(mesLargo(mes)) : `${mayus(mesLargo(mes))} · ${nombreTipo(kind)}`);

export function nominas() {
  const d = pide('nominas', { anio: vista.anio }); const { s } = d;
  const cab = nav.vuelta(d.hay ? `Nóminas ${d.anio}` : 'Nóminas', botonOculta(), d.hay && navAnio(d.anio, (a) => { vista.anio = a; nav.pinta(); }));
  const botones = h('div', { class: 'botones' }, boton('Importar PDF', importa, { icono: 'file-pdf', clase: 'principal' }), boton('A mano', () => revisa([nueva({ kind: 'mensual' }, { etiqueta: 'Nómina a mano', source: 'manual' })]), { icono: 'plus' }));
  const privado = pista('Los PDF no se guardan ni salen del teléfono: solo quedan sus datos económicos, cifrados. Ni el DNI ni el nº de la Seguridad Social se leen.');
  if (!d.hay) return [cab, vacio('file-pdf', 'Aún no hay nóminas', 'Elige una o varias en PDF: verás lo leído antes de guardarlo.'), botones, h('div', { estilo: { height: '16px' } }), privado];
  const noTrabaje = (meses) => { pide('sin_trabajo', { meses }); aviso('Marcado: no se volverá a avisar'); };
  const x = d.lista;
  const otras = (p) => Math.max(0, p.d.deductions_cents - p.d.irpf_cents - p.d.ss_cents);
  const res = Math.round(d.renta * 100); const resultado = res > 50 ? `a pagar ${eur(res)}` : res < -50 ? `a devolver ${eur(-res)}` : '0,00 €';
  return [
    cab, botones,
    d.avisos.map((a) => nota('warning', a.warning ? 't-aviso' : 'apagado', oculta(a.text), a.months.length > 0 && [
      h('div', { class: 'botones' }, a.months.map((m) => boton(`${mayus(CORTOS[partes(m)[1] - 1])} ${partes(m)[0]}: no trabajé`, () => noTrabaje([m]), { clase: 'bajo' })), a.months.length > 1 && boton('No trabajé en ninguno', () => noTrabaje(a.months), { clase: 'bajo' })),
      pista('Si ese ingreso no era una nómina, cámbialo de categoría o bórralo en Movimientos; si viene de un recurrente, páusalo.', { class: 'pista fina', estilo: { 'margin-top': '10px' } })])),
    h('div', { class: 'rotulo', estilo: { 'margin-top': '24px' } }, `Líquido de ${d.anio}`), cifra(s.net, { clase: 'menor t-ingreso' }),
    h('div', { class: 'datos' }, dato('Bruto', oculta(eur(s.gross)), '', `${s.count} nóminas`), dato('IRPF retenido', oculta(eur(s.irpf)), 't-gasto', `${d.irpf_pct.toFixed(1).replace('.', ',')} % medio`),
      dato('Seg. Social', oculta(eur(s.ss)), '', `${pct(s.ss, s.gross)} % del bruto`), dato('Coste empresa', oculta(eur(d.coste)), '', `+${oculta(eur(s.employer_ss))} aparte`)),
    x.length > 0 && bloque('Mes a mes', null, barras({
      etiquetas: x.map((p) => CORTOS[partes(p.mes)[1] - 1].slice(0, x.length > 8 ? 1 : 3) + (p.d.kind === 'mensual' ? '' : '*')), pilas: x.map((p) => [p.d.net_cents, p.d.irpf_cents, p.d.ss_cents, otras(p)]),
      colores: ['var(--ingreso)', 'var(--gasto)', 'var(--muted)', 'var(--line-strong)'], nombres: ['líquido', 'IRPF', 'Seg. Social', 'otras'],
      lecturas: x.map((p) => [mayus(CORTOS[partes(p.mes)[1] - 1]) + (p.d.kind === 'mensual' ? '' : '*'), `líq. ${oculta(num(p.d.net_cents))}`, `IRPF ${oculta(num(p.d.irpf_cents))}`, `SS ${oculta(num(p.d.ss_cents))}`]), alAbrir: (i) => ficha(x[i].id), inicial: x.length - 1,
    }), pista('Toca una barra para ver sus cifras y otra vez para abrir la nómina.', { class: 'pista fina' })),
    bloque(`Nóminas de ${d.anio}`, null, x.length ? [...x].reverse().map((p) => h('button', { type: 'button', class: 'fila', onclick: () => ficha(p.id) }, h('span', { class: 'crece' }, h('span', { class: 'n' }, titulo(p.mes, p.d.kind)), h('span', { class: 'd corta', estilo: { display: 'block' } }, [p.d.employer, p.d.days > 0 && `${p.d.days} días`].filter(Boolean).join(' · ')),
      p.cambios.length > 0 && h('span', { class: 'd t-aviso', estilo: { display: 'block' } }, oculta(p.cambios[0] + (p.cambios.length > 1 ? ` y ${p.cambios.length - 1} más` : '')))), h('span', { class: 'i t-ingreso' }, oculta(num(p.d.net_cents)), h('small', null, `bruto ${oculta(num(p.d.gross_cents))}`)))) : pista(`Ninguna nómina pagada en ${d.anio}.`, { estilo: { padding: '12px 0' } })),
    s.count > 0 && [
      bloque(`Para la renta de ${d.anio}`, accion('Paso a paso', () => { rentaVista.anio = d.anio; nav.ir('renta'); }), par('Rendimientos íntegros del trabajo', oculta(eur(s.gross)), null, 'fuerte'), par('Retenciones de IRPF', oculta(eur(s.irpf))), par('Cotizaciones a la Seguridad Social', oculta(eur(s.ss))),
        par('Rendimiento neto aprox.', oculta(eur(Math.max(0, s.gross - s.ss - 200000))), '−2.000 € de gastos'), par('Resultado estimado', oculta(resultado), null, 'fuerte')),
      bloque('Lo que cuestas a la empresa', null, par('Te llega a la cuenta', oculta(eur(s.net))), par('IRPF y Seguridad Social que pagas', oculta(eur(s.gross - s.net))), par('Cotizaciones que paga la empresa', oculta(eur(s.employer_ss))), par('Coste total', oculta(eur(d.coste)), null, 'fuerte'),
        d.coste > 0 && pista(`De cada 100 € que cuestas, te llegan ${pct(s.net, d.coste)} €.`, { estilo: { 'margin-top': '10px' } })),
    ],
    h('div', { estilo: { height: '18px' } }), privado,
  ];
}

export function ficha(id) {
  let n;
  try { n = pide('nomina', { id }); } catch (e) { aviso(e.message, { error: true }); return; }
  const { d } = n.p;
  const lineas = (rotulo, lado, clase) => {
    const l = d.lines.filter((x) => x.side === lado);
    return l.length > 0 && bloque(rotulo, null, l.map((x) => par(x.concept + (!x.salarial && lado === 'Devengo' ? ' · no cotiza' : ''), oculta(num(x.amount_cents)), oculta([x.qty > 0 && x.price_cents > 0 && `${dec(x.qty, 2)} × ${num(x.price_cents)}`, x.base_cents > 0 && `base ${num(x.base_cents)}`, x.rate > 0 && lado === 'Empresa' && `${dec(x.rate, 3)} %`].filter(Boolean).join(' · ')), clase)));
  };
  hoja(titulo(n.mes, d.kind), (cerrar) => [
    h('p', { class: 'media' }, d.employer), pista([d.job_title, d.category].filter(Boolean).join(' · ')),
    pista(`${d.period_from === d.period_to ? `El ${dia(d.period_from)}` : `Del ${dia(d.period_from)} al ${dia(d.period_to)}`}${d.days > 0 ? ` · ${d.days} días` : ''} · pagada el ${dia(d.pay_date)}`, { class: 'pista mono fina' }),
    h('div', { class: 'datos' }, dato('Líquido', oculta(eur(d.net_cents)), 't-ingreso'), dato('Bruto', oculta(eur(d.gross_cents))), dato('Deducciones', oculta(eur(d.deductions_cents)), 't-gasto'), dato('Coste empresa', oculta(eur(n.coste)))),
    n.cambios.length > 0 && bloque(`Cambios respecto a ${mesLargo(n.anterior)}`, null, n.cambios.map((c) => h('p', { class: 'tinta2', estilo: { padding: '8px 0', 'border-bottom': '1px solid var(--line)', 'font-size': '15px' } }, oculta(c)))),
    lineas('Devengos', 'Devengo'), lineas('Deducciones', 'Deduccion', 't-gasto'), lineas('Lo que paga la empresa por ti', 'Empresa'),
    bloque('Bases y retención', null, par('Contingencias comunes', oculta(eur(d.base_cc_cents))), par('Contingencias profesionales', oculta(eur(d.base_cp_cents))), par('Base sujeta a IRPF', oculta(eur(d.base_irpf_cents))), par('IRPF retenido', `${oculta(eur(d.irpf_cents))} (${dec(d.irpf_pct, 3)} %)`), par('Seguridad Social que pagas', oculta(eur(d.ss_cents)))),
    pista(n.movimiento ? `Ingreso vinculado: ${dia(n.movimiento.date)} · ${n.movimiento.category_name} · ${n.movimiento.account || 'sin cuenta'}` : 'Sin ingreso vinculado en movimientos (se vincula o crea al editar y guardar).', { estilo: { 'margin-top': '16px' } }),
    h('div', { class: 'botones' }, boton('Editar', () => { cerrar(); revisa([nueva(d, { id: n.p.id, source: n.p.source, etiqueta: 'Editar nómina' })]); }, { icono: 'pencil-simple', clase: 'bajo' }), n.movimiento && boton('Ver movimiento', () => { cerrar(); hojaMovimiento({ t: n.movimiento }); }, { icono: 'receipt', clase: 'bajo' }),
      boton('Borrar', () => { cerrar(); confirma('¿Borrar esta nómina?', 'Se borran sus datos. El ingreso de movimientos se queda como está.', 'Borrar', () => pide('borrar_nomina', { id: n.p.id })); }, { icono: 'trash', clase: 'bajo peligro' })),
  ], { alta: true });
}

// ---------- importar y revisar ----------

const VACIA = { employer: '', job_title: '', category: '', kind: 'mensual', period_from: '', period_to: '', pay_date: '', gross_cents: 0, deductions_cents: 0, net_cents: 0, base_irpf_cents: 0, irpf_cents: 0, ss_cents: 0, employer_ss_cents: 0, lines: [] };
const nueva = (d, { etiqueta, id = null, source = '', page = null }) => ({ etiqueta, id, source, page, d: { ...VACIA, ...d, lines: (d.lines || []).map((l) => ({ ...l })) }, incluir: true, link: 'Auto', repetida: false, e: null });
const clave = (it) => [it.d.employer.toLowerCase(), it.d.period_from, it.d.period_to, it.d.kind].join('|');

async function importa() {
  const archivos = await elige('.pdf,application/pdf', true);
  if (!archivos.length) return;
  aviso(archivos.length > 1 ? `Leyendo ${archivos.length} PDF…` : 'Leyendo el PDF…', { segundos: 2 });
  const formatos = pide('nomina_formatos'); const items = []; const errores = [];
  for (const a of archivos) {
    try {
      const l = await leePdf(new Uint8Array(await a.arrayBuffer()), formatos);
      l.forEach((r, k) => items.push(nueva(r.draft, { etiqueta: l.length > 1 ? `${a.name} · ${k + 1}/${l.length}` : a.name, source: r.source, page: r.page })));
    } catch (e) { errores.push(`${a.name}: ${e.message}`); }
  }
  if (!items.length) { aviso(errores.join(' · ') || 'No se encontró ninguna nómina', { error: true }); return; }
  items.sort((a, b) => a.d.period_to.localeCompare(b.d.period_to) || a.d.period_from.localeCompare(b.d.period_from));
  const vistas = new Set();
  for (const it of items) {
    it.e = pide('nomina_estado', { id: it.id, d: it.d });
    it.repetida = !!it.d.period_from && vistas.has(clave(it));
    it.incluir = !it.repetida && it.e.repetida === null;
    vistas.add(clave(it));
  }
  revisa(items, errores.join(' · '));
}

const mira = (it) => { it.e = pide('nomina_estado', { id: it.id, d: it.d }); };
function situacion(it) {
  const { e } = it;
  if (e.faltan.length) return [`Falta: ${e.faltan.join(', ')}`, 't-mal'];
  if (it.repetida) return ['Repetida en esta tanda', 'apagado'];
  if (e.repetida !== null && !it.id) return ['Ya importada', 'apagado'];
  if (!it.source && it.page) return ['Formato nuevo: revisa', 't-senal'];
  if (it.link === 'Auto' && e.parecido) return [`¿Qué ingreso es? · ${oculta(eur(e.d.net_cents))}`, 't-senal'];
  return [`Lista · ${oculta(eur(e.d.net_cents))}`, 't-bien'];
}

/** Repaso de lo leído. Con varias, primero la lista y cada una se abre aparte. */
function revisa(items, error) {
  let cuenta = estado.cuenta;
  items.forEach(mira);
  const guarda = (c) => {
    const van = items.filter((it) => it.incluir);
    if (!van.length) throw new Error('No hay ninguna nómina marcada');
    const r = pide('guardar_nominas', { cuenta, nominas: van.map((it) => ({ id: it.id, draft: it.e.d, source: it.source, page: it.page, link: it.link, replace: it.e.repetida !== null || it.repetida })) });
    if (r.errors.length) {
      const textos = r.errors.map(([i, e]) => (items.length > 1 ? `${van[i].etiqueta}: ${e}` : e));
      const hechas = new Set(r.saved.map((i) => van[i]));
      items = items.filter((it) => !hechas.has(it));
      if (items.length) mira(items[0]);
      c.repinta();
      throw new Error(`${r.saved.length ? `Guardadas ${r.saved.length}. Faltan: ` : ''}${textos.join(' · ')}`);
    }
    aviso((r.saved.length === 1 ? 'Nómina guardada' : `${r.saved.length} nóminas guardadas`) + (r.learned ? ' · formato aprendido para las próximas' : ''));
  };
  const elCampoCuenta = () => campo('Cuenta si hay que crear el ingreso', listaCuentas(cuenta, (v) => { cuenta = v; }, false));
  const una = items.length === 1;
  const c = hoja(una ? (items[0].id ? 'Editar nómina' : items[0].page ? 'Nómina leída' : 'Nueva nómina') : 'Nóminas leídas', (_, yo) => (una ? [editor(items[0]), elCampoCuenta()] : [
    pista('Revisa lo leído. Toca una para ver o corregir sus datos.'),
    items.map((it) => {
      const [t, clase] = situacion(it);
      return h('div', { class: 'fila' }, h('input', { type: 'checkbox', class: 'marcar', checked: it.incluir, 'aria-label': `Guardar ${it.etiqueta}`, onchange: (e) => { it.incluir = e.target.checked; } }),
        h('button', { type: 'button', class: 'crece', onclick: () => { hoja(it.etiqueta, () => editor(it), { alta: true, alCerrar: () => yo.repinta() }); } }, h('span', { class: 'n' }, it.d.period_to.length >= 7 ? titulo(it.d.period_to.slice(0, 7), it.d.kind) : it.etiqueta), h('span', { class: `d ${clase}`, estilo: { display: 'block' } }, t)), ic('caret-right', 'apagado'));
    }), elCampoCuenta()]), { alta: true, guardar: () => guarda(c) });
  if (error) c.fallo(error);
}

function editor(it) {
  const { d } = it;
  const avisos = h('div'); const enlace = h('div');
  const importe = (k) => numero(editable(d[k]), { oninput: (e) => { d[k] = e.target.value.trim() ? pide('importe', { t: e.target.value }) ?? 0 : 0; repasa(); } });
  const escrito = (k, p) => texto(d[k], { placeholder: p, oninput: (e) => { d[k] = e.target.value; repasa(); } });
  const cuando = (k) => fecha(/^\d{4}-\d\d-\d\d$/.test(d[k]) ? d[k] : '', { onchange: (e) => { d[k] = e.target.value; repasa(); } });
  const repasa = () => {
    mira(it);
    const { e } = it; const n = [];
    if (!it.source && it.page) n.push(nota('lightbulb', 't-senal', 'Formato que aún no conozco: completa lo que falte. Al guardar aprenderé dónde está cada dato para leer solas las próximas.'));
    else if (e.repetida !== null && !it.id) n.push(nota('info', 't-senal', 'Esta nómina ya estaba guardada. Si la guardas, se sustituye por estos datos.'));
    if (e.faltan.length) n.push(nota('warning', 't-mal', `Falta: ${e.faltan.join(', ')}`));
    e.avisos.forEach((t) => n.push(nota('warning', 't-aviso', t)));
    avisos.replaceChildren(...n);
    enlace.replaceChildren(...vinculo());
  };
  /** Con qué ingreso se vincula: se ve antes de guardar y se puede cambiar. */
  const vinculo = () => {
    const { e } = it; const x = e.d;
    if (!/^\d{4}-\d\d-\d\d$/.test(x.pay_date) || x.net_cents <= 0) return [];
    const nom = (t) => `${nombreDe(t)} · ${dia(t.date)} · ${oculta(eur(t.amount_cents))}`;
    if (it.link.Tx && !e.candidatos.some((t) => t.id === it.link.Tx)) it.link = 'Auto';
    const op = [['Auto', e.auto ? `Automático: ${nom(e.auto)}` : 'Automático: crear el ingreso'], ...(e.auto ? [['New', 'Crear un ingreso nuevo']] : []), ...e.candidatos.filter((t) => t.id !== e.auto?.id).map((t) => [t.id, nom(t)])];
    const v = it.link.Tx || it.link; const t = v === 'Auto' ? e.auto : v === 'New' ? null : e.candidatos.find((y) => y.id === v);
    const texto2 = !t && v === 'Auto' && e.parecido ? `Ya hay un ingreso de Nómina de ${oculta(eur(e.parecido.amount_cents))} el ${dia(e.parecido.date)}. Si es este cobro, elígelo arriba; si no, se creará otro de ${oculta(eur(x.net_cents))}.`
      : t ? (t.amount_cents === x.net_cents ? 'El importe ya coincide: solo se vincula.' : `Su importe pasará de ${oculta(eur(t.amount_cents))} a ${oculta(eur(x.net_cents))}, el líquido de la nómina.`) : `Se creará un ingreso de ${oculta(eur(x.net_cents))} el ${dia(x.pay_date)}.`;
    return [campo('Ingreso en Movimientos', lista(op, v, (y) => { it.link = typeof y === 'number' ? { Tx: y } : y; enlace.replaceChildren(...vinculo()); })), pista(texto2, { class: 'pista fina', estilo: { 'margin-top': '8px' } })];
  };
  const conceptos = h('div');
  const pintaLineas = () => conceptos.replaceChildren(...d.lines.map((l, i) => h('div', { class: 'concepto' }, campo('Concepto', texto(l.concept, { oninput: (e) => { l.concept = e.target.value; repasa(); } })),
    h('div', { class: 'tres' }, lista([['Devengo', 'Devengo'], ['Deduccion', 'Deducción'], ['Empresa', 'Empresa']], l.side, (v) => { l.side = v; repasa(); }, { 'aria-label': 'Tipo de concepto' }), numero(editable(l.amount_cents), { 'aria-label': 'Importe', oninput: (e) => { l.amount_cents = pide('importe', { t: e.target.value }) ?? 0; repasa(); } }), botonIcono('trash', 'Quitar el concepto', () => { d.lines.splice(i, 1); pintaLineas(); repasa(); })))));
  pintaLineas();
  repasa();
  return [avisos,
    campo('Empresa', escrito('employer', 'Empresa')), campo('Tipo', lista(estado.tiposNomina, d.kind, (v) => { d.kind = v; repasa(); })),
    h('div', { class: 'dos' }, campo('Desde', cuando('period_from')), campo('Hasta', cuando('period_to')), campo('Fecha de pago', cuando('pay_date')), campo('Líquido', importe('net_cents')), campo('Total devengado', importe('gross_cents')), campo('Total a deducir', importe('deductions_cents')),
      campo('IRPF retenido', importe('irpf_cents')), campo('Base IRPF', importe('base_irpf_cents')), campo('Seg. Social (tú)', importe('ss_cents')), campo('Aporta la empresa', importe('employer_ss_cents')), campo('Puesto', escrito('job_title', 'Puesto')), campo('Categoría', escrito('category', 'Grupo, nivel…'))),
    enlace, bloque('Conceptos', accion('Añadir', () => { d.lines.push({ side: 'Devengo', concept: '', amount_cents: 0 }); pintaLineas(); }), conceptos, !d.lines.length && pista('Son opcionales: sirven para ver el detalle.', { estilo: { padding: '12px 0' } }))];
}
