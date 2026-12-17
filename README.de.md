<p align="center">
  <a href="README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.zh.md">中文</a> · <a href="README.ru.md">Русский</a> · <a href="README.ja.md">日本語</a> · <a href="README.fr.md">Français</a> · <b>Deutsch</b> · <a href="README.ar.md">العربية</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.fa.md">فارسی</a> · <a href="README.he.md">עברית</a> · <a href="README.ur.md">اردو</a>
</p>


<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/notecraft-social-dark.png">
    <img alt="NoteCraft. Eine saubere Neuumsetzung von OneNote für lokale Dateien und Synchronisation nach Ihren Regeln." src="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/notecraft-social-light.png" width="100%">
  </picture>
</p>

<p align="center">
  <sub>Machen Sie mit in der <a href="https://discord.gg/KZfCj8SDr">NoteCraft-Community auf Discord</a>. NoteCraft ist ein unabhängiges Open-Source-Projekt von Drittanbietern. Es ist nicht mit ArtCraft, <a href="https://getartcraft.com/">getartcraft.com</a> oder deren <a href="https://discord.com/invite/artcraft">ArtCraft-Discord</a> verbunden und wird von keinem davon unterstützt oder gesponsert.</sub>
</p>

<p align="center">
  <b>Eine saubere Neuumsetzung von OneNote für lokale Dateien und Synchronisation nach Ihren Regeln.</b>
</p>

<p align="center">
  NoteCraft ist eine Open-Source-Neuumsetzung des Notizbuch-Erlebnisses von OneNote, von Grund auf neu geschrieben. Notizbücher, Abschnitte, Seiten, Bilder und Anhänge werden als gewöhnliche Ordner und Dateien auf Ihrem Gerät gespeichert. Sie entscheiden selbst, wie Sie sie synchronisieren und sichern, mit den Werkzeugen, denen Sie vertrauen. Es ist kein NoteCraft-Server und kein Konto nötig.
</p>

<p align="center">
  <a href="https://notecraft.cloud/"><img src="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/try-notecraft-badge.png" alt="NoteCraft ausprobieren!" height="40"></a>
  <br>
</p>

<p align="center">
  <a href="https://github.com/AlienTechSoftware/notecraft/actions/workflows/ci.yml"><img alt="CI-Status auf main" src="https://github.com/AlienTechSoftware/notecraft/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="https://github.com/AlienTechSoftware/notecraft/releases/latest"><img alt="Neueste Version, von GitHub gelesen" src="https://img.shields.io/github/v/release/AlienTechSoftware/notecraft?style=flat-square&color=3b5bdb&label=latest%20release"></a>
  <a href="docs/coverage.json"><img alt="Zeilenabdeckung unter Windows, aus docs/coverage.json" src="https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fraw.githubusercontent.com%2FAlienTechSoftware%2Fnotecraft%2Fmain%2Fdocs%2Fcoverage.json&query=%24.badges.windows&label=coverage%20%C2%B7%20windows&color=2f9e44&style=flat-square&cb=2"></a>
  <a href="docs/coverage.json"><img alt="Zeilenabdeckung unter Linux, aus docs/coverage.json" src="https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fraw.githubusercontent.com%2FAlienTechSoftware%2Fnotecraft%2Fmain%2Fdocs%2Fcoverage.json&query=%24.badges.linux&label=coverage%20%C2%B7%20linux&color=2f9e44&style=flat-square&cb=2"></a>
  <img alt="In Rust geschrieben" src="https://img.shields.io/badge/written%20in-Rust-2b47b5?style=flat-square&logo=rust&logoColor=white">
  <img alt="Läuft unter Windows und Linux" src="https://img.shields.io/badge/runs%20on-Windows%20%26%20Linux-3b5bdb?style=flat-square">
  <img alt="Lizenziert unter MIT oder Apache-2.0, nach Wahl" src="https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-3b5bdb?style=flat-square">
  <img alt="Steuerbar über eine Befehlszeile, einen Steuerkanal und einen MCP-Server" src="https://img.shields.io/badge/agents-CLI%20%C2%B7%20control%20channel%20%C2%B7%20MCP-3b5bdb?style=flat-square">
</p>

<p align="center">
  <img src="docs/images/hero.png" alt="NoteCraft mit einer violetten Titelleiste oben, die die Schnellzugriffsleiste, den Seitentitel und die Registerkarten-Namen zeigt, und dem geöffneten Start-Register des Menübands. Links zeigt eine Baumansicht zwei Notizbücher: ein blaues Notizbuch 'Mein Notizbuch' mit einer orangefarbenen Abschnittsgruppe 'Arbeit' und einem blaugrünen Abschnitt 'Ideen'. Die ausgewählte Seite 'Formatideen' beginnt mit ihrem Titel, gefolgt von einer Checkliste mit angehakten Kästchen, einer nummerierten Liste, einem Zitat, einer Tabelle und einer Formel. Ihr Format und Speicherstatus stehen in der Statusleiste." width="100%">
  <br><sub><b>Die Beispielnotizbücher.</b> Das Menüband, farbige Notizbücher und Abschnitte und eine Seite, geschrieben in der Schrift, in der sie gelesen wird.</sub>
</p>

<p align="center">
  <a href="#rundgang">Rundgang</a> ·
  <a href="#warum-notecraft">Warum NoteCraft</a> ·
  <a href="#was-heute-funktioniert">Was heute funktioniert</a> ·
  <a href="#schnellstart">Schnellstart</a> ·
  <a href="#downloads">Downloads</a> ·
  <a href="#wie-ihre-notizen-gespeichert-werden">Wie Ihre Notizen gespeichert werden</a> ·
  <a href="docs/how-to">Anleitungen</a> ·
  <a href="#für-agenten-und-skripte">Für Agenten und Skripte</a> ·
  <a href="#architektur">Architektur</a> ·
  <a href="#wie-getestet-wird">Wie getestet wird</a> ·
  <a href="#status-und-was-fehlt">Status</a> ·
  <a href="#danksagungen-und-lizenz">Danksagungen und Lizenz</a>
</p>

## Rundgang

Optionale lokale Diktierfunktion ist mit `cargo build -p notecraft --features voice` verfügbar.
Verwenden Sie Ihr eigenes whisper-cli und Ihr eigenes Modell, prüfen Sie die Transkription und fügen Sie sie dann mit dem normalen Rückgängig und der automatischen Speicherung ein.
Siehe [Einrichtung und Grenzen der Diktierfunktion](docs/how-to/dictate.md).
Die Funktion ist standardmäßig deaktiviert. Hardware, Modell sowie die Sprachfunktion unter Windows und macOS sind noch nicht abgenommen.

Jedes Bild unten ist NoteCraft selbst, außerhalb des Bildschirms gezeichnet vom eigenen Testwerkzeug (`cargo xtask screenshots`), kein Entwurf.

<table>
<tr>
<td width="50%" valign="top"><img src="docs/images/ribbon-home.png" alt="Das Start-Register des Menübands mit den Gruppen Zwischenablage, Grundtext, Formatvorlagen, Schlagwörter, E-Mail und Besprechungen; das Feld Formatvorlagen zeigt Überschrift 1 und Überschrift 2, das Feld Schlagwörter zeigt Zu erledigen und Wichtig" width="100%"><p align="center"><sub><b>Start.</b> Ein Menüband im Office-Stil: Gruppen, Galerien für Formatvorlagen und Schlagwörter, und Steuerelemente, die noch nicht fertig sind, sagen das auch.</sub></p></td>
<td width="50%" valign="top"><img src="docs/images/tags.png" alt="Eine Seite namens Reise mit zwei Aufgabenkästchen, eines davon angehakt, und fünf markierten Zeilen: ein Stern für Wichtig, ein Fragezeichen, eine Glühbirne für Idee, ein Telefon und ein Globus" width="100%"><p align="center"><sub><b>Schlagwörter.</b> Zu erledigen, Wichtig, Frage, Idee und die übrigen, als Klartext in die Seite geschrieben und mit den Zeichen gezeigt, die Sie kennen.</sub></p></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/images/equations.png" alt="Eine Seite mit Gleichungen: ein Bruch und eine Quadratwurzel im Textfluss, und zwei abgesetzte Gleichungen, die quadratische Formel und eine Summe mit Integral, in einem getönten Kasten gezeichnet" width="100%"><p align="center"><sub><b>Gleichungen.</b> Eine Teilmenge von TeX, nativ gezeichnet: Brüche, Wurzeln, Summen, Integrale und skalierte Klammern.</sub></p></td>
<td width="50%" valign="top"><img src="docs/images/dark-default.png" alt="Dasselbe Fenster im standardmäßigen dunklen Design: dunkle Flächen, helle Schrift und violette Akzente" width="100%"><p align="center"><sub><b>14 Designs.</b> Hell und dunkel, je sieben Akzentfarben, jede Farbe durch einen Test auf Kontrast geprüft.</sub></p></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/images/file-screen.png" alt="Die Dateiansicht mit zwei Notizbüchern mit farbigen Umschlägen, dem Ordner jedes Notizbuchs, einer Schaltfläche Ordner öffnen und einem Hinweis, dass Online-Notizbücher nicht umgesetzt sind" width="100%"><p align="center"><sub><b>Datei.</b> Ihre Notizbücher und wo sie auf der Festplatte liegen. Was nicht umgesetzt ist, wird genannt statt versteckt.</sub></p></td>
<td width="50%" valign="top"><img src="docs/images/html-page.png" alt="Eine HTML-Seite so dargestellt, wie sie gelesen wird: eine Überschrift, fett und kursiv gesetzter Text, ein Link, eine Aufzählung, eine Aufgabenzeile, eine Tabelle, ein Zitat, eine eingebettete Formel und ein Mermaid-Diagramm als verbundene Kästen. Die Navigation zeigt verschachtelte Unterseiten." width="100%"><p align="center"><sub><b>Beide Formate.</b> Eine Seite ist HTML oder CommonMark; derselbe Editor, dasselbe Erscheinungsbild, und die Datei behält ihr eigenes Format.</sub></p></td>
</tr>
<tr>
<td colspan="2" valign="top"><img src="docs/images/page-source.png" alt="Die Quelltextansicht der Seite: links eine Liste der Dateien der Seite, index.md und assets/koala.png, rechts die gesamte Seitendatei als Text, mit Kopf aus ID, Titel, Reihenfolge und Daten über dem Markdown-Textkörper" width="100%"><p align="center"><sub><b>Im Inneren einer Seite.</b> Die Dateien, die eine Seite besitzt, und was in jeder steht: die gesamte Seitendatei, Kopf und Textkörper, zum Lesen und Bearbeiten.</sub></p></td>
</tr>
<tr>
<td colspan="2" valign="top"><img src="docs/images/diagrams.png" alt="Eine Seite mit zwei Mermaid-Diagrammen, dort gezeichnet, wo sie stehen: ein Kreisdiagramm der Seiten nach Format und ein Balken- und Liniendiagramm der Seiten pro Monat, in den Farben des Designs" width="100%"><p align="center"><sub><b>Diagramme und Grafiken.</b> Mermaid-Quelltext in der Seite, dort gezeichnet, wo er steht; ein Klick öffnet ihn zum Bearbeiten: Flussdiagramme, Sequenzdiagramme, Kreis-, Balken- und Liniendiagramme und mehr.</sub></p></td>
</tr>
</table>

## Warum NoteCraft

- **Ihre Notizen sind Dateien.** Ein Notizbuch ist ein Ordner. Eine Seite ist eine `index.html` oder `index.md` mit ihren Bildern daneben.
  Öffnen Sie sie in jedem Editor, durchsuchen Sie sie, legen Sie sie in git ab oder löschen Sie die App.
- **Sie können hineinsehen.** Ein OneNote-Abschnitt ist eine einzelne Binärdatei, und ein Texteditor zeigt nur Rauschen.
  Die Quelltextansicht von NoteCraft listet jede Datei auf, die eine Seite besitzt, und zeigt, was in jeder steht: den Seitentext mit seinem Kopf,
  die Zeichnung, die Bilder. So können Sie prüfen, was Ihre Notizen enthalten, ohne jemandem zu glauben.
  Siehe [In eine Seite hineinsehen](docs/how-to/look-inside-a-page.md).
- **Die Synchronisation gehört Ihnen.** Legen Sie ein Notizbuch in einen Ordner, den OneDrive, Google Drive, Dropbox, kDrive, Nextcloud, ownCloud, Syncthing oder iCloud bereits beobachten. Unter Windows, macOS und Linux finden Datei > Neu und Datei > Öffnen die Ordner von OneDrive, Google Drive, Dropbox, kDrive, Nextcloud, ownCloud und iCloud für Sie. Ein nicht gefundener Ordner, etwa der von Syncthing oder einer, den eine Sync-App unter Android führt, wird mit Durchsuchen geöffnet. Es gibt keinen NoteCraft-Server und kein Konto.
- **Keine Tiefenbegrenzung.** Notiz-Apps begrenzen Unterseiten meist auf ein oder drei Ebenen, weil ihr Dateiformat das vorschreibt.
  Hier ist eine Seite ein Ordner, daher können Seiten beliebig tief verschachtelt werden.
- **Vertraut.** Das Menüband im Office-Stil, die Dateiansicht, farbige Notizbücher und Abschnitte, Schlagwörter, Aufgabenkästchen und eine Seite, auf der Sie direkt schreiben. Nichts Neues zu lernen.
- **Schnell und klein.** Ein einzelnes Rust-Programm, das über [egui](https://github.com/emilk/egui) auf der GPU läuft.
  Kein Electron, keine Browser-Engine, keine Datenbank.
- **Skriptbar.** Jede Aktion ist ein Befehl mit einer Kennung, den Fenster, Befehlszeile, ein Steuerkanal auf der lokalen Schleife und ein MCP-Server gemeinsam nutzen.
  So kann ein Assistent Ihre Notizen ohne Cloud-Konto verwenden.
- **Ehrlich.** Alles Unfertige steht in [docs/gaps.md](docs/gaps.md) und [ROADMAP.md](ROADMAP.md).
  Die App sagt 'nicht umgesetzt', wo es nicht umgesetzt ist.

## Was heute funktioniert

| Bereich | Was Sie bekommen |
|---|---|
| **Struktur** | Notizbücher, Abschnittsgruppen, Abschnitte und Seiten als Ordner; Unterseiten in beliebiger Tiefe; auf- und zuklappen auf jeder Ebene; ein neues Notizbuch beginnt mit einem Abschnitt und einer Seite, wie man es erwartet |
| **Schreiben** | Schreiben Sie direkt auf der Seite in ihrer fertigen Darstellung: Überschriften, fett, kursiv, Links, Zitate, Listen. Enter teilt die Zeile an der Einfügemarke, Tab rückt einen Listenpunkt ein, Rücktaste verbindet Zeilen |
| **Zwei Formate** | HTML (Standard) und CommonMark + GFM, je Seite, Abschnitt, Notizbuch oder global gewählt; die Datei behält beim Bearbeiten ihr Format |
| **Container** | Eine Seite ist ein Blatt aus Kästen, keine einzelne Spalte: Verschieben Sie einen Kasten an der Leiste oben, ändern Sie seine Größe am rechten Rand; wählen Sie ihn ganz aus, um ihn auszuschneiden, zu kopieren oder zu löschen; jeder Kasten ist ein Element im Text der Seite selbst |
| **Seitenquelltext** | Die Schaltfläche `< >` öffnet den Ordner der Seite: links jede Datei, die die Seite besitzt, rechts die von Ihnen gewählte. Die Seitendatei zeigt ihren Kopf (ID, Titel, Daten) über dem Textkörper, den Sie bearbeiten können; das SVG einer Zeichnung erscheint als Text, Bilder als Bilder, und eine Datei, die nichts auf der Seite verwendet, ist markiert |
| **Rechts nach links** | Arabisch, Hebräisch und andere werden gezeichnet, mit einer Richtung für die Seite, die Zeile oder den Abschnitt, die im Text selbst gespeichert ist und mit ihm wandert. Gemischte Zeilen werden noch nicht umsortiert |
| **Schlagwörter** | Zu erledigen, Wichtig, Frage, Merken, Definition, Hervorheben, Kontakt, Adresse, Telefon, Webseite, Idee, Kritisch: als Klartext in der Seite gespeichert, mit den Zeichen gezeigt, die Sie kennen |
| **Diagramme und Grafiken** | Mermaid-Diagramme, in einem Codeblock (Markdown) oder `<pre class="mermaid">` (HTML), werden in der Seite an ihrer Stelle gezeichnet: Flussdiagramme, Sequenz-, Klassen-, Zustands-, ER-, Gantt-Diagramme, Mindmaps, Kreis-, Balken- und Liniendiagramme. Ein Klick öffnet den Quelltext zum Bearbeiten. Ein Diagramm, das sich nicht zeichnen lässt, nennt den Grund und bleibt Text |
| **Gleichungen** | TeX-Formeln im Stil von KaTeX, nativ mit echten Mathematikschriften gezeichnet, im Text und abgesetzt: Brüche, Wurzeln, Summen, Integrale, Matrizen, Fallunterscheidungen, Akzente, mit einer Galerie als Ausgangspunkt |
| **Bilder und Dateien** | Legen Sie eine Datei auf der Seite ab: Sie wird in den Seitenordner kopiert oder dort verlinkt, wo sie liegt, und die App fragt, welches davon |
| **Farben** | Neun Farben für Notizbücher, Abschnittsgruppen und Abschnitte, im Ordner gespeichert |
| **Designs** | 14 Designs, hell und dunkel in sieben Akzenten, mit Kontrast, der durch einen Test garantiert ist; ein Umschalter für Sonne und Mond |
| **Suche** | Suche über alle Seiten aller Notizbücher, mit Auszügen |
| **Menüband** | Start, Einfügen und Ansicht, mit einem Register Quelle, das zusammen mit der Seitenquelltext-Ansicht erscheint; eine Dateiansicht für ganze Notizbücher |
| **Sicherheit** | Automatisches Speichern über eine temporäre Datei und ein Umbenennen; eine Prüfung der Ordnerregeln; jeder Befehl mit ungültigen Parametern getestet |
| **Agenten** | Ein MCP-Server über Standardein- und -ausgabe: Baum, Suche, Lesen und Schreiben von Seiten, Anlegen von Notizbüchern, Ausführen beliebiger Befehle; mit geöffnetem Fenster sieht er auch, was Sie sehen |
| **Import** | `notecraft-cli import onenote` wandelt einen Ordner mit `.one`-Abschnittsdateien, die die Office-Notizen-App unter Windows schreibt, in Notizbücher, Abschnitte, Seiten und Unterseiten um, in einem der beiden Seitenformate, mit Bildern, Anhängen, Handschrift und Zeichnungen. Kennwortgeschützte Abschnitte werden noch nicht gelesen |

Der ehrliche Stand steht in [docs/feature-parity.md](docs/feature-parity.md) (Funktion für Funktion im Vergleich zu der App, von der
die meisten Leute wechseln) und in [docs/gaps.md](docs/gaps.md) (was fehlt oder nicht belegt ist).

## Schnellstart

Sie brauchen [Rust](https://rustup.rs).

```sh
cargo run --release -p notecraft                      # die App, unter ~/Documents/NoteCraft
cargo run --release -p notecraft -- --notebooks ./my-notebooks
```

Probieren Sie es mit Beispielnotizbüchern aus, ohne Ihre eigenen anzufassen:

```sh
cargo run -p notecraft-cli -- --notebooks ./demo sample
cargo run --release -p notecraft -- --notebooks ./demo --expand-all
```

Um das Willkommens-Demonotizbuch aus den erzeugten Veröffentlichungsdateien auszuprobieren, kopieren Sie zuerst ein Format in den
von git ignorierten Ordner `./my-notebooks`. Die Kopieraufgabe schreibt nie nach `docs/demo/DemoNotebook`:

```sh
cargo xtask demo-copy html
cargo run -p notecraft -- --notebooks ./my-notebooks --expand-all
```

Für die CMGFM-Version verwenden Sie `cargo xtask demo-copy cmgfm`. `cargo xtask demo` baut die offizielle Demo neu und ersetzt danach die HTML-Arbeitskopie durch sie; Änderungen an dieser Kopie gehen dabei verloren. Um die Kopie ohne Neubau gezielt zu ersetzen, verwenden Sie `cargo xtask demo-copy html --replace`; auch das verwirft Änderungen an dieser Kopie.

## Wie Ihre Notizen gespeichert werden

```text
Notes/                        der Notizbuch-Ordner
  my-notebook/                Notizbuch         _node.toml
    work/                     Abschnittsgruppe  _node.toml
      projects/               Abschnitt         _node.toml
        project-x/            Seite             index.html + assets/
          index.html
          assets/diagram.png
          meeting-notes/      Unterseite        index.md + assets/
    ideas/                    Abschnitt         _node.toml (format = "cmgfm")
      format-ideas/
        index.md
```

Eine Seite trägt ihre eigenen Metadaten (Titel, ID, Reihenfolge, Erstellungs- und Änderungsdatum) im Front Matter oder in `<meta>`-Tags,
sodass sie auch nach dem Kopieren, Verschieben oder Synchronisieren eine Seite bleibt. Die Regeln, bis hin zur Namenslänge und zu Konfliktkopien,
stehen in [docs/folder-format.md](docs/folder-format.md).

## Für Agenten und Skripte

Jede für Benutzer sichtbare Aktion ist ein Befehl mit einer Kennung, und jede Oberfläche führt dieselben Befehle aus:

```sh
notecraft-cli commands                                  # jeder Befehl und seine Parameter
notecraft-cli run notebook.create name=Work
notecraft-cli run node.create parent=work kind=page title="First page"
notecraft-cli tree
notecraft-cli search "quarterly"
notecraft-cli check work
```

Das laufende Fenster lässt sich über einen Port auf der lokalen Schleife steuern. So entstehen die Bilder oben und so arbeiten die Oberflächentests:

```sh
notecraft --control 0        # gibt nichts aus; Port und Schlüssel stehen in control-key.local-PORT
```

Es spricht JSON-Zeilen: `engine.execute`, `ui.open`, `ui.caret`, `ui.click`, `ui.key`, `ui.text`,
`ui.theme`, `ui.screenshot`, `ui.inspect`. Siehe [docs/control-protocol.md](docs/control-protocol.md)
und die Befehlsliste in [docs/commands.md](docs/commands.md), die ein Test mit dem Code abgleicht.

Ein Assistent erreicht dieselben Befehle über das **Model Context Protocol** auf Standardein- und -ausgabe:

```sh
notecraft-cli mcp                  # der Notizbuch-Ordner, ohne laufendes Fenster
notecraft-cli mcp --connect 54321  # ein laufendes Fenster, damit er sieht, was Sie sehen
```

Werkzeuge für Baum, Suche, Lesen und Schreiben von Seiten, das Anlegen von Notizbüchern und Knoten, das Prüfen eines Notizbuchs und das Ausführen
beliebiger Befehle über ihre Kennung; Ressourcen für den Baum, die Befehle und jede Seite. Löschen ist kein eigenes Werkzeug.
Es läuft nur über stdio: kein Netzwerk, kein Konto, nichts wird hochgeladen. Siehe [docs/mcp.md](docs/mcp.md).

## Architektur

Ein Cargo-Arbeitsbereich in Schichten. `cargo xtask layers` stellt sicher, dass eine Crate nur von tieferen Schichten abhängt,
und dass nichts unterhalb der Oberflächenschicht egui kennt.

| Schicht | Crate | Aufgabe |
|---|---|---|
| L0 | `notecraft-model` | Knotenarten, Seitenformate, Schlagwörter, Namensregeln, IDs, Zeit |
| L1 | `notecraft-formats` | HTML und CommonMark: Front Matter, Zerlegung in Blöcke, Zurückschreiben der Blöcke |
| L1 | `notecraft-math` | TeX-Formeln, gesetzt als Zeichenelemente (RaTeX, mit einer eigenen kleinen Engine als Rückfallebene) |
| L1 | `notecraft-onenote` | Liest `.one`-Abschnittsdateien: den Revisionsspeicher und seine Objekte |
| L2 | `notecraft-store` | Notizbücher als Ordner: der Baum, Seiten, Anhänge, Einstellungen, Suche, Prüfer |
| L4 | `notecraft-engine` | Die Sitzung und das Befehlsregister |
| L6 | `notecraft-ui-egui` | Das Fenster: Baum, Menüband, die Seite und wie darauf geschrieben wird, Designs |
| apps | `notecraft`, `notecraft-cli` | Das Desktop-Fenster und die Befehlszeile |
| tools | `xtask` | `cargo xtask ci` und Verwandtes |

Mehr dazu in [docs/architecture.md](docs/architecture.md). Anleitungen zur Nutzung stehen in
[docs/how-to](docs/how-to): ein Notizbuch anlegen, eine Seite schreiben, eine Zeile markieren, Bilder hinzufügen, synchronisieren,
das Seitenformat wählen, anpassen, per Skript steuern und Ihre Notizen mit dem Importer übernehmen.

## Wie getestet wird

```sh
cargo xtask ci     # fmt, clippy -D warnings, alle Tests, Schichten, Ressourcen, Links, Textstil
```

292 Tests. Die interessantesten:

- **Gepaarte Pixeltests.** Jedes Symbol wird von der App und von einer unabhängigen Referenz im selben Lauf gezeichnet und Pixel für Pixel verglichen,
  mit Negativkontrollen, die fehlschlagen müssen. Es werden keine Referenzbilder abgelegt, daher muss auf keinem anderen Rechner etwas neu erzeugt werden.
- **Ein echtes Fenster, ohne Anzeige gesteuert.** Die Oberflächentests öffnen das Fenster außerhalb des Bildschirms, klicken, tippen und lesen
  die Seite über den Steuerkanal zurück.
- **Kontrast.** Jede Text- und Akzentfarbe in allen 14 Designs wird gegen ihren Hintergrund geprüft.
- **Feindliche Eingaben.** Jeder Befehl läuft mit leeren, sehr großen, Pfadsprung- und absoluten Pfad-Parametern; die Leser für Markdown, HTML, TeX und `.one`
  werden mit Datenmüll gefüttert. Nichts darf abstürzen.
- **Hin- und Rückweg.** Was der Blockschreiber schreibt, liest der Parser für beide Seitenformate unverändert zurück, sodass ein Bearbeiten einer Seite
  ihren Inhalt nicht unbemerkt verändern kann.
- **Der MCP-Server über eine Pipe.** Eine vollständige Unterhaltung, von `initialize` bis zu einem angelegten, beschriebenen, durchsuchten und geprüften Notizbuch,
  läuft über dieselbe stdio-Schleife, die ein Client benutzen würde.

[docs/testing.md](docs/testing.md) beschreibt die Methode, die den Schwesteranwendungen von Craft folgt.

## Downloads

Die [neueste Version](https://github.com/AlienTechSoftware/notecraft/releases/latest) listet die Builds unten auf, und
[alle Versionen](https://github.com/AlienTechSoftware/notecraft/releases) bewahren die früheren Versionen und ihre Hinweise.
`<ver>` in einem Dateinamen ist die Versionsnummer, und `SHA256SUMS.txt` enthält eine Prüfsumme für jede Datei.

| Build | Installationsprogramm | Portabel |
|---|---|---|
| Windows x64 (64-Bit Intel und AMD) | `notecraft-<ver>-windows-x64.msi` | `notecraft-<ver>-windows-x64-portable.zip` |
| Linux x64 (glibc, 64-Bit Intel und AMD) | - | `notecraft-<ver>-linux-x86_64.tar.gz` |
| FreeBSD x86_64 (FreeBSD 15.1 oder neuer, 64-Bit Intel und AMD) | - | `notecraft-<ver>-freebsd-x86_64.tar.gz` |
| Android (64-Bit ARM, Android 8 oder neuer) | `notecraft-<ver>-android-arm64.apk` | - |

![Getestet unter FreeBSD, NoteCraft 0.0.25](docs/images/freebsd-0.0.25.png)
*Getestet unter FreeBSD, NoteCraft 0.0.25*

Die Builds für Windows x64, Linux x64 und FreeBSD x86_64 sind verfügbar. Für macOS siehe den [Schnellstart](#schnellstart),
um aus dem Quelltext zu bauen.

**Die Builds sind noch nicht codesigniert.** Windows SmartScreen kann 'Windows hat Ihren PC geschützt' anzeigen.
Wählen Sie Weitere Informationen und dann Trotzdem ausführen. Prüfen Sie den Download mit `SHA256SUMS.txt`, und bei einer auf GitHub
gebauten Version mit deren Build-Nachweis:
`gh attestation verify <file> --repo AlienTechSoftware/notecraft`.

Die MSI installiert das Programm in Programme und braucht Administratorrechte. Ihr separater Einrichtungshelfer legt beim ersten Start das optionale
Demonotizbuch im üblichen Notizbuch-Ordner ab (standardmäßig Dokumente); die App selbst öffnet nur Notizbuch-Ordner. Im portablen ZIP starten Sie
`notecraft-setup.exe` für denselben Einrichtungsablauf oder `notecraft.exe`, um ohne Einrichtung zu starten. Benutzernotizbücher bleiben normale Ordner,
und die Deinstallation lässt sie stehen.

Für das Linux-tar-Archiv entpacken Sie es und führen `usr/bin/notecraft` (die App) oder `usr/bin/notecraft-cli` (die Kommandozeile) aus dem entpackten Paket aus. Das Archiv enthält keinen Einrichtungsassistenten.
Debian-Pakete und das AppImage starten den Helfer über ihren Anwendungseintrag.

Unter FreeBSD 15.1 oder neuer entpacken Sie das Archiv aus einer Root-Shell nach `/usr/local`. Verwenden Sie den Namen der heruntergeladenen Datei, zum Beispiel:

```sh
tar -xzf notecraft-0.0.25-freebsd-x86_64.tar.gz --strip-components 1 -C /usr/local
```

Der Loader von FreeBSD 14.5 kann diesen Build nicht starten, weil ihm die nötige `setgroups`-Symbolversion fehlt.

Das Android-APK ist neu und noch nicht auf einem Telefon geprüft; [android/README.md](android/README.md) erklärt die Funktionsweise,
und [docs/gaps.md](docs/gaps.md) nennt, was es noch nicht kann. Erlauben Sie Installationen aus Ihrem Browser oder Dateimanager, um es zu installieren.
Seine Notizbücher liegen im eigenen Speicher der App, den Android mit der App entfernt. Auf dem Telefon zeigt das Fenster die Notizbücher oder die Seite, jeweils eins.

Jede Version ist ein Alpha-Stand. Nächtliche Builds werden auf GitHub als neueste markiert. [docs/releasing.md](docs/releasing.md) beschreibt
die Versionsnummern und wie eine Version gebaut wird.

## Protokolle

Die Desktop-App schreibt `notecraft.log` neben ihre Einstellungen: unter Windows `%APPDATA%\NoteCraft\`. Ein Start aus dem Startmenü hat kein Terminal,
daher ist diese Datei das, was Sie einem Fehlerbericht beilegen sollten. Sie protokolliert den Start (Version, Ordner), das Öffnen und Schließen des Fensters,
Warnungen und Fehler der Grafik- und Fensterbibliotheken sowie jeden Absturz mit Stack-Trace. Seitentext wird absichtlich nicht protokolliert, aber eine Absturzmeldung
kann nennen, was der Code gerade verarbeitete. Prüfen Sie sie deshalb, bevor Sie sie teilen. Ein Protokoll über 1 MB wird nach `notecraft.log.old` verschoben.
`notecraft --version` und `notecraft-cli --version` zeigen die Version an und schreiben keine Datei.

## Status und was fehlt

NoteCraft ist **Alpha**, Version 0.0.33. Es ist kein fertiges Produkt: Es läuft und ist getestet, ist aber nicht fertig, wurde kaum genutzt,
und ein Notizbuch, das Ihnen wichtig ist, sollte eine Sicherung haben. Das Ordnerformat kann sich vor Version 0.1 noch ändern.
Die anderen Craft-Apps beschreiben sich genauso. Es fehlt:

- Gebaut und ausgeführt auf **Windows und Linux**. Der Code vermeidet Betriebssystemfunktionen, aber macOS ist nicht getestet.
- **Rechts-nach-links-Text ist halb fertig.** Arabisch und Hebräisch werden gezeichnet, und eine Seite, eine Zeile oder ein Abschnitt kann eine Richtung haben.
  Eine Zeile, die beide Richtungen mischt, wird noch in einer Reihenfolge gezeichnet, und das Fenster ist nicht gespiegelt. Gemessen, nicht angenommen; die Schritte stehen in der Roadmap.
- Der Cursor gehört egui, daher gibt es **keine Auswahl über Blöcke hinweg**.
- **Der Import** ist vorerst nur über die Befehlszeile möglich und liest keine Schlagwörter und keine kennwortgeschützten Abschnitte.
- **Mermaid-Diagramme** werden auf der Seite gezeichnet, und ein Klick öffnet den Quelltext. Sie werden von einem jungen, auf eine Version festgelegten Renderer gezeichnet, und ein sehr großes wird abgelehnt.
- Die Koala-Grafik hat der Eigentümer mit einem lizenzierten Windows Copilot erzeugt (Angabe des Eigentümers); sie ist von der Lizenz unten nicht abgedeckt. Siehe [ATTRIBUTION.md](ATTRIBUTION.md).

**Versionen.** Die Version auf `main` ist 0.0.33. Ein nächtlicher Build vergibt an jedem Tag mit neuer Arbeit die nächste Patch-Nummer. Prüfen Sie daher
[Releases](https://github.com/AlienTechSoftware/notecraft/releases) auf den neuesten Build; jede andere Änderung braucht die Zustimmung des Eigentümers. NoteCraft folgt der Versionierung der Craft-Apps:
`MAJOR.MINOR.PATCH`, weiterhin 0.x, Tags wie `v0.1.0`, und ein Bindestrich wie in `0.2.0-rc.1` für eine Vorabversion. Eine Minor-Version fügt Funktionen hinzu,
eine Patch-Version behebt nur Fehler oder baut neu. Das haben wir aus den öffentlichen Tags und Veröffentlichungsleitfäden der Craft-Apps übernommen, nicht aus einer schriftlichen Regel. Nächtliche Builds sind gewöhnliche GitHub-Versionen, die als neueste markiert sind. Siehe [docs/releasing.md](docs/releasing.md).

In [ROADMAP.md](ROADMAP.md) steht die Reihenfolge der Arbeit; [docs/gaps.md](docs/gaps.md) ist die vollständige Liste.

## Sponsoren

<a href="https://github.com/sponsors/AlienTechSoftware"><img src="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/sponsor-button.svg" alt="Sponsern" height="32"></a>

[![GitHub Sponsors](https://img.shields.io/github/sponsors/AlienTechSoftware)](https://github.com/sponsors/AlienTechSoftware)

NoteCraft wird von AlienTech Software finanziert.

<a href="https://alientech.software/"><img src="https://alientech.software/assets/alientech-software-badge.png" alt="AlienTech Software" height="40"></a>

## Erwähnungen

NoteCraft ist bei [I Did My Own](https://idmo.app/p/notecraft) als Open-Source-Alternative zu OneNote gelistet.

[![I did my own OneNote](https://idmo.app/badge/notecraft)](https://idmo.app/p/notecraft)

## Danksagungen und Lizenz

Interesse am Mitmachen? Beginnen Sie mit dem [Leitfaden für Mitwirkende](CONTRIBUTING.md), lesen Sie dann
[`AGENTS.md`](AGENTS.md) zu den Projektfähigkeiten und [`README_DEV.md`](README_DEV.md) zum Entwicklungsablauf.

NoteCraft ist ein Clean-Room-Projekt. Der `.one`-Leser wurde aus den veröffentlichten Spezifikationen von Microsoft
([MS-ONESTORE] und [MS-ONE]) und durch die Nutzung der App, die diese Dateien schreibt, gebaut, nie aus deren Code oder Ressourcen.
Die Notizen zur Arbeit am Format stehen in [docs/research](docs/research).

Die Symbole im Fenster werden im Code gezeichnet; es gibt keine Symboldateien. Die Schriften sind die, die [egui](https://github.com/emilk/egui) mitbringt.
Alles in `assets/` und `docs/images/` hat eine Zeile in [ATTRIBUTION.md](ATTRIBUTION.md), die die Herkunft angibt,
und eine Prüfung lässt den Build fehlschlagen, wenn eine Zeile fehlt.

NoteCraft steht unter der Doppellizenz [MIT](LICENSE-MIT) oder [Apache-2.0](LICENSE-APACHE), nach Wahl, wie die Schwester-Apps von Craft.
Urheberrecht (c) 2026 AlienTech Software und die Mitwirkenden von NoteCraft; die erforderlichen Hinweise stehen in [NOTICE](NOTICE).
Die Koala-Grafik ist davon nicht erfasst: Der Eigentümer hat sie mit einem lizenzierten KI-Werkzeug erzeugt, siehe [ATTRIBUTION.md](ATTRIBUTION.md).
