//! Inversiones: posiciones, operaciones y precios.
//!
//! La posición se lleva con coste medio, como los brókers; para la renta, cada
//! venta usa el coste de las participaciones más antiguas (FIFO), que es lo
//! que pide Hacienda. Vender todo deja la posición cerrada, con su historial.
//!
//! La red nunca se toca desde el hilo de la interfaz: `fetch_prices` y
//! `search_symbols` son funciones puras de red que la UI lanza en un hilo, y
//! luego guarda los resultados con `store_prices`.

use std::collections::HashMap;
use std::time::Duration;

use rusqlite::{OptionalExtension, params};

use super::{Core, R, SqlErr, err};
use crate::util;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) FinanZillo/2.0";

#[derive(Clone, Debug, Default)]
pub struct Investment {
    pub id: i64,
    pub name: String,
    pub provider: String,
    pub symbol: String,
    pub units: f64,
    pub cost_cents: i64,
    pub manual_price: Option<f64>,
    pub price_eur: Option<f64>,
    pub price_fetched_at: Option<String>,
    /// Bolsa y hora de la cotización.
    pub price_source: Option<String>,
    /// None si aún no hay precio.
    pub value_cents: Option<i64>,
    pub history: Vec<(String, f64)>,
    /// Ganancia de las ventas (solo se calcula en las cerradas).
    pub realized_cents: i64,
}

impl Investment {
    /// Vendida entera: solo queda su historial.
    pub fn closed(&self) -> bool {
        self.units <= 0.0 && self.cost_cents == 0
    }

    pub fn gain_cents(&self) -> Option<i64> {
        self.value_cents.map(|v| v - self.cost_cents)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Portfolio {
    pub items: Vec<Investment>,
    /// Lo que no tiene precio cuenta por lo invertido, no como cero.
    pub value_cents: i64,
    pub cost_cents: i64,
    /// Posiciones abiertas sin precio.
    pub unpriced: usize,
}

impl Portfolio {
    pub fn gain_cents(&self) -> i64 {
        self.value_cents - self.cost_cents
    }
}

#[derive(Clone, Debug)]
pub struct Op {
    pub id: i64,
    pub ty: String,
    pub units: f64,
    pub amount_cents: i64,
    pub date: String,
}

/// Venta con la ganancia que se declara: salen primero las participaciones más
/// antiguas (FIFO, art. 37.2 de la LIRPF).
#[derive(Clone, Debug)]
pub struct Sale {
    pub date: String,
    pub gain_cents: i64,
}

#[derive(Clone, Debug, Default)]
pub struct OpsReplay {
    pub ops: Vec<Op>,
    pub units: f64,
    pub cost_cents: i64,
    /// Ganancia de las ventas a coste medio (cuadra con la posición).
    pub realized_gain_cents: i64,
    pub sales: Vec<Sale>,
}

/// Margen al comparar participaciones (se guardan con 9 decimales).
const EPS: f64 = 1e-9;

/// Lotes de compra para FIFO: (unidades, coste en céntimos).
#[derive(Default)]
struct Lots {
    lots: Vec<(f64, f64)>,
    /// Coste apuntado cuando no había participaciones.
    pending: f64,
}

impl Lots {
    fn buy(&mut self, units: f64, cost: f64) {
        self.lots.push((units, cost + std::mem::take(&mut self.pending)));
    }

    /// Un ajuste reparte unidades y coste entre los lotes, en proporción.
    fn adjust(&mut self, units: f64, mut cost: f64) {
        let total: f64 = self.lots.iter().map(|l| l.0).sum();
        if units != 0.0 {
            if total > EPS && total + units > EPS {
                let k = (total + units) / total;
                self.lots.iter_mut().for_each(|l| l.0 *= k);
            } else if total <= EPS && units > 0.0 {
                self.buy(units, std::mem::take(&mut cost));
            } else {
                self.pending += self.lots.drain(..).map(|l| l.1).sum::<f64>();
            }
        }
        if cost != 0.0 {
            let (u, c) = self.lots.iter().fold((0.0, 0.0), |a, l| (a.0 + l.0, a.1 + l.1));
            if self.lots.is_empty() {
                self.pending += cost;
            } else if c > 0.0 {
                self.lots.iter_mut().for_each(|l| l.1 *= (c + cost) / c);
            } else {
                self.lots.iter_mut().for_each(|l| l.1 += cost * l.0 / u);
            }
        }
    }

    /// Saca `units` de los lotes más antiguos y devuelve lo que costaron.
    fn sell(&mut self, mut units: f64) -> f64 {
        let mut cost = 0.0;
        while units > EPS && !self.lots.is_empty() {
            let (u, c) = self.lots[0];
            if units >= u - EPS {
                cost += c;
                units -= u;
                self.lots.remove(0);
            } else {
                let part = c * units / u;
                cost += part;
                self.lots[0] = (u - units, c - part);
                units = 0.0;
            }
        }
        cost
    }
}

#[derive(Clone, Debug)]
pub struct SymbolHit {
    pub symbol: String,
    pub name: String,
    pub exchange: String,
}

pub struct PriceResult {
    pub key: String,
    /// Precio en EUR y de dónde sale.
    pub price: Result<(f64, String), String>,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(8)))
        .user_agent(UA)
        .build()
        .into()
}

fn get_json(agent: &ureq::Agent, url: &str) -> Result<serde_json::Value, String> {
    let mut res = agent.get(url).header("Accept", "application/json").call().map_err(|e| match e {
        ureq::Error::StatusCode(404) => "404".to_string(),
        ureq::Error::StatusCode(c) => format!("HTTP {c}"),
        _ => "Sin conexión con el servidor de precios".to_string(),
    })?;
    res.body_mut().read_json::<serde_json::Value>().map_err(|e| e.to_string())
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

struct Quote {
    price: f64,
    currency: String,
    /// Hora de la última cotización (segundos Unix).
    time: Option<i64>,
    exchange: String,
}

fn yahoo_quote(agent: &ureq::Agent, symbol: &str) -> Result<(f64, String), String> {
    yahoo_quote_full(agent, symbol).map(|q| (q.price, q.currency))
}

fn yahoo_quote_full(agent: &ureq::Agent, symbol: &str) -> Result<Quote, String> {
    let url = format!("https://query1.finance.yahoo.com/v8/finance/chart/{}?range=1d&interval=1d", enc(symbol));
    let data = get_json(agent, &url).map_err(|e| {
        if e == "404" {
            format!("«{symbol}» no existe en Yahoo: usa el buscador (las bolsas europeas llevan sufijo: .DE, .MC, .AS, .L)")
        } else {
            e
        }
    })?;
    let meta = &data["chart"]["result"][0]["meta"];
    let price = meta["regularMarketPrice"].as_f64().ok_or("Símbolo no encontrado en Yahoo")?;
    let currency = meta["currency"].as_str().unwrap_or("EUR").to_string();
    let exchange = meta["fullExchangeName"].as_str().or(meta["exchangeName"].as_str()).unwrap_or("").to_string();
    Ok(Quote { price, currency, time: meta["regularMarketTime"].as_i64(), exchange })
}

/// Una cotización de más de una semana no vale: hay bolsas secundarias donde
/// un ETF apenas cotiza y Yahoo devuelve un precio de hace años.
const MAX_QUOTE_AGE_DAYS: i64 = 7;

fn quote_age_days(q: &Quote) -> Option<i64> {
    q.time.map(|t| (chrono::Utc::now().timestamp() - t) / 86400)
}

fn quote_when(q: &Quote) -> String {
    q.time
        .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
        .map(|d| d.with_timezone(&chrono::Local).format("%d/%m %H:%M").to_string())
        .unwrap_or_default()
}

/// Precio en EUR por unidad y de dónde sale («Xetra · 08/12 17:29»).
/// `fx` cachea los tipos de cambio de esta tanda.
fn fetch_one(agent: &ureq::Agent, provider: &str, symbol: &str, fx: &mut HashMap<String, f64>) -> Result<(f64, String), String> {
    if provider == "coingecko" {
        let id = symbol.to_lowercase();
        let data = get_json(agent, &format!("https://api.coingecko.com/api/v3/simple/price?ids={}&vs_currencies=eur", enc(&id)))?;
        return data[&id]["eur"].as_f64().map(|p| (p, "CoinGecko".to_string())).ok_or_else(|| "Id no encontrado en CoinGecko".to_string());
    }
    let q = yahoo_quote_full(agent, symbol)?;
    if let Some(age) = quote_age_days(&q).filter(|a| *a > MAX_QUOTE_AGE_DAYS) {
        // ¿Cotiza al día en Xetra? Se sugiere ese símbolo.
        let base = symbol.split('.').next().unwrap_or(symbol);
        let alt = format!("{base}.DE");
        let hint = if !alt.eq_ignore_ascii_case(symbol) {
            yahoo_quote_full(agent, &alt)
                .ok()
                .filter(|a| quote_age_days(a).is_some_and(|d| d <= MAX_QUOTE_AGE_DAYS))
                .map(|a| format!(" Usa «{alt}» ({}, {} {} hoy).", a.exchange, format!("{:.2}", a.price).replace('.', ","), a.currency))
                .unwrap_or_default()
        } else {
            String::new()
        };
        return Err(format!("el precio en {} es de hace {age} días (no se usa).{hint}", if q.exchange.is_empty() { "esa bolsa".to_string() } else { q.exchange.clone() }));
    }
    let source = format!("{} · {}", q.exchange, quote_when(&q)).trim_matches([' ', '·']).to_string();
    if q.currency.eq_ignore_ascii_case("EUR") {
        return Ok((q.price, source));
    }
    let cur = q.currency;
    let base = if cur == "GBp" { "GBP".to_string() } else { cur.to_uppercase() };
    let rate = match fx.get(&base) {
        Some(r) => *r,
        None => {
            let (r, _) = yahoo_quote(agent, &format!("EUR{base}=X"))?;
            fx.insert(base.clone(), r);
            r
        }
    };
    let p = if cur == "GBp" { q.price / 100.0 } else { q.price };
    Ok((p / rate, format!("{source} · en {base}, convertido a EUR")))
}

/// Descarga precios (en un hilo de fondo). Entrada: (proveedor, símbolo).
pub fn fetch_prices(items: Vec<(String, String)>) -> Vec<PriceResult> {
    let agent = agent();
    let mut fx = HashMap::new();
    items
        .into_iter()
        .map(|(p, s)| PriceResult { key: format!("{p}:{}", s.to_lowercase()), price: fetch_one(&agent, &p, &s, &mut fx) })
        .collect()
}

/// Buscador de símbolos (en un hilo de fondo).
pub fn search_symbols(provider: &str, query: &str) -> Vec<SymbolHit> {
    let agent = agent();
    if provider == "coingecko" {
        let Ok(d) = get_json(&agent, &format!("https://api.coingecko.com/api/v3/search?query={}", enc(query))) else {
            return vec![];
        };
        return d["coins"]
            .as_array()
            .map(|a| {
                a.iter()
                    .take(8)
                    .map(|c| SymbolHit {
                        symbol: c["id"].as_str().unwrap_or("").into(),
                        name: format!("{} ({})", c["name"].as_str().unwrap_or(""), c["symbol"].as_str().unwrap_or("").to_uppercase()),
                        exchange: "CoinGecko".into(),
                    })
                    .collect()
            })
            .unwrap_or_default();
    }
    let yahoo = |q: &str| -> Vec<SymbolHit> {
        let Ok(d) = get_json(&agent, &format!("https://query1.finance.yahoo.com/v1/finance/search?q={}&quotesCount=8&newsCount=0", enc(q)))
        else {
            return vec![];
        };
        d["quotes"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter(|x| {
                        x["symbol"].is_string()
                            && ["EQUITY", "ETF", "MUTUALFUND", "INDEX", "CRYPTOCURRENCY"].contains(&x["quoteType"].as_str().unwrap_or(""))
                    })
                    .map(|x| SymbolHit {
                        symbol: x["symbol"].as_str().unwrap_or("").into(),
                        name: x["shortname"].as_str().or(x["longname"].as_str()).unwrap_or("").into(),
                        exchange: x["exchDisp"].as_str().or(x["exchange"].as_str()).unwrap_or("").into(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut r = yahoo(query);
    if r.is_empty() {
        if let Some(last) = query.split_whitespace().last().filter(|_| query.split_whitespace().count() > 1) {
            r = yahoo(last);
        }
    }
    // Primero Xetra: es donde cotizan al día los ETF europeos en euros (la
    // que suelen usar los brókers); las bolsas regionales pueden ir con retraso.
    r.sort_by_key(|h| !h.exchange.to_uppercase().contains("XETRA"));
    r
}

impl Core {
    pub fn portfolio(&self) -> Portfolio {
        let rows: Vec<Investment> = self
            .conn
            .prepare("SELECT id, name, provider, symbol, units, cost_cents, manual_price FROM investments WHERE archived = 0 ORDER BY name")
            .and_then(|mut st| {
                st.query_map([], |r| {
                    Ok(Investment {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        provider: r.get(2)?,
                        symbol: r.get(3)?,
                        units: r.get(4)?,
                        cost_cents: r.get(5)?,
                        manual_price: r.get(6)?,
                        ..Default::default()
                    })
                })
                .map(|it| it.flatten().collect())
            })
            .unwrap_or_default();
        let from = util::fmt_date(util::today() - chrono::Duration::days(31));
        let mut items = Vec::new();
        let (mut value, mut cost, mut unpriced) = (0, 0, 0);
        for mut inv in rows {
            if inv.closed() {
                inv.realized_cents = self.replay_ops(inv.id).map(|r| r.realized_gain_cents).unwrap_or(0);
                inv.value_cents = Some(0);
                items.push(inv);
                continue;
            }
            if inv.provider == "manual" {
                inv.price_eur = inv.manual_price;
            } else {
                let key = format!("{}:{}", inv.provider, inv.symbol.to_lowercase());
                if let Some((p, at, src)) = self
                    .conn
                    .query_row("SELECT price, fetched_at, source FROM price_cache WHERE key = ?", [key], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))
                    .optional()
                    .ok()
                    .flatten()
                {
                    inv.price_eur = Some(p);
                    inv.price_fetched_at = Some(at);
                    inv.price_source = Some(src).filter(|s| !s.is_empty());
                }
            }
            inv.value_cents = inv.price_eur.map(|p| (inv.units * p * 100.0).round() as i64);
            inv.history = self
                .conn
                .prepare("SELECT date, price FROM investment_prices WHERE investment_id = ? AND date >= ? ORDER BY date")
                .and_then(|mut st| st.query_map(params![inv.id, from], |r| Ok((r.get(0)?, r.get(1)?))).map(|it| it.flatten().collect()))
                .unwrap_or_default();
            value += inv.value_cents.unwrap_or(inv.cost_cents);
            unpriced += inv.value_cents.is_none() as usize;
            cost += inv.cost_cents;
            items.push(inv);
        }
        items.sort_by_key(Investment::closed);
        Portfolio { items, value_cents: value, cost_cents: cost, unpriced }
    }

    /// Lo que hay que pedir a la red (posiciones no manuales).
    pub fn price_requests(&self) -> Vec<(String, String)> {
        self.portfolio()
            .items
            .into_iter()
            .filter(|i| i.provider != "manual" && !i.symbol.is_empty() && !i.closed())
            .map(|i| (i.provider, i.symbol))
            .collect()
    }

    /// ¿Hace falta refrescar? (algún precio con más de 15 minutos o sin precio)
    pub fn prices_stale(&self) -> bool {
        self.portfolio().items.iter().any(|i| {
            i.provider != "manual"
                && !i.closed()
                && i.price_fetched_at.as_deref().is_none_or(|at| {
                    chrono::NaiveDateTime::parse_from_str(at, "%Y-%m-%d %H:%M:%S")
                        .map(|t| (chrono::Local::now().naive_local() - t).num_minutes() >= 15)
                        .unwrap_or(true)
                })
        })
    }

    /// Guarda precios descargados, la foto diaria de cada posición y la del
    /// patrimonio. Sin nada que descargar, vale para la foto de las manuales.
    pub fn store_prices(&mut self, results: &[PriceResult]) -> Vec<String> {
        let mut errors = Vec::new();
        for r in results {
            match &r.price {
                Ok((p, source)) => {
                    let _ = self.conn.execute(
                        "INSERT INTO price_cache (key, price, fetched_at, source) VALUES (?, ?, datetime('now', 'localtime'), ?)
                         ON CONFLICT(key) DO UPDATE SET price = excluded.price, fetched_at = excluded.fetched_at, source = excluded.source",
                        params![r.key, p, source],
                    );
                }
                Err(e) => errors.push(format!("{}: {e}", r.key.split_once(':').map(|x| x.1).unwrap_or(&r.key).to_uppercase())),
            }
        }
        let pf = self.portfolio();
        let today = util::today_str();
        let mut changed = results.iter().filter(|r| r.price.is_ok()).count();
        for i in &pf.items {
            if let Some(p) = i.price_eur {
                changed += self
                    .conn
                    .execute(
                        "INSERT INTO investment_prices (investment_id, date, price) VALUES (?, ?, ?)
                         ON CONFLICT(investment_id, date) DO UPDATE SET price = excluded.price WHERE price <> excluded.price",
                        params![i.id, today, p],
                    )
                    .unwrap_or(0);
            }
        }
        if !pf.items.is_empty() && pf.items.iter().all(|i| i.value_cents.is_some()) {
            changed += self
                .conn
                .execute(
                    "INSERT INTO networth_snapshots (date, investments_cents) VALUES (?, ?)
                     ON CONFLICT(date) DO UPDATE SET investments_cents = excluded.investments_cents WHERE investments_cents <> excluded.investments_cents",
                    params![today, pf.value_cents],
                )
                .unwrap_or(0);
        }
        if changed > 0 {
            self.touch();
        }
        errors
    }

    pub fn save_investment(
        &mut self,
        id: Option<i64>,
        name: &str,
        provider: &str,
        symbol: &str,
        units: f64,
        cost_cents: i64,
        manual_price: Option<f64>,
    ) -> R<i64> {
        let name = name.trim();
        if name.is_empty() {
            return err("Falta el nombre");
        }
        if !["yahoo", "coingecko", "manual"].contains(&provider) {
            return err("Fuente de precio no válida");
        }
        let symbol: String = symbol.trim().chars().take(40).collect();
        if provider != "manual" && symbol.is_empty() {
            return err("Falta el símbolo (ticker)");
        }
        if !units.is_finite() || units < 0.0 || (units == 0.0 && id.is_none()) {
            return err("Unidades no válidas");
        }
        if cost_cents < 0 {
            return err("Coste no válido");
        }
        if provider == "manual" && manual_price.is_none_or(|p| p < 0.0) {
            return err("Pon el precio por unidad");
        }
        let today = util::today_str();
        let rid = match id {
            None => {
                self.conn
                    .execute(
                        "INSERT INTO investments (name, provider, symbol, units, cost_cents, manual_price) VALUES (?, ?, ?, ?, ?, ?)",
                        params![name, provider, symbol, units, cost_cents, manual_price],
                    )
                    .e()?;
                let nid = self.conn.last_insert_rowid();
                self.conn
                    .execute(
                        "INSERT INTO investment_ops (investment_id, type, units, amount_cents, date) VALUES (?, 'compra', ?, ?, ?)",
                        params![nid, units, cost_cents, today],
                    )
                    .e()?;
                nid
            }
            Some(id) => {
                let old_units: f64 = self
                    .conn
                    .query_row("SELECT units FROM investments WHERE id = ?", [id], |r| r.get(0))
                    .map_err(|_| "Inversión no encontrada".to_string())?;
                if units == 0.0 && old_units > 0.0 {
                    return err("Para cerrar la posición, apunta la venta en «Compras y ventas»");
                }
                self.atomic(|core| {
                    core.conn
                        .execute(
                            "UPDATE investments SET name = ?, provider = ?, symbol = ?, manual_price = ? WHERE id = ?",
                            params![name, provider, symbol, manual_price, id],
                        )
                        .e()?;
                    core.correct_position(id, units, cost_cents)
                })?;
                id
            }
        };
        self.touch();
        Ok(rid)
    }

    pub fn delete_investment(&mut self, id: i64) -> R<()> {
        self.conn.execute("DELETE FROM investment_ops WHERE investment_id = ?", [id]).e()?;
        self.conn.execute("DELETE FROM investment_prices WHERE investment_id = ?", [id]).e()?;
        self.conn.execute("DELETE FROM investments WHERE id = ?", [id]).e()?;
        self.touch();
        Ok(())
    }

    /// Una posición antigua sin operaciones: se crea la de su compra, para que
    /// recalcular desde el historial no la deje a cero.
    pub(super) fn ensure_ops(&mut self, inv_id: i64) -> R<()> {
        self.conn
            .execute(
                "INSERT INTO investment_ops (investment_id, type, units, amount_cents, date)
                 SELECT id, 'compra', units, cost_cents, substr(created_at, 1, 10) FROM investments
                 WHERE id = ?1 AND units > 0 AND NOT EXISTS (SELECT 1 FROM investment_ops WHERE investment_id = ?1)",
                [inv_id],
            )
            .e()?;
        Ok(())
    }

    /// Corrige unidades y coste sin perder el historial: si solo hay la compra
    /// inicial, se corrige esa; si no, se apunta un ajuste con la diferencia.
    fn correct_position(&mut self, inv_id: i64, units: f64, cost_cents: i64) -> R<()> {
        self.ensure_ops(inv_id)?;
        let rep = self.replay_ops(inv_id)?;
        let du = ((units - rep.units) * 1e9).round() / 1e9;
        let dc = cost_cents - rep.cost_cents;
        if du == 0.0 && dc == 0 {
            return Ok(());
        }
        match rep.ops.as_slice() {
            [op] if op.ty == "compra" => {
                self.conn.execute("UPDATE investment_ops SET units = ?, amount_cents = ? WHERE id = ?", params![units, cost_cents, op.id]).e()?;
            }
            ops => {
                let last = ops.last().map(|o| o.date.clone()).unwrap_or_default();
                self.conn
                    .execute(
                        "INSERT INTO investment_ops (investment_id, type, units, amount_cents, date) VALUES (?, 'ajuste', ?, ?, ?)",
                        params![inv_id, du, dc, util::today_str().max(last)],
                    )
                    .e()?;
            }
        }
        self.sync_from_ops(inv_id)?;
        Ok(())
    }

    /// ¿Tiene ventas? (cuentan en la renta de su año)
    pub fn has_sales(&self, inv_id: i64) -> bool {
        self.conn
            .query_row("SELECT 1 FROM investment_ops WHERE investment_id = ? AND type = 'venta' LIMIT 1", [inv_id], |_| Ok(()))
            .optional()
            .ok()
            .flatten()
            .is_some()
    }

    /// Precio de un día pasado: el último guardado hasta entonces.
    pub(super) fn price_on(&self, inv_id: i64, date: &str) -> Option<f64> {
        let past = || -> Option<f64> {
            self.conn
                .query_row("SELECT price FROM investment_prices WHERE investment_id = ? AND date <= ? ORDER BY date DESC LIMIT 1", params![inv_id, date], |r| r.get(0))
                .optional()
                .ok()
                .flatten()
        };
        let p = if date >= util::today_str().as_str() { self.cached_price_eur(inv_id).or_else(past) } else { past().or_else(|| self.cached_price_eur(inv_id)) };
        p.filter(|p| *p > 0.0)
    }

    /// Recorre las operaciones: posición a coste medio y ventas con FIFO.
    pub fn replay_ops(&self, inv_id: i64) -> R<OpsReplay> {
        let ops: Vec<Op> = self
            .conn
            .prepare("SELECT id, type, units, amount_cents, date FROM investment_ops WHERE investment_id = ? ORDER BY date, id")
            .and_then(|mut st| {
                st.query_map([inv_id], |r| Ok(Op { id: r.get(0)?, ty: r.get(1)?, units: r.get(2)?, amount_cents: r.get(3)?, date: r.get(4)? }))
                    .map(|it| it.flatten().collect())
            })
            .e()?;
        let (mut units, mut cost, mut realized) = (0.0f64, 0i64, 0i64);
        let mut lots = Lots::default();
        let mut sales = Vec::new();
        for op in &ops {
            if op.ty == "compra" {
                units += op.units;
                cost += op.amount_cents;
                lots.buy(op.units, op.amount_cents as f64);
            } else if op.ty == "ajuste" {
                // Corrección de participaciones (cuadrar con el bróker) o de lo invertido.
                units += op.units;
                cost += op.amount_cents;
                if units < -EPS {
                    return err(format!("El ajuste del {} deja las unidades en negativo", util::date_label(&op.date)));
                }
                if cost < 0 {
                    return err(format!("El ajuste del {} deja lo invertido en negativo", util::date_label(&op.date)));
                }
                lots.adjust(op.units, op.amount_cents as f64);
            } else {
                if op.units > units + EPS {
                    return err(format!("El {} no tenías tantas unidades para vender", util::date_label(&op.date)));
                }
                // Al vender todo, sale todo el coste.
                let all = op.units >= units - EPS;
                let out = if all { cost } else { (cost as f64 / units * op.units).round() as i64 };
                realized += op.amount_cents - out;
                units = if all { 0.0 } else { units - op.units };
                cost -= out;
                sales.push(Sale { date: op.date.clone(), gain_cents: op.amount_cents - lots.sell(op.units).round() as i64 });
            }
        }
        units = (units * 1e9).round() / 1e9;
        Ok(OpsReplay { ops, units, cost_cents: cost, realized_gain_cents: realized, sales })
    }

    pub(super) fn sync_from_ops(&mut self, inv_id: i64) -> R<OpsReplay> {
        let r = self.replay_ops(inv_id)?;
        if r.ops.is_empty() {
            return err("Es la única operación: si no quieres la inversión, bórrala desde «Editar inversión»");
        }
        self.conn.execute("UPDATE investments SET units = ?, cost_cents = ? WHERE id = ?", params![r.units, r.cost_cents, inv_id]).e()?;
        Ok(r)
    }

    pub fn add_op(&mut self, inv_id: i64, ty: &str, units: f64, amount_cents: i64, date: &str) -> R<()> {
        if !["compra", "venta", "ajuste"].contains(&ty) {
            return err("El tipo debe ser compra, venta o ajuste");
        }
        let ok_units = if ty == "ajuste" { units.is_finite() && units != 0.0 } else { units.is_finite() && units > 0.0 };
        if !ok_units {
            return err("Unidades no válidas");
        }
        if amount_cents < 0 {
            return err("Importe no válido");
        }
        if util::parse_date(date).is_none() {
            return err("Fecha no válida");
        }
        self.atomic(|core| {
            core.ensure_ops(inv_id)?;
            core.conn
                .execute(
                    "INSERT INTO investment_ops (investment_id, type, units, amount_cents, date) VALUES (?, ?, ?, ?, ?)",
                    params![inv_id, ty, units, amount_cents, date],
                )
                .e()?;
            core.sync_from_ops(inv_id).map(|_| ())
        })?;
        self.touch();
        Ok(())
    }

    /// Deja la posición con exactamente `target` participaciones (las que
    /// muestra el bróker) con una operación de ajuste, sin cambiar lo invertido.
    pub fn set_units(&mut self, inv_id: i64, target: f64) -> R<f64> {
        if !(target.is_finite() && target > 0.0) {
            return err("Participaciones no válidas");
        }
        self.ensure_ops(inv_id)?;
        let current = self.replay_ops(inv_id)?.units;
        let diff = ((target - current) * 1e9).round() / 1e9;
        if diff == 0.0 {
            return Ok(0.0);
        }
        self.add_op(inv_id, "ajuste", diff, 0, &util::today_str())?;
        Ok(diff)
    }

    pub fn delete_op(&mut self, op_id: i64) -> R<()> {
        let inv_id: i64 = self
            .conn
            .query_row("SELECT investment_id FROM investment_ops WHERE id = ?", [op_id], |r| r.get(0))
            .map_err(|_| "Operación no encontrada".to_string())?;
        self.atomic(|core| {
            core.conn.execute("DELETE FROM investment_ops WHERE id = ?", [op_id]).e()?;
            core.sync_from_ops(inv_id).map(|_| ())
        })?;
        self.touch();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_core;

    /// Con red: IUSQ.DE (Xetra) da precio de hoy; IUSQ.F (precio de 2023) se
    /// rechaza y sugiere IUSQ.DE.
    #[test]
    #[ignore = "usa la red (Yahoo)"]
    fn cotizacion_anticuada() {
        let r = super::fetch_prices(vec![("yahoo".into(), "IUSQ.DE".into()), ("yahoo".into(), "IUSQ.F".into())]);
        for x in &r {
            println!("{} → {:?}", x.key, x.price);
        }
        assert!(r[0].price.is_ok());
        let e = r[1].price.as_ref().unwrap_err();
        assert!(e.contains("IUSQ.DE"), "{e}");
    }

    #[test]
    fn cuadrar_participaciones() {
        let mut c = test_core();
        let id = c.save_investment(None, "ETF de prueba", "manual", "", 7.5, 75000, Some(100.0)).unwrap();
        // El bróker dice 7,5432: se ajusta sin tocar lo invertido.
        let d = c.set_units(id, 7.5432).unwrap();
        assert!((d - 0.0432).abs() < 1e-9);
        let r = c.replay_ops(id).unwrap();
        assert!((r.units - 7.5432).abs() < 1e-9);
        assert_eq!(r.cost_cents, 75000);
        assert_eq!(c.set_units(id, 7.5432).unwrap(), 0.0, "ya cuadra");
        // Una venta posterior usa el coste medio con las unidades ajustadas.
        c.add_op(id, "venta", 3.7716, 40000, &crate::util::today_str()).unwrap();
        let r = c.replay_ops(id).unwrap();
        assert_eq!(r.realized_gain_cents, 2500, "vende la mitad: coste 375 €, cobra 400 €");
    }

    /// Corregir unidades o coste conserva compras, ventas y ganancias.
    #[test]
    fn editar_no_borra_el_historial() {
        let mut c = test_core();
        // Solo la compra inicial: se corrige esa misma.
        let id = c.save_investment(None, "ETF", "manual", "", 10.0, 100000, Some(110.0)).unwrap();
        c.conn.execute("UPDATE investment_ops SET date = '2026-01-10'", []).unwrap();
        c.save_investment(Some(id), "ETF", "manual", "", 10.5, 105000, Some(110.0)).unwrap();
        let r = c.replay_ops(id).unwrap();
        assert_eq!((r.ops.len(), r.ops[0].date.as_str(), r.units, r.cost_cents), (1, "2026-01-10", 10.5, 105000));
        // Con más operaciones, un ajuste.
        c.add_op(id, "compra", 5.0, 60000, "2026-02-01").unwrap();
        c.add_op(id, "venta", 3.0, 40000, "2026-03-01").unwrap();
        let before = c.replay_ops(id).unwrap();
        c.save_investment(Some(id), "ETF mundial", "manual", "", 12.0, 120000, Some(110.0)).unwrap();
        let r = c.replay_ops(id).unwrap();
        assert_eq!((r.ops.len(), r.units, r.cost_cents), (4, 12.0, 120000));
        assert_eq!(r.realized_gain_cents, before.realized_gain_cents);
        // Cambiar solo el nombre o el precio no apunta nada.
        c.save_investment(Some(id), "Otro", "manual", "", 12.0, 120000, Some(111.0)).unwrap();
        assert_eq!(c.replay_ops(id).unwrap().ops.len(), 4);
        assert!(c.save_investment(Some(id), "Otro", "manual", "", 0.0, 0, Some(111.0)).is_err());
    }

    #[test]
    fn vender_entera_cierra_la_posicion() {
        let mut c = test_core();
        let id = c.save_investment(None, "ETF", "manual", "", 3.0, 100000, Some(400.0)).unwrap();
        let today = crate::util::today_str();
        c.add_op(id, "venta", 3.0, 125000, &today).unwrap();
        let r = c.replay_ops(id).unwrap();
        assert_eq!((r.units, r.cost_cents, r.realized_gain_cents), (0.0, 0, 25000));
        let pf = c.portfolio();
        assert!(pf.items[0].closed());
        assert_eq!((pf.value_cents, pf.cost_cents, pf.items[0].realized_cents), (0, 0, 25000));
        assert!(c.has_sales(id));
        // Se puede renombrar cerrada y volver a comprar.
        c.save_investment(Some(id), "ETF viejo", "manual", "", 0.0, 0, Some(400.0)).unwrap();
        c.add_op(id, "compra", 1.0, 40000, &today).unwrap();
        assert!(!c.portfolio().items[0].closed());
        // No se vende más de lo que hay, y un error no deja nada a medias.
        let n = c.replay_ops(id).unwrap().ops.len();
        assert!(c.add_op(id, "venta", 5.0, 1, &today).is_err());
        assert!(c.add_op(id, "venta", 1.0, 1, "32/13/2026").is_err());
        assert_eq!(c.replay_ops(id).unwrap().ops.len(), n);
    }

    #[test]
    fn sin_precio_no_es_una_perdida() {
        let mut c = test_core();
        c.save_investment(None, "Nueva", "yahoo", "XXXX.DE", 10.0, 100000, None).unwrap();
        let pf = c.portfolio();
        assert_eq!((pf.value_cents, pf.gain_cents(), pf.unpriced), (100000, 0, 1));
        assert_eq!(pf.items[0].gain_cents(), None);
    }

    /// La renta usa FIFO; la posición, coste medio.
    #[test]
    fn ventas_fifo() {
        let mut c = test_core();
        let id = c.save_investment(None, "ETF", "manual", "", 10.0, 100000, Some(210.0)).unwrap();
        c.conn.execute("UPDATE investment_ops SET date = '2026-01-10'", []).unwrap();
        c.add_op(id, "compra", 10.0, 200000, "2026-02-01").unwrap();
        c.add_op(id, "venta", 10.0, 210000, "2026-03-01").unwrap();
        let r = c.replay_ops(id).unwrap();
        assert_eq!(r.sales[0].gain_cents, 110000, "salen las 10 de enero, a 100 €");
        assert_eq!((r.realized_gain_cents, r.cost_cents), (60000, 150000));
        // Media venta de lo que queda, tras cuadrar unidades (reparto proporcional).
        c.set_units(id, 8.0).unwrap();
        c.add_op(id, "venta", 4.0, 90000, &crate::util::today_str()).unwrap();
        assert_eq!(c.replay_ops(id).unwrap().sales[1].gain_cents, -10000);
    }

    /// Solo inversiones manuales: también se guarda la foto del día, una vez.
    #[test]
    fn foto_diaria_de_las_manuales() {
        let mut c = test_core();
        c.save_investment(None, "Fondo", "manual", "", 2.0, 10000, Some(60.0)).unwrap();
        assert!(c.price_requests().is_empty());
        c.store_prices(&[]);
        let v = c.version;
        assert_eq!(c.conn.query_row("SELECT investments_cents FROM networth_snapshots", [], |r| r.get::<_, i64>(0)).unwrap(), 12000);
        c.store_prices(&[]);
        assert_eq!(c.version, v, "sin cambios no hay nada que guardar");
    }

    #[test]
    fn coste_medio() {
        let mut c = test_core();
        let id = c.save_investment(None, "ETF", "manual", "", 10.0, 100000, Some(110.0)).unwrap();
        c.add_op(id, "compra", 10.0, 120000, "2026-02-01").unwrap();
        c.add_op(id, "venta", 5.0, 70000, "2026-03-01").unwrap();
        let r = c.replay_ops(id).unwrap();
        assert!((r.units - 15.0).abs() < 1e-9);
        // Orden cronológico: compra de febrero (120 €/ud), venta de marzo (salen
        // 600 € a coste medio, ganancia realizada 100 €) y el lote inicial de hoy.
        assert_eq!(r.realized_gain_cents, 10000);
        assert_eq!(r.cost_cents, 160000);
        assert!(c.add_op(id, "venta", 100.0, 0, "2026-04-01").is_err());
        assert_eq!(c.portfolio().value_cents, 165000);
    }
}
