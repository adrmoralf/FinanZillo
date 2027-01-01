// Las pantallas. Cada una devuelve sus nodos y se vuelve a pintar entera
// cuando cambian los datos.
import {
  accion, aviso, barra, bloque, boton, botonIcono, cabeza, campo, cifra, colorPresupuesto, comparte, CORTOS, dato, dec, dec1, dia, estado, eur, eurSigno, grupo, h, ic,
  lista, litro, mayus, MESES, mesLargo, nav, navAnio, navMes, nota, num, numero, oculta, par, partes, pct, sumaMes, tonoCat, vacio,
} from './base.js';
import { filaMovimiento, filaTraspaso, hojaAportar, hojaCategoria, hojaCuenta, hojaFicha, hojaInversion, hojaMovimiento, hojaObjetivo, hojaOperaciones, hojaRapidos, hojaRecurrente, usaRapido } from './formularios.js';
import { anillo, calendario, chispa, meses12, pulso, ritmo, semana, serie } from './graficas.js';
import { pide } from './motor.js';
import { nube, precios, preciosAlDia } from './nube.js';

const cambiaMes = (m) => { estado.mes = m; nav.pinta(); };
const abreMes = (m) => { estado.mes = m; nav.ir('mes'); };
const pista = (t, resto) => h('p', { class: 'pista', ...resto }, t);
const aire = { estilo: { padding: '12px 0' } };

/** Subida o bajada frente al periodo anterior. */
function cambio(ahora, antes, con, subirEsBueno) {
  if (antes <= 0 || !ahora) return null;
  const p = Math.round(((ahora - antes) / antes) * 100);
  return p ? h('span', { class: (p > 0) === subirEsBueno ? 't-bien' : 't-mal' }, `${p > 0 ? '+' : '−'}${Math.abs(p)}% vs ${con}`) : null;
}
export function botonNube() {
  const icono = { bien: 'cloud-check', mirando: 'cloud', conexion: 'cloud-slash' }[nube.estado] || 'warning';
  const textos = { bien: 'Al día con tus aparatos', mirando: 'Sincronizando', conexion: 'Sin conexión' };
  return botonIcono(icono, `Nube: ${textos[nube.estado] || nube.texto}`, () => nav.ir('ajustes'), { id: 'nube', hidden: nube.estado === 'sin' });
}
export const botonOculta = () => botonIcono(estado.privado ? 'eye-slash' : 'eye', estado.privado ? 'Enseñar importes' : 'Ocultar importes', () => { estado.privado = !estado.privado; nav.pinta(); }, { 'aria-pressed': String(estado.privado) });

// ---------- mes ----------

/** El año solo se dice si no es este: el título comparte línea con los botones. */
const mesTitulo = (m) => { const [a, x] = partes(m); return a === partes(estado.hoy)[0] ? mayus(MESES[x - 1]) : `${mayus(CORTOS[x - 1])} ${a}`; };

function reparto(titulo, cats, total, palabra, clase) {
  const filas = cats.slice(0, 7).map((c) => ({ id: c.id, nombre: c.name, valor: c.total_cents, color: tonoCat(c.id) }));
  const resto = cats.slice(7).reduce((a, c) => a + c.total_cents, 0);
  if (resto > 0) filas.push({ id: null, nombre: `Otras (${cats.length - 7})`, valor: resto, color: 'var(--muted)' });
  const [dibujo, leyenda] = filas.length ? anillo(filas, total, palabra, (id) => hojaFicha(id, estado.mes)) : [pista(`Sin ${titulo.toLowerCase()} este mes`, { estilo: { padding: '24px 0', 'text-align': 'center' } }), null];
  return h('section', { class: 'bloque' }, h('div', { class: 'titulo' }, h('h2', { class: 'rotulo' }, `${titulo} por categoría`), h('span', { class: `mono fuerte ${clase}` }, oculta(eur(total)))), dibujo, leyenda);
}
function lineaPresupuesto(nombre, color, gastado, tope, alTocar) {
  const p = pct(gastado, tope);
  return h('button', { type: 'button', class: 'fila', estilo: { display: 'block', 'border-bottom': 0 }, onclick: alTocar }, h('span', { class: 'entre' }, h('span', { class: 'corta' }, nombre),
    h('span', { class: 'mono pista fina' }, `${oculta(num(gastado))} / ${oculta(num(tope))} `, h('b', { estilo: { color: colorPresupuesto(p, 'var(--ink2)') } }, `${p}%`))), barra(gastado / Math.max(1, tope), colorPresupuesto(p, color)));
}

export function mes() {
  const d = pide('mes', { mes: estado.mes }); const { s } = d; const [, mAntes] = partes(s.prev_month); const antes = CORTOS[mAntes - 1];
  const total = d.cuentas.reduce((a, c) => a + c.current_cents, 0) + d.inversiones;
  const malo = d.saldo_previsto < 0 || (s.global_budget_cents > 0 && d.gasto_previsto > s.global_budget_cents);
  return [
    cabeza(mesTitulo(estado.mes), botonNube(), botonOculta(), navMes(estado.mes, cambiaMes)),
    h('div', { class: 'rotulo' }, 'Saldo del mes'), cifra(d.saldo, { signo: true, clase: d.saldo < 0 ? 't-mal' : '' }),
    h('div', { class: 'datos' },
      dato('Ingresos', oculta(eur(s.ingresos_cents)), 't-ingreso', cambio(s.ingresos_cents, s.prev_ingresos_cents, antes, true)),
      dato('Gastos', oculta(eur(s.gastos_cents)), 't-gasto', cambio(s.gastos_cents, s.prev_gastos_cents, antes, false)),
      d.saldo_previsto !== null ? dato('Al cerrar el mes', oculta(eurSigno(d.saldo_previsto)), malo ? 't-mal' : 't-bien', `gasto previsto ${oculta(eur(d.gasto_previsto))}`) : dato('Movimientos', String(s.count)),
      dato('Media diaria', oculta(eur(d.media_diaria)), '', `${d.dias_sin_gastar} de ${s.elapsed_days} días sin gastar`)),
    bloque('Rápidos', accion(d.rapidos.length ? 'Editar' : 'Crear uno', () => hojaRapidos(d.rapidos)), h('div', { estilo: { height: '12px' } }), d.rapidos.length
      ? h('div', { class: 'pildoras corridas' }, d.rapidos.map((t) => h('button', { type: 'button', class: 'pildora', onclick: () => usaRapido(t) }, t.name, h('span', { class: 'mono' }, oculta(num(t.amount_cents))))))
      : pista('Guarda tus gastos habituales (café, metro…) para apuntarlos con un toque.')),
    reparto('Gastos', s.by_category, s.gastos_cents, 'gastado', 't-gasto'),
    s.ingresos_cents > 0 && reparto('Ingresos', s.by_category_ingreso, s.ingresos_cents, 'ingresado', 't-ingreso'),
    bloque('Últimos movimientos', accion('Ver todos', () => nav.movimientos({ mes: estado.mes })), d.ultimos.length ? d.ultimos.map((t) => filaMovimiento(t, true)) : vacio('receipt', 'Aún no hay movimientos', 'Pulsa + para apuntar el primero.')),
    bloque('Cuentas', accion('Gestionar', () => nav.ir('cuentas')), d.cuentas.map((a) => h('button', { type: 'button', class: 'fila', onclick: () => hojaCuenta(a) },
      h('span', { class: 'crece' }, h('span', { class: 'n' }, a.name), a.apy > 0 && h('span', { class: 'd t-bien', estilo: { display: 'block' } }, `${dec(a.apy, 3)} % TAE · +${oculta(eur(a.interest_cents))} este mes`)), h('span', { class: `i ${a.current_cents < 0 ? 't-mal' : ''}` }, oculta(num(a.current_cents))))),
    d.inversiones > 0 && h('button', { type: 'button', class: 'fila', onclick: () => nav.ir('inversiones') }, h('span', { class: 'crece n' }, 'Inversiones'), h('span', { class: 'i' }, oculta(num(d.inversiones)))),
    h('div', { class: 'rotulo', estilo: { 'margin-top': '16px' } }, 'Patrimonio'), cifra(total, { clase: 'menor' })),
    bloque('Presupuestos', accion('Ajustar', () => nav.ir('presupuestos')), h('div', { estilo: { height: '6px' } }), s.global_budget_cents > 0 && lineaPresupuesto('Total del mes', 'var(--ink)', s.gastos_cents, s.global_budget_cents, () => nav.ir('presupuestos')),
      s.budgets.slice(0, 6).map((b) => lineaPresupuesto(b.name, tonoCat(b.id), b.spent_cents, b.budget_cents, () => hojaFicha(b.id, estado.mes))), !s.budgets.length && !s.global_budget_cents && pista('Sin presupuestos. Ponlos en Presupuestos para ver aquí cómo vas.', aire)),
    bloque('Gasto diario · 12 meses', null, pista('Toca una línea para abrir ese mes.', { class: 'pista fina', estilo: { padding: '8px 0 4px' } }), pulso(d.pulso, estado.mes, (m) => { if (m !== estado.mes) cambiaMes(m); })),
    bloque('Calendario', null, calendario(estado.mes, s.daily, (x) => nav.movimientos({ mes: estado.mes, dia: x }))),
    d.ideas.length > 0 && bloque('Ideas', null, d.ideas.slice(0, 3).map((t) => h('p', { class: 'tinta2', estilo: { padding: '9px 0', 'border-bottom': '1px solid var(--line)', 'font-size': '15px' } }, oculta(t)))),
  ];
}

// ---------- movimientos ----------

const PAGINA = 150;
const limpio = () => ({ mes: estado.mes || null, dia: null, tipo: null, categoria: null, cuenta: '', q: '', min: '', max: '', cuantos: PAGINA, mas: false });
export let filtro = limpio();
export const reiniciaFiltro = (f = {}) => { filtro = { ...limpio(), ...f }; };

export function movimientos() {
  const f = filtro;
  const zona = h('div');
  const quita = h('div', { class: 'botones' }, boton('Quitar filtros', () => { reiniciaFiltro({ mes: f.mes, mas: true }); nav.pinta(); }, { clase: 'bajo' }));
  const embudo = botonIcono('funnel-simple', 'Filtros', () => { f.mas = !f.mas; nav.pinta(); }, { 'aria-expanded': String(f.mas) });
  const busca = () => {
    const puestos = [f.categoria, f.cuenta, f.min, f.max].filter(Boolean).length;
    quita.hidden = !puestos;
    embudo.classList.toggle('t-senal', puestos > 0);
    embudo.setAttribute('aria-label', puestos ? `Filtros (${puestos} puestos)` : 'Filtros');
    const importe = (t) => (t.trim() ? pide('importe', { t }) : null);
    const d = pide('movimientos', { cuantos: f.cuantos, filtro: { month: f.dia ? null : f.mes, from: f.dia, to: f.dia, ty: f.tipo, category_id: f.categoria, account: f.cuenta || null, q: f.q.trim() || null, amount_min: importe(f.min), amount_max: importe(f.max) } });
    const { items, total_count: total, gastos_cents: g, ingresos_cents: i } = d.lista;
    const dias = [...new Set([...items, ...d.transferencias].map((t) => t.date))].sort().reverse();
    const porDia = Object.groupBy ? Object.groupBy(items, (t) => t.date) : items.reduce((a, t) => { (a[t.date] ||= []).push(t); return a; }, {});
    zona.replaceChildren(...[
      h('div', { class: 'datos', estilo: { 'margin-top': '18px' } }, dato('Gastos', oculta(eur(g)), 't-gasto'), dato('Ingresos', oculta(eur(i)), 't-ingreso')),
      h('p', { class: 'pista mono fina', estilo: { 'margin-top': '10px' } }, `${total} ${total === 1 ? 'movimiento' : 'movimientos'} · saldo ${oculta(eurSigno(i - g))}`),
      !dias.length && vacio('magnifying-glass', 'No hay movimientos con estos filtros', 'Prueba con otro mes o quita los filtros.'),
      ...dias.flatMap((x) => {
        const l = porDia[x] || [];
        return [h('div', { class: 'dia' }, h('b', null, dia(x)), h('span', null, oculta(num(l.reduce((a, t) => a + (t.ty === 'ingreso' ? t.amount_cents : -t.amount_cents), 0))))), ...l.map((t) => filaMovimiento(t)), ...d.transferencias.filter((t) => t.date === x).map(filaTraspaso)];
      }),
      items.length < total && h('div', { class: 'botones' }, boton(`Mostrar más (${items.length} de ${total})`, () => { f.cuantos += PAGINA; busca(); }, { clase: 'ancho' })),
    ].filter(Boolean));
  };
  const pon = (k) => (v) => { f[k] = v; f.cuantos = PAGINA; busca(); };
  const cats = estado.categorias.filter((c) => !f.tipo || c.ty === f.tipo).map((c) => [c.id, c.name]);
  if (f.categoria && !cats.some(([id]) => id === f.categoria)) f.categoria = null;
  let espera;
  busca();
  return [
    cabeza('Movimientos', botonOculta(), embudo),
    h('div', { class: 'fila-flex' }, f.mes
      ? [botonIcono('caret-left', 'Mes anterior', () => { f.mes = sumaMes(f.mes, -1); f.dia = null; nav.pinta(); }), h('span', { class: 'crece media', estilo: { 'text-align': 'center' } }, mayus(mesLargo(f.mes))), botonIcono('caret-right', 'Mes siguiente', () => { f.mes = sumaMes(f.mes, 1); f.dia = null; nav.pinta(); })]
      : h('span', { class: 'crece media' }, 'Todos los meses'),
    boton(f.mes ? 'Todos' : 'Por mes', () => { f.mes = f.mes ? null : estado.mes; f.dia = null; nav.pinta(); }, { clase: 'bajo' })),
    f.dia && h('div', { class: 'botones' }, boton(`Solo el ${dia(f.dia)}`, () => { f.dia = null; nav.pinta(); }, { icono: 'x', clase: 'bajo' })),
    h('div', { class: 'campo', estilo: { 'margin-top': '10px' } }, h('input', { type: 'search', value: f.q, placeholder: 'Buscar · #etiqueta', 'aria-label': 'Buscar movimientos', autocomplete: 'off', enterkeyhint: 'search', oninput: (e) => { clearTimeout(espera); const v = e.target.value; espera = setTimeout(() => pon('q')(v), 180); } })),
    h('div', { estilo: { 'margin-top': '10px' } }, grupo([[null, 'Todo'], ['gasto', 'Gastos'], ['ingreso', 'Ingresos']], f.tipo, (v) => { f.tipo = v; nav.pinta(); }, 'Tipo')),
    f.mas && [h('div', { class: 'dos' }, campo('Categoría', lista([[null, 'Todas'], ...cats], f.categoria, pon('categoria'))), campo('Cuenta', lista([['', 'Todas'], ...estado.cuentas.map((c) => [c, c])], f.cuenta, pon('cuenta'))),
      campo('Desde (€)', numero(f.min, { oninput: (e) => pon('min')(e.target.value) })), campo('Hasta (€)', numero(f.max, { oninput: (e) => pon('max')(e.target.value) }))),
    quita],
    zona,
  ];
}

// ---------- cuentas ----------

export function cuentas() {
  const d = pide('cuentas'); const l = d.cuentas;
  const total = l.reduce((a, c) => a + c.current_cents, 0);
  const mueve = (i, j) => { const v = l.map((c) => c.name); [v[i], v[j]] = [v[j], v[i]]; pide('ordenar_cuentas', { nombres: v }); };
  return [
    cabeza('Cuentas', botonOculta(), botonIcono('arrows-left-right', 'Nueva transferencia', () => hojaMovimiento({ tipo: 'traspaso' })), botonIcono('plus', 'Nueva cuenta', () => hojaCuenta())),
    h('div', { class: 'rotulo' }, 'Patrimonio'), cifra(total + d.inversiones),
    pista(`cuentas ${oculta(eur(total))} · inversiones ${oculta(eur(d.inversiones))}`, { class: 'pista mono fina', estilo: { 'margin-top': '8px' } }),
    h('div', { estilo: { 'margin-top': '10px' } }, serie(d.patrimonio.map((p) => dia(p.date)), d.patrimonio.map((p) => p.accounts_cents + p.investments_cents), 'var(--ink)', 190)),
    bloque('Saldos', null, l.map((a, i) => {
      const sub = [a.stored && !a.opening_date.startsWith('1970') ? `saldo inicial ${oculta(eur(a.opening_cents))} el ${dia(a.opening_date)}` : 'sin saldo inicial: se calcula desde cero', a.apy > 0 && `${dec(a.apy, 3)} % TAE · +${oculta(eur(a.interest_cents))} este mes`, a.future_cents !== 0 && `${oculta(eurSigno(a.future_cents))} con fecha futura, aún sin contar`].filter(Boolean);
      return h('div', { class: 'fila' }, h('button', { type: 'button', class: 'crece', onclick: () => hojaCuenta(a) }, h('span', { class: 'entre' }, h('span', { class: 'n corta' }, a.name), h('span', { class: `i fuerte ${a.current_cents < 0 ? 't-mal' : ''}` }, oculta(eur(a.current_cents)))), h('span', { class: 'd', estilo: { display: 'block' } }, sub.join(' · '))),
        l.length > 1 && botonIcono(i ? 'arrow-up' : 'arrow-down', i ? `Subir ${a.name}` : `Bajar ${a.name}`, () => (i ? mueve(i, i - 1) : mueve(0, 1))));
    }), !l.length && vacio('bank', 'Aún no hay cuentas', 'Crea una con su saldo inicial para que los saldos cuadren con el banco.')),
    pista('Toca una cuenta para cambiar su saldo inicial o su TAE, cuadrarla con el banco o renombrarla.', { estilo: { 'margin-top': '14px' } }),
    l.length > 0 && campo('Cuenta al apuntar', lista(l.map((a) => [a.name, a.name]), d.predeterminada, (v) => pide('ajuste', { clave: 'default_account', valor: v }))),
  ];
}

// ---------- más ----------

export const MAS = [
  ['presupuestos', 'chart-pie-slice', 'Presupuestos', 'Límites, ritmo de gasto y categorías'], ['recurrentes', 'repeat', 'Recurrentes', 'Lo que se apunta solo cada mes'], ['nominas', 'money', 'Nóminas', 'Importar PDF, evolución y coste'],
  ['renta', 'scales', 'Renta', 'Cuánto te saldría la declaración'], ['inversiones', 'chart-line-up', 'Inversiones', 'Fondos, acciones y cripto'], ['objetivos', 'target', 'Objetivos', 'Huchas para metas concretas'],
  ['anio', 'calendar', 'Año', 'Mes a mes y en qué se fue'], ['gasolina', 'gas-pump', 'Gasolina', 'Lo que gasta el coche a los 100 km'], ['informe', 'file-text', 'Informe', 'El mes resumido, para compartir'], ['ajustes', 'gear-six', 'Ajustes', 'Seguridad, nube, copias e importar'],
];
export function mas() {
  return [cabeza('Más', botonIcono('lock-simple', 'Bloquear', () => nav.bloquea())), MAS.map(([v, icono, t, d]) => h('button', { type: 'button', class: 'opcion', onclick: () => nav.ir(v) }, ic(icono), h('span', { class: 'crece' }, h('b', null, t), h('span', null, d)), ic('caret-right', 'apagado')))];
}

// ---------- presupuestos ----------

export function presupuestos() {
  const d = pide('presupuestos', { mes: estado.mes }); const { s } = d; const nombre = MESES[partes(s.prev_month)[1] - 1];
  const gastado = new Map(s.by_category.map((c) => [c.id, c.total_cents])); const topes = new Map(s.budgets.map((b) => [b.id, b.budget_cents]));
  let global = d.global ? num(d.global).replace(/\./g, '') : '';
  const p = pct(s.gastos_cents, s.global_budget_cents);
  const hasta = s.prev_daily.slice(0, s.elapsed_days).reduce((a, b) => a + b, 0); const dif = s.gastos_cents - hasta;
  const fila = (c) => {
    const g = gastado.get(c.id) || 0; const t = topes.get(c.id) || 0; const q = pct(g, t);
    return h('button', { type: 'button', class: 'fila', onclick: () => hojaFicha(c.id, estado.mes) }, h('span', { class: 'tira', estilo: { background: tonoCat(c.id) } }),
      h('span', { class: 'crece' }, h('span', { class: 'entre' }, h('span', { class: 'n corta' }, c.name), h('span', { class: 'i' }, t ? `${oculta(num(g))} / ${oculta(num(t))}` : g ? oculta(num(g)) : '')),
        t ? barra(g / t, colorPresupuesto(q, tonoCat(c.id))) : h('span', { class: 'd' }, [c.fixed && 'fijo', c.ty === 'gasto' && 'sin límite', `${c.usage_count} movimientos en total`].filter(Boolean).join(' · '))),
      t > 0 && h('b', { class: 'mono', estilo: { width: '46px', 'text-align': 'right', 'font-size': '13px', color: colorPresupuesto(q, 'var(--ink2)') } }, `${q}%`));
  };
  const top = s.by_category.find((c) => c.id !== null);
  const historia = top && pide('categoria', { id: top.id, mes: estado.mes }).serie;
  const archivadas = d.categorias.filter((c) => c.archived);
  return [
    nav.vuelta('Presupuestos', navMes(estado.mes, cambiaMes)), h('p', { class: 'media tinta2' }, mayus(mesLargo(estado.mes))),
    bloque('Total del mes', null, h('div', { class: 'fila-flex' }, h('div', { class: 'crece' }, campo('Presupuesto (€)', numero(global, { placeholder: 'sin límite', oninput: (e) => { global = e.target.value; } }))), boton('Guardar', () => { try { pide('presupuesto_global', { importe: global }); aviso('Presupuesto total guardado'); } catch (e) { aviso(e.message, { error: true }); } }, { clase: 'alineado' })),
      s.global_budget_cents > 0 && [h('p', { class: 'mono pista', estilo: { 'margin-top': '14px', color: colorPresupuesto(p, 'var(--ink2)') } }, `${oculta(eur(s.gastos_cents))} de ${oculta(eur(s.global_budget_cents))} · ${p}%`), barra(s.gastos_cents / s.global_budget_cents, colorPresupuesto(p, 'var(--ink)'))]),
    bloque('Ritmo de gasto', null, ritmo(s, nombre), s.is_current && s.prev_gastos_cents > 0 && h('p', { class: dif > 0 ? 't-mal' : 't-bien', estilo: { 'margin-top': '8px', 'font-size': '15px' } }, `Vas ${oculta(eur(Math.abs(dif)))} por ${dif > 0 ? 'encima' : 'debajo'} de ${nombre} a estas alturas del mes.`)),
    bloque('Categorías de gasto', accion('Nueva', () => hojaCategoria(null)), d.categorias.filter((c) => c.ty === 'gasto' && !c.archived).map(fila)),
    bloque('Categorías de ingreso', accion('Nueva', () => hojaCategoria(null, 'ingreso')), d.categorias.filter((c) => c.ty === 'ingreso' && !c.archived).map((c) => { gastado.set(c.id, s.by_category_ingreso.find((x) => x.id === c.id)?.total_cents || 0); return fila(c); })),
    archivadas.length > 0 && bloque('Archivadas', null, archivadas.map((c) => h('div', { class: 'fila' }, h('span', { class: 'crece apagado' }, `${c.icon} ${c.name}`), accion('Recuperar', () => pide('recuperar_categoria', { id: c.id }))))),
    historia && bloque(`${top.name} · 12 meses`, null, serie(historia.map((m) => CORTOS[partes(m.month)[1] - 1]), historia.map((m) => m.gastos_cents), tonoCat(top.id), 150)),
  ];
}

// ---------- recurrentes ----------

export function recurrentes() {
  const d = pide('recurrentes');
  const alMes = d.lista.filter((r) => r.active && r.kind !== 'traspaso' && r.ty === 'gasto').reduce((a, r) => a + r.amount_cents, 0);
  return [
    nav.vuelta('Recurrentes', botonIcono('plus', 'Nuevo recurrente', () => hojaRecurrente())), pista('Se apuntan solos cada mes, el día indicado. Si la app estaba cerrada, se ponen al día al abrirla.'),
    h('div', { class: 'rotulo', estilo: { 'margin-top': '22px' } }, 'Gasto fijo al mes'), cifra(alMes, { clase: 'menor' }),
    bloque('Cada mes', null, !d.lista.length && vacio('repeat', 'Sin recurrentes', 'Añade la nómina, el alquiler o tus suscripciones para que se apunten solos.'), d.lista.map((r) => {
      const que = r.kind === 'traspaso' ? `Traspaso ${r.from_account} → ${r.to_account}` : r.kind === 'aportacion' ? `Aportación a ${r.investment_name}${r.from_account ? ` desde ${r.from_account}` : ''}` : `${r.category_name} · ${r.account}`;
      const tipo = r.kind === 'traspaso' ? '' : r.ty;
      return h('div', { class: `fila ${r.active ? '' : 'apagado'}` }, h('button', { type: 'button', class: 'crece fila-flex', onclick: () => hojaRecurrente(r) }, h('span', { class: 'mono fuerte', estilo: { width: '26px', 'font-size': '17px' } }, String(r.day_of_month)),
        h('span', { class: 'crece' }, h('span', { class: 'n corta', estilo: { display: 'block' } }, r.note || r.category_name || que), h('span', { class: 'd', estilo: { display: 'block' } }, `${que}${r.last_applied ? ` · último: ${mesLargo(r.last_applied)}` : ''}${r.active ? '' : ' · en pausa'}`)),
        h('span', { class: `i ${tipo === 'ingreso' && r.active ? 't-ingreso' : ''}` }, oculta((tipo === 'ingreso' ? '+' : tipo === 'gasto' ? '−' : '') + num(r.amount_cents)))),
      botonIcono(r.active ? 'pause' : 'play', r.active ? 'Pausar' : 'Reanudar', () => pide('activar_recurrente', { id: r.id, activo: !r.active })));
    })),
    d.sugerencias.length > 0 && bloque('Parecen suscripciones', null, pista('Pagos iguales que se repiten en 3 o más de los últimos 5 meses.', aire), d.sugerencias.map((x) => h('button', { type: 'button', class: 'fila', onclick: () => hojaRecurrente({ ...x, ty: 'gasto', day_of_month: Math.min(31, Math.max(1, x.typical_day)) }, true) },
      h('span', { class: 'crece' }, h('span', { class: 'n' }, x.note), h('span', { class: 'd', estilo: { display: 'block' } }, `${x.category_name} · ${x.months_seen} meses · día ${x.typical_day}`)), h('span', { class: 'i' }, oculta(eur(x.amount_cents)), h('small', null, 'hacer recurrente'))))),
  ];
}

// ---------- objetivos ----------

export function objetivos() {
  const l = pide('objetivos');
  return [
    nav.vuelta('Objetivos', botonIcono('plus', 'Nuevo objetivo', () => hojaObjetivo())), pista('Huchas para metas concretas. Lo que aportas aquí es un apartado: no mueve dinero de tus cuentas.'),
    !l.length && vacio('target', 'Sin objetivos', 'Crea uno (un viaje, un colchón de seguridad…) y ve aportando.'),
    l.map((g) => {
      const p = pct(g.saved_cents, g.target_cents); const falta = g.target_cents - g.saved_cents; let t = '';
      if (falta <= 0) t = '¡Conseguido!';
      else if (g.deadline) {
        const meses = Math.max(1, Math.ceil((Date.parse(g.deadline) - Date.parse(estado.hoy)) / 86400000 / 30.44));
        t = g.deadline < estado.hoy ? `La fecha límite (${dia(g.deadline)}) ya pasó; faltan ${oculta(eur(falta))}` : `Para llegar el ${dia(g.deadline)}: ${oculta(eur(Math.trunc(falta / meses)))} al mes durante ${meses} meses`;
      }
      return h('section', { class: 'bloque' }, h('div', { class: 'titulo' }, h('h2', { class: 'grande corta' }, `${g.icon} ${g.name}`), accion('Editar', () => hojaObjetivo(g))), h('div', { class: 'entre', estilo: { 'margin-top': '12px' } }, h('b', { class: 'mono', estilo: { 'font-size': '19px' } }, oculta(eur(g.saved_cents))), h('span', { class: 'mono pista fina' }, `de ${oculta(eur(g.target_cents))} · ${p}%`)), barra(g.saved_cents / g.target_cents, p >= 100 ? 'var(--positive)' : 'var(--ink)'),
        t && pista(t, { estilo: { 'margin-top': '10px' } }), h('div', { class: 'botones' }, boton('Aportar', () => hojaAportar(g, false), { icono: 'plus', clase: 'bajo' }), g.saved_cents > 0 && boton('Retirar', () => hojaAportar(g, true), { clase: 'bajo' })));
    }),
  ];
}

// ---------- inversiones ----------

export function inversiones() {
  const d = pide('inversiones'); const abiertas = d.items.filter((i) => !i.cerrada); const cerradas = d.items.filter((i) => i.cerrada);
  const fila = (i) => {
    const hora = i.price_source || i.price_fetched_at?.slice(0, 16);
    const quien = i.provider === 'manual' ? 'manual' : i.symbol;
    const curso = i.pending_cents > 0 ? `${oculta(eur(i.pending_cents))} en curso · ` : '';
    const tiene = i.units > 0 ? `${dec(i.units, 4)} ud · ${curso}` : curso || 'sin compras todavía · ';
    const sub = i.cerrada ? `${quien} · sin participaciones` : `${quien} · ${tiene}${i.price_eur ? `${i.price_eur.toFixed(2).replace('.', ',')} €` : 'sin precio'}${hora ? ` · ${hora}` : ''}`;
    return h('div', { class: 'fila' }, h('button', { type: 'button', class: 'crece fila-flex', onclick: () => hojaInversion(i) }, h('span', { class: 'crece' }, h('span', { class: 'n corta', estilo: { display: 'block' } }, i.name), h('span', { class: 'd', estilo: { display: 'block' } }, sub)),
      !i.cerrada && chispa(i.history.map((x) => x[1])), h('span', { class: 'i' }, i.cerrada ? '' : oculta(i.value_cents === null ? '—' : eur(i.value_cents)), i.ganancia !== null && h('small', { class: i.ganancia < 0 ? 't-mal' : 't-bien' }, oculta(eurSigno(i.ganancia))))),
    botonIcono('notepad', `Compras y ventas de ${i.name}`, () => hojaOperaciones(i)));
  };
  const porc = d.coste > 0 ? ` (${d.ganancia < 0 ? '−' : '+'}${Math.abs((d.ganancia / d.coste) * 100).toFixed(1).replace('.', ',')} %)` : '';
  return [
    nav.vuelta('Inversiones', botonOculta(), botonIcono('arrow-clockwise', precios.ocupado ? 'Actualizando precios' : 'Actualizar precios', () => preciosAlDia(true), { disabled: precios.ocupado }), botonIcono('plus', 'Nueva inversión', () => hojaInversion())),
    h('div', { class: 'rotulo' }, 'Valor actual'), cifra(d.valor), h('div', { class: 'datos' }, dato('Invertido', oculta(eur(d.coste))), dato('Ganancia', oculta(eurSigno(d.ganancia)), d.ganancia < 0 ? 't-mal' : 't-bien', porc.trim())),
    d.sin_precio > 0 && pista(`${d.sin_precio === 1 ? '1 inversión no tiene precio todavía y cuenta' : `${d.sin_precio} inversiones no tienen precio todavía y cuentan`} por lo invertido, sin ganancia ni pérdida.`, aire),
    bloque('Posiciones', null, abiertas.length ? abiertas.map(fila) : vacio('chart-line-up', 'Sin inversiones', 'Añade un fondo, ETF o cripto: el precio se busca solo en Yahoo o CoinGecko.')),
    cerradas.length > 0 && bloque('Cerradas', null, pista('Vendidas enteras. Se guardan porque sus ventas cuentan en la renta de su año.', aire), cerradas.map(fila)),
    pista(nube.estado === 'sin' ? 'Los precios llegan a través de tu nube: actívala en Ajustes.' : 'Los precios se actualizan al abrir y cada 15 minutos. Sin conexión se usa el último guardado.', { estilo: { 'margin-top': '14px' } }),
  ];
}

// ---------- renta ----------

const eu = (v) => eur(Math.round(v * 100));
export const rentaVista = { anio: null };
export function renta() {
  const { i, o, nada, comunidades, edades } = pide('renta', { anio: rentaVista.anio });
  const signo = o.result > 0.5 ? 1 : o.result < -0.5 ? -1 : 0; const color = signo > 0 ? 't-mal' : signo < 0 ? 't-bien' : '';
  const punto = (t) => h('p', { class: 'tinta2', estilo: { padding: '9px 0', 'border-bottom': '1px solid var(--line)', 'font-size': '14.5px' } }, t);
  const guarda = (clave) => (v) => pide('ajuste', { clave, valor: v });
  return [
    nav.vuelta(`Renta ${i.year}`, botonOculta(), navAnio(i.year, (a) => { rentaVista.anio = a; nav.pinta(); })), pista(`Estimación orientativa del IRPF de ${i.year} (se declara en primavera de ${i.year + 1}), con tus nóminas, los intereses de tus cuentas y tus ventas de inversiones.`),
    h('div', { class: 'dos' }, campo('Comunidad', lista([['', 'Elige…'], ...comunidades], i.region, guarda('renta_ccaa'))), campo('Edad', lista(edades, i.age, guarda('renta_edad')))),
    nada ? vacio('scales', `Sin datos de ${i.year}`, 'Importa tus nóminas: con ellas se calculan los rendimientos del trabajo, las cotizaciones y las retenciones.') : [
      h('div', { class: 'rotulo', estilo: { 'margin-top': '26px' } }, signo > 0 ? 'Te saldría a pagar' : signo < 0 ? 'Te devolverían' : 'Ni a pagar ni a devolver'), cifra(Math.round(Math.abs(o.result) * 100), { clase: color }),
      pista(`Cuota de ${oculta(eu(o.tax))} − retenciones de ${oculta(eu(o.withheld))}`, { class: 'pista mono fina', estilo: { 'margin-top': '8px' } }),
      bloque('¿Tienes que declarar?', null, h('p', { class: 'media', estilo: { padding: '10px 0 4px', 'font-size': '17px' } }, o.must_file ? 'Sí, estás obligado' : 'No estás obligado'), o.must_file ? o.why.map((t) => pista(oculta(t))) : pista(signo < 0 ? 'Pero te conviene presentarla: si no la presentas, Hacienda no te devuelve lo retenido.' : 'No superas los límites (22.000 € de un pagador, 1.600 € de intereses y ganancias…). Si la presentas, el resultado sería este.')),
      o.notes.map((t) => nota('warning', 't-aviso', t)),
      bloque('Cómo se calcula', null, o.steps.map((x) => h('div', { class: 'par' }, h('span', { class: x.level ? 'media' : '' }, x.label, x.note && h('small', null, x.note)), h('span', { class: `${x.level ? 'fuerte' : ''} ${x.level === 2 ? color : ''}` }, oculta(eu(x.value)))))),
      bloque('De dónde salen los datos', null, i.payers.map(([n, v]) => punto(`${n}: ${oculta(eu(v))} de rendimientos del trabajo`)), punto(`${i.payslips} nóminas importadas de ${i.year}`), i.interest > 0 && punto(`Intereses de cuentas: ${oculta(eu(i.interest))} brutos, ${oculta(eu(i.interest_withheld))} ya retenidos por el banco`), i.sales > 0 && punto(`${i.sales} venta(s) de inversiones: ${oculta(eu(i.gains))}`)),
      bloque('Qué revisar en el borrador', null, ['Que aparezcan todos tus pagadores y que lo cobrado y lo retenido coincida con el certificado de retenciones de cada empresa.', 'Que los intereses y las ventas de inversiones coincidan con los datos fiscales de tu banco o bróker.', 'Tu situación personal y familiar, y tu comunidad autónoma de residencia.', 'Gastos que puedes añadir: cuotas sindicales o de colegio profesional obligatorio, donativos, aportaciones a planes de pensiones.',
        i.age === 'menos35' && 'Con menos de 35 años, mira en Renta Web las deducciones autonómicas para jóvenes de tu comunidad (alquiler, emancipación, compra de vivienda…).', 'Esta app no aplica deducciones autonómicas ni familiares: Renta Web sí, y pueden bajar el resultado.'].filter(Boolean).map(punto)),
      pista('Orientativo: escalas estatal, autonómicas y del ahorro de 2026, reducción por rendimientos del trabajo vigente y límites de obligación del manual de la renta 2025. No sustituye a Renta Web ni a un asesor.', { class: 'pista fina', estilo: { 'margin-top': '16px' } }),
    ],
  ];
}

// ---------- año ----------

export const anioVista = { anio: null };
export function anio() {
  const a = anioVista.anio ?? partes(estado.mes)[0]; const y = pide('anio', { anio: a });
  const linea = (rotulo, ahora, antes, clase, bueno) => {
    const p = antes ? Math.round(((ahora - antes) / Math.abs(antes)) * 100) : 0;
    return h('div', { estilo: { 'margin-top': '16px' } }, h('div', { class: 'rotulo' }, rotulo), cifra(ahora, { clase: `menor ${clase}` }), antes !== 0 && h('div', { class: `mono pista fina ${(p > 0) === bueno ? 't-bien' : 't-mal'}`, estilo: { 'margin-top': '4px' } }, `${p >= 0 ? '+' : '−'}${Math.abs(p)}% vs ${y.prev_partial ? 'mismo periodo de ' : ''}${a - 1}`));
  };
  const celda = (v, clase) => h('td', { class: clase }, oculta(num(v))); const max = Math.max(1, y.by_category[0]?.total_cents || 1);
  const mesFicha = a === Number(estado.hoy.slice(0, 4)) ? estado.hoy.slice(0, 7) : `${a}-12`;
  return [
    nav.vuelta(`Año ${a}`, botonOculta(), navAnio(a, (x) => { anioVista.anio = x; nav.pinta(); })),
    linea('Ahorro', y.ingresos_cents - y.gastos_cents, y.prev_ingresos_cents - y.prev_gastos_cents, '', true), linea('Ingresos', y.ingresos_cents, y.prev_ingresos_cents, 't-ingreso', true), linea('Gastos', y.gastos_cents, y.prev_gastos_cents, 't-gasto', false),
    bloque('Ingresos y gastos', null, meses12(y.months, estado.mes, abreMes)),
    bloque('Mes a mes', null, h('table', null, h('thead', null, h('tr', null, ['Mes', 'Ingresos', 'Gastos', 'Saldo'].map((t) => h('th', null, t)))), h('tbody', null, y.months.map((m) => {
      const b = m.ingresos_cents - m.gastos_cents; const nada = !m.ingresos_cents && !m.gastos_cents;
      return h('tr', { class: nada ? 'apagado' : '', onclick: () => abreMes(m.month) }, h('td', null, mayus(CORTOS[partes(m.month)[1] - 1])), celda(m.ingresos_cents), celda(m.gastos_cents), celda(b, b < 0 ? 't-mal' : ''));
    }), h('tr', { class: 'fuerte' }, h('td', null, 'Total'), celda(y.ingresos_cents), celda(y.gastos_cents), celda(y.ingresos_cents - y.gastos_cents))))),
    bloque('En qué se fue el año', null, y.by_category.length ? y.by_category.map((c) => h(c.id === null ? 'div' : 'button', { type: c.id === null ? null : 'button', class: 'fila', estilo: { display: 'block' }, onclick: c.id === null ? null : () => hojaFicha(c.id, mesFicha) },
      h('span', { class: 'entre' }, h('span', { class: 'corta' }, c.name), h('span', { class: 'mono', estilo: { 'font-size': '14px' } }, oculta(num(c.total_cents)), h('span', { class: 'apagado' }, ` ${pct(c.total_cents, y.gastos_cents)}%`))), barra(c.total_cents / max, c.id === null ? 'var(--muted)' : tonoCat(c.id)))) : pista('Sin gastos este año.', aire)),
  ];
}

// ---------- gasolina ----------

const nuevoRepostaje = (g) => {
  const u = g.fills[0]?.tx; const c = u ? null : pide('sugerir', { nota: 'Gasolina', tipo: 'gasto' });
  hojaMovimiento({ gasolina: { nota: u?.note || 'Gasolina', cat: u ? u.category_id : c.categoria, cuenta: u ? u.account : c.conocido ? c.cuenta : estado.cuenta } });
};
/** El último repostaje frente a los demás: cuánto es por el precio y cuánto por el consumo. */
function ultimoRepostaje(c) {
  if (Math.abs(c.total) < 10) return nota('check', '', 'El último repostaje te ha salido como siempre.');
  const caro = c.total > 0;
  return nota(caro ? 'arrow-up' : 'arrow-down', caro ? 't-mal' : 't-bien', h('b', null, `El último te ha salido ${oculta(eur(Math.abs(c.total)))} ${caro ? 'más caro' : 'más barato'} a los 100 km que de media.`),
    !estado.privado && ` ${eurSigno(c.by_price)} por el precio y ${eurSigno(c.by_use)} por el consumo.`);
}
export function gasolina() {
  const g = pide('gasolina'); const periodo = g.last_year ? 'últimos 12 meses' : 'todo lo apuntado';
  const con = g.fills.filter((f) => f.c100 !== null).slice(0, 24).reverse(); const o = (v, f) => (v === null ? '—' : f(v)); const miles = (v) => num(Math.round(v) * 100).replace(/,00$/, '');
  return [
    nav.vuelta('Gasolina', botonOculta(), botonIcono('plus', 'Nuevo repostaje', () => nuevoRepostaje(g))),
    !g.fills.length ? vacio('gas-pump', 'Sin repostajes', 'Al apuntar un gasto de gasolina, añade el precio del litro y los km hechos desde el anterior.') : [
      h('div', { class: 'rotulo' }, `A los 100 km · ${periodo}`), g.c100 === null ? h('div', { class: 'cifra' }, '—') : cifra(g.c100),
      h('div', { class: 'datos' }, dato('Consumo', o(g.l100, (v) => `${dec1(v)} l`), '', 'a los 100 km'), dato('El litro', o(g.price, (v) => `${litro(v)} €`), '', 'precio medio'),
        dato('Al mes', o(g.month_cents, (v) => oculta(eur(v))), '', g.month_km === null ? 'con más repostajes' : `unos ${miles(g.month_km)} km`), dato('En total', oculta(eur(g.spent_cents)), '', `${miles(g.litres)} l · ${miles(g.km)} km`)),
      g.change && ultimoRepostaje(g.change),
      con.length > 1 && bloque('Euros a los 100 km en cada repostaje', null, serie(con.map((f) => `${Number(f.tx.date.slice(8))} ${CORTOS[partes(f.tx.date)[1] - 1]} ${f.tx.date.slice(2, 4)}`), con.map((f) => f.c100))),
      bloque('Repostajes', null, g.fills.slice(0, 60).map((f) => h('button', { type: 'button', class: 'fila', onclick: () => hojaMovimiento({ t: f.tx }) },
        h('span', { class: 'crece' }, h('span', { class: 'n', estilo: { display: 'block' } }, `${dia(f.tx.date)} · ${oculta(eur(f.tx.amount_cents))}`),
          h('span', { class: 'd', estilo: { display: 'block' } }, [f.tx.fuel_price > 0 && `${litro(f.tx.fuel_price)} €/l`, f.litres !== null && `${dec1(f.litres)} l`, f.tx.fuel_km > 0 && `${miles(f.tx.fuel_km)} km`].filter(Boolean).join(' · '))),
        f.odd && ic('warning', 't-aviso'), h('span', { class: 'i' }, o(f.c100, (v) => oculta(eur(v))), f.l100 !== null && h('small', null, `${dec1(f.l100)} l/100`))))),
    ],
    g.missing.length > 0 && bloque('Sin precio ni km', null, pista('Estos gastos parecen de gasolina. Si recuerdas los datos, ábrelos y complétalos para que cuenten.', aire), g.missing.slice(0, 12).map((t) => filaMovimiento(t, true))),
  ];
}

// ---------- informe ----------

export function informe() {
  const { r, netos, por_dia_semana: sem, saldo } = pide('informe', { mes: estado.mes }); const s = r.summary;
  const nombre = `informe-finanzillo-${estado.mes}`;
  const tonos = { bien: 'var(--positive)', mal: 'var(--critical)', aviso: 'var(--warning)' };
  return [
    nav.vuelta('Informe', botonOculta(), navMes(estado.mes, cambiaMes)), h('p', { class: 'media tinta2' }, mayus(mesLargo(estado.mes))),
    h('div', { class: 'datos' }, dato('Saldo del mes', oculta(eurSigno(saldo)), saldo < 0 ? 't-mal' : ''), dato('Tasa de ahorro', oculta(`${r.savings_rate}%`)), dato('Ingresos', oculta(eur(s.ingresos_cents)), 't-ingreso'), dato('Gastos', oculta(eur(s.gastos_cents)), 't-gasto')),
    h('div', { class: 'botones' }, boton('Compartir informe', () => comparte(`${nombre}.html`, pide('informe_html', { mes: estado.mes }), 'text/html'), { icono: 'export', clase: 'principal' }),
      boton('Copiar resumen', async () => { try { await navigator.clipboard.writeText(pide('informe_texto', { mes: estado.mes })); aviso('Resumen copiado'); } catch { aviso('No se ha podido copiar', { error: true }); } }, { icono: 'copy' })),
    pista('Al compartirlo sale sin cifrar. Para tenerlo en PDF, ábrelo y usa Compartir → Imprimir.', { class: 'pista fina', estilo: { 'margin-top': '10px' } }),
    bloque('Conclusiones', null, r.highlights.map((x) => h('div', { class: 'fila' }, h('span', { class: 'tira', estilo: { background: tonos[x.tone] || 'var(--ingreso)' } }), h('span', { class: 'crece' }, h('span', { class: 'n media' }, x.title), h('span', { class: 'd', estilo: { display: 'block' } }, oculta(x.desc)))))),
    bloque('Gasto medio por día', null, semana(sem)),
    bloque('Mayores gastos', null, r.top_expenses.length ? r.top_expenses.map((t) => filaMovimiento(t, true)) : pista('Sin gastos este mes.', aire)),
    bloque('Flujo por cuenta', null, r.accounts.map((a, k) => par(a.account || 'sin cuenta', oculta(eurSigno(netos[k])), `entra ${oculta(num(a.ingresos_cents + a.transfers_in_cents))} · sale ${oculta(num(a.gastos_cents + a.transfers_out_cents))}`, netos[k] < 0 ? 't-mal' : 't-bien'))),
  ];
}
