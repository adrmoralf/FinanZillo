//! Ayuda para la declaración de la renta (IRPF, régimen común).
//!
//! Estimación orientativa a partir de lo que la app sabe: nóminas importadas
//! (rendimientos del trabajo, cotizaciones y retenciones), intereses de cuentas
//! remuneradas y ganancias o pérdidas por ventas de inversiones. Aplica la
//! escala estatal, la de la comunidad elegida, la del ahorro, el mínimo
//! personal y la reducción por rendimientos del trabajo. No incluye
//! deducciones autonómicas, familiares ni otras rentas.
//!
//! Parámetros: escalas de 2026 (estatal y del ahorro contrastadas en dos
//! fuentes; autonómicas de una guía actualizada a noviembre de 2026),
//! reducción por rendimientos del trabajo vigente desde 2023 y límites de la
//! obligación de declarar del manual de la renta 2025.

use std::collections::BTreeMap;

use super::Core;

const INF: f64 = f64::INFINITY;

/// Escala: límite superior de cada tramo (euros) y tipo (%).
pub type Scale = &'static [(f64, f64)];

pub const STATE: Scale = &[(12450.0, 9.5), (20200.0, 12.0), (35200.0, 15.0), (60000.0, 18.5), (300000.0, 22.5), (INF, 24.5)];
/// Base del ahorro: tipos totales (mitad estatal, mitad autonómica).
pub const SAVINGS: Scale = &[(6000.0, 19.0), (50000.0, 21.0), (200000.0, 23.0), (300000.0, 27.0), (INF, 30.0)];

#[derive(serde::Serialize)]
pub struct Region {
    pub id: &'static str,
    pub name: &'static str,
    /// Mínimo personal autonómico (menores de 65).
    pub min: f64,
    #[serde(skip)]
    pub scale: Scale,
}

pub const REGIONS: &[Region] = &[
    Region { id: "andalucia", name: "Andalucía", min: 5790.0, scale: &[(13000.0, 9.5), (21100.0, 12.0), (35200.0, 15.0), (60000.0, 18.5), (INF, 22.5)] },
    Region { id: "aragon", name: "Aragón", min: 5550.0, scale: &[(13072.5, 9.5), (21210.0, 12.0), (36960.0, 15.0), (52500.0, 18.5), (60000.0, 20.5), (80000.0, 23.0), (90000.0, 24.0), (130000.0, 25.0), (INF, 25.5)] },
    Region { id: "asturias", name: "Asturias", min: 6105.0, scale: &[(12450.0, 9.0), (17707.2, 12.0), (33007.2, 14.0), (53407.2, 19.2), (70000.0, 21.5), (90000.0, 22.5), (175000.0, 25.0), (INF, 26.0)] },
    Region { id: "baleares", name: "Illes Balears", min: 5550.0, scale: &[(10000.0, 9.0), (18000.0, 11.25), (30000.0, 14.25), (48000.0, 17.5), (70000.0, 19.0), (90000.0, 21.75), (120000.0, 22.75), (175000.0, 23.75), (INF, 24.75)] },
    Region { id: "canarias", name: "Canarias", min: 5606.0, scale: &[(13748.0, 9.0), (19422.0, 11.5), (35924.0, 14.0), (57566.0, 18.5), (93268.0, 23.5), (123745.0, 25.0), (INF, 26.0)] },
    Region { id: "cantabria", name: "Cantabria", min: 5550.0, scale: &[(13000.0, 8.5), (21000.0, 11.0), (35200.0, 14.5), (60000.0, 18.0), (90000.0, 22.5), (INF, 24.5)] },
    Region { id: "castilla-la-mancha", name: "Castilla-La Mancha", min: 5550.0, scale: &[(12450.0, 9.5), (20200.0, 12.0), (35200.0, 15.0), (60000.0, 18.5), (INF, 22.5)] },
    Region { id: "castilla-y-leon", name: "Castilla y León", min: 5550.0, scale: &[(12450.0, 9.0), (20200.0, 12.0), (35200.0, 14.0), (53407.2, 18.5), (INF, 21.5)] },
    Region { id: "cataluna", name: "Cataluña", min: 5550.0, scale: &[(12500.0, 9.5), (22000.0, 12.5), (33000.0, 16.0), (53000.0, 19.0), (90000.0, 21.5), (120000.0, 23.5), (175000.0, 24.5), (INF, 25.5)] },
    Region { id: "extremadura", name: "Extremadura", min: 5550.0, scale: &[(12450.0, 7.75), (20200.0, 9.75), (24200.0, 16.0), (35200.0, 17.5), (60000.0, 21.0), (80200.0, 23.5), (99200.0, 24.0), (120200.0, 24.5), (INF, 25.0)] },
    Region { id: "galicia", name: "Galicia", min: 5789.0, scale: &[(12985.35, 9.0), (21068.6, 11.65), (35200.0, 14.9), (60000.0, 18.4), (INF, 22.5)] },
    Region { id: "la-rioja", name: "La Rioja", min: 5550.0, scale: &[(12450.0, 8.0), (20200.0, 10.6), (35200.0, 13.6), (40000.0, 17.8), (50000.0, 18.3), (60000.0, 19.0), (120000.0, 24.5), (INF, 27.0)] },
    Region { id: "madrid", name: "Comunidad de Madrid", min: 5956.65, scale: &[(13362.22, 8.5), (19004.63, 10.7), (35425.68, 12.8), (57320.4, 17.4), (INF, 20.5)] },
    Region { id: "murcia", name: "Región de Murcia", min: 5550.0, scale: &[(12450.0, 9.5), (20200.0, 11.2), (34000.0, 13.3), (60000.0, 17.9), (INF, 22.5)] },
    Region { id: "valencia", name: "Comunitat Valenciana", min: 6105.0, scale: &[(12000.0, 8.8), (22000.0, 11.7), (32000.0, 14.6), (42000.0, 17.0), (52000.0, 19.4), (62000.0, 21.9), (72000.0, 24.4), (100000.0, 26.1), (150000.0, 27.35), (200000.0, 28.35), (INF, 29.35)] },
];

pub fn region(id: &str) -> Option<&'static Region> {
    REGIONS.iter().find(|r| r.id == id)
}

/// Tramo de edad (cambia el mínimo personal).
pub const AGES: [(&str, &str); 4] = [("menos35", "Menos de 35 años"), ("35a64", "De 35 a 64 años"), ("65a74", "De 65 a 74 años"), ("75mas", "75 años o más")];

fn age_minimum(age: &str) -> Option<f64> {
    match age {
        "65a74" => Some(6700.0),
        "75mas" => Some(8100.0),
        _ => None,
    }
}

/// Cuota de una escala sobre una base.
pub fn apply(scale: Scale, base: f64) -> f64 {
    let (mut prev, mut q) = (0.0, 0.0);
    for &(lim, pct) in scale {
        if base > prev {
            q += (base.min(lim) - prev) * pct / 100.0;
        }
        prev = lim;
    }
    q
}

/// Mitad de la escala del ahorro (estatal o autonómica).
fn savings_half(base: f64) -> f64 {
    apply(SAVINGS, base) / 2.0
}

/// Con más otras rentas que esto (intereses, ganancias…) no hay reducción por
/// rendimientos del trabajo ni deducción para salarios bajos.
const OTHER_INCOME_LIMIT: f64 = 6500.0;

/// Reducción por obtención de rendimientos del trabajo (art. 20 LIRPF, desde
/// 2023). `net`: íntegros menos cotizaciones, sin restar los 2.000 € de otros
/// gastos, que no cuentan para este límite.
pub fn work_reduction(net: f64) -> f64 {
    if net <= 14852.0 {
        7302.0
    } else if net <= 17673.52 {
        7302.0 - 1.75 * (net - 14852.0)
    } else if net <= 19747.5 {
        2364.34 - 1.14 * (net - 17673.52)
    } else {
        0.0
    }
    .max(0.0)
}

/// Deducción para rendimientos del trabajo bajos (SMI 2025): 340 € hasta
/// 16.576 € íntegros, decreciendo hasta 0 en 18.276 €.
pub fn smi_deduction(gross: f64) -> f64 {
    if gross <= 0.0 || gross > 18276.0 {
        0.0
    } else if gross <= 16576.0 {
        340.0
    } else {
        340.0 - 0.2 * (gross - 16576.0)
    }
}

/// Datos de partida de un año.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Input {
    pub year: i32,
    pub region: String,
    pub age: String,
    /// Rendimientos íntegros del trabajo por pagador (euros).
    pub payers: Vec<(String, f64)>,
    pub ss: f64,
    pub work_withheld: f64,
    pub payslips: usize,
    /// Meses del año con ingreso de nómina sin su nómina importada.
    pub missing_months: Vec<String>,
    pub interest: f64,
    /// Lo que el banco retuvo de los intereses antes de abonarlos.
    pub interest_withheld: f64,
    pub gains: f64,
    pub sales: usize,
}

impl Input {
    pub fn work_gross(&self) -> f64 {
        self.payers.iter().map(|p| p.1).sum()
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Step {
    pub label: String,
    pub value: f64,
    pub note: String,
    /// 0 normal, 1 subtotal, 2 resultado.
    pub level: u8,
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Outcome {
    pub steps: Vec<Step>,
    /// Positivo: a pagar. Negativo: a devolver.
    pub result: f64,
    pub tax: f64,
    pub withheld: f64,
    pub must_file: bool,
    pub why: Vec<String>,
    pub notes: Vec<String>,
}

fn eur(v: f64) -> String {
    crate::util::eur((v * 100.0).round() as i64)
}

pub fn compute(i: &Input) -> Outcome {
    let mut o = Outcome::default();
    let reg = region(&i.region);
    let mut step = |label: &str, value: f64, note: String, level: u8| o.steps.push(Step { label: label.into(), value, note, level });

    // Trabajo.
    let gross = i.work_gross();
    let other = if gross > 0.0 { 2000.0_f64.min((gross - i.ss).max(0.0)) } else { 0.0 };
    let net = (gross - i.ss - other).max(0.0);
    let low_other = i.interest.max(0.0) + i.gains.max(0.0) <= OTHER_INCOME_LIMIT;
    let red = if gross > 0.0 && low_other { work_reduction(gross - i.ss).min(net) } else { 0.0 };
    let bg = (net - red).max(0.0);
    step("Rendimientos íntegros del trabajo", gross, format!("Lo devengado en tus {} nóminas (la base sujeta a IRPF de cada una).", i.payslips), 0);
    step("− Cotizaciones a la Seguridad Social", -i.ss, "Lo que pagaste a la Seguridad Social: se resta entero.".into(), 0);
    step("− Otros gastos deducibles", -other, "2.000 € fijos que todo trabajador puede restar.".into(), 0);
    step("= Rendimiento neto del trabajo", net, String::new(), 1);
    step("− Reducción por rendimientos del trabajo", -red, if low_other {
        "Reducción para sueldos bajos: 7.302 € si lo cobrado menos cotizaciones no pasa de 14.852 €, y baja hasta desaparecer a partir de 19.747,50 €.".into()
    } else {
        "No se aplica: tienes más de 6.500 € de otras rentas (intereses y ganancias).".into()
    }, 0);
    step("= Base liquidable general", bg, "Sobre esto se aplican las escalas estatal y autonómica.".into(), 1);

    // Ahorro: intereses y ganancias (las pérdidas compensan hasta el 25 % de los intereses).
    let (mut ba, mut loss_left) = (i.interest.max(0.0), 0.0);
    if i.gains >= 0.0 {
        ba += i.gains;
    } else {
        let comp = (-i.gains).min(i.interest.max(0.0) * 0.25);
        ba -= comp;
        loss_left = -i.gains - comp;
    }
    if i.interest > 0.0 || i.gains != 0.0 {
        step("Intereses de cuentas", i.interest, "Rendimientos del capital mobiliario: van a la base del ahorro.".into(), 0);
        step("Ganancias o pérdidas por ventas", i.gains, format!("{} venta(s) de inversiones. Como pide Hacienda, se venden primero las participaciones más antiguas (FIFO).", i.sales), 0);
        step("= Base liquidable del ahorro", ba, "Tributa aparte, del 19 % al 30 %.".into(), 1);
    }

    // Mínimo personal: primero contra la base general; lo que sobre, contra la del ahorro.
    let min_e = age_minimum(&i.age).unwrap_or(5550.0);
    let min_a = age_minimum(&i.age).unwrap_or(reg.map(|r| r.min).unwrap_or(5550.0));
    let scale_a = reg.map(|r| r.scale).unwrap_or(STATE);
    let q_e = (apply(STATE, bg) - apply(STATE, bg.min(min_e))).max(0.0);
    let q_a = (apply(scale_a, bg) - apply(scale_a, bg.min(min_a))).max(0.0);
    let rest_e = (min_e - bg).max(0.0);
    let rest_a = (min_a - bg).max(0.0);
    let q_s = (savings_half(ba) - savings_half(ba.min(rest_e))).max(0.0) + (savings_half(ba) - savings_half(ba.min(rest_a))).max(0.0);
    step("Cuota estatal", q_e, format!("Escala estatal (9,5 % a 24,5 %) sobre la base general, quitando lo que corresponde al mínimo personal de {}.", eur(min_e)), 0);
    step(
        "Cuota autonómica",
        q_a,
        match reg {
            Some(r) => format!("Escala de {} sobre la base general, con su mínimo personal de {}.", r.name, eur(min_a)),
            None => "Sin comunidad elegida: se usa la escala estatal como aproximación.".into(),
        },
        0,
    );
    if ba > 0.0 {
        step("Cuota del ahorro", q_s, "Escala del ahorro sobre intereses y ganancias.".into(), 0);
    }
    let smi = if i.year >= 2025 && low_other { smi_deduction(gross).min(q_e + q_a) } else { 0.0 };
    if smi > 0.0 {
        step("− Deducción para salarios bajos", -smi, "Deducción para quien cobra cerca del salario mínimo (parámetros de 2025).".into(), 0);
    }
    let tax = (q_e + q_a + q_s - smi).max(0.0);
    step("= Cuota líquida", tax, "Lo que te corresponde pagar de IRPF por el año.".into(), 1);
    let withheld = i.work_withheld + i.interest_withheld;
    step("− Retenciones ya pagadas", -withheld, format!("IRPF retenido en nóminas ({}) y en los intereses ({}), que ya se adelantaron a Hacienda.", eur(i.work_withheld), eur(i.interest_withheld)), 0);
    let result = tax - withheld;
    step(if result > 0.0 { "= A pagar" } else { "= A devolver" }, result.abs(), String::new(), 2);
    o.result = result;
    o.tax = tax;
    o.withheld = withheld;

    // ¿Obligado a declarar? (límites del manual de la renta 2025)
    let mut payers = i.payers.clone();
    payers.sort_by(|a, b| b.1.total_cmp(&a.1));
    let others: f64 = payers.iter().skip(1).map(|p| p.1).sum();
    let limit = if payers.len() > 1 && others > 1500.0 { 15876.0 } else { 22000.0 };
    if gross > limit {
        o.why.push(format!("Tus rendimientos del trabajo ({}) superan el límite de {}{}.", eur(gross), eur(limit), if limit < 22000.0 { " para más de un pagador" } else { "" }));
    }
    let capital = i.interest.max(0.0) + i.gains.max(0.0);
    if capital > 1600.0 {
        o.why.push(format!("Intereses y ganancias ({}) superan 1.600 €.", eur(capital)));
    }
    if i.gains < 0.0 && (-i.gains) >= 500.0 {
        o.why.push("Hay pérdidas patrimoniales de 500 € o más (conviene declararlas para compensarlas en los 4 años siguientes).".into());
    }
    o.must_file = !o.why.is_empty();

    // Avisos.
    if !i.missing_months.is_empty() {
        o.notes.push(format!("Faltan nóminas por importar ({}): el cálculo no incluye esos meses y puede quedarse corto.", i.missing_months.join(", ")));
    }
    if loss_left > 0.0 {
        o.notes.push(format!("Quedan {} de pérdidas sin compensar este año: se pueden compensar en los 4 años siguientes.", eur(loss_left)));
    }
    if reg.is_none() {
        o.notes.push("Elige tu comunidad autónoma para usar su escala y su mínimo personal.".into());
    }
    if i.year >= 2026 && smi > 0.0 {
        o.notes.push("La deducción para salarios bajos usa los parámetros de 2025; para este año pueden cambiar.".into());
    }
    o
}

impl Core {
    /// Datos del año para la renta, sacados de nóminas, intereses e inversiones.
    pub fn renta_input(&self, year: i32, region: &str, age: &str) -> Input {
        let y = year.to_string();
        let list = self.payslips();
        let mut payers: BTreeMap<String, f64> = BTreeMap::new();
        let (mut ss, mut withheld, mut n) = (0.0, 0.0, 0);
        for p in list.iter().filter(|p| p.d.pay_date.starts_with(&y)) {
            let base = if p.d.base_irpf_cents > 0 { p.d.base_irpf_cents } else { p.d.gross_cents };
            *payers.entry(p.d.employer.trim().to_uppercase()).or_default() += base as f64 / 100.0;
            ss += p.d.ss_cents as f64 / 100.0;
            withheld += p.d.irpf_cents as f64 / 100.0;
            n += 1;
        }
        // Meses del año (ya cerrados) con ingreso de nómina sin nómina importada.
        let today = crate::util::today_str();
        let missing: Vec<String> = self
            .payroll_alerts_months(&list)
            .into_iter()
            .filter(|m| m.starts_with(&y) && m.as_str() < &today[..7])
            .map(|m| crate::util::month_label(&m))
            .collect();
        let (interest, interest_withheld) = self.interest_year(&y);
        let (gains, sales) = self.realized_gains_year(year);
        Input {
            year,
            region: region.to_string(),
            age: age.to_string(),
            payers: payers.into_iter().collect(),
            ss,
            work_withheld: withheld,
            payslips: n,
            missing_months: missing,
            interest,
            interest_withheld,
            gains,
            sales,
        }
    }

    /// Intereses brutos del año y lo que el banco retuvo de ellos (euros).
    /// Lo apuntado es neto desde que se guarda la retención; los apuntes
    /// antiguos eran brutos, salvo que se cuadraran a mano con el banco.
    fn interest_year(&self, year: &str) -> (f64, f64) {
        let rows: Vec<(i64, Option<i64>, Option<f64>)> = self
            .conn
            .prepare(
                "SELECT t.amount_cents, p.amount_cents, p.withholding FROM transactions t
                 LEFT JOIN interest_postings p ON p.transaction_id = t.id
                 WHERE t.type = 'ingreso' AND t.source = 'intereses' AND substr(t.date, 1, 4) = ?",
            )
            .and_then(|mut st| st.query_map([year], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|it| it.flatten().collect()))
            .unwrap_or_default();
        let (mut gross, mut withheld) = (0.0, 0.0);
        for (amount, posted, w) in rows {
            let a = amount as f64 / 100.0;
            let g = match w {
                Some(w) => a / (1.0 - w / 100.0),
                None if posted.is_some_and(|p| p != amount) => a / 0.81,
                None => a,
            };
            gross += g;
            withheld += g * w.unwrap_or(19.0) / 100.0;
        }
        let r2 = |v: f64| (v * 100.0).round() / 100.0;
        (r2(gross), r2(withheld))
    }

    /// Ganancia (FIFO) de las ventas hechas en `year` y cuántas son.
    fn realized_gains_year(&self, year: i32) -> (f64, usize) {
        let ids: Vec<i64> = self
            .conn
            .prepare("SELECT id FROM investments")
            .and_then(|mut st| st.query_map([], |r| r.get(0)).map(|it| it.filter_map(Result::ok).collect()))
            .unwrap_or_default();
        let y = year.to_string();
        let (mut gain, mut sales) = (0i64, 0usize);
        for id in ids {
            let Ok(rep) = self.replay_ops(id) else { continue };
            for s in rep.sales.iter().filter(|s| s.date.starts_with(&y)) {
                gain += s.gain_cents;
                sales += 1;
            }
        }
        (gain as f64 / 100.0, sales)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escalas() {
        // Estatal sobre 30.000 €: 1.182,75 + 930 + 1.470 = 3.582,75
        assert!((apply(STATE, 30000.0) - 3582.75).abs() < 0.01);
        assert!((apply(SAVINGS, 10000.0) - (1140.0 + 840.0)).abs() < 0.01);
        // Todas las escalas suben y acaban en infinito.
        for r in REGIONS {
            assert!(r.scale.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 <= w[1].1), "{}", r.name);
            assert!(r.scale.last().unwrap().0.is_infinite(), "{}", r.name);
        }
        assert_eq!(work_reduction(10000.0), 7302.0);
        assert_eq!(work_reduction(25000.0), 0.0);
        assert_eq!(smi_deduction(15000.0), 340.0);
        assert_eq!(smi_deduction(19000.0), 0.0);
    }

    /// La reducción mira íntegros − cotizaciones, sin los 2.000 € de otros
    /// gastos (calculado a mano, Madrid, un pagador).
    #[test]
    fn reduccion_por_trabajo() {
        let tax = |gross: f64, ss: f64, interest: f64| {
            compute(&Input { year: 2026, region: "madrid".into(), age: "menos35".into(), payers: vec![("E".into(), gross)], ss, interest, payslips: 12, ..Default::default() }).tax
        };
        for (gross, ss, expected) in [(18000.0, 1161.0, 893.80), (20000.0, 1290.0, 1885.90), (21000.0, 1354.5, 2340.35), (23000.0, 1483.5, 2802.21)] {
            let t = tax(gross, ss, 0.0);
            assert!((t - expected).abs() < 0.02, "{gross}: {t} en vez de {expected}");
        }
        // Con más de 6.500 € de intereses se pierde la reducción entera.
        assert!(tax(18000.0, 1161.0, 6501.0) - tax(18000.0, 1161.0, 6500.0) > 500.0);
    }

    #[test]
    fn ganancias_con_fifo_aunque_se_cierre_la_posicion() {
        let mut c = Core::new(crate::db::new_memory().unwrap());
        let id = c.save_investment(None, "ETF", "manual", "", 10.0, 100000, Some(210.0)).unwrap();
        c.conn.execute("UPDATE investment_ops SET date = '2025-01-10'", []).unwrap();
        c.add_op(id, "compra", 10.0, 200000, "2025-02-01").unwrap();
        c.add_op(id, "venta", 10.0, 210000, "2025-12-01").unwrap();
        assert_eq!(c.realized_gains_year(2025), (1100.0, 1));
        c.add_op(id, "venta", 10.0, 210000, "2026-01-15").unwrap();
        assert_eq!(c.realized_gains_year(2026), (100.0, 1), "vendida entera, la ganancia sigue contando");
    }

    #[test]
    fn intereses_brutos_y_retencion() {
        let mut c = Core::new(crate::db::new_memory().unwrap());
        c.save_account("R", 1000000, "2025-01-01", 3.0).unwrap();
        let net: i64 = c.conn.query_row("SELECT SUM(amount_cents) FROM transactions WHERE date LIKE '2025%'", [], |r| r.get(0)).unwrap();
        let (gross, held) = c.interest_year("2025");
        assert!((gross - held - net as f64 / 100.0).abs() < 0.02, "bruto − retenido = lo abonado");
        assert!((held / gross - 0.19).abs() < 0.001);
    }

    #[test]
    fn sueldo_bajo_devuelve_lo_retenido() {
        // 8.000 € de un pagador con 300 € retenidos: no obligado, cuota 0, devuelven 300.
        let i = Input { year: 2026, region: "andalucia".into(), age: "menos35".into(), payers: vec![("EMPRESA".into(), 8000.0)], ss: 520.0, work_withheld: 300.0, payslips: 6, ..Default::default() };
        let o = compute(&i);
        assert!(!o.must_file);
        assert_eq!(o.tax, 0.0);
        assert!((o.result + 300.0).abs() < 0.01);
    }

    #[test]
    fn sueldo_medio_y_varios_pagadores() {
        let i = Input {
            year: 2026,
            region: "madrid".into(),
            age: "35a64".into(),
            payers: vec![("A".into(), 26000.0), ("B".into(), 4000.0)],
            ss: 1950.0,
            work_withheld: 4000.0,
            payslips: 12,
            interest: 300.0,
            interest_withheld: 57.0,
            ..Default::default()
        };
        let o = compute(&i);
        assert!(o.must_file, "30.000 € obliga");
        // A mano: base 26.050 €; estatal 2.463,00 + Madrid 2.135,02 + ahorro 57,00.
        assert!((o.tax - 4655.02).abs() < 1.0, "{}", o.tax);
        assert!((o.result - (o.tax - 4057.0)).abs() < 0.01);
        // Con esta base, Madrid paga menos que la Comunitat Valenciana.
        let v = compute(&Input { region: "valencia".into(), ..i.clone() });
        assert!(v.tax > o.tax);
    }
}
