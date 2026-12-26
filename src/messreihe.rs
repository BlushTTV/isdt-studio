//! Die Messreihe eines Durchgangs: ein Punkt je zehn Sekunden.
//!
//! `messwerte.csv` haelt jeden einzelnen Messpunkt aller Schaechte in
//! einer Datei fest -- nach sieben Stunden sind das 16 MB und zum
//! Nebeneinanderlegen zweier Zellen unhandlich. Sie entsteht ausserdem
//! nur, wenn eine Aufzeichnung laeuft. Die Messreihe haengt dagegen am
//! Ergebnis selbst und kommt ueberall mit, wo das Ergebnis hingeht:
//! in den Laufordner und in den Export von Hand.

#[cfg(not(target_arch = "wasm32"))]
use crate::lang::tr;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use crate::export::{SlotResult, schreibe_atomar};

/// Abstand der Punkte in Sekunden.
pub const ABSTAND_S: f64 = 10.0;

pub const SPALTEN: &[&str] = &[
    "t_s",
    "spannung_v",
    "strom_a",
    "leistung_mw",
    "mah",
    "mwh",
    "temperatur_c",
    // Die eigenen Zaehler des Geraets, zum Vergleich. Sie liegen beim
    // C4 EVO rund neun Prozent unter der Rechnung aus Strom und Zeit.
    "dev_kapazitaet_mah",
    "dev_energie_mwh",
    "widerstand_mohm",
    "innentemperatur_c",
];

const VORSATZ: &str = "messreihe_";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Messpunkt {
    /// Gezaehlte Sekunden seit Beginn des Durchgangs.
    pub t_s: f64,
    pub u_v: f64,
    /// Strombetrag; die Richtung steht in `ergebnisse.csv`.
    pub i_a: f64,
    pub mah: f64,
    pub mwh: f64,
    pub temp_c: f64,
    /// Zaehlerstaende des Geraets, unveraendert.
    pub dev_mah: f64,
    pub dev_mwh: f64,
    pub ri_mohm: f64,
    pub innen_c: f64,
}

/// Duennt waehrend der Messung auf einen Punkt je zehn Sekunden aus.
///
/// Genommen wird der jeweils erste echte Messpunkt nach vollen zehn
/// Sekunden, nichts wird gemittelt oder erfunden. Der letzte Punkt ist
/// immer dabei: sonst endete die Reihe bis zu zehn Sekunden vor dem
/// Ergebnis, und die mAh passten nicht zusammen.
#[derive(Debug, Clone, Default)]
pub struct Sammler {
    punkte: Vec<Messpunkt>,
    letzter: Option<Messpunkt>,
}

impl Sammler {
    pub fn nimm(&mut self, p: Messpunkt) {
        let faellig = match self.punkte.last() {
            None => true,
            Some(v) => (p.t_s / ABSTAND_S).floor() > (v.t_s / ABSTAND_S).floor(),
        };
        if faellig {
            self.punkte.push(p);
        }
        self.letzter = Some(p);
    }

    pub fn fertig(&self) -> Vec<Messpunkt> {
        let mut out = self.punkte.clone();
        if let Some(l) = self.letzter {
            if out.last() != Some(&l) {
                out.push(l);
            }
        }
        out
    }
}

/// Der Teil des Dateinamens, der den Durchgang eindeutig macht.
///
/// Mit Uhrzeit, nicht nur mit Datum: zwei GG-Zellen am selben Tag im
/// selben Schacht hiessen sonst gleich, und die zweite ueberschriebe
/// die erste.
fn endung(r: &SlotResult) -> Option<String> {
    let stempel: String = r.begonnen.chars().take(19).collect();
    let passt = stempel.len() == 19
        && stempel
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '-' | ':' | 'T'));
    passt.then(|| {
        format!(
            "_Schacht{}_{}.csv",
            r.slot + 1,
            stempel.replace('T', "_").replace(':', "-")
        )
    })
}

/// Dateiname aus Kuerzel, Schacht und Beginn. `None` bei Ergebnissen
/// aus aelteren Fassungen, von denen der Beginn nicht bekannt ist.
pub fn dateiname(r: &SlotResult) -> Option<String> {
    let endung = endung(r)?;
    // Das Kuerzel ist freier Text. Ein Schraegstrich darin wuerde sonst
    // zu einem Unterordner, ein Doppelpunkt unter Windows zu einem
    // versteckten Datenstrom.
    let sauber: String = r
        .label
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let sauber = sauber.trim().trim_matches('.');
    let kuerzel = if sauber.is_empty() { "ohne-Kuerzel" } else { sauber };
    Some(format!("{VORSATZ}{kuerzel}{endung}"))
}

/// Schreibt die Messreihe eines Ergebnisses. Gibt den Dateinamen
/// zurueck, wenn danach eine da ist.
///
/// Liegt sie schon unter einem anderen Kuerzel da, wird sie umbenannt:
/// sonst bliebe beim Nachtragen eines Kuerzels die alte Datei liegen.
pub fn schreiben(dir: &Path, r: &SlotResult, comma: bool) -> Result<Option<String>> {
    let (Some(name), Some(ende)) = (dateiname(r), endung(r)) else {
        return Ok(None);
    };
    let ziel = dir.join(&name);
    if !ziel.exists() {
        let alt = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .find(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                n.starts_with(VORSATZ) && n.ends_with(&ende)
            });
        if let Some(alt) = alt {
            fs::rename(alt.path(), &ziel)
                .with_context(|| tf!("{name} liess sich nicht umbenennen", "Could not rename {name}"))?;
        }
    }
    if !r.reihe.is_empty() {
        schreibe_atomar(&ziel, als_csv(&r.reihe, comma).as_bytes())
            .with_context(|| tf!("{name} liess sich nicht schreiben", "Could not write {name}"))?;
    }
    Ok(ziel.exists().then_some(name))
}

fn als_csv(punkte: &[Messpunkt], comma: bool) -> String {
    let mut out = String::new();
    if comma {
        out.push_str(crate::export::BOM);
    }
    out.push_str(&SPALTEN.join(";"));
    out.push('\n');
    for p in punkte {
        let zeile = format!(
            "{:.1};{:.3};{:.3};{:.1};{:.3};{:.3};{:.0};{:.0};{:.0};{:.0};{:.0}",
            p.t_s,
            p.u_v,
            p.i_a,
            p.u_v * p.i_a * 1000.0,
            p.mah,
            p.mwh,
            p.temp_c,
            p.dev_mah,
            p.dev_mwh,
            p.ri_mohm,
            p.innen_c
        );
        // Lauter Zahlen, also darf jeder Punkt zum Komma werden.
        out.push_str(&if comma { zeile.replace('.', ",") } else { zeile });
        out.push('\n');
    }
    out
}

/// Ein Durchgang, wie er in `messwerte.csv` steht.
#[cfg(not(target_arch = "wasm32"))]
struct Durchgang {
    slot: u8,
    label: String,
    begonnen: String,
    mah: f64,
    t_s: f64,
    sammler: Sammler,
}

#[cfg(not(target_arch = "wasm32"))]
fn durchgaenge_lesen(pfad: &Path) -> Result<Vec<Durchgang>> {
    use crate::export::{csv_zerlegen, ohne_bom, zahl};

    let text = fs::read_to_string(pfad).context(tr("messwerte.csv liess sich nicht lesen", "Could not read messwerte.csv"))?;
    let mut zeilen = ohne_bom(&text).lines();
    let kopf = csv_zerlegen(zeilen.next().unwrap_or_default());
    let idx = |n: &str| {
        kopf.iter()
            .position(|c| c == n)
            .with_context(|| tf!("In messwerte.csv fehlt die Spalte {n}", "Column {n} is missing in messwerte.csv"))
    };
    let (i_zeit, i_t, i_slot, i_label) =
        (idx("zeit_iso")?, idx("t_s")?, idx("schacht")?, idx("kuerzel")?);
    let (i_dev_mah, i_dev_mwh) = (idx("dev_kapazitaet_mah")?, idx("dev_energie_mwh")?);
    let (i_ri, i_innen) = (idx("widerstand_mohm")?, idx("innentemperatur_c")?);
    let (i_u, i_i, i_mah, i_mwh, i_temp) = (
        idx("spannung_v")?,
        idx("strom_a")?,
        idx("mah")?,
        idx("mwh")?,
        idx("temperatur_c")?,
    );

    let mut out: Vec<Durchgang> = Vec::new();
    // Der jeweils laufende Durchgang je Schacht, als Stelle in `out`.
    let mut offen: std::collections::BTreeMap<u8, usize> = Default::default();
    for z in zeilen {
        let f = csv_zerlegen(z);
        // Nach einem Absturz kann die letzte Zeile abgeschnitten sein.
        if f.len() < kopf.len() {
            continue;
        }
        let (Ok(schacht), Some(t_s), Some(u_v), Some(i_a), Some(mah), Some(mwh), Some(temp_c)) = (
            f[i_slot].trim().parse::<u8>(),
            zahl(&f[i_t]),
            zahl(&f[i_u]),
            zahl(&f[i_i]),
            zahl(&f[i_mah]),
            zahl(&f[i_mwh]),
            zahl(&f[i_temp]),
        ) else {
            continue;
        };
        let (Some(dev_mah), Some(dev_mwh), Some(ri_mohm), Some(innen_c)) = (
            zahl(&f[i_dev_mah]),
            zahl(&f[i_dev_mwh]),
            zahl(&f[i_ri]),
            zahl(&f[i_innen]),
        ) else {
            continue;
        };
        if schacht == 0 || i_a.abs() < 0.02 {
            continue;
        }
        let slot = schacht - 1;
        let stelle = match offen.get(&slot) {
            // Springt die Zeit zurueck, hat ein neuer Durchgang begonnen.
            Some(&i) if t_s >= out[i].t_s => i,
            _ => {
                out.push(Durchgang {
                    slot,
                    label: f[i_label].clone(),
                    begonnen: f[i_zeit].clone(),
                    mah: 0.0,
                    t_s: 0.0,
                    sammler: Sammler::default(),
                });
                offen.insert(slot, out.len() - 1);
                out.len() - 1
            }
        };
        let d = &mut out[stelle];
        d.t_s = t_s;
        d.mah = mah;
        d.sammler.nimm(Messpunkt {
            t_s,
            u_v,
            i_a: i_a.abs(),
            mah,
            mwh,
            temp_c,
            dev_mah,
            dev_mwh,
            ri_mohm,
            innen_c,
        });
    }
    Ok(out)
}

/// Erzeugt die Messreihen eines schon gespeicherten Laufs aus seiner
/// `messwerte.csv`. Gibt zurueck, wie viele geschrieben wurden.
#[cfg(not(target_arch = "wasm32"))]
pub fn nachtragen(base: &Path, run_id: &str, comma: bool) -> Result<usize> {
    use std::sync::Arc;

    let dir = base.join(run_id);
    let mut lauf = durchgaenge_lesen(&dir.join("messwerte.csv"))?;

    if !dir.join("ergebnisse.json").exists() {
        // Abgebrochener Lauf: kein Ergebnis, aber die Messwerte sind
        // da. Einen Bericht zu erfinden waere falsch, die Reihe ist es
        // nicht. Unter 1 mAh ist es das Zucken beim Einlegen.
        let mut n = 0;
        for d in lauf.iter().filter(|d| d.mah >= 1.0) {
            let r = SlotResult {
                slot: d.slot,
                label: d.label.clone(),
                begonnen: d.begonnen.clone(),
                reihe: Arc::new(d.sammler.fertig()),
                ..Default::default()
            };
            n += usize::from(schreiben(&dir, &r, comma)?.is_some());
        }
        return Ok(n);
    }

    let mut bericht = crate::export::load_report(base, run_id)?;
    let mut n = 0;
    for r in bericht.results.iter_mut() {
        // Ueber die Ladung zugeordnet und nicht nur ueber die
        // Reihenfolge: verworfene Kleinstdurchgaenge stehen in den
        // Messwerten, aber nicht in den Ergebnissen.
        let Some(i) = lauf
            .iter()
            .position(|d| d.slot == r.slot && (d.mah - r.mah).abs() < 0.1)
        else {
            continue;
        };
        let d = lauf.remove(i);
        if r.begonnen.is_empty() {
            r.begonnen = d.begonnen;
        }
        r.reihe = Arc::new(d.sammler.fertig());
        n += 1;
    }
    if n > 0 {
        crate::export::write_report(&dir, &bericht, comma)?;
    }
    Ok(n)
}

#[cfg(target_arch = "wasm32")]
pub fn nachtragen(_base: &Path, _run_id: &str, _comma: bool) -> Result<usize> {
    anyhow::bail!(tf!("Die Demo im Browser kann keine Dateien schreiben.", "The browser demo cannot write files."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{RunReport, load_report, rename_run, write_report};
    use std::path::PathBuf;
    use std::sync::Arc;

    fn ordner(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("isdt-reihe-{name}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn punkt(t_s: f64) -> Messpunkt {
        Messpunkt {
            t_s,
            u_v: 1.25,
            i_a: 0.2,
            mah: t_s * 0.2 / 3.6,
            mwh: t_s * 0.25 / 3.6,
            temp_c: 24.0,
            dev_mah: (t_s * 0.05).floor(),
            dev_mwh: (t_s * 0.06).floor(),
            ri_mohm: 284.0,
            innen_c: 31.0,
        }
    }

    fn ergebnis(label: &str, slot: u8, begonnen: &str) -> SlotResult {
        let mut s = Sammler::default();
        for i in 0..=125 {
            s.nimm(punkt(f64::from(i) * 0.2 + 0.0));
        }
        SlotResult {
            slot,
            label: label.into(),
            begonnen: begonnen.into(),
            reihe: Arc::new(s.fertig()),
            ..Default::default()
        }
    }

    fn bericht(results: Vec<SlotResult>) -> RunReport {
        RunReport {
            run_id: "lauf".into(),
            note: String::new(),
            started: String::new(),
            device_model: String::new(),
            device_name: String::new(),
            app_version: String::new(),
            studio_version: String::new(),
            cutoff_v: 0.9,
            cutoffs: vec![0.9],
            results,
        }
    }

    fn reihen(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(VORSATZ))
            .collect();
        v.sort();
        v
    }

    #[test]
    fn ein_punkt_je_zehn_sekunden_und_der_letzte_immer() {
        let mut s = Sammler::default();
        for i in 0..=334 {
            s.nimm(punkt(f64::from(i) * 0.1));
        }
        let t: Vec<f64> = s.fertig().iter().map(|p| (p.t_s * 10.0).round() / 10.0).collect();
        assert_eq!(t, [0.0, 10.0, 20.0, 30.0, 33.4]);
        // Auch nach einer Messluecke kein Punkt doppelt.
        let mut s = Sammler::default();
        for t in [0.0, 45.0, 46.0, 50.0] {
            s.nimm(punkt(t));
        }
        let t: Vec<f64> = s.fertig().iter().map(|p| p.t_s).collect();
        assert_eq!(t, [0.0, 45.0, 50.0]);
    }

    #[test]
    fn der_export_schreibt_je_durchgang_eine_reihe() {
        let dir = ordner("export");
        let b = bericht(vec![
            ergebnis("GG", 0, "2026-12-21T18:05:33+01:00"),
            ergebnis("GG", 0, "2026-12-21T22:40:01+01:00"),
            ergebnis("", 2, "2026-12-21T18:05:34+01:00"),
        ]);
        write_report(&dir, &b, false).unwrap();
        assert_eq!(
            reihen(&dir),
            [
                "messreihe_GG_Schacht1_2026-12-21_18-05-33.csv",
                "messreihe_GG_Schacht1_2026-12-21_22-40-01.csv",
                "messreihe_ohne-Kuerzel_Schacht3_2026-12-21_18-05-34.csv",
            ]
        );
        let text = fs::read_to_string(dir.join(&reihen(&dir)[0])).unwrap();
        let z: Vec<&str> = text.lines().collect();
        assert_eq!(z[0], "t_s;spannung_v;strom_a;leistung_mw;mah;mwh;temperatur_c;dev_kapazitaet_mah;dev_energie_mwh;\
             widerstand_mohm;innentemperatur_c");
        assert_eq!(z[1], "0.0;1.250;0.200;250.0;0.000;0.000;24;0;0;284;31");
        assert_eq!(z.len(), 1 + 4, "0, 10, 20 und der letzte bei 25 s");
        // In der Ergebnistabelle steht, welche Datei dazugehoert.
        let e = fs::read_to_string(dir.join("ergebnisse.csv")).unwrap();
        assert!(e.contains("messreihe_GG_Schacht1_2026-12-21_22-40-01.csv"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn mit_dezimalkomma_bleibt_kein_punkt_stehen() {
        let csv = als_csv(&[punkt(10.0)], true);
        let zeile = csv.lines().nth(1).unwrap();
        assert!(!zeile.contains('.'), "{zeile}");
        assert_eq!(zeile.split(';').count(), SPALTEN.len());
    }

    #[test]
    fn ein_kuerzel_mit_sonderzeichen_bleibt_im_ordner() {
        for boese in ["../../x", "C:\\x", "a/b", "con?", "...", " "] {
            let n = dateiname(&ergebnis(boese, 0, "2026-12-21T18:05:33")).unwrap();
            assert!(!n.contains(['/', '\\', ':', '?']), "{n}");
            assert_eq!(Path::new(&n).components().count(), 1, "{n}");
        }
        // Ein kaputter Zeitstempel ergibt keinen Pfad, sondern nichts.
        assert_eq!(dateiname(&ergebnis("GG", 0, "")), None);
        assert_eq!(dateiname(&ergebnis("GG", 0, "2026/../../../../x/")), None);
    }

    #[test]
    fn umbenennen_nimmt_die_datei_mit() {
        let base = ordner("umbenennen");
        let dir = base.join("lauf");
        write_report(
            &dir,
            &bericht(vec![ergebnis("", 0, "2026-12-21T18:05:33")]),
            false,
        )
        .unwrap();
        let vorher = fs::read(dir.join(&reihen(&dir)[0])).unwrap();
        rename_run(&base, "lauf", &[(0, "GG".into())], None, false).unwrap();
        assert_eq!(reihen(&dir), ["messreihe_GG_Schacht1_2026-12-21_18-05-33.csv"]);
        assert_eq!(fs::read(dir.join(&reihen(&dir)[0])).unwrap(), vorher);
        let _ = fs::remove_dir_all(&base);
    }

    /// Ein Lauf von vor dieser Fassung: zwei Durchgaenge im selben
    /// Schacht, dazwischen ein verworfenes Zucken.
    #[test]
    fn alte_laeufe_lassen_sich_nachtragen() {
        let base = ordner("nachtragen");
        let dir = base.join("lauf");
        fs::create_dir_all(&dir).unwrap();
        let mut csv = crate::export::SAMPLE_COLUMNS.join(";") + "\n";
        let mut lauf = |stunde: u32, bis: u32, strom: &str| {
            for t in 0..=bis {
                let mah = f64::from(t) * 0.05;
                csv += &format!(
                    "lauf;2026-12-21T{stunde:02}:{:02}:{:02}.000;{t}.000;1;alt;6;x;x;AAA;1.200;{strom};\
                     {mah:.3};{:.3};240.0;0;{:.0};{:.0};{t};23;25;641;5\n",
                    t / 60,
                    t % 60,
                    mah * 1.2,
                    mah * 0.9,
                    mah * 1.1
                );
            }
        };
        lauf(10, 100, "-0.200");
        lauf(11, 5, "0.200");
        lauf(12, 200, "-0.200");
        csv += "lauf;2026-12-21T12:04";
        fs::write(dir.join("messwerte.csv"), &csv).unwrap();

        // Ohne Bericht: nur die Reihen, kein erfundenes Ergebnis.
        assert_eq!(nachtragen(&base, "lauf", false).unwrap(), 2);
        assert_eq!(reihen(&dir).len(), 2);
        assert!(!dir.join("ergebnisse.json").exists());
        for n in reihen(&dir) {
            fs::remove_file(dir.join(n)).unwrap();
        }

        let mut alt = bericht(vec![ergebnis("GG", 0, ""), ergebnis("GG", 0, "")]);
        for (r, mah) in alt.results.iter_mut().zip([5.0, 10.0]) {
            r.mah = mah;
            r.reihe = Default::default();
        }
        write_report(&dir, &alt, false).unwrap();
        assert!(reihen(&dir).is_empty());

        assert_eq!(nachtragen(&base, "lauf", false).unwrap(), 2);
        // Zweimal ergibt dasselbe, keine Doppel.
        assert_eq!(nachtragen(&base, "lauf", false).unwrap(), 2);
        assert_eq!(
            reihen(&dir),
            [
                "messreihe_GG_Schacht1_2026-12-21_10-00-00.csv",
                "messreihe_GG_Schacht1_2026-12-21_12-00-00.csv",
            ]
        );
        let text = fs::read_to_string(dir.join(&reihen(&dir)[1])).unwrap();
        assert_eq!(text.lines().count(), 1 + 21);
        assert_eq!(text.lines().last(), Some("200.0;1.200;0.200;240.0;10.000;12.000;23;9;11;641;25"));
        assert_eq!(load_report(&base, "lauf").unwrap().results[1].mah, 10.0);
        assert_eq!(fs::read_to_string(dir.join("messwerte.csv")).unwrap(), csv);
        let _ = fs::remove_dir_all(&base);
    }
}
