//! Movimientos recurrentes: se materializan una vez por mes, en su día.

use rusqlite::{OptionalExtension, params};

use super::{Core, R, SqlErr, err};
use crate::util;

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[allow(dead_code)]
#[serde(default)]
pub struct Recurring {
    pub id: i64,
    /// "movimiento" | "traspaso" | "aportacion"
    pub kind: String,
    pub ty: String,
    pub amount_cents: i64,
    pub category_id: Option<i64>,
    pub note: String,
    pub account: String,
    pub day_of_month: i64,
    pub active: bool,
    pub start_month: String,
    pub last_applied: Option<String>,
    pub from_account: String,
    pub to_account: String,
    pub investment_id: Option<i64>,
    pub category_name: String,
    pub category_icon: String,
    pub investment_name: String,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Suggestion {
    pub note: String,
    pub category_id: Option<i64>,
    pub category_name: String,
    pub amount_cents: i64,
    pub months_seen: i64,
    pub typical_day: i64,
    /// Cuenta del último pago.
    pub account: String,
}

const SELECT: &str = "SELECT r.id, r.kind, r.type, r.amount_cents, r.category_id, r.note, r.account, r.day_of_month,
       r.active, r.start_month, r.last_applied, r.from_account, r.to_account, r.investment_id,
       COALESCE(c.name, ''), COALESCE(c.icon, ''), COALESCE(i.name, '')
  FROM recurring r LEFT JOIN categories c ON c.id = r.category_id LEFT JOIN investments i ON i.id = r.investment_id";

impl Core {
    pub fn recurring_list(&self) -> Vec<Recurring> {
        self.conn
            .prepare(&format!("{SELECT} ORDER BY r.active DESC, r.day_of_month, r.id"))
            .and_then(|mut st| {
                st.query_map([], |r| {
                    Ok(Recurring {
                        id: r.get(0)?,
                        kind: r.get(1)?,
                        ty: r.get(2)?,
                        amount_cents: r.get(3)?,
                        category_id: r.get(4)?,
                        note: r.get(5)?,
                        account: r.get(6)?,
                        day_of_month: r.get(7)?,
                        active: r.get::<_, i64>(8)? != 0,
                        start_month: r.get(9)?,
                        last_applied: r.get(10)?,
                        from_account: r.get(11)?,
                        to_account: r.get(12)?,
                        investment_id: r.get(13)?,
                        category_name: r.get(14)?,
                        category_icon: r.get(15)?,
                        investment_name: r.get(16)?,
                    })
                })
                .map(|it| it.flatten().collect())
            })
            .unwrap_or_default()
    }

    fn validate_recurring(&self, r: &Recurring) -> R<Recurring> {
        let mut v = r.clone();
        if !["movimiento", "traspaso", "aportacion"].contains(&v.kind.as_str()) {
            return err("Tipo de recurrente no válido");
        }
        if v.amount_cents <= 0 {
            return err("Importe no válido");
        }
        if !(1..=31).contains(&v.day_of_month) {
            return err("El día debe estar entre 1 y 31");
        }
        v.note = v.note.trim().to_string();
        let clean = |s: &str| -> String { s.trim().chars().take(60).collect() };
        match v.kind.as_str() {
            "movimiento" => {
                if v.ty != "gasto" && v.ty != "ingreso" {
                    return err("El tipo debe ser gasto o ingreso");
                }
                v.category_id = self.valid_category_pub(v.category_id, &v.ty);
                v.account = clean(&v.account);
                if v.account.is_empty() {
                    return err("Elige la cuenta del movimiento recurrente");
                }
                v.from_account.clear();
                v.to_account.clear();
                v.investment_id = None;
            }
            "traspaso" => {
                v.ty = "gasto".into();
                v.from_account = clean(&v.from_account);
                v.to_account = clean(&v.to_account);
                if v.from_account.is_empty() || v.to_account.is_empty() {
                    return err("Faltan las cuentas de origen y destino");
                }
                if v.from_account.eq_ignore_ascii_case(&v.to_account) {
                    return err("Origen y destino no pueden ser la misma cuenta");
                }
                v.category_id = None;
                v.account.clear();
                v.investment_id = None;
            }
            _ => {
                v.ty = "gasto".into();
                let ok = self
                    .conn
                    .query_row("SELECT id FROM investments WHERE id = ? AND archived = 0", [v.investment_id.unwrap_or(0)], |r| {
                        r.get::<_, i64>(0)
                    })
                    .optional()
                    .ok()
                    .flatten();
                if ok.is_none() {
                    return err("Elige una inversión válida");
                }
                v.from_account = clean(&v.from_account);
                v.category_id = None;
                v.account.clear();
                v.to_account.clear();
            }
        }
        Ok(v)
    }

    pub fn valid_category_pub(&self, id: Option<i64>, ty: &str) -> Option<i64> {
        match id {
            Some(id) => self
                .conn
                .query_row("SELECT id FROM categories WHERE id = ? AND type = ?", params![id, ty], |r| r.get(0))
                .optional()
                .ok()
                .flatten()
                .or_else(|| self.resolve_category("", ty)),
            None => self.resolve_category("", ty),
        }
    }

    /// ¿Está ya apuntado este mes, a mano, lo mismo que crearía la regla?
    fn already_this_month(&self, r: &Recurring) -> bool {
        let month = format!("{}%", util::current_month());
        let one = |sql: &str, ps: &[&dyn rusqlite::ToSql]| self.conn.query_row(sql, ps, |_| Ok(())).optional().ok().flatten().is_some();
        match r.kind.as_str() {
            "traspaso" => one(
                "SELECT 1 FROM transfers WHERE date LIKE ? AND amount_cents = ? AND from_account = ? COLLATE NOCASE AND to_account = ? COLLATE NOCASE LIMIT 1",
                &[&month, &r.amount_cents, &r.from_account.trim(), &r.to_account.trim()],
            ),
            "aportacion" => one(
                "SELECT 1 FROM investment_ops WHERE date LIKE ? AND amount_cents = ? AND investment_id = ? AND (type = 'compra' OR auto = 1) LIMIT 1",
                &[&month, &r.amount_cents, &r.investment_id.unwrap_or(0)],
            ),
            _ if r.note.trim().is_empty() => one(
                "SELECT 1 FROM transactions WHERE date LIKE ? AND amount_cents = ? AND type = ? AND note = '' AND category_id IS ? AND account = ? COLLATE NOCASE LIMIT 1",
                &[&month, &r.amount_cents, &r.ty, &r.category_id, &r.account.trim()],
            ),
            _ => one(
                "SELECT 1 FROM transactions WHERE date LIKE ? AND amount_cents = ? AND type = ? AND fz_fold(trim(note)) = ? LIMIT 1",
                &[&month, &r.amount_cents, &r.ty, &util::fold(r.note.trim())],
            ),
        }
    }

    /// Qué pasará al guardar la regla con lo de este mes (para el formulario).
    pub fn recurring_hint(&self, id: Option<i64>, r: &Recurring) -> Option<String> {
        let r = &self.validate_recurring(r).ok().filter(|r| r.active)?;
        let now = util::current_month();
        let due = |m: &str| format!("{m}-{:02}", r.day_of_month.min(util::days_in_month(m) as i64));
        let next = util::date_label(&due(&util::add_months(&now, 1)));
        let passed = due(&now) <= util::today_str();
        let old = id.and_then(|id| self.recurring_list().into_iter().find(|x| x.id == id));
        match old {
            None if self.already_this_month(r) => Some(format!("Este mes ya está apuntado: el siguiente se creará el {next}.")),
            None if passed => Some(format!("El día {} ya ha llegado: el de este mes se apunta al guardar.", r.day_of_month)),
            None => None,
            Some(o) if !o.active => Some("Al reanudar no se apuntan los meses que estuvo en pausa.".into()),
            Some(o) if passed && o.last_applied.as_deref().is_none_or(|m| m < now.as_str()) => Some("El de este mes se apunta al guardar.".into()),
            Some(_) => None,
        }
    }

    /// Cuándo se apuntaría la primera aportación de una inversión nueva.
    pub fn plan_hint(day_of_month: i64) -> Option<String> {
        if !(1..=31).contains(&day_of_month) {
            return None;
        }
        let now = util::current_month();
        let due = |m: &str| format!("{m}-{:02}", day_of_month.min(util::days_in_month(m) as i64));
        Some(if due(&now) <= util::today_str() {
            format!("La de este mes se apunta al guardar. La siguiente, el {}.", util::date_label(&due(&util::add_months(&now, 1))))
        } else {
            format!("La primera se apunta el {}.", util::date_label(&due(&now)))
        })
    }

    /// Al reanudar, lo que venció durante la pausa no se apunta de golpe.
    fn skip_paused(&mut self, id: i64, day_of_month: i64) -> R<()> {
        let now = util::current_month();
        let today = util::today_str();
        let due = format!("{now}-{:02}", day_of_month.min(util::days_in_month(&now) as i64));
        let mark = if due < today { now } else { util::add_months(&now, -1) };
        self.conn
            .execute("UPDATE recurring SET last_applied = ?1 WHERE id = ?2 AND (last_applied IS NULL OR last_applied < ?1)", params![mark, id])
            .e()?;
        Ok(())
    }

    fn is_active(&self, id: i64) -> bool {
        self.conn.query_row("SELECT active FROM recurring WHERE id = ?", [id], |r| r.get::<_, i64>(0)).unwrap_or(1) != 0
    }

    pub fn save_recurring(&mut self, id: Option<i64>, r: &Recurring) -> R<i64> {
        let v = self.validate_recurring(r)?;
        let rid = match id {
            None => {
                let last_applied = self.already_this_month(&v).then(util::current_month);
                self.conn
                    .execute(
                        "INSERT INTO recurring (kind, type, amount_cents, category_id, note, account, day_of_month, start_month,
                                                from_account, to_account, investment_id, last_applied)
                         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                        params![
                            v.kind, v.ty, v.amount_cents, v.category_id, v.note, v.account, v.day_of_month,
                            util::current_month(), v.from_account, v.to_account, v.investment_id, last_applied
                        ],
                    )
                    .e()?;
                self.conn.last_insert_rowid()
            }
            Some(id) => {
                if v.active && !self.is_active(id) {
                    self.skip_paused(id, v.day_of_month)?;
                }
                self.conn
                    .execute(
                        "UPDATE recurring SET kind = ?, type = ?, amount_cents = ?, category_id = ?, note = ?, account = ?,
                           day_of_month = ?, active = ?, from_account = ?, to_account = ?, investment_id = ? WHERE id = ?",
                        params![
                            v.kind, v.ty, v.amount_cents, v.category_id, v.note, v.account, v.day_of_month, v.active as i64,
                            v.from_account, v.to_account, v.investment_id, id
                        ],
                    )
                    .e()?;
                id
            }
        };
        self.touch();
        self.apply_pending();
        Ok(rid)
    }

    pub fn set_recurring_active(&mut self, id: i64, active: bool) -> R<()> {
        if active && !self.is_active(id) {
            let day: i64 = self.conn.query_row("SELECT day_of_month FROM recurring WHERE id = ?", [id], |r| r.get(0)).e()?;
            self.skip_paused(id, day)?;
        }
        self.conn.execute("UPDATE recurring SET active = ? WHERE id = ?", params![active as i64, id]).e()?;
        self.touch();
        self.apply_pending();
        Ok(())
    }

    /// Borra la regla; los movimientos ya creados se conservan.
    pub fn delete_recurring(&mut self, id: i64) -> R<()> {
        self.conn.execute("DELETE FROM recurring WHERE id = ?", [id]).e()?;
        self.touch();
        Ok(())
    }

    /// Precio EUR/ud sin salir a internet: el manual o el último descargado.
    pub fn cached_price_eur(&self, inv_id: i64) -> Option<f64> {
        let (provider, symbol, manual): (String, String, Option<f64>) =
            self.conn.query_row("SELECT provider, symbol, manual_price FROM investments WHERE id = ?", [inv_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).ok()?;
        if provider == "manual" {
            return manual;
        }
        let key = format!("{provider}:{}", symbol.to_lowercase());
        self.conn.query_row("SELECT price FROM price_cache WHERE key = ?", [key], |r| r.get(0)).optional().ok().flatten()
    }

    fn invest_category(&self) -> Option<i64> {
        let q = |n: &str| -> Option<i64> {
            self.conn
                .query_row("SELECT id FROM categories WHERE name = ? COLLATE NOCASE AND type = 'gasto'", [n], |r| r.get(0))
                .optional()
                .ok()
                .flatten()
        };
        q("Inversiones").or_else(|| q("Otros"))
    }

    /// Materializa recurrentes pendientes y luego intereses de meses cerrados.
    pub fn apply_pending(&mut self) -> usize {
        let a = self.apply_recurring();
        self.settle_contributions();
        let b = self.apply_interest();
        a + b
    }

    fn apply_recurring(&mut self) -> usize {
        let rules: Vec<Recurring> = self.recurring_list().into_iter().filter(|r| r.active).collect();
        if rules.is_empty() {
            return 0;
        }
        let today = util::today();
        let now_month = util::current_month();
        let today_day = today.format("%d").to_string().parse::<i64>().unwrap_or(1);
        let mut created = 0;
        for rule in rules {
            let mut month = match &rule.last_applied {
                Some(m) => util::add_months(m, 1),
                None => rule.start_month.clone(),
            };
            while month <= now_month {
                let day = rule.day_of_month.min(util::days_in_month(&month) as i64);
                if month == now_month && today_day < day {
                    break;
                }
                let date = format!("{month}-{day:02}");
                // El apunte y la marca de «hecho», juntos o ninguno.
                let done = self.atomic(|core| {
                    let ok = core.post_recurring(&rule, &date)?;
                    if ok {
                        core.conn.execute("UPDATE recurring SET last_applied = ? WHERE id = ?", params![month, rule.id]).e()?;
                    }
                    Ok(ok)
                });
                if done != Ok(true) {
                    break;
                }
                created += 1;
                month = util::add_months(&month, 1);
            }
        }
        if created > 0 {
            self.touch();
        }
        created
    }

    /// Crea el apunte de una regla en una fecha. `false` si la regla ya no vale
    /// (su inversión se borró) y queda en pausa.
    fn post_recurring(&mut self, rule: &Recurring, date: &str) -> R<bool> {
        match rule.kind.as_str() {
            "traspaso" => {
                self.conn
                    .execute(
                        "INSERT INTO transfers (amount_cents, from_account, to_account, note, date) VALUES (?, ?, ?, ?, ?)",
                        params![rule.amount_cents, rule.from_account, rule.to_account, rule.note, date],
                    )
                    .e()?;
            }
            "aportacion" => {
                let inv_id = rule.investment_id.unwrap_or(0);
                let inv_name: Option<String> =
                    self.conn.query_row("SELECT name FROM investments WHERE id = ? AND archived = 0", [inv_id], |r| r.get(0)).optional().e()?;
                let Some(inv_name) = inv_name else {
                    self.conn.execute("UPDATE recurring SET active = 0 WHERE id = ?", [rule.id]).e()?;
                    return Ok(false);
                };
                self.ensure_ops(inv_id)?;
                // Queda «en curso», con lo invertido y sin unidades, hasta que
                // se sepa el precio (`settle_contributions`).
                self.conn
                    .execute(
                        "INSERT INTO investment_ops (investment_id, type, units, amount_cents, date, auto) VALUES (?, 'ajuste', 0, ?, ?, 1)",
                        params![inv_id, rule.amount_cents, date],
                    )
                    .e()?;
                self.sync_from_ops(inv_id)?;
                if !rule.from_account.is_empty() {
                    let note = if rule.note.is_empty() { format!("Aportación {inv_name}") } else { rule.note.clone() };
                    self.conn
                        .execute(
                            "INSERT INTO transactions (type, amount_cents, category_id, note, account, date, source)
                             VALUES ('gasto', ?, ?, ?, ?, ?, 'recurrente')",
                            params![rule.amount_cents, self.invest_category(), note, rule.from_account, date],
                        )
                        .e()?;
                }
            }
            _ => {
                self.conn
                    .execute(
                        "INSERT INTO transactions (type, amount_cents, category_id, note, account, date, source)
                         VALUES (?, ?, ?, ?, ?, ?, 'recurrente')",
                        params![rule.ty, rule.amount_cents, rule.category_id, rule.note, rule.account, date],
                    )
                    .e()?;
            }
        }
        Ok(true)
    }

    /// Pagos repetidos (misma nota, categoría e importe en 3+ de los últimos 5
    /// meses) que aún no son recurrentes: probables suscripciones.
    pub fn recurring_suggestions(&self) -> Vec<Suggestion> {
        let from = format!("{}-01", util::add_months(&util::current_month(), -4));
        let rows: Vec<Suggestion> = self
            .conn
            .prepare(
                "SELECT MIN(t.note), t.category_id, COALESCE(c.name, ''), t.amount_cents,
                        COUNT(DISTINCT strftime('%Y-%m', t.date)) AS months_seen,
                        CAST(ROUND(AVG(CAST(strftime('%d', t.date) AS INTEGER))) AS INTEGER),
                        (SELECT u.account FROM transactions u WHERE u.type = 'gasto' AND u.amount_cents = t.amount_cents
                           AND u.category_id IS t.category_id AND LOWER(TRIM(u.note)) = LOWER(TRIM(t.note)) ORDER BY u.date DESC, u.id DESC LIMIT 1)
                 FROM transactions t LEFT JOIN categories c ON c.id = t.category_id
                 WHERE t.type = 'gasto' AND t.source != 'recurrente' AND t.note != '' AND t.date >= ?
                 GROUP BY LOWER(TRIM(t.note)), t.category_id, t.amount_cents
                 HAVING months_seen >= 3
                 ORDER BY months_seen DESC, t.amount_cents DESC LIMIT 10",
            )
            .and_then(|mut st| {
                st.query_map([from], |r| {
                    Ok(Suggestion {
                        note: r.get(0)?,
                        category_id: r.get(1)?,
                        category_name: r.get(2)?,
                        amount_cents: r.get(3)?,
                        months_seen: r.get(4)?,
                        typical_day: r.get(5)?,
                        account: r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                    })
                })
                .map(|it| it.flatten().collect())
            })
            .unwrap_or_default();
        let covered: Vec<(i64, String)> = self
            .recurring_list()
            .into_iter()
            .filter(|r| r.active)
            .map(|r| (r.amount_cents, r.note.trim().to_lowercase()))
            .collect();
        rows.into_iter().filter(|s| !covered.contains(&(s.amount_cents, s.note.trim().to_lowercase()))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_core;
    use super::*;

    fn rule(note: &str, cents: i64, day: i64) -> Recurring {
        Recurring { kind: "movimiento".into(), ty: "gasto".into(), amount_cents: cents, note: note.into(), account: "Tarjeta".into(), day_of_month: day, active: true, ..Default::default() }
    }

    fn count(c: &Core) -> i64 {
        c.conn.query_row("SELECT COUNT(*) FROM transactions", [], |r| r.get(0)).unwrap()
    }

    /// Una regla parada medio año no crea seis movimientos al reanudarla.
    #[test]
    fn reanudar_no_apunta_lo_de_la_pausa() {
        for by_form in [false, true] {
            let mut c = test_core();
            // Día 1: el de este mes ya venció (o vence hoy).
            let id = c.save_recurring(None, &rule("Gimnasio", 3000, 1)).unwrap();
            c.conn.execute("DELETE FROM transactions", []).unwrap();
            c.set_recurring_active(id, false).unwrap();
            c.conn.execute("UPDATE recurring SET start_month = ?1, last_applied = ?1", [util::add_months(&util::current_month(), -6)]).unwrap();
            if by_form {
                c.save_recurring(Some(id), &rule("Gimnasio", 3000, 1)).unwrap();
            } else {
                c.set_recurring_active(id, true).unwrap();
            }
            let expected = if util::today_str().ends_with("-01") { 1 } else { 0 };
            assert_eq!(count(&c), expected);
            let last = c.recurring_list()[0].last_applied.clone().unwrap();
            assert_eq!(last, util::current_month());
            // Pausar y reanudar el mismo mes no repite nada.
            c.set_recurring_active(id, false).unwrap();
            c.set_recurring_active(id, true).unwrap();
            assert_eq!(count(&c), expected);
        }
    }

    /// «Hacer recurrente» sobre algo ya pagado este mes empieza el siguiente.
    #[test]
    fn no_duplica_lo_ya_apuntado_este_mes() {
        let mut c = test_core();
        c.create_tx(&super::super::TxInput { ty: "gasto".into(), amount_cents: 1099, note: "Música".into(), account: "Tarjeta".into(), ..Default::default() }).unwrap();
        assert!(c.recurring_hint(None, &rule("musica", 1099, 1)).unwrap().contains("ya está apuntado"));
        c.save_recurring(None, &rule("musica", 1099, 1)).unwrap();
        assert_eq!(count(&c), 1);
        // Otro importe sí se apunta.
        c.save_recurring(None, &rule("musica", 1299, 1)).unwrap();
        assert_eq!(count(&c), 2);
    }

    /// Aportaciones: sin precio no se pierde lo invertido; con precios
    /// guardados, cada mes usa el suyo.
    #[test]
    fn aportaciones_con_el_precio_de_su_dia() {
        let mut c = test_core();
        let id = c.save_investment(None, "Fondo", "yahoo", "FND.DE", 1.0, 0, None).unwrap();
        c.conn.execute("UPDATE investment_ops SET date = '2020-01-01'", []).unwrap();
        let r = Recurring { kind: "aportacion".into(), ty: "gasto".into(), amount_cents: 10000, day_of_month: 1, investment_id: Some(id), active: true, ..Default::default() };
        let rid = c.save_recurring(None, &r).unwrap();
        let rep = c.replay_ops(id).unwrap();
        assert_eq!((rep.units, rep.cost_cents), (1.0, 10000));
        assert_eq!(c.portfolio().cost_cents, 10000);
        // Dos meses atrasados con precios distintos.
        let now = util::current_month();
        let (m1, m2) = (util::add_months(&now, -2), util::add_months(&now, -1));
        c.conn.execute("DELETE FROM investment_ops WHERE type = 'ajuste'", []).unwrap();
        c.conn.execute("INSERT INTO investment_prices (investment_id, date, price) VALUES (?1, ?2 || '-01', 50), (?1, ?3 || '-01', 100)", params![id, m1, m2]).unwrap();
        c.conn.execute("UPDATE recurring SET start_month = ?1, last_applied = ?2 WHERE id = ?3", params![m1, util::add_months(&m1, -1), rid]).unwrap();
        c.apply_pending();
        let rep = c.replay_ops(id).unwrap();
        let bought: Vec<f64> = rep.ops.iter().skip(1).take(2).map(|o| o.units).collect();
        assert_eq!(bought, vec![2.0, 1.0]);
        assert_eq!(rep.cost_cents, 30000);
    }

    #[test]
    fn materializa_una_vez_por_mes() {
        let mut c = test_core();
        let r = Recurring {
            kind: "movimiento".into(),
            ty: "gasto".into(),
            amount_cents: 999,
            note: "Spotify".into(),
            account: "Tarjeta".into(),
            day_of_month: 1,
            active: true,
            ..Default::default()
        };
        c.save_recurring(None, &r).unwrap();
        // Forzar el inicio tres meses atrás.
        let start = util::add_months(&util::current_month(), -3);
        c.conn.execute("UPDATE recurring SET start_month = ?, last_applied = NULL", [&start]).unwrap();
        c.conn.execute("DELETE FROM transactions", []).unwrap();
        c.apply_pending();
        let n: i64 = c.conn.query_row("SELECT COUNT(*) FROM transactions WHERE source = 'recurrente'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 4);
        c.apply_pending();
        let n2: i64 = c.conn.query_row("SELECT COUNT(*) FROM transactions WHERE source = 'recurrente'", [], |r| r.get(0)).unwrap();
        assert_eq!(n2, 4);
    }
}
