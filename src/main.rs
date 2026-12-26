//! ISDT Studio -- Messen und Auswerten mit ISDT-Ladegeraeten.
//!
//! Laeuft auf Windows, macOS und Linux. Spricht das Geraet ueber USB-HID
//! direkt an, ohne isdttool.
//!
//! Aufrufe:
//!
//! ```text
//! isdt-studio                      Oberflaeche starten
//! isdt-studio --probe              Geraet kurz pruefen und beenden
//! isdt-studio --runs-dir <Pfad>    anderen Speicherort verwenden
//! ```

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// In der Browser-Fassung faellt die ganze Geraeteschicht weg -- USB-HID
// ist dort nicht erreichbar. Damit stehen Teile des Quelltexts ungenutzt
// herum, etwa das Zerlegen der Messwerte. Das ist gewollt und kein
// Versehen, deshalb hier einmal stumm statt an zwanzig Stellen einzeln.
// Nativ bleibt die Pruefung scharf, und dort faellt echter toter Code
// weiterhin auf.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

// Zuerst, damit alle anderen Module `tf!` kennen.
#[macro_use]
mod lang;
mod analysis;
/// Pruefungen gegen einen echten Mitschnitt; enthaelt nur Tests.
#[cfg(test)]
mod pruefungen;
mod config;
/// Nur im Browser: spielt einen aufgezeichneten Lauf ab.
#[cfg(target_arch = "wasm32")]
mod demo;
mod device;
mod export;
mod messreihe;
mod model;
/// Haelt den Rechner waehrend einer Aufzeichnung wach. Im Browser
/// gibt es nichts einzuschlafen.
#[cfg(not(target_arch = "wasm32"))]
mod power;
/// Das Rahmenformat des Geraets. Nur die Geraeteschicht braucht es.
#[cfg(not(target_arch = "wasm32"))]
mod protocol;
mod sampler;
mod ui;

use std::path::PathBuf;

#[cfg(not(target_arch = "wasm32"))]
use anyhow::Result;

#[cfg(not(target_arch = "wasm32"))]
use crate::device::Charger;

/// Einstieg im Browser.
///
/// Dort gibt es kein Fenster, das sich oeffnen liesse, und keine
/// Befehlszeile: eframe haengt sich an eine Zeichenflaeche im HTML.
/// Ein Geraet ist nicht erreichbar -- der Browser kommt an USB-HID
/// nicht heran --, deshalb spielt die Demo einen aufgezeichneten Lauf
/// ab. Siehe `sampler::Sampler::start` in der Browser-Fassung.
#[cfg(target_arch = "wasm32")]
fn main() {
    // Ohne das meldet ein Absturz in der Konsole nur "unreachable".
    console_error_panic_hook::set_once();

    let web_options = eframe::WebOptions::default();
    wasm_bindgen_futures::spawn_local(async {
        use eframe::wasm_bindgen::JsCast as _;
        let flaeche = web_sys::window()
            .expect("kein window")
            .document()
            .expect("kein document")
            .get_element_by_id("zeichenflaeche")
            .expect("Zeichenflaeche nicht gefunden")
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .expect("Element ist keine Zeichenflaeche");

        let ergebnis = eframe::WebRunner::new()
            .start(
                flaeche,
                web_options,
                Box::new(|cc| {
                    // Im Browser gibt es kein Dateisystem. Die Pfade
                    // bleiben leer; was sie laedt, faellt auf die
                    // eingebauten Werte zurueck.
                    let leer = PathBuf::new();
                    let cfg = crate::config::Config::default();
                    Ok(Box::new(ui::App::new(cc, leer.clone(), leer, cfg)))
                }),
            )
            .await;
        if let Err(e) = ergebnis {
            web_sys::console::error_1(&format!("Start fehlgeschlagen: {e:?}").into());
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();

    // Als Erstes, damit auch --help und --probe in der eingestellten
    // Sprache antworten.
    let config_dir = app_dir();
    let cfg = crate::config::Config::load(&config_dir);
    lang::setzen(cfg.sprache);

    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return Ok(());
    }
    if args.iter().any(|a| a == "--probe") {
        return probe();
    }

    // Die Einstellungen liegen im Programmordner, nicht im Messordner:
    // wer mit --runs-dir eine andere Platte ansteuert, will deswegen
    // nicht seine Kuerzel und sein Farbthema verlieren.
    if let Err(e) = std::fs::create_dir_all(&config_dir) {
        // Kein Abbruch -- messen geht auch ohne gespeicherte
        // Einstellungen. Aber es soll nicht stillschweigend geschehen.
        eprintln!(
            "{}", tf!("Hinweis: {} liess sich nicht anlegen ({e}). Einstellungen \
             werden nicht gespeichert.", "Note: could not create {} ({e}). Settings will not be saved.",
            export::pfad_kurz(&config_dir)
        ));
    }

    // Reihenfolge: --runs-dir schlaegt alles, dann der zuletzt selbst
    // gewaehlte Ordner, dann der Vorgabeort. Einen gespeicherten
    // Ordner, den es nicht mehr gibt (abgezogener Stick, umbenannter
    // Netzpfad), nicht blind wieder anlegen -- sonst liegt am Ende ein
    // leerer Ordner da, wo einmal ein Stick war, und die Laeufe
    // scheinen verschwunden.
    let runs_dir = match args.iter().position(|a| a == "--runs-dir") {
        Some(i) => args
            .get(i + 1)
            .map(PathBuf::from)
            .unwrap_or_else(default_runs_dir),
        None => {
            let gemerkt = PathBuf::from(&cfg.runs_dir);
            if !cfg.runs_dir.is_empty() && gemerkt.is_dir() {
                gemerkt
            } else {
                if !cfg.runs_dir.is_empty() {
                    eprintln!(
                        "{}", tf!("Hinweis: {} ist nicht erreichbar, es gilt wieder der \
                         Vorgabeort.", "Note: {} is not reachable, falling back to the default location.",
                        export::pfad_kurz(&gemerkt)
                    ));
                }
                default_runs_dir()
            }
        }
    };
    if let Err(e) = std::fs::create_dir_all(&runs_dir) {
        eprintln!(
            "{}", tf!("Achtung: {} liess sich nicht anlegen ({e}). Messungen lassen \
             sich dort nicht speichern.", "Warning: could not create {} ({e}). Measurements cannot be saved there.",
            export::pfad_kurz(&runs_dir)
        ));
    }

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size(cfg.window_size.unwrap_or([1180.0, 820.0]))
            .with_maximized(cfg.maximized)
            .with_min_inner_size([820.0, 560.0])
            .with_title("ISDT Studio"),
        ..Default::default()
    };

    eframe::run_native(
        "ISDT Studio",
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, runs_dir, config_dir, cfg)))),
    )
    .map_err(|e| anyhow::anyhow!(tf!("Fenster liess sich nicht oeffnen: {e}", "Could not open the window: {e}")))
}

#[cfg(not(target_arch = "wasm32"))]
fn print_help() {
    println!(
        "{}", tf!("ISDT Studio -- Messen und Auswerten mit ISDT-Ladegeraeten\n\
         \n\
         Aufrufe:\n  \
           isdt-studio                   Oberflaeche starten\n  \
           isdt-studio --probe           Geraet kurz pruefen und beenden\n  \
           isdt-studio --runs-dir <Pfad> anderen Speicherort verwenden\n\
         \n\
         Standard-Speicherort: {}", "ISDT Studio -- measuring and analysing with ISDT chargers\n\nUsage:\n  isdt-studio                   start the interface\n  isdt-studio --probe           check the device briefly and exit\n  isdt-studio --runs-dir <path> use a different storage location\n\nDefault storage location: {}",
        // Auch --help landet in Fehlerberichten; der volle Pfad
        // traegt den Benutzernamen.
        export::pfad_kurz(&default_runs_dir())
    ));
}

/// Der Ordner des Programms, je nach System an der ueblichen Stelle.
#[cfg(not(target_arch = "wasm32"))]
fn app_dir() -> PathBuf {
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    };
    match base {
        Some(b) => b.join("isdt-studio"),
        None => PathBuf::from("."),
    }
}

/// Wo die Laeufe abgelegt werden.
#[cfg(not(target_arch = "wasm32"))]
fn default_runs_dir() -> PathBuf {
    app_dir().join("laeufe")
}

/// Kurzer Hardwaretest ohne Oberflaeche.
#[cfg(not(target_arch = "wasm32"))]
fn probe() -> Result<()> {
    let found = device::find_devices()?;
    println!("{}", tf!("Gefundene Geraete: {}", "Devices found: {}", found.len()));
    for d in &found {
        println!(
            "  {:04x}:{:04x}  {} {}",
            d.vendor_id, d.product_id, d.manufacturer, d.product
        );
    }
    if found.is_empty() {
        println!("{}", tf!("Kein ISDT-Geraet gefunden. Datenfaehiges USB-C-Kabel verwendet?", "No ISDT device found. Are you using a USB-C cable that carries data?"));
        return Ok(());
    }

    let mut c = Charger::open_first()?;
    println!("{}", tf!("Verbindungstest: {:?}", "Connection test: {:?}", c.link_test()?));

    let info = c.device_info()?;
    println!(
        "{}", tf!("Modell {}  Name {}  HW {}  Bootloader {}  Anwendung {}", "Model {}  Name {}  HW {}  Bootloader {}  Application {}",
        info.model, info.name, info.hardware_version, info.bootloader_version, info.app_version
    ));
    match c.serial_number()? {
        Some(s) => println!("{}", tf!("Seriennummer: {s}", "Serial number: {s}")),
        None => println!("{}", tf!("Seriennummer: vom Geraet nicht unterstuetzt", "Serial number: not supported by the device")),
    }

    let channels = c.detect_channel_count(&info.model, 16);
    println!("{}", tf!("Schaechte: {channels}", "Slots: {channels}"));

    for ch in 0..channels {
        match c.metrics(ch)? {
            Some(m) => println!(
                "{}", tf!("  Schacht {}: {:.3} V  {:+.3} A  Modus {} ({})  {} mAh  {} mWh", "  Slot {}: {:.3} V  {:+.3} A  Mode {} ({})  {} mAh  {} mWh",
                ch + 1,
                m.voltage_v,
                m.current_a,
                m.mode_id,
                m.mode_text().0,
                m.capacity_raw,
                m.energy_mwh
            )),
            None => println!("{}", tf!("  Schacht {}: keine Antwort", "  Slot {}: no reply", ch + 1)),
        }
    }
    println!(
        "{}", tf!("Letzte Einzelabfrage: {:.2} ms", "Last single query: {:.2} ms",
        c.last_roundtrip.as_secs_f64() * 1000.0
    ));
    Ok(())
}
