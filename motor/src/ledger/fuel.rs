//! Gasolina: con el precio del litro y los kilómetros hechos desde el
//! repostaje anterior, cuánto consume el coche y cuánto cuesta moverlo.
//! Los dos datos son opcionales y van en el propio gasto.

use chrono::Duration;

use super::{Core, R, TX_SELECT, Tx, TxInput, err, tx_from_row};
use crate::util;

/// Lo que se saca de un repostaje. Falta lo que no se puede calcular.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Estimate {
    pub litres: Option<f64>,
    /// Litros a los 100 km.
    pub l100: Option<f64>,
    /// Céntimos a los 100 km (es decir, euros por kilómetro).
    pub c100: Option<i64>,
    /// Consumo fuera de lo que gasta un coche o una moto: algún dato baila.
    pub odd: bool,
}

/// `price`: milésimas de euro por litro. 0 = sin dato, también en `km`.
pub fn estimate(amount_cents: i64, price: i64, km: i64) -> Estimate {
    let litres = (amount_cents > 0 && price > 0).then(|| amount_cents as f64 * 10.0 / price as f64);
    let l100 = litres.filter(|_| km > 0).map(|l| l * 100.0 / km as f64);
    let c100 = (amount_cents > 0 && km > 0).then(|| (amount_cents as f64 * 100.0 / km as f64).round() as i64);
    Estimate { litres, l100, c100, odd: l100.is_some_and(|v| !(1.5..=30.0).contains(&v)) }
}

/// Lo escrito a mano → (milésimas de euro por litro, km). Vacío: sin dato.
pub fn parse(price: &str, km: &str) -> R<(i64, i64)> {
    let price = price.trim().trim_end_matches("/l").trim_end_matches('€').trim();
    let km = km.trim().trim_end_matches("km").trim();
    let price = if price.is_empty() {
        0
    } else {
        // «1.459» es un euro y pico, no mil cuatrocientos.
        let v = util::parse_units(price).unwrap_or(0.0);
        if !(0.3..=5.0).contains(&v) {
            return err("El precio del litro va en euros, por ejemplo 1,459");
        }
        (v * 1000.0).round() as i64
    };
    let km = if km.is_empty() {
        0
    } else {
        let v = util::parse_price(km).unwrap_or(0.0).round();
        if !(1.0..=MAX_KM as f64).contains(&v) {
            return err("Pon los km hechos desde el último repostaje, no los del cuentakilómetros");
        }
        v as i64
    };
    Ok((price, km))
}

const MAX_KM: i64 = 5000;

/// Datos válidos para guardar: solo en gastos y dentro de lo posible.
pub(super) fn valid(i: &TxInput) -> (i64, i64) {
    if i.ty != "gasto" {
        return (0, 0);
    }
    (if (300..=5000).contains(&i.fuel_price) { i.fuel_price } else { 0 }, if (1..=MAX_KM).contains(&i.fuel_km) { i.fuel_km } else { 0 })
}

/// Precio por litro para enseñar o volver a editar: «1,459».
pub fn price_str(milli: i64) -> String {
    format!("{},{:03}", milli / 1000, milli % 1000)
}

pub fn fuel_words(text: &str) -> bool {
    let t = util::fold(text);
    ["gasolin", "gasoil", "gasoleo", "diesel", "combustible", "repostaj", "repostar", "repsol", "cepsa", "moeve", "ballenoil", "plenoil", "petroprix", "galp"].iter().any(|w| t.contains(w))
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Fill {
    pub tx: Tx,
    #[serde(flatten)]
    pub e: Estimate,
}

/// El último repostaje frente a la media de los demás, en céntimos a los 100 km.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Change {
    pub total: i64,
    pub by_price: i64,
    pub by_use: i64,
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct FuelStats {
    /// Todos los repostajes con algún dato, el más nuevo primero.
    pub fills: Vec<Fill>,
    /// Gastos que parecen de gasolina y no tienen ninguno de los dos datos.
    pub missing: Vec<Tx>,
    /// Las medias son de los últimos 12 meses (o de todo, si no hay nada).
    pub last_year: bool,
    pub count: usize,
    pub spent_cents: i64,
    pub km: i64,
    pub litres: f64,
    /// Milésimas de euro por litro, según los litros echados.
    pub price: Option<i64>,
    pub l100: Option<f64>,
    pub c100: Option<i64>,
    /// Al ritmo de estos repostajes.
    pub month_cents: Option<i64>,
    pub month_km: Option<i64>,
    pub change: Option<Change>,
}

#[derive(Default)]
struct Sums {
    cents: i64,
    litres: f64,
    km: i64,
}

impl Sums {
    fn of<'a>(fills: impl Iterator<Item = &'a Fill>) -> Sums {
        fills.fold(Sums::default(), |s, f| Sums { cents: s.cents + f.tx.amount_cents, litres: s.litres + f.e.litres.unwrap_or(0.0), km: s.km + f.tx.fuel_km })
    }
}

fn year_ago() -> String {
    util::fmt_date(util::today() - Duration::days(365))
}

/// Cuántos cuentan en las medias: los del último año o, si no hay, todos.
/// Vienen de nuevo a viejo, así que son los primeros.
fn recent(fills: &[Fill], since: &str) -> usize {
    match fills.iter().filter(|f| f.tx.date.as_str() >= since).count() {
        0 => fills.len(),
        n => n,
    }
}

fn averages(fills: &[Fill]) -> (Option<f64>, Option<i64>) {
    let moved = Sums::of(fills.iter().filter(|f| f.tx.fuel_km > 0));
    let full = Sums::of(fills.iter().filter(|f| f.e.l100.is_some()));
    let l100 = (full.km > 0).then(|| full.litres * 100.0 / full.km as f64);
    (l100, (moved.km > 0).then(|| (moved.cents as f64 * 100.0 / moved.km as f64).round() as i64))
}

impl Core {
    /// ¿Este concepto es de gasolina? Por el nombre o porque ya lo fue.
    pub fn looks_like_fuel(&self, note: &str) -> bool {
        let note = note.trim();
        fuel_words(note)
            || (!note.is_empty()
                && self
                    .conn
                    .query_row("SELECT EXISTS(SELECT 1 FROM transactions WHERE note = ? COLLATE NOCASE AND (fuel_price > 0 OR fuel_km > 0))", [note], |r| r.get(0))
                    .unwrap_or(false))
    }

    fn fuel_rows(&self, cond: &str) -> Vec<Tx> {
        // `cond` es siempre un literal de este archivo.
        self.conn
            .prepare(&format!("{TX_SELECT} WHERE t.type = 'gasto' AND {cond} ORDER BY t.date DESC, t.id DESC"))
            .and_then(|mut st| st.query_map([], tx_from_row).map(|it| it.flatten().collect()))
            .unwrap_or_default()
    }

    fn fills(&self) -> Vec<Fill> {
        let rows = self.fuel_rows("(t.fuel_price > 0 OR t.fuel_km > 0)").into_iter();
        rows.map(|tx| Fill { e: estimate(tx.amount_cents, tx.fuel_price, tx.fuel_km), tx }).collect()
    }

    /// Litros y céntimos a los 100 km de media, sin contar el que se edita.
    pub fn fuel_average(&self, except: Option<i64>) -> (Option<f64>, Option<i64>) {
        let mut fills = self.fills();
        fills.retain(|f| Some(f.tx.id) != except);
        averages(&fills[..recent(&fills, &year_ago())])
    }

    pub fn fuel_stats(&self) -> FuelStats {
        let since = year_ago();
        let fills = self.fills();
        let mut missing = self.fuel_rows("t.fuel_price = 0 AND t.fuel_km = 0");
        missing.retain(|t| t.date >= since && fuel_words(&t.note));
        let used = &fills[..recent(&fills, &since)];
        let total = Sums::of(used.iter());
        let priced = Sums::of(used.iter().filter(|f| f.e.litres.is_some()));
        let (l100, c100) = averages(used);

        // Lo echado después del primer repostaje es lo gastado desde aquel día.
        let days = match (used.last().and_then(|f| util::parse_date(&f.tx.date)), used.first().and_then(|f| util::parse_date(&f.tx.date))) {
            (Some(a), Some(b)) => (b - a).num_days(),
            _ => 0,
        };
        let month_cents = (days >= 28).then(|| {
            let first = used.last().map(|f| f.tx.amount_cents).unwrap_or(0);
            ((total.cents - first) as f64 / days as f64 * 365.25 / 12.0).round() as i64
        });
        let month_km = month_cents.zip(c100.filter(|c| *c > 0)).map(|(m, c)| (m as f64 * 100.0 / c as f64).round() as i64);

        let change = used.first().filter(|f| f.e.l100.is_some()).and_then(|last| {
            let rest = Sums::of(used[1..].iter().filter(|f| f.e.l100.is_some()));
            if rest.km == 0 {
                return None;
            }
            let (price, l100) = (rest.cents as f64 / rest.litres, rest.litres * 100.0 / rest.km as f64);
            let total = last.e.c100? - (price * l100).round() as i64;
            let by_price = ((last.tx.fuel_price as f64 / 10.0 - price) * l100).round() as i64;
            Some(Change { total, by_price, by_use: total - by_price })
        });

        FuelStats {
            last_year: used.last().is_some_and(|f| f.tx.date >= since),
            count: used.len(),
            spent_cents: total.cents,
            km: total.km,
            litres: priced.litres,
            price: (priced.litres > 0.0).then(|| (priced.cents as f64 * 10.0 / priced.litres).round() as i64),
            l100,
            c100,
            month_cents,
            month_km,
            change,
            missing,
            fills,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(n: i64) -> String {
        util::fmt_date(util::today() - Duration::days(n))
    }

    fn fill(c: &mut Core, ago: i64, cents: i64, price: i64, km: i64) -> i64 {
        c.create_tx(&TxInput { ty: "gasto".into(), amount_cents: cents, note: "Gasolina".into(), date: day(ago), fuel_price: price, fuel_km: km, ..Default::default() }).unwrap()
    }

    #[test]
    fn un_repostaje() {
        // 60 € a 1,50 €/l son 40 l; en 500 km, 8 l y 12 € a los 100.
        let e = estimate(6000, 1500, 500);
        assert_eq!((e.litres, e.l100, e.c100, e.odd), (Some(40.0), Some(8.0), Some(1200), false));
        // Con un solo dato se calcula lo que se puede.
        assert_eq!(estimate(6000, 0, 500), Estimate { c100: Some(1200), ..Default::default() });
        assert_eq!(estimate(6000, 1500, 0), Estimate { litres: Some(40.0), ..Default::default() });
        assert!(estimate(6000, 1500, 50).odd);
        assert_eq!(estimate(0, 1500, 500), Estimate::default());
    }

    #[test]
    fn lo_escrito_a_mano() {
        for (p, k, v) in [("1,459", "523,4", (1459, 523)), ("1.459 €/l", "1.250 km", (1459, 1250)), ("", "500", (0, 500)), ("1,5", "", (1500, 0)), (" ", "", (0, 0))] {
            assert_eq!(parse(p, k), Ok(v), "{p} / {k}");
        }
        for (p, k) in [("1459", ""), ("145,9", ""), ("x", ""), ("1,4", "84230"), ("1,4", "0"), ("1,4", "-5"), ("-1", "")] {
            assert!(parse(p, k).is_err(), "{p} / {k}");
        }
        assert_eq!(price_str(1459), "1,459");
        assert_eq!(price_str(1050), "1,050");
    }

    #[test]
    fn medias_y_comparacion() {
        let mut c = super::super::test_core();
        assert_eq!(c.fuel_stats().count, 0);
        fill(&mut c, 800, 9000, 1000, 100); // de hace más de un año: no cuenta en las medias
        fill(&mut c, 60, 6000, 1500, 500); // 40 l · 8 l/100 · 12 €/100
        fill(&mut c, 30, 6000, 1500, 500);
        let last = fill(&mut c, 0, 6400, 1600, 400); // 40 l · 10 l/100 · 16 €/100
        let s = c.fuel_stats();
        assert_eq!((s.fills.len(), s.count, s.spent_cents, s.km, s.last_year), (4, 3, 18400, 1400, true));
        assert!((s.litres - 120.0).abs() < 1e-9);
        assert_eq!(s.price, Some(1533));
        assert!((s.l100.unwrap() - 120.0 * 100.0 / 1400.0).abs() < 1e-9);
        assert_eq!(s.c100, Some(1314));
        // Al editar uno, se compara con los demás.
        assert_eq!(c.fuel_average(Some(last)), (Some(8.0), Some(1200)));
        // 124 € en 60 días.
        assert_eq!(s.month_cents, Some(6290));
        assert_eq!(s.month_km, Some(479));
        // 4 € más: 0,10 € el litro por los 8 l de siempre, y el resto por gastar 2 l más.
        assert_eq!(s.change, Some(Change { total: 400, by_price: 80, by_use: 320 }));

        // Quitarle los datos lo saca del análisis y lo deja como pendiente de completar.
        let t = c.transaction(last).unwrap();
        c.update_tx(last, &TxInput { ty: t.ty, amount_cents: t.amount_cents, note: t.note, date: t.date, ..Default::default() }).unwrap();
        let s = c.fuel_stats();
        assert_eq!((s.count, s.missing.len()), (2, 1));
    }

    #[test]
    fn sin_km_no_estropea_el_consumo() {
        let mut c = super::super::test_core();
        fill(&mut c, 20, 6000, 1500, 500);
        fill(&mut c, 10, 3000, 1500, 0);
        let s = c.fuel_stats();
        assert_eq!((s.l100, s.c100, s.spent_cents), (Some(8.0), Some(1200), 9000));
        // Con 10 días no se adivina lo de un mes.
        assert_eq!((s.month_cents, s.change), (None, None));
    }

    #[test]
    fn reconoce_la_gasolina() {
        let mut c = super::super::test_core();
        for n in ["Gasolina", "Diésel furgo", "GASÓLEO A", "Repostaje"] {
            assert!(c.looks_like_fuel(n), "{n}");
        }
        for n in ["", "Repostería", "Metro", "El pueblo"] {
            assert!(!c.looks_like_fuel(n), "{n}");
        }
        c.create_tx(&TxInput { ty: "gasto".into(), amount_cents: 5000, note: "El pueblo".into(), fuel_km: 300, ..Default::default() }).unwrap();
        assert!(c.looks_like_fuel("el pueblo"));
        // En un ingreso no pinta nada.
        let id = c.create_tx(&TxInput { ty: "ingreso".into(), amount_cents: 5000, fuel_price: 1500, fuel_km: 300, ..Default::default() }).unwrap();
        let t = c.transaction(id).unwrap();
        assert_eq!((t.fuel_price, t.fuel_km), (0, 0));
    }

    #[test]
    fn va_y_vuelve_en_csv() {
        let mut c = super::super::test_core();
        fill(&mut c, 3, 6000, 1459, 512);
        let rows = super::super::csv::parse(&c.export_csv());
        let (items, _) = super::super::csv::map_rows(&rows[1..], &super::super::csv::Mapping::guess(&rows[0]));
        let mut d = super::super::test_core();
        d.import_items(&items).unwrap();
        let t = &d.recent(1)[0];
        assert_eq!((t.amount_cents, t.fuel_price, t.fuel_km), (6000, 1459, 512));
    }
}
