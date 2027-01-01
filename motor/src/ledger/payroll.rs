//! Nóminas guardadas: datos económicos de cada nómina, sus líneas, su
//! vínculo con el ingreso de movimientos, el resumen anual, los avisos y los
//! formatos de PDF aprendidos. Nada de datos de identidad.

use rusqlite::{OptionalExtension, params};

use super::{Core, R, SqlErr, Tx, TxFilter, TxInput, err};
use crate::nomina::{self, Draft, Line, Side, Template, pdf::Page};
use crate::util;

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Payslip {
    pub id: i64,
    pub d: Draft,
    pub tx_id: Option<i64>,
    /// Cómo se leyó: «tabla», nombre del formato aprendido, «manual».
    pub source: String,
}

impl Payslip {
    pub fn month(&self) -> String {
        self.d.period_to.get(..7).unwrap_or("").to_string()
    }
    pub fn employer_cost(&self) -> i64 {
        self.d.gross_cents + self.d.employer_ss_cents
    }
    pub fn kind_label(&self) -> &'static str {
        crate::nomina::KINDS.iter().find(|(k, _)| *k == self.d.kind).map(|(_, l)| *l).unwrap_or("Mensual")
    }
}

/// Con qué ingreso de Movimientos se vincula una nómina al guardarla.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum LinkTo {
    /// El que ya tenía, uno que encaje (`payslip_match`) o uno nuevo.
    #[default]
    Auto,
    New,
    Tx(i64),
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct YearSummary {
    pub count: usize,
    pub gross: i64,
    pub irpf: i64,
    pub ss: i64,
    pub other_deductions: i64,
    pub net: i64,
    pub employer_ss: i64,
}

impl YearSummary {
    pub fn cost(&self) -> i64 {
        self.gross + self.employer_ss
    }
    /// Retención media de IRPF sobre lo devengado.
    pub fn irpf_pct(&self) -> f64 {
        if self.gross > 0 { self.irpf as f64 * 100.0 / self.gross as f64 } else { 0.0 }
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Alert {
    pub warning: bool,
    pub text: String,
    /// Meses afectados («AAAA-MM»), para poder marcarlos como sin trabajo.
    pub months: Vec<String>,
}

/// Una nómina revisada, lista para guardar.
#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct PayslipEntry {
    /// La que se edita o se sustituye (si no, es nueva).
    pub id: Option<i64>,
    pub draft: Draft,
    /// Cómo se leyó («tabla», «manual», un formato aprendido); vacío: formato nuevo.
    pub source: String,
    /// Texto del PDF, para aprender el formato si es nuevo.
    pub page: Option<Page>,
    pub link: LinkTo,
    /// Puede sustituir a la misma nómina ya guardada.
    pub replace: bool,
}

/// Qué ha pasado al guardar varias nóminas.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct SavedPayslips {
    /// Posiciones guardadas.
    pub saved: Vec<usize>,
    /// Posiciones con error y su motivo.
    pub errors: Vec<(usize, String)>,
    /// Formatos nuevos aprendidos.
    pub learned: usize,
}

/// Categoría de ingreso según el tipo de nómina.
pub fn category_for(kind: &str) -> &'static str {
    match kind {
        "extra" | "finiquito" => "Extra",
        _ => "Nómina",
    }
}

const SELECT: &str = "SELECT id, employer, job_title, category, kind, period_from, period_to, days, pay_date, gross_cents, deductions_cents, net_cents,
    base_cc_cents, base_cp_cents, base_irpf_cents, irpf_pct, irpf_cents, ss_cents, employer_ss_cents, tx_id, source FROM payslips";

fn from_row(r: &rusqlite::Row) -> rusqlite::Result<Payslip> {
    Ok(Payslip {
        id: r.get(0)?,
        d: Draft {
            employer: r.get(1)?,
            job_title: r.get(2)?,
            category: r.get(3)?,
            kind: r.get(4)?,
            period_from: r.get(5)?,
            period_to: r.get(6)?,
            days: r.get(7)?,
            pay_date: r.get(8)?,
            gross_cents: r.get(9)?,
            deductions_cents: r.get(10)?,
            net_cents: r.get(11)?,
            base_cc_cents: r.get(12)?,
            base_cp_cents: r.get(13)?,
            base_irpf_cents: r.get(14)?,
            irpf_pct: r.get(15)?,
            irpf_cents: r.get(16)?,
            ss_cents: r.get(17)?,
            employer_ss_cents: r.get(18)?,
            lines: Vec::new(),
        },
        tx_id: r.get(19)?,
        source: r.get(20)?,
    })
}

impl Core {
    fn payslip_lines(&self, id: i64) -> Vec<Line> {
        let Ok(mut st) = self.conn.prepare("SELECT side, code, concept, qty, price_cents, base_cents, rate, amount_cents, salarial FROM payslip_lines WHERE payslip_id = ? ORDER BY pos, id") else {
            return Vec::new();
        };
        st.query_map([id], |r| {
            Ok(Line {
                side: Side::parse(&r.get::<_, String>(0)?),
                code: r.get(1)?,
                concept: r.get(2)?,
                qty: r.get(3)?,
                price_cents: r.get(4)?,
                base_cents: r.get(5)?,
                rate: r.get(6)?,
                amount_cents: r.get(7)?,
                salarial: r.get::<_, i64>(8)? != 0,
            })
        })
        .map(|it| it.filter_map(Result::ok).collect())
        .unwrap_or_default()
    }

    /// Todas las nóminas (con sus líneas), de la más antigua a la más reciente.
    pub fn payslips(&self) -> Vec<Payslip> {
        let Ok(mut st) = self.conn.prepare(&format!("{SELECT} ORDER BY period_to, period_from, id")) else { return Vec::new() };
        let mut v: Vec<Payslip> = st.query_map([], from_row).map(|it| it.filter_map(Result::ok).collect()).unwrap_or_default();
        for p in &mut v {
            p.d.lines = self.payslip_lines(p.id);
        }
        v
    }

    pub fn payslip(&self, id: i64) -> Option<Payslip> {
        let mut p = self.conn.query_row(&format!("{SELECT} WHERE id = ?"), [id], from_row).optional().ok().flatten()?;
        p.d.lines = self.payslip_lines(id);
        Some(p)
    }

    pub fn payslip_by_tx(&self, tx_id: i64) -> Option<i64> {
        self.conn.query_row("SELECT id FROM payslips WHERE tx_id = ?", [tx_id], |r| r.get(0)).optional().ok().flatten()
    }

    /// ¿Ya hay una nómina igual (empresa, periodo y tipo)?
    pub fn payslip_duplicate(&self, d: &Draft) -> Option<i64> {
        self.conn
            .query_row(
                "SELECT id FROM payslips WHERE employer = ? COLLATE NOCASE AND period_from = ? AND period_to = ? AND kind = ?",
                params![d.employer.trim(), d.period_from, d.period_to, d.kind],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    /// Guarda una nómina (nueva o existente) y la vincula con su ingreso en
    /// movimientos (cuadrando el importe al líquido o creándolo en `account`).
    pub fn save_payslip(&mut self, id: Option<i64>, d: &Draft, source: &str, account: &str, link: LinkTo) -> R<i64> {
        if !d.missing().is_empty() {
            return err(format!("Falta: {}", d.missing().join(", ")));
        }
        if self.payslip_duplicate(d).is_some_and(|dup| Some(dup) != id) {
            return err(format!("Ya tienes una nómina de {} con ese periodo y tipo: edita esa, o cambia el periodo o el tipo", d.employer.trim()));
        }
        // La nómina y su ingreso, juntos o ninguno.
        let id = self.atomic(|core| {
            let id = core.write_payslip(id, d, source)?;
            core.reconcile_payslip(id, d, account, link)?;
            Ok(id)
        })?;
        self.touch();
        Ok(id)
    }

    fn write_payslip(&mut self, id: Option<i64>, d: &Draft, source: &str) -> R<i64> {
        let tx = &self.conn;
        let id = match id {
            Some(id) => {
                tx.execute(
                    "UPDATE payslips SET employer = ?, job_title = ?, category = ?, kind = ?, period_from = ?, period_to = ?, days = ?, pay_date = ?,
                     gross_cents = ?, deductions_cents = ?, net_cents = ?, base_cc_cents = ?, base_cp_cents = ?, base_irpf_cents = ?,
                     irpf_pct = ?, irpf_cents = ?, ss_cents = ?, employer_ss_cents = ?, source = ? WHERE id = ?",
                    params![
                        d.employer.trim(), d.job_title.trim(), d.category.trim(), d.kind, d.period_from, d.period_to, d.days, d.pay_date,
                        d.gross_cents, d.deductions_cents, d.net_cents, d.base_cc_cents, d.base_cp_cents, d.base_irpf_cents,
                        d.irpf_pct, d.irpf_cents, d.ss_cents, d.employer_ss_cents, source, id
                    ],
                )
                .e()?;
                tx.execute("DELETE FROM payslip_lines WHERE payslip_id = ?", [id]).e()?;
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO payslips (employer, job_title, category, kind, period_from, period_to, days, pay_date, gross_cents, deductions_cents,
                     net_cents, base_cc_cents, base_cp_cents, base_irpf_cents, irpf_pct, irpf_cents, ss_cents, employer_ss_cents, source)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    params![
                        d.employer.trim(), d.job_title.trim(), d.category.trim(), d.kind, d.period_from, d.period_to, d.days, d.pay_date,
                        d.gross_cents, d.deductions_cents, d.net_cents, d.base_cc_cents, d.base_cp_cents, d.base_irpf_cents,
                        d.irpf_pct, d.irpf_cents, d.ss_cents, d.employer_ss_cents, source
                    ],
                )
                .e()?;
                tx.last_insert_rowid()
            }
        };
        for (pos, l) in d.lines.iter().enumerate() {
            tx.execute(
                "INSERT INTO payslip_lines (payslip_id, side, code, concept, qty, price_cents, base_cents, rate, amount_cents, salarial, pos)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![id, l.side.as_str(), l.code, l.concept.trim(), l.qty, l.price_cents, l.base_cents, l.rate, l.amount_cents, l.salarial as i64, pos as i64],
            )
            .e()?;
        }
        Ok(id)
    }

    /// Ingresos sin nómina en las fechas del pago: su mes entero, o hasta diez
    /// días después (la de marzo se cobra a veces el 1 de abril). `id`: la
    /// nómina que se edita, cuyo ingreso también vale.
    pub fn payslip_candidates(&self, id: Option<i64>, d: &Draft) -> Vec<Tx> {
        let Some(pay) = util::parse_date(&d.pay_date) else { return Vec::new() };
        let month = util::fmt_date(pay)[..7].to_string();
        let from = util::fmt_date(pay - chrono::Duration::days(5)).min(format!("{month}-01"));
        let to = util::fmt_date(pay + chrono::Duration::days(10)).max(util::last_day_of_month(&month));
        let taken: Vec<i64> = self
            .conn
            .prepare("SELECT tx_id FROM payslips WHERE tx_id IS NOT NULL AND id IS NOT ?")
            .and_then(|mut st| st.query_map([id], |r| r.get(0)).map(|it| it.flatten().collect()))
            .unwrap_or_default();
        let mut v = self.transactions(&TxFilter { from: Some(from), to: Some(to), ty: Some("ingreso".into()), limit: usize::MAX, ..Default::default() }).items;
        v.retain(|t| !taken.contains(&t.id));
        v
    }

    fn payslip_linked(&self, id: i64) -> Option<i64> {
        self.conn
            .query_row("SELECT p.tx_id FROM payslips p JOIN transactions t ON t.id = p.tx_id WHERE p.id = ?", [id], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }

    /// Ingreso con el que se vincula sola una nómina: el que ya tenía, uno por
    /// el mismo importe o, en las mensuales, el de «Nómina» que se le parezca.
    /// Ante la duda, ninguno: vale más crear uno que pisar otro ingreso.
    pub fn payslip_match(&self, id: Option<i64>, d: &Draft) -> Option<Tx> {
        if let Some(t) = id.and_then(|id| self.payslip_linked(id)) {
            return self.transaction(t);
        }
        let cat = category_for(&d.kind);
        let days = |t: &Tx| match (util::parse_date(&t.date), util::parse_date(&d.pay_date)) {
            (Some(a), Some(b)) => (a - b).num_days().abs(),
            _ => i64::MAX,
        };
        self.payslip_candidates(id, d)
            .into_iter()
            .filter(|t| {
                let diff = (t.amount_cents - d.net_cents).abs();
                let payroll = ["Nómina", "Extra"].contains(&t.category_name.as_str());
                // Lo que apunta un recurrente es una previsión; lo escrito a mano, casi exacto.
                let margin = match (d.kind.as_str(), t.category_name.as_str()) {
                    ("mensual", "Nómina") => d.net_cents * if t.source == "recurrente" { 30 } else { 5 } / 100,
                    _ if payroll => 100,
                    _ => 0,
                };
                diff <= margin
            })
            .min_by_key(|t| ((t.amount_cents - d.net_cents).abs(), t.category_name != cat, days(t)))
    }

    /// Ingreso de «Nómina» de esas fechas que se parece, pero no tanto como para
    /// vincularlo solo: hay que preguntar antes de crear otro.
    pub fn payslip_similar(&self, id: Option<i64>, d: &Draft) -> Option<Tx> {
        if d.kind != "mensual" || self.payslip_match(id, d).is_some() {
            return None;
        }
        let diff = |t: &Tx| (t.amount_cents - d.net_cents).abs();
        self.payslip_candidates(id, d).into_iter().filter(|t| t.category_name == "Nómina" && diff(t) <= d.net_cents * 30 / 100).min_by_key(diff)
    }

    /// Vincula la nómina con su ingreso y lo cuadra con el líquido; si no hay
    /// ninguno que encaje, lo crea.
    fn reconcile_payslip(&mut self, id: i64, d: &Draft, account: &str, link: LinkTo) -> R<()> {
        let cat = self.resolve_category(category_for(&d.kind), "ingreso");
        let month = d.pay_date.get(..7).unwrap_or("").to_string();
        let found = match link {
            LinkTo::Auto => self.payslip_match(Some(id), d).map(|t| t.id),
            LinkTo::New => None,
            LinkTo::Tx(t) => {
                if !self.payslip_candidates(Some(id), d).iter().any(|c| c.id == t) {
                    return err("El ingreso elegido ya no está disponible: elige otro");
                }
                Some(t)
            }
        };
        let tx_id = match found {
            Some(t) => {
                self.conn.execute("UPDATE transactions SET amount_cents = ? WHERE id = ?", params![d.net_cents, t]).e()?;
                t
            }
            None => {
                let what = match d.kind.as_str() {
                    "finiquito" => "Finiquito".to_string(),
                    "extra" => "Paga extra".to_string(),
                    "atrasos" => "Atrasos".to_string(),
                    _ => format!("Nómina {}", util::month_label(&month).to_lowercase()),
                };
                self.create_tx(&TxInput {
                    ty: "ingreso".into(),
                    amount_cents: d.net_cents,
                    category_id: cat,
                    note: what,
                    account: account.to_string(),
                    date: d.pay_date.clone(),
                    tags: String::new(),
                    source: "nomina".into(),
                    ..Default::default()
                })?
            }
        };
        self.conn.execute("UPDATE payslips SET tx_id = ? WHERE id = ?", params![tx_id, id]).e()?;
        Ok(())
    }

    /// Guarda varias nóminas revisadas. Primero las que casan mejor con un
    /// ingreso, para que ninguna se quede con el de otra. Las que no tienen los
    /// datos mínimos se saltan. De un formato nuevo se aprende dónde va cada dato.
    pub fn save_payslips(&mut self, items: &[PayslipEntry], account: &str) -> SavedPayslips {
        let mut order: Vec<(i64, usize)> = Vec::new();
        for (i, it) in items.iter().enumerate().filter(|(_, it)| it.draft.missing().is_empty()) {
            let diff = match it.link {
                LinkTo::Auto => {
                    let id = it.id.or_else(|| self.payslip_duplicate(&it.draft).filter(|_| it.replace));
                    self.payslip_match(id, &it.draft).map_or(i64::MAX, |t| (t.amount_cents - it.draft.net_cents).abs())
                }
                _ => -1,
            };
            order.push((diff, i));
        }
        order.sort();
        let mut out = SavedPayslips::default();
        for (_, i) in order {
            let it = &items[i];
            let source = if it.source.is_empty() { "aprendido" } else { &it.source };
            let id = it.id.or_else(|| self.payslip_duplicate(&it.draft).filter(|_| it.replace));
            if let Err(e) = self.save_payslip(id, &it.draft, source, account, it.link) {
                out.errors.push((i, e));
                continue;
            }
            out.saved.push(i);
            if let Some(page) = it.page.as_ref().filter(|_| it.source.is_empty()) {
                let name = if it.draft.employer.is_empty() { format!("Formato {}", self.payroll_templates().len() + 1) } else { it.draft.employer.clone() };
                let t = nomina::learn(page, &it.draft, &name);
                if t.rules.len() >= 3 && self.save_payroll_template(&t).is_ok() {
                    out.learned += 1;
                }
            }
        }
        out.saved.sort();
        out
    }

    /// Borra la nómina; su ingreso en movimientos se queda (desvinculado).
    pub fn delete_payslip(&mut self, id: i64) -> R<()> {
        self.conn.execute("DELETE FROM payslip_lines WHERE payslip_id = ?", [id]).e()?;
        let n = self.conn.execute("DELETE FROM payslips WHERE id = ?", [id]).e()?;
        if n == 0 {
            return err("Nómina no encontrada");
        }
        self.touch();
        Ok(())
    }

    // ---------- formatos aprendidos ----------

    pub fn payroll_templates(&self) -> Vec<Template> {
        let Ok(mut st) = self.conn.prepare("SELECT rules FROM payslip_templates ORDER BY id") else { return Vec::new() };
        st.query_map([], |r| r.get::<_, String>(0)).map(|it| it.filter_map(Result::ok).filter_map(|j| serde_json::from_str(&j).ok()).collect()).unwrap_or_default()
    }

    /// Guarda (o sustituye, por nombre) un formato aprendido.
    pub fn save_payroll_template(&mut self, t: &Template) -> R<()> {
        let json = serde_json::to_string(t).map_err(|e| e.to_string())?;
        self.conn.execute("DELETE FROM payslip_templates WHERE name = ?", [&t.name]).e()?;
        self.conn.execute("INSERT INTO payslip_templates (name, rules) VALUES (?, ?)", params![t.name, json]).e()?;
        self.touch();
        Ok(())
    }

    // ---------- análisis ----------

    pub fn payroll_year(&self, list: &[Payslip], year: i32) -> YearSummary {
        let mut s = YearSummary::default();
        for p in list.iter().filter(|p| p.d.pay_date.starts_with(&year.to_string())) {
            s.count += 1;
            s.gross += p.d.gross_cents;
            s.irpf += p.d.irpf_cents;
            s.ss += p.d.ss_cents;
            s.other_deductions += (p.d.deductions_cents - p.d.irpf_cents - p.d.ss_cents).max(0);
            s.net += p.d.net_cents;
            s.employer_ss += p.d.employer_ss_cents;
        }
        s
    }

    /// Meses («AAAA-MM») con ingreso de la categoría Nómina sin nómina
    /// vinculada ni importada para ese mes de pago.
    pub fn payroll_alerts_months(&self, list: &[Payslip]) -> Vec<String> {
        // Si no hay categoría «Nómina» no se puede saber (nada de usar «Otros ingresos»).
        let cat = self.resolve_category("Nómina", "ingreso").filter(|c| self.category(*c).is_some_and(|c| c.name.to_lowercase() == "nómina"));
        let Some(cat) = cat else { return Vec::new() };
        let months: Vec<String> = self
            .conn
            .prepare(
                "SELECT DISTINCT substr(date, 1, 7) FROM transactions WHERE type = 'ingreso' AND category_id = ?
                 AND id NOT IN (SELECT tx_id FROM payslips WHERE tx_id IS NOT NULL) ORDER BY 1",
            )
            .and_then(|mut st| st.query_map(params![cat], |r| r.get(0)).map(|it| it.filter_map(Result::ok).collect()))
            .unwrap_or_default();
        let covered: Vec<String> = list.iter().map(|p| p.d.pay_date.get(..7).unwrap_or("").to_string()).collect();
        let ignored = self.payroll_ignored_months();
        months.into_iter().filter(|m| !covered.contains(m) && !ignored.contains(m)).collect()
    }

    /// Meses marcados como «no trabajé»: no se avisa de que falte su nómina.
    pub fn payroll_ignored_months(&self) -> Vec<String> {
        let mut v: Vec<String> = self.setting("nominas_sin_trabajo").unwrap_or_default().split(',').map(|m| m.trim().to_string()).filter(|m| m.len() == 7).collect();
        v.sort();
        v.dedup();
        v
    }

    pub fn set_payroll_month_ignored(&mut self, months: &[String], ignored: bool) -> R<()> {
        let mut v = self.payroll_ignored_months();
        for m in months {
            if ignored {
                if !v.contains(m) {
                    v.push(m.clone());
                }
            } else {
                v.retain(|x| x != m);
            }
        }
        v.sort();
        self.set_setting("nominas_sin_trabajo", &v.join(","))
    }

    /// Avisos: meses con ingreso de nómina sin su nómina importada (último
    /// año, meses ya cerrados) e IRPF retenido por debajo de lo estimado.
    pub fn payroll_alerts(&self, list: &[Payslip], today: &str) -> Vec<Alert> {
        let mut out = Vec::new();
        let cur_month = today.get(..7).unwrap_or("").to_string();
        let since = util::add_months(&cur_month, -12);
        let missing: Vec<String> = self.payroll_alerts_months(list).into_iter().filter(|m| *m >= since && *m < cur_month).collect();
        if !missing.is_empty() {
            let names: Vec<String> = missing.iter().map(|m| util::month_label(m)).collect();
            out.push(Alert { warning: true, text: format!("Hay ingreso de nómina sin su nómina importada en: {}.", names.join(", ")), months: missing.clone() });
        }
        // Renta del año en curso: ¿saldría a pagar?
        let (y, _) = util::month_parts(&cur_month);
        if list.iter().any(|p| p.d.pay_date.starts_with(&y.to_string())) {
            let region = self.setting("renta_ccaa").unwrap_or_default();
            let age = self.setting("renta_edad").unwrap_or_default();
            let o = super::renta::compute(&self.renta_input(y, &region, &age));
            if o.result > 150.0 {
                out.push(Alert {
                    warning: true,
                    text: format!(
                        "IRPF: con lo cobrado en {y}, la renta podría salirte a pagar unos {} (te han retenido menos de lo que te corresponde). Mira la sección Renta para ver el cálculo.",
                        util::eur((o.result * 100.0).round() as i64)
                    ),
                    months: Vec::new(),
                });
            }
        }
        out
    }
}

/// Cambios de una nómina respecto a la anterior (misma empresa, mensual).
pub fn changes(prev: &Payslip, cur: &Payslip) -> Vec<String> {
    let mut out = Vec::new();
    let dev = |p: &Payslip| p.d.lines.iter().filter(|l| l.side == Side::Devengo).map(|l| (l.concept.clone(), l.amount_cents)).collect::<Vec<_>>();
    let (a, b) = (dev(prev), dev(cur));
    for (c, v) in &b {
        match a.iter().find(|(x, _)| x == c) {
            None => out.push(format!("Concepto nuevo: {c} ({})", util::eur(*v))),
            Some((_, old)) if *old > 0 && (v - old).abs() * 100 > *old => {
                // Solo si no es por días trabajados (mismo precio por día).
                let same_days = prev.d.days == cur.d.days;
                if same_days {
                    out.push(format!("{c}: {} → {}", util::eur(*old), util::eur(*v)));
                }
            }
            _ => {}
        }
    }
    for (c, _) in &a {
        if !b.iter().any(|(x, _)| x == c) {
            out.push(format!("Ya no aparece: {c}"));
        }
    }
    if (cur.d.irpf_pct - prev.d.irpf_pct).abs() >= 0.01 {
        out.push(format!("IRPF: {:.2} % → {:.2} %", prev.d.irpf_pct, cur.d.irpf_pct).replace('.', ","));
    }
    if prev.d.base_cc_cents > 0 && cur.d.base_cc_cents > 0 && prev.d.days == cur.d.days && (cur.d.base_cc_cents - prev.d.base_cc_cents).abs() * 100 > prev.d.base_cc_cents {
        out.push(format!("Base de cotización: {} → {}", util::eur(prev.d.base_cc_cents), util::eur(cur.d.base_cc_cents)));
    }
    out
}

/// Anterior nómina mensual de la misma empresa.
pub fn previous<'a>(list: &'a [Payslip], cur: &Payslip) -> Option<&'a Payslip> {
    list.iter()
        .filter(|p| p.id != cur.id && p.d.kind == "mensual" && p.d.employer.eq_ignore_ascii_case(&cur.d.employer) && p.d.period_to < cur.d.period_from)
        .max_by(|a, b| a.d.period_to.cmp(&b.d.period_to))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(net: i64, month: &str) -> Draft {
        Draft {
            employer: "Empresa Ejemplo SL".into(),
            kind: "mensual".into(),
            period_from: format!("{month}-01"),
            period_to: util::last_day_of_month(month),
            pay_date: util::last_day_of_month(month),
            days: 30,
            gross_cents: net + 10000,
            deductions_cents: 10000,
            net_cents: net,
            ss_cents: 6000,
            irpf_cents: 4000,
            lines: vec![Line { concept: "Salario Base".into(), amount_cents: net + 10000, ..Default::default() }],
            ..Default::default()
        }
    }

    #[test]
    fn guarda_vincula_y_cuadra_el_ingreso() {
        let mut c = Core::new(crate::db::new_memory().unwrap());
        let nomina = c.resolve_category("Nómina", "ingreso");
        // Ingreso previsto por el recurrente, con un importe aproximado.
        let tx = c
            .create_tx(&TxInput { ty: "ingreso".into(), amount_cents: 150000, category_id: nomina, note: "Nómina".into(), account: "Banco".into(), date: "2026-03-01".into(), tags: String::new(), source: "recurrente".into(), ..Default::default() })
            .unwrap();
        let id = c.save_payslip(None, &draft(149512, "2026-03"), "tabla", "Banco", LinkTo::Auto).unwrap();
        let p = c.payslip(id).unwrap();
        assert_eq!(p.tx_id, Some(tx), "se vincula con el ingreso del mes");
        assert_eq!(c.transaction(tx).unwrap().amount_cents, 149512, "y se cuadra al líquido");
        assert_eq!(p.d.lines.len(), 1);
        assert_eq!(c.payslip_by_tx(tx), Some(id));
        // Sin ingreso ese mes: se crea.
        let id2 = c.save_payslip(None, &draft(149512, "2026-04"), "tabla", "Banco", LinkTo::Auto).unwrap();
        let t2 = c.payslip(id2).unwrap().tx_id.unwrap();
        let t2 = c.transaction(t2).unwrap();
        assert_eq!((t2.amount_cents, t2.date.as_str(), t2.account.as_str()), (149512, "2026-04-30", "Banco"));
        // Duplicado detectado; al borrar el movimiento se desvincula.
        assert_eq!(c.payslip_duplicate(&draft(1, "2026-04")), Some(id2));
        c.delete_tx(t2.id).unwrap();
        assert_eq!(c.payslip(id2).unwrap().tx_id, None);
        // Un finiquito va a «Extra».
        let mut f = draft(20000, "2026-05");
        f.kind = "finiquito".into();
        let idf = c.save_payslip(None, &f, "tabla", "Banco", LinkTo::Auto).unwrap();
        let tf = c.transaction(c.payslip(idf).unwrap().tx_id.unwrap()).unwrap();
        assert_eq!(tf.category_name, "Extra");
        let s = c.payroll_year(&c.payslips(), 2026);
        assert_eq!((s.count, s.net, s.irpf), (3, 149512 * 2 + 20000, 12000));
    }

    fn income(c: &mut Core, cat: &str, cents: i64, date: &str, source: &str) -> i64 {
        let category_id = c.resolve_category(cat, "ingreso");
        c.create_tx(&TxInput { ty: "ingreso".into(), amount_cents: cents, category_id, note: cat.into(), account: "Banco".into(), date: date.into(), tags: String::new(), source: source.into(), ..Default::default() }).unwrap()
    }

    /// Una nómina nunca cambia un ingreso que no es el suyo.
    #[test]
    fn no_pisa_otros_ingresos() {
        let mut c = Core::new(crate::db::new_memory().unwrap());
        let amount = |c: &Core, id: i64| c.transaction(id).unwrap().amount_cents;
        // Paga extra con una venta de segunda mano apuntada en «Extra».
        let sale = income(&mut c, "Extra", 12000, "2026-06-10", "");
        let mut extra = draft(130000, "2026-06");
        extra.kind = "extra".into();
        c.save_payslip(None, &extra, "tabla", "Banco", LinkTo::Auto).unwrap();
        assert_eq!(amount(&c, sale), 12000);
        // Dos empresas el mismo mes: la segunda no toca el ingreso de la primera.
        let first = income(&mut c, "Nómina", 150000, "2026-07-31", "");
        let mut b = draft(90000, "2026-07");
        b.employer = "Otra Empresa SL".into();
        c.save_payslip(None, &b, "tabla", "Banco", LinkTo::Auto).unwrap();
        assert_eq!(amount(&c, first), 150000);
        let a = c.save_payslip(None, &draft(149900, "2026-07"), "tabla", "Banco", LinkTo::Auto).unwrap();
        assert_eq!(c.payslip(a).unwrap().tx_id, Some(first));
        // Cobrada el día 1 del mes siguiente: es ese ingreso, no se duplica.
        let next = income(&mut c, "Nómina", 151000, "2026-09-01", "");
        let id = c.save_payslip(None, &draft(151000, "2026-08"), "tabla", "Banco", LinkTo::Auto).unwrap();
        assert_eq!(c.payslip(id).unwrap().tx_id, Some(next));
        let n: i64 = c.conn.query_row("SELECT COUNT(*) FROM transactions", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 5, "venta, extra, dos de julio y la de septiembre");
    }

    /// Apuntada a mano con un importe aproximado: no se toca, pero se avisa.
    #[test]
    fn avisa_si_hay_un_ingreso_parecido() {
        let mut c = Core::new(crate::db::new_memory().unwrap());
        let t = income(&mut c, "Nómina", 185000, "2026-07-31", "");
        let d = draft(197000, "2026-07");
        assert!(c.payslip_match(None, &d).is_none());
        assert_eq!(c.payslip_similar(None, &d).map(|x| x.id), Some(t));
        assert!(c.payslip_similar(None, &draft(90000, "2026-07")).is_none(), "otro sueldo, no es ese");
        // La previsión de un recurrente sí se cuadra sola, sin preguntar.
        c.conn.execute("UPDATE transactions SET source = 'recurrente'", []).unwrap();
        assert_eq!(c.payslip_match(None, &d).map(|x| x.id), Some(t));
        assert!(c.payslip_similar(None, &d).is_none());
    }

    #[test]
    fn se_puede_elegir_el_ingreso() {
        let mut c = Core::new(crate::db::new_memory().unwrap());
        let t = income(&mut c, "Otros ingresos", 60000, "2026-05-28", "");
        assert!(c.payslip_match(None, &draft(100000, "2026-05")).is_none());
        let id = c.save_payslip(None, &draft(100000, "2026-05"), "manual", "Banco", LinkTo::Tx(t)).unwrap();
        assert_eq!((c.payslip(id).unwrap().tx_id, c.transaction(t).unwrap().amount_cents), (Some(t), 100000));
        // Ese ingreso ya tiene nómina: no se puede volver a elegir, y no queda nada a medias.
        let mut other = draft(100000, "2026-05");
        other.employer = "Otra Empresa SL".into();
        assert!(c.save_payslip(None, &other, "manual", "Banco", LinkTo::Tx(t)).is_err());
        assert_eq!(c.payslips().len(), 1);
        // La misma nómina otra vez: aviso en lugar de contarla doble.
        assert!(c.save_payslip(None, &draft(100000, "2026-05"), "manual", "Banco", LinkTo::Auto).is_err());
        assert!(c.save_payslip(Some(id), &draft(100500, "2026-05"), "manual", "Banco", LinkTo::Auto).is_ok());
        assert_eq!(c.transaction(t).unwrap().amount_cents, 100500);
    }

    #[test]
    fn meses_sin_trabajo_no_avisan() {
        let mut c = Core::new(crate::db::new_memory().unwrap());
        let nomina = c.resolve_category("Nómina", "ingreso");
        for d in ["2026-01-01", "2026-02-01"] {
            c.create_tx(&TxInput { ty: "ingreso".into(), amount_cents: 100000, category_id: nomina, note: "Nómina".into(), account: String::new(), date: d.into(), tags: String::new(), source: String::new(), ..Default::default() }).unwrap();
        }
        assert_eq!(c.payroll_alerts_months(&[]), vec!["2026-01".to_string(), "2026-02".to_string()]);
        c.set_payroll_month_ignored(&["2026-01".to_string()], true).unwrap();
        assert_eq!(c.payroll_alerts_months(&[]), vec!["2026-02".to_string()]);
        c.set_payroll_month_ignored(&["2026-01".to_string()], false).unwrap();
        assert_eq!(c.payroll_alerts_months(&[]).len(), 2);
    }

    #[test]
    fn cambios() {
        let mut a = Payslip { id: 1, d: draft(100000, "2026-01"), ..Default::default() };
        let mut b = Payslip { id: 2, d: draft(110000, "2026-02"), ..Default::default() };
        b.d.lines.push(Line { concept: "Plus".into(), amount_cents: 5000, ..Default::default() });
        a.d.irpf_pct = 10.0;
        b.d.irpf_pct = 12.0;
        let ch = changes(&a, &b);
        assert!(ch.iter().any(|c| c.starts_with("Concepto nuevo: Plus")), "{ch:?}");
        assert!(ch.iter().any(|c| c.starts_with("Salario Base:")), "{ch:?}");
        assert!(ch.iter().any(|c| c.starts_with("IRPF")), "{ch:?}");
    }
}
