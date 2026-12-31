//! Dónde vive el archivo de datos en el PC: carpeta, escritura atómica, copias
//! y una sola ventana a la vez. El cifrado está en `finanzillo_motor::cifrado`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub use finanzillo_motor::cifrado::*;

#[cfg(test)]
thread_local! {
    /// Las pruebas con dos aparatos dan a cada uno su carpeta.
    pub static DEVICE: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") };
}

/// Carpeta de datos: %APPDATA%\FinanZillo (o FINANZILLO_DATA_DIR para pruebas).
pub fn data_dir() -> PathBuf {
    // Las pruebas automáticas nunca tocan los datos del usuario: cada una
    // tiene su carpeta temporal.
    #[cfg(test)]
    if true {
        return std::env::temp_dir().join(format!("finanzillo-pruebas-{}-{:?}{}", std::process::id(), std::thread::current().id(), DEVICE.get()));
    }
    if let Ok(d) = std::env::var("FINANZILLO_DATA_DIR") {
        if !d.trim().is_empty() {
            return PathBuf::from(d);
        }
    }
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("FinanZillo")
}

pub fn data_file() -> PathBuf {
    data_dir().join("finanzillo.fzl")
}

pub fn backups_dir() -> PathBuf {
    data_dir().join("copias")
}

/// Una sola ventana por carpeta de datos: con dos, la última en guardar
/// borraría lo de la otra. El bloqueo dura lo que viva el archivo devuelto.
pub enum Instance {
    Only(#[allow(dead_code)] Option<fs::File>),
    AlreadyOpen,
}

pub fn lock_instance() -> Instance {
    let dir = data_dir();
    let _ = fs::create_dir_all(&dir);
    let Ok(f) = fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("finanzillo.lock")) else {
        return Instance::Only(None);
    };
    match f.try_lock() {
        Err(fs::TryLockError::WouldBlock) => Instance::AlreadyOpen,
        // Si el disco no admite bloqueos, se abre igual.
        Ok(()) | Err(fs::TryLockError::Error(_)) => Instance::Only(Some(f)),
    }
}

/// Renombra insistiendo un poco: un antivirus u OneDrive pueden tener el
/// archivo cogido un instante.
fn rename_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut wait = 30;
    loop {
        match fs::rename(from, to) {
            Err(_) if wait <= 240 => {
                std::thread::sleep(std::time::Duration::from_millis(wait));
                wait *= 2;
            }
            r => return r,
        }
    }
}

/// Escritura atómica: archivo temporal en la misma carpeta + renombrado.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("fzl.tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    if let Err(e) = rename_retry(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

/// Copia del día del archivo cifrado en `copias/` (y en una carpeta externa
/// opcional, p. ej. OneDrive). Si ya había una de hoy, se actualiza. Conserva
/// las últimas `keep`. Si una carpeta falla, la otra se guarda igual.
pub fn daily_backup(sealed: &[u8], external: Option<&Path>, keep: usize) -> Result<(), String> {
    let name = format!("finanzillo-{}.fzl", crate::util::today_str());
    let mut errors = Vec::new();
    for dir in std::iter::once(backups_dir()).chain(external.map(Path::to_path_buf)) {
        match write_atomic(&dir.join(&name), sealed) {
            Ok(()) => prune(&dir, "finanzillo-", keep),
            Err(StoreError::Io(e)) => errors.push(format!("{}: {e}", dir.display())),
            Err(e) => errors.push(format!("{}: {e}", dir.display())),
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join(" · ")) }
}

/// Copia aparte del archivo de datos antes de algo que lo cambia entero:
/// importar otra base o estrenar versión. `None` si aún no hay archivo.
pub fn safety_copy(what: &str) -> Result<Option<PathBuf>, StoreError> {
    if !data_file().exists() {
        return Ok(None);
    }
    let target = backups_dir().join(format!("antes-de-{what}.fzl"));
    write_atomic(&target, &fs::read(data_file())?)?;
    prune(&backups_dir(), "antes-de-importar-", 5);
    Ok(Some(target))
}

fn prune(dir: &Path, prefix: &str, keep: usize) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut files: Vec<PathBuf> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(prefix) && n.ends_with(".fzl"))
        })
        .collect();
    files.sort();
    if files.len() > keep {
        for f in &files[..files.len() - keep] {
            let _ = fs::remove_file(f);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn una_sola_ventana() {
        let first = lock_instance();
        assert!(matches!(first, Instance::Only(Some(_))));
        assert!(matches!(lock_instance(), Instance::AlreadyOpen));
        drop(first);
        assert!(matches!(lock_instance(), Instance::Only(Some(_))));
        let _ = fs::remove_dir_all(data_dir());
    }

    #[test]
    fn copia_del_dia_al_dia() {
        let ext = data_dir().join("externa");
        daily_backup(b"uno", Some(&ext), 30).unwrap();
        daily_backup(b"dos", Some(&ext), 30).unwrap();
        let name = format!("finanzillo-{}.fzl", crate::util::today_str());
        assert_eq!(fs::read(backups_dir().join(&name)).unwrap(), b"dos");
        assert_eq!(fs::read(ext.join(&name)).unwrap(), b"dos");
        // Carpeta externa imposible (hay un archivo con ese nombre): se avisa,
        // pero la copia local se guarda.
        let bad = data_dir().join("archivo");
        fs::write(&bad, b"x").unwrap();
        assert!(daily_backup(b"tres", Some(&bad), 30).unwrap_err().contains("archivo"));
        assert_eq!(fs::read(backups_dir().join(&name)).unwrap(), b"tres");
        assert!(safety_copy("importar-1").unwrap().is_none());
        write_atomic(&data_file(), b"datos").unwrap();
        for i in 0..7 {
            safety_copy(&format!("importar-{i}")).unwrap();
        }
        assert_eq!(fs::read_dir(backups_dir()).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with("antes-de-")).count(), 5);
        let _ = fs::remove_dir_all(data_dir());
    }
}
