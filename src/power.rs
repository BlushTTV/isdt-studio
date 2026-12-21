//! Den Rechner waehrend einer Aufzeichnung wach halten.
//!
//! Eine Entladung laeuft bis zu acht Stunden. Dabei sitzt niemand am
//! Rechner, es kommt keine Eingabe, und Windows legt ihn nach den
//! eingestellten Minuten schlafen. Der Messthread hoert damit auf zu
//! zaehlen -- und das faellt erst am naechsten Morgen auf, wenn die
//! Kurve mitten in der Nacht abbricht. Auf einem Rechner, der als
//! Messplatz dient, ist das der Normalfall und nicht die Ausnahme.
//!
//! Angefordert wird nur, dass das *System* wach bleibt, nicht der
//! Bildschirm. Der darf ausgehen: ein Schirm, der die ganze Nacht
//! brennt, war nicht gewollt, und der Messthread braucht ihn nicht.
//! Dass die Anzeige dabei einfriert, waehrend weitergezaehlt wird,
//! ist kein Fehler -- gezaehlt wird im eigenen Thread, die Anzeige
//! holt beim naechsten Bild auf.

/// Fordert an, dass der Rechner nicht einschlaeft, oder gibt die
/// Anforderung wieder frei.
///
/// Rueckgabe: ob es geklappt hat. Wo das System nichts dergleichen
/// kennt, ist die Rueckgabe `false` -- der Aufrufer soll das sagen
/// koennen, statt Sicherheit vorzutaeuschen.
#[cfg(target_os = "windows")]
pub fn wach_halten(an: bool) -> bool {
    const ES_CONTINUOUS: u32 = 0x8000_0000;
    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;

    // SetThreadExecutionState fuehrt Windows **je Thread**: die
    // Anforderung gilt nur, solange der rufende Thread lebt, und muss
    // von demselben Thread wieder freigegeben werden. Darum ruft das
    // hier ausschliesslich der Messthread, der so lange lebt wie das
    // Programm.
    unsafe extern "system" {
        fn SetThreadExecutionState(es_flags: u32) -> u32;
    }

    let flags = if an {
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    // Null heisst: nicht uebernommen.
    unsafe { SetThreadExecutionState(flags) != 0 }
}

/// Auf macOS und Linux gibt es dafuer keinen Aufruf, der ohne weitere
/// Abhaengigkeiten auskommt.
///
/// macOS kennt IOPMAssertionCreateWithName im IOKit, Linux den Dienst
/// org.freedesktop.login1.Manager.Inhibit ueber D-Bus -- beides zieht
/// eine Bibliothek nach, die diese Software sonst nirgends braucht.
/// Hier wird darum nichts versprochen: die Anleitung sagt stattdessen,
/// wie man den Ruhezustand von Hand abschaltet.
#[cfg(not(target_os = "windows"))]
pub fn wach_halten(_an: bool) -> bool {
    false
}
