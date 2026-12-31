//! Un archivo cifrado con datos inventados, para probar la web:
//! `cargo run -p finanzillo-movil --example demo -- demo.fzl "clave de prueba"`

use finanzillo_motor::{cifrado::Sealer, db, demo};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (Some(path), Some(password)) = (std::env::args().nth(1), std::env::args().nth(2)) else {
        return Err("uso: demo <archivo.fzl> <contraseña>".into());
    };
    let mut core = demo::build()?;
    let sealer = Sealer::new(&password).map_err(|e| e.to_string())?;
    std::fs::write(&path, sealer.seal(&db::to_bytes(&mut core.conn)?).map_err(|e| e.to_string())?)?;
    println!("{path}");
    Ok(())
}
