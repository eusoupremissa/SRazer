mod audio;
mod autostart;
mod hid;
mod mixer;
mod tray;
mod ui;

/// Opens the native panel or reports detection to the terminal.
fn main() -> std::process::ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("--control") => ui::run(true),
        None | Some("--daemon" | "--quit" | "--classic") => ui::run(false),
        Some("--autostart") => match std::env::args().nth(2).as_deref() {
            Some("on" | "off") => {
                let enable = std::env::args().nth(2).as_deref() == Some("on");
                if let Err(error) = autostart::set_enabled(enable) {
                    eprintln!("{error}");
                    return std::process::ExitCode::FAILURE;
                }
                std::process::ExitCode::SUCCESS
            }
            _ => {
                eprintln!("Uso: srazer --autostart on|off");
                std::process::ExitCode::FAILURE
            }
        },
        Some("--led") => {
            let on = match std::env::args().nth(2).as_deref() {
                Some("on") => true,
                Some("off") => false,
                _ => {
                    eprintln!("Uso: srazer --led on|off");
                    return std::process::ExitCode::FAILURE;
                }
            };
            match hid::open().and_then(|device| device.set_led(on)) {
                Ok(()) => std::process::ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("LED do Kraken: {error}");
                    std::process::ExitCode::FAILURE
                }
            }
        }
        Some("--diagnostico") => {
            println!(
                "USB 1532:0527: {}",
                if audio::usb_present() {
                    "detectado"
                } else {
                    "ausente"
                }
            );
            match audio::scan() {
                Ok(headset) => {
                    println!("Saídas estéreo detectadas no PipeWire: {:?}", headset.outputs);
                    if !headset.outputs.is_empty() {
                        return std::process::ExitCode::SUCCESS;
                    }
                }
                Err(error) => eprintln!("{error}"),
            }
            std::process::ExitCode::FAILURE
        }
        Some(_) => {
            eprintln!("Uso: srazer [--daemon | --quit | --diagnostico | --led on|off | --autostart on|off]");
            std::process::ExitCode::FAILURE
        }
    }
}
