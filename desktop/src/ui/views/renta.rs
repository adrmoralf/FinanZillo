//! Renta: estimación de la declaración del IRPF del año, explicada paso a
//! paso, con la obligación de declarar y lo que conviene revisar.

use egui::{Align, Layout, RichText, Ui, vec2};
use egui_phosphor::light as ic;

use crate::ledger::renta::{self, AGES, REGIONS};
use crate::ui::theme::{self, p};
use crate::ui::widgets as w;
use crate::ui::workspace::Workspace;
use crate::util;

#[derive(Default)]
pub struct RentaState {
    pub year: Option<i32>,
}

fn eur(v: f64) -> String {
    util::eur((v * 100.0).round() as i64)
}

/// De enero a junio se mira la renta del año pasado (la que se declara);
/// después, la del año en curso.
fn default_year() -> i32 {
    let (y, m) = util::month_parts(&util::current_month());
    if m <= 6 { y - 1 } else { y }
}

pub fn show(ws: &mut Workspace, ui: &mut Ui) {
    let pal = p();
    let privacy = ws.privacy;
    let year = *ws.views.renta.year.get_or_insert_with(default_year);
    let mut region = ws.core.setting("renta_ccaa").unwrap_or_default();
    let mut age = ws.core.setting("renta_edad").unwrap_or_else(|| "35a64".into());

    ui.horizontal(|ui| {
        ui.label(RichText::new("Renta").font(theme::wide(22.0)));
        ui.add_space(14.0);
        if w::icon_button(ui, ic::CARET_LEFT, "Año anterior").clicked() {
            ws.views.renta.year = Some(year - 1);
        }
        ui.label(RichText::new(year.to_string()).font(theme::mono_bold(16.0)));
        if w::icon_button(ui, ic::CARET_RIGHT, "Año siguiente").clicked() {
            ws.views.renta.year = Some(year + 1);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let ages: Vec<(String, String)> = AGES.iter().map(|(k, l)| (k.to_string(), l.to_string())).collect();
            if w::select(ui, "renta_edad", &mut age, &ages, 170.0).changed() || Some(&age) != ws.core.setting("renta_edad").as_ref() {
                let r = ws.core.set_setting("renta_edad", &age);
                ws.report(r, None);
            }
            let mut regs: Vec<(String, String)> = REGIONS.iter().map(|r| (r.id.to_string(), r.name.to_string())).collect();
            regs.insert(0, (String::new(), "Elige tu comunidad…".into()));
            let before = region.clone();
            w::select(ui, "renta_ccaa", &mut region, &regs, 210.0);
            if region != before {
                let r = ws.core.set_setting("renta_ccaa", &region);
                ws.report(r, None);
            }
        });
    });
    ui.label(
        RichText::new(format!("Estimación orientativa del IRPF de {year} (se declara en primavera de {}). Usa tus nóminas importadas, los intereses de tus cuentas y tus ventas de inversiones.", year + 1))
            .color(pal.muted),
    );
    ui.add_space(12.0);

    let input = ws.core.renta_input(year, &region, &age);
    let o = renta::compute(&input);
    let nothing = input.payslips == 0 && input.interest == 0.0 && input.gains == 0.0;

    super::scroll(ui, "renta", |ui| {
        if nothing {
            w::empty_state(
                ui,
                ic::SCALES,
                &format!("Sin datos de {year}"),
                "Importa tus nóminas en la sección Nóminas: con ellas se calculan los rendimientos del trabajo, las cotizaciones y las retenciones.",
            );
            return;
        }
        // Resultado.
        let (label, color) = if o.result > 0.5 {
            ("Te saldría a pagar", pal.critical)
        } else if o.result < -0.5 {
            ("Te devolverían", pal.positive)
        } else {
            ("Ni a pagar ni a devolver", pal.ink)
        };
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.label(w::caps(label));
                ui.label(RichText::new(w::hide(eur(o.result.abs()), privacy)).font(theme::display(54.0)).color(color));
                ui.label(
                    RichText::new(format!("Cuota de {} − retenciones de {}", w::hide(eur(o.tax), privacy), w::hide(eur(o.withheld), privacy)))
                        .font(theme::mono(12.0))
                        .color(pal.muted),
                );
            });
            ui.add_space(40.0);
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.label(w::caps("¿Tienes que declarar?"));
                if o.must_file {
                    ui.label(RichText::new("Sí, estás obligado").font(theme::medium(17.0)).color(pal.ink));
                    for why in &o.why {
                        ui.label(RichText::new(w::hide(why.clone(), privacy)).font(theme::ui_font(12.5)).color(pal.ink2));
                    }
                } else {
                    ui.label(RichText::new("No estás obligado").font(theme::medium(17.0)).color(pal.ink));
                    let tip = if o.result < -0.5 {
                        "Pero te conviene presentarla: si no la presentas, Hacienda no te devuelve lo retenido."
                    } else {
                        "No superas los límites (22.000 € de un pagador, 1.600 € de intereses y ganancias…). Si la presentas, el resultado sería este."
                    };
                    ui.label(RichText::new(tip).font(theme::ui_font(12.5)).color(pal.ink2));
                }
            });
        });
        ui.add_space(10.0);
        for n in &o.notes {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(ic::WARNING).font(theme::icon(15.0)).color(pal.warning));
                ui.label(RichText::new(n).font(theme::ui_font(13.0)).color(pal.ink2));
            });
        }
        ui.add_space(14.0);

        // Paso a paso.
        ui.label(w::caps("Cómo se calcula"));
        w::hline(ui);
        for s in &o.steps {
            let (font, col) = match s.level {
                2 => (theme::mono_bold(16.0), color),
                1 => (theme::mono_bold(13.5), pal.ink),
                _ => (theme::mono(13.0), pal.ink2),
            };
            if s.level == 2 {
                w::hline(ui);
            }
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(RichText::new(&s.label).font(if s.level > 0 { theme::medium(14.0) } else { theme::ui_font(13.5) }).color(pal.ink));
                    if !s.note.is_empty() {
                        ui.label(RichText::new(&s.note).font(theme::ui_font(11.5)).color(pal.muted));
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let v = if s.value < 0.0 { format!("−{}", eur(-s.value)) } else { eur(s.value) };
                    ui.label(RichText::new(w::hide(v, privacy)).font(font).color(col));
                });
            });
            ui.add_space(4.0);
        }
        ui.add_space(14.0);

        // De dónde salen los datos y qué revisar.
        ui.columns(2, |c| {
            c[0].label(w::caps("De dónde salen los datos"));
            w::hline(&mut c[0]);
            let line = |ui: &mut Ui, t: String| {
                ui.horizontal_wrapped(|ui| {
                    w::color_strip(ui, pal.muted, vec2(6.0, 6.0));
                    ui.label(RichText::new(t).font(theme::ui_font(12.5)).color(pal.ink2));
                });
            };
            for (name, v) in &input.payers {
                line(&mut c[0], format!("{name}: {} de rendimientos del trabajo", w::hide(eur(*v), privacy)));
            }
            line(&mut c[0], format!("{} nóminas importadas de {year}", input.payslips));
            if input.interest > 0.0 {
                line(&mut c[0], format!("Intereses de cuentas: {} brutos, {} ya retenidos por el banco", w::hide(eur(input.interest), privacy), w::hide(eur(input.interest_withheld), privacy)));
            }
            if input.sales > 0 {
                line(&mut c[0], format!("{} venta(s) de inversiones: {}", input.sales, w::hide(eur(input.gains), privacy)));
            }

            c[1].label(w::caps("Qué revisar en el borrador de Hacienda"));
            w::hline(&mut c[1]);
            let mut checks = vec![
                "Que aparezcan todos tus pagadores y que lo cobrado y lo retenido coincida con el certificado de retenciones de cada empresa.".to_string(),
                "Que los intereses y las ventas de inversiones coincidan con los datos fiscales de tu banco o bróker.".to_string(),
                "Tu situación personal y familiar, y tu comunidad autónoma de residencia.".to_string(),
                "Gastos que puedes añadir: cuotas sindicales o de colegio profesional obligatorio, donativos, aportaciones a planes de pensiones.".to_string(),
            ];
            if age == "menos35" {
                checks.push("Con menos de 35 años, mira en Renta Web las deducciones autonómicas para jóvenes de tu comunidad (alquiler de vivienda, emancipación, adquisición de vivienda…).".into());
            }
            checks.push("Esta app no aplica deducciones autonómicas ni familiares: Renta Web sí, y pueden bajar el resultado.".into());
            for t in checks {
                line(&mut c[1], t);
            }
        });
        ui.add_space(12.0);
        ui.label(
            RichText::new("Orientativo: escalas estatal, autonómicas y del ahorro de 2026, reducción por rendimientos del trabajo vigente y límites de obligación del manual de la renta 2025. No sustituye a Renta Web ni a un asesor.")
                .font(theme::ui_font(11.5))
                .color(pal.muted),
        );
    });
}
