//! Spielt eine Exportdatei in eine neue Datenbank der nativen Apps ein (Beispieldaten für `tools/ansichten`).
//! Aufruf: `cargo run -p impala-ffi --example demo_db -- <export.json> <impala67.db>`

use std::process::ExitCode;

use impala_ffi::ImpalaCore;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [json, db] = args.as_slice() else {
        eprintln!("Aufruf: demo_db <export.json> <impala67.db>");
        return ExitCode::FAILURE;
    };
    let run = || -> Result<_, String> {
        let text = std::fs::read_to_string(json).map_err(|e| e.to_string())?;
        let core = ImpalaCore::open(db.clone()).map_err(|e| e.to_string())?;
        let done = core.import_json(text).map_err(|e| e.to_string())?;
        core.save_checkpoint().map_err(|e| e.to_string())?;
        Ok(done)
    };
    match run() {
        Ok(done) => {
            println!("{} Events eingespielt, {} unbrauchbar", done.added, done.malformed);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Fehler: {e}");
            ExitCode::FAILURE
        }
    }
}
