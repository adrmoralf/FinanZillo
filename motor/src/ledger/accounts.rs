//! Cuentas: saldo = saldo inicial (a una fecha) + movimientos + transferencias.
//!
//! Cuentas con TAE: el interés se simula día a día (compuesto diario sobre el
//! saldo real del día anterior). Cada mes cerrado se apunta como ingreso en
//! «Intereses» el último día del mes; en esos meses ya no se simula: cuenta el
//! movimiento, que se puede editar para cuadrarlo con el banco. Borrarlo no lo
//! recrea (lo marca `interest_postings`).
//!
//! El interés va neto: los bancos en España descuentan un 19 % antes de
//! abonarlo. La TAE puede cambiar con el tiempo (`account_rates`).

use std::collections::{HashMap, HashSet};

use chrono::{Duration, NaiveDate};
use rusqlite::{OptionalExtension, params};

use super::{Core, R, SqlErr, err};
use crate::util;

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Account {
    pub name: String,
    pub opening_cents: i64,
    pub opening_date: String,
    /// TAE vigente hoy.
    pub apy: f64,
    /// % que retiene el banco de los intereses.
    pub withholding: f64,
    pub sort_order: i64,
    /// Saldo a día de hoy.
    pub current_cents: i64,
    /// Movimientos ya apuntados con fecha futura (no están en el saldo).
    pub future_cents: i64,
    /// Interés estimado del mes en curso, aún sin apuntar.
    pub interest_cents: i64,
    /// true si tiene saldo inicial guardado (si no, solo existe por sus movimientos).
    pub stored: bool,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct NetPoint {
    pub date: String,
    pub accounts_cents: i64,
    pub investments_cents: i64,
}

impl NetPoint {
    pub fn total(&self) -> i64 {
        self.accounts_cents + self.investments_cents
    }
}

fn next_day(d: &str) -> String {
    util::parse_date(d).map(|nd| util::fmt_date(nd + Duration::days(1))).unwrap_or_else(|| d.to_string())
}

/// Interés de un día (tanto por uno) para una TAE con capitalización diaria.
pub fn daily_rate(apy: f64) -> f64 {
    (1.0 + apy / 100.0).powf(1.0 / 365.0) - 1.0
}

/// TIN equivalente (%) a una TAE con abono diario: 3,51 % TAE → 3,45 % TIN.
pub fn nominal_rate(apy: f64) -> f64 {
    daily_rate(apy) * 365.0 * 100.0
}

/// TAE que rige un día: la última que empezó; antes de la primera, la primera.
fn rate_on(rates: &[(String, f64)], day: &str) -> f64 {
    rates.iter().rev().find(|(from, _)| from.as_str() <= day).or(rates.first()).map(|r| r.1).unwrap_or(0.0)
}

impl Core {
    /// Cambios de TAE guardados, del más antiguo al más reciente.
    pub fn account_rates(&self, name: &str) -> Vec<(String, f64)> {
        self.conn
            .prepare("SELECT from_date, apy FROM account_rates WHERE account = ? COLLATE NOCASE ORDER BY from_date")
            .and_then(|mut st| st.query_map([name], |r| Ok((r.get(0)?, r.get(1)?))).map(|it| it.flatten().collect()))
            .unwrap_or_default()
    }

    /// Cambios de TAE, o la TAE única de la cuenta si no los hay.
    fn rates_or(&self, name: &str, opening: &str, apy: f64) -> Vec<(String, f64)> {
        let r = self.account_rates(name);
        if r.is_empty() { vec![(opening.to_string(), apy)] } else { r }
    }

    fn withholding(&self, name: &str) -> f64 {
        self.conn
            .query_row("SELECT withholding FROM account_balances WHERE name = ? COLLATE NOCASE", [name], |r| r.get(0))
            .unwrap_or(19.0)
    }

    fn account_nets(&self, name: &str, opening: &str, until: &str) -> i64 {
        let tx: i64 = self
            .conn
            .query_row(
                "SELECT COALESCE(SUM(CASE WHEN type = 'ingreso' THEN amount_cents ELSE -amount_cents END), 0)
                 FROM transactions WHERE account = ? COLLATE NOCASE AND date >= ? AND date <= ?",
                params![name, opening, until],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let tr: i64 = self
            .conn
            .query_row(
                "SELECT COALESCE(SUM(CASE WHEN to_account = ?1 COLLATE NOCASE THEN amount_cents ELSE 0 END), 0)
                      - COALESCE(SUM(CASE WHEN from_account = ?1 COLLATE NOCASE THEN amount_cents ELSE 0 END), 0)
                 FROM transfers WHERE date >= ?2 AND date <= ?3
                   AND (to_account = ?1 COLLATE NOCASE OR from_account = ?1 COLLATE NOCASE)",
                params![name, opening, until],
                |r| r.get(0),
            )
            .unwrap_or(0);
        tx + tr
    }

    fn posted_months(&self, name: &str) -> HashSet<String> {
        self.conn
            .prepare("SELECT month FROM interest_postings WHERE account = ? COLLATE NOCASE")
            .and_then(|mut st| st.query_map([name], |r| r.get::<_, String>(0)).map(|it| it.filter_map(Result::ok).collect()))
            .unwrap_or_default()
    }

    /// Movimientos netos por día de una cuenta entre dos fechas.
    fn per_day(&self, name: &str, opening: &str, end: &str) -> HashMap<String, i64> {
        let mut m: HashMap<String, i64> = HashMap::new();
        let q1 = "SELECT date, SUM(CASE WHEN type = 'ingreso' THEN amount_cents ELSE -amount_cents END)
                  FROM transactions WHERE account = ? COLLATE NOCASE AND date >= ? AND date <= ? GROUP BY date";
        let q2 = "SELECT date, SUM(CASE WHEN to_account = ?1 COLLATE NOCASE THEN amount_cents ELSE -amount_cents END)
                  FROM transfers WHERE date >= ?2 AND date <= ?3
                    AND (to_account = ?1 COLLATE NOCASE OR from_account = ?1 COLLATE NOCASE) GROUP BY date";
        for q in [q1, q2] {
            if let Ok(mut st) = self.conn.prepare(q) {
                if let Ok(rows) = st.query_map(params![name, opening, end], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
                    for (d, v) in rows.flatten() {
                        *m.entry(d).or_insert(0) += v;
                    }
                }
            }
        }
        m
    }

    /// Simula una cuenta remunerada hasta `end`. Devuelve (saldo sin redondear, interés por mes).
    fn simulate(&self, name: &str, opening_cents: i64, opening: &str, end: &str, apy: f64) -> (f64, HashMap<String, f64>) {
        self.simulate_days(name, opening_cents, opening, end, apy, |_, _| {})
    }

    /// Como `simulate`, avisando del saldo al cierre de cada día.
    fn simulate_days(&self, name: &str, opening_cents: i64, opening: &str, end: &str, apy: f64, mut each: impl FnMut(&str, f64)) -> (f64, HashMap<String, f64>) {
        let rates: Vec<(String, f64)> = self.rates_or(name, opening, apy);
        let net = 1.0 - self.withholding(name) / 100.0;
        let posted = self.posted_months(name);
        let per_day = self.per_day(name, opening, end);
        let mut bal = opening_cents as f64 + *per_day.get(opening).unwrap_or(&0) as f64;
        let mut accrued: HashMap<String, f64> = HashMap::new();
        each(opening, bal);
        let (Some(mut cur), Some(endd)) = (util::parse_date(opening), util::parse_date(end)) else {
            return (bal, accrued);
        };
        while cur < endd {
            cur += Duration::days(1);
            let day = util::fmt_date(cur);
            let month = day[0..7].to_string();
            if !posted.contains(&month) {
                let i = bal.max(0.0) * daily_rate(rate_on(&rates, &day)) * net;
                bal += i;
                *accrued.entry(month).or_insert(0.0) += i;
            }
            bal += *per_day.get(&day).unwrap_or(&0) as f64;
            each(&day, bal);
        }
        (bal, accrued)
    }

    /// Saldo de una cuenta en cada fecha de `dates` (en orden), de una pasada.
    /// `None` antes de su saldo inicial.
    fn balance_series(&self, a: &Account, dates: &[String]) -> Vec<Option<i64>> {
        let Some(end) = dates.last() else { return vec![] };
        let opening = a.opening_date.as_str();
        let rates = self.rates_or(&a.name, opening, a.apy);
        let per_day = self.per_day(&a.name, opening, end);
        if rates.iter().all(|r| r.1 <= 0.0) {
            let mut days: Vec<(&String, &i64)> = per_day.iter().collect();
            days.sort();
            let (mut i, mut bal) = (0, a.opening_cents);
            return dates
                .iter()
                .map(|d| {
                    while i < days.len() && days[i].0 <= d {
                        bal += days[i].1;
                        i += 1;
                    }
                    (d.as_str() >= opening).then_some(bal)
                })
                .collect();
        }
        let mut out = vec![None; dates.len()];
        let mut i = dates.partition_point(|d| d.as_str() < opening);
        self.simulate_days(&a.name, a.opening_cents, opening, end, a.apy, |day, bal| {
            while i < dates.len() && dates[i] == day {
                out[i] = Some(bal.round() as i64);
                i += 1;
            }
        });
        out
    }

    /// Saldo de una cuenta a una fecha (None = todo lo apuntado, incluido lo futuro).
    pub fn account_balance(&self, name: &str, opening_cents: i64, opening: &str, until: Option<&str>, apy: f64) -> i64 {
        let until_s = until.unwrap_or("9999-12-31");
        let end = until.map(str::to_string).unwrap_or_else(util::today_str);
        if end.as_str() <= opening || self.rates_or(name, opening, apy).iter().all(|r| r.1 <= 0.0) {
            return opening_cents + self.account_nets(name, opening, until_s);
        }
        let (bal, _) = self.simulate(name, opening_cents, opening, &end, apy);
        let future = if until_s > end.as_str() { self.account_nets(name, &next_day(&end), until_s) } else { 0 };
        bal.round() as i64 + future
    }

    fn interest_category(&self) -> Option<i64> {
        let q = |n: &str| -> Option<i64> {
            self.conn
                .query_row("SELECT id FROM categories WHERE name = ? COLLATE NOCASE AND type = 'ingreso'", [n], |r| r.get(0))
                .optional()
                .ok()
                .flatten()
        };
        q("Intereses").or_else(|| q("Otros ingresos"))
    }

    /// Apunta como ingreso el interés de cada mes cerrado (idempotente).
    pub fn apply_interest(&mut self) -> usize {
        let accs: Vec<(String, i64, String, f64)> = self
            .conn
            .prepare(
                "SELECT name, opening_cents, opening_date, apy FROM account_balances
                 WHERE apy > 0 OR name IN (SELECT account FROM account_rates WHERE apy > 0)",
            )
            .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|it| it.flatten().collect()))
            .unwrap_or_default();
        if accs.is_empty() {
            return 0;
        }
        let today = util::today_str();
        let mut created = 0;
        for (name, opening_cents, opening, apy) in accs {
            let posted = self.posted_months(&name);
            let rates = self.rates_or(&name, &opening, apy);
            let withholding = self.withholding(&name);
            let mut month = opening.get(0..7).unwrap_or("2000-01").to_string();
            while util::last_day_of_month(&month) <= today {
                let date = util::last_day_of_month(&month);
                if !posted.contains(&month) && date > opening {
                    let (_, accrued) = self.simulate(&name, opening_cents, &opening, &date, apy);
                    let cents = accrued.get(&month).copied().unwrap_or(0.0).round() as i64;
                    let tx_id: Option<i64> = if cents > 0 {
                        let note = format!("Intereses {name} ({}% TAE)", util::fmt_apy(rate_on(&rates, &date)));
                        let ok = self.conn.execute(
                            "INSERT INTO transactions (type, amount_cents, category_id, note, account, date, source)
                             VALUES ('ingreso', ?, ?, ?, ?, ?, 'intereses')",
                            params![cents, self.interest_category(), note, name, date],
                        );
                        if ok.is_err() {
                            break;
                        }
                        Some(self.conn.last_insert_rowid())
                    } else {
                        None
                    };
                    let _ = self.conn.execute(
                        "INSERT INTO interest_postings (account, month, transaction_id, amount_cents, withholding) VALUES (?, ?, ?, ?, ?)",
                        params![name, month, tx_id, cents, withholding],
                    );
                    created += 1;
                }
                month = util::add_months(&month, 1);
            }
        }
        if created > 0 {
            self.touch();
        }
        created
    }

    /// Rehace los intereses ya apuntados con la TAE y la retención actuales.
    /// Respeta los que se editaron (importe, fecha o cuenta) y los borrados.
    /// Devuelve (total antes, total después) de los meses rehechos.
    pub fn recompute_interest(&mut self, name: &str) -> R<(i64, i64)> {
        let rows: Vec<(String, i64, Option<i64>, String)> = self
            .conn
            .prepare(
                "SELECT p.month, t.id, t.category_id, t.date FROM interest_postings p JOIN transactions t ON t.id = p.transaction_id
                 WHERE p.account = ?1 COLLATE NOCASE AND t.account = ?1 COLLATE NOCASE AND t.source = 'intereses' AND t.amount_cents = p.amount_cents",
            )
            .and_then(|mut st| st.query_map([name], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|it| it.flatten().collect()))
            .e()?;
        let rows: Vec<_> = rows.into_iter().filter(|(m, _, _, d)| *d == util::last_day_of_month(m)).collect();
        let total = |c: &Core| -> i64 {
            rows.iter()
                .filter_map(|(m, ..)| {
                    c.conn
                        .query_row("SELECT amount_cents FROM interest_postings WHERE account = ? COLLATE NOCASE AND month = ?", params![name, m], |r| r.get::<_, i64>(0))
                        .ok()
                })
                .sum()
        };
        let before = total(self);
        let tx = self.conn.unchecked_transaction().e()?;
        for (month, id, ..) in &rows {
            tx.execute("DELETE FROM transactions WHERE id = ?", [id]).e()?;
            tx.execute("DELETE FROM interest_postings WHERE account = ? COLLATE NOCASE AND month = ?", params![name, month]).e()?;
        }
        tx.commit().e()?;
        self.apply_interest();
        // La categoría que tuviera cada apunte se conserva.
        for (month, _, cat, _) in &rows {
            self.conn
                .execute(
                    "UPDATE transactions SET category_id = ? WHERE id = (SELECT transaction_id FROM interest_postings WHERE account = ? COLLATE NOCASE AND month = ?)",
                    params![cat, name, month],
                )
                .e()?;
        }
        self.touch();
        Ok((before, total(self)))
    }

    /// Todas las cuentas: las guardadas y las que solo aparecen en movimientos.
    pub fn accounts(&self) -> Vec<Account> {
        let stored: Vec<(String, i64, String, f64, i64, f64)> = self
            .conn
            .prepare("SELECT name, opening_cents, opening_date, apy, sort_order, withholding FROM account_balances ORDER BY sort_order, name COLLATE NOCASE")
            .and_then(|mut st| {
                st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).map(|it| it.flatten().collect())
            })
            .unwrap_or_default();
        let used: Vec<String> = self
            .conn
            .prepare(
                "SELECT DISTINCT account FROM transactions WHERE account != ''
                 UNION SELECT DISTINCT from_account FROM transfers UNION SELECT DISTINCT to_account FROM transfers",
            )
            .and_then(|mut st| st.query_map([], |r| r.get::<_, String>(0)).map(|it| it.flatten().collect()))
            .unwrap_or_default();

        let mut out: Vec<Account> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let today = util::today_str();
        for (name, oc, od, apy, so, withholding) in stored {
            seen.insert(name.to_lowercase());
            let apy = rate_on(&self.rates_or(&name, &od, apy), &today);
            out.push(Account { name, opening_cents: oc, opening_date: od, apy, withholding, sort_order: so, stored: true, ..Default::default() });
        }
        for name in used {
            if !name.trim().is_empty() && seen.insert(name.to_lowercase()) {
                out.push(Account { name, opening_date: "1970-01-01".into(), sort_order: 9999, ..Default::default() });
            }
        }
        for a in &mut out {
            a.current_cents = self.account_balance(&a.name, a.opening_cents, &a.opening_date, Some(&today), a.apy);
            // Lo simulado y aún sin apuntar: saldo menos movimientos.
            a.interest_cents = a.current_cents - a.opening_cents - self.account_nets(&a.name, &a.opening_date, &today);
            a.future_cents = self.account_nets(&a.name, a.opening_date.as_str().max(&next_day(&today)), "9999-12-31");
        }
        out.sort_by(|a, b| a.sort_order.cmp(&b.sort_order).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        out
    }

    fn account_exists(&self, name: &str) -> bool {
        self.conn
            .query_row(
                "SELECT 1 FROM account_balances WHERE name = ?1 COLLATE NOCASE
                 UNION ALL SELECT 1 FROM transactions WHERE account = ?1 COLLATE NOCASE
                 UNION ALL SELECT 1 FROM transfers WHERE from_account = ?1 COLLATE NOCASE OR to_account = ?1 COLLATE NOCASE
                 LIMIT 1",
                [name],
                |_| Ok(()),
            )
            .optional()
            .ok()
            .flatten()
            .is_some()
    }

    /// Crea o actualiza el saldo inicial, la fecha y la TAE de una cuenta.
    pub fn save_account(&mut self, name: &str, opening_cents: i64, opening_date: &str, apy: f64) -> R<()> {
        self.save_account_rate(name, opening_cents, opening_date, apy, None, 19.0)
    }

    /// Como `save_account`, con la retención y, si la TAE cambió un día
    /// concreto, desde cuándo rige: los días anteriores conservan la suya.
    pub fn save_account_rate(&mut self, name: &str, opening_cents: i64, opening_date: &str, apy: f64, since: Option<&str>, withholding: f64) -> R<()> {
        let name: String = name.trim().chars().take(60).collect();
        if name.is_empty() {
            return err("Falta el nombre de la cuenta");
        }
        if !(0.0..=100.0).contains(&apy) || !apy.is_finite() {
            return err("TAE no válida (0-100)");
        }
        if !(0.0..100.0).contains(&withholding) {
            return err("Retención no válida (0-99)");
        }
        let date = if util::parse_date(opening_date).is_some() { opening_date.to_string() } else { util::today_str() };
        let old: Option<(String, f64)> = self
            .conn
            .query_row("SELECT opening_date, apy FROM account_balances WHERE name = ? COLLATE NOCASE", [&name], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
            .e()?;
        let rates = self.account_rates(&name);
        let since = since.filter(|s| util::parse_date(s).is_some());
        let today = util::today_str();
        let tx = self.conn.unchecked_transaction().e()?;
        let upsert = "INSERT INTO account_rates (account, from_date, apy) VALUES (?, ?, ?)
                      ON CONFLICT(account, from_date) DO UPDATE SET apy = excluded.apy";
        // El tramo que rige un día: el último que empezó, o el primero.
        let tranche = |day: &str| rates.iter().rev().find(|(from, _)| from.as_str() <= day).or(rates.first()).map(|r| r.0.clone());
        match since {
            Some(s) if s > date.as_str() => {
                if rates.is_empty() {
                    // Hasta ese día, la TAE que tenía (ninguna, si es nueva).
                    let (from, before) = old.clone().unwrap_or((date.clone(), 0.0));
                    tx.execute(upsert, params![name, if from.as_str() < s { from } else { date.clone() }, before]).e()?;
                }
                tx.execute(upsert, params![name, s, apy]).e()?;
            }
            // «Desde el principio»: se corrige la TAE del primer tramo.
            Some(s) => {
                if let Some(from) = tranche(s) {
                    tx.execute(upsert, params![name, from, apy]).e()?;
                }
            }
            // Sin fecha de cambio: solo el tramo de hoy; los anteriores no se tocan.
            None => {
                if let Some(from) = tranche(&today) {
                    tx.execute(upsert, params![name, from, apy]).e()?;
                }
            }
        }
        tx.execute(
            "INSERT INTO account_balances (name, opening_cents, opening_date, apy, withholding, sort_order)
             VALUES (?, ?, ?, ?, ?, COALESCE((SELECT MAX(sort_order)+1 FROM account_balances), 0))
             ON CONFLICT(name) DO UPDATE SET opening_cents = excluded.opening_cents,
               opening_date = excluded.opening_date, apy = excluded.apy, withholding = excluded.withholding",
            params![name, opening_cents, date, apy, withholding],
        )
        .e()?;
        tx.commit().e()?;
        self.touch();
        self.apply_interest();
        Ok(())
    }

    /// Quita un cambio de TAE; si queda uno solo, pasa a ser la TAE de la cuenta.
    pub fn delete_account_rate(&mut self, name: &str, from_date: &str) -> R<()> {
        self.conn.execute("DELETE FROM account_rates WHERE account = ? COLLATE NOCASE AND from_date = ?", params![name, from_date]).e()?;
        let left = self.account_rates(name);
        if let [(_, apy)] = left.as_slice() {
            self.conn.execute("UPDATE account_balances SET apy = ? WHERE name = ? COLLATE NOCASE", params![apy, name]).e()?;
            self.conn.execute("DELETE FROM account_rates WHERE account = ? COLLATE NOCASE", [name]).e()?;
        }
        self.touch();
        Ok(())
    }

    /// Borra el saldo inicial guardado (la cuenta sigue si tiene movimientos).
    pub fn delete_account(&mut self, name: &str) -> R<()> {
        self.conn.execute("DELETE FROM account_balances WHERE name = ? COLLATE NOCASE", [name]).e()?;
        self.conn.execute("DELETE FROM account_rates WHERE account = ? COLLATE NOCASE", [name]).e()?;
        // Los meses sin apunte (o con el apunte borrado) se olvidan: si la cuenta
        // se vuelve a crear, sus intereses se calculan de nuevo.
        self.conn
            .execute(
                "DELETE FROM interest_postings WHERE account = ? COLLATE NOCASE
                   AND (transaction_id IS NULL OR transaction_id NOT IN (SELECT id FROM transactions))",
                [name],
            )
            .e()?;
        self.touch();
        Ok(())
    }

    pub fn reorder_accounts(&mut self, names: &[String]) -> R<()> {
        let tx = self.conn.unchecked_transaction().e()?;
        for (i, n) in names.iter().enumerate() {
            tx.execute(
                "INSERT INTO account_balances (name, opening_cents, opening_date, apy, sort_order) VALUES (?, 0, '1970-01-01', 0, ?)
                 ON CONFLICT(name) DO UPDATE SET sort_order = excluded.sort_order",
                params![n, i as i64],
            )
            .e()?;
        }
        tx.commit().e()?;
        self.touch();
        Ok(())
    }

    /// Renombra en todas las tablas, en una transacción. No fusiona cuentas.
    pub fn rename_account(&mut self, old: &str, new: &str) -> R<()> {
        let old = old.trim();
        let new: String = new.trim().chars().take(60).collect();
        if new.is_empty() {
            return err("El nuevo nombre no puede estar vacío");
        }
        if old == new {
            return err("El nombre nuevo es igual al actual");
        }
        if !self.account_exists(old) {
            return err("Cuenta no encontrada");
        }
        if !old.eq_ignore_ascii_case(&new) && self.account_exists(&new) {
            return err(format!("Ya existe una cuenta con el nombre «{new}»"));
        }
        let tx = self.conn.unchecked_transaction().e()?;
        if !old.eq_ignore_ascii_case(&new) {
            // Restos de una cuenta borrada que se llamaba así.
            tx.execute("DELETE FROM interest_postings WHERE account = ? COLLATE NOCASE", [&new]).e()?;
            tx.execute("DELETE FROM account_rates WHERE account = ? COLLATE NOCASE", [&new]).e()?;
        }
        let existing: Option<(i64, String, f64, i64, f64)> = tx
            .query_row(
                "SELECT opening_cents, opening_date, apy, sort_order, withholding FROM account_balances WHERE name = ? COLLATE NOCASE",
                [old],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()
            .e()?;
        if let Some((oc, od, apy, so, wh)) = existing {
            tx.execute("DELETE FROM account_balances WHERE name = ? COLLATE NOCASE", [old]).e()?;
            tx.execute(
                "INSERT INTO account_balances (name, opening_cents, opening_date, apy, sort_order, withholding) VALUES (?, ?, ?, ?, ?, ?)",
                params![new, oc, od, apy, so, wh],
            )
            .e()?;
        }
        for sql in [
            "UPDATE transactions SET account = ?1 WHERE account = ?2 COLLATE NOCASE",
            "UPDATE transfers SET from_account = ?1 WHERE from_account = ?2 COLLATE NOCASE",
            "UPDATE transfers SET to_account = ?1 WHERE to_account = ?2 COLLATE NOCASE",
            "UPDATE recurring SET account = ?1 WHERE account = ?2 COLLATE NOCASE",
            "UPDATE recurring SET from_account = ?1 WHERE from_account = ?2 COLLATE NOCASE",
            "UPDATE recurring SET to_account = ?1 WHERE to_account = ?2 COLLATE NOCASE",
            "UPDATE templates SET account = ?1 WHERE account = ?2 COLLATE NOCASE",
            "UPDATE account_rates SET account = ?1 WHERE account = ?2 COLLATE NOCASE",
            "UPDATE interest_postings SET account = ?1 WHERE account = ?2 COLLATE NOCASE",
            "UPDATE app_settings SET value = ?1 WHERE key = 'default_account' AND value = ?2 COLLATE NOCASE",
        ] {
            tx.execute(sql, params![new, old]).e()?;
        }
        tx.commit().e()?;
        self.touch();
        Ok(())
    }

    /// Cuadrar saldo: apunta un ajuste por la diferencia con el saldo real.
    pub fn reconcile(&mut self, name: &str, real_cents: i64) -> R<i64> {
        let acc = self.accounts().into_iter().find(|a| a.name.eq_ignore_ascii_case(name)).ok_or("Cuenta no encontrada")?;
        let diff = real_cents - acc.current_cents;
        if diff == 0 {
            return Ok(0);
        }
        let ty = if diff > 0 { "ingreso" } else { "gasto" };
        let cat = self.resolve_category("", ty);
        self.create_tx(&super::TxInput {
            ty: ty.into(),
            amount_cents: diff.abs(),
            category_id: cat,
            note: "Ajuste de saldo".into(),
            account: acc.name,
            date: util::today_str(),
            tags: String::new(),
            source: "ajuste".into(),
            ..Default::default()
        })?;
        Ok(diff)
    }

    /// Evolución del patrimonio: diaria (semanal si el rango pasa de ~400 días).
    pub fn networth(&self) -> Vec<NetPoint> {
        // Todas las cuentas, también las que no tienen saldo inicial.
        let accounts = self.accounts();
        // Antes de la primera compra no puede haber cartera: una foto anterior
        // es un dato erróneo (p. ej. tomada con un ticker mal puesto) y se ignora.
        let snaps: Vec<(String, i64)> = self
            .conn
            .prepare(
                "SELECT date, investments_cents FROM networth_snapshots
                 WHERE date >= COALESCE((SELECT MIN(date) FROM investment_ops), '0000-00-00') ORDER BY date",
            )
            .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|it| it.flatten().collect()))
            .unwrap_or_default();
        let today = util::today();
        let mut start = today;
        for a in &accounts {
            let from = if a.opening_date.starts_with("1970") { self.first_movement(&a.name) } else { Some(a.opening_date.clone()) };
            if let Some(d) = from.as_deref().and_then(util::parse_date) {
                start = start.min(d);
            }
        }
        if let Some((d, _)) = snaps.first() {
            if let Some(d) = util::parse_date(d) {
                start = start.min(d);
            }
        }
        let total_days = (today - start).num_days().max(1);
        let step = if total_days > 400 { 7 } else { 1 };
        let mut dates: Vec<NaiveDate> = Vec::new();
        let mut d = start;
        while d < today {
            dates.push(d);
            d += Duration::days(step);
        }
        dates.push(today);

        let dates: Vec<String> = dates.into_iter().map(util::fmt_date).collect();
        let mut out: Vec<NetPoint> = dates.iter().map(|d| NetPoint { date: d.clone(), accounts_cents: 0, investments_cents: 0 }).collect();
        for a in &accounts {
            for (p, bal) in out.iter_mut().zip(self.balance_series(a, &dates)) {
                p.accounts_cents += bal.unwrap_or(0);
            }
        }
        let mut snap_i = 0;
        let mut last_snap = 0;
        for p in &mut out {
            while snap_i < snaps.len() && snaps[snap_i].0 <= p.date {
                last_snap = snaps[snap_i].1;
                snap_i += 1;
            }
            p.investments_cents = last_snap;
        }
        // Hoy, lo mismo que se ve en Inversiones.
        if let Some(p) = out.last_mut() {
            p.investments_cents = self.portfolio().value_cents;
        }
        out
    }

    /// Movimientos y transferencias de una cuenta anteriores a una fecha: con
    /// el saldo inicial en ese día, no cuentan en el saldo.
    pub fn movements_before(&self, name: &str, date: &str) -> i64 {
        self.conn
            .query_row(
                "SELECT (SELECT COUNT(*) FROM transactions WHERE account = ?1 COLLATE NOCASE AND date < ?2)
                      + (SELECT COUNT(*) FROM transfers WHERE (from_account = ?1 COLLATE NOCASE OR to_account = ?1 COLLATE NOCASE) AND date < ?2)",
                params![name.trim(), date],
                |r| r.get(0),
            )
            .unwrap_or(0)
    }

    /// Fecha del primer movimiento o transferencia de una cuenta.
    pub fn first_movement(&self, name: &str) -> Option<String> {
        self.conn
            .query_row(
                "SELECT MIN(d) FROM (SELECT MIN(date) AS d FROM transactions WHERE account = ?1 COLLATE NOCASE
                   UNION ALL SELECT MIN(date) FROM transfers WHERE from_account = ?1 COLLATE NOCASE OR to_account = ?1 COLLATE NOCASE)",
                [name],
                |r| r.get(0),
            )
            .ok()
            .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{TxInput, test_core};

    #[test]
    fn tae_diaria_y_intereses_mensuales() {
        let mut c = test_core();
        // 10.000 € al 3 % TAE durante un año exacto → 10.300 €.
        c.conn
            .execute("INSERT INTO account_balances (name, opening_cents, opening_date, apy, withholding) VALUES ('A', 1000000, '2024-01-01', 3, 0)", [])
            .unwrap();
        let bal = c.account_balance("A", 1000000, "2024-01-01", Some("2024-12-31"), 3.0);
        // 2024 es bisiesto: 365 días de interés hasta el 31-12.
        assert_eq!(bal, 1030000);

        // Apuntar intereses no cambia el saldo (los meses apuntados ya no se simulan).
        let before = c.account_balance("A", 1000000, "2024-01-01", None, 3.0);
        let n = c.apply_interest();
        assert!(n >= 12);
        let after = c.account_balance("A", 1000000, "2024-01-01", None, 3.0);
        assert!((before - after).abs() <= n as i64, "{before} vs {after}");
        // Idempotente.
        assert_eq!(c.apply_interest(), 0);
    }

    #[test]
    fn interes_neto_como_lo_abona_el_banco() {
        // 3,51 % TAE con abono diario es un 3,45 % TIN.
        assert!((super::nominal_rate(3.51) - 3.45).abs() < 0.005);
        let mut c = test_core();
        c.save_account("R", 100000, "2024-06-16", 3.51).unwrap();
        // 1.000 € en 122 días: 11,60 € brutos, 9,38 € con el 19 % retenido a diario.
        assert_eq!(c.account_balance("R", 100000, "2024-06-16", Some("2024-06-30"), 3.51), 100107);
        let g = test_core();
        g.conn.execute("INSERT INTO account_balances (name, opening_cents, opening_date, apy, withholding) VALUES ('R', 100000, '2024-06-16', 3.51, 19)", []).unwrap();
        assert_eq!(g.account_balance("R", 100000, "2024-06-16", Some("2024-10-16"), 3.51), 100938);
        g.conn.execute("UPDATE account_balances SET withholding = 0", []).unwrap();
        assert_eq!(g.account_balance("R", 100000, "2024-06-16", Some("2024-10-16"), 3.51), 101160);
    }

    #[test]
    fn cambio_de_tae_y_recalculo() {
        let mut c = test_core();
        // Apuntes antiguos, en bruto (sin retención anotada).
        c.save_account_rate("R", 1000000, "2025-01-01", 3.0, None, 0.0).unwrap();
        c.conn.execute("UPDATE interest_postings SET withholding = NULL", []).unwrap();
        let month = |c: &super::Core, m: &str| -> i64 {
            c.conn.query_row("SELECT t.amount_cents FROM interest_postings p JOIN transactions t ON t.id = p.transaction_id WHERE p.month = ?", [m], |r| r.get(0)).unwrap()
        };
        let (jan, jul) = (month(&c, "2025-01"), month(&c, "2025-07"));
        // Febrero se cuadró a mano: no se toca.
        c.conn.execute("UPDATE transactions SET amount_cents = 1234 WHERE date = '2025-02-28'", []).unwrap();
        // Desde el 1 de julio baja al 1 %, y el banco retiene el 19 %.
        c.save_account_rate("R", 1000000, "2025-01-01", 1.0, Some("2025-07-01"), 19.0).unwrap();
        assert_eq!(c.account_rates("R"), vec![("2025-01-01".to_string(), 3.0), ("2025-07-01".to_string(), 1.0)]);
        assert_eq!(month(&c, "2025-01"), jan, "guardar no reescribe lo apuntado");
        let (before, after) = c.recompute_interest("R").unwrap();
        assert!(after < before);
        assert_eq!(month(&c, "2025-02"), 1234);
        assert!((month(&c, "2025-01") as f64 - jan as f64 * 0.81).abs() < 2.0);
        assert!((month(&c, "2025-07") as f64) < jul as f64 * 0.30, "julio ya va al 1 % neto");
        assert_eq!(c.accounts()[0].apy, 1.0);
        c.rename_account("R", "Remunerada").unwrap();
        assert_eq!(c.account_rates("Remunerada").len(), 2);
        c.delete_account_rate("Remunerada", "2025-07-01").unwrap();
        assert_eq!((c.accounts()[0].apy, c.account_rates("Remunerada").len()), (3.0, 0));
    }

    #[test]
    fn tae_nueva_no_se_aplica_hacia_atras() {
        let mut c = test_core();
        // Cuenta sin TAE a la que se le pone desde un día concreto.
        c.save_account("R", 1000000, "2025-01-01", 0.0).unwrap();
        c.save_account_rate("R", 1000000, "2025-01-01", 3.0, Some("2025-07-01"), 0.0).unwrap();
        assert_eq!(c.account_rates("R"), vec![("2025-01-01".to_string(), 0.0), ("2025-07-01".to_string(), 3.0)]);
        assert_eq!(c.account_balance("R", 1000000, "2025-01-01", Some("2025-06-30"), 3.0), 1000000);
        // Guardar la cuenta sin decir fecha no toca los tramos anteriores.
        c.save_account_rate("R", 1100000, "2025-01-01", 3.0, None, 0.0).unwrap();
        assert_eq!(c.account_rates("R")[0].1, 0.0);
        // Una cuenta nueva con la TAE desde más tarde tampoco cobra antes.
        c.save_account_rate("N", 1000000, "2025-01-01", 2.0, Some("2025-03-01"), 0.0).unwrap();
        assert_eq!(c.account_balance("N", 1000000, "2025-01-01", Some("2025-02-28"), 2.0), 1000000);
        // Desde el primer día: rige entera.
        c.save_account_rate("D", 1000000, "2025-01-01", 2.0, Some("2025-01-01"), 0.0).unwrap();
        assert!(c.account_balance("D", 1000000, "2025-01-01", Some("2025-02-28"), 2.0) > 1000000);
    }

    #[test]
    fn saldo_de_hoy_sin_lo_futuro() {
        let mut c = test_core();
        c.save_account("Banco", 100000, "2026-01-01", 0.0).unwrap();
        let later = crate::util::fmt_date(crate::util::today() + chrono::Duration::days(10));
        c.create_tx(&TxInput { ty: "gasto".into(), amount_cents: 30000, account: "Banco".into(), date: later, ..Default::default() }).unwrap();
        let a = c.accounts().remove(0);
        assert_eq!((a.current_cents, a.future_cents), (100000, -30000));
        // El banco dice hoy 1.000 €: ya cuadra.
        assert_eq!(c.reconcile("Banco", 100000).unwrap(), 0);
        assert_eq!(c.networth().last().unwrap().accounts_cents, 100000);
    }

    #[test]
    fn patrimonio_cuenta_todas_las_cuentas_y_la_cartera() {
        let mut c = test_core();
        let day = |n: i64| crate::util::fmt_date(crate::util::today() - chrono::Duration::days(n));
        c.save_account("Banco", 100000, &day(20), 0.0).unwrap();
        // «Efectivo» solo existe por sus movimientos.
        c.create_tx(&TxInput { ty: "ingreso".into(), amount_cents: 5000, account: "Efectivo".into(), date: day(40), ..Default::default() }).unwrap();
        c.save_investment(None, "Fondo", "manual", "", 10.0, 10000, Some(12.0)).unwrap();
        let nw = c.networth();
        assert_eq!(nw.first().unwrap().date, day(40));
        assert_eq!(nw.first().unwrap().total(), 5000);
        assert_eq!(nw.last().unwrap().accounts_cents, 105000);
        assert_eq!(nw.last().unwrap().investments_cents, 12000);
        // Con TAE, la serie coincide con el saldo de cada día.
        c.save_account_rate("Banco", 100000, &day(20), 5.0, Some(&day(20)), 0.0).unwrap();
        let nw = c.networth();
        for p in nw.iter().filter(|p| p.date >= day(20)) {
            assert_eq!(p.accounts_cents, 5000 + c.account_balance("Banco", 100000, &day(20), Some(&p.date), 5.0), "{}", p.date);
        }
    }

    #[test]
    fn cuenta_borrada_y_recreada() {
        let mut c = test_core();
        c.save_account_rate("R", 1000000, "2025-01-01", 3.0, None, 0.0).unwrap();
        c.conn.execute("DELETE FROM transactions", []).unwrap();
        c.delete_account("R").unwrap();
        c.save_account_rate("R", 1000000, "2025-01-01", 3.0, None, 0.0).unwrap();
        let n: i64 = c.conn.query_row("SELECT COUNT(*) FROM transactions WHERE source = 'intereses'", [], |r| r.get(0)).unwrap();
        assert!(n >= 12, "los intereses se vuelven a apuntar ({n})");
        // Otra cuenta puede tomar el nombre de una borrada.
        c.conn.execute("DELETE FROM transactions", []).unwrap();
        c.conn.execute("DELETE FROM account_balances", []).unwrap();
        c.save_account_rate("Otra", 1000000, "2025-01-01", 3.0, None, 0.0).unwrap();
        c.rename_account("Otra", "R").unwrap();
    }

    #[test]
    fn renombrar_no_fusiona() {
        let mut c = test_core();
        c.save_account("Banco", 1000, "2026-01-01", 0.0).unwrap();
        c.create_tx(&TxInput { ty: "gasto".into(), amount_cents: 100, account: "Tarjeta".into(), ..Default::default() }).unwrap();
        assert!(c.rename_account("Banco", "tarjeta").is_err());
        c.rename_account("Banco", "Banco Principal").unwrap();
        assert!(c.accounts().iter().any(|a| a.name == "Banco Principal" && a.current_cents == 1000));
        // Solo mayúsculas: permitido.
        c.rename_account("Banco Principal", "BANCO PRINCIPAL").unwrap();
    }

    #[test]
    fn cuadrar_saldo() {
        let mut c = test_core();
        c.save_account("Efectivo", 500, "2026-01-01", 0.0).unwrap();
        assert_eq!(c.reconcile("Efectivo", 300).unwrap(), -200);
        assert_eq!(c.accounts()[0].current_cents, 300);
    }
}
