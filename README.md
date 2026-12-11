# BetterSoundboard

Ein winziges Soundboard für Windows 10/11. Sounds werden per Taste (z. B. Numpad)
abgespielt und landen über ein virtuelles Audiokabel bei deinen Freunden in Discord.
Gleichzeitig hörst du sie selbst über dein Headset.

- **Keine Oberfläche:** Alles wird in einer Textdatei (`config.toml`) eingestellt.
  Änderungen gelten sofort nach dem Speichern.
- **Ressourcenschonend:** eine einzelne `.exe` (~1,6 MB), wenige MB RAM und im
  Leerlauf praktisch 0 % CPU. Sounds werden beim Laden einmal dekodiert, beim
  Abspielen wird nur noch gemischt.
- **Komplett lokal:** Das Programm enthält keinerlei Netzwerkfunktionen und
  schickt nirgendwohin Daten.
- Sounds dürfen sich **überlagern**, dazu gibt es eine frei belegbare **„Alles stoppen“-Taste**.
- Lautstärke pro Sound (Faktor, Standard `1.0`), dazu Gesamtregler für Discord, dich und dein Mikrofon.
- Numpad-Tasten funktionieren auf Wunsch **auch bei ausgeschaltetem NumLock**.
- Tray-Icon mit kleinem Menü, Autostart mit Windows (ein-/ausschaltbar).
- Formate: **mp3, wav, ogg**.

---

## So funktioniert's

```
PRO X Mikrofon (mit Blue VO!CE) ─┐
                                 ├─► BetterSoundboard mischt ─► CABLE Input ─► Discord (Mikrofon: "CABLE Output")
Deine Sounds ────────────────────┘
Deine Sounds ─► Headset (damit du sie selbst hörst)
```

Discord kann nur ein Mikrofon gleichzeitig nutzen. BetterSoundboard mischt deshalb
deine Stimme und die Sounds zusammen und schickt beides in ein virtuelles Kabel.
Discord nimmt dann dieses Kabel als Mikrofon. Blue VO!CE bleibt dabei aktiv, weil
G HUB es direkt auf das Headset-Mikrofon anwendet.

---

## Einrichtung (einmalig)

### 1. VB-Audio Virtual Cable installieren
1. Von der offiziellen Seite **vb-audio.com/Cable** herunterladen (kostenlos).
2. Entpacken, `VBCABLE_Setup_x64.exe` per Rechtsklick **als Administrator ausführen**
   und „Install Driver“ wählen.
3. **Windows neu starten.**

Danach gibt es zwei neue Geräte: **„CABLE Input“** (Wiedergabe) und **„CABLE Output“** (Aufnahme).

> Wichtig: In den Windows-Soundeinstellungen sollten weiterhin dein **Headset als
> Standard-Ausgabe** und dein **PRO X-Mikrofon als Standard-Eingabe** eingestellt
> sein, nicht das Kabel.

### 2. BetterSoundboard herunterladen
- Unter **Releases** (rechts auf der GitHub-Seite) die `BetterSoundboard.zip` herunterladen,
  oder unter **Actions → letzter Build → Artifacts**.
- In einen Ordner entpacken, in dem du Schreibrechte hast, z. B.
  `C:\Users\<Name>\Documents\BetterSoundboard`. **Nicht** nach `C:\Program Files`,
  weil das Programm seine Config neben die `.exe` schreibt.
- `bettersoundboard.exe` starten. Beim ersten Start werden `config.toml` und der
  Ordner `sounds` angelegt. Unten rechts im Tray erscheint das Icon.

> Windows SmartScreen oder Defender warnen eventuell, weil die `.exe` nicht signiert
> ist und einen Tastatur-Hook nutzt (wie jedes Soundboard bzw. Hotkey-Tool).
> „Weitere Informationen → Trotzdem ausführen“. Den Quellcode kannst du hier im Repo prüfen.

### 3. Discord einstellen
*Benutzereinstellungen → Sprache & Video:*
- **Eingabegerät:** `CABLE Output (VB-Audio Virtual Cable)`
- **Ausgabegerät:** dein Headset (wie bisher)
- **Rauschunterdrückung:** aus (bzw. „Keine“)
- **Echounterdrückung:** aus
- **Automatische Verstärkungsregelung:** aus (empfohlen)

Diese Discord-Filter halten Sounds und Musik sonst oft für Störgeräusche und schneiden
sie ab. Blue VO!CE übernimmt die Verbesserung deiner Stimme ohnehin.

### 4. Sounds hinzufügen
1. Rechtsklick auf das Tray-Icon → **Soundordner öffnen** → Dateien hineinkopieren.
2. Rechtsklick → **Config öffnen** → pro Sound einen Block eintragen, z. B.:

```toml
[[sound]]
key = "Num1"
file = "airhorn.mp3"

[[sound]]
key = "Num2"
file = "bruh.ogg"
volume = 0.6        # 60 % Lautstärke
```

3. Speichern, fertig. Die Änderung wird automatisch übernommen.

---

## Die Config im Überblick

| Einstellung | Standard | Bedeutung |
|---|---|---|
| `sounds_folder` | `"sounds"` | Soundordner (relativ zur `.exe` oder voller Pfad) |
| `stop_all_key` | `"NumEnter"` | Taste „Alles stoppen“. `""` = keine Taste |
| `autostart` | `false` | Mit Windows starten (auch per Tray-Menü umschaltbar) |
| `block_keys` | `true` | Gebundene Tasten für andere Programme „verschlucken“ |
| `numlock_independent` | `true` | Numpad funktioniert auch bei NumLock aus |
| `max_voices` | `16` | Max. gleichzeitige Sounds (älteste werden beendet) |
| `notifications` | `true` | Windows-Hinweise bei Problemen |
| `[audio] mic_passthrough` | `true` | Mikrofon ins Kabel durchleiten |
| `[audio] microphone` | `"PRO X"` | Mikrofon (Teil des Gerätenamens genügt) |
| `[audio] virtual_cable` | `"CABLE Input"` | Ausgabegerät für Discord |
| `[audio] monitor_enabled` | `true` | Sounds selbst hören |
| `[audio] monitor_device` | `""` | Wo du selbst hörst (`""` = Windows-Standard) |
| `[audio] discord_volume` | `1.0` | Gesamtlautstärke der Sounds für Discord |
| `[audio] monitor_volume` | `1.0` | Gesamtlautstärke der Sounds für dich |
| `[audio] mic_volume` | `1.0` | Lautstärke deiner Stimme |
| `[[sound]] key / file / volume` | – / – / `1.0` | Taste, Datei, Lautstärkefaktor |

**Tastennamen:** `Num0`…`Num9`, `Num+`, `Num-`, `Num*`, `Num/`, `Num,`, `NumEnter`,
`F1`…`F24`, `A`…`Z`, `0`…`9`, `Pause`, `ScrollLock`, `Insert`, `Delete`, `Home`, `End`,
`PageUp`, `PageDown`, `Up`, `Down`, `Left`, `Right`, `Space`, `Tab`, `Escape`, `Enter`,
`PrintScreen`, `MediaPlayPause`, … Kombinationen mit `Ctrl+`, `Alt+`, `Win+`, `Shift+`
sind möglich, z. B. `"Ctrl+Num1"`. (`Shift` + Numpad funktioniert wegen einer
Windows-Eigenheit nicht zuverlässig.)

Die **Gesamtlautstärke** wird mit der **Sound-Lautstärke** multipliziert:
`volume = 0.5` und `discord_volume = 0.8` ergibt 40 % für Discord.

---

## Tray-Menü
Rechts- oder Linksklick auf das Icon:
- Alle Sounds stoppen
- Config öffnen / Soundordner öffnen / Log öffnen
- Neu laden (Config + Audiogeräte)
- Mit Windows starten ✓
- Beenden

---

## Probleme lösen

| Problem | Lösung |
|---|---|
| Freunde hören **gar nichts** (auch nicht dich) | Discord-Eingabe muss `CABLE Output` sein. Läuft BetterSoundboard? Im Log nachsehen, ob Mikrofon und Kabel gefunden wurden. |
| Freunde hören dich, aber **keine Sounds** | Discord-Rauschunterdrückung und Echounterdrückung ausschalten. `discord_volume` prüfen. |
| Sounds werden **abgehackt** übertragen | Discord: Eingabeempfindlichkeit auf „automatisch“ oder etwas niedriger stellen. |
| Du hörst die Sounds **nicht selbst** | Windows-Standardausgabe muss dein Headset sein, oder `monitor_device` setzen. |
| Mikrofon wird nicht gefunden | Rechtsklick → **Log öffnen**. Dort stehen alle Gerätenamen. Einen Teil davon bei `microphone` eintragen. |
| Tasten gehen **in einem bestimmten Spiel** nicht | Läuft das Spiel als Administrator, muss BetterSoundboard auch als Administrator laufen (Windows-Schutzmechanismus). |
| Headset abgesteckt/gewechselt | Wird automatisch neu verbunden (oder Tray → „Neu laden“). |
| Num-Tasten tippen keine Zahlen mehr | Gewollt (`block_keys = true`). Auf `false` setzen, wenn die Tasten zusätzlich normal funktionieren sollen. |

Wenn das Programm beendet wird, kommt in Discord **auch deine Stimme nicht mehr an**,
weil sie durch das Programm geleitet wird. Dann entweder BetterSoundboard wieder
starten oder in Discord vorübergehend das PRO X als Eingabe wählen.

---

## Selbst bauen
Voraussetzung: [Rust](https://rustup.rs) (stable).

```
cargo build --release
```

Die fertige Datei liegt unter `target\release\bettersoundboard.exe`.
Jeder Push auf `main` baut automatisch über GitHub Actions. Ein Tag wie `v0.2.0`
erstellt zusätzlich ein Release mit ZIP-Datei.

### Aufbau des Codes
| Datei | Inhalt |
|---|---|
| `src/config.rs` | Config einlesen/prüfen, Standard-Config |
| `src/keys.rs` | Tastennamen → Hotkeys, Numpad-Erkennung über Scancodes |
| `src/decode.rs` | mp3/wav/ogg dekodieren, auf 48 kHz Stereo umrechnen |
| `src/mixer.rs` | Echtzeit-Mischung, Mikrofon-Taktausgleich |
| `src/audio.rs` | Audiogeräte (WASAPI) |
| `src/win/` | Tastatur-Hook, Tray-Icon, Autostart, Hauptschleife |

Lizenz: MIT
