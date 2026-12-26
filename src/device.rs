//! Zugriff auf das Ladegeraet ueber USB-HID.
//!
//! Nur Lesebefehle, mit einer Ausnahme: [`Charger::rename`] schreibt und
//! startet das Geraet neu. Befehle, die die Firmware anfassen -- Wechsel in
//! den Bootloader, Firmware schreiben oder pruefen, Rohbefehle -- sind hier
//! bewusst **nicht** umgesetzt. Ein Fehlgriff dort macht das Geraet
//! unbrauchbar, und fuer das Messen und Auswerten braucht es sie nicht.

// Der USB-Teil dieser Datei faellt im Browser weg: hidapi spricht die
// HID-Treiber des Betriebssystems an, die es dort nicht gibt. Was
// bleibt, sind die reinen Modellauskuenfte weiter unten -- die braucht
// die Oberflaeche auch in der Demo.
#[cfg(not(target_arch = "wasm32"))]
use crate::lang::tr;
#[cfg(not(target_arch = "wasm32"))]
mod usb {
    pub(crate) use std::time::{Duration, Instant};

    pub(crate) use anyhow::{anyhow, Context, Result};
    pub(crate) use hidapi::{HidApi, HidDevice};

    pub(crate) use crate::model::{parse_device_info, parse_metrics, DeviceInfo, Metrics};
    pub(crate) use crate::protocol::{self, PacketAssembler, FRAME_SIZE};
}
#[cfg(not(target_arch = "wasm32"))]
use usb::*;

/// Hersteller-Kennung von ISDT.
pub const ISDT_VID: u16 = 0x28E9;
/// Produkt-Kennung des C4 (und des C4 EVO).
pub const ISDT_PID: u16 = 0x028A;

/// Wie lange auf einen einzelnen Rahmen gewartet wird.
#[cfg(not(target_arch = "wasm32"))]
const READ_TIMEOUT: Duration = Duration::from_millis(250);
/// Wie lange insgesamt auf ein vollstaendiges Paket gewartet wird.
#[cfg(not(target_arch = "wasm32"))]
const PACKET_TIMEOUT: Duration = Duration::from_millis(600);

/// Ein gefundenes Geraet.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundDevice {
    pub path: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub manufacturer: String,
    pub product: String,
    pub serial: String,
}

#[cfg(not(target_arch = "wasm32"))]
impl FoundDevice {
    fn from_hid(d: &hidapi::DeviceInfo) -> Self {
        Self {
            path: d.path().to_string_lossy().into_owned(),
            vendor_id: d.vendor_id(),
            product_id: d.product_id(),
            manufacturer: d.manufacturer_string().unwrap_or_default().to_string(),
            product: d.product_string().unwrap_or_default().to_string(),
            serial: d.serial_number().unwrap_or_default().to_string(),
        }
    }

    /// Kurzbezeichnung fuer Protokoll und Anzeige.
    pub fn label(&self) -> String {
        let mut s = if self.product.is_empty() {
            format!("{:04x}:{:04x}", self.vendor_id, self.product_id)
        } else {
            self.product.clone()
        };
        if !self.serial.is_empty() {
            s.push_str(&format!(" ({})", self.serial));
        }
        s
    }
}

/// Listet angeschlossene ISDT-Geraete auf.
#[cfg(not(target_arch = "wasm32"))]
pub fn find_devices() -> Result<Vec<FoundDevice>> {
    let api = HidApi::new().context(tr("HID-Schnittstelle liess sich nicht oeffnen", "Could not open the HID interface"))?;
    let mut out: Vec<FoundDevice> = api
        .device_list()
        .filter(|d| d.vendor_id() == ISDT_VID)
        .map(FoundDevice::from_hid)
        .collect();
    // Mehrere HID-Schnittstellen desselben Geraets koennen auftauchen.
    out.dedup_by(|a, b| a.serial == b.serial && !a.serial.is_empty());
    Ok(out)
}

/// Welche Zellen ein Schacht baulich aufnimmt.
///
/// Das steht in keinem Messwert: das Geraet meldet fuer einen leeren
/// Schacht einfach "automatisch AAA", auch dort, wo gar keine AAA
/// hineinpasst. Die Zuordnung kommt deshalb aus dem Modell.
///
/// Beim C4 EVO sind die Schaechte 1 bis 4 fuer AA und AAA gedacht, die
/// Schaechte 5 und 6 nur fuer grosse Rundzellen von 16650 bis 26700.
/// Fuer andere Modelle ist hier nichts hinterlegt, und die Funktion
/// sagt das auch, statt zu raten.
pub fn slot_accepts(model: &str, slot: u8) -> Option<&'static str> {
    match model.to_ascii_uppercase().as_str() {
        "C4EVO" => match slot {
            0..=3 => Some("AA / AAA"),
            4..=5 => Some("16650 – 26700"),
            _ => None,
        },
        _ => None,
    }
}

/// Uebliche Schachtzahl je Modell, als Rueckfallwert.
/// Die Schachtzahl, wenn das Modell bekannt ist.
///
/// Getrennt von `channels_for_model`, weil der Unterschied zwischen
/// "bekannt: sechs" und "unbekannt, nehmen wir sechs an" fuer die
/// Erkennung entscheidend ist.
pub fn bekannte_schachtzahl(model: &str) -> Option<u8> {
    match model.to_ascii_uppercase().as_str() {
        "C4EVO" => Some(6),
        "C4" | "A4" | "N4" => Some(4),
        "N8" | "Q8" => Some(8),
        "N24" => Some(24),
        _ => None,
    }
}

pub fn channels_for_model(model: &str) -> u8 {
    bekannte_schachtzahl(model).unwrap_or(6)
}

/// Eine offene Verbindung zum Ladegeraet.
#[cfg(not(target_arch = "wasm32"))]
pub struct Charger {
    device: HidDevice,
    /// Kurzbezeichnung des geoeffneten Geraets, fuer das Protokoll.
    pub label: String,
    /// Seriennummer aus der USB-Beschreibung.
    ///
    /// Der Abfragebefehl 0xC8 bleibt am C4 EVO unbeantwortet, die
    /// USB-Beschreibung traegt die Nummer aber trotzdem.
    pub usb_serial: String,
    /// Dauer der letzten Abfrage, fuer die Anzeige.
    pub last_roundtrip: Duration,
}

#[cfg(not(target_arch = "wasm32"))]
impl Charger {
    /// Oeffnet das erste gefundene ISDT-Geraet.
    pub fn open_first() -> Result<Self> {
        let api = HidApi::new().context(tr("HID-Schnittstelle liess sich nicht oeffnen", "Could not open the HID interface"))?;
        let found = api
            .device_list()
            .find(|d| d.vendor_id() == ISDT_VID && d.product_id() == ISDT_PID)
            .map(FoundDevice::from_hid);
        let label = found
            .as_ref()
            .map(FoundDevice::label)
            .unwrap_or_else(|| format!("{ISDT_VID:04x}:{ISDT_PID:04x}"));
        let usb_serial = found.map(|d| d.serial).unwrap_or_default();
        let device = api.open(ISDT_VID, ISDT_PID).map_err(|e| {
            anyhow!(
                tf!("Ladegeraet nicht erreichbar (VID {:04x}, PID {:04x}): {e}.\n\
                 Steckt es per datenfaehigem USB-Kabel am Rechner, und greift \
                 kein anderes Programm darauf zu?", "Charger not reachable (VID {:04x}, PID {:04x}): {e}.\nIs it connected with a USB cable that carries data, and is no other program using it?",
                ISDT_VID,
                ISDT_PID))
        })?;
        Ok(Self {
            device,
            label,
            usb_serial,
            last_roundtrip: Duration::ZERO,
        })
    }

    /// Schickt eine Nutzlast und wartet auf die Antwort.
    fn exchange(&mut self, payload: &[u8]) -> Result<Vec<u8>> {
        let started = Instant::now();

        for frame in protocol::build_frames(payload) {
            self.device
                .write(&frame)
                .context(tr("Senden an das Ladegeraet schlug fehl", "Sending to the charger failed"))?;
        }

        let mut asm = PacketAssembler::new();
        let mut buf = [0u8; FRAME_SIZE];
        let deadline = Instant::now() + PACKET_TIMEOUT;

        loop {
            if Instant::now() >= deadline {
                return Err(anyhow!(
                    tf!("Das Ladegeraet hat innerhalb von {} ms nicht vollstaendig geantwortet.", "The charger did not answer completely within {} ms.",
                    PACKET_TIMEOUT.as_millis())));
            }

            let n = self
                .device
                .read_timeout(&mut buf, READ_TIMEOUT.as_millis() as i32)
                .context(tr("Lesen vom Ladegeraet schlug fehl", "Reading from the charger failed"))?;
            if n == 0 {
                continue; // Zeitueberschreitung eines einzelnen Rahmens
            }

            match asm.push(&buf[..n]) {
                Ok(Some(data)) => {
                    self.last_roundtrip = started.elapsed();
                    return Ok(data);
                }
                Ok(None) => continue, // weiterer Rahmen noetig
                Err(e) => {
                    asm.reset();
                    return Err(anyhow!(tf!("Protokollfehler: {e}", "Protocol error: {e}")));
                }
            }
        }
    }

    /// Prueft die Verbindung, ohne etwas am Geraet zu aendern.
    pub fn link_test(&mut self) -> Result<bool> {
        let r = self.exchange(&protocol::cmd_link_test())?;
        Ok(r.first() == Some(&0x01))
    }

    /// Liest Modell, Name und die drei Versionsnummern.
    pub fn device_info(&mut self) -> Result<DeviceInfo> {
        let r = self.exchange(&protocol::cmd_version())?;
        parse_device_info(&r)
            .ok_or_else(|| anyhow!(tf!("Versionsantwort unverstaendlich ({} Byte)", "Version reply not understood ({} bytes)", r.len())))
    }

    /// Liest die Messwerte eines Schachts, zaehlend ab 0.
    ///
    /// `Ok(None)` heisst: diesen Schacht gibt es nicht.
    pub fn metrics(&mut self, channel: u8) -> Result<Option<Metrics>> {
        let r = self.exchange(&protocol::cmd_metrics(channel))?;
        if r.len() == 1 {
            return Ok(None);
        }
        Ok(parse_metrics(&r))
    }

    /// Liest die eindeutige Kennung des Mikrocontrollers.
    ///
    /// `Ok(None)`, wenn das Geraet den Befehl nicht beantwortet -- der
    /// C4 EVO (FW 2.0.0.3) tut das nicht.
    pub fn serial_number(&mut self) -> Result<Option<String>> {
        match self.exchange(&protocol::cmd_serial()) {
            Ok(r) if r.len() >= 2 => {
                Ok(Some(r[1..].iter().map(|b| format!("{b:02X}")).collect()))
            }
            Ok(_) => Ok(None),
            // Keine Antwort heisst hier: Befehl nicht unterstuetzt.
            Err(_) => Ok(None),
        }
    }

    /// Liest den Sensorblock als Rohbytes.
    ///
    /// Die Bedeutung der Werte ist groesstenteils unbekannt. `Ok(None)`,
    /// wenn das Geraet nicht antwortet -- so verhaelt sich der C4 EVO.
    pub fn sensors(&mut self) -> Result<Option<Vec<u8>>> {
        match self.exchange(&protocol::cmd_sensors()) {
            Ok(r) if !r.is_empty() => Ok(Some(r)),
            _ => Ok(None),
        }
    }

    /// Wie viele Schaechte das Geraet hat.
    ///
    /// Durch Abfragen zu ermitteln ist nicht moeglich: der C4 EVO
    /// antwortet auch fuer Schaechte, die es nicht gibt, dann aber mit
    /// Unsinn (Innentemperatur 0, unplausible Zaehler). Deshalb zaehlt
    /// diese Funktion, wie viele aufeinanderfolgende Schaechte plausibel
    /// aussehen, und faellt sonst auf den Wert aus dem Modellnamen zurueck.
    pub fn detect_channel_count(&mut self, model: &str, max: u8) -> u8 {
        // Steht das Modell in der Tabelle, gilt die Tabelle. Sie haengt
        // nicht davon ab, ob das Geraet in genau diesem Augenblick
        // antwortet.
        //
        // Die Abtastung unten bricht beim ersten Schacht ab, der nicht
        // plausibel antwortet -- und direkt nach dem Wiederverbinden
        // ist das keine Seltenheit: USB neu aufgezaehlt, erste Antwort
        // noch wirr. Dann galten ploetzlich zwei Schaechte statt sechs,
        // die hinteren vier wurden nie wieder abgefragt, ihre Kurven
        // brachen ab, sie wurden nie "fertig" und bekamen kein
        // Ergebnis -- waehrend die Oberflaeche weiter "verbunden"
        // meldete. Genau so hoert eine Aufzeichnung unbemerkt auf zu
        // zaehlen. Abgetastet wird darum nur noch, was die Tabelle
        // nicht kennt.
        if let Some(n) = bekannte_schachtzahl(model) {
            return n;
        }

        let mut count = 0u8;
        for ch in 0..max {
            match self.metrics(ch) {
                Ok(Some(m)) if m.looks_real() => count = ch + 1,
                _ => break,
            }
        }
        if count > 0 {
            return count;
        }
        channels_for_model(model)
    }

    /// Benennt das Geraet um. **Das Geraet startet sofort neu.**
    ///
    /// Hoechstens 8 Byte. Nach dem Neustart muss die Verbindung neu
    /// aufgebaut werden -- eine Antwort kommt nicht mehr.
    pub fn rename(&mut self, name: &str) -> Result<()> {
        for frame in protocol::build_frames(&protocol::cmd_rename(name)) {
            self.device
                .write(&frame)
                .context(tr("Umbenennen schlug fehl", "Renaming failed"))?;
        }
        Ok(())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn schachtzahl_je_modell() {
        assert_eq!(channels_for_model("C4EVO"), 6);
        assert_eq!(channels_for_model("c4evo"), 6);
        assert_eq!(channels_for_model("C4"), 4);
        assert_eq!(channels_for_model("N8"), 8);
        // Unbekanntes Modell: der haeufigste Fall als Rueckfall.
        assert_eq!(channels_for_model("XYZ"), 6);
    }

    #[test]
    fn schacht_bauform_beim_c4_evo() {
        assert_eq!(slot_accepts("C4EVO", 0), Some("AA / AAA"));
        assert_eq!(slot_accepts("C4EVO", 3), Some("AA / AAA"));
        // Die beiden hinteren Schaechte nehmen keine AAA auf.
        assert_eq!(slot_accepts("C4EVO", 4), Some("16650 – 26700"));
        assert_eq!(slot_accepts("C4EVO", 5), Some("16650 – 26700"));
        assert_eq!(slot_accepts("C4EVO", 6), None);
    }

    #[test]
    fn fuer_unbekannte_modelle_wird_nicht_geraten() {
        assert_eq!(slot_accepts("C4", 0), None);
        assert_eq!(slot_accepts("", 0), None);
    }

    #[test]
    fn geraetebezeichnung_faellt_auf_die_kennungen_zurueck() {
        let d = FoundDevice {
            path: String::new(),
            vendor_id: 0x28E9,
            product_id: 0x028A,
            manufacturer: String::new(),
            product: String::new(),
            serial: String::new(),
        };
        assert_eq!(d.label(), "28e9:028a");

        let d = FoundDevice {
            product: "SMART Device".into(),
            serial: "00000000011C".into(),
            ..d
        };
        assert_eq!(d.label(), "SMART Device (00000000011C)");
    }
}
