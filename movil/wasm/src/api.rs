//! Lo que la web puede pedir al motor. Rust puro: se prueba sin navegador.

use finanzillo_motor::cifrado::{Sealer, wipe};
use finanzillo_motor::ledger::accounts::{daily_rate, nominal_rate};
use finanzillo_motor::ledger::analysis::Summary;
use finanzillo_motor::ledger::csv::{self, CsvItem, Mapping};
use finanzillo_motor::ledger::fuel;
use finanzillo_motor::ledger::investments;
use finanzillo_motor::ledger::payroll::{self, PayslipEntry};
use finanzillo_motor::ledger::recurring::Recurring;
use finanzillo_motor::ledger::renta::{self, AGES, REGIONS};
use finanzillo_motor::ledger::{Core, Transfer, TxFilter, TxInput};
use finanzillo_motor::nomina::{self, Draft, KINDS};
use finanzillo_motor::nube::{self, check_password, store_err};
use finanzillo_motor::sync::Link;
use finanzillo_motor::{colores, db, red, util};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use zeroize::Zeroizing;

type R<T> = Result<T, String>;

pub struct App {
    pub core: Core,
    sealer: Sealer,
}

struct Args(Value);

impl Args {
    /// Un dato obligatorio.
    fn get<T: DeserializeOwned>(&self, name: &str) -> R<T> {
        T::deserialize(&self.0[name]).map_err(|e| format!("Dato «{name}» no válido: {e}"))
    }
    fn text(&self, name: &str) -> String {
        self.0[name].as_str().unwrap_or("").trim().to_string()
    }
    fn id(&self) -> Option<i64> {
        self.0["id"].as_i64()
    }
    fn need_id(&self) -> R<i64> {
        self.id().ok_or_else(|| "Falta el identificador".to_string())
    }
    /// Importe escrito a mano (admite cuentas). Vacío: `None`.
    fn amount(&self, name: &str, what: &str) -> R<Option<i64>> {
        let t = self.text(name);
        if t.is_empty() {
            return Ok(None);
        }
        util::eval_amount_cents(&t).map(Some).ok_or_else(|| format!("{what} no es válido"))
    }
    fn positive(&self, name: &str) -> R<i64> {
        self.amount(name, "El importe")?.filter(|c| *c > 0).ok_or_else(|| "Escribe un importe mayor que cero".into())
    }
    fn date(&self, name: &str) -> R<String> {
        csv::parse_date(&self.text(name)).ok_or_else(|| "La fecha no es válida".into())
    }
    fn month(&self) -> String {
        let m = self.text("mes");
        if util::parse_date(&format!("{m}-01")).is_some() { m } else { util::current_month() }
    }
}

fn hex(c: u32) -> String {
    format!("#{c:06x}")
}

/// Resumen del mes con lo que se calcula a partir de él.
fn summary_json(s: &Summary) -> Value {
    json!({
        "s": s,
        "saldo": s.balance(),
        "gasto_previsto": s.projected_gastos(),
        "saldo_previsto": s.projected_balance(),
        "media_diaria": s.daily_avg(),
        "dias_sin_gastar": s.days_without_spending(),
        "por_dia_semana": s.weekday_avg(),
        "ideas": s.insights(),
    })
}

impl App {
    fn start(mut core: Core, sealer: Sealer) -> App {
        core.apply_pending();
        App { core, sealer }
    }

    pub fn create(password: &str) -> R<App> {
        check_password(password)?;
        let core = Core::new(db::new_memory().map_err(|e| e.to_string())?);
        Ok(Self::start(core, Sealer::new(password).map_err(store_err)?))
    }

    fn opened((sealer, plain): (Sealer, Zeroizing<Vec<u8>>)) -> R<App> {
        let conn = db::from_bytes(&plain).map_err(|e| format!("Los datos no se pueden leer: {e}"))?;
        Ok(Self::start(Core::new(conn), sealer))
    }

    pub fn open(bytes: &[u8], password: &str) -> R<App> {
        Self::opened(Sealer::open(bytes, password).map_err(store_err)?)
    }

    pub fn open_with_key(bytes: &[u8], key: &[u8]) -> R<App> {
        let key: [u8; 32] = key.try_into().map_err(|_| "clave".to_string())?;
        Self::opened(Sealer::open_with_key(bytes, Zeroizing::new(key)).map_err(store_err)?)
    }

    pub fn key(&self) -> Vec<u8> {
        self.sealer.key_material().0.to_vec()
    }

    fn seal(&self, plain: Vec<u8>) -> R<Vec<u8>> {
        let sealed = self.sealer.seal(&plain).map_err(store_err);
        wipe(plain);
        sealed
    }

    /// Todo, cifrado, para guardarlo en este aparato.
    pub fn sealed(&mut self) -> R<Vec<u8>> {
        let plain = db::to_bytes(&mut self.core.conn).map_err(|e| e.to_string())?;
        self.seal(plain)
    }

    pub fn change_password(&mut self, current: &str, new: &str, base: &[u8]) -> R<Vec<u8>> {
        let sealed = self.sealer.seal(b"prueba").map_err(store_err)?;
        if Sealer::open(&sealed, current).is_err() {
            return Err("La contraseña actual no es correcta".into());
        }
        nube::change_password(&mut self.core, &mut self.sealer, new, base)
    }

    pub fn adopt(&mut self, remote: &[u8], password: &str, base: &[u8]) -> R<Vec<u8>> {
        nube::adopt(&mut self.core, &mut self.sealer, remote, password, base)
    }

    pub fn receive(&mut self, base: &[u8], remote: &[u8]) -> R<String> {
        let done = nube::receive(&mut self.core, &self.sealer, base, remote)?;
        serde_json::to_string(&done).map_err(|e| e.to_string())
    }

    pub fn pending(&self, base: &[u8]) -> R<bool> {
        nube::pending(&self.core, &self.sealer, base)
    }

    pub fn outgoing(&mut self) -> R<Vec<u8>> {
        nube::outgoing(&mut self.core, &self.sealer)
    }

    pub fn call(&mut self, method: &str, args: &str) -> R<String> {
        let args = Args(if args.is_empty() { Value::Null } else { serde_json::from_str(args).map_err(|e| e.to_string())? });
        let before = self.core.version;
        let mut out = match self.read(method, &args)? {
            Some(v) => v,
            None => self.write(method, &args)?,
        };
        // La web guarda en cuanto algo cambia.
        if self.core.version != before {
            if !out.is_object() {
                out = json!({ "valor": out });
            }
            out["cambio"] = json!(true);
        }
        Ok(out.to_string())
    }

    /// Consultas. `None`: no es una consulta.
    fn read(&mut self, method: &str, a: &Args) -> R<Option<Value>> {
        let c = &self.core;
        Ok(Some(match method {
            "inicio" => json!({
                "hoy": util::today_str(),
                "mes": util::current_month(),
                "cuentas": c.accounts().iter().map(|x| x.name.clone()).collect::<Vec<_>>(),
                "cuenta": c.default_account(),
                "tema": c.setting("tema"),
                "bloqueo": c.setting("autolock_min").and_then(|v| v.parse::<u32>().ok()).unwrap_or(5),
                "categorias": self.categories(),
                "colores": colores::SWATCHES.iter().map(|s| json!({ "id": s, "tono": hex(colores::paint(s)) })).collect::<Vec<_>>(),
                "tipos_nomina": KINDS,
                "vacia": c.untouched(),
            }),
            "nube" => c.cloud_link().map_or(Value::Null, |l| json!({ "url": l.url, "token": l.token, "version": l.version })),
            "importe" => json!(util::eval_amount_cents(&a.text("t"))),
            "mes" => {
                let m = a.month();
                let mut v = summary_json(&c.summary(&m));
                v["pulso"] = json!(c.pulse(&m));
                v["cuentas"] = json!(c.accounts());
                v["inversiones"] = json!(c.portfolio().value_cents);
                v["rapidos"] = json!(c.templates());
                v["ultimos"] = json!(c.recent(8));
                v
            }
            "movimientos" => {
                let (list, transfers) = c.tx_page(&a.get::<TxFilter>("filtro")?, a.0["cuantos"].as_u64().unwrap_or(150) as usize);
                json!({ "lista": list, "transferencias": transfers })
            }
            "movimiento" => {
                let id = a.need_id()?;
                json!({ "t": c.transaction(id), "nomina": c.payslip_by_tx(id) })
            }
            "sugerir" => {
                let (note, ty) = (a.text("nota"), a.text("tipo"));
                let guess = c.guess_from_note(&note, &ty);
                json!({ "conocido": guess.is_some(), "categoria": guess.as_ref().and_then(|g| g.0), "cuenta": guess.map(|g| g.1), "notas": c.note_suggestions(&note, &ty, 4), "gasolina": ty == "gasto" && c.looks_like_fuel(&note) })
            }
            "cuentas" => json!({ "cuentas": c.accounts(), "patrimonio": c.networth(), "inversiones": c.portfolio().value_cents, "predeterminada": c.default_account() }),
            "cuenta" => {
                let name = a.text("nombre");
                json!({ "tramos": c.account_rates(&name), "primer_movimiento": c.first_movement(&name) })
            }
            "cuenta_aviso" => {
                // Lo que se debería ver abonado cada día, para contrastarlo con el banco.
                let apy = rate(&a.text("tae")).unwrap_or(0.0);
                let gross = a.0["saldo"].as_i64().unwrap_or(0).max(0) as f64 / 100.0 * daily_rate(apy);
                let net = if a.0["retiene"].as_bool().unwrap_or(true) { gross * 0.81 } else { gross };
                let left_out = csv::parse_date(&a.text("fecha")).map_or(0, |d| c.movements_before(&a.text("nombre"), &d));
                json!({ "fuera": left_out, "tae": apy, "tin": nominal_rate(apy), "bruto": gross, "neto": net })
            }
            "presupuestos" => {
                let m = a.month();
                let mut v = summary_json(&c.summary(&m));
                v["global"] = json!(c.global_budget_cents());
                v["categorias"] = json!(self.categories());
                v
            }
            "categoria" => {
                let (id, m) = (a.need_id()?, a.month());
                let cat = c.category(id).ok_or("Categoría no encontrada")?;
                let s = c.summary(&m);
                let txs = c.transactions(&TxFilter { month: Some(m.clone()), category_id: Some(id), limit: 500, ..Default::default() });
                json!({
                    "serie": c.category_monthly(id, &m),
                    "base": if cat.ty == "ingreso" { s.ingresos_cents } else { s.gastos_cents },
                    "presupuesto": c.budget_for_month(id, &m, cat.budget_cents),
                    "movimientos": txs.items,
                    "c": cat,
                })
            }
            "recurrentes" => json!({ "lista": c.recurring_list(), "sugerencias": c.recurring_suggestions() }),
            "plan_pista" => json!(Core::plan_hint(a.text("dia").parse().unwrap_or(0))),
            "recurrente_pista" => json!(c.recurring_hint(a.id(), &self.recurring(a, true)?)),
            "gasolina" => json!(c.fuel_stats()),
            // Lo que se va calculando al escribir un repostaje.
            "repostaje" => {
                let cents = a.amount("importe", "El importe").ok().flatten().unwrap_or(0);
                let (l100, c100) = c.fuel_average(a.id());
                match fuel::parse(&a.text("litro"), &a.text("km")) {
                    Ok((price, km)) => json!({ "e": fuel::estimate(cents, price, km), "media": { "l100": l100, "c100": c100 } }),
                    Err(e) => json!({ "error": e }),
                }
            }
            "objetivos" => json!(c.goals()),
            "nominas" => {
                let list = c.payslips();
                let last = list.last().map_or_else(|| util::current_month(), |p| p.month());
                let year = a.0["anio"].as_i64().map_or_else(|| util::month_parts(&last).0, |y| y as i32);
                let s = c.payroll_year(&list, year);
                let o = renta::compute(&self.renta_input(year));
                json!({
                    "anio": year,
                    "hay": !list.is_empty(),
                    "avisos": c.payroll_alerts(&list, &util::today_str()),
                    "lista": list.iter().filter(|p| p.d.pay_date.starts_with(&year.to_string())).map(|p| {
                        let mut v = json!(p);
                        v["mes"] = json!(p.month());
                        v["cambios"] = json!(if p.d.kind == "mensual" { payroll::previous(&list, p).map(|x| payroll::changes(x, p)) } else { None }.unwrap_or_default());
                        v
                    }).collect::<Vec<_>>(),
                    "s": s,
                    "coste": s.cost(),
                    "irpf_pct": s.irpf_pct(),
                    "renta": o.result,
                })
            }
            "nomina" => {
                let p = c.payslip(a.need_id()?).ok_or("Nómina no encontrada")?;
                let list = c.payslips();
                let prev = payroll::previous(&list, &p).filter(|_| p.d.kind == "mensual");
                json!({
                    "mes": p.month(),
                    "coste": p.employer_cost(),
                    "anterior": prev.map(|x| x.month()),
                    "cambios": prev.map(|x| payroll::changes(x, &p)).unwrap_or_default(),
                    "movimiento": p.tx_id.and_then(|t| c.transaction(t)),
                    "p": p,
                })
            }
            "nomina_formatos" => json!(c.payroll_templates()),
            "nomina_estado" => {
                // Lo que se ve al revisar una nómina antes de guardarla.
                let d = draft(a)?;
                let dup = if a.id().is_none() { c.payslip_duplicate(&d) } else { None };
                let id = a.id().or(dup);
                let auto = c.payslip_match(id, &d);
                json!({
                    "faltan": d.missing(),
                    "avisos": d.checks(),
                    "repetida": dup,
                    "candidatos": c.payslip_candidates(id, &d),
                    "parecido": c.payslip_similar(id, &d),
                    "auto": auto,
                    "d": d,
                })
            }
            "renta" => {
                let i = self.renta_input(a.0["anio"].as_i64().map_or_else(default_renta_year, |y| y as i32));
                json!({
                    "nada": i.payslips == 0 && i.interest == 0.0 && i.gains == 0.0,
                    "o": renta::compute(&i),
                    "i": i,
                    "comunidades": REGIONS.iter().map(|r| (r.id, r.name)).collect::<Vec<_>>(),
                    "edades": AGES,
                })
            }
            "inversiones" => {
                let p = c.portfolio();
                json!({ "ganancia": p.gain_cents(), "viejos": c.prices_stale(), "items": p.items.iter().map(|i| {
                    let mut v = json!(i);
                    v["cerrada"] = json!(i.closed());
                    v["ganancia"] = json!(if i.closed() { Some(i.realized_cents) } else { i.gain_cents() });
                    v["ventas"] = json!(c.has_sales(i.id));
                    v
                }).collect::<Vec<_>>(), "valor": p.value_cents, "coste": p.cost_cents, "sin_precio": p.unpriced })
            }
            "operaciones" => json!(c.replay_ops(a.need_id()?)?),
            "anio" => json!(c.year_view(a.get("anio")?)),
            "informe" => {
                let r = c.report(&a.month());
                let flows: Vec<i64> = r.accounts.iter().map(|x| x.net()).collect();
                json!({ "r": r, "netos": flows, "por_dia_semana": r.summary.weekday_avg(), "saldo": r.summary.balance() })
            }
            "informe_html" => json!(c.report(&a.month()).html()),
            "informe_texto" => json!(c.report(&a.month()).markdown()),
            "exportar_csv" => json!(c.export_csv()),
            "csv_leer" => {
                let rows = csv::parse(a.0["texto"].as_str().unwrap_or(""));
                if rows.len() < 2 {
                    return Err("El archivo no tiene datos (hace falta cabecera y filas)".into());
                }
                let headers: Vec<String> = rows[0].iter().map(|h| h.trim().to_string()).collect();
                json!({ "mapa": Mapping::guess(&headers), "cabeceras": headers, "filas": rows[1..] })
            }
            "csv_ver" => {
                let (items, skipped) = csv_items(a)?;
                json!({ "muestra": items.iter().take(5).collect::<Vec<_>>(), "listos": items.len(), "ignoradas": skipped })
            }
            _ => return Ok(None),
        }))
    }

    /// Cambios en los datos.
    fn write(&mut self, method: &str, a: &Args) -> R<Value> {
        let c = &mut self.core;
        Ok(match method {
            "poner_al_dia" => json!(c.apply_pending()),
            "ajuste" => {
                let key = a.text("clave");
                if !["tema", "autolock_min", "default_account", "renta_ccaa", "renta_edad"].contains(&key.as_str()) {
                    return Err("Ajuste desconocido".into());
                }
                c.set_setting(&key, &a.text("valor"))?;
                Value::Null
            }
            "nube_poner" => {
                let l = Link { url: a.text("url"), token: a.text("token"), version: a.0["version"].as_i64().unwrap_or(0) };
                if c.cloud_link().as_ref() != Some(&l) {
                    c.set_cloud_link(Some(&l))?;
                }
                Value::Null
            }
            "nube_subido" => {
                nube::sent(c)?;
                Value::Null
            }
            "nube_quitar" => {
                c.set_cloud_link(None)?;
                Value::Null
            }
            "guardar_movimiento" => {
                let mut i: TxInput = a.get("m")?;
                i.amount_cents = a.positive("importe")?;
                i.date = csv::parse_date(&i.date).ok_or("La fecha no es válida")?;
                (i.fuel_price, i.fuel_km) = fuel::parse(&a.text("litro"), &a.text("km"))?;
                let id = match a.id() {
                    Some(id) => c.update_tx(id, &i).map(|_| id)?,
                    None => {
                        i.source = "iphone".into();
                        c.create_tx(&i)?
                    }
                };
                if a.0["rapido"].as_bool() == Some(true) {
                    c.create_template("", &i)?;
                }
                json!({ "id": id })
            }
            "repetir_movimiento" => {
                let t = c.transaction(a.need_id()?).ok_or("Movimiento no encontrado")?;
                let i = TxInput { ty: t.ty, amount_cents: t.amount_cents, category_id: t.category_id, note: t.note, account: t.account, date: util::today_str(), tags: t.tags, source: "iphone".into(), ..Default::default() };
                json!({ "id": c.create_tx(&i)? })
            }
            "borrar_movimiento" => unit(c.delete_tx(a.need_id()?))?,
            "guardar_transferencia" => {
                let mut t: Transfer = a.get("t")?;
                t.amount_cents = a.positive("importe")?;
                t.date = csv::parse_date(&t.date).ok_or("La fecha no es válida")?;
                json!({ "id": c.save_transfer(a.id(), &t)? })
            }
            "borrar_transferencia" => unit(c.delete_transfer(a.need_id()?))?,
            "usar_rapido" => json!({ "id": c.use_template(a.need_id()?)? }),
            "guardar_rapido" => {
                let i = TxInput { ty: "gasto".into(), amount_cents: a.positive("importe")?, category_id: a.0["categoria"].as_i64(), note: a.text("nombre"), account: a.text("cuenta"), ..Default::default() };
                json!({ "id": c.create_template(&a.text("nombre"), &i)? })
            }
            "borrar_rapido" => unit(c.delete_template(a.need_id()?))?,
            "guardar_cuenta" => {
                let name = a.text("nombre");
                let new = a.0["nueva"].as_bool() == Some(true);
                if new && c.accounts().iter().any(|x| x.stored && x.name.to_lowercase() == name.to_lowercase()) {
                    return Err("Ya tienes una cuenta con ese nombre: ábrela en la lista para cambiarla".into());
                }
                let opening = a.amount("inicial", "El saldo inicial")?.unwrap_or(0);
                let apy = rate(&a.text("tae")).ok_or("La TAE no es válida")?;
                let before = c.accounts().into_iter().find(|x| x.name == name).map_or(0.0, |x| x.apy);
                let since = if !new && (apy - before).abs() > 1e-9 { Some(a.date("tae_desde").map_err(|_| "La fecha de la nueva TAE no es válida")?) } else { None };
                unit(c.save_account_rate(&name, opening, &a.date("fecha")?, apy, since.as_deref(), if a.0["retiene"].as_bool().unwrap_or(true) { 19.0 } else { 0.0 }))?
            }
            "quitar_tramo" => unit(c.delete_account_rate(&a.text("nombre"), &a.text("desde")))?,
            "recalcular_intereses" => json!(c.recompute_interest(&a.text("nombre"))?),
            "cuadrar_cuenta" => {
                let real = a.amount("real", "El saldo")?.ok_or("Escribe el saldo real")?;
                json!({ "ajuste": c.reconcile(&a.text("nombre"), real)? })
            }
            "renombrar_cuenta" => unit(c.rename_account(&a.text("nombre"), &a.text("nuevo")))?,
            "borrar_cuenta" => unit(c.delete_account(&a.text("nombre")))?,
            "ordenar_cuentas" => unit(c.reorder_accounts(&a.get::<Vec<String>>("nombres")?))?,
            "presupuesto_global" => unit(c.set_global_budget(a.amount("importe", "El presupuesto")?.unwrap_or(0)))?,
            "guardar_categoria" => {
                let budget = a.amount("presupuesto", "El presupuesto")?.unwrap_or(0);
                json!({ "id": c.save_category(a.id(), &a.text("nombre"), &a.text("tipo"), &a.text("icono"), &a.text("color"), budget, a.0["fijo"].as_bool() == Some(true))? })
            }
            "borrar_categoria" => json!({ "archivada": c.delete_category(a.need_id()?)? }),
            "recuperar_categoria" => unit(c.unarchive_category(a.need_id()?))?,
            "guardar_recurrente" => {
                let r = self.recurring(a, false)?;
                json!({ "id": self.core.save_recurring(a.id(), &r)? })
            }
            "activar_recurrente" => unit(c.set_recurring_active(a.need_id()?, a.get("activo")?))?,
            "borrar_recurrente" => unit(c.delete_recurring(a.need_id()?))?,
            "guardar_objetivo" => {
                let target = a.amount("meta", "La meta")?.filter(|v| *v > 0).ok_or("Escribe la meta en euros")?;
                let deadline = if a.text("fecha").is_empty() { None } else { Some(a.date("fecha")?) };
                json!({ "id": c.save_goal(a.id(), &a.text("nombre"), &a.text("icono"), target, deadline.as_deref())? })
            }
            "aportar_objetivo" => {
                let v = a.positive("importe")?;
                unit(c.goal_add(a.need_id()?, if a.0["retirar"].as_bool() == Some(true) { -v } else { v }))?
            }
            "borrar_objetivo" => unit(c.delete_goal(a.need_id()?))?,
            "guardar_nominas" => json!(c.save_payslips(&a.get::<Vec<PayslipEntry>>("nominas")?, &a.text("cuenta"))),
            "borrar_nomina" => unit(c.delete_payslip(a.need_id()?))?,
            "sin_trabajo" => unit(c.set_payroll_month_ignored(&a.get::<Vec<String>>("meses")?, true))?,
            "guardar_inversion" => {
                let units = if a.text("unidades").is_empty() { 0.0 } else { util::parse_units(&a.text("unidades")).ok_or("Las unidades no son válidas")? };
                let cost = a.amount("coste", "El coste")?.unwrap_or(0);
                let provider = a.text("proveedor");
                let price = a.text("precio");
                let manual = if provider == "manual" { util::parse_price(&price).or_else(|| util::eval_amount_cents(&price).map(|v| v as f64 / 100.0)) } else { None };
                let (name, symbol) = (a.text("nombre"), a.text("simbolo"));
                let plan = if a.id().is_none() { a.amount("plan", "El importe de la aportación")? } else { None };
                match plan {
                    Some(v) if v <= 0 => return Err("La aportación mensual no es válida".into()),
                    Some(v) => {
                        let plan = investments::Plan { amount_cents: v, day: a.text("plan_dia").parse().unwrap_or(0), from_account: a.text("plan_cuenta") };
                        json!({ "id": c.create_investment_with_plan(&name, &provider, &symbol, units, cost, manual, &plan)? })
                    }
                    None => json!({ "id": c.save_investment(a.id(), &name, &provider, &symbol, units, cost, manual)? }),
                }
            }
            "borrar_inversion" => unit(c.delete_investment(a.need_id()?))?,
            "guardar_operacion" => {
                let units = util::parse_units(&a.text("unidades")).ok_or("Las unidades no son válidas")?;
                let amount = a.amount("importe", "El importe")?.filter(|v| *v >= 0).ok_or("El importe no es válido")?;
                unit(c.add_op(a.need_id()?, &a.text("tipo"), units, amount, &a.date("fecha")?))?
            }
            "borrar_operacion" => unit(c.delete_op(a.need_id()?))?,
            "cuadrar_inversion" => {
                let id = a.need_id()?;
                let units = util::parse_units(&a.text("unidades")).filter(|u| *u > 0.0);
                let price = c.portfolio().items.into_iter().find(|i| i.id == id).and_then(|i| i.price_eur).filter(|p| *p > 0.0);
                let target = match (units, util::eval_amount_cents(&a.text("valor")), price) {
                    (Some(u), _, _) => u,
                    (None, Some(v), Some(p)) if v > 0 => v as f64 / 100.0 / p,
                    _ => return Err("Escribe las participaciones o el valor que te muestra tu bróker".into()),
                };
                json!({ "ajuste": c.set_units(id, target)? })
            }
            // Los precios: la web trae las direcciones que falten y se repite.
            "red_respuesta" => {
                red::supply(&a.text("url"), a.0["codigo"].as_u64().unwrap_or(0) as u16, a.0["cuerpo"].as_str().unwrap_or(""));
                Value::Null
            }
            "red_olvidar" => {
                red::forget();
                Value::Null
            }
            "precios" => {
                let got = investments::fetch_prices(c.price_requests());
                let missing = red::take_missing();
                if missing.is_empty() { json!({ "errores": c.store_prices(&got) }) } else { json!({ "faltan": missing }) }
            }
            "buscar_simbolo" => {
                let hits = investments::search_symbols(&a.text("proveedor"), &a.text("q"));
                json!({ "faltan": red::take_missing(), "encontrados": hits })
            }
            "csv_importar" => {
                let (items, _) = csv_items(a)?;
                if items.is_empty() {
                    return Err("No hay filas válidas: revisa las columnas de fecha e importe".into());
                }
                let (new, dup) = c.import_items(&items)?;
                json!({ "nuevos": new, "repetidos": dup })
            }
            _ => return Err(format!("Método desconocido: {method}")),
        })
    }

    /// Las categorías con el color con el que se pintan.
    fn categories(&self) -> Vec<Value> {
        let cats = self.core.categories(true);
        let tones = colores::assign(&cats);
        cats.iter()
            .map(|c| {
                let mut v = json!(c);
                v["tono"] = json!(hex(tones[&c.id]));
                v
            })
            .collect()
    }

    fn renta_input(&self, year: i32) -> renta::Input {
        let get = |k: &str, d: &str| self.core.setting(k).unwrap_or_else(|| d.to_string());
        self.core.renta_input(year, &get("renta_ccaa", ""), &get("renta_edad", "35a64"))
    }

    /// La regla del formulario. Para la pista vale a medio rellenar.
    fn recurring(&self, a: &Args, draft: bool) -> R<Recurring> {
        let mut r: Recurring = a.get("r")?;
        r.amount_cents = if draft { util::eval_amount_cents(&a.text("importe")).unwrap_or(0) } else { a.positive("importe")? };
        Ok(r)
    }
}

fn unit(r: R<()>) -> R<Value> {
    r.map(|()| Value::Null)
}

/// Porcentaje escrito a mano. Vacío es 0.
fn rate(t: &str) -> Option<f64> {
    if t.is_empty() { Some(0.0) } else { t.replace('%', "").replace(',', ".").trim().parse().ok() }
}

/// De enero a junio se mira la renta del año pasado, que es la que se declara.
fn default_renta_year() -> i32 {
    let (y, m) = util::month_parts(&util::current_month());
    if m <= 6 { y - 1 } else { y }
}

fn csv_items(a: &Args) -> R<(Vec<CsvItem>, usize)> {
    Ok(csv::map_rows(&a.get::<Vec<Vec<String>>>("filas")?, &a.get::<Mapping>("mapa")?))
}

/// La nómina del formulario: importes y fechas se escriben a mano.
fn draft(a: &Args) -> R<Draft> {
    let mut d: Draft = a.get("d")?;
    for f in [&mut d.period_from, &mut d.period_to, &mut d.pay_date] {
        if let Some(v) = csv::parse_date(f) {
            *f = v;
        }
    }
    d.lines.retain(|l| !l.concept.trim().is_empty());
    if d.irpf_pct == 0.0 && d.irpf_cents > 0 && d.base_irpf_cents > 0 {
        d.irpf_pct = (d.irpf_cents as f64 * 10000.0 / d.base_irpf_cents as f64).round() / 100.0;
    }
    if d.pay_date.is_empty() {
        d.pay_date = d.period_to.clone();
    }
    Ok(d)
}

pub fn read_pdf(pdf: &[u8], templates: &str) -> R<String> {
    let templates: Vec<nomina::Template> = serde_json::from_str(templates).map_err(|e| e.to_string())?;
    let page = nomina::pdf::read_bytes(pdf)?;
    serde_json::to_string(&nomina::read_all(page, &templates)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use finanzillo_motor::sync::pack_base;

    const PASS: &str = "clave de prueba";

    fn demo() -> App {
        App::start(finanzillo_motor::demo::build().unwrap(), Sealer::new(PASS).unwrap())
    }

    fn ask(a: &mut App, method: &str, args: Value) -> Value {
        serde_json::from_str(&a.call(method, &args.to_string()).unwrap_or_else(|e| panic!("{method}: {e}"))).unwrap()
    }

    #[test]
    fn abrir_guardar_y_bloquear() {
        assert!(App::create("corta").is_err());
        let mut a = App::create(PASS).unwrap();
        assert_eq!(ask(&mut a, "inicio", json!({}))["vacia"], true);
        let r = ask(&mut a, "guardar_movimiento", json!({ "importe": "12,50+3*2", "m": { "ty": "gasto", "note": "Café", "account": "Banco", "date": "2026-12-01" } }));
        assert_eq!((r["cambio"].as_bool(), r["id"].is_i64()), (Some(true), true));
        let file = a.sealed().unwrap();
        assert_eq!(App::open(&file, "otra clave").err().as_deref(), Some("clave"));
        let mut b = App::open_with_key(&file, &a.key()).unwrap();
        assert_eq!(ask(&mut b, "movimiento", json!({ "id": r["id"] }))["t"]["amount_cents"], 1850);
        assert!(App::open(&file, PASS).is_ok());
        // Las consultas no obligan a guardar.
        assert!(ask(&mut b, "mes", json!({ "mes": "2026-12" })).get("cambio").is_none());
        // Un repostaje: se calcula al escribirlo, se guarda y sale en su sección.
        let live = ask(&mut b, "repostaje", json!({ "importe": "60", "litro": "1,5", "km": "500" }));
        assert_eq!((live["e"]["l100"].as_f64(), live["e"]["c100"].as_i64()), (Some(8.0), Some(1200)));
        assert!(ask(&mut b, "repostaje", json!({ "importe": "", "litro": "15", "km": "" }))["error"].is_string());
        ask(&mut b, "guardar_movimiento", json!({ "importe": "60", "litro": "1,5", "km": "500", "m": { "ty": "gasto", "note": "Gasolina", "date": "2026-12-02" } }));
        assert_eq!(ask(&mut b, "gasolina", json!({}))["fills"][0]["tx"]["fuel_km"], 500);
        assert_eq!(ask(&mut b, "sugerir", json!({ "nota": "Gasolina", "tipo": "gasto" }))["gasolina"], true);
        for bad in ["0", "", "abc"] {
            assert!(b.call("guardar_movimiento", &json!({ "importe": bad, "m": { "ty": "gasto", "date": "2026-12-01" } }).to_string()).is_err());
        }
    }

    #[test]
    fn todas_las_secciones_con_datos() {
        let mut a = demo();
        let month = util::current_month();
        let v = ask(&mut a, "mes", json!({ "mes": month }));
        assert!(!v["pulso"].as_array().unwrap().is_empty() && !v["s"]["by_category"].as_array().unwrap().is_empty());
        let init = ask(&mut a, "inicio", json!({}));
        assert!(init["categorias"][0]["tono"].as_str().unwrap().starts_with('#'));
        let cat = init["categorias"][0]["id"].clone();
        let list = ask(&mut a, "movimientos", json!({ "filtro": { "month": month }, "cuantos": 50 }));
        assert!(!list["lista"]["items"].as_array().unwrap().is_empty());
        for (m, args) in [
            ("cuentas", json!({})),
            ("cuenta", json!({ "nombre": "Banco" })),
            ("cuenta_aviso", json!({ "nombre": "Banco", "fecha": "2026-01-01", "tae": "2,5", "saldo": 100000 })),
            ("presupuestos", json!({ "mes": month })),
            ("categoria", json!({ "id": cat, "mes": month })),
            ("recurrentes", json!({})),
            ("recurrente_pista", json!({ "r": { "kind": "movimiento", "ty": "gasto", "day_of_month": 3 }, "importe": "" })),
            ("objetivos", json!({})),
            ("gasolina", json!({})),
            ("renta", json!({})),
            ("anio", json!({ "anio": 2026 })),
            ("informe", json!({ "mes": month })),
            ("informe_html", json!({ "mes": month })),
            ("informe_texto", json!({ "mes": month })),
            ("sugerir", json!({ "nota": "Mer", "tipo": "gasto" })),
        ] {
            assert!(!ask(&mut a, m, args).is_null() || m == "recurrente_pista", "{m}");
        }
        let inv = ask(&mut a, "inversiones", json!({}));
        let id = inv["items"][0]["id"].clone();
        assert!(!ask(&mut a, "operaciones", json!({ "id": id }))["ops"].is_null());
        let n = ask(&mut a, "nominas", json!({}));
        let slip = &n["lista"][0];
        let one = ask(&mut a, "nomina", json!({ "id": slip["id"] }));
        assert_eq!(one["p"]["id"], slip["id"]);
        assert!(a.call("no_existe", "{}").is_err());
    }

    #[test]
    fn nomina_a_mano_se_revisa_y_se_guarda() {
        let mut a = App::create(PASS).unwrap();
        let mut d = json!({ "employer": "Empresa Demo SL", "kind": "mensual", "period_from": "1/11/2026", "period_to": "30/11/2026" });
        let st = ask(&mut a, "nomina_estado", json!({ "d": d }));
        assert!(!st["faltan"].as_array().unwrap().is_empty());
        d["net_cents"] = json!(150000);
        d["gross_cents"] = json!(190000);
        d["deductions_cents"] = json!(40000);
        let st = ask(&mut a, "nomina_estado", json!({ "d": d }));
        assert_eq!((st["faltan"].as_array().unwrap().len(), st["d"]["pay_date"].as_str()), (0, Some("2026-11-30")), "{st}");
        let entry = json!({ "draft": st["d"], "source": "manual", "link": "Auto" });
        // La misma dos veces: con permiso para sustituir no se duplica.
        for _ in 0..2 {
            let mut e = entry.clone();
            e["replace"] = json!(true);
            let r = ask(&mut a, "guardar_nominas", json!({ "nominas": [e], "cuenta": "Banco" }));
            assert_eq!((r["saved"].as_array().unwrap().len(), r["errors"].as_array().unwrap().len()), (1, 0));
        }
        assert_eq!(a.core.payslips().len(), 1);
        assert_eq!(a.core.transactions(&TxFilter { limit: 9, ..Default::default() }).total_count, 1);
    }

    #[test]
    fn csv_ida_y_vuelta() {
        let mut a = demo();
        let text = ask(&mut a, "exportar_csv", json!({}));
        let read = ask(&mut a, "csv_leer", json!({ "texto": text }));
        let mut b = App::create(PASS).unwrap();
        let args = json!({ "filas": read["filas"], "mapa": read["mapa"] });
        assert!(ask(&mut b, "csv_ver", args.clone())["listos"].as_u64().unwrap() > 50);
        assert!(ask(&mut b, "csv_importar", args)["nuevos"].as_u64().unwrap() > 50);
    }

    /// El PC y el iPhone con la nube en medio, y una contraseña que cambia.
    #[test]
    fn nube_con_cambio_de_clave() {
        let spend = |a: &mut App, note: &str| ask(a, "guardar_movimiento", json!({ "importe": "5", "m": { "ty": "gasto", "note": note, "date": "2026-12-01" } }));
        let notes = |a: &App| {
            let mut v: Vec<String> = a.core.transactions(&TxFilter { limit: 99, ..Default::default() }).items.into_iter().map(|t| t.note).collect();
            v.sort();
            v
        };
        let link = |a: &mut App, v: i64| ask(a, "nube_poner", json!({ "url": "https://x", "token": "t", "version": v }));
        let mut pc = App::create(PASS).unwrap();
        spend(&mut pc, "del PC");
        link(&mut pc, 0);
        assert!(pc.pending(&[]).unwrap());
        let cloud = pc.outgoing().unwrap();
        link(&mut pc, 1);
        let pc_base = pack_base(1, &cloud);
        assert!(!pc.pending(&pc_base).unwrap());

        // El iPhone tenía otra contraseña y un apunte suyo.
        let mut phone = App::create("otra distinta").unwrap();
        spend(&mut phone, "del iPhone");
        link(&mut phone, 0);
        assert_eq!(phone.receive(&[], &cloud).unwrap_err(), "clave");
        assert_eq!(phone.adopt(&cloud, "mal", &[]).unwrap_err(), "clave");
        assert!(phone.adopt(&cloud, PASS, &[]).unwrap().is_empty());
        let got: Value = serde_json::from_str(&phone.receive(&[], &cloud).unwrap()).unwrap();
        assert_eq!((got["news"].as_bool(), got["to_send"].as_bool()), (Some(true), Some(true)));
        link(&mut phone, 1);
        let phone_base = pack_base(1, &cloud);
        assert!(phone.pending(&phone_base).unwrap());
        let cloud = phone.outgoing().unwrap();
        link(&mut phone, 2);
        let phone_base = pack_base(2, &cloud);
        pc.receive(&pc_base, &cloud).unwrap();
        link(&mut pc, 2);
        let pc_base = pack_base(2, &cloud);
        assert_eq!(notes(&pc), ["del PC", "del iPhone"]);
        assert_eq!(notes(&pc), notes(&phone));

        // El PC cambia la contraseña: sube aunque no haya cambios.
        assert!(!pc.pending(&pc_base).unwrap());
        assert!(pc.change_password("mal", "clave nueva 1", &pc_base).is_err());
        let pc_base = pc.change_password(PASS, "clave nueva 1", &pc_base).unwrap();
        assert!(pc.pending(&pc_base).unwrap());
        let cloud = pc.outgoing().unwrap();
        ask(&mut pc, "nube_subido", json!({}));
        link(&mut pc, 3);
        assert!(!pc.pending(&pack_base(3, &cloud)).unwrap());
        spend(&mut phone, "mientras tanto");
        assert_eq!(phone.receive(&phone_base, &cloud).unwrap_err(), "clave");
        let phone_base = phone.adopt(&cloud, "clave nueva 1", &phone_base).unwrap();
        phone.receive(&phone_base, &cloud).unwrap();
        assert_eq!(notes(&phone).len(), 3);
        assert!(App::open(&phone.sealed().unwrap(), "clave nueva 1").is_ok());
        // El iPhone cambia la suya justo cuando el PC ha subido algo con la de
        // antes: lo recibe igual, y al subir se olvida la clave vieja.
        link(&mut phone, 3);
        let phone_base = pack_base(3, &cloud);
        spend(&mut pc, "justo antes");
        pc.core.conn.execute("UPDATE transactions SET created_at = '2026-01-01 00:00:00' WHERE note = 'justo antes'", []).unwrap();
        let cloud = pc.outgoing().unwrap();
        let phone_base = phone.change_password("clave nueva 1", "clave nueva 2", &phone_base).unwrap();
        let phone_base = phone.change_password("clave nueva 2", "clave nueva 3", &phone_base).unwrap();
        assert!(phone.core.setting("nube_clave").is_some());
        phone.receive(&phone_base, &cloud).unwrap();
        assert_eq!(notes(&phone).len(), 4);
        assert!(phone.pending(&pack_base(4, &cloud)).unwrap());
        let up = phone.outgoing().unwrap();
        ask(&mut phone, "nube_subido", json!({}));
        assert!(phone.core.setting("nube_clave").is_none());
        assert_eq!(App::open(&up, "clave nueva 3").unwrap().core.setting("nube_clave"), None);
        assert_eq!(phone.receive(&[], &cloud).unwrap_err(), "clave");
        // Nada de este aparato (enlace, contraseña) viaja en lo que se sube.
        assert!(phone.core.cloud_link().is_some());
        assert!(App::open(&phone.outgoing().unwrap(), "clave nueva 3").unwrap().core.cloud_link().is_none());
    }
}
