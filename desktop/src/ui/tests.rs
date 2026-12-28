//! Pruebas del espacio de trabajo sin ventana: se dibuja la app de verdad con
//! datos inventados y se le mandan teclas. Cada prueba usa su carpeta temporal.

use egui::{Event, Key, Modifiers, RawInput};

use super::forms::{Confirm, Modal, TxForm};
use super::theme;
use super::workspace::{NAV, View, Workspace};
use crate::ledger::{Core, TxInput};
use crate::store::{self, Sealer};
use crate::util;

struct Bench {
    ctx: egui::Context,
    ws: Workspace,
    t: f64,
    /// Control que toma el foco en el siguiente fotograma.
    focus: Option<egui::Id>,
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(store::data_dir());
    }
}

const PASS: &str = "clave-de-prueba";

fn bench(core: Core) -> Bench {
    let dir = store::data_dir();
    assert!(dir.starts_with(std::env::temp_dir()), "las pruebas no tocan los datos del usuario");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::fonts());
    theme::apply(&ctx, true);
    // La ventana lleva un rato abierta (pantalla de contraseña) al entrar.
    let mut b = Bench { ctx, ws: Workspace::new(core, Sealer::new(PASS).unwrap(), true), t: 20.0, focus: None };
    b.frame(vec![]);
    b
}

fn empty() -> Core {
    Core::new(crate::db::new_memory().unwrap())
}

fn demo() -> Core {
    let path = store::data_dir().with_extension("demo.db");
    crate::demo::write(&path).unwrap();
    let conn = crate::db::import_sqlite_file(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    Core::new(conn)
}

fn open(pass: &str) -> Result<Core, String> {
    let bytes = std::fs::read(store::data_file()).map_err(|e| e.to_string())?;
    let (_, plain) = Sealer::open(&bytes, pass).map_err(|e| e.to_string())?;
    Ok(Core::new(crate::db::from_bytes(&plain).map_err(|e| e.to_string())?))
}

fn spend(core: &mut Core, cents: i64, note: &str) -> i64 {
    core.create_tx(&TxInput { ty: "gasto".into(), amount_cents: cents, note: note.into(), account: "Banco".into(), ..Default::default() }).unwrap()
}

impl Bench {
    /// Un fotograma; devuelve si la app pide bloquear.
    fn frame(&mut self, events: Vec<Event>) -> bool {
        self.t += 0.05;
        let mut lock = false;
        let raw = RawInput {
            time: Some(self.t),
            screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1440.0, 900.0))),
            events,
            ..Default::default()
        };
        let (ws, focus) = (&mut self.ws, self.focus.take());
        let mut out = self.ctx.run_ui(raw, |ui| {
            if let Some(id) = focus {
                ui.memory_mut(|m| m.request_focus(id));
            }
            lock |= ws.ui(ui)
        });
        out.textures_delta.clear();
        lock
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) -> bool {
        let ev = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        let lock = self.frame(vec![Event::ModifiersChanged(modifiers), ev(true)]);
        self.frame(vec![ev(false), Event::ModifiersChanged(Modifiers::NONE)]) || lock
    }

    fn click(&mut self, pos: egui::Pos2) {
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
        }
        self.frame(vec![]);
    }

    fn toasts(&self) -> String {
        self.ws.toasts.iter().map(|t| t.text.as_str()).collect::<Vec<_>>().join(" | ")
    }

    /// Hace imposible escribir el archivo de datos: su temporal es una carpeta.
    fn break_disk(&self) -> std::path::PathBuf {
        let p = store::data_file().with_extension("fzl.tmp");
        std::fs::create_dir_all(&p).unwrap();
        p
    }
}

#[test]
fn todas_las_secciones_se_dibujan() {
    let mut b = bench(demo());
    for privacy in [false, true] {
        b.ws.privacy = privacy;
        for (v, _, _) in NAV {
            b.ws.view = v;
            b.frame(vec![]);
            b.frame(vec![]);
        }
    }
    // Movimientos de todos los meses, con «Mostrar más».
    b.ws.view = View::Movimientos;
    b.ws.views.mov.month = None;
    b.frame(vec![]);
}

#[test]
fn si_no_se_puede_guardar_no_se_pierde_nada() {
    let mut b = bench(empty());
    let tmp = b.break_disk();
    spend(&mut b.ws.core, 100, "importante");
    b.key(Key::S, Modifiers::COMMAND);
    assert!(b.ws.save_error.is_some());
    assert!(!b.toasts().contains("Guardado"), "{}", b.toasts());
    assert!(b.toasts().contains("No se pudo guardar"), "{}", b.toasts());
    // Bloquear: la app no se cierra con cambios sin guardar.
    assert!(b.key(Key::L, Modifiers::COMMAND));
    assert!(!b.ws.save_all());
    b.ws.lock_refused();
    assert!(b.ws.privacy);
    assert_eq!(b.ws.core.recent(1)[0].note, "importante");
    // En cuanto el disco vuelve, se guarda solo.
    std::fs::remove_dir(&tmp).unwrap();
    b.t += 10.0;
    b.frame(vec![]);
    assert!(b.ws.save_error.is_none());
    assert_eq!(open(PASS).unwrap().recent(1)[0].note, "importante");
}

#[test]
fn cambio_de_contrasena() {
    let mut b = bench(empty());
    spend(&mut b.ws.core, 100, "uno");
    let tmp = b.break_disk();
    let e = b.ws.change_password("otra-clave-nueva").unwrap_err();
    assert!(e.contains("sigue valiendo la de antes"), "{e}");
    std::fs::remove_dir(&tmp).unwrap();
    // Lo que se guarde ahora sigue abriéndose con la de siempre.
    assert!(b.ws.save_now());
    assert!(open(PASS).is_ok() && open("otra-clave-nueva").is_err());
    b.ws.change_password("otra-clave-nueva").unwrap();
    assert!(open(PASS).is_err());
    assert_eq!(open("otra-clave-nueva").unwrap().recent(1)[0].note, "uno");
}

#[test]
fn los_avisos_de_antes_de_abrir_se_ven() {
    let mut c = empty();
    let rule = crate::ledger::recurring::Recurring { kind: "movimiento".into(), ty: "gasto".into(), amount_cents: 999, note: "Cuota".into(), account: "Banco".into(), day_of_month: 1, active: true, ..Default::default() };
    c.save_recurring(None, &rule).unwrap();
    c.conn.execute("UPDATE recurring SET start_month = ?1, last_applied = ?1", [util::add_months(&util::current_month(), -2)]).unwrap();
    let mut b = bench(c);
    assert!(b.toasts().contains("2 movimientos automáticos"), "{}", b.toasts());
    b.t += 5.0;
    b.frame(vec![]);
    assert!(b.toasts().is_empty());
}

/// Un clic quita el aviso; en los que se pueden deshacer, solo su botón actúa.
#[test]
fn quitar_un_aviso_con_un_clic() {
    let mut b = bench(empty());
    let on_toast = egui::pos2(1440.0 - 60.0, 900.0 - 40.0);
    b.ws.toast("Un aviso de error bastante largo para llegar al punto del clic", true);
    b.frame(vec![]);
    b.frame(vec![]);
    b.click(egui::pos2(700.0, 400.0));
    assert_eq!(b.ws.toasts.len(), 1, "un clic fuera no lo quita");
    b.click(on_toast);
    assert!(b.ws.toasts.is_empty());
    let id = spend(&mut b.ws.core, 500, "Café");
    b.ws.toast_undo("Café apuntado", id);
    b.frame(vec![]);
    b.frame(vec![]);
    b.click(on_toast);
    assert!(b.ws.core.transaction(id).is_none(), "«Deshacer» sigue funcionando");
}

#[test]
fn copia_del_dia_y_antes_de_importar() {
    let mut b = bench(empty());
    let today = store::backups_dir().join(format!("finanzillo-{}.fzl", util::today_str()));
    let first = std::fs::read(&today).unwrap();
    spend(&mut b.ws.core, 100, "de hoy");
    b.t += 5.0;
    b.frame(vec![]);
    b.t += 5.0;
    b.frame(vec![]);
    assert!(b.ws.save_all());
    // Al bloquear o cerrar, la copia del día tiene lo último.
    let last = std::fs::read(&today).unwrap();
    assert_ne!(first, last);
    assert_eq!(last, std::fs::read(store::data_file()).unwrap());
    // Una carpeta externa que no existe se avisa.
    let bad = store::data_dir().join("archivo");
    std::fs::write(&bad, b"x").unwrap();
    b.ws.core.set_setting("backup_dir", &bad.display().to_string()).unwrap();
    assert!(b.ws.save_all());
    assert!(b.ws.backup_error.as_ref().unwrap().contains("archivo"));
    assert!(b.toasts().contains("La copia de seguridad ha fallado"), "{}", b.toasts());
    // Importar otra base guarda antes la de ahora.
    let db = store::data_dir().join("otra.db");
    crate::demo::write(&db).unwrap();
    b.ws.import_database(&db).unwrap();
    assert!(b.ws.core.recent(1)[0].note != "de hoy");
    b.frame(vec![]);
    let copy = std::fs::read_dir(store::backups_dir()).unwrap().flatten().find(|e| e.file_name().to_string_lossy().starts_with("antes-de-importar-")).unwrap();
    let (_, plain) = Sealer::open(&std::fs::read(copy.path()).unwrap(), PASS).unwrap();
    assert_eq!(Core::new(crate::db::from_bytes(&plain).unwrap()).recent(1)[0].note, "de hoy");
}

#[test]
fn copia_al_estrenar_version() {
    let mut c = empty();
    spend(&mut c, 100, "de la versión anterior");
    let b = bench(c);
    // Se cierra con la marca de otra versión y se vuelve a abrir.
    b.ws.core.conn.execute("UPDATE app_settings SET value = '2.0.0' WHERE key = 'app_version'", []).unwrap();
    let plain = crate::db::to_bytes(&b.ws.core.conn).unwrap();
    store::write_atomic(&store::data_file(), &Sealer::new(PASS).unwrap().seal(&plain).unwrap()).unwrap();
    let before = std::fs::read(store::data_file()).unwrap();
    let ws = Workspace::new(open(PASS).unwrap(), Sealer::new(PASS).unwrap(), true);
    let copy = store::backups_dir().join(format!("antes-de-{}.fzl", env!("CARGO_PKG_VERSION")));
    assert_eq!(std::fs::read(copy).unwrap(), before);
    assert_eq!(ws.core.setting("app_version").as_deref(), Some(env!("CARGO_PKG_VERSION")));
}

#[test]
fn atajos_con_un_dialogo_abierto() {
    let mut b = bench(demo());
    b.key(Key::N, Modifiers::COMMAND);
    if let Modal::Tx(f) = &mut b.ws.modal {
        f.amount = "12,50".into();
    }
    let keeps = |b: &Bench| matches!(&b.ws.modal, Modal::Tx(TxForm { kind: 0, amount, .. }) if amount == "12,50");
    b.key(Key::T, Modifiers::COMMAND);
    assert!(keeps(&b), "Ctrl+T no borra lo que se está escribiendo");
    b.key(Key::Num3, Modifiers::COMMAND);
    assert!(b.ws.view == View::Mes);
    // Con la lista de categorías abierta, Esc la cierra; el siguiente, el diálogo.
    b.focus = Some(egui::Id::new(("fz_pick", "tx_cat")).with("edit"));
    b.frame(vec![]);
    b.frame(vec![]);
    assert!(super::widgets::popup_open(&b.ctx));
    b.key(Key::Escape, Modifiers::NONE);
    assert!(keeps(&b));
    b.frame(vec![]);
    b.frame(vec![]);
    b.key(Key::Escape, Modifiers::NONE);
    assert!(matches!(b.ws.modal, Modal::None));
}

#[test]
fn alt_flechas_cambian_el_mes_que_se_ve() {
    let mut b = bench(demo());
    let now = util::current_month();
    b.ws.view = View::Movimientos;
    b.key(Key::ArrowLeft, Modifiers::ALT);
    assert_eq!(b.ws.views.mov.month, Some(util::add_months(&now, -1)));
    assert_eq!(b.ws.month, now);
    b.ws.view = View::Informe;
    b.key(Key::ArrowLeft, Modifiers::ALT);
    assert_eq!(b.ws.month, util::add_months(&now, -1));
}

#[test]
fn filtro_de_categoria_al_cambiar_de_tipo() {
    let mut b = bench(demo());
    b.ws.view = View::Movimientos;
    b.ws.views.mov.category = b.ws.core.resolve_category("Ocio", "gasto");
    b.frame(vec![]);
    assert!(b.ws.views.mov.category.is_some());
    b.ws.views.mov.ty = 2;
    b.frame(vec![]);
    assert!(b.ws.views.mov.category.is_none());
}

/// Los diálogos sin importes a la vista cuando se ocultan.
#[test]
fn importes_ocultos_en_la_confirmacion() {
    let mut c = empty();
    let id = spend(&mut c, 4321, "secreto");
    let t = c.transaction(id).unwrap();
    let body = |privacy| match Modal::confirm_delete_tx(&t, privacy) {
        Modal::Confirm { body, action: Confirm::DeleteTx(x), .. } => {
            assert_eq!(x, id);
            body
        }
        _ => panic!("no es una confirmación"),
    };
    assert!(body(false).contains("43,21"));
    assert!(!body(true).contains("43,21"));
}

/// Abrir y guardar una cuenta sin saldo inicial no la deja a cero.
#[test]
fn editar_cuenta_sin_saldo_inicial() {
    let mut c = empty();
    for d in ["2026-01-10", "2026-03-05"] {
        c.create_tx(&TxInput { ty: "ingreso".into(), amount_cents: 5000, account: "Efectivo".into(), date: d.into(), ..Default::default() }).unwrap();
    }
    let a = c.accounts().remove(0);
    assert_eq!((a.stored, a.current_cents), (false, 10000));
    let Modal::Account(f) = Modal::edit_account(&c, &a) else { panic!() };
    assert_eq!(f.date, "2026-01-10");
    let mut b = bench(c);
    b.ws.modal = Modal::Account(f);
    b.frame(vec![]);
    b.key(Key::Enter, Modifiers::COMMAND);
    assert!(matches!(b.ws.modal, Modal::None), "se guardó: {}", b.toasts());
    let a = b.ws.core.accounts().remove(0);
    assert_eq!((a.stored, a.current_cents), (true, 10000));
    // Con una fecha posterior, se avisa de lo que queda fuera.
    assert_eq!(b.ws.core.movements_before("efectivo", "2026-02-01"), 1);
}
