#![cfg_attr(
    all(windows, not(test), not(debug_assertions)),
    windows_subsystem = "windows"
)]
mod app;

#[cfg(test)]
fn main() {
    app::tests::webview_roundtrip();
}

#[cfg(not(test))]
fn run() -> Result<(), String> {
    use orbit_card::storage;
    use std::path::Path;

    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [] => app::launch(),
        [flag, input, output] if flag == "--render" => {
            let p = storage::read(Path::new(input))?;
            storage::export_png(Path::new(output), &p)
        }
        _ => Err("Usage: orbit-card [--render input.json output.png]".into()),
    }
}

#[cfg(not(test))]
fn main() -> std::process::ExitCode {
    use std::process::ExitCode;

    if let Err(msg) = run() {
        eprintln!("{msg}");
        #[cfg(not(target_os = "linux"))]
        if std::env::args_os().len() == 1 {
            rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Error)
                .set_title("Orbit Card")
                .set_description(msg)
                .show();
        }
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
