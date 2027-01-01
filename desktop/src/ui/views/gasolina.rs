//! Gasolina: lo que gasta el coche, a partir de los repostajes con precio y km.

use egui::{Align, Layout, RichText, Sense, Ui, vec2};
use egui_phosphor::light as ic;

use crate::ledger::Tx;
use crate::ledger::fuel::{self, Change, Fill};
use crate::ui::charts;
use crate::ui::forms::Modal;
use crate::ui::theme::{self, p};
use crate::ui::widgets::{self as w, Kind};
use crate::ui::workspace::Workspace;
use crate::util;

/// Litros a los 100 km: «6,4 l».
pub fn litres(v: f64) -> String {
    format!("{} l", util::fmt_dec1(v))
}

pub fn show(ws: &mut Workspace, ui: &mut Ui) {
    let pal = p();
    let privacy = ws.privacy;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Gasolina").font(theme::wide(22.0)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if w::button_ex(ui, Some(ic::PLUS), "Repostaje", Kind::Primary, true, true).clicked() {
                ws.modal = Modal::new_fuel(&ws.core);
            }
        });
    });
    ui.label(RichText::new("Lo que te cuesta mover el coche, con el precio del litro y los km que apuntas en cada repostaje.").color(pal.muted));
    ui.add_space(12.0);
    let s = ws.core.fuel_stats();
    super::scroll(ui, "gasolina", |ui| {
        if s.fills.is_empty() {
            w::empty_state(ui, ic::GAS_PUMP, "Sin repostajes", "Al apuntar un gasto de gasolina, añade el precio del litro y los km hechos desde el anterior.");
        } else {
            let period = if s.last_year { "últimos 12 meses" } else { "todo lo apuntado" };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 46.0;
                let mut big = |label: &str, value: String, sub: String| {
                    ui.vertical(|ui| {
                        ui.label(w::caps(label));
                        ui.label(RichText::new(value).font(theme::display(34.0)).color(pal.ink));
                        ui.label(RichText::new(sub).font(theme::mono(11.5)).color(pal.muted));
                    });
                };
                let none = || "—".to_string();
                big("A los 100 km", s.c100.map(|c| w::hide(util::eur(c), privacy)).unwrap_or_else(none), format!("media · {period}"));
                big("Consumo", s.l100.map(litres).unwrap_or_else(none), "a los 100 km".into());
                big("Al mes", s.month_cents.map(|c| w::hide(util::eur(c), privacy)).unwrap_or_else(none), s.month_km.map(|k| format!("unos {} km", util::group(k as u64))).unwrap_or_else(|| "con más repostajes".into()));
                big("El litro", s.price.map(|v| format!("{} €", fuel::price_str(v))).unwrap_or_else(none), "precio medio".into());
            });
            ui.add_space(12.0);
            if let Some(c) = &s.change {
                last_fill(ui, c, privacy);
                ui.add_space(14.0);
            }
            let (labels, values): (Vec<String>, Vec<i64>) = s.fills.iter().take(24).rev().filter_map(|f| Some((util::date_short(&f.tx.date), f.e.c100?))).unzip();
            if values.len() > 1 {
                ui.label(w::caps("Euros a los 100 km en cada repostaje"));
                w::hline(ui);
                charts::line(ui, &labels, &values, 150.0, pal.ink, privacy);
                ui.add_space(16.0);
            }
            ui.horizontal(|ui| {
                ui.label(w::caps("Repostajes"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let t = format!("{} · {} · {} l · {} km en {period}", s.count, w::hide(util::eur(s.spent_cents), privacy), util::group(s.litres.round() as u64), util::group(s.km as u64));
                    ui.label(RichText::new(t).font(theme::mono(11.5)).color(pal.muted));
                });
            });
            w::hline(ui);
            table(ws, ui, &s.fills);
        }
        if !s.missing.is_empty() {
            ui.add_space(18.0);
            ui.label(w::caps("Sin precio ni km"));
            w::hline(ui);
            ui.label(RichText::new("Estos gastos parecen de gasolina. Si recuerdas los datos, ábrelos y complétalos para que cuenten.").color(pal.muted));
            ui.add_space(4.0);
            for t in s.missing.iter().take(12) {
                let cells = [util::date_short(&t.date), t.note.clone(), w::hide(util::eur(t.amount_cents), privacy)];
                if row(ui, t, &cells, &[120.0, 260.0, 110.0], 1).clicked() {
                    ws.modal = Modal::edit_tx(t);
                }
            }
        }
    });
}

/// El último repostaje frente a los demás: cuánto es por el precio y cuánto por el consumo.
fn last_fill(ui: &mut Ui, c: &Change, privacy: bool) {
    let pal = p();
    let (icon, color, head) = if c.total.abs() < 10 {
        (ic::EQUALS, pal.ink2, "El último repostaje te ha salido como siempre.".to_string())
    } else {
        let more = c.total > 0;
        let t = format!("El último te ha salido {} {} a los 100 km que de media.", w::hide(util::eur(c.total.abs()), privacy), if more { "más caro" } else { "más barato" });
        (if more { ic::TREND_UP } else { ic::TREND_DOWN }, if more { pal.critical } else { pal.positive }, t)
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(icon).font(theme::icon(18.0)).color(color));
        ui.label(RichText::new(head).font(theme::medium(14.0)));
        if c.total.abs() >= 10 && !privacy {
            ui.label(RichText::new(format!("{} por el precio y {} por el consumo.", util::eur_signed(c.by_price), util::eur_signed(c.by_use))).color(pal.ink2));
        }
    });
}

const COLS: [f32; 7] = [120.0, 130.0, 90.0, 80.0, 80.0, 110.0, 120.0];

fn table(ws: &mut Workspace, ui: &mut Ui, fills: &[Fill]) {
    let pal = p();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
    let mut x = rect.left() + 8.0;
    for (i, (h, cw)) in ["Fecha", "Importe", "€/litro", "Litros", "Km", "l / 100 km", "€ / 100 km"].iter().zip(COLS).enumerate() {
        let (pos, al) = if i == 0 { (x, egui::Align2::LEFT_CENTER) } else { (x + cw, egui::Align2::RIGHT_CENTER) };
        ui.painter().text(egui::pos2(pos, rect.center().y), al, h, theme::mono(11.0), pal.muted);
        x += cw;
    }
    for f in fills.iter().take(60) {
        let t = &f.tx;
        let dash = || "—".to_string();
        let cells = [
            util::date_short(&t.date),
            w::hide(util::fmt_num(t.amount_cents), ws.privacy),
            if t.fuel_price > 0 { fuel::price_str(t.fuel_price) } else { dash() },
            f.e.litres.map(util::fmt_dec1).unwrap_or_else(dash),
            if t.fuel_km > 0 { util::group(t.fuel_km as u64) } else { dash() },
            f.e.l100.map(|v| format!("{}{}", util::fmt_dec1(v), if f.e.odd { " (?)" } else { "" })).unwrap_or_else(dash),
            f.e.c100.map(|c| w::hide(util::fmt_num(c), ws.privacy)).unwrap_or_else(dash),
        ];
        let r = row(ui, t, &cells, &COLS, 0);
        let r = if f.e.odd { r.on_hover_text("Un consumo raro: revisa el precio, los km o si llenaste el depósito") } else { r };
        if r.clicked() {
            ws.modal = Modal::edit_tx(t);
        }
    }
}

/// Fila que abre el gasto. Las primeras columnas (hasta `left`) van a la izquierda.
fn row(ui: &mut Ui, t: &Tx, cells: &[String], cols: &[f32], left: usize) -> egui::Response {
    let pal = p();
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Editar {} del {}", t.note, t.date)));
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(rect, w::R2, pal.surface);
    }
    let mut x = rect.left() + 8.0;
    for (i, (c, cw)) in cells.iter().zip(cols).enumerate() {
        let (pos, al) = if i <= left { (x, egui::Align2::LEFT_CENTER) } else { (x + cw, egui::Align2::RIGHT_CENTER) };
        ui.painter().text(egui::pos2(pos, rect.center().y), al, c, theme::mono(13.0), if i == 0 { pal.ink2 } else { pal.ink });
        x += cw;
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
