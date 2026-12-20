//! Das USB-HID-Protokoll der ISDT-Ladegeraete.
//!
//! Rahmenaufbau, Pruefsummen und das Maskieren von Synchronisationsbytes.
//! Nachgebaut nach der Dokumentation von `isdttool` (maxried) und
//! gegengeprueft an echten Mitschnitten eines C4 EVO mit FW 2.0.0.3.
//!
//! Aufbau eines gesendeten Rahmens:
//!
//! ```text
//! 01 | len | AA | 12 | n | <n Nutzbytes> | pruefsumme | 00-Fuellung auf 64 Byte
//!  |    |     |    |    |
//!  |    |     |    |    +-- Laenge der Nutzdaten
//!  |    |     |    +------- Richtung: 12 = Rechner an Ladegeraet
//!  |    |     +------------ Synchronisation
//!  |    +---------------- Laenge des aufbereiteten Rumpfs
//!  +--------------------- 01 = Anfrage, 02 = Antwort
//! ```
//!
//! Die Pruefsumme ist die Summe aller Bytes ab dem Richtungsbyte, maskiert
//! auf 8 Bit. Jedes `0xAA` in den Nutzdaten wird verdoppelt, damit es nicht
//! mit dem Synchronisationsbyte verwechselt wird.

/// Richtung Rechner an Ladegeraet.
pub const DIR_TO_CHARGER: u8 = 0x12;
/// Richtung Ladegeraet an Rechner.
pub const DIR_TO_HOST: u8 = 0x21;
/// Synchronisationsbyte.
pub const SYNC: u8 = 0xAA;
/// Groesse eines HID-Rahmens.
pub const FRAME_SIZE: usize = 64;
/// Nutzlast je Rahmen, ohne die zwei Kopfbytes.
const CHUNK: usize = 62;

/// Fehler beim Zerlegen einer Antwort.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    /// Der Rahmen war zu kurz, um etwas daraus zu lesen.
    FrameTooShort(usize),
    /// Dem ersten Rahmen fehlte das Synchronisationsbyte.
    MissingSync(u8),
    /// Die Richtung war weder Anfrage noch Antwort.
    BadDirection(u8),
    /// Pruefsumme stimmt nicht: (berechnet, im Paket).
    ChecksumMismatch(u8, u8),
}

impl std::fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FrameTooShort(n) => write!(f, "Rahmen zu kurz: {n} Byte"),
            Self::MissingSync(b) => {
                write!(f, "Synchronisationsbyte fehlt, stattdessen 0x{b:02X}")
            }
            Self::BadDirection(b) => write!(f, "unbekannte Richtung 0x{b:02X}"),
            Self::ChecksumMismatch(calc, pkt) => write!(
                f,
                "Pruefsumme falsch: berechnet 0x{calc:02X}, im Paket 0x{pkt:02X}"
            ),
        }
    }
}

impl std::error::Error for ProtocolError {}

/// Verdoppelt jedes Synchronisationsbyte in den Nutzdaten.
fn escape_sync(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 4);
    for &b in data {
        if b == SYNC {
            out.push(SYNC);
        }
        out.push(b);
    }
    out
}

/// Macht das Verdoppeln rueckgaengig.
///
/// Ein einzelnes, nicht verdoppeltes `0xAA` mitten im Paket wird verworfen --
/// so haelt es auch `isdttool`. Es sollte dort ohnehin nicht vorkommen.
fn unescape_sync(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut sync_seen = false;
    for &b in data {
        if b == SYNC {
            if sync_seen {
                out.push(SYNC);
            }
            sync_seen = !sync_seen;
        } else {
            sync_seen = false;
            out.push(b);
        }
    }
    out
}

/// 8-Bit-Summe ueber alle Bytes.
fn checksum(data: &[u8]) -> u8 {
    data.iter().fold(0u8, |acc, &b| acc.wrapping_add(b))
}

/// Baut die HID-Rahmen fuer eine Nutzlast.
///
/// Fast alle Befehle passen in einen Rahmen; laengere werden aufgeteilt.
/// Jeder Rahmen ist auf [`FRAME_SIZE`] mit Nullen aufgefuellt.
pub fn build_frames(payload: &[u8]) -> Vec<[u8; FRAME_SIZE]> {
    let mut body = Vec::with_capacity(payload.len() + 3);
    body.push(DIR_TO_CHARGER);
    body.push((payload.len() & 0xFF) as u8);
    body.extend_from_slice(payload);
    let sum = checksum(&body);
    body.push(sum);

    let mut escaped = escape_sync(&body);
    escaped.insert(0, SYNC);

    escaped
        .chunks(CHUNK)
        .map(|part| {
            let mut frame = [0u8; FRAME_SIZE];
            frame[0] = 0x01;
            frame[1] = part.len() as u8;
            frame[2..2 + part.len()].copy_from_slice(part);
            frame
        })
        .collect()
}

/// Sammelt eingehende Rahmen, bis ein vollstaendiges Paket beisammen ist.
#[derive(Default)]
pub struct PacketAssembler {
    expected: Option<usize>,
    data: Vec<u8>,
    /// Protokollauffaelligkeiten, die das Paket nicht unbrauchbar machen.
    pub warnings: Vec<String>,
}

impl PacketAssembler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Nimmt einen Rahmen entgegen.
    ///
    /// Gibt `Ok(Some(nutzdaten))` zurueck, sobald das Paket vollstaendig ist,
    /// sonst `Ok(None)`.
    pub fn push(&mut self, frame: &[u8]) -> Result<Option<Vec<u8>>, ProtocolError> {
        if frame.len() < 3 {
            return Err(ProtocolError::FrameTooShort(frame.len()));
        }

        if frame[0] != 0x01 && frame[0] != 0x02 {
            self.warnings
                .push(format!("weder Anfrage noch Antwort: 0x{:02X}", frame[0]));
        }

        // Das Geraet ist sich uneins, ob die Laenge den Rahmenkopf
        // einschliesst. Zwei Byte Zugabe deckt beide Lesarten ab; die
        // Begrenzung auf die tatsaechliche Rahmenlaenge verhindert, dass
        // ueber das Ende hinaus gelesen wird.
        let frame_len = ((frame[1] as usize) + 2).min(frame.len());
        if frame_len <= 2 {
            return Err(ProtocolError::FrameTooShort(frame_len));
        }
        let body = &frame[2..frame_len];

        if self.expected.is_none() {
            if body.is_empty() {
                return Err(ProtocolError::FrameTooShort(0));
            }
            if body[0] != SYNC {
                return Err(ProtocolError::MissingSync(body[0]));
            }
            if body.len() < 3 {
                return Err(ProtocolError::FrameTooShort(body.len()));
            }
            if body[1] != DIR_TO_CHARGER && body[1] != DIR_TO_HOST {
                return Err(ProtocolError::BadDirection(body[1]));
            }
            self.expected = Some(body[2] as usize);
            self.data = unescape_sync(&body[1..]);
        } else {
            self.data.extend_from_slice(&unescape_sync(body));
        }

        let expected = self.expected.unwrap_or(0);
        // Richtungsbyte + Laengenbyte + Nutzdaten + Pruefsumme
        if self.data.len() < expected + 3 {
            return Ok(None);
        }

        let pkt_sum = self.data[expected + 2];
        let body_bytes = &self.data[..expected + 2];
        let calc = checksum(body_bytes);
        if calc != pkt_sum {
            return Err(ProtocolError::ChecksumMismatch(calc, pkt_sum));
        }

        // Die ersten zwei Bytes sind Richtung und Laenge, keine Nutzdaten.
        let payload = self.data[2..expected + 2].to_vec();
        self.reset();
        Ok(Some(payload))
    }

    pub fn reset(&mut self) {
        self.expected = None;
        self.data.clear();
    }
}

// -- Befehle ----------------------------------------------------------

/// Nutzlast fuer den Verbindungstest (tut sonst nichts).
pub fn cmd_link_test() -> Vec<u8> {
    vec![0x00]
}

/// Nutzlast fuer die Messwerte eines Schachts, zaehlend ab 0.
pub fn cmd_metrics(channel: u8) -> Vec<u8> {
    vec![0xDE, channel]
}

/// Nutzlast fuer die Versionsabfrage.
pub fn cmd_version() -> Vec<u8> {
    vec![0xE0]
}

/// Nutzlast fuer die Seriennummer des Mikrocontrollers.
pub fn cmd_serial() -> Vec<u8> {
    vec![0xC8]
}

/// Nutzlast fuer die Sensorwerte.
pub fn cmd_sensors() -> Vec<u8> {
    vec![0xF8]
}

/// Nutzlast zum Umbenennen des Geraets.
///
/// Das Geraet startet daraufhin sofort neu. Hoechstens 8 Byte UTF-8.
pub fn cmd_rename(name: &str) -> Vec<u8> {
    let mut cmd = vec![0xC0];
    // Acht Byte, aber nie mitten in einem Zeichen: "Zellen ü" sind
    // acht Zeichen und neun Byte, und ein halbes ü ergibt am Geraet
    // Unsinn. Lieber ein Zeichen weniger als ein kaputtes.
    let mut take = name.len().min(8);
    while take > 0 && !name.is_char_boundary(take) {
        take -= 1;
    }
    cmd.extend_from_slice(&name.as_bytes()[..take]);
    cmd.resize(9, 0x00);
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Echter Mitschnitt: Abfrage der Messwerte von Schacht 0.
    const REAL_REQUEST_CH0: &str = "0106aa1202de00f20000000000000000";
    /// Die echte Antwort darauf, vollstaendige 64 Byte.
    const REAL_RESPONSE_CH0: &str = concat!(
        "0220aa211adf000204001c1c00f9040000750100005200300000000e0100005c",
        "31000000f0000000000000000000000000000000000000000000000000000000",
    );

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn baut_den_echten_rahmen_fuer_schacht_0() {
        let frames = build_frames(&cmd_metrics(0));
        assert_eq!(frames.len(), 1);
        let expected = hex(REAL_REQUEST_CH0);
        assert_eq!(
            &frames[0][..expected.len()],
            &expected[..],
            "Rahmen weicht vom echten Mitschnitt ab"
        );
        // Der Rest muss Nullfuellung sein.
        assert!(frames[0][expected.len()..].iter().all(|&b| b == 0));
    }

    #[test]
    fn pruefsumme_entspricht_dem_mitschnitt() {
        // 0x12 + 0x02 + 0xDE + 0x00 = 0xF2
        assert_eq!(checksum(&[0x12, 0x02, 0xDE, 0x00]), 0xF2);
    }

    #[test]
    fn zerlegt_die_echte_antwort() {
        let mut asm = PacketAssembler::new();
        let frame = hex(REAL_RESPONSE_CH0);
        let payload = asm.push(&frame).expect("Zerlegen schlug fehl").expect("unvollstaendig");
        assert_eq!(payload.len(), 0x1A, "Nutzdaten muessen 26 Byte lang sein");
        assert_eq!(payload[0], 0xDF, "Antwort auf 0xDE muss 0xDF sein");
        assert_eq!(payload[1], 0, "Schachtnummer");
        // Spannung 1273 mV an den Bytes 8 und 9, little endian.
        assert_eq!(i16::from_le_bytes([payload[8], payload[9]]), 1273);
    }

    #[test]
    fn maskieren_ist_umkehrbar() {
        for case in [
            vec![0x00, 0xAA, 0x01],
            vec![0xAA, 0xAA, 0xAA],
            vec![],
            vec![0xDE, 0xAD, 0xBE, 0xEF],
        ] {
            assert_eq!(unescape_sync(&escape_sync(&case)), case, "Fall {case:02X?}");
        }
    }

    #[test]
    fn erkennt_falsche_pruefsumme() {
        let mut frame = hex(REAL_RESPONSE_CH0);
        // Das Pruefsummenbyte sitzt direkt hinter den Nutzdaten:
        // 2 Rahmenkopf + 1 Sync + 2 Richtung/Laenge + 26 Nutzdaten.
        frame[2 + 1 + 2 + 0x1A] ^= 0xFF;
        let mut asm = PacketAssembler::new();
        match asm.push(&frame) {
            Err(ProtocolError::ChecksumMismatch(..)) => {}
            other => panic!("erwartete Pruefsummenfehler, bekam {other:?}"),
        }
    }

    #[test]
    fn erkennt_fehlende_synchronisation() {
        let mut frame = hex(REAL_RESPONSE_CH0);
        frame[2] = 0x00;
        let mut asm = PacketAssembler::new();
        assert!(matches!(
            asm.push(&frame),
            Err(ProtocolError::MissingSync(0x00))
        ));
    }

    #[test]
    fn umbenennen_ist_immer_neun_byte() {
        assert_eq!(cmd_rename("AB").len(), 9);
        assert_eq!(cmd_rename("VIELZULANGERNAME").len(), 9);
        assert_eq!(cmd_rename("").len(), 9);
    }
}

#[cfg(test)]
mod umbenennen_tests {
    use super::*;

    #[test]
    fn der_name_wird_nie_mitten_im_zeichen_abgeschnitten() {
        // Acht Zeichen, neun Byte: frueher ging das letzte Byte des
        // "ü" allein ans Geraet.
        let cmd = cmd_rename("Zellen ü");
        assert_eq!(cmd[0], 0xC0);
        let nutz: Vec<u8> = cmd[1..].iter().copied().take_while(|&b| b != 0).collect();
        assert!(
            std::str::from_utf8(&nutz).is_ok(),
            "kein gueltiges UTF-8: {nutz:02x?}"
        );
        assert_eq!(std::str::from_utf8(&nutz).unwrap(), "Zellen ");
    }

    #[test]
    fn ein_kurzer_name_bleibt_unveraendert() {
        let cmd = cmd_rename("C4EVO");
        let nutz: Vec<u8> = cmd[1..].iter().copied().take_while(|&b| b != 0).collect();
        assert_eq!(std::str::from_utf8(&nutz).unwrap(), "C4EVO");
        assert_eq!(cmd.len(), 9, "immer neun Byte lang");
    }

    #[test]
    fn umlaute_gehen_als_utf8_hin_und_zurueck() {
        // Der Weg hin (cmd_rename) und zurueck (parse_device_info)
        // muessen denselben Zeichensatz benutzen, sonst steht nach
        // einmal Umbenennen dauerhaft Unsinn auf dem Geraet.
        let cmd = cmd_rename("Grüße");
        let nutz: Vec<u8> = cmd[1..].iter().copied().take_while(|&b| b != 0).collect();
        assert_eq!(String::from_utf8_lossy(&nutz), "Grüße");
    }
}
