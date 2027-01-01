// Las hojas para apuntar y editar. Los importes y las fechas los valida el
// motor: aquí solo se recogen.
import {
  accion, aviso, bloque, boton, botonIcono, campo, catDe, cifra, confirma, dato, dec, dec1, dia, editable, elige, estado, eur, eurSigno, fecha, grupo, h, hoja, ic,
  lista, listaCuentas, litro, marca, mayus, mesLargo, nav, navMes, nota, num, numero, oculta, opcionesCategoria, pct, texto, tonoCat, colorPresupuesto, par, CORTOS, partes, tono,
} from './base.js';
import { serie } from './graficas.js';
import { pide } from './motor.js';
import { conRed, preciosAlDia } from './nube.js';

/** Los enteros del motor llegan con punto; el campo va con coma. */
export const decimal = (v, max) => (v ? dec(v, max) : '');
const deshacer = (que, id) => aviso(que, { accion: { texto: 'Deshacer', deshacer: true, hacer: () => { try { pide('borrar_movimiento', { id }); } catch (e) { aviso(e.message, { error: true }); } } } });
export const signo = (c, ty) => oculta((ty === 'ingreso' ? '+' : ty === 'gasto' ? '−' : '') + num(c));
export const nombreDe = (t) => t.note || t.category_name || 'Sin concepto';

/** Datos opcionales de un repostaje y lo que sale de ellos, según se escriben. */
function repostaje(f, id) {
  const sale = h('div', { 'aria-live': 'polite' }); const media = (v) => v && `media ${v}`;
  const calcula = () => {
    const r = pide('repostaje', { id, importe: f.importe, litro: f.litro, km: f.km });
    if (r.error) return sale.replaceChildren(nota('warning', 't-aviso', r.error));
    const { e, media: m } = r;
    if (e.litres === null && e.c100 === null) return sale.replaceChildren(h('p', { class: 'pista', estilo: { 'margin-top': '10px' } }, 'Llena el depósito y apunta los km hechos desde la última vez. Si te hacen descuento, pon el precio ya rebajado.'));
    sale.replaceChildren(h('div', { class: 'datos' },
      dato('A los 100 km', e.c100 === null ? '—' : eur(e.c100), '', e.c100 !== null && media(m.c100 && eur(m.c100))),
      dato('Consumo a los 100', e.l100 === null ? '—' : `${dec1(e.l100)} l`, '', e.l100 !== null && media(m.l100 && `${dec1(m.l100)} l`)),
      dato('Has echado', e.litres === null ? '—' : `${dec1(e.litres)} l`)),
    e.odd ? nota('warning', 't-aviso', 'Ese consumo no cuadra con un coche: revisa el precio y los km, o si llenaste el depósito.') : '');
  };
  const campos = h('div', null, h('div', { class: 'dos' },
    campo('Precio del litro', numero(f.litro, { placeholder: '1,459', oninput: (e) => { f.litro = e.target.value; calcula(); } }), 'gas-pump'),
    campo('Km hechos', numero(f.km, { placeholder: '520', oninput: (e) => { f.km = e.target.value; calcula(); } }), 'road-horizon')), sale);
  const caja = marca('Es un repostaje: calcular cuánto gasta el coche', f.repostaje, (v) => { f.tocado = true; pon(v); });
  const pon = (v) => { f.repostaje = v; campos.hidden = !v; caja.querySelector('input').checked = v; if (v) calcula(); };
  pon(f.repostaje);
  return { nodo: h('div', null, caja, campos), calcula, sugiere: (v) => { if (!f.tocado && !f.litro && !f.km && v !== f.repostaje) pon(v); } };
}

/** Un movimiento en una lista. */
export function filaMovimiento(t, conFecha) {
  const sub = [conFecha && dia(t.date), t.note && t.category_name, t.account, ...t.tags.split(',').filter(Boolean).slice(0, 3).map((x) => `#${x}`)].filter(Boolean).join(' · ');
  return h('button', { type: 'button', class: 'fila', onclick: () => hojaMovimiento({ t }) },
    h('span', { class: 'tira', estilo: { background: tonoCat(t.category_id) } }),
    h('span', { class: 'crece' }, h('span', { class: 'n corta', estilo: { display: 'block' } }, nombreDe(t)), h('span', { class: 'd corta', estilo: { display: 'block' } }, sub)),
    t.source === 'recurrente' && ic('repeat', 'apagado'), t.source === 'intereses' && ic('percent', 't-bien'),
    h('span', { class: `i ${t.ty === 'ingreso' ? 't-ingreso' : ''}` }, signo(t.amount_cents, t.ty)));
}
export function filaTraspaso(t) {
  return h('button', { type: 'button', class: 'fila', onclick: () => hojaMovimiento({ traspaso: t }) },
    ic('arrows-left-right', 'apagado'),
    h('span', { class: 'crece' }, h('span', { class: 'n corta', estilo: { display: 'block' } }, t.note || 'Transferencia'), h('span', { class: 'd corta', estilo: { display: 'block' } }, `${t.from_account} → ${t.to_account}`)),
    h('span', { class: 'i apagado' }, oculta(num(t.amount_cents))));
}

/** Caja grande del importe, con las cuentas a mano (el teclado del iPhone no las tiene). */
function cajaImporte(f, tipo) {
  const color = { gasto: 'var(--gasto)', ingreso: 'var(--ingreso)', traspaso: 'var(--ink)' };
  const s1 = h('span'); const pista = h('span', { class: 'pista mono fina crece' });
  const entrada = h('input', { type: 'text', inputmode: 'decimal', value: f.importe, placeholder: '0,00', 'aria-label': 'Importe en euros', autocomplete: 'off', enterkeyhint: 'done', oninput: () => { f.importe = entrada.value; calcula(); } });
  const caja = h('div', { class: 'importe' }, s1, entrada, h('span', { class: 'euro' }, '€'));
  const calcula = () => {
    const cuenta = /[-+*/x×÷]/i.test(f.importe.slice(1));
    const v = cuenta ? pide('importe', { t: f.importe.replace(/÷/g, '/') }) : null;
    pista.textContent = cuenta ? (v === null ? 'cuenta sin terminar' : `= ${eur(v)}`) : 'Admite cuentas';
  };
  const mete = (c) => { const i = entrada.selectionStart ?? entrada.value.length; entrada.setRangeText(c, i, entrada.selectionEnd ?? i, 'end'); f.importe = entrada.value; entrada.focus(); calcula(); };
  const teclas = [['+', 'más'], ['−', 'menos'], ['×', 'por'], ['÷', 'entre']].map(([c, n]) => h('button', { type: 'button', 'aria-label': n, onpointerdown: (e) => e.preventDefault(), onclick: () => mete(c === '−' ? '-' : c === '÷' ? '/' : c) }, c));
  const pinta = (t) => { caja.style.color = color[t]; s1.textContent = t === 'gasto' ? '−' : t === 'ingreso' ? '+' : ''; };
  pinta(tipo);
  calcula();
  return { nodo: [caja, h('div', { class: 'cuentas-importe' }, pista, teclas)], pinta, entrada };
}

/** Píldoras de categoría. */
function categorias(tipo, valor, alCambiar) {
  const caja = h('div', { class: 'pildoras', role: 'group', 'aria-label': 'Categoría' });
  const pinta = (v) => caja.replaceChildren(...opcionesCategoria(tipo, v).map(([id, n]) => h('button', { type: 'button', class: 'pildora', 'aria-pressed': String(id === v), onclick: () => { pinta(id); alCambiar(id); } }, h('i', { class: 'cuadro', estilo: { background: tonoCat(id) } }), n)));
  pinta(valor);
  return { nodo: caja, pinta };
}
/** Una categoría guardada; «Otros» es la de reserva y va sin categoría. */
const catInicial = (id, tipo) => (opcionesCategoria(tipo, id).some(([k]) => k === id) ? id : null);

export function hojaMovimiento({ t, traspaso, tipo = 'gasto', despues, gasolina } = {}) {
  const nuevo = !t && !traspaso;
  const x = t || traspaso || {};
  const f = {
    tipo: traspaso ? 'traspaso' : t?.ty || tipo, importe: editable(x.amount_cents), nota: x.note || '', cat: t ? catInicial(t.category_id, t.ty) : null, adivinada: true,
    cuenta: t ? t.account : estado.cuenta, fecha: x.date || estado.hoy, tags: t?.tags || '', rapido: false,
    litro: t?.fuel_price ? litro(t.fuel_price) : '', km: t?.fuel_km ? String(t.fuel_km) : '', repostaje: !!gasolina || !!t && (t.fuel_price > 0 || t.fuel_km > 0 || (t.ty === 'gasto' && pide('sugerir', { nota: t.note, tipo: 'gasto' }).gasolina)), tocado: !!gasolina,
    de: traspaso?.from_account || estado.cuenta, a: traspaso?.to_account || '',
  };
  const titulo = () => (f.tipo === 'traspaso' ? (nuevo ? 'Nueva transferencia' : 'Transferencia') : nuevo ? 'Nuevo movimiento' : 'Movimiento');
  const caja = cajaImporte(f, f.tipo);
  const zona = h('div'); let fuel = null;
  caja.entrada.addEventListener('input', () => { if (f.repostaje) fuel?.calcula(); });
  if (gasolina) Object.assign(f, gasolina);
  const nomina = t && pide('movimiento', { id: t.id }).nomina;

  const pinta = () => {
    const traspasar = f.tipo === 'traspaso'; fuel = null;
    let cat; const sugerencias = h('div', { class: 'pildoras', estilo: { 'margin-top': '8px' } });
    let cuentas = h('div');
    const ponCuentas = () => { const n = h('div', null, campo('Cuenta', listaCuentas(f.cuenta, (v) => { f.cuenta = v; }), 'bank')); cuentas.replaceWith(n); cuentas = n; };
    const aplica = (g) => {
      if (f.cat === null || f.adivinada) { f.cat = g.categoria === null ? null : catInicial(g.categoria, f.tipo); f.adivinada = true; cat.pinta(f.cat); }
      if (g.cuenta && g.cuenta !== f.cuenta) { f.cuenta = g.cuenta; ponCuentas(); }
    };
    const sugiere = (escribe) => {
      if (!f.nota.trim()) { if (escribe) fuel?.sugiere(false); return sugerencias.replaceChildren(); }
      const g = pide('sugerir', { nota: f.nota, tipo: f.tipo });
      if (escribe) fuel?.sugiere(g.gasolina);
      if (escribe && nuevo && g.conocido) aplica(g);
      const igual = g.notas.length === 1 && g.notas[0].toLowerCase() === f.nota.trim().toLowerCase();
      sugerencias.replaceChildren(...(igual ? [] : g.notas).map((n) => h('button', { type: 'button', class: 'pildora', onclick: () => {
        f.nota = n; concepto.value = n; sugerencias.replaceChildren();
        const g2 = pide('sugerir', { nota: n, tipo: f.tipo });
        if (g2.conocido) { f.adivinada = true; aplica(g2); }
        fuel?.sugiere(g2.gasolina);
      } }, n)));
    };
    const concepto = texto(f.nota, { placeholder: traspasar ? 'Ahorro mensual…' : 'Supermercado, nómina…', enterkeyhint: 'done', oninput: () => { f.nota = concepto.value; if (!traspasar) sugiere(true); } });
    const hijos = [campo(traspasar ? 'Nota (opcional)' : 'Concepto', concepto, 'text-align-left')];
    if (traspasar) {
      hijos.push(h('div', { class: 'dos' }, campo('De la cuenta', listaCuentas(f.de, (v) => { f.de = v; }, false)), campo('A la cuenta', listaCuentas(f.a, (v) => { f.a = v; }))),
        campo('Fecha', fecha(f.fecha, { onchange: (e) => { f.fecha = e.target.value; } }), 'calendar-blank'));
    } else {
      cat = categorias(f.tipo, f.cat, (v) => { f.cat = v; f.adivinada = false; });
      if (f.tipo === 'gasto') fuel = repostaje(f, t?.id);
      hijos.push(sugerencias, fuel?.nodo, h('div', { class: 'campo' }, h('span', { class: 'rotulo' }, ic('tag-simple'), 'Categoría'), cat.nodo),
        h('div', { class: 'dos' }, cuentas, campo('Fecha', fecha(f.fecha, { onchange: (e) => { f.fecha = e.target.value; } }), 'calendar-blank')),
        campo('Etiquetas (separadas por comas)', texto(f.tags, { placeholder: 'vacaciones, reembolsable', autocapitalize: 'none', oninput: (e) => { f.tags = e.target.value; } }), 'hash'));
      if (nuevo) hijos.push(marca('Guardar también como gasto rápido', f.rapido, (v) => { f.rapido = v; }));
    }
    zona.replaceChildren(...hijos.filter(Boolean));
    if (!traspasar) ponCuentas();
  };

  const cambiaTipo = (v) => { if (v !== f.tipo && v !== 'traspaso' && f.tipo !== 'traspaso') f.cat = null; f.tipo = v; caja.pinta(v); hj.titular.textContent = titulo(); pinta(); };
  const tipos = [['gasto', 'Gasto'], ['ingreso', 'Ingreso'], ...(nuevo ? [['traspaso', 'Transferencia']] : [])];
  const hj = hoja(titulo(), (cerrar) => [
    !traspaso && grupo(tipos, f.tipo, cambiaTipo, 'Tipo'), caja.nodo, zona,
    !nuevo && h('div', { class: 'botones' },
      nomina && boton('Ver nómina', () => { cerrar(); nav.nomina(nomina); }, { icono: 'money', clase: 'bajo' }),
      t && boton('Repetir hoy', () => { cerrar(); const r = pide('repetir_movimiento', { id: t.id }); deshacer(`Repetido hoy: ${nombreDe(t)}`, r.id); }, { icono: 'copy', clase: 'bajo' }),
      boton('Borrar', () => { cerrar(); borraMovimiento(t, traspaso); }, { icono: 'trash', clase: 'bajo peligro' })),
  ], {
    alta: nuevo,
    guardar: () => {
      if (f.tipo === 'traspaso') {
        pide('guardar_transferencia', { id: traspaso?.id, importe: f.importe, t: { from_account: f.de, to_account: f.a, note: f.nota, date: f.fecha } });
        aviso('Transferencia guardada');
      } else {
        const r = pide('guardar_movimiento', { id: t?.id, importe: f.importe, rapido: f.rapido, litro: f.tipo === 'gasto' && f.repostaje ? f.litro : '', km: f.tipo === 'gasto' && f.repostaje ? f.km : '', m: { ty: f.tipo, category_id: f.cat, note: f.nota, account: f.cuenta, date: f.fecha, tags: f.tags } });
        if (nuevo) deshacer(`Apuntado: ${f.nota || 'movimiento'}`, r.id); else aviso('Movimiento actualizado');
      }
      despues?.();
    },
  });
  pinta();
  if (nuevo) caja.entrada.focus();
  return hj;
}

function borraMovimiento(t, traspaso) {
  if (traspaso) {
    confirma('¿Borrar la transferencia?', `${traspaso.from_account} → ${traspaso.to_account}, ${oculta(eur(traspaso.amount_cents))}, ${dia(traspaso.date)}.`, 'Borrar', () => pide('borrar_transferencia', { id: traspaso.id }));
  } else {
    confirma('¿Borrar este movimiento?', `${nombreDe(t)}, ${signo(t.amount_cents, t.ty)} €, ${dia(t.date)}.`, 'Borrar', () => pide('borrar_movimiento', { id: t.id }));
  }
}

// ---------- gastos rápidos ----------

export function usaRapido(t) {
  try {
    const r = pide('usar_rapido', { id: t.id });
    deshacer(`Apuntado: ${t.name} −${oculta(eur(t.amount_cents))}`, r.id);
  } catch (e) { aviso(e.message, { error: true }); }
}
export function hojaRapidos(rapidos) {
  const f = { nombre: '', importe: '', categoria: null, cuenta: estado.cuenta };
  hoja('Gastos rápidos', (cerrar) => [
    h('p', { class: 'pista' }, 'Aparecen en el mes y se apuntan hoy con un toque.'),
    rapidos.map((t) => h('div', { class: 'fila' }, h('span', { class: 'crece corta' }, t.name), h('span', { class: 'i' }, oculta(num(t.amount_cents))),
      botonIcono('trash', `Quitar ${t.name}`, () => { pide('borrar_rapido', { id: t.id }); cerrar(); aviso('Gasto rápido quitado'); }))),
    h('div', { class: 'uno-tres', estilo: { 'grid-template-columns': '1fr 110px' } }, campo('Nombre', texto('', { placeholder: 'Café', oninput: (e) => { f.nombre = e.target.value; } })), campo('Importe', numero('', { oninput: (e) => { f.importe = e.target.value; } }))),
    campo('Categoría', lista(opcionesCategoria('gasto'), null, (v) => { f.categoria = v; })),
    campo('Cuenta', listaCuentas(f.cuenta, (v) => { f.cuenta = v; }, false)),
  ], { guardar: () => { pide('guardar_rapido', f); }, texto: 'Crear' });
}

// ---------- cuentas ----------

export function hojaCuenta(a) {
  const nueva = !a;
  const info = a ? pide('cuenta', { nombre: a.name }) : { tramos: [] };
  const f = {
    nombre: a?.name || '', inicial: a?.stored ? editable(a.opening_cents) || '0' : '', fecha: a?.stored && !a.opening_date.startsWith('1970') ? a.opening_date : info.primer_movimiento || estado.hoy,
    tae: a?.apy ? dec(a.apy, 3) : '', tae_desde: estado.hoy, retiene: a ? a.withholding > 0 || !a.apy : true,
  };
  const zona = h('div'); const desde = h('div');
  const cambiada = () => !nueva && Math.abs((Number(f.tae.replace('%', '').replace(',', '.')) || 0) - a.apy) > 1e-9;
  const pinta = () => {
    const v = pide('cuenta_aviso', { nombre: f.nombre, fecha: f.fecha, tae: f.tae, saldo: a?.current_cents || 0, retiene: f.retiene });
    const hijos = [];
    if (v.fuera) hijos.push(nota('warning', 't-aviso', `${v.fuera === 1 ? '1 movimiento anterior a esa fecha no cuenta' : `${v.fuera} movimientos anteriores a esa fecha no cuentan`} en el saldo: el saldo inicial ya debe incluirlos.`));
    if (v.tae > 0) {
      hijos.push(marca('El banco descuenta el 19 % de IRPF (lo normal en España)', f.retiene, (x) => { f.retiene = x; pinta(); }));
      let t = `${dec(v.tae, 3)} % TAE = ${dec(v.tin, 2)} % TIN.`;
      if (v.bruto > 0) t += ` Con tu saldo, cada día: ${v.bruto.toFixed(3).replace('.', ',')} € brutos, ${v.neto.toFixed(3).replace('.', ',')} € abonados.`;
      hijos.push(h('p', { class: 'pista mono fina' }, oculta(t)));
    }
    hijos.push(h('p', { class: 'pista fina', estilo: { 'margin-top': '10px' } }, 'El interés se calcula a diario y el último día del mes se apunta en «Intereses» lo que te abonan.'));
    zona.replaceChildren(...hijos);
    desde.replaceChildren(...(cambiada() ? [campo(a.apy > 0 ? 'La nueva TAE rige desde' : 'Da intereses desde', fecha(f.tae_desde, { onchange: (e) => { f.tae_desde = e.target.value; } }))] : []));
  };
  hoja(nueva ? 'Nueva cuenta' : a.name, (cerrar, c) => {
    const haz = (hacer) => { try { const r = hacer(); cerrar(); return r; } catch (e) { c.fallo(e); return undefined; } };
    let real = ''; let nombre = a?.name;
    return [
      nueva ? campo('Nombre', texto('', { placeholder: 'Banco, tarjeta, efectivo…', oninput: (e) => { f.nombre = e.target.value; } })) : [h('div', { class: 'rotulo' }, 'Saldo de hoy'), cifra(a.current_cents, { clase: 'menor' })],
      h('div', { class: 'dos' }, campo('Saldo inicial', numero(f.inicial, { oninput: (e) => { f.inicial = e.target.value; } })), campo('A fecha de', fecha(f.fecha, { onchange: (e) => { f.fecha = e.target.value; pinta(); } }))),
      h('div', { class: 'dos' }, campo('TAE % (remunerada)', numero(f.tae, { placeholder: '0', oninput: (e) => { f.tae = e.target.value; pinta(); } })), desde),
      zona,
      info.tramos.map(([d, r]) => h('div', { class: 'par' }, h('span', null, `${dec(r, 3)} % TAE desde el ${dia(d)}`), accion('Quitar', () => haz(() => { pide('quitar_tramo', { nombre: a.name, desde: d }); aviso('Tramo de TAE quitado'); })))),
      !nueva && a.apy > 0 && h('div', { class: 'botones' }, boton('Recalcular lo ya apuntado', () => haz(() => { const [antes, ahora] = pide('recalcular_intereses', { nombre: a.name }); aviso(`Intereses recalculados: ${oculta(eur(antes))} → ${oculta(eur(ahora))}`); }), { icono: 'arrow-clockwise', clase: 'bajo' })),
      !nueva && bloque('Cuadrar con el banco', null, h('div', { class: 'fila-flex' }, h('div', { class: 'crece' }, campo('Saldo real hoy', numero('', { oninput: (e) => { real = e.target.value; } }))),
        boton('Cuadrar', () => haz(() => { const r = pide('cuadrar_cuenta', { nombre: a.name, real }); aviso(r.ajuste === 0 ? 'Ya cuadraba' : `Ajuste apuntado: ${oculta(eurSigno(r.ajuste))}`); }), { icono: 'scales', estilo: null, clase: 'alineado' }))),
      !nueva && bloque('Renombrar', null, h('div', { class: 'fila-flex' }, h('div', { class: 'crece' }, campo('Cambia todo el histórico', texto(a.name, { oninput: (e) => { nombre = e.target.value; } }))),
        boton('Renombrar', () => haz(() => { pide('renombrar_cuenta', { nombre: a.name, nuevo: nombre }); aviso('Cuenta renombrada'); }), { clase: 'alineado' }))),
      a?.stored && h('div', { class: 'botones' }, boton('Quitar saldo inicial', () => { cerrar(); confirma(`¿Quitar el saldo inicial de «${a.name}»?`, 'La cuenta seguirá apareciendo si tiene movimientos, con el saldo calculado desde cero.', 'Quitar', () => pide('borrar_cuenta', { nombre: a.name })); }, { icono: 'trash', clase: 'bajo peligro' })),
    ];
  }, { guardar: () => { pide('guardar_cuenta', { ...f, nueva }); aviso('Cuenta guardada'); } });
  pinta();
}

// ---------- categorías ----------

export function hojaCategoria(c, tipo = 'gasto') {
  const f = { id: c?.id, nombre: c?.name || '', tipo: c?.ty || tipo, icono: c?.icon || '📦', color: c?.color || estado.colores[0].id, presupuesto: editable(c?.budget_cents), fijo: c?.fixed || false };
  const propia = c && ['otros', 'otros ingresos'].includes(c.name.toLowerCase());
  const deGasto = h('div');
  const pinta = () => deGasto.replaceChildren(...(f.tipo !== 'gasto' ? [] : [
    campo('Presupuesto mensual (vacío = sin presupuesto)', numero(f.presupuesto, { oninput: (e) => { f.presupuesto = e.target.value; } })),
    marca('Gasto fijo (alquiler, suscripciones…)', f.fijo, (v) => { f.fijo = v; })]));
  const muestras = h('div', { class: 'muestras' });
  const colorea = () => muestras.replaceChildren(...estado.colores.map((x, i) => h('button', { type: 'button', 'aria-label': `Color ${i + 1}`, 'aria-pressed': String(x.id.toLowerCase() === f.color.toLowerCase()), estilo: { background: tono(x.tono) }, onclick: () => { f.color = x.id; colorea(); } })));
  colorea();
  pinta();
  hoja(c ? 'Editar categoría' : 'Nueva categoría', (cerrar) => [
    !c && grupo([['gasto', 'Gasto'], ['ingreso', 'Ingreso']], f.tipo, (v) => { f.tipo = v; pinta(); }, 'Tipo'),
    h('div', { class: 'uno-tres' }, campo('Emoji', texto(f.icono, { oninput: (e) => { f.icono = e.target.value; } })), campo('Nombre', texto(f.nombre, { oninput: (e) => { f.nombre = e.target.value; } }))),
    h('div', { class: 'campo' }, h('span', { class: 'rotulo' }, 'Color'), muestras), deGasto,
    c && !propia && h('div', { class: 'botones' }, boton('Borrar', () => { cerrar(); confirma(`¿Borrar «${c.name}»?`, 'Si se usa en movimientos, recurrentes o gastos rápidos se archiva (no se pierde nada); si no, se borra.', 'Borrar', () => { const r = pide('borrar_categoria', { id: c.id }); aviso(r.archivada ? 'Categoría archivada' : 'Categoría borrada'); }); }, { icono: 'trash', clase: 'bajo peligro' })),
  ], { guardar: () => { pide('guardar_categoria', f); aviso('Categoría guardada'); } });
}

export function hojaFicha(id, mes) {
  hoja(catDe(id)?.name || 'Categoría', (cerrar, c) => {
    const d = pide('categoria', { id, mes });
    const v = d.serie.map((m) => m.gastos_cents); const este = v.at(-1) || 0;
    return [
      h('div', { class: 'fila-flex' }, h('span', { class: 'crece media' }, mayus(mesLargo(mes))), navMes(mes, (m) => { mes = m; c.repinta(); })),
      h('div', { class: 'datos' }, dato('Este mes', oculta(eur(este))), dato(d.c.ty === 'ingreso' ? 'De los ingresos' : 'Del gasto del mes', `${pct(este, d.base)}%`), dato('Media 12 meses', oculta(eur(Math.trunc(v.reduce((a, b) => a + b, 0) / 12)))),
        d.presupuesto > 0 && (() => { const p = pct(este, d.presupuesto); const n = dato('Presupuesto', `${p}%`, '', `de ${oculta(eur(d.presupuesto))}`); n.children[1].style.color = colorPresupuesto(p, 'var(--ink)'); return n; })()),
      bloque('Últimos 12 meses', null, serie(d.serie.map((m) => CORTOS[partes(m.month)[1] - 1]), v, tonoCat(id))),
      bloque('Movimientos del mes', null, d.movimientos.length ? d.movimientos.map((t) => { const n = filaMovimiento(t, true); n.addEventListener('click', cerrar); return n; }) : h('p', { class: 'pista', estilo: { padding: '12px 0' } }, 'Sin movimientos este mes.')),
      h('div', { class: 'botones' }, boton('Ver en Movimientos', () => { cerrar(); nav.movimientos({ mes, categoria: id }); }, { icono: 'list-bullets', clase: 'bajo' }), boton('Editar categoría', () => { cerrar(); hojaCategoria(d.c); }, { icono: 'pencil-simple', clase: 'bajo' })),
    ];
  }, { alta: true });
}

// ---------- recurrentes ----------

export function hojaRecurrente(r = {}, sugerida) {
  const f = {
    clase: r.kind === 'traspaso' ? 'traspaso' : r.kind === 'aportacion' ? 'aportacion' : r.ty || 'gasto', importe: editable(r.amount_cents), nota: r.note || '', cat: r.category_id ?? null,
    cuenta: r.account || estado.cuenta, de: r.from_account ?? estado.cuenta, a: r.to_account || '', inv: r.investment_id ?? null, dia: String(r.day_of_month || 1), activo: r.active ?? true,
  };
  const id = sugerida ? undefined : r.id;
  const regla = () => ({ kind: ['gasto', 'ingreso'].includes(f.clase) ? 'movimiento' : f.clase, ty: f.clase === 'ingreso' ? 'ingreso' : 'gasto', category_id: f.cat, note: f.nota, account: f.cuenta, day_of_month: Number.parseInt(f.dia, 10) || 0, active: f.activo, from_account: f.de, to_account: f.a, investment_id: f.inv });
  const datos = () => ({ id, importe: f.importe, r: regla() });
  const zona = h('div'); const aviso2 = h('p', { class: 'pista', estilo: { 'margin-top': '14px' } });
  const pista = () => { aviso2.textContent = pide('recurrente_pista', datos()) || ''; };
  const pon = (k) => (v) => { f[k] = v; pista(); };
  const pinta = () => {
    if (f.clase === 'traspaso') zona.replaceChildren(h('div', { class: 'dos' }, campo('De la cuenta', listaCuentas(f.de, pon('de'), false)), campo('A la cuenta', listaCuentas(f.a, pon('a'), false))));
    else if (f.clase === 'aportacion') {
      const inv = pide('inversiones').items.map((i) => [i.id, i.name]);
      zona.replaceChildren(campo('Inversión', lista([[null, 'Elige una inversión…'], ...inv], f.inv, pon('inv'))), campo('Cuenta que paga (opcional)', listaCuentas(f.de, pon('de'), false)), h('p', { class: 'pista fina', estilo: { 'margin-top': '6px' } }, 'Con cuenta, se apunta el gasto en «Inversiones».'));
    } else {
      f.cat = catInicial(f.cat, f.clase);
      zona.replaceChildren(campo('Categoría', lista(opcionesCategoria(f.clase, f.cat), f.cat, pon('cat'))), campo('Cuenta', listaCuentas(f.cuenta, pon('cuenta'), false)));
    }
    pista();
  };
  hoja(id ? 'Editar recurrente' : 'Nuevo recurrente', (cerrar) => [
    grupo([['gasto', 'Gasto'], ['ingreso', 'Ingreso'], ['traspaso', 'Traspaso'], ['aportacion', 'Aportar']], f.clase, (v) => { f.clase = v; pinta(); }, 'Tipo'),
    h('div', { class: 'dos' }, campo('Importe', numero(f.importe, { oninput: (e) => pon('importe')(e.target.value) })), campo('Día (31 = último)', h('input', { type: 'text', inputmode: 'numeric', class: 'mono', value: f.dia, oninput: (e) => pon('dia')(e.target.value) }))),
    campo('Concepto', texto(f.nota, { placeholder: 'Alquiler, Spotify, nómina…', oninput: (e) => { f.nota = e.target.value; } })), zona,
    id && marca('Activo', f.activo, pon('activo')), aviso2,
    id && h('div', { class: 'botones' }, boton('Borrar', () => { cerrar(); confirma('¿Borrar este recurrente?', 'Los movimientos que ya creó se conservan.', 'Borrar', () => pide('borrar_recurrente', { id })); }, { icono: 'trash', clase: 'bajo peligro' })),
  ], { guardar: () => { pide('guardar_recurrente', datos()); aviso('Recurrente guardado'); } });
  pinta();
}

// ---------- objetivos ----------

export function hojaObjetivo(g) {
  const f = { id: g?.id, nombre: g?.name || '', icono: g?.icon || '🎯', meta: editable(g?.target_cents), fecha: g?.deadline || '' };
  hoja(g ? 'Editar objetivo' : 'Nuevo objetivo', (cerrar) => [
    h('div', { class: 'uno-tres' }, campo('Emoji', texto(f.icono, { oninput: (e) => { f.icono = e.target.value; } })), campo('Nombre', texto(f.nombre, { placeholder: 'Viaje a Japón, colchón…', oninput: (e) => { f.nombre = e.target.value; } }))),
    h('div', { class: 'dos' }, campo('Meta (€)', numero(f.meta, { oninput: (e) => { f.meta = e.target.value; } })), campo('Fecha límite (opcional)', fecha(f.fecha, { onchange: (e) => { f.fecha = e.target.value; } }))),
    g && h('div', { class: 'botones' }, boton('Borrar', () => { cerrar(); confirma(`¿Borrar el objetivo «${g.name}»?`, 'Se borra el objetivo y lo ahorrado en él (no afecta a tus cuentas).', 'Borrar', () => pide('borrar_objetivo', { id: g.id })); }, { icono: 'trash', clase: 'bajo peligro' })),
  ], { guardar: () => { pide('guardar_objetivo', f); aviso('Objetivo guardado'); } });
}
export function hojaAportar(g, retirar) {
  let importe = '';
  const entrada = numero('', { oninput: (e) => { importe = e.target.value; } });
  hoja(`${retirar ? 'Retirar de' : 'Aportar a'} ${g.name}`, () => campo('Importe (€)', entrada), { guardar: () => { pide('aportar_objetivo', { id: g.id, importe, retirar }); }, texto: retirar ? 'Retirar' : 'Aportar' });
  entrada.focus();
}

// ---------- inversiones ----------

export function hojaInversion(i) {
  const f = { id: i?.id, nombre: i?.name || '', proveedor: i?.provider || 'yahoo', simbolo: i?.symbol || '', unidades: decimal(i?.units, 9), coste: editable(i?.cost_cents), precio: decimal(i?.manual_price, 6), plan: '', plan_dia: '1', plan_cuenta: estado.cuenta };
  const zona = h('div'); let propuesto = '';
  const nombre = texto(f.nombre, { placeholder: 'iShares MSCI ACWI', oninput: (e) => { f.nombre = e.target.value; } });
  const pinta = () => {
    if (f.proveedor === 'manual') return zona.replaceChildren(campo('Precio por unidad (€)', numero(f.precio, { oninput: (e) => { f.precio = e.target.value; } })));
    const res = h('div'); let q = '';
    const simbolo = texto(f.simbolo, { placeholder: 'IUSQ.DE, bitcoin…', autocapitalize: 'none', oninput: (e) => { f.simbolo = e.target.value; } });
    const busca = async () => {
      if (q.trim().length < 2) return;
      res.replaceChildren(h('p', { class: 'pista' }, 'Buscando…'));
      try {
        const r = await conRed('buscar_simbolo', { proveedor: f.proveedor, q });
        res.replaceChildren(...(r.encontrados.length ? r.encontrados.map((x) => h('button', { type: 'button', class: 'fila', onclick: () => { f.simbolo = x.symbol; simbolo.value = x.symbol; if (!f.nombre.trim() || f.nombre === propuesto) { f.nombre = x.name; propuesto = x.name; nombre.value = x.name; } res.replaceChildren(); } }, h('span', { class: 'crece' }, h('span', { class: 'n corta', estilo: { display: 'block' } }, x.name), h('span', { class: 'd' }, `${x.symbol} · ${x.exchange}`)))) : [h('p', { class: 'pista' }, 'Sin resultados.')]));
      } catch (e) { res.replaceChildren(h('p', { class: 't-mal' }, e.message)); }
    };
    return zona.replaceChildren(h('div', { class: 'fila-flex' }, h('div', { class: 'crece' }, campo(f.proveedor === 'yahoo' ? 'Buscar por nombre, ticker o ISIN' : 'Buscar por nombre', h('input', { type: 'search', placeholder: f.proveedor === 'yahoo' ? 'ishares acwi, IE00…' : 'bitcoin…', autocomplete: 'off', oninput: (e) => { q = e.target.value; }, onkeydown: (e) => { if (e.key === 'Enter') { e.preventDefault(); busca(); } } }))), boton('Buscar', busca, { clase: 'alineado' })), res, campo('Símbolo', simbolo));
  };
  pinta();
  // Lo que se aporta cada mes: crea también su recurrente.
  const planZona = h('div'); const planPista = h('p', { class: 'pista fina', estilo: { 'margin-top': '8px' } });
  const cuando = () => { const t = pide('plan_pista', { dia: f.plan_dia }); planPista.textContent = t ? `${t} Si aún no tienes ninguna, deja las unidades vacías. En los fondos, las participaciones se calculan solas cuando se publica su valor, unos días después.` : ''; };
  const pintaPlan = () => {
    if (!f.plan.trim()) planZona.replaceChildren();
    else if (!planZona.firstChild) { planZona.replaceChildren(campo('Cuenta que paga (opcional)', listaCuentas(f.plan_cuenta, (v) => { f.plan_cuenta = v; }, false)), planPista); cuando(); }
  };
  hoja(i ? 'Editar inversión' : 'Nueva inversión', (cerrar) => [
    grupo([['yahoo', 'Bolsa'], ['coingecko', 'Cripto'], ['manual', 'Manual']], f.proveedor, (v) => { f.proveedor = v; pinta(); }, 'Fuente del precio'), zona, campo('Nombre', nombre),
    h('div', { class: 'dos' }, campo(i ? 'Unidades' : 'Unidades que tienes', numero(f.unidades, { placeholder: '0', oninput: (e) => { f.unidades = e.target.value; } })), campo('Coste total (€)', numero(f.coste, { oninput: (e) => { f.coste = e.target.value; } }))),
    !i && h('div', { class: 'dos' }, campo('Aportas al mes (€)', numero('', { oninput: (e) => { f.plan = e.target.value; pintaPlan(); } })), campo('Día', h('input', { type: 'text', inputmode: 'numeric', class: 'mono', value: f.plan_dia, oninput: (e) => { f.plan_dia = e.target.value; cuando(); } }))), !i && planZona,
    i && h('p', { class: 'pista fina', estilo: { 'margin-top': '12px' } }, 'Si ya hay compras o ventas, cambiar unidades o coste apunta un ajuste con la diferencia: el historial se conserva.'),
    i && h('div', { class: 'botones' }, boton('Borrar', () => { cerrar(); confirma(`¿Borrar «${i.name}»?`, i.ventas ? 'Se borran la posición y su historial. Tiene ventas: su ganancia o pérdida dejará de contar en Renta. Si la has vendido entera no hace falta borrarla, queda en «Cerradas».' : 'Se borran la posición y su historial de operaciones. Si la has vendido, apunta mejor la venta en «Compras y ventas»: así cuenta en Renta.', 'Borrar', () => pide('borrar_inversion', { id: i.id })); }, { icono: 'trash', clase: 'bajo peligro' })),
  ], { guardar: () => { pide('guardar_inversion', f); aviso(!i && f.plan.trim() ? 'Guardada, con su aportación en Recurrentes' : 'Inversión guardada'); preciosAlDia(true); } });
}

const precio4 = (p) => p.toFixed(4).replace('.', ',');
export function hojaOperaciones(i) {
  const f = { tipo: 'compra', unidades: '', importe: '', fecha: estado.hoy };
  const b = { unidades: '', valor: '' };
  hoja(i.name, (cerrar, c) => {
    const r = pide('operaciones', { id: i.id });
    const haz = (hacer) => { try { hacer(); c.repinta(); } catch (e) { c.fallo(e); } };
    const linea = (o) => {
      const enCurso = o.auto && o.ty === 'ajuste' && o.units === 0;
      const uds = o.units === 0 ? '' : o.auto ? `≈ ${dec(o.units, 4)} ud` : `${o.ty === 'ajuste' && o.units > 0 ? '+' : ''}${dec(o.units, 6)} ud`;
      const eu = enCurso ? eur(o.amount_cents) : o.ty === 'ajuste' ? (o.amount_cents ? `invertido ${eurSigno(o.amount_cents)}` : '') : eur(o.amount_cents);
      return h('div', { class: 'fila' }, h('span', { class: 'crece' }, h('span', { class: `n ${o.ty === 'venta' ? 't-bien' : o.ty === 'ajuste' ? 'apagado' : ''}` }, enCurso ? 'Aportación en curso' : mayus(o.ty)), h('span', { class: 'd', estilo: { display: 'block' } }, `${dia(o.date)}${o.auto && !enCurso ? ' · estimada' : ''}`)),
        h('span', { class: 'i' }, uds, h('small', null, oculta(eu))), botonIcono('trash', 'Borrar operación', () => confirma('¿Borrar esta operación?', `${mayus(o.ty)} del ${dia(o.date)}. La posición se recalcula.`, 'Borrar', () => { pide('borrar_operacion', { id: o.id }); c.repinta(); })));
    };
    const unidades = numero(f.unidades, { placeholder: '0', oninput: (e) => { f.unidades = e.target.value; } });
    return [
      h('div', { class: 'datos', estilo: { 'margin-top': 0 } }, dato('Posición', `${dec(r.units, 6)} ud`), dato('Invertido', oculta(eur(r.cost_cents))), dato('Ganancia de ventas', oculta(eurSigno(r.realized_gain_cents)), r.realized_gain_cents < 0 ? 't-mal' : r.realized_gain_cents > 0 ? 't-bien' : '')),
      bloque('Nueva operación', null, h('div', { estilo: { height: '12px' } }), grupo([['compra', 'Compra'], ['venta', 'Venta']], f.tipo, (v) => { f.tipo = v; c.repinta(); }, 'Tipo'),
        h('div', { class: 'dos' }, campo('Unidades', unidades), campo(f.tipo === 'compra' ? 'Pagado (€)' : 'Cobrado (€)', numero(f.importe, { oninput: (e) => { f.importe = e.target.value; } }))),
        campo('Fecha', fecha(f.fecha, { onchange: (e) => { f.fecha = e.target.value; } })),
        h('div', { class: 'botones' }, boton('Añadir operación', () => haz(() => { pide('guardar_operacion', { id: i.id, ...f }); f.unidades = ''; f.importe = ''; aviso('Operación añadida'); }), { icono: 'plus', clase: 'principal' }),
          f.tipo === 'venta' && r.units > 0 && boton('Todas', () => { f.unidades = dec(r.units, 9); unidades.value = f.unidades; }))),
      bloque('Historial', null, r.ops.length ? [...r.ops].reverse().map(linea) : h('p', { class: 'pista', estilo: { padding: '12px 0' } }, 'Aún no hay compras ni ventas apuntadas.')),
      bloque('Cuadrar con tu bróker', null, h('div', { class: 'dos' }, campo('Participaciones', numero(b.unidades, { placeholder: '0', oninput: (e) => { b.unidades = e.target.value; } })), campo('o valor actual (€)', numero(b.valor, { oninput: (e) => { b.valor = e.target.value; } }))),
        h('div', { class: 'botones' }, boton('Cuadrar', () => haz(() => { const x = pide('cuadrar_inversion', { id: i.id, ...b }).ajuste; b.unidades = ''; b.valor = ''; aviso(x === 0 ? 'Ya cuadraba: no hay nada que ajustar' : `Ajustado ${x > 0 ? '+' : '−'}${dec(Math.abs(x), 6)} participaciones`); }), { icono: 'scales' })),
        h('p', { class: 'pista fina', estilo: { 'margin-top': '10px' } }, i.price_eur ? `Escribe lo que te muestra tu bróker; el valor se divide entre el precio de ${precio4(i.price_eur)} €. No cambia lo invertido.` : 'Escribe las participaciones exactas que te muestra tu bróker. No cambia lo invertido.')),
    ];
  }, { alta: true });
}

// ---------- CSV ----------

export async function importaCsv() {
  const [archivo] = await elige('.csv,.txt,text/csv,text/plain');
  if (!archivo) return;
  const bytes = new Uint8Array(await archivo.arrayBuffer());
  let t;
  try { t = new TextDecoder('utf-8', { fatal: true }).decode(bytes); } catch { t = new TextDecoder('windows-1252').decode(bytes); }
  let d;
  try { d = pide('csv_leer', { texto: t }); } catch (e) { aviso(e.message, { error: true }); return; }
  const cols = [[null, '(ninguna)'], ...d.cabeceras.map((c, i) => [i, c || `Columna ${i + 1}`])];
  const args = { filas: d.filas, mapa: d.mapa };
  const muestra = h('div');
  const pinta = () => {
    const v = pide('csv_ver', args);
    muestra.replaceChildren(...v.muestra.map((x) => h('div', { class: 'par' }, h('span', null, x.note || x.category || x.ty, h('small', null, [dia(x.date), x.ty, x.category, x.to_account ? `${x.account} → ${x.to_account}` : x.account].filter(Boolean).join(' · '))), h('span', null, oculta(num(x.amount_cents))))),
      h('p', { class: 'pista', estilo: { 'margin-top': '10px' } }, `${v.listos === 1 ? '1 movimiento listo' : `${v.listos} movimientos listos`}${v.ignoradas ? ` · sin fecha o importe, se ignoran: ${v.ignoradas}` : ''}`));
  };
  const col = (rotulo, k) => campo(rotulo, lista(cols, args.mapa[k], (v) => { args.mapa[k] = v; pinta(); }));
  hoja('Importar CSV', () => [
    h('div', { class: 'dos' }, col('Fecha', 'fecha'), col('Importe', 'importe'), col('Concepto', 'nota'), col('Categoría', 'categoria'), col('Cuenta', 'cuenta'), col('Tipo', 'tipo'), col('Etiquetas', 'etiquetas'),
      campo('Gasto o ingreso', lista([['signo', 'Según tipo o signo'], ['gasto', 'Todos gastos'], ['ingreso', 'Todos ingresos']], args.mapa.mode, (v) => { args.mapa.mode = v; pinta(); }))),
    bloque('Así quedará', null, muestra)], {
    alta: true, texto: 'Importar',
    guardar: () => { const r = pide('csv_importar', args); aviso(`Importados ${r.nuevos} movimientos${r.repetidos ? ` (${r.repetidos} ya estaban y se han omitido)` : ''}`); },
  });
  pinta();
}
