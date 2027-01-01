//! Exportar e importar CSV: el propio (con tipo y transferencias) y los de los bancos.

use std::collections::HashMap;

use rusqlite::params;

use super::{Core, R, Transfer, TxFilter, TxInput};
use crate::util;

fn escape(v: &str) -> String {
    if v.contains(['"', ';', '\n', '\r']) { format!("\"{}\"", v.replace('"', "\"\"")) } else { v.to_string() }
}

fn amount(c: i64) -> String {
    format!("{},{:02}", c / 100, (c % 100).abs())
}

/// Parser CSV mínimo con comillas; detecta ';' o ',' como separador.
pub fn parse(text: &str) -> Vec<Vec<String>> {
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().next().unwrap_or("");
    let sep = if first.matches(';').count() >= first.matches(',').count() { ';' } else { ',' };
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_q = false;
    let mut it = text.chars().peekable();
    while let Some(ch) = it.next() {
        if in_q {
            if ch == '"' && it.peek() == Some(&'"') {
                field.push('"');
                it.next();
            } else if ch == '"' {
                in_q = false;
            } else {
                field.push(ch);
            }
        } else if ch == '"' {
            in_q = true;
        } else if ch == sep {
            row.push(std::mem::take(&mut field));
        } else if ch == '\n' || ch == '\r' {
            if ch == '\r' && it.peek() == Some(&'\n') {
                it.next();
            }
            row.push(std::mem::take(&mut field));
            if row.iter().any(|c| !c.trim().is_empty()) {
                rows.push(std::mem::take(&mut row));
            }
            row.clear();
        } else {
            field.push(ch);
        }
    }
    row.push(field);
    if row.iter().any(|c| !c.trim().is_empty()) {
        rows.push(row);
    }
    rows
}

/// "2026-11-24", "2026/11/24", "2026-11-24T10:00", "24/11/2026", "24-11-26",
/// "24.11.2026" → "2026-11-24"
pub fn parse_date(s: &str) -> Option<String> {
    let s = s.trim().split([' ', 'T']).next().unwrap_or("");
    let parts: Vec<&str> = s.split(['/', '-', '.']).collect();
    let [a, b, c] = parts[..] else { return None };
    let (y, m, d) = match (a.len(), c.len()) {
        (4, 1..=2) => (a.to_string(), b, c),
        (1..=2, 4) => (c.to_string(), b, a),
        (1..=2, 2) => (format!("20{c}"), b, a),
        _ => return None,
    };
    let date = format!("{y}-{m:0>2}-{d:0>2}");
    util::parse_date(&date).map(|_| date)
}

/// Importe de un banco → (céntimos sin signo, ¿negativo?). Acepta «-42,18»,
/// «42,18-», «−42,18», «(42,18)», «42,18 EUR» y «€ 42,18».
pub fn parse_amount(raw: &str) -> Option<(i64, bool)> {
    let s: String = raw.to_uppercase().replace("EUR", "").chars().filter(|c| !c.is_whitespace() && *c != '€').map(|c| if c == '−' || c == '–' { '-' } else { c }).collect();
    let (body, neg) = if let Some(b) = s.strip_prefix('(').and_then(|b| b.strip_suffix(')')) {
        (b, true)
    } else if let Some(b) = s.strip_prefix('-').or_else(|| s.strip_suffix('-')) {
        (b, true)
    } else {
        (s.strip_prefix('+').or_else(|| s.strip_suffix('+')).unwrap_or(&s), false)
    };
    util::parse_amount_cents(body).filter(|c| *c > 0).map(|c| (c, neg))
}

pub fn guess_column(headers: &[String], candidates: &[&str]) -> Option<usize> {
    let lower: Vec<String> = headers.iter().map(|h| h.to_lowercase()).collect();
    candidates.iter().find_map(|c| lower.iter().position(|h| h.contains(c)))
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Mapping {
    pub fecha: Option<usize>,
    pub importe: Option<usize>,
    pub nota: Option<usize>,
    pub categoria: Option<usize>,
    pub cuenta: Option<usize>,
    /// Columna con «gasto», «ingreso» o «transferencia» (la del CSV propio).
    pub tipo: Option<usize>,
    pub etiquetas: Option<usize>,
    /// Repostajes, solo en el CSV propio.
    pub precio_litro: Option<usize>,
    pub km: Option<usize>,
    /// "signo" (la columna de tipo o, si no, el signo) | "gasto" | "ingreso"
    pub mode: String,
}

impl Mapping {
    pub fn guess(headers: &[String]) -> Self {
        let exact = |names: &[&str]| headers.iter().position(|h| names.contains(&h.trim().to_lowercase().as_str()));
        Mapping {
            fecha: guess_column(headers, &["fecha", "date", "día", "dia"]),
            importe: guess_column(headers, &["importe", "amount", "cantidad", "monto", "valor"]),
            nota: guess_column(headers, &["nota", "descrip", "concepto", "note"]),
            categoria: guess_column(headers, &["categor", "category"]),
            cuenta: guess_column(headers, &["cuenta", "account", "banco"]),
            tipo: exact(&["tipo", "type"]),
            etiquetas: guess_column(headers, &["etiqueta", "tags"]),
            precio_litro: exact(&["precio_litro"]),
            km: exact(&["km"]),
            mode: "signo".into(),
        }
    }
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct CsvItem {
    /// "gasto" | "ingreso" | "transferencia" (`account` → `to_account`)
    pub ty: String,
    pub amount_cents: i64,
    pub date: String,
    pub note: String,
    pub category: String,
    pub account: String,
    pub to_account: String,
    pub tags: String,
    pub fuel_price: i64,
    pub fuel_km: i64,
}

/// Convierte filas en movimientos; devuelve (válidos, nº de filas descartadas).
pub fn map_rows(rows: &[Vec<String>], m: &Mapping) -> (Vec<CsvItem>, usize) {
    let get = |row: &Vec<String>, i: Option<usize>| -> String { i.and_then(|i| row.get(i)).map(|s| s.trim().to_string()).unwrap_or_default() };
    let mut items = Vec::new();
    let mut skipped = 0;
    for row in rows {
        let (Some(date), Some((amount_cents, neg))) = (parse_date(&get(row, m.fecha)), parse_amount(&get(row, m.importe))) else {
            skipped += 1;
            continue;
        };
        let tipo = get(row, m.tipo).to_lowercase();
        let ty = match (m.mode.as_str(), tipo.as_str()) {
            ("gasto" | "ingreso", _) => m.mode.as_str(),
            (_, "gasto" | "ingreso" | "transferencia") => tipo.as_str(),
            _ if neg => "gasto",
            _ => "ingreso",
        };
        let (fuel_price, fuel_km) = super::fuel::parse(&get(row, m.precio_litro), &get(row, m.km)).unwrap_or_default();
        let mut it = CsvItem {
            ty: ty.to_string(),
            amount_cents,
            date,
            note: get(row, m.nota),
            category: get(row, m.categoria),
            account: get(row, m.cuenta),
            to_account: String::new(),
            tags: get(row, m.etiquetas),
            fuel_price,
            fuel_km,
        };
        if ty == "transferencia" {
            // «Banco → Tarjeta»: hacen falta las dos cuentas.
            let ends = it.account.split_once('→').or_else(|| it.account.split_once("->")).map(|(a, b)| (a.trim().to_string(), b.trim().to_string()));
            let Some((from, to)) = ends.filter(|(a, b)| !a.is_empty() && !b.is_empty()) else {
                skipped += 1;
                continue;
            };
            (it.account, it.to_account) = (from, to);
        }
        items.push(it);
    }
    (items, skipped)
}

impl Core {
    pub fn export_csv(&self) -> String {
        let mut lines = vec!["fecha;tipo;importe;categoria;nota;cuenta;origen;etiquetas;precio_litro;km".to_string()];
        let mut txs = self.transactions(&TxFilter { limit: usize::MAX, ..Default::default() }).items;
        txs.reverse();
        let some = |v: i64, s: String| if v > 0 { s } else { String::new() };
        for t in txs {
            let (price, km) = (some(t.fuel_price, super::fuel::price_str(t.fuel_price)), some(t.fuel_km, t.fuel_km.to_string()));
            lines.push(
                [t.date, t.ty, amount(t.amount_cents), t.category_name, t.note, t.account, t.source, t.tags, price, km]
                    .iter()
                    .map(|s| escape(s))
                    .collect::<Vec<_>>()
                    .join(";"),
            );
        }
        let mut trs = self.transfers(None, None);
        trs.reverse();
        for t in trs {
            lines.push(
                [
                    t.date,
                    "transferencia".into(),
                    amount(t.amount_cents),
                    String::new(),
                    t.note,
                    format!("{} → {}", t.from_account, t.to_account),
                    "escritorio".into(),
                    String::new(),
                    String::new(),
                    String::new(),
                ]
                .iter()
                .map(|s| escape(s))
                .collect::<Vec<_>>()
                .join(";"),
            );
        }
        format!("\u{feff}{}", lines.join("\n"))
    }

    fn count_same_transfer(&self, it: &CsvItem) -> i64 {
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM transfers WHERE date = ? AND amount_cents = ? AND from_account = ? COLLATE NOCASE
                   AND to_account = ? COLLATE NOCASE AND note = ? COLLATE NOCASE",
                params![it.date, it.amount_cents, it.account, it.to_account, it.note.trim()],
                |r| r.get(0),
            )
            .unwrap_or(0)
    }

    /// Importa movimientos y transferencias saltándose los que ya estaban.
    /// Dos filas iguales en el archivo son dos pagos: solo se omiten tantas
    /// como hubiera ya guardadas. Devuelve (creados, duplicados).
    pub fn import_items(&mut self, items: &[CsvItem]) -> R<(usize, usize)> {
        self.atomic(|core| {
            let (mut created, mut dups) = (0, 0);
            // Cuántas iguales había antes de importar y aún no se han casado.
            let mut before: HashMap<(String, String, i64, String, String, String), i64> = HashMap::new();
            for it in items {
                let transfer = it.ty == "transferencia";
                let input = TxInput {
                    ty: it.ty.clone(),
                    amount_cents: it.amount_cents,
                    category_id: if transfer { None } else { core.resolve_category(&it.category, &it.ty) },
                    note: it.note.clone(),
                    account: it.account.clone(),
                    date: it.date.clone(),
                    tags: it.tags.clone(),
                    source: "csv".into(),
                    fuel_price: it.fuel_price,
                    fuel_km: it.fuel_km,
                };
                let (from, to) = if transfer { (it.account.to_lowercase(), it.to_account.to_lowercase()) } else { Default::default() };
                let key = (it.ty.clone(), it.date.clone(), it.amount_cents, it.note.trim().to_ascii_lowercase(), from, to);
                let left = before.entry(key).or_insert_with(|| if transfer { core.count_same_transfer(it) } else { core.count_same(&input) });
                if *left > 0 {
                    *left -= 1;
                    dups += 1;
                    continue;
                }
                if transfer {
                    core.save_transfer(
                        None,
                        &Transfer {
                            amount_cents: it.amount_cents,
                            from_account: it.account.clone(),
                            to_account: it.to_account.clone(),
                            note: it.note.clone(),
                            date: it.date.clone(),
                            ..Default::default()
                        },
                    )?;
                } else {
                    core.create_tx(&input)?;
                }
                created += 1;
            }
            Ok((created, dups))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsea_y_mapea() {
        let rows = parse("\u{feff}Fecha;Concepto;Importe\n24/11/2026;\"Supermercado; frutas\";-42,18\n21/11/2026;Nómina;1603\nmal;x;y\n");
        assert_eq!(rows.len(), 4);
        let headers = rows[0].clone();
        let m = Mapping::guess(&headers);
        let (items, skipped) = map_rows(&rows[1..], &m);
        assert_eq!(skipped, 1);
        assert_eq!(items[0].ty, "gasto");
        assert_eq!(items[0].amount_cents, 4218);
        assert_eq!(items[0].note, "Supermercado; frutas");
        assert_eq!(items[1].ty, "ingreso");
        assert_eq!(items[1].date, "2026-11-21");
    }

    #[test]
    fn importa_sin_duplicar() {
        let mut c = super::super::test_core();
        let it = CsvItem {
            ty: "gasto".into(),
            amount_cents: 500,
            date: "2026-11-01".into(),
            note: "x".into(),
            category: "Ocio".into(),
            ..Default::default()
        };
        // Dos cafés iguales el mismo día son dos pagos…
        assert_eq!(c.import_items(&[it.clone(), it.clone()]).unwrap(), (2, 0));
        assert!(c.export_csv().contains("2026-11-01;gasto;5,00;Ocio;x;;csv"));
        // …y volver a importar el mismo archivo no los repite; uno más, sí entra.
        assert_eq!(c.import_items(&[it.clone(), it.clone()]).unwrap(), (0, 2));
        assert_eq!(c.import_items(&[it.clone(), it.clone(), it.clone()]).unwrap(), (1, 2));
    }

    #[test]
    fn fechas_e_importes_de_bancos() {
        for (s, d) in [("24/11/26", "2026-11-24"), ("2026/11/24", "2026-11-24"), ("2026-11-24T10:22:01", "2026-11-24"), ("4.1.2026", "2026-01-04"), ("2026-11-24 10:00", "2026-11-24")] {
            assert_eq!(parse_date(s).as_deref(), Some(d), "{s}");
        }
        for s in ["", "31/02/2026", "1/2", "hoy", "24/11/126"] {
            assert_eq!(parse_date(s), None, "{s}");
        }
        for (s, v) in [
            ("42,18 EUR", (4218, false)),
            ("-1.234,56 €", (123456, true)),
            ("42,18-", (4218, true)),
            ("−42.18", (4218, true)),
            ("(42,18)", (4218, true)),
            ("+1.500", (150000, false)),
        ] {
            assert_eq!(parse_amount(s), Some(v), "{s}");
        }
        assert_eq!(parse_amount("0,00"), None);
        assert_eq!(parse_amount("USD 3"), None);
    }

    /// Exportar y volver a importar en una base vacía deja lo mismo.
    #[test]
    fn exportar_e_importar_da_lo_mismo() {
        let mut a = super::super::test_core();
        let tx = |ty: &str, cents, note: &str, tags: &str| TxInput { ty: ty.into(), amount_cents: cents, note: note.into(), account: "Banco".into(), date: "2026-11-02".into(), tags: tags.into(), ..Default::default() };
        a.create_tx(&tx("gasto", 123456, "Mesa; \"grande\"", "casa")).unwrap();
        a.create_tx(&tx("gasto", 150, "Café", "")).unwrap();
        a.create_tx(&tx("gasto", 150, "Café", "")).unwrap();
        a.create_tx(&tx("ingreso", 200000, "Nómina", "")).unwrap();
        a.save_transfer(None, &Transfer { amount_cents: 5000, from_account: "Banco".into(), to_account: "Tarjeta".into(), date: "2026-11-03".into(), ..Default::default() }).unwrap();
        let text = a.export_csv();
        let rows = parse(&text);
        let m = Mapping::guess(&rows[0]);
        let (items, skipped) = map_rows(&rows[1..], &m);
        assert_eq!((items.len(), skipped), (5, 0));
        let mut b = super::super::test_core();
        assert_eq!(b.import_items(&items).unwrap(), (5, 0));
        let sort = |c: &Core| {
            let mut v: Vec<String> = c.export_csv().lines().skip(1).map(|l| l.replace(";csv;", ";escritorio;")).collect();
            v.sort();
            v
        };
        assert_eq!(sort(&a), sort(&b));
        assert_eq!(b.import_items(&items).unwrap(), (0, 5));
    }

    #[test]
    fn exporta_mas_de_5000() {
        let mut c = super::super::test_core();
        c.conn.execute_batch(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 6000)
             INSERT INTO transactions (type, amount_cents, note, account, date, source) SELECT 'gasto', i, 'x', '', '2026-01-01', 'csv' FROM n;",
        ).unwrap();
        c.touch();
        assert_eq!(c.export_csv().lines().count(), 6001);
    }
}
