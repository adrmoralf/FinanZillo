// Piezas comunes de la interfaz. Nada se pinta con HTML escrito a mano: todo
// son nodos con texto, así ningún dato puede colarse como código.
import { ICONOS } from './iconos.js';

export const estado = {
  mes: '', hoy: '', vista: 'mes', privado: false,
  categorias: [], cuentas: [], cuenta: '', colores: [], tiposNomina: [],
};

/** Saltos entre secciones; los pone app.js. */
export const nav = {};

const SVG = 'http://www.w3.org/2000/svg';

function rellena(el, props, hijos) {
  for (const [k, v] of Object.entries(props || {})) {
    if (v === undefined || v === null || v === false) continue;
    if (k === 'class') el.setAttribute('class', v);
    else if (k === 'estilo') for (const [p, x] of Object.entries(v)) el.style.setProperty(p, x);
    else if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (k === 'value' || k === 'checked' || k === 'disabled') el[k] = v;
    else el.setAttribute(k, v === true ? '' : v);
  }
  for (const h of hijos.flat(4)) if (h !== null && h !== undefined && h !== false) el.append(h);
  return el;
}
export const h = (tag, props, ...hijos) => rellena(document.createElement(tag), props, hijos);
export const s = (tag, props, ...hijos) => rellena(document.createElementNS(SVG, tag), props, hijos);
export const ic = (n, clase = '') => h('i', { class: `ic ${clase}`, 'aria-hidden': 'true' }, ICONOS[n]);

// ---------- cifras y fechas (iguales que en el PC) ----------

export const MESES = ['enero', 'febrero', 'marzo', 'abril', 'mayo', 'junio', 'julio', 'agosto', 'septiembre', 'octubre', 'noviembre', 'diciembre'];
export const CORTOS = ['ene', 'feb', 'mar', 'abr', 'may', 'jun', 'jul', 'ago', 'sep', 'oct', 'nov', 'dic'];
export const DIAS = ['lun', 'mar', 'mié', 'jue', 'vie', 'sáb', 'dom'];

export function num(c) {
  const a = Math.abs(Math.round(c));
  const e = String(Math.floor(a / 100));
  const g = e.length < 5 ? e : e.replace(/\B(?=(\d{3})+$)/g, '.');
  return `${c < 0 ? '−' : ''}${g},${String(a % 100).padStart(2, '0')}`;
}
export const eur = (c) => `${num(c)}\u00a0€`;
export const eurSigno = (c) => (c > 0 ? '+' : '') + eur(c);
/** Para el campo de un formulario: sin puntos de miles. */
export const editable = (c) => (c ? num(c).replace(/\./g, '').replace('−', '-') : '');
export const dec = (v, max) => v.toFixed(max).replace(/\.?0+$/, max ? '' : '$&').replace('.', ',');
/** Con un decimal siempre: «6,0». */
export const dec1 = (v) => v.toFixed(1).replace('.', ',');
/** Precio del litro, de milésimas a «1,459». */
export const litro = (m) => (m / 1000).toFixed(3).replace('.', ',');
export const oculta = (t) => (estado.privado ? '•••••' : t);
export const pct = (a, b) => (b <= 0 ? 0 : Math.round((a / b) * 100));
export const mayus = (t) => t.charAt(0).toUpperCase() + t.slice(1);
export const partes = (m) => [Number(m.slice(0, 4)), Number(m.slice(5, 7))];
export const mesLargo = (m) => `${MESES[partes(m)[1] - 1]} de ${partes(m)[0]}`;
export function sumaMes(m, d) {
  const [a, x] = partes(m);
  const t = a * 12 + x - 1 + d;
  return `${Math.floor(t / 12)}-${String((t % 12) + 1).padStart(2, '0')}`;
}
const aFecha = (d) => new Date(Number(d.slice(0, 4)), Number(d.slice(5, 7)) - 1, Number(d.slice(8, 10)));
export function dia(d) {
  if (!/^\d{4}-\d\d-\d\d/.test(d || '')) return d || '';
  const f = aFecha(d);
  const anio = d.slice(0, 4) === estado.hoy.slice(0, 4) ? '' : ` ${d.slice(0, 4)}`;
  return `${DIAS[(f.getDay() + 6) % 7]} ${f.getDate()} ${CORTOS[f.getMonth()]}${anio}`;
}
export const diaSemana = (d) => (aFecha(d).getDay() + 6) % 7;
export function sumaDias(d, n) {
  const f = aFecha(d);
  f.setDate(f.getDate() + n);
  return `${f.getFullYear()}-${String(f.getMonth() + 1).padStart(2, '0')}-${String(f.getDate()).padStart(2, '0')}`;
}

// ---------- colores ----------

export const claro = () => document.documentElement.dataset.tema === 'claro';
/** Sobre papel claro los tonos se oscurecen, como en el PC. */
export function tono(hex) {
  if (!hex || !claro()) return hex || 'var(--muted)';
  const n = parseInt(hex.slice(1), 16);
  const f = (x) => Math.round(x * 0.72);
  return `rgb(${f(n >> 16)},${f((n >> 8) & 255)},${f(n & 255)})`;
}
export const catDe = (id) => estado.categorias.find((c) => c.id === id);
export const tonoCat = (id) => tono(catDe(id)?.tono);
export const colorPresupuesto = (p, base) => (p > 100 ? 'var(--critical)' : p >= 75 ? 'var(--warning)' : base);

// ---------- piezas ----------

export function boton(texto, onclick, { icono, clase = '', ...resto } = {}) {
  return h('button', { type: 'button', class: `boton ${clase}`, onclick, ...resto }, icono && ic(icono), texto);
}
export const botonIcono = (icono, etiqueta, onclick, props) => h('button', { type: 'button', class: 'ib', 'aria-label': etiqueta, onclick, ...props }, ic(icono));

/** Opciones a elegir una; `opciones` = [[valor, texto], …]. */
export function grupo(opciones, valor, alCambiar, etiqueta) {
  const g = h('div', { class: 'grupo', role: 'group', 'aria-label': etiqueta });
  const pinta = (v) => g.replaceChildren(...opciones.map(([k, t]) => h('button', { type: 'button', 'aria-pressed': String(k === v), onclick: () => { pinta(k); alCambiar(k); } }, t)));
  pinta(valor);
  return g;
}

export function bloque(titulo, accion, ...hijos) {
  return h('section', { class: 'bloque' }, h('div', { class: 'titulo' }, h('h2', { class: 'rotulo' }, titulo), accion), hijos);
}
export const accion = (texto, onclick) => h('button', { type: 'button', class: 'enlace', onclick }, texto);
export const vacio = (icono, titulo, texto) => h('div', { class: 'vacio' }, ic(icono), h('b', null, titulo), texto);
export const nota = (icono, clase, ...hijos) => h('div', { class: 'nota' }, ic(icono, clase), h('div', { class: 'crece' }, hijos));
export const par = (k, v, sub, clase = '') => h('div', { class: 'par' }, h('span', null, k, sub && h('small', null, sub)), h('span', { class: clase }, v));
export const barra = (frac, color) => h('div', { class: 'barra' }, h('i', { estilo: { width: `${Math.min(100, Math.max(0, frac * 100))}%`, background: color } }));
export const dato = (rotulo, valor, clase = '', sub) => h('div', null, h('div', { class: 'rotulo' }, rotulo), h('div', { class: `v ${clase}` }, valor), sub && h('div', { class: 's' }, sub));

/** Cifra protagonista: los céntimos y el euro, pequeños y en gris. */
export function cifra(c, { signo = false, clase = '' } = {}) {
  if (estado.privado) return h('div', { class: `cifra ${clase}` }, '•••');
  const [e, d] = num(Math.abs(c)).split(',');
  const pre = c < 0 ? '−' : signo && c > 0 ? '+' : '';
  const larga = e.length > 5 ? 'larga' : '';
  return h('div', { class: `cifra ${clase} ${larga}` }, pre + e, h('small', null, `,${d} €`));
}

export function cabeza(titulo, ...acciones) {
  return h('header', { class: 'cabeza' }, h('h1', null, titulo), acciones);
}
export function navMes(mes, alCambiar) {
  return [
    mes !== estado.hoy.slice(0, 7) && accion('Hoy', () => alCambiar(estado.hoy.slice(0, 7))),
    botonIcono('caret-left', 'Mes anterior', () => alCambiar(sumaMes(mes, -1))),
    botonIcono('caret-right', 'Mes siguiente', () => alCambiar(sumaMes(mes, 1))),
  ];
}
export const navAnio = (anio, alCambiar) => [botonIcono('caret-left', 'Año anterior', () => alCambiar(anio - 1)), botonIcono('caret-right', 'Año siguiente', () => alCambiar(anio + 1))];

// ---------- avisos ----------

const caja = () => document.getElementById('avisos');
/** Los avisos van por encima de las hojas abiertas. */
function encima() {
  const abierta = [...document.querySelectorAll('dialog[open]')].pop();
  (abierta || document.body).append(caja());
}
export async function aviso(texto, { error = false, accion: a, segundos } = {}) {
  // «Apuntado» solo se dice cuando ya está escrito en el aparato.
  if (!error) await nav.alDia?.();
  encima();
  const el = h('div', { class: `aviso ${error ? 'error' : ''}` }, h('span', { class: 'crece' }, texto),
    a && h('button', { type: 'button', onclick: () => { el.remove(); a.hacer(); } }, a.texto));
  if (a?.deshacer) el.dataset.deshacer = '1';
  if (!a) el.addEventListener('click', () => el.remove());
  caja().querySelectorAll('.aviso:not(.error)').forEach((x) => x.remove());
  while (caja().children.length > 1) caja().firstChild.remove();
  caja().append(el);
  setTimeout(() => el.remove(), 1000 * (segundos || (error ? 7 : a ? 6 : 3.5)));
}
/** Tras juntar datos del otro aparato los números pueden cambiar. */
export const quitaDeshacer = () => document.querySelectorAll('.aviso[data-deshacer]').forEach((e) => e.remove());

// ---------- hojas ----------

export const hayHoja = () => !!document.querySelector('dialog[open]');

/**
 * Abre una hoja. `pinta(cerrar, hoja)` devuelve el contenido. Con `guardar`
 * lleva el botón arriba, para que el teclado no lo tape; si falla, el error se
 * ve en la propia hoja.
 */
export function hoja(titulo, pinta, { guardar, texto = 'Guardar', alta = false, alCerrar } = {}) {
  const error = h('div', { class: 'hoja-error', role: 'alert', hidden: true });
  const cuerpo = h('div', { class: 'hoja-cuerpo' });
  const cerrar = () => d.close();
  const fallo = (e) => { error.textContent = String(e?.message || e); error.hidden = false; cuerpo.scrollTop = 0; };
  let ocupado = false;
  const salvar = async () => {
    if (ocupado) return;
    ocupado = true;
    error.hidden = true;
    try { if ((await guardar()) !== false) cerrar(); } catch (e) { fallo(e); } finally { ocupado = false; }
  };
  const titular = h('h2', null, titulo);
  const d = h('dialog', { class: alta ? 'alta' : '', 'aria-label': titulo },
    h('div', { class: 'hoja-cabeza' }, boton(guardar ? 'Cancelar' : 'Cerrar', cerrar, { clase: 'simple' }), titular,
      guardar ? boton(texto, salvar, { clase: 'principal' }) : h('span', { estilo: { width: '74px' } })),
    error, h('form', { class: 'hoja-cuerpo-f', onsubmit: (e) => { e.preventDefault(); if (guardar) salvar(); }, estilo: { display: 'contents' } }, cuerpo, h('button', { type: 'submit', hidden: true })));
  d.addEventListener('close', () => {
    if (d.contains(caja())) document.body.append(caja());
    d.remove();
    alCerrar?.();
  });
  document.body.append(d);
  const control = { cerrar, fallo, titular, cuerpo, repinta: () => cuerpo.replaceChildren(...[pinta(cerrar, control)].flat(4).filter(Boolean)) };
  control.repinta();
  d.showModal();
  document.activeElement?.blur?.();
  return control;
}

export function confirma(titulo, texto, botonTexto, hacer) {
  hoja(titulo, (cerrar, c) => [h('p', { class: 'tinta2' }, texto), h('div', { class: 'botones' },
    boton(botonTexto, async () => { try { await hacer(); cerrar(); } catch (e) { c.fallo(e); } }, { icono: 'trash', clase: 'peligro ancho' }))]);
}

// ---------- campos ----------

export function campo(rotulo, control, icono) {
  return h('label', { class: 'campo' }, h('span', { class: 'rotulo' }, icono && ic(icono), rotulo), control);
}
export const texto = (valor, props) => h('input', { type: 'text', value: valor ?? '', autocomplete: 'off', autocapitalize: 'sentences', ...props });
export const numero = (valor, props) => h('input', { type: 'text', inputmode: 'decimal', class: 'mono', value: valor ?? '', autocomplete: 'off', placeholder: '0,00', ...props });
export const fecha = (valor, props) => h('input', { type: 'date', value: valor ?? '', ...props });
export function lista(opciones, valor, alCambiar, props) {
  const el = h('select', { onchange: () => alCambiar?.(opciones[el.selectedIndex][0]), ...props }, opciones.map(([, t]) => h('option', null, t)));
  el.selectedIndex = Math.max(0, opciones.findIndex(([k]) => k === valor));
  return el;
}
export const marca = (etiqueta, valor, alCambiar) => h('label', { class: 'marca' }, h('input', { type: 'checkbox', checked: valor, onchange: (e) => alCambiar(e.target.checked) }), h('span', null, etiqueta));

/** Cuentas para elegir; con `otra`, permite escribir una nueva. */
export function listaCuentas(valor, alCambiar, otra = true) {
  const op = [['', '(sin cuenta)'], ...estado.cuentas.map((c) => [c, c])];
  if (valor && !estado.cuentas.includes(valor)) op.push([valor, valor]);
  if (otra) op.push(['\u0001', 'Otra cuenta…']);
  const nueva = texto('', { placeholder: 'Nombre de la cuenta nueva', hidden: true, oninput: () => alCambiar(nueva.value.trim()), estilo: { 'margin-top': '8px' } });
  return h('div', null, lista(op, valor, (v) => { nueva.hidden = v !== '\u0001'; if (nueva.hidden) alCambiar(v); else { alCambiar(''); nueva.focus(); } }), nueva);
}
/** Categorías activas de un tipo; «Otros» es la de reserva (sin categoría). */
export function opcionesCategoria(tipo, actual) {
  const reserva = tipo === 'ingreso' ? 'Otros ingresos' : 'Otros';
  const l = estado.categorias.filter((c) => c.ty === tipo && (!c.archived || c.id === actual) && c.name.toLowerCase() !== reserva.toLowerCase()).map((c) => [c.id, c.name]);
  return [[null, reserva], ...l];
}

/** Comparte un archivo con la hoja del iPhone; si no se puede, lo descarga. */
export async function comparte(nombre, contenido, tipo) {
  const archivo = new File([contenido], nombre, { type: tipo });
  if (navigator.canShare?.({ files: [archivo] })) {
    try { await navigator.share({ files: [archivo] }); return true; } catch (e) { if (e.name === 'AbortError') return false; }
  }
  const url = URL.createObjectURL(archivo);
  const a = h('a', { href: url, download: nombre });
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 30000);
  return true;
}
/** Pide uno o varios archivos. */
export function elige(aceptar, varios = false) {
  return new Promise((listo) => {
    const i = h('input', { type: 'file', accept: aceptar, multiple: varios, hidden: true });
    i.addEventListener('change', () => { listo([...i.files]); i.remove(); });
    i.addEventListener('cancel', () => { listo([]); i.remove(); });
    document.body.append(i);
    i.click();
  });
}
