//! Juntar los datos de dos aparatos (el PC y el iPhone).
//!
//! Cada aparato guarda la «base»: la última copia que compartieron. Con ella
//! se sabe qué cambió cada uno por su lado y se aplican los dos cambios, fila
//! a fila y columna a columna. Reglas:
//!   - Lo que se añadió en cualquiera de los dos se conserva. Si dos filas
//!     nuevas usan el mismo número, una se renumera (y todo lo que la cita).
//!   - Lo que apunta la app sola en los dos (recurrentes, intereses) no se duplica.
//!   - Borrar gana a no haber tocado; editar gana a borrar.
//!   - Si los dos cambian el mismo dato, vale el de quien junta (el último).
//! Si algo no cuadra, se devuelve un error y no se cambia nada.

use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};

use crate::db;
use crate::ledger::{Core, R};

/// Sube cuando un cambio del esquema impide que una versión anterior lo lea.
/// 2: aportaciones en curso (una versión anterior las duplicaría al juntar).
pub const SCHEMA_LEVEL: i64 = 2;
const LEVEL_KEY: &str = "esquema";

/// Ajustes propios de cada aparato: ni se suben ni los pisa el otro.
const DEVICE_KEYS: [&str; 9] = ["app_version", "backup_dir", "tema", "autolock_min", "nube_url", "nube_token", "nube_version", "nube_forzar", "nube_clave"];

/// Tablas que se rellenan solas (precios): por sí solas no obligan a subir.
const SOFT: [&str; 3] = ["price_cache", "networth_snapshots", "investment_prices"];

struct Table {
    name: &'static str,
    key: &'static [&'static str],
    /// (columna, tabla a la que apunta)
    refs: &'static [(&'static str, &'static str)],
}

const fn t(name: &'static str, key: &'static [&'static str], refs: &'static [(&'static str, &'static str)]) -> Table {
    Table { name, key, refs }
}

/// En orden: primero lo que citan las demás.
const TABLES: [Table; 19] = [
    t("categories", &["id"], &[]),
    t("investments", &["id"], &[]),
    t("account_balances", &["name"], &[]),
    t("account_rates", &["account", "from_date"], &[]),
    t("recurring", &["id"], &[("category_id", "categories"), ("investment_id", "investments")]),
    t("goals", &["id"], &[]),
    t("templates", &["id"], &[("category_id", "categories")]),
    t("budget_history", &["category_id", "month"], &[("category_id", "categories")]),
    t("transactions", &["id"], &[("category_id", "categories")]),
    t("transfers", &["id"], &[]),
    t("investment_ops", &["id"], &[("investment_id", "investments")]),
    t("investment_prices", &["investment_id", "date"], &[("investment_id", "investments")]),
    t("price_cache", &["key"], &[]),
    t("networth_snapshots", &["date"], &[]),
    t("interest_postings", &["account", "month"], &[("transaction_id", "transactions")]),
    t("payslips", &["id"], &[("tx_id", "transactions")]),
    t("payslip_lines", &["id"], &[("payslip_id", "payslips")]),
    t("payslip_templates", &["id"], &[]),
    t("app_settings", &["key"], &[]),
];

/// Columnas con el nombre de una cuenta (para seguir los cambios de nombre).
const ACCOUNT_COLUMNS: [(&str, &str); 8] = [
    ("transactions", "account"),
    ("transfers", "from_account"),
    ("transfers", "to_account"),
    ("recurring", "account"),
    ("recurring", "from_account"),
    ("recurring", "to_account"),
    ("templates", "account"),
    ("interest_postings", "account"),
];

type Row = BTreeMap<String, Value>;
type Rows = BTreeMap<String, Row>;

fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::Text(s)) => s.to_lowercase(),
        Some(Value::Integer(i)) => i.to_string(),
        Some(Value::Real(r)) => format!("{r:.6}"),
        _ => String::new(),
    }
}

fn int(v: Option<&Value>) -> Option<i64> {
    if let Some(Value::Integer(i)) = v { Some(*i) } else { None }
}

fn key_of(table: &Table, r: &Row) -> String {
    table.key.iter().map(|k| text(r.get(*k))).collect::<Vec<_>>().join("\u{1f}")
}

impl Table {
    /// Clave numérica que pone SQLite.
    fn numbered(&self) -> bool {
        self.key.len() == 1 && self.key[0] == "id"
    }
}

fn columns(conn: &Connection, table: &str) -> R<Vec<String>> {
    let mut st = conn.prepare(&format!("PRAGMA table_info({table})")).map_err(|e| e.to_string())?;
    let it = st.query_map([], |r| r.get::<_, String>(1)).map_err(|e| e.to_string())?;
    Ok(it.flatten().collect())
}

fn load(conn: &Connection, table: &Table) -> R<Rows> {
    let cols = columns(conn, table.name)?;
    let mut st = conn.prepare(&format!("SELECT {} FROM {}", cols.join(", "), table.name)).map_err(|e| e.to_string())?;
    let rows = st
        .query_map([], |r| {
            let mut m = Row::new();
            for (i, c) in cols.iter().enumerate() {
                m.insert(c.clone(), r.get::<_, Value>(i)?);
            }
            Ok(m)
        })
        .map_err(|e| e.to_string())?;
    let mut out = Rows::new();
    for r in rows {
        let r = r.map_err(|e| e.to_string())?;
        if table.name == "app_settings" && is_device_key(&text(r.get("key"))) {
            continue;
        }
        out.insert(key_of(table, &r), r);
    }
    Ok(out)
}

fn is_device_key(k: &str) -> bool {
    DEVICE_KEYS.contains(&k) || k == LEVEL_KEY
}

/// Iguales en todo menos en el número y la hora en que se crearon.
fn same_content(a: &Row, b: &Row) -> bool {
    let skip = |c: &str| c == "id" || c == "created_at";
    a.iter().filter(|(c, _)| !skip(c)).all(|(c, v)| b.get(c) == Some(v)) && b.keys().filter(|c| !skip(c)).all(|c| a.contains_key(c))
}

/// La misma fila que ya viajó (mismo número, creada en el mismo segundo y con
/// algo en común), aunque después se haya editado aquí. Si no se sabe cuándo
/// se creó, han de ser iguales.
fn same_origin(a: &Row, b: &Row) -> bool {
    match (a.get("created_at"), b.get("created_at")) {
        (Some(x), Some(y)) => {
            let telling: Vec<&str> = ["amount_cents", "note", "name", "net_cents"].into_iter().filter(|c| a.contains_key(*c) && b.contains_key(*c)).collect();
            x == y && (telling.is_empty() || telling.into_iter().any(|c| !text(a.get(c)).is_empty() && a.get(c) == b.get(c)))
        }
        _ => same_content(a, b),
    }
}

/// Parte de una fila que la identifica aunque la hayan creado los dos.
/// `None`: aunque se parezca a otra, es otra (dos cafés del mismo día).
fn twin_key(table: &str, r: &Row, first: bool) -> Option<String> {
    let k = |cols: &[&str]| Some(cols.iter().map(|c| text(r.get(*c))).collect::<Vec<_>>().join("\u{1f}"));
    match table {
        "categories" => k(&["name", "type"]),
        "transactions" => match text(r.get("source")).as_str() {
            "recurrente" | "intereses" => k(&["source", "type", "note", "account", "date"]),
            _ if first => k(&["type", "amount_cents", "category_id", "note", "account", "date", "tags"]),
            _ => None,
        },
        "transfers" => k(&["amount_cents", "from_account", "to_account", "note", "date"]),
        // Una aportación en curso en uno puede estar ya comprada en el otro.
        "investment_ops" if int(r.get("auto")) == Some(1) => Some(format!("compra\u{1f}{}", k(&["investment_id", "amount_cents", "date"])?)),
        "investment_ops" => Some(format!("{}\u{1f}{}", text(r.get("type")), k(&["investment_id", "amount_cents", "date"])?)),
        "payslips" => k(&["employer", "kind", "period_from", "period_to", "net_cents"]),
        "payslip_lines" => k(&["payslip_id", "side", "pos", "concept", "amount_cents"]),
        "payslip_templates" => k(&["name", "rules"]),
        "investments" if first => k(&["name", "provider", "symbol"]),
        "recurring" if first => k(&["kind", "type", "amount_cents", "note", "day_of_month", "from_account", "to_account"]),
        "goals" if first => k(&["name", "target_cents"]),
        "templates" if first => k(&["name", "amount_cents"]),
        _ => None,
    }
}

fn insert(conn: &Connection, table: &str, r: &Row) -> R<i64> {
    let cols: Vec<&String> = r.keys().collect();
    let marks = vec!["?"; cols.len()].join(", ");
    let names = cols.iter().map(|c| c.as_str()).collect::<Vec<_>>().join(", ");
    conn.execute(&format!("INSERT INTO {table} ({names}) VALUES ({marks})"), params_from_iter(r.values()))
        .map_err(|e| format!("{table}: {e}"))?;
    Ok(conn.last_insert_rowid())
}

fn key_filter(table: &Table) -> String {
    table.key.iter().map(|k| format!("{k} = ?")).collect::<Vec<_>>().join(" AND ")
}

fn key_values<'a>(table: &'a Table, r: &'a Row) -> impl Iterator<Item = &'a Value> {
    table.key.iter().filter_map(|k| r.get(*k))
}

fn update(conn: &Connection, table: &Table, at: &Row, set: &[(String, Value)]) -> R<()> {
    let names = set.iter().map(|(c, _)| format!("{c} = ?")).collect::<Vec<_>>().join(", ");
    let vals = set.iter().map(|(_, v)| v).chain(key_values(table, at));
    conn.execute(&format!("UPDATE {} SET {names} WHERE {}", table.name, key_filter(table)), params_from_iter(vals))
        .map(|_| ())
        .map_err(|e| format!("{}: {e}", table.name))
}

/// Números nuevos por tabla: viejo (de aquí) → el que queda.
type Renumbered = HashMap<&'static str, HashMap<i64, i64>>;

fn remap(table: &Table, r: &Row, map: &Renumbered) -> Row {
    let mut out = r.clone();
    for (col, parent) in table.refs {
        if let Some(new) = int(r.get(*col)).and_then(|id| map.get(parent)?.get(&id)) {
            out.insert(col.to_string(), Value::Integer(*new));
        }
    }
    out
}

/// Aplica a `out` (los datos del otro aparato) lo que cambió aquí desde `base`.
/// Devuelve cuántos cambios de aquí se han aplicado.
fn apply_local(base: &Connection, local: &Connection, out: &Connection, first: bool) -> R<usize> {
    let mut map: Renumbered = HashMap::new();
    let mut deletions: Vec<(&Table, Row)> = Vec::new();
    let mut changes = 0;
    for table in &TABLES {
        let (b, l) = (load(base, table)?, load(local, table)?);
        let mut r = load(out, table)?;
        let has = columns(out, table.name)?;
        let mut twins_used: HashSet<String> = HashSet::new();
        for (k, mine) in &l {
            if let Some(old) = b.get(k) {
                let changed: Vec<&String> = mine.iter().filter(|(c, v)| has.contains(c) && old.get(*c) != Some(v)).map(|(c, _)| c).collect();
                if changed.is_empty() {
                    continue;
                }
                let mapped = remap(table, mine, &map);
                match r.get(k) {
                    Some(theirs) => {
                        let set: Vec<(String, Value)> = changed
                            .iter()
                            .map(|c| (c.to_string(), merged_value(table.name, c, old, &mapped, theirs)))
                            .filter(|(c, v)| theirs.get(c) != Some(v))
                            .collect();
                        if !set.is_empty() {
                            ensure_parents(table, &mapped, local, out)?;
                            // Un nombre que ya usa otra fila: se queda el suyo.
                            if update(out, table, theirs, &set).is_ok() {
                                changes += 1;
                            }
                        }
                    }
                    // Allí se borró y aquí se editó: se conserva.
                    None if !SOFT.contains(&table.name) => {
                        ensure_parents(table, &mapped, local, out)?;
                        insert(out, table.name, &mapped)?;
                        changes += 1;
                    }
                    None => {}
                }
                continue;
            }
            // Nueva de aquí.
            let mut new = remap(table, mine, &map);
            new.retain(|c, _| has.contains(c));
            let twin = if table.numbered() {
                match twin_key(table.name, &new, first) {
                    Some(tk) => {
                        // Primero la idéntica (mismo importe); si no, la que se le parece.
                        let fits = |x: &&String, r: &Rows| !b.contains_key(*x) && !twins_used.contains(*x) && twin_key(table.name, &r[*x], first).as_ref() == Some(&tk);
                        // Las categorías se casan por nombre aunque ya existieran.
                        let any = |x: &&String, r: &Rows| table.name == "categories" && !l.contains_key(*x) && twin_key(table.name, &r[*x], first).as_ref() == Some(&tk);
                        r.keys().filter(|x| fits(x, &r)).find(|x| same_content(&r[*x], &new)).or_else(|| r.keys().find(|x| fits(x, &r) || any(x, &r))).cloned()
                    }
                    None => r.get(k).filter(|x| !b.contains_key(k) && same_origin(x, &new)).map(|_| k.clone()),
                }
            } else {
                Some(key_of(table, &new)).filter(|nk| r.contains_key(nk))
            };
            if let Some(tk) = twin {
                let theirs = r[&tk].clone();
                if table.numbered() {
                    twins_used.insert(tk);
                    if let (Some(a), Some(z)) = (int(mine.get("id")), int(theirs.get("id"))) {
                        map.entry(table.name).or_default().insert(a, z);
                    }
                }
                let traveled = twin_key(table.name, &new, first).is_none() && table.numbered();
                if traveled || prefer_mine(table.name, &new, &theirs, out) {
                    let set: Vec<(String, Value)> =
                        new.iter().filter(|(c, v)| !table.key.contains(&c.as_str()) && c.as_str() != "created_at" && theirs.get(*c) != Some(v)).map(|(c, v)| (c.clone(), v.clone())).collect();
                    if !set.is_empty() {
                        ensure_parents(table, &new, local, out)?;
                        update(out, table, &theirs, &set)?;
                        changes += 1;
                    }
                }
                continue;
            }
            ensure_parents(table, &new, local, out)?;
            if table.numbered() && r.contains_key(k) {
                new.remove("id");
                let id = insert(out, table.name, &new)?;
                if let Some(old) = int(mine.get("id")) {
                    map.entry(table.name).or_default().insert(old, id);
                }
                new.insert("id".into(), Value::Integer(id));
            } else {
                insert(out, table.name, &new)?;
            }
            r.insert(key_of(table, &new), new);
            changes += 1;
        }
        for (k, old) in &b {
            if !l.contains_key(k) && !SOFT.contains(&table.name) && !twins_used.contains(k) {
                // Solo se borra lo que allí sigue como estaba.
                if r.get(k).is_some_and(|theirs| same_content(theirs, old)) {
                    deletions.push((table, old.clone()));
                }
            }
        }
    }
    // Al final, y de lo que cita a lo citado.
    for (table, row) in deletions.into_iter().rev() {
        let id = int(row.get("id"));
        if table.name == "categories" {
            let used: bool = out
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM transactions WHERE category_id = ?1) OR EXISTS(SELECT 1 FROM recurring WHERE category_id = ?1) OR EXISTS(SELECT 1 FROM templates WHERE category_id = ?1)",
                    [id],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if used {
                out.execute("UPDATE categories SET archived = 1 WHERE id = ?", [id]).map_err(|e| e.to_string())?;
                continue;
            }
        }
        let n = out
            .execute(&format!("DELETE FROM {} WHERE {}", table.name, key_filter(table)), params_from_iter(key_values(table, &row)))
            .map_err(|e| format!("{}: {e}", table.name))?;
        changes += n;
    }
    Ok(changes)
}

/// Valor de una columna que cambió aquí (y quizá también allí).
fn merged_value(table: &str, col: &str, old: &Row, mine: &Row, theirs: &Row) -> Value {
    let own = mine.get(col).cloned().unwrap_or(Value::Null);
    match (table, col) {
        // Lo ahorrado en un objetivo se suma: cada uno aportó lo suyo.
        ("goals", "saved_cents") => match (int(old.get(col)), int(mine.get(col)), int(theirs.get(col))) {
            (Some(o), Some(m), Some(t)) => Value::Integer((t + m - o).max(0)),
            _ => own,
        },
        // Último mes apuntado: el más avanzado, para no repetirlo.
        ("recurring", "last_applied") if text(theirs.get(col)) > text(mine.get(col)) => theirs.get(col).cloned().unwrap_or(Value::Null),
        // Participaciones ya cuadradas allí con el bróker y aquí solo estimadas.
        ("investment_ops", "units" | "type" | "auto") if contribution_rank(theirs) > contribution_rank(mine) => theirs.get(col).cloned().unwrap_or(Value::Null),
        ("price_cache", _) if text(theirs.get("fetched_at")) > text(mine.get("fetched_at")) => theirs.get(col).cloned().unwrap_or(Value::Null),
        _ => own,
    }
}

/// Lo que se sabe de una aportación: en curso, estimada o cuadrada.
fn contribution_rank(r: &Row) -> u8 {
    match (text(r.get("type")).as_str(), int(r.get("auto"))) {
        ("ajuste", Some(1)) => 0,
        (_, Some(1)) => 1,
        _ => 2,
    }
}

/// Fila creada en los dos aparatos: ¿vale la de aquí?
fn prefer_mine(table: &str, mine: &Row, theirs: &Row, out: &Connection) -> bool {
    match table {
        // Un recurrente que aquí se corrigió (o se cuadró con la nómina) y allí no.
        "transactions" if text(mine.get("source")) == "recurrente" => {
            let as_planned = |r: &Row| -> bool {
                out.query_row("SELECT EXISTS(SELECT 1 FROM recurring WHERE amount_cents = ? AND note = ?)", params![int(r.get("amount_cents")), r.get("note")], |x| x.get(0))
                    .unwrap_or(false)
            };
            !as_planned(mine) && as_planned(theirs)
        }
        "price_cache" => text(mine.get("fetched_at")) > text(theirs.get("fetched_at")),
        "investment_ops" => contribution_rank(mine) > contribution_rank(theirs),
        "app_settings" | "account_balances" | "account_rates" | "budget_history" => true,
        _ => false,
    }
}

/// Una fila de aquí cita otra que allí se borró: se recupera.
fn ensure_parents(table: &Table, r: &Row, local: &Connection, out: &Connection) -> R<()> {
    for (col, parent) in table.refs {
        let Some(id) = int(r.get(*col)) else { continue };
        let there: bool = out.query_row(&format!("SELECT EXISTS(SELECT 1 FROM {parent} WHERE id = ?)"), [id], |x| x.get(0)).map_err(|e| e.to_string())?;
        if there {
            continue;
        }
        let spec = TABLES.iter().find(|x| x.name == *parent).expect("tabla conocida");
        if let Some(row) = load(local, spec)?.get(&id.to_string()) {
            ensure_parents(spec, row, local, out)?;
            insert(out, parent, row)?;
        }
    }
    Ok(())
}

/// Cuentas que un lado renombró desde la base: (antes, ahora).
fn renames(base: &Connection, side: &Connection) -> R<Vec<(String, String)>> {
    let spec = TABLES.iter().find(|x| x.name == "account_balances").expect("tabla conocida");
    let (b, s) = (load(base, spec)?, load(side, spec)?);
    let name = |r: &Row| if let Some(Value::Text(n)) = r.get("name") { n.clone() } else { String::new() };
    let same = |a: &Row, z: &Row| ["opening_cents", "opening_date", "apy", "withholding"].iter().all(|c| a.get(*c) == z.get(*c));
    let gone: Vec<&Row> = b.iter().filter(|(k, _)| !s.contains_key(*k)).map(|(_, r)| r).collect();
    let new: Vec<&Row> = s.iter().filter(|(k, _)| !b.contains_key(*k)).map(|(_, r)| r).collect();
    Ok(gone
        .into_iter()
        .filter_map(|g| {
            let mut fits = new.iter().filter(|n| same(g, n));
            // Solo si no hay duda de cuál es.
            match (fits.next(), fits.next()) {
                (Some(n), None) => Some((name(g), name(n))),
                _ => None,
            }
        })
        .collect())
}

fn copy(conn: &mut Connection) -> R<Connection> {
    let bytes = zeroize::Zeroizing::new(db::to_bytes(conn).map_err(|e| e.to_string())?);
    db::from_bytes(&bytes).map_err(|e| e.to_string())
}

fn check_level(conn: &Connection) -> R<()> {
    let level: Option<String> = conn.query_row("SELECT value FROM app_settings WHERE key = ?", [LEVEL_KEY], |r| r.get(0)).optional().map_err(|e| e.to_string())?;
    if level.and_then(|v| v.parse::<i64>().ok()).unwrap_or(1) > SCHEMA_LEVEL {
        return Err("Tus datos se guardaron con una versión más nueva de FinanZillo: actualiza la de este aparato para sincronizar".into());
    }
    Ok(())
}

/// Junta los tres estados en una base nueva. Sin `base` (se enlazan por
/// primera vez) se parte de una vacía: es la unión de los dos.
fn merge(base: Option<&Connection>, local: &Connection, remote: &mut Connection) -> R<(Connection, usize)> {
    let empty;
    let (base, first) = match base {
        Some(b) => (b, false),
        None => {
            empty = db::new_memory().map_err(|e| e.to_string())?;
            // Sin las categorías de fábrica: cada archivo las numera a su manera
            // y aquí se casan por su nombre.
            empty.execute("DELETE FROM categories", []).map_err(|e| e.to_string())?;
            (&empty, true)
        }
    };
    let out = copy(remote)?;
    out.execute_batch("BEGIN; PRAGMA defer_foreign_keys = ON;").map_err(|e| e.to_string())?;
    let changes = apply_local(base, local, &out, first)?;
    for (old, new) in renames(base, local)?.into_iter().chain(renames(base, remote)?) {
        for (table, col) in ACCOUNT_COLUMNS {
            out.execute(&format!("UPDATE OR IGNORE {table} SET {col} = ? WHERE {col} = ? COLLATE NOCASE"), params![new, old]).map_err(|e| e.to_string())?;
        }
    }
    out.execute_batch("COMMIT").map_err(|e| format!("No se han podido juntar los datos: {e}"))?;
    let broken: i64 = out.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if broken > 0 {
        return Err("No se han podido juntar los datos (referencias rotas): no se ha cambiado nada".into());
    }
    Ok((out, changes))
}

/// Enlace de este aparato con la nube. Vive dentro del archivo cifrado.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub url: String,
    pub token: String,
    /// Versión de la nube sobre la que está hecha la base (0 = ninguna).
    pub version: i64,
}

/// La base se guarda (cifrada) con la versión de la nube a la que corresponde.
pub fn pack_base(version: i64, sealed: &[u8]) -> Vec<u8> {
    [&version.to_le_bytes()[..], sealed].concat()
}

/// La base cifrada, si sirve para juntar con unos datos que van por `version`.
/// Si es de una versión posterior, los datos son de una copia antigua que se ha
/// restaurado: con esa base parecería que lo nuevo se ha borrado aquí.
pub fn unpack_base(bytes: &[u8], version: i64) -> Option<&[u8]> {
    let (head, sealed) = bytes.split_at_checked(8)?;
    let of = i64::from_le_bytes(head.try_into().ok()?);
    (of <= version).then_some(sealed)
}

/// Qué ha pasado al recibir los datos del otro aparato.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Received {
    /// Hay cosas nuevas del otro aparato.
    pub news: bool,
    /// Quedan cambios de aquí por subir.
    pub to_send: bool,
    /// Cambios de aquí que se han juntado con los de allí.
    pub merged: usize,
}

impl Core {
    pub fn cloud_link(&self) -> Option<Link> {
        let url = self.setting("nube_url").filter(|v| !v.is_empty())?;
        let token = self.setting("nube_token").filter(|v| !v.is_empty())?;
        Some(Link { url, token, version: self.setting("nube_version").and_then(|v| v.parse().ok()).unwrap_or(0) })
    }

    pub fn set_cloud_link(&mut self, link: Option<&Link>) -> R<()> {
        match link {
            Some(l) => {
                self.set_setting("nube_url", l.url.trim_end_matches('/'))?;
                self.set_setting("nube_token", &l.token)?;
                self.set_setting("nube_version", &l.version.to_string())
            }
            None => {
                self.conn.execute("DELETE FROM app_settings WHERE key LIKE 'nube\\_%' ESCAPE '\\'", []).map_err(|e| e.to_string())?;
                self.touch();
                Ok(())
            }
        }
    }

    /// Tras cambiar la contraseña hay que subir aunque no haya cambios: lo de
    /// la nube sigue cifrado con la de antes.
    pub fn cloud_must_send(&self) -> bool {
        self.setting("nube_forzar").is_some_and(|v| v == "1")
    }

    pub fn set_cloud_must_send(&mut self, on: bool) -> R<()> {
        if self.cloud_link().is_some() && self.cloud_must_send() != on {
            self.set_setting("nube_forzar", if on { "1" } else { "0" })?;
        }
        Ok(())
    }

    /// Lo que se sube: todo menos los ajustes de este aparato (sin cifrar aún).
    pub fn outgoing(&mut self) -> R<Vec<u8>> {
        let mut c = copy(&mut self.conn)?;
        c.execute_batch("PRAGMA secure_delete = ON;").map_err(|e| e.to_string())?;
        for k in DEVICE_KEYS {
            c.execute("DELETE FROM app_settings WHERE key = ?", [k]).map_err(|e| e.to_string())?;
        }
        c.execute("INSERT OR REPLACE INTO app_settings (key, value) VALUES (?, ?)", params![LEVEL_KEY, SCHEMA_LEVEL.to_string()]).map_err(|e| e.to_string())?;
        db::to_bytes(&mut c).map_err(|e| e.to_string())
    }

    /// ¿Ha cambiado algo aquí desde la última copia compartida?
    pub fn changed_since(&self, base: &[u8]) -> R<bool> {
        let base = db::from_bytes(base).map_err(|e| e.to_string())?;
        self.differs(&base)
    }

    fn differs(&self, base: &Connection) -> R<bool> {
        for table in TABLES.iter().filter(|x| !SOFT.contains(&x.name)) {
            if load(base, table)? != load(&self.conn, table)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// ¿Una app recién estrenada, sin nada apuntado?
    pub fn untouched(&self) -> bool {
        ["transactions", "transfers", "account_balances", "investments", "recurring", "goals", "payslips", "templates", "budget_history"]
            .iter()
            .all(|t| self.conn.query_row(&format!("SELECT EXISTS(SELECT 1 FROM {t})"), [], |r| r.get::<_, bool>(0)).is_ok_and(|x| !x))
    }

    /// Los precios de aquí que sean más nuevos no se pierden al recibir.
    fn carry_prices(&self, out: &Connection) -> R<()> {
        for table in TABLES.iter().filter(|x| SOFT.contains(&x.name)) {
            let theirs = load(out, table)?;
            for (k, row) in load(&self.conn, table)? {
                match theirs.get(&k) {
                    // La inversión puede haberse borrado allí.
                    None => drop(insert(out, table.name, &row)),
                    Some(t) if table.name == "price_cache" && text(row.get("fetched_at")) > text(t.get("fetched_at")) => {
                        let set: Vec<_> = row.iter().filter(|(c, _)| *c != "key").map(|(c, v)| (c.clone(), v.clone())).collect();
                        update(out, table, t, &set)?;
                    }
                    Some(_) => {}
                }
            }
        }
        Ok(())
    }

    /// Recibe los datos del otro aparato (ya descifrados) y los junta con los
    /// de aquí. Si falla, no se cambia nada.
    pub fn receive(&mut self, base: Option<&[u8]>, remote: &[u8]) -> R<Received> {
        let open = |b: &[u8]| db::from_bytes(b).map_err(|e| format!("Los datos de la nube no se pueden leer: {e}"));
        let mut remote = open(remote)?;
        check_level(&remote)?;
        let base = base.map(open).transpose()?;
        let news = self.differs(&remote)?;
        let mine = match &base {
            Some(b) => self.differs(b)?,
            None => !self.untouched(),
        };
        if !news {
            return Ok(Received::default());
        }
        let mut done = Received { news, ..Default::default() };
        let merged = if mine {
            let (out, n) = merge(base.as_ref(), &self.conn, &mut remote)?;
            done.merged = n;
            out
        } else {
            let out = copy(&mut remote)?;
            self.carry_prices(&out)?;
            out
        };
        // Los ajustes de este aparato se quedan como estaban.
        for k in DEVICE_KEYS {
            merged.execute("DELETE FROM app_settings WHERE key = ?", [k]).map_err(|e| e.to_string())?;
            if let Some(v) = self.setting(k) {
                merged.execute("INSERT INTO app_settings (key, value) VALUES (?, ?)", params![k, v]).map_err(|e| e.to_string())?;
            }
        }
        let version = self.version;
        self.replace_all(merged);
        self.version = version + 1;
        if mine {
            self.resync_investments()?;
            done.to_send = self.differs(&remote)?;
        }
        Ok(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::recurring::Recurring;
    use crate::ledger::{TxFilter, TxInput};
    use crate::nomina::Draft;

    /// Dos aparatos y la nube entre ellos, con sus versiones.
    struct Cloud {
        data: Option<Vec<u8>>,
        version: i64,
    }

    struct Device {
        core: Core,
        base: Option<Vec<u8>>,
        version: i64,
    }

    impl Device {
        fn new() -> Self {
            Device { core: Core::new(db::new_memory().unwrap()), base: None, version: 0 }
        }

        /// Lo mismo que hacen el PC y el iPhone: bajar, juntar y subir.
        fn sync(&mut self, cloud: &mut Cloud) -> Received {
            let mut done = Received::default();
            if let Some(remote) = cloud.data.clone().filter(|_| cloud.version != self.version) {
                done = self.core.receive(self.base.as_deref(), &remote).unwrap();
                self.base = Some(remote);
                self.version = cloud.version;
            }
            if self.base.as_ref().is_none_or(|b| self.core.changed_since(b).unwrap()) {
                let out = self.core.outgoing().unwrap();
                cloud.data = Some(out.clone());
                cloud.version += 1;
                self.base = Some(out);
                self.version = cloud.version;
            }
            done
        }

        fn spend(&mut self, cents: i64, note: &str, date: &str) -> i64 {
            self.core.create_tx(&TxInput { ty: "gasto".into(), amount_cents: cents, note: note.into(), account: "Banco".into(), date: date.into(), ..Default::default() }).unwrap()
        }

        /// Cada aparato apunta en momentos distintos (de un año que no es hoy).
        fn stamp(&self, when: &str) {
            for t in ["transactions", "transfers", "goals", "investments", "templates", "payslips"] {
                self.core.conn.execute(&format!("UPDATE {t} SET created_at = ? WHERE created_at NOT LIKE '2001-%'"), [when]).unwrap();
            }
        }

        /// Contenido visible, sin números internos.
        fn view(&self) -> Vec<String> {
            let mut v: Vec<String> = self.core.transactions(&TxFilter { limit: usize::MAX, ..Default::default() }).items.iter().map(|t| format!("{} {} {} {} {}", t.date, t.note, t.amount_cents, t.category_name, t.account)).collect();
            v.extend(self.core.transfers(None, None).iter().map(|t| format!("{} {}→{} {}", t.date, t.from_account, t.to_account, t.amount_cents)));
            v.extend(self.core.goals().iter().map(|g| format!("meta {} {}", g.name, g.saved_cents)));
            v.extend(self.core.accounts().iter().map(|a| format!("cuenta {} {}", a.name, a.current_cents)));
            v.extend(self.core.portfolio().items.iter().map(|i| format!("inv {} {:.6} {}", i.name, i.units, i.cost_cents)));
            v.sort();
            v
        }
    }

    /// PC con datos e iPhone recién enlazado, ya iguales.
    fn pair() -> (Device, Device, Cloud) {
        let (mut pc, mut phone, mut cloud) = (Device::new(), Device::new(), Cloud { data: None, version: 0 });
        pc.core.save_account("Banco", 100000, "2026-01-01", 0.0).unwrap();
        pc.spend(1000, "Pan", "2026-02-01");
        pc.spend(2000, "Luz", "2026-02-02");
        pc.stamp("2001-01-01 10:00:00");
        pc.sync(&mut cloud);
        phone.sync(&mut cloud);
        assert_eq!(pc.view(), phone.view());
        (pc, phone, cloud)
    }

    fn settle(pc: &mut Device, phone: &mut Device, cloud: &mut Cloud) {
        pc.stamp("2001-01-02 10:00:00");
        phone.stamp("2001-01-03 10:00:00");
        pc.sync(cloud);
        phone.sync(cloud);
        pc.sync(cloud);
        assert_eq!(pc.view(), phone.view());
        // Ya no queda nada que decirse.
        let v = cloud.version;
        assert_eq!((pc.sync(cloud), phone.sync(cloud), pc.sync(cloud)), Default::default());
        assert_eq!(cloud.version, v);
    }

    #[test]
    fn lo_apuntado_en_los_dos_se_conserva() {
        let (mut pc, mut phone, mut cloud) = pair();
        // Los dos usan el mismo número de movimiento para cosas distintas.
        let a = pc.spend(500, "Café", "2026-03-01");
        let b = phone.spend(700, "Metro", "2026-03-01");
        assert_eq!(a, b);
        // Y un café idéntico en cada uno: son dos cafés.
        pc.spend(150, "Cortado", "2026-03-02");
        phone.spend(150, "Cortado", "2026-03-02");
        settle(&mut pc, &mut phone, &mut cloud);
        assert_eq!(pc.core.transactions(&TxFilter { limit: 99, ..Default::default() }).total_count, 6);
        assert_eq!(pc.core.accounts()[0].current_cents, 100000 - 1000 - 2000 - 500 - 700 - 300);
    }

    #[test]
    fn editar_y_borrar() {
        let (mut pc, mut phone, mut cloud) = pair();
        let id = |d: &Device, note: &str| d.core.transactions(&TxFilter { q: Some(note.into()), limit: 1, ..Default::default() }).items[0].clone();
        // Cada uno cambia una cosa del mismo movimiento: valen las dos.
        let pan = id(&pc, "Pan");
        let edit = |t: &crate::ledger::Tx, cents: i64, note: &str| TxInput { ty: "gasto".into(), amount_cents: cents, category_id: t.category_id, note: note.into(), account: t.account.clone(), date: t.date.clone(), ..Default::default() };
        pc.core.update_tx(pan.id, &edit(&pan, 1100, "Pan")).unwrap();
        phone.core.update_tx(pan.id, &edit(&pan, 1000, "Pan y bollos")).unwrap();
        // Borrado en uno, sin tocar en el otro: se borra.
        let luz = id(&pc, "Luz");
        phone.core.delete_tx(luz.id).unwrap();
        settle(&mut pc, &mut phone, &mut cloud);
        assert!(pc.view().iter().any(|v| v.contains("Pan y bollos 1100")), "{:?}", pc.view());
        assert!(!pc.view().iter().any(|v| v.contains("Luz")));
        // Borrado en uno y editado en el otro: se conserva lo editado.
        let pan = id(&pc, "Pan");
        pc.core.delete_tx(pan.id).unwrap();
        phone.core.update_tx(pan.id, &edit(&pan, 1500, "Pan caro")).unwrap();
        settle(&mut pc, &mut phone, &mut cloud);
        assert!(pc.view().iter().any(|v| v.contains("Pan caro 1500")));
    }

    #[test]
    fn lo_que_apunta_la_app_no_se_duplica() {
        let (mut pc, mut phone, mut cloud) = pair();
        let rule = Recurring { kind: "movimiento".into(), ty: "gasto".into(), amount_cents: 65000, note: "Alquiler".into(), account: "Banco".into(), day_of_month: 1, active: true, ..Default::default() };
        pc.core.save_recurring(None, &rule).unwrap();
        pc.core.save_recurring(None, &Recurring { kind: "traspaso".into(), amount_cents: 100, note: "Hucha".into(), from_account: "Banco".into(), to_account: "Ahorro".into(), day_of_month: 1, active: true, ..Default::default() }).unwrap();
        pc.core.save_account("Ahorro", 500000, "2026-01-01", 2.0).unwrap();
        pc.sync(&mut cloud);
        phone.sync(&mut cloud);
        // Los dos tenían pendientes los dos últimos meses y se ponen al día.
        let back = crate::util::add_months(&crate::util::current_month(), -2);
        for d in [&mut pc, &mut phone] {
            d.core.conn.execute_batch("DELETE FROM transactions WHERE source = 'recurrente'; DELETE FROM transfers;").unwrap();
            d.core.conn.execute("UPDATE recurring SET last_applied = ?", [&back]).unwrap();
            d.base = Some(d.core.outgoing().unwrap());
        }
        phone.spend(333, "Solo iPhone", "2026-03-01"); // descoloca los números
        assert!(pc.core.apply_pending() >= 2);
        assert!(phone.core.apply_pending() >= 2);
        let months = |d: &Device, note: &str| {
            let l = d.core.transactions(&TxFilter { q: Some(note.into()), limit: usize::MAX, ..Default::default() }).items;
            let set: HashSet<String> = l.iter().map(|t| t.date.clone()).collect();
            (l.len(), set.len())
        };
        // En el PC la nómina o el usuario corrigió el importe de este mes.
        pc.core.conn.execute("UPDATE transactions SET amount_cents = 66000 WHERE id = (SELECT MAX(id) FROM transactions WHERE note = 'Alquiler')", []).unwrap();
        settle(&mut pc, &mut phone, &mut cloud);
        for note in ["Alquiler", "Intereses"] {
            let (all, distinct) = months(&pc, note);
            assert!(all > 0 && all == distinct, "{note}: {all} apuntes en {distinct} fechas");
        }
        assert!(pc.view().iter().any(|v| v.contains("Alquiler 66000")));
        let t = pc.core.transfers(None, None);
        assert_eq!(t.len(), t.iter().map(|x| x.date.clone()).collect::<HashSet<_>>().len());
        assert_eq!(pc.core.apply_pending() + phone.core.apply_pending(), 0);
        let orphan: i64 = pc.core.conn.query_row("SELECT COUNT(*) FROM interest_postings p WHERE transaction_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM transactions t WHERE t.id = p.transaction_id AND t.source = 'intereses')", [], |r| r.get(0)).unwrap();
        assert_eq!(orphan, 0, "cada interés sigue unido a su apunte");
    }

    #[test]
    fn categorias_objetivos_y_cuentas() {
        let (mut pc, mut phone, mut cloud) = pair();
        pc.core.save_goal(None, "Viaje", "✈️", 100000, None).unwrap();
        let unused = pc.core.save_category(None, "Sin uso", "gasto", "📦", "#111111", 0, false).unwrap();
        settle(&mut pc, &mut phone, &mut cloud);
        // La misma categoría nueva en los dos, y usada en los dos.
        for (d, cents) in [(&mut pc, 100), (&mut phone, 200)] {
            let c = d.core.save_category(None, "Gimnasio", "gasto", "🏋️", "#222222", 0, false).unwrap();
            d.core.create_tx(&TxInput { ty: "gasto".into(), amount_cents: cents, category_id: Some(c), note: "Cuota".into(), account: "Banco".into(), date: "2026-04-01".into(), ..Default::default() }).unwrap();
        }
        // Cada uno aporta al objetivo.
        let g = pc.core.goals()[0].id;
        pc.core.goal_add(g, 1000).unwrap();
        phone.core.goal_add(g, 500).unwrap();
        // El PC borra una categoría que el iPhone acaba de usar.
        pc.core.delete_category(unused).unwrap();
        phone.core.create_tx(&TxInput { ty: "gasto".into(), amount_cents: 900, category_id: Some(unused), note: "La usa".into(), account: "Banco".into(), date: "2026-04-02".into(), ..Default::default() }).unwrap();
        // El PC cambia el nombre de la cuenta mientras el iPhone apunta en la vieja.
        pc.core.rename_account("Banco", "Banco Nuevo").unwrap();
        settle(&mut pc, &mut phone, &mut cloud);
        let v = pc.view();
        assert_eq!(v.iter().filter(|x| x.contains("Cuota") && x.contains("Gimnasio")).count(), 2, "{v:?}");
        assert_eq!(pc.core.categories(true).iter().filter(|c| c.name == "Gimnasio").count(), 1);
        assert!(v.iter().any(|x| x.contains("meta Viaje 1500")), "{v:?}");
        assert!(v.iter().any(|x| x.contains("La usa 900 Sin uso Banco Nuevo")), "{v:?}");
        assert_eq!(pc.core.accounts().len(), 1, "{v:?}");
    }

    #[test]
    fn inversiones_y_nominas() {
        let (mut pc, mut phone, mut cloud) = pair();
        pc.core.save_investment(None, "Fondo", "manual", "", 10.0, 100000, Some(100.0)).unwrap();
        settle(&mut pc, &mut phone, &mut cloud);
        let inv = pc.core.portfolio().items[0].id;
        pc.core.add_op(inv, "compra", 2.0, 20000, "2026-05-01").unwrap();
        phone.core.add_op(inv, "compra", 3.0, 30000, "2026-05-02").unwrap();
        let d = Draft { employer: "Empresa Demo SL".into(), kind: "mensual".into(), period_from: "2026-04-01".into(), period_to: "2026-04-30".into(), pay_date: "2026-04-30".into(), gross_cents: 200000, net_cents: 160000, lines: vec![Default::default(), Default::default()], ..Default::default() };
        phone.spend(1, "Descoloca", "2026-05-03");
        pc.core.save_payslip(None, &d, "tabla", "Banco", Default::default()).unwrap();
        settle(&mut pc, &mut phone, &mut cloud);
        let p = &phone.core.portfolio().items[0];
        assert_eq!((p.units, p.cost_cents), (15.0, 150000));
        let slip = &phone.core.payslips()[0];
        assert_eq!(phone.core.transaction(slip.tx_id.unwrap()).unwrap().amount_cents, 160000);
        assert_eq!(slip.d.lines.len(), 2);
        // El iPhone borra la inversión entera.
        phone.core.delete_investment(inv).unwrap();
        settle(&mut pc, &mut phone, &mut cloud);
    }

    /// Los dos apuntan la misma aportación; uno ya sabe a qué precio entró.
    #[test]
    fn aportacion_en_curso_en_los_dos() {
        use crate::ledger::investments::{Plan, PriceResult};
        for pc_knows in [true, false] {
            let (mut pc, mut phone, mut cloud) = pair();
            let plan = Plan { amount_cents: 15000, day: 1, from_account: "Banco".into() };
            let id = pc.core.create_investment_with_plan("Fondo", "yahoo", "0P0000TEST.F", 0.0, 0, None, &plan).unwrap();
            let op = pc.core.replay_ops(id).unwrap().ops[0].id;
            pc.core.delete_op(op).unwrap();
            pc.core.conn.execute("DELETE FROM transactions WHERE source = 'recurrente'", []).unwrap();
            settle(&mut pc, &mut phone, &mut cloud);
            // Empieza el mes: cada uno apunta la suya sin hablar con el otro.
            for d in [&mut pc, &mut phone] {
                d.core.conn.execute("UPDATE recurring SET last_applied = NULL, start_month = ?", [crate::util::current_month()]).unwrap();
                assert!(d.core.apply_pending() >= 1);
            }
            let m = crate::util::current_month();
            let nav = PriceResult { key: "yahoo:0p0000test.f".into(), price: Ok((12.0, "valor".into())), history: vec![(format!("{m}-01"), 10.0), (format!("{m}-02"), 12.0)] };
            if pc_knows { &mut pc } else { &mut phone }.core.store_prices(&[nav]);
            settle(&mut pc, &mut phone, &mut cloud);
            for d in [&pc, &phone] {
                let i = &d.core.portfolio().items[0];
                assert_eq!((i.units, i.cost_cents, i.pending_cents), (12.5, 15000, 0), "pc_knows {pc_knows}");
                assert_eq!(d.core.replay_ops(i.id).unwrap().ops.len(), 1);
            }
            // Uno cuadra con el bróker mientras el otro solo lo tiene estimado.
            phone.core.set_units(id, 12.48).unwrap();
            settle(&mut pc, &mut phone, &mut cloud);
            assert_eq!(pc.core.portfolio().items[0].units, 12.48);
        }
    }

    /// Los dos ya tenían datos al enlazarse: se unen sin repetir lo igual.
    #[test]
    fn primer_enlace_con_datos_en_los_dos() {
        let (mut pc, mut phone, mut cloud) = (Device::new(), Device::new(), Cloud { data: None, version: 0 });
        pc.core.conn.execute("UPDATE categories SET id = id + 100", []).unwrap(); // otra numeración
        for d in [&mut pc, &mut phone] {
            let ropa = d.core.resolve_category("Ropa", "gasto");
            d.core.create_tx(&TxInput { ty: "gasto".into(), amount_cents: 4000, category_id: ropa, note: "Abrigo".into(), account: "Banco".into(), date: "2026-01-10".into(), ..Default::default() }).unwrap();
        }
        pc.spend(1, "Del PC", "2026-01-11");
        phone.spend(2, "Del iPhone", "2026-01-11");
        settle(&mut pc, &mut phone, &mut cloud);
        let v = pc.view();
        assert_eq!(v.iter().filter(|x| x.contains("Abrigo 4000 Ropa")).count(), 1, "{v:?}");
        assert_eq!(pc.core.transactions(&TxFilter { limit: 9, ..Default::default() }).total_count, 3);
        assert_eq!(pc.core.categories(true).len(), Device::new().core.categories(true).len());
    }

    /// Se subió, pero la respuesta se perdió y aquí se siguió editando.
    #[test]
    fn respuesta_perdida() {
        let (mut pc, mut phone, mut cloud) = pair();
        let id = phone.spend(900, "Cena", "2026-06-01");
        phone.stamp("2001-01-03 09:00:00");
        cloud.data = Some(phone.core.outgoing().unwrap());
        cloud.version += 1;
        let t = phone.core.transaction(id).unwrap();
        phone.core.update_tx(id, &TxInput { ty: "gasto".into(), amount_cents: 950, category_id: t.category_id, note: "Cena".into(), account: t.account, date: t.date, ..Default::default() }).unwrap();
        settle(&mut pc, &mut phone, &mut cloud);
        assert_eq!(pc.view().iter().filter(|v| v.contains("Cena")).collect::<Vec<_>>().len(), 1);
        assert!(pc.view().iter().any(|v| v.contains("Cena 950")));
    }

    /// Los km se completan en el iPhone mientras en el PC se corrige el importe.
    #[test]
    fn repostaje_a_medias_en_los_dos() {
        let (mut pc, mut phone, mut cloud) = pair();
        phone.spend(6000, "Gasolina", "2026-06-01");
        settle(&mut pc, &mut phone, &mut cloud);
        let edit = |d: &mut Device, cents: i64, price: i64, km: i64| {
            let t = d.core.transactions(&TxFilter { q: Some("Gasolina".into()), limit: 1, ..Default::default() }).items[0].clone();
            d.core.update_tx(t.id, &TxInput { ty: t.ty, amount_cents: cents, category_id: t.category_id, note: t.note, account: t.account, date: t.date, tags: t.tags, fuel_price: price, fuel_km: km, ..Default::default() }).unwrap();
        };
        edit(&mut phone, 6000, 1500, 480);
        edit(&mut pc, 6100, 0, 0);
        settle(&mut pc, &mut phone, &mut cloud);
        for d in [&pc, &phone] {
            let f = d.core.fuel_stats().fills;
            assert_eq!(f.iter().map(|f| (f.tx.amount_cents, f.tx.fuel_price, f.tx.fuel_km)).collect::<Vec<_>>(), [(6100, 1500, 480)]);
        }
    }

    /// Se restaura en el PC una copia de antes de sincronizar: lo que llegó
    /// después no se toma por borrado.
    #[test]
    fn restaurar_una_copia_antigua() {
        let (mut pc, mut phone, mut cloud) = pair();
        let old = (pc.core.outgoing().unwrap(), pc.version);
        phone.spend(4321, "Posterior", "2026-06-02");
        settle(&mut pc, &mut phone, &mut cloud);
        pc.core.replace_all(db::from_bytes(&old.0).unwrap());
        let packed = pack_base(pc.version, pc.base.as_ref().unwrap());
        assert!(unpack_base(&packed, pc.version).is_some() && unpack_base(&packed, pc.version + 1).is_some() && unpack_base(b"x", 9).is_none());
        pc.base = unpack_base(&packed, old.1).map(<[u8]>::to_vec);
        assert!(pc.base.is_none());
        pc.version = old.1;
        pc.sync(&mut cloud);
        phone.sync(&mut cloud);
        pc.sync(&mut cloud);
        assert_eq!(pc.view(), phone.view());
        assert_eq!(pc.view().iter().filter(|v| v.contains("Posterior 4321")).count(), 1);
        assert_eq!(pc.core.transactions(&TxFilter { limit: 9, ..Default::default() }).total_count, 3);
    }

    #[test]
    fn los_ajustes_de_cada_aparato_no_viajan() {
        let (mut pc, mut phone, mut cloud) = pair();
        pc.core.set_setting("backup_dir", "D:\\copias").unwrap();
        pc.core.set_cloud_link(Some(&Link { url: "https://x/".into(), token: "SECRETO-PC".into(), version: 3 })).unwrap();
        phone.core.set_setting("tema", "claro").unwrap();
        pc.core.set_global_budget(140000).unwrap();
        settle(&mut pc, &mut phone, &mut cloud);
        assert_eq!(phone.core.setting("backup_dir"), None);
        assert_eq!(phone.core.setting("tema").as_deref(), Some("claro"));
        assert_eq!(phone.core.global_budget_cents(), 140000);
        assert_eq!(pc.core.cloud_link().unwrap(), Link { url: "https://x".into(), token: "SECRETO-PC".into(), version: 3 });
        let sent = cloud.data.clone().unwrap();
        for secret in ["SECRETO-PC", "copias"] {
            assert!(!sent.windows(secret.len()).any(|w| w == secret.as_bytes()), "«{secret}» no sale del aparato");
        }
        pc.core.set_cloud_link(None).unwrap();
        assert!(pc.core.cloud_link().is_none());
    }

    #[test]
    fn una_version_mas_nueva_no_se_toca() {
        let (_, mut phone, mut cloud) = pair();
        let mut c = db::from_bytes(cloud.data.as_ref().unwrap()).unwrap();
        c.execute("UPDATE app_settings SET value = '99' WHERE key = 'esquema'", []).unwrap();
        cloud.data = Some(db::to_bytes(&mut c).unwrap());
        let before = phone.view();
        phone.spend(1, "x", "2026-07-01");
        assert!(phone.core.receive(phone.base.as_deref(), cloud.data.as_ref().unwrap()).unwrap_err().contains("actualiza"));
        assert_eq!(phone.view().len(), before.len() + 1);
        assert!(phone.core.receive(phone.base.as_deref(), b"basura").is_err());
    }

    /// Cientos de cambios al azar en los dos lados: nada se pierde ni se repite.
    #[test]
    fn al_azar() {
        let mut seed = 7u64;
        let mut rnd = |n: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) % n
        };
        let (mut pc, mut phone, mut cloud) = pair();
        let mut alive: HashMap<String, i64> = HashMap::from([("Pan".into(), 1000), ("Luz".into(), 2000)]);
        for round in 0..30 {
            let mut touched: HashSet<String> = HashSet::new();
            for step in 0..10 {
                let who = rnd(2);
                let d = if who == 0 { &mut pc } else { &mut phone };
                let list = d.core.transactions(&TxFilter { limit: usize::MAX, ..Default::default() }).items;
                match rnd(4) {
                    0 | 1 => {
                        let note = format!("n{round}-{step}-{who}");
                        let cents = 1 + rnd(9999) as i64;
                        let id = d.spend(cents, &note, "2026-05-05");
                        d.core.conn.execute("UPDATE transactions SET created_at = ? WHERE id = ?", params![format!("2026-01-0{} {round:02}:{step:02}:00", 4 + who), id]).unwrap();
                        touched.insert(note.clone());
                        alive.insert(note, cents);
                    }
                    op => {
                        let Some(t) = list.get(rnd(list.len().max(1) as u64) as usize) else { continue };
                        // Cada movimiento, en un solo aparato por ronda.
                        if !touched.insert(t.note.clone()) {
                            continue;
                        }
                        if op == 2 {
                            d.core.delete_tx(t.id).unwrap();
                            alive.remove(&t.note);
                        } else {
                            let cents = 1 + rnd(9999) as i64;
                            d.core.update_tx(t.id, &TxInput { ty: "gasto".into(), amount_cents: cents, category_id: t.category_id, note: t.note.clone(), account: t.account.clone(), date: t.date.clone(), ..Default::default() }).unwrap();
                            alive.insert(t.note.clone(), cents);
                        }
                    }
                }
            }
            if rnd(2) == 0 {
                pc.sync(&mut cloud);
                phone.sync(&mut cloud);
                pc.sync(&mut cloud);
            } else {
                phone.sync(&mut cloud);
                pc.sync(&mut cloud);
                phone.sync(&mut cloud);
            }
            assert_eq!(pc.view(), phone.view(), "ronda {round}");
            let now: HashMap<String, i64> = pc.core.transactions(&TxFilter { limit: usize::MAX, ..Default::default() }).items.iter().map(|t| (t.note.clone(), t.amount_cents)).collect();
            assert_eq!(now, alive, "ronda {round}");
        }
        assert!(alive.len() > 20);
    }
}
