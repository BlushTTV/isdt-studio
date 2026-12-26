<div align="center">

# ISDT Studio

**Messen und Auswerten mit ISDT-Ladegeräten** — ein eigenständiges Fenster für Windows, macOS und Linux

**Deutsch** · [English](#isdt-studio-1)

<a href="LICENSE.md"><img src="bilder/polyform-logo.png" alt="PolyForm" width="220"></a>

**Lizenz: [PolyForm Noncommercial 1.0.0](LICENSE.md)** — frei nutzbar, nur nicht kommerziell

[![Demo im Browser öffnen](https://img.shields.io/badge/Demo-im%20Browser%20ausprobieren-2ea043?style=for-the-badge)](https://blushttv.github.io/isdt-studio/)
[![Fragen? Komm auf Discord](https://img.shields.io/badge/Discord-Fragen%20und%20Austausch-5865F2?style=for-the-badge&logo=discord&logoColor=white)](https://discord.com/invite/sW4CYXz8QA)

</div>

![Vier Schächte in einem Lauf: einer entlädt noch, drei sind fertig](bilder/live-ansicht.png)

> **[Ohne Installation ausprobieren →](https://blushttv.github.io/isdt-studio/)**
> Dieselbe Oberfläche, als WebAssembly im Browser. Sie spielt einen echten
> aufgezeichneten Lauf ab — vier AAA-Zellen über sieben Stunden entladen, auf
> anderthalb Minuten gerafft. Kein Ladegerät nötig. Ein Gerät *anschließen*
> geht dort allerdings nicht: an USB-HID kommt ein Browser nicht heran.

Das Programm spricht das Gerät direkt über USB-HID an — isdttool, Python oder
ein Browser werden nicht gebraucht. Entwickelt und geprüft am **ISDT C4 EVO**
(Hardware 1.0.0.4, Firmware 2.0.0.3). Die Oberfläche gibt es auf Deutsch und
Englisch, umschaltbar oben in der Kopfzeile mit **DE / EN**.

---

## Überblick

| | |
|---|---|
| **Live** | Je Schacht eine Karte: Spannung, Strom, mAh, mWh, Laufzeit, Ruhespannung, Zelltyp, Temperatur, Innenwiderstand — dazu Spannungsverlauf und Fortschrittsbalken |
| **Eigene Zählung** | mAh und mWh werden selbst integriert, über die echten Messintervalle statt über einen festen Takt |
| **Automatik** | Die Aufzeichnung startet, sobald irgendwo Strom fließt, und endet, wenn keiner mehr fließt |
| **Auswertung** | Zusätzlich zur tatsächlichen Entnahme das Ergebnis gegen frei wählbare Schwellen, etwa 1,00 / 0,90 / 0,80 V |
| **Export** | Je Lauf CSV und JSON, wahlweise mit Dezimalkomma für deutsches Excel; Tabellen per Klick in die Zwischenablage |
| **Vergleich** | Seitenleiste mit allen Läufen nach Tag geordnet, durchsuchbar; mehrere auswählen und ihre Kurven übereinanderlegen, Läufe löschen |
| **Auswertung je Kürzel** | Über die gewählten Läufe: Anzahl, Mittelwert, Streuung, schwächster und stärkster Durchgang — zwei Zellsorten unterscheiden sich erst, wenn ihre Mittel weiter auseinanderliegen als die Streuungen breit sind |
| **Nachtragen** | Kürzel und Notiz lassen sich nach einem Lauf noch ändern; ein vergessenes Kürzel ist nicht mehr endgültig |
| **Touch-Modus** | Umschaltbar für einen Bildschirm, der mit dem Finger bedient wird: größere Trefferflächen und Zahlen, breitere Bildlaufleisten, und Erklärungen erscheinen beim Antippen statt beim Zeigen mit der Maus |

Ein Durchgang endet, **wenn das Ladegerät selbst umschaltet** — nicht bei einer
Spannung. Was entladen oder geladen wird, wird am Gerät eingestellt; das
Programm schreibt nur mit und hält das Ergebnis fest, bevor das Gerät seine
Zähler zurücksetzt.

## Schnellstart

Fertige Dateien für Windows, Linux und macOS liegen unter
[Releases](https://github.com/BlushTTV/isdt-studio/releases) — herunterladen
und starten, ohne Installation. Geprüft an echter Hardware ist allerdings nur
die Windows-Fassung; die anderen beiden bauen sauber durch, standen aber nie an
einem Gerät.

Oder selbst bauen:

```
cargo build --release          # Rust ab Edition 2024 (Toolchain 1.85+)
isdt-studio --probe            # Gerät kurz prüfen und beenden
isdt-studio                    # Oberfläche starten
```

Unter **Windows** ist nichts vorzubereiten. Unter **macOS** ist die Datei
weder signiert noch notariell beglaubigt — Gatekeeper weist sie beim ersten
Start ab, öffnen lässt sie sich über Systemeinstellungen › Datenschutz &
Sicherheit. Unter **Linux** braucht es eine udev-Regel (siehe unten), zum
Selberbauen zusätzlich `libudev-dev` und `pkg-config`.

> **Nur Lesebefehle.** Bootloader, Firmware schreiben oder prüfen und
> Rohbefehle sind bewusst nicht umgesetzt: ein Fehlgriff dort macht das Gerät
> unbrauchbar, und zum Messen braucht es sie nicht. Geschrieben wird genau ein
> Befehl, das Umbenennen.

---

<details>
<summary><b>Oberfläche im Einzelnen</b></summary>

<br>

**Live.** Oben eine Leiste mit dem Zustand aller Schächte und der Summe über
alle. Jede Karte trägt ihre Schachtfarbe als Streifen — dieselbe Farbe wie im
Graphen und in der Ergebnistabelle. In einem laufenden Durchgang zeigt sie den
Spannungsverlauf als schmale Linie und einen Fortschrittsbalken: beim Entladen
den Weg von der Startspannung bis zur Auswerteschwelle, beim Laden die Angabe
des Geräts. Je Schacht ein Kürzel (`GG`, `VMP`, `DP`), das einen Neustart
überdauert.

**Ergebnisse.** Eine Spalte *Art* trennt Entlade- von Ladedurchgängen. Beim
Laden steigt die Spannung; eine Endspannung auszuwerten ergäbe dabei keinen
Sinn, deshalb bleiben die Schwellenspalten dort leer statt zu raten. Werte
unterhalb des tatsächlich gemessenen Bereichs sind violett und als
hochgerechnet gekennzeichnet. Ein Schacht kann in einer Aufzeichnung mehrere
Durchgänge haben: schaltet das Gerät vom Entladen aufs Laden um, wird der
Entladedurchgang abgeschlossen und ein neuer begonnen — beide bleiben erhalten.

**Graphen.** Mausrad zoomt, Ziehen verschiebt, die rechte Maustaste rahmt einen
Bereich ein. Die Hochachse spannt mindestens 50 mV auf; ohne diese Grenze zieht
der Graph drei Millivolt Rauschen über die volle Höhe auseinander, und aus
einer ruhig laufenden Entladung wird eine Klippe. *Mitlaufen* hält den neuesten
Messpunkt im Bild und schaltet sich ab, sobald du selbst ziehst oder zoomst.

**Gerät.** Modell, Name, alle Versionsstände, Schachtzahl samt Bauform, beide
Seriennummern — dazu eine Tabelle mit **allen** Rohwerten je Schacht, auch
denen, deren Bedeutung nicht gesichert ist. Der Mauszeiger über Modus und
Chemie sagt, wie sicher die jeweilige Deutung ist.

**Tastenkürzel.** `Leertaste` startet und beendet die Aufzeichnung, `1`–`5`
wechseln den Reiter, `F5` verbindet neu. Sie gelten nur, solange kein
Eingabefeld den Fokus hat.

</details>

<details>
<summary><b>Einstellungen</b></summary>

<br>

Alles wirkt sofort und wird gespeichert. Die Datei dazu ist lesbares JSON und
darf von Hand geändert werden — Unsinn darin wird beim Laden stillschweigend
auf sinnvolle Werte gezogen.

| Bereich | Inhalt |
|---|---|
| *Messung* | Abfragetakt, nur bei Änderung aufzeichnen, stromlose Schächte mitschreiben |
| *Automatik* | Selbsttätig starten und beenden; Untergrenze für Kleinstdurchgänge |
| *Auswertung* | Endspannung und beliebig viele weitere Schwellen |
| *Dateien* | Dezimalkomma, Speicherort wählen und öffnen |
| *Aussehen* | Helles oder dunkles Thema, sechs Akzentfarben, Oberflächengröße, runde Ecken |

Zur **Untergrenze**: beim Einlegen einer Zelle zuckt kurz Strom, bevor das
Gerät seinen Durchgang wirklich beginnt. Daraus entstünde sonst eine
Ergebniszeile von unter einer Milliamperestunde. Durchgänge unterhalb der
Grenze werden verworfen; im Protokoll steht, dass sie es wurden. Beim Beenden
**von Hand** gilt die Grenze nicht — wer selbst auf Stop drückt, will das
Ergebnis sehen.

Auch Fenstergröße und Maximierung werden gemerkt. Nur die Größe, nicht die
Position: ein Platz auf einem zweiten Bildschirm, den es beim nächsten Start
nicht mehr gibt, wäre ein Fenster, das niemand mehr sieht.

</details>

<details>
<summary><b>Wo die Daten landen</b></summary>

<br>

| System | Ordner |
|---|---|
| Windows | `%APPDATA%\isdt-studio\laeufe` |
| macOS | `~/Library/Application Support/isdt-studio/laeufe` |
| Linux | `~/.local/share/isdt-studio/laeufe` |

Je Lauf ein Ordner mit diesen Dateien:

* **`messwerte.csv`** — jeder aufgezeichnete Messpunkt
* **`ergebnisse.csv`** — Endergebnisse je Schacht, inklusive der Schwellen
* **`ergebnisse.json`** — dasselbe strukturiert, mit den Begründungstexten
* **`messreihe_<Kürzel>_Schacht<n>_<Datum>_<Uhrzeit>.csv`** — je Durchgang eine:
  Zeit in s, Spannung, Strom, Leistung, mAh, mWh und Temperatur, dazu mAh und
  mWh nach dem Zähler des Geräts (`dev_…`), Innenwiderstand und
  Innentemperatur, ein Messpunkt alle zehn Sekunden

Die Messreihen brauchen **keine laufende Aufzeichnung**: *Ergebnisse woanders
speichern …* legt sie neben die beiden Ergebnisdateien. Bei Läufen aus älteren
Fassungen erzeugt *Vergleich → Messreihen erzeugen* sie nachträglich aus
`messwerte.csv`.

In `ergebnisse.json` steht neben der Firmware des Ladegeräts (`app_version`)
auch die Fassung des Programms, die den Lauf geschrieben hat
(`studio_version`). Damit lässt sich später nachsehen, mit welchem Stand eine
Messung aufgenommen wurde — und ob eine Änderung an der Rechnung sie betrifft.
Bei Läufen aus der Zeit davor bleibt das Feld leer.

Trennzeichen ist `;`, das Dezimaltrennzeichen normalerweise `.`. In den
Einstellungen lässt sich auf `,` umstellen, damit deutsches Excel die Spalten
als Zahlen liest statt als Text; Zeitstempel bleiben davon unberührt.

Die Einstellungen selbst liegen eine Ebene darüber in `einstellungen.json`,
also **neben** dem Ordner `laeufe` und nicht darin: ein anderer Speicherort für
die Messungen soll nicht die Kürzel und das Farbthema mitnehmen.

Ein anderer Ort geht mit `isdt-studio --runs-dir <Pfad>`.

</details>

<details>
<summary><b>Linux: udev-Regel</b></summary>

<br>

```
sudo apt install libudev-dev pkg-config              # Debian, Ubuntu
sudo dnf install systemd-devel pkgconf-pkg-config    # Fedora
```

Damit das Gerät **ohne root** geöffnet werden kann:

```
sudo tee /etc/udev/rules.d/99-isdt.rules >/dev/null <<'EOF'
# ISDT-Ladegeräte für normale Benutzer zugänglich machen
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="28e9", MODE="0660", TAG+="uaccess"
SUBSYSTEM=="usb", ATTRS{idVendor}=="28e9", MODE="0660", TAG+="uaccess"
EOF
sudo udevadm control --reload-rules && sudo udevadm trigger
```

Danach das Gerät einmal ab- und wieder anstecken. Ohne diese Regel meldet das
Programm, das Ladegerät sei nicht erreichbar.

</details>

<details>
<summary><b>Zum Abfragetakt</b></summary>

<br>

Am C4 EVO gemessen:

| | |
|---|---|
| Einzelne Schachtabfrage | **10,0 ms** |
| Durchlauf über sechs Schächte | **60 ms** |
| Abstand neuer Gerätewerte | **etwa 1 s** |

Schneller abzufragen als etwa einmal pro Sekunde bringt also **keine neuen
Daten**. Das Programm fragt trotzdem häufig ab (voreingestellt alle 200 ms),
zeichnet einen Punkt aber nur auf, wenn sich der Wert geändert hat. Das bringt
den Zeitpunkt jedes neuen Gerätewerts auf eine Abfrageperiode genau, keine
Dubletten in der Datei und eine Integration über die echten Messintervalle.

Der Zeitfehler **häuft sich nicht auf**: die Fehler benachbarter Intervalle
heben sich gegenseitig auf, übrig bleibt höchstens eine Abfrageperiode am
Anfang und am Ende. Bei 200 ms und sechs Stunden Laufzeit sind das 0,002 %.

</details>

<details>
<summary><b>Eigenarten des C4 EVO — alles am Gerät nachgemessen</b></summary>

<br>

### Die Modustabelle liegt um eins über der von isdttool

Was dort 3, 4, 5, 6 heißt — lädt, geladen, entlädt, entladen —, meldet der
C4 EVO als 4, 5, 6, 7. Alle vier wurden am Gerät beobachtet:

| Gerät meldet | bedeutet | beobachtet bei |
|---|---|---|
| 4 | lädt gerade | Schacht 4 bei +1,02 A |
| 5 | geladen, fertig | derselbe Schacht bei 0 A und 100 % danach |
| 6 | entlädt gerade | Schacht 3 bei −0,19 A |
| 7 | entladen, fertig | Schacht 1, als das Entladen zu Ende war |

Wer isdttools Benennung übernimmt, liest einen **laufenden** Durchgang als
abgeschlossen — genau andersherum. Das Programm erkennt einen Lauf deshalb
**am Stromfluss**: entladen ist negativ, laden positiv.

### Die Zähler des Geräts laufen anders — zweifach

**Anderer Nullpunkt.** Kapazität und Energie des Geräts zählen ab dem Moment,
in dem *das Gerät* den Durchgang begonnen hat. Die Aufzeichnung startet später.
In einem Lauf vom 16.12.2026 lag dieser Vorlauf bei 89 Minuten und 259 mAh.

**Fester Faktor.** Über denselben Lauf — 4,5 Stunden, 23 453 Messpunkte —
zählte das Gerät 783 mAh, während die Integration *seiner eigenen gemeldeten
Ströme* 860,2 mAh ergab. Das wiederholt sich über jede Laufdauer hinweg:

| Lauf | eigen | Gerät | Verhältnis |
|---|---|---|---|
| 18.12. Schacht 1, Alkaline, **7:07 h** | 1832,6 mAh | 1670 | 0,9113 |
| 18.12. Schacht 4, Alkaline, 2:28 h | 691,1 mAh | 629 | 0,9101 |
| 16.12. Schacht 3, Alkaline, 4:31 h | 860,2 mAh | 783 | 0,9102 |
| 18.12. Schacht 2, Alkaline, 0:33 h | 50,1 mAh | 45 | 0,8982 |
| 18.12. Schacht 3, Alkaline, 0:04 h | 6,7 mAh | 6 | 0,8955 |

### Der Faktor ist auf vier Stellen bestimmt

Dass die kurzen Läufe niedriger liegen, hat einen einfachen Grund: **das Gerät
schneidet ab, es rundet nicht.** Damit grenzt jeder Lauf den Faktor auf ein
Intervall ein — die Anzeige `n` bedeutet, dass `eigen · F` zwischen `n` und
`n+1` liegt. Je größer die Zahlen, desto enger das Intervall:

| Lauf | Anzeige | Faktor liegt zwischen |
|---|---|---|
| 19.12., Schacht 1, 3:41 h | 2770,5 → 2522 | 0,91031 und 0,91067 |
| 19.12., Schacht 4, 3:37 h | 2764,1 → 2516 | 0,91024 und 0,91060 |
| 18.12., Schacht 1, 7:07 h | 1832,6 → 1670 | 0,91127 und 0,91181 |
| 18.12., Schacht 4, 2:28 h | 691,1 → 629 | 0,91021 und 0,91166 |
| 18.12., Schacht 2, 0:33 h | 50,1 → 45 | 0,89820 und 0,91816 |
| 18.12., Schacht 3, 0:04 h | 6,7 → 6 | 0,89552 und 1,04478 |

Die beiden kurzen Läufe sagen wenig: bei kleinen Zahlen ist das Fenster breit.
Aussagekräftig sind die vier langen — und die **überschneiden sich nicht**.
Der Lauf vom 18.12. verlangt mindestens 0,91127, die beiden vom 19.12.
erlauben höchstens 0,91060. Es gibt also **keinen einzigen Faktor**, der alle
Läufe trifft:

```
F = 0,9114  ->  18.12. passt,  19.12. um +3 daneben
F = 0,9103  ->  19.12. passt,  18.12. um −2 daneben
```

> Das Gerät zählt verlässlich rund **8,9 bis 9,0 %** niedriger — über sechs
> Durchgänge von 6,7 bis 2770,5 mAh, bei Strömen von 0,12 bis 0,76 A. Aber es
> ist **keine Konstante auf vier Stellen**: zwischen den Läufen schwankt das
> Verhältnis um etwa 0,1 %.

Zwei Einschränkungen gehören dazu. Alle Zahlen stammen von **einem einzigen
C4 EVO** mit Firmware 2.0.0.3; ob ein anderes Exemplar genauso zählt, ist
offen. Und es ist damit **nicht entschieden, welcher der beiden Werte der
Wirklichkeit näher kommt** — beide stammen aus derselben Strommessung des
Geräts. Das klärt nur ein Multimeter in Reihe.

Eine frühere Fassung dieser Anleitung nannte hier **F = 0,9114** als exakte
Konstante. Das war verfrüht: es passte zu den damaligen vier Läufen, deren
Abschneidefenster noch breit genug waren. Zwei Entladungen über 2770 mAh
engen das Fenster auf 0,036 % ein — und widerlegen die Zahl.

Praktische Folge: **der Unterschied lässt sich nicht herausrechnen.** Wer die
Zahl vom Display braucht, schaltet in den Einstellungen unter *Messung* den
Zähler des Geräts zu; angezeigt wird dann der übertragene Wert, keine
Umrechnung. Zwei gleichzeitig entladene Schächte wichen dabei nur um 63 ppm
voneinander ab — innerhalb eines Laufs ist das Verhältnis also sehr stabil.

Es ist ein **Faktor, kein Versatz**. Das ließ sich trennen, weil das Gerät
gegen Ende den Strom zurücknimmt: fällt er von 193 auf 122 mA, bleibt das
Verhältnis bei 0,907–0,917, während die Differenz von 18 auf 11 mA mitwandert.
Ein fester Stromversatz sähe genau andersherum aus. Eine Lastpause scheidet
ebenfalls aus: in 8 739 Messpunkten kein einziger Nullstrom, keine
Spannungserholung, und die Zeit passt auf die Sekunde.

### Am Display gegengeprüft — die Abweichung liegt im Gerät

| | Display | Software |
|---|---|---|
| Schacht 1 | 1,29 V · −0,39 A | 1,291 V · −0,392 A |
| Schacht 4 | 1,44 V · −0,29 A | 1,463 V · −0,291 A |

Beides wird richtig dekodiert, auch bei doppeltem Strom. Damit steht fest: das
Gerät zählt weniger, als sein eigener gemeldeter Strom hergibt. Für den
Vergleich von Zellen untereinander ändert das nichts an der Rangfolge: die
Abweichung wirkt auf alle Zellen gleich, und ihre Schwankung von 0,1 % liegt
weit unter den Unterschieden, um die es beim Vergleich geht.

**Die Spannungsmessung ist extern geprüft.** Vier Zellen reihum in alle vier
Schächte, jeweils mit einem Multimeter davor und danach gegengemessen — 16
Messungen. Mittlere Abweichung je Schacht: −2,1 / −1,1 / −0,6 / +0,9 mV bei
rund 1,45 V, also höchstens **0,14 %**. Das Muster ist bei allen vier Zellen
gleich, die Schachtversätze sind also reproduzierbar und kein Rauschen. Damit
scheidet eine verschobene interne Referenz als Erklärung für den
9-Prozent-Faktor praktisch aus — sonst müsste die Spannung mitwandern. Übrig
bleibt der Strompfad über den eigenen Shunt, der sich nur mit einer Messung in
Reihe prüfen ließe.

### Warum die Energie anders danebenliegt

Das Gerät rechnet die Energie mit der Spannung **an der Last**, also abzüglich
des Abfalls am Innenwiderstand. Belegt durch einen Lauf über 2:27:39 mit
17 938 Messpunkten:

| | eigen | Gerät | Verhältnis |
|---|---|---|---|
| Kapazität | 691,1 mAh | 629 | 0,9102 |
| Energie, mit `U` gerechnet | 807,3 mWh | 688 | 0,8523 |
| Energie, mit `(U − \|I\|·R)` | 750,5 mWh | 688 | **0,9167** |

Mit der Lastspannung stimmt das Energieverhältnis bis auf 0,65 Prozentpunkte
mit dem Kapazitätsverhältnis überein. Damit erklärt **ein einziger**
Mechanismus beide Zähler: derselbe Faktor von rund 0,91, und die Energie
zusätzlich an der Last statt an der Zelle gemessen.

Das Programm zeigt bewusst die Energie, die **die Zelle abgibt** — beim
Vergleich von Zellen interessiert, was in der Zelle steckt, nicht wie viel
davon im Innenwiderstand dieses Ladegeräts hängenbleibt.

**Nebenbefund zum Protokoll.** Das Feld `power_raw` (Byte 14–15 der
Messantwort) ist genau diese Nettoleistung und **nicht** `U·I`: die Formel
`(U − |I|·R)·I` trifft 165 von 167 Messpunkten auf 5 % genau. Gelegentlich
meldet das Feld 0, obwohl Strom fließt; diese Ausreißer gehören
herausgefiltert. Es steht als Spalte `dev_leistung_roh` in der Messwertdatei.

### Kein harter Schnitt an der Endspannung, sondern ein Nachlauf

Bei eingestellten 0,90 V hält das Gerät die Zelle auf dieser Spannung und senkt
stattdessen den Strom. In einem vollständigen Lauf wurden 0,90 V bei
841,9 mAh zum ersten Mal erreicht; danach lief das Gerät noch 505 Sekunden bei
konstant 0,900 V weiter, während der Strom von 0,155 auf 0,096 A zurückging,
und kam auf 860,2 mAh — gut zwei Prozent Nachlauf.

Beide Zahlen stehen in der Tabelle: die Schwellenspalte `mAh 0,90 V` zählt bis
zum **ersten Erreichen** der Schwelle und beantwortet „was hätte ein reiner
Konstantstrom-Test ergeben"; die Spalte `mAh` nennt die **tatsächlich
entnommene** Menge einschließlich Nachlauf. Eine Schwellenspalte darf deshalb
kleiner sein als `mAh`, auch wenn die Endspannung genau der Schwelle
entspricht.

Dieser Rest gehört zur Messung. Deshalb beendet **keine Spannung** einen
Durchgang, sondern allein das Umschalten des Geräts; die Endspannung in den
Einstellungen ist eine reine Auswerteschwelle. Ein abgeschlossener Schacht
bleibt gesperrt, bis der Strom wirklich versiegt — sonst würde der abklingende
Reststrom als neuer Durchgang gewertet und das Ergebnis mit 0 mAh
überschrieben. Umgekehrt gilt ein Durchgang erst nach **vier Sekunden** ohne
Strom als beendet, damit ein kurzes Aussetzen nicht zwei Bruchstücke erzeugt.

### Was passiert, wenn der Bildschirm ausgeht

Zwei verschiedene Dinge, die leicht verwechselt werden.

**Der Bildschirm allein stört nichts.** Gemessen wird in einem eigenen
Thread, der nicht am Zeichnen hängt. Geht der Schirm aus oder liegt das
Fenster hinter anderen, läuft die Aufzeichnung unverändert weiter und
die Anzeige holt beim nächsten Bild auf.

**Der Ruhezustand hört dagegen auf zu zählen.** Eine Entladung läuft
Stunden, in der Zeit kommt keine Eingabe, und Windows legt den Rechner
nach den eingestellten Minuten schlafen — mitten in der Messung. Die
Software fordert deshalb an, dass das System wach bleibt, solange
wirklich aufgezeichnet wird; der Bildschirm darf dabei ausgehen. In der
Statuszeile steht dann „bleibt wach", und abschalten lässt es sich
unter Einstellungen → Automatik. Unter macOS und Linux greift die
Anforderung nicht — dort muss der Ruhezustand von Hand abgeschaltet
werden, und das Protokoll sagt es.

Schläft der Rechner trotzdem ein, wird die Lücke nicht einfach
weitergerechnet: Die Software vergleicht die Laufzeit, die das Gerät
selbst mitzählt, mit der eigenen Uhr. Lief das Gerät weiter, zählt die
Lücke voll; stand es mit dem Rechner, zählt sie nicht. Beides steht im
Protokoll.

**Und wenn das Gerät selbst stehenbleibt**, etwa durch USB-Energiesparen,
meldet die Statuszeile „Gerät meldet nichts Neues", sobald über eine
Minute kein neuer Wert ankommt. Vorher sah die Oberfläche in genau
diesem Fall kerngesund aus.

### Kleinere Befunde

* **Schacht 5 und 6 nehmen keine AAA oder AA auf**, sondern nur große
  Rundzellen von 16650 bis 26700. Für einen leeren Schacht meldet das Gerät
  trotzdem „automatisch AAA" — ein Vorgabewert, keine Messung.
* **Das Widerstandsfeld ist in mΩ**, gegen das Display geprüft. isdttool
  beschriftet es als „Ohm", das ist ein Versehen aus älteren Modellen. Werte an
  fast leeren AAA-Alkaline liegen bei 457 bis 827 mΩ. Das Display rundet auf,
  der übertragene Wert ab — ein Unterschied von 1 ist normal.
* **Chemie-ID 4** wird vom C4 EVO verwendet und fehlt in isdttools Tabelle.
* **Nicht vorhandene Schächte** werden mit Unsinn beantwortet (etwa
  202 649 mAh). Die Schachtzahl wird deshalb über eine Plausibilitätsprüfung
  ermittelt.
* **Seriennummer und Sensorwerte** (0xC8 und 0xF8) beantwortet der C4 EVO
  nicht. Das ist kein Fehler, und das Programm sagt das auch so. Die
  Seriennummer steht in der USB-Beschreibung.

</details>

<details>
<summary><b>Aufbau des Quelltexts</b></summary>

<br>

| Datei | Inhalt |
|---|---|
| `protocol.rs` | Rahmen, `0xAA`-Entwertung, Prüfsumme, Zusammenbau |
| `model.rs` | Messwerte und Gerätedaten auswerten, Deutung samt Sicherheitsgrad |
| `device.rs` | USB-HID, Befehle, Schachterkennung |
| `analysis.rs` | Integration und Auswertung bei anderen Endspannungen |
| `sampler.rs` | Abfrage im Hintergrund, Fertig-Erkennung, Mitschnitt |
| `export.rs` | Dateien schreiben und wieder einlesen |
| `config.rs` | Einstellungen, die einen Neustart überdauern |
| `ui.rs` | Oberfläche |

```
cargo test
```

135 Tests, darunter Rahmen und Messwerte gegen echte Mitschnitte vom Gerät, die
Integration samt Sperre gegen den Reststrom, der vollständige Lebenslauf eines
Mitschnitts und das Einfangen von Unsinn in der Einstellungsdatei — bis hin zu
einer Fenstergröße, die niemand mehr greifen könnte.

</details>

---

## Fragen, Rückmeldungen, eigene Messungen

Wenn etwas unklar ist, sich dein Gerät anders verhält als hier beschrieben oder
du eine Beobachtung beisteuern willst — am besten direkt auf Discord:

<div align="center">

[![Discord beitreten](https://img.shields.io/badge/Discord-beitreten-5865F2?style=for-the-badge&logo=discord&logoColor=white)](https://discord.com/invite/sW4CYXz8QA)

**[discord.com/invite/sW4CYXz8QA](https://discord.com/invite/sW4CYXz8QA)**

</div>

Besonders willkommen sind Messungen an **anderen ISDT-Modellen oder
Firmware-Ständen**. Die Eigenarten weiter oben stammen bisher von einem
einzigen Gerät — jede zweite Quelle macht sie belastbarer oder zeigt, wo sie
nicht allgemein gelten.

---

## Lizenz

**[PolyForm Noncommercial 1.0.0](LICENSE.md)** — der vollständige Text liegt in
`LICENSE.md`.

Kurz gefasst, ohne Anspruch auf Vollständigkeit; es gilt der Lizenztext:

| | |
|---|---|
| **Erlaubt** | Benutzen, verändern, weitergeben — zu jedem nichtkommerziellen Zweck |
| | Ausdrücklich auch: Forschung, Lehre, Hobby, Vereine, Schulen, Behörden |
| **Nicht erlaubt** | Kommerzielle Nutzung, auch der Einsatz im Rahmen eines Betriebs |
| **Pflicht** | Wer das Programm weitergibt, gibt Lizenz und Copyright-Hinweis mit |

```
Required Notice: Copyright 2026 BlushTTV (https://github.com/BlushTTV/isdt-studio)
```

Diese Zeile ist die Namensnennung: sie muss bei jeder Weitergabe mitgehen.

Das PolyForm-Logo im Kopf dieser Seite gehört dem PolyForm Project Inc. Es
steht hier nur als Verweis auf deren Lizenz; der weiße Hintergrund wurde
entfernt, damit es auf hellem wie dunklem Thema passt. Es gehört nicht zu
diesem Programm und fällt nicht unter dessen Lizenz.

> **Das ist nicht „Open Source"** im Sinn der OSI-Definition, weil kommerzielle
> Nutzung ausgeschlossen ist. Das ist so gewollt. Nur sollte niemand das
> Projekt für quelloffen im üblichen Sinn halten — der Quelltext ist einsehbar
> und veränderbar, aber die Nutzung ist eingeschränkt.

---

## Danksagung

Der Quelltext dieses Programms ist von Grund auf neu geschrieben — **es wurde
kein Code aus anderen Projekten übernommen**. Das Wissen über das Protokoll
aber sehr wohl.

**[isdttool](https://github.com/maxried/isdttool) von maxried** hat das
USB-Debug-Protokoll der ISDT-Ladegeräte dokumentiert: den Rahmenaufbau, das
Verdoppeln der `0xAA`-Bytes, die Prüfsumme und die Befehlsnummern. Ohne diese
Vorarbeit hätte dieses Projekt bei null angefangen, mit eigenen USB-Mitschnitten
und Raten. Die Modus- und Chemie-Tabellen dort stammen vom ISDT C4 und A4; wo
der C4 EVO davon abweicht, ist es oben vermerkt und am Gerät nachgemessen —
nicht als Kritik, sondern weil es ein anderes Modell ist.

isdttool steht unter der **GPLv3**. Die deckt Quelltext ab, nicht die
Protokollfakten selbst, und von dort stammt hier keine Zeile Code. Wer dieses
Programm weitergeben will, sollte sich über die eigene Lizenz trotzdem bewusst
entscheiden.

Dazu die Bibliotheken, auf denen das Programm aufsetzt:

| | |
|---|---|
| [egui / eframe](https://github.com/emilk/egui) | Oberfläche und Fenster |
| [egui_plot](https://github.com/emilk/egui_plot) | die Kurven |
| [hidapi-rs](https://github.com/ruabmbua/hidapi-rs) | Zugang zu USB-HID |
| [serde](https://serde.rs) · [serde_json](https://github.com/serde-rs/json) | Einstellungen und Ergebnisdateien |
| [chrono](https://github.com/chronotope/chrono) | Zeitstempel |
| [anyhow](https://github.com/dtolnay/anyhow) | Fehlerbehandlung |
| [rfd](https://github.com/PolyMeilex/rfd) | Dateiauswahl des Systems |

---

## Haftung und Gewähr

Dieses Programm ist aus eigenem Interesse entstanden und wird **ohne jede
Gewähr** weitergegeben. Es gibt keine Zusicherung, dass es läuft, dass es auf
deinem Gerät läuft, oder dass die Zahlen, die es anzeigt, stimmen.

Das Protokoll des Ladegeräts ist nicht dokumentiert, sondern durch Beobachten
am Gerät erschlossen. Was hier als *gemessen* bezeichnet wird, wurde an **einem
einzigen** C4 EVO mit einer bestimmten Firmware nachgemessen. Eine andere
Firmware, ein anderes Modell oder schon ein anderes Exemplar kann sich anders
verhalten — und dann sind die hier gezeigten Deutungen falsch, ohne dass das
Programm etwas davon merkt.

Die Benutzung geschieht **auf eigene Gefahr**. Für Schäden an Gerät, Zellen,
Rechner oder sonstigem Eigentum, für falsche Messwerte und für Entscheidungen,
die jemand darauf stützt, wird keine Haftung übernommen.

Das Programm steuert nichts: Laden und Entladen stellst du am Ladegerät ein,
und das Ladegerät allein führt es aus. Wie mit Akkus und Batterien umzugehen
ist, steht in deren Unterlagen und in denen des Ladegeräts — nicht hier.

Dieses Projekt steht in keiner Verbindung zu ISDT. Alle Namen gehören ihren
Inhabern.

<br>

---

<div align="center">

# ISDT Studio

**Measuring and evaluating with ISDT chargers** — a standalone window for Windows, macOS and Linux

[Deutsch](#isdt-studio) · **English**

<a href="LICENSE.md"><img src="bilder/polyform-logo.png" alt="PolyForm" width="220"></a>

**Licence: [PolyForm Noncommercial 1.0.0](LICENSE.md)** — free to use, just not commercially

[![Open the browser demo](https://img.shields.io/badge/Demo-try%20it%20in%20your%20browser-2ea043?style=for-the-badge)](https://blushttv.github.io/isdt-studio/)
[![Questions? Join on Discord](https://img.shields.io/badge/Discord-Questions%20and%20discussion-5865F2?style=for-the-badge&logo=discord&logoColor=white)](https://discord.com/invite/sW4CYXz8QA)

</div>

![Four slots in one run: one still discharging, three finished](bilder/live-ansicht.png)

> **[Try it without installing →](https://blushttv.github.io/isdt-studio/)**
> The same interface, compiled to WebAssembly. It replays a real recorded run —
> four AAA cells discharged over seven hours, compressed into about ninety
> seconds. No charger needed. *Connecting* a device there is not possible,
> though: a browser cannot reach USB-HID.

The program talks to the device directly over USB-HID — no isdttool, no Python,
no browser. Developed and verified on the **ISDT C4 EVO** (hardware 1.0.0.4,
firmware 2.0.0.3). The interface is available in German and English: use the
**DE / EN** switch in the header.

---

## Overview

| | |
|---|---|
| **Live** | One card per slot: voltage, current, mAh, mWh, elapsed time, resting voltage, cell type, temperature, internal resistance — plus a voltage trace and a progress bar |
| **Its own counting** | mAh and mWh are integrated here, over the real measurement intervals rather than a fixed tick |
| **Automation** | Recording starts as soon as current flows anywhere and ends once none does |
| **Evaluation** | Besides the amount actually drawn, the result against freely chosen thresholds such as 1.00 / 0.90 / 0.80 V |
| **Export** | CSV and JSON per run, optionally with a decimal comma for German Excel; tables to the clipboard with one click |
| **Comparison** | A sidebar listing every run grouped by day and searchable; select several, overlay their curves, delete runs |
| **Summary per label** | Across the selected runs: count, mean, spread, weakest and strongest discharge — two kinds of cell only differ once their means lie further apart than the spreads are wide |
| **Filling in later** | Labels and notes can still be changed after a run; a forgotten label is no longer final |
| **Touch mode** | A switch for a screen operated by finger: larger hit areas and numbers, wider scrollbars, and explanations appear on tap instead of on hover |

A run ends **when the charger itself switches over** — not at a voltage. What
is discharged or charged is set on the device; the program only writes it down
and captures the result before the device resets its counters.

## Quick start

Ready-made binaries for Windows, Linux and macOS are under
[Releases](https://github.com/BlushTTV/isdt-studio/releases) — download and
run, no installation. Only the Windows build has been tested against real
hardware; the other two compile cleanly but have never been connected to a
device.

Or build it yourself:

```
cargo build --release          # Rust from edition 2024 (toolchain 1.85+)
isdt-studio --probe            # check the device briefly and exit
isdt-studio                    # start the interface
```

On **Windows** there is nothing to prepare. On **macOS** the binary is neither
signed nor notarised — Gatekeeper refuses it on first launch; open it via
System Settings › Privacy & Security. On **Linux** a udev rule is needed (see
below), and building also needs `libudev-dev` and `pkg-config`.

> **Read commands only.** Entering the bootloader, writing or verifying
> firmware and raw commands are deliberately not implemented: a slip there
> renders the device unusable, and measuring does not need them. Exactly one
> command is ever written, the rename.

---

<details>
<summary><b>The interface in detail</b></summary>

<br>

**Live.** A strip along the top shows the state of every slot and the totals
across all of them. Each card carries its slot colour as a stripe — the same
colour used in the graph and in the results table. During a run it shows the
voltage trace as a thin line and a progress bar: when discharging, the way from
the starting voltage down to the evaluation threshold; when charging, the
figure the device reports. Each slot takes a short label (`GG`, `VMP`, `DP`)
that survives a restart.

**Results.** An *Art* (kind) column separates discharge runs from charge runs.
Voltage rises while charging, so evaluating an end voltage there would make no
sense; the threshold columns stay empty instead of guessing. Values below the
range actually measured are shown in violet and marked as extrapolated. One
slot can hold several runs within a recording: if the device switches from
discharging to charging, the discharge run is closed and a new one begun —
both are kept.

**Graphs.** The mouse wheel zooms, dragging pans, the right mouse button frames
a region. The vertical axis spans at least 50 mV; without that floor the graph
stretches three millivolts of noise across the full height, turning a quietly
running discharge into a cliff. *Follow* keeps the newest sample in view and
switches itself off as soon as you drag or zoom.

**Device.** Model, name, all version numbers, slot count with form factor, both
serial numbers — plus a table of **all** raw values per slot, including those
whose meaning is not established. Hovering over mode and chemistry says how
certain each reading is.

**Keyboard shortcuts.** `Space` starts and stops the recording, `1`–`5` switch
tabs, `F5` reconnects. They apply only while no text field has focus.

</details>

<details>
<summary><b>Settings</b></summary>

<br>

Everything takes effect at once and is saved. The file behind it is readable
JSON and may be edited by hand — nonsense in it is quietly pulled back to
sensible values on load.

| Area | Contents |
|---|---|
| *Measurement* | Polling interval, record only on change, include currentless slots |
| *Automation* | Start and stop by itself; lower bound for very small runs |
| *Evaluation* | End voltage and any number of further thresholds |
| *Files* | Decimal comma, choose and open the storage location |
| *Appearance* | Light or dark theme, six accent colours, interface size, rounded corners |

On the **lower bound**: inserting a cell produces a brief twitch of current
before the device really begins its run. That would otherwise leave a result
row of under one milliampere-hour. Runs below the bound are discarded, and the
log notes that they were. Stopping **by hand** is exempt — whoever presses stop
themselves wants to see the result.

Window size and maximisation are remembered as well. Only the size, not the
position: a place on a second screen that no longer exists at the next start
would be a window nobody can see.

</details>

<details>
<summary><b>Where the data goes</b></summary>

<br>

| System | Folder |
|---|---|
| Windows | `%APPDATA%\isdt-studio\laeufe` |
| macOS | `~/Library/Application Support/isdt-studio/laeufe` |
| Linux | `~/.local/share/isdt-studio/laeufe` |

One folder per run, holding these files:

* **`messwerte.csv`** — every recorded sample
* **`ergebnisse.csv`** — final results per slot, thresholds included
* **`ergebnisse.json`** — the same, structured, with the explanatory texts
* **`messreihe_<label>_Schacht<n>_<date>_<time>.csv`** — one per pass: time in
  s, voltage, current, power, mAh, mWh and temperature, plus mAh and mWh as
  counted by the charger itself (`dev_…`), internal resistance and internal
  temperature, one sample every ten seconds

File names and column headers are German in both languages, so that a run
stays readable no matter which language it was recorded in:

| Column | Meaning |
|---|---|
| `kuerzel`, `schacht`, `art` | label, slot, type (`entladen` = discharged, `geladen` = charged) |
| `spannung_v`, `strom_a`, `leistung_mw` | voltage, current, power |
| `start_spannung_v`, `start_spannung_last_v`, `end_spannung_v` | start voltage at rest, start voltage under load, end voltage |
| `laufzeit_s`, `messpunkte`, `grund` | runtime, number of samples, why the pass ended |
| `temperatur_c`, `innentemperatur_c`, `widerstand_mohm` | cell temperature, device temperature, internal resistance |
| `dev_kapazitaet_mah`, `dev_energie_mwh` | the charger's own counters |
| `luecke_s`, `nachgetragen_s` | gap not counted, time added from the charger's timer |
| `mah_1.00V`, `mwh_1.00V`, `geschaetzt_1.00V` | up to that threshold; estimated yes/no (`ja`/`nein`) |

These series need **no running recording**: *Save results elsewhere …*
(export results) puts them next to the two result files. For runs from older
versions, *Compare → Create sample series* builds them from `messwerte.csv`.

Besides the charger's firmware (`app_version`), `ergebnisse.json` also records
the version of the program that wrote the run (`studio_version`), so you can
later tell which build a measurement came from — and whether a change to the
calculation affects it. For runs from before this, the field stays empty.

The separator is `;` and the decimal separator normally `.`. The settings can
switch it to `,` so that German Excel reads the columns as numbers instead of
text; timestamps are left untouched.

The settings themselves sit one level above in `einstellungen.json`, **beside**
the `laeufe` folder rather than inside it: choosing a different storage
location for the measurements should not carry off the labels and the colour
theme.

Another location can be set with `isdt-studio --runs-dir <path>`.

</details>

<details>
<summary><b>Linux: udev rule</b></summary>

<br>

```
sudo apt install libudev-dev pkg-config              # Debian, Ubuntu
sudo dnf install systemd-devel pkgconf-pkg-config    # Fedora
```

To open the device **without root**:

```
sudo tee /etc/udev/rules.d/99-isdt.rules >/dev/null <<'EOF'
# Make ISDT chargers reachable for ordinary users
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="28e9", MODE="0660", TAG+="uaccess"
SUBSYSTEM=="usb", ATTRS{idVendor}=="28e9", MODE="0660", TAG+="uaccess"
EOF
sudo udevadm control --reload-rules && sudo udevadm trigger
```

Then unplug the device once and plug it back in. Without this rule the program
reports that the charger cannot be reached.

</details>

<details>
<summary><b>On the polling rate</b></summary>

<br>

Measured on the C4 EVO:

| | |
|---|---|
| A single slot query | **10.0 ms** |
| A sweep across six slots | **60 ms** |
| Interval between new device values | **about 1 s** |

So polling faster than about once a second yields **no new data**. The program
polls often all the same (every 200 ms by default) but records a point only
when the value has changed. That gives the moment of each new device value to
within one polling period, no duplicates in the file, and integration over the
real measurement intervals.

The timing error **does not accumulate**: the errors of neighbouring intervals
cancel each other out, leaving at most one polling period at the start and at
the end. At 200 ms over six hours that is 0.002 %.

</details>

<details>
<summary><b>Quirks of the C4 EVO — all measured on the device</b></summary>

<br>

### The mode table sits one above isdttool's

What it calls 3, 4, 5, 6 — charging, charged, discharging, discharged — the
C4 EVO reports as 4, 5, 6, 7. All four were observed on the device:

| Device reports | means | observed at |
|---|---|---|
| 4 | charging | slot 4 at +1.02 A |
| 5 | charged, done | the same slot at 0 A and 100 % afterwards |
| 6 | discharging | slot 3 at −0.19 A |
| 7 | discharged, done | slot 1, when the discharge had finished |

Anyone adopting isdttool's naming reads a **running** run as finished — exactly
the wrong way round. The program therefore recognises a run **from the current
flow**: discharging is negative, charging positive.

### The device's counters run differently — in two ways

**A different zero point.** The device's capacity and energy count from the
moment *the device* began the run. The recording starts later. In a run on
16 December 2026 this head start came to 89 minutes and 259 mAh.

**A fixed factor.** Over that same run — 4.5 hours, 23,453 samples — the device
counted 783 mAh, while integrating *its own reported currents* gave 860.2 mAh.
This repeats across every length of run:

| Run | own | device | ratio |
|---|---|---|---|
| 18 Dec, slot 1, alkaline, **7:07 h** | 1832.6 mAh | 1670 | 0.9113 |
| 18 Dec, slot 4, alkaline, 2:28 h | 691.1 mAh | 629 | 0.9101 |
| 16 Dec, slot 3, alkaline, 4:31 h | 860.2 mAh | 783 | 0.9102 |
| 18 Dec, slot 2, alkaline, 0:33 h | 50.1 mAh | 45 | 0.8982 |
| 18 Dec, slot 3, alkaline, 0:04 h | 6.7 mAh | 6 | 0.8955 |

### The factor is pinned to four digits

There is a simple reason the short runs come out lower: **the device truncates,
it does not round.** Each run therefore confines the factor to an interval — a
reading of `n` means that `own · F` lies between `n` and `n+1`. The larger the
figures, the narrower the interval:

| Run | reading | factor lies between |
|---|---|---|
| 19 Dec, slot 1, 3:41 h | 2770.5 → 2522 | 0.91031 and 0.91067 |
| 19 Dec, slot 4, 3:37 h | 2764.1 → 2516 | 0.91024 and 0.91060 |
| 18 Dec, slot 1, 7:07 h | 1832.6 → 1670 | 0.91127 and 0.91181 |
| 18 Dec, slot 4, 2:28 h | 691.1 → 629 | 0.91021 and 0.91166 |
| 18 Dec, slot 2, 0:33 h | 50.1 → 45 | 0.89820 and 0.91816 |
| 18 Dec, slot 3, 0:04 h | 6.7 → 6 | 0.89552 and 1.04478 |

The two short runs say little: with small figures the window is wide. The four
long ones carry the weight — and they **do not overlap**. The 18 December run
demands at least 0.91127, the two from 19 December allow at most 0.91060.
There is therefore **no single factor** that fits every run:

```
F = 0.9114  ->  18 Dec fits,  19 Dec off by +3
F = 0.9103  ->  19 Dec fits,  18 Dec off by −2
```

> The device reliably counts about **8.9 to 9.0 %** lower — across six runs
> from 6.7 to 2770.5 mAh, at currents from 0.12 to 0.76 A. But it is **not a
> constant to four digits**: between runs the ratio varies by some 0.1 %.

Two caveats belong with that. Every figure comes from **one single C4 EVO**
running firmware 2.0.0.3; whether another unit counts the same way is open.
And it does **not** settle **which of the two values is closer to reality** —
both derive from the same current measurement inside the device. Only a
multimeter in series can decide that.

An earlier version of this README gave **F = 0.9114** here as an exact
constant. That was premature: it fitted the four runs available then, whose
truncation windows were still wide enough. Two discharges above 2770 mAh
narrow the window to 0.036 % — and refute the figure.

The practical consequence: **the difference cannot be computed away.** If you
need the figure from the display, switch on the device counter under
*Messung* in the settings; what you then see is the transmitted value, not a
conversion. Two slots discharged at the same time differed by only 63 ppm, so
within a single run the ratio is very stable.

It is a **factor, not an offset**. That could be separated because the device
reduces the current towards the end: as it falls from 193 to 122 mA, the ratio
stays between 0.907 and 0.917 while the difference moves from 18 to 11 mA. A
fixed current offset would look exactly the other way round. A pause in the
load is ruled out as well: in 8,739 samples not a single zero current, no
voltage recovery, and the timing matches to the second.

### Cross-checked against the display — the deviation lies in the device

| | Display | Software |
|---|---|---|
| Slot 1 | 1.29 V · −0.39 A | 1.291 V · −0.392 A |
| Slot 4 | 1.44 V · −0.29 A | 1.463 V · −0.291 A |

Both are decoded correctly, at twice the current as well. That settles it: the
device counts less than its own reported current warrants. For comparing cells
against one another, a fixed factor changes nothing about the ranking.

**The voltage measurement has been checked externally.** Four cells placed in
turn into all four slots, each cross-measured with a multimeter before and
after — 16 measurements. Mean deviation per slot: −2.1 / −1.1 / −0.6 / +0.9 mV
at around 1.45 V, so at most **0.14 %**. The pattern is the same for all four
cells, so the per-slot offsets are reproducible and not noise. That all but
rules out a shifted internal reference as the explanation for the nine-percent
factor — the voltage would have to shift with it. What remains is the current
path over its own shunt, which could only be checked with a measurement in
series.

### Why the energy is off by a different amount

The device computes the energy from the voltage **at the load**, that is, after
the drop across the internal resistance. Evidenced by a run of 2:27:39 with
17,938 samples:

| | own | device | ratio |
|---|---|---|---|
| Capacity | 691.1 mAh | 629 | 0.9102 |
| Energy, computed with `U` | 807.3 mWh | 688 | 0.8523 |
| Energy, with `(U − \|I\|·R)` | 750.5 mWh | 688 | **0.9167** |

With the load voltage, the energy ratio agrees with the capacity ratio to
within 0.65 percentage points. So **one single** mechanism explains both
counters: the same factor of around 0.91, and the energy measured at the load
rather than at the cell on top of that.

The program deliberately shows the energy **the cell delivers** — when
comparing cells, what matters is what is in the cell, not how much of it is
lost in this charger's internal resistance.

**An aside on the protocol.** The field `power_raw` (bytes 14–15 of the metrics
reply) is exactly this net power and **not** `U·I`: the formula `(U − |I|·R)·I`
matches 165 of 167 samples to within 5 %. Occasionally the field reports 0
while current is flowing; those outliers belong filtered out. It appears as the
column `dev_leistung_roh` in the sample file.

### No hard cut at the end voltage, but a tail

With 0.90 V set, the device holds the cell at that voltage and reduces the
current instead. In one complete run, 0.90 V was first reached at 841.9 mAh;
the device then carried on for another 505 seconds at a constant 0.900 V while
the current fell from 0.155 to 0.096 A, arriving at 860.2 mAh — a good two
percent of tail.

Both numbers are in the table: the threshold column `mAh 0,90 V` counts up to
the **first time** the threshold is reached, answering "what would a pure
constant-current test have given"; the column `mAh` states the amount
**actually drawn**, tail included. A threshold column may therefore be smaller
than `mAh`, even when the end voltage matches the threshold exactly.

This remainder is part of the measurement. That is why **no voltage** ends a
run, only the device switching over; the end voltage in the settings is purely
an evaluation threshold. A finished slot stays locked until the current has
truly died away — otherwise the decaying residual current would count as a new
run and the result would be overwritten with 0 mAh. Conversely a run counts as
finished only after **four seconds** without current, so that a brief pause
does not produce two fragments.

### What happens when the screen goes off

Two different things that are easily confused.

**The screen alone changes nothing.** Measuring runs in its own thread
that does not depend on drawing. If the display turns off or the window
sits behind others, recording continues unchanged and the display
catches up on the next frame.

**Sleep, however, stops the counting.** A discharge runs for hours, no
input arrives, and Windows puts the machine to sleep after the
configured minutes — in the middle of the measurement. The software
therefore asks the system to stay awake while a recording is actually
running; the screen may still turn off. The status bar then reads
"bleibt wach", and it can be switched off under Settings → Automatik.
On macOS and Linux the request has no effect — there sleep has to be
disabled by hand, and the log says so.

If the machine does fall asleep, the gap is not simply integrated over:
the software compares the run timer the device keeps itself against its
own clock. If the device kept running, the gap counts in full; if it
stood still with the machine, it does not count. Either way it is in the
log.

**And if the device itself stalls**, for instance through USB power
saving, the status bar reports "Gerät meldet nichts Neues" once no new
value has arrived for over a minute. Before, the interface looked
perfectly healthy in exactly that case.

### Smaller findings

* **Slots 5 and 6 do not take AAA or AA**, only large round cells from 16650 to
  26700. For an empty slot the device nevertheless reports "automatic AAA" — a
  default value, not a measurement.
* **The resistance field is in mΩ**, checked against the display. isdttool
  labels it "ohms", a mistake carried over from older models. Values on nearly
  empty AAA alkalines lie between 457 and 827 mΩ. The display rounds up, the
  transmitted value down — a difference of 1 is normal.
* **Chemistry ID 4** is used by the C4 EVO and is missing from isdttool's
  table.
* **Slots that do not exist** are answered with nonsense (202,649 mAh, for
  instance). The slot count is therefore determined by a plausibility check.
* **Serial number and sensor values** (0xC8 and 0xF8) are not answered by the
  C4 EVO. That is not a fault, and the program says as much. The serial number
  is in the USB descriptor.

</details>

<details>
<summary><b>Layout of the source</b></summary>

<br>

| File | Contents |
|---|---|
| `protocol.rs` | framing, `0xAA` unescaping, checksum, assembly |
| `model.rs` | decoding samples and device data, interpretation with confidence |
| `device.rs` | USB-HID, commands, slot detection |
| `analysis.rs` | integration and evaluation at other end voltages |
| `sampler.rs` | background polling, end detection, recording |
| `export.rs` | writing files and reading them back |
| `config.rs` | settings that outlive a restart |
| `ui.rs` | interface |

```
cargo test
```

135 tests, among them framing and samples against real captures from the device,
the integration including the lock against residual current, the complete life
cycle of a recording, and the catching of nonsense in the settings file — down
to a window size nobody could grab any more.

</details>

---

## Questions, feedback, your own measurements

If something is unclear, if your device behaves differently from what is
described here, or if you want to contribute an observation — Discord is the
quickest way:

<div align="center">

[![Join on Discord](https://img.shields.io/badge/Discord-join-5865F2?style=for-the-badge&logo=discord&logoColor=white)](https://discord.com/invite/sW4CYXz8QA)

**[discord.com/invite/sW4CYXz8QA](https://discord.com/invite/sW4CYXz8QA)**

</div>

Measurements from **other ISDT models or firmware versions** are particularly
welcome. The quirks above come from a single device so far — a second source
either makes them more solid or shows where they do not hold in general.

---

## Licence

**[PolyForm Noncommercial 1.0.0](LICENSE.md)** — the full text is in
`LICENSE.md`.

In short, without claiming to be complete; the licence text is what counts:

| | |
|---|---|
| **Permitted** | Use, modify, redistribute — for any noncommercial purpose |
| | Explicitly including research, teaching, hobby use, charities, schools, government bodies |
| **Not permitted** | Commercial use, including use in the course of running a business |
| **Required** | Whoever passes the program on passes the licence and the copyright notice along with it |

```
Required Notice: Copyright 2026 BlushTTV (https://github.com/BlushTTV/isdt-studio)
```

That line is the attribution: it has to travel with every copy.

> **This is not "Open Source"** in the sense of the OSI definition, because
> commercial use is excluded. That is intentional. Nobody should take the
> project for open source in the usual sense, though — the source can be read
> and changed, but its use is restricted.

The PolyForm logo at the top of this page belongs to PolyForm Project Inc. It
appears here only as a link to their licence; the white background was removed
so it suits both the light and the dark theme. It is not part of this program
and is not covered by its licence.

---

## Acknowledgements

The source of this program was written from scratch — **no code was taken from
other projects**. The knowledge of the protocol, however, was.

**[isdttool](https://github.com/maxried/isdttool) by maxried** documented the
USB debug protocol of ISDT chargers: the frame layout, the doubling of `0xAA`
bytes, the checksum and the command numbers. Without that groundwork this
project would have started from nothing, with its own USB captures and
guesswork. Its mode and chemistry tables come from the ISDT C4 and A4; where
the C4 EVO differs, it is noted above and measured on the device — not as
criticism, but because it is a different model.

isdttool is licensed under the **GPLv3**. That covers source code, not the
protocol facts themselves, and not a line of code from it is used here. Anyone
intending to pass this program on should still make a deliberate choice about
their own licence.

And the libraries the program is built on:

| | |
|---|---|
| [egui / eframe](https://github.com/emilk/egui) | interface and window |
| [egui_plot](https://github.com/emilk/egui_plot) | the curves |
| [hidapi-rs](https://github.com/ruabmbua/hidapi-rs) | access to USB-HID |
| [serde](https://serde.rs) · [serde_json](https://github.com/serde-rs/json) | settings and result files |
| [chrono](https://github.com/chronotope/chrono) | timestamps |
| [anyhow](https://github.com/dtolnay/anyhow) | error handling |
| [rfd](https://github.com/PolyMeilex/rfd) | the system's file picker |

---

## Liability and warranty

This program grew out of personal interest and is passed on **without any
warranty**. There is no assurance that it runs, that it runs on your device, or
that the figures it shows are correct.

The charger's protocol is not documented; it was worked out by watching the
device. What is called *measured* here was measured on **a single** C4 EVO with
one particular firmware. Another firmware, another model, or even another unit
of the same model may behave differently — and the interpretations shown here
would then be wrong, without the program noticing.

Use is **at your own risk**. No liability is accepted for damage to the device,
to cells, to the computer or to any other property, for incorrect readings, or
for decisions anyone bases on them.

The program controls nothing: charging and discharging are set on the charger,
and the charger alone carries them out. How to handle cells and batteries is in
their documentation and in the charger's — not here.

This project is not affiliated with ISDT. All names belong to their owners.
