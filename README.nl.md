<p align="center">
  <a href="README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.zh.md">中文</a> · <a href="README.ru.md">Русский</a> · <a href="README.ja.md">日本語</a> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <a href="README.ar.md">العربية</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ko.md">한국어</a> · <b>Nederlands</b> · <a href="README.tr.md">Türkçe</a> · <a href="README.fa.md">فارسی</a> · <a href="README.he.md">עברית</a> · <a href="README.ur.md">اردو</a>
</p>


<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/notecraft-social-dark.png">
    <img alt="NoteCraft. Een schone herbouw van OneNote voor lokale bestanden en synchronisatie op jouw voorwaarden." src="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/notecraft-social-light.png" width="100%">
  </picture>
</p>

<p align="center">
  <sub>Doe mee in de <a href="https://discord.gg/KZfCj8SDr">NoteCraft Discord</a>. NoteCraft is een onafhankelijk open-sourceproject van een derde partij. Het is niet gelieerd aan, goedgekeurd door of gesponsord door ArtCraft, <a href="https://getartcraft.com/">getartcraft.com</a> of hun <a href="https://discord.com/invite/artcraft">ArtCraft Discord</a>.</sub>
</p>

<p align="center">
  <b>Een schone herbouw van OneNote voor lokale bestanden en synchronisatie op jouw voorwaarden.</b>
</p>

<p align="center">
  NoteCraft is een open-source, schoon opnieuw gebouwde versie van de OneNote-notitieboekervaring. Het bewaart notitieboeken, secties, pagina's, afbeeldingen en bijlagen als gewone mappen en bestanden op je apparaat. Jij kiest hoe je ze synchroniseert en back-upt, met tools die je al vertrouwt, zonder NoteCraft-server of -account.
</p>

<p align="center">
  <a href="https://notecraft.cloud/"><img src="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/try-notecraft-badge.png" alt="Probeer NoteCraft!" height="40"></a>
  <br>
</p>

<p align="center">
  <a href="https://github.com/AlienTechSoftware/notecraft/actions/workflows/ci.yml"><img alt="CI-status op main" src="https://github.com/AlienTechSoftware/notecraft/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="https://github.com/AlienTechSoftware/notecraft/releases/latest"><img alt="Laatste release, gelezen van GitHub" src="https://img.shields.io/github/v/release/AlienTechSoftware/notecraft?style=flat-square&color=3b5bdb&label=latest%20release"></a>
  <a href="docs/coverage.json"><img alt="Regeldekking op Windows, uit docs/coverage.json" src="https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fraw.githubusercontent.com%2FAlienTechSoftware%2Fnotecraft%2Fmain%2Fdocs%2Fcoverage.json&query=%24.badges.windows&label=coverage%20%C2%B7%20windows&color=2f9e44&style=flat-square&cb=2"></a>
  <a href="docs/coverage.json"><img alt="Regeldekking op Linux, uit docs/coverage.json" src="https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fraw.githubusercontent.com%2FAlienTechSoftware%2Fnotecraft%2Fmain%2Fdocs%2Fcoverage.json&query=%24.badges.linux&label=coverage%20%C2%B7%20linux&color=2f9e44&style=flat-square&cb=2"></a>
  <img alt="Geschreven in Rust" src="https://img.shields.io/badge/written%20in-Rust-2b47b5?style=flat-square&logo=rust&logoColor=white">
  <img alt="Draait op Windows en Linux" src="https://img.shields.io/badge/runs%20on-Windows%20%26%20Linux-3b5bdb?style=flat-square">
  <img alt="Gelicentieerd onder MIT of Apache-2.0, naar keuze" src="https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-3b5bdb?style=flat-square">
  <img alt="Aan te sturen vanaf een opdrachtregel, een besturingskanaal en een MCP-server" src="https://img.shields.io/badge/agents-CLI%20%C2%B7%20control%20channel%20%C2%B7%20MCP-3b5bdb?style=flat-square">
</p>

<p align="center">
  <img src="docs/images/hero.png" alt="NoteCraft met een paarse titelbalk bovenaan, met de werkbalk voor snelle toegang, de paginatitel en de tabbladnamen, en het tabblad Start van het lint open. Links toont een boom twee notitieboeken: een blauw 'Mijn notitieboek' met een oranje sectiegroep 'Werk', en een blauwgroene sectie 'Ideeën'. De geselecteerde pagina 'Ideeën over opmaak' begint met de titel, gevolgd door een checklist met aangevinkte vakjes, een genummerde lijst, een citaat, een tabel en een vergelijking. De opmaak en opslagstatus staan in de statusbalk." width="100%">
  <br><sub><b>De voorbeeldnotitieboeken.</b> Het lint, gekleurde notitieboeken en secties, en een pagina geschreven in het lettertype waarin hij gelezen wordt.</sub>
</p>

<p align="center">
  <a href="#rondleiding">Rondleiding</a> ·
  <a href="#waarom-notecraft">Waarom NoteCraft</a> ·
  <a href="#wat-werkt-vandaag">Wat werkt vandaag</a> ·
  <a href="#snelstart">Snelstart</a> ·
  <a href="#downloads">Downloads</a> ·
  <a href="#hoe-je-notities-worden-opgeslagen">Hoe je notities worden opgeslagen</a> ·
  <a href="docs/how-to">Handleidingen</a> ·
  <a href="#voor-agents-en-scripts">Voor agents en scripts</a> ·
  <a href="#architectuur">Architectuur</a> ·
  <a href="#hoe-het-wordt-getest">Hoe het wordt getest</a> ·
  <a href="#status-en-wat-er-ontbreekt">Status</a> ·
  <a href="#dankbetuigingen-en-licentie">Dankbetuigingen en licentie</a>
</p>

## Rondleiding

Optioneel lokaal dicteren is beschikbaar met `cargo build -p notecraft --features voice`.
Gebruik je eigen whisper-cli en model, controleer de transcriptie en voeg hem daarna in met de gewone Ongedaan maken en automatisch opslaan.
Zie [instelling en beperkingen van dicteren](docs/how-to/dictate.md).
De functie staat standaard uit. Hardware, model en spraakacceptatie op Windows en macOS zijn nog niet geverifieerd.

Elke afbeelding hieronder is NoteCraft zelf, buiten het scherm getekend door de eigen testomgeving (`cargo xtask screenshots`), geen mock-up.

<table>
<tr>
<td width="50%" valign="top"><img src="docs/images/ribbon-home.png" alt="Het tabblad Start van het lint, met de groepen Klembord, Basistekst, Stijlen, Labels, E-mail en Vergaderingen; het stijlenvak toont Kop 1 en Kop 2 en het labelvak toont Te doen en Belangrijk" width="100%"><p align="center"><sub><b>Start.</b> Een lint in Office-stijl: groepen, galerijen voor stijlen en labels, en besturingselementen die nog niet zijn gebouwd, zeggen dat.</sub></p></td>
<td width="50%" valign="top"><img src="docs/images/tags.png" alt="Een pagina genaamd Reis met twee to-dovakjes, één aangevinkt, en vijf gelabelde regels: een ster voor Belangrijk, een vraagteken, een gloeilamp voor Idee, een telefoon en een wereldbol" width="100%"><p align="center"><sub><b>Labels.</b> Te doen, Belangrijk, Vraag, Idee en de rest, als gewone tekst in de pagina geschreven en getekend als de tekens die je al kent.</sub></p></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/images/equations.png" alt="Een pagina met vergelijkingen: een inline breuk en vierkantswortel die met de tekst meelopen, en twee losstaande vergelijkingen, de abc-formule en een som met een integraal, getekend in een gekleurd vak" width="100%"><p align="center"><sub><b>Vergelijkingen.</b> Een subset van TeX, native getekend: breuken, wortels, sommen, integralen en meegroeiende haakjes.</sub></p></td>
<td width="50%" valign="top"><img src="docs/images/dark-default.png" alt="Hetzelfde venster in het standaard donkere thema: donkere vlakken, lichte tekst en paarse accenten" width="100%"><p align="center"><sub><b>14 thema's.</b> Licht en donker, elk met zeven accenten; elke kleur wordt door een test op contrast gecontroleerd.</sub></p></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/images/file-screen.png" alt="Het bestandsscherm met twee notitieboeken met gekleurde omslagen, de map van elk notitieboek, een knop Map openen en een opmerking dat online notitieboeken nog niet zijn gebouwd" width="100%"><p align="center"><sub><b>Bestand.</b> Je notitieboeken en waar ze op de schijf staan. Wat niet gebouwd is, wordt gezegd in plaats van verborgen.</sub></p></td>
<td width="50%" valign="top"><img src="docs/images/html-page.png" alt="Een HTML-pagina zoals hij gelezen wordt: een kop, vetgedrukte en cursieve tekst, een link, een opsommingslijst, een to-do-regel, een tabel, een citaat, een inline vergelijking en een Mermaid-diagram getekend als verbonden vakken. De navigatie toont geneste subpagina's." width="100%"><p align="center"><sub><b>Beide formaten.</b> Een pagina is HTML of CommonMark; dezelfde editor, dezelfde look, en het bestand houdt zijn eigen formaat.</sub></p></td>
</tr>
<tr>
<td colspan="2" valign="top"><img src="docs/images/page-source.png" alt="De bronweergave van de pagina: links een lijst met de bestanden van de pagina, index.md en assets/koala.png, en rechts het hele paginabestand als tekst, met de kop met id, titel, volgorde en datums boven de Markdown-tekst" width="100%"><p align="center"><sub><b>Binnenin een pagina.</b> De bestanden die een pagina bezit, en wat er in elk staat: het volledige paginabestand, kop en tekst, om te lezen en te bewerken.</sub></p></td>
</tr>
<tr>
<td colspan="2" valign="top"><img src="docs/images/diagrams.png" alt="Een pagina met twee Mermaid-diagrammen die getekend zijn waar ze staan: een cirkeldiagram van pagina's per formaat, en een staaf- en lijndiagram van pagina's per maand, in de kleuren van het thema" width="100%"><p align="center"><sub><b>Diagrammen en grafieken.</b> Mermaid-broncode in de pagina, getekend waar hij staat; klik erop om te bewerken: stroomdiagrammen, sequentiediagrammen, cirkel-, staaf- en lijndiagrammen, en meer.</sub></p></td>
</tr>
</table>

## Waarom NoteCraft

- **Je notities zijn bestanden.** Een notitieboek is een map. Een pagina is een `index.html` of `index.md` met zijn afbeeldingen ernaast.
  Open ze in elke editor, zoek erin, zet ze in git, of verwijder de app.
- **Je kunt naar binnen kijken.** Een OneNote-sectie is één binair bestand, en een teksteditor toont daar alleen ruis.
  De bronweergave van een pagina in NoteCraft somt elk bestand op dat een pagina bezit en toont wat er in elk staat: de paginatekst met zijn kop,
  de tekening, de afbeeldingen, zodat je kunt nagaan wat je notities bevatten zonder iemand op zijn woord te geloven.
  Zie [In een pagina kijken](docs/how-to/look-inside-a-page.md).
- **Synchronisatie is van jou.** Zet een notitieboek in de map die OneDrive, Google Drive, Dropbox, kDrive, Nextcloud, ownCloud, Syncthing of iCloud al bewaakt. Op Windows, macOS en Linux vinden Bestand > Nieuw en Bestand > Openen de mappen van OneDrive, Google Drive, Dropbox, kDrive, Nextcloud, ownCloud en iCloud voor je. Een map die niet gevonden wordt, zoals die van Syncthing of een map die een sync-app op Android bijhoudt, open je met Bladeren. Er is geen NoteCraft-server en geen account.
- **Geen diepte-limiet.** Notitie-apps beperken subpagina's meestal tot één of drie niveaus, omdat hun bestandsformaat dat zo voorschrijft.
  Hier is een pagina een map, dus pagina's kunnen zo diep genest worden als je wilt.
- **Vertrouwd.** Het lint in Office-stijl, het bestandsscherm, gekleurde notitieboeken en secties, labels, to-dovakjes en een pagina waarop je direct schrijft. Niets nieuws te leren.
- **Snel en klein.** Een enkel Rust-programma dat via [egui](https://github.com/emilk/egui) op de GPU draait.
  Geen Electron, geen browserengine, geen database.
- **Te scripten.** Elke actie is een opdracht met een id, gedeeld door het venster, een opdrachtregel, een besturingskanaal op de loopback en een MCP-server,
  zodat een assistent je notities kan gebruiken zonder cloudaccount.
- **Eerlijk.** Alles wat niet af is, staat in [docs/gaps.md](docs/gaps.md) en [ROADMAP.md](ROADMAP.md).
  De app zegt "nog niet gebouwd" waar dat zo is.

## Wat werkt vandaag

| Gebied | Wat je krijgt |
|---|---|
| **Structuur** | Notitieboeken, sectiegroepen, secties en pagina's als mappen; subpagina's tot elke diepte; uitklappen en inklappen op elk niveau; een nieuw notitieboek begint met een sectie en een pagina, zoals je verwacht |
| **Schrijven** | Schrijf direct op de pagina in de definitieve vorm: koppen, vet, cursief, links, citaten, lijsten. Enter splitst de regel bij de cursor, Tab laat een lijstitem inspringen, Backspace voegt regels samen |
| **Twee formaten** | HTML (standaard) en CommonMark + GFM, per pagina, sectie, notitieboek of globaal gekozen; het bestand houdt zijn formaat bij bewerken |
| **Containers** | Een pagina is een vel met vakken, geen enkele kolom: verplaats een vak via de balk bovenaan, verander het formaat via de rechterrand; selecteer een vak als geheel om het te knippen, kopiëren of verwijderen; elk vak is een element in de tekst van de pagina zelf |
| **Bronweergave van pagina** | De knop `< >` opent de map van de pagina: links elk bestand dat de pagina bezit, rechts het bestand dat je kiest. Het paginabestand toont zijn kop (id, titel, datums) boven de tekst, die je kunt bewerken; de SVG van een tekening verschijnt als tekst, afbeeldingen als afbeeldingen, en een bestand dat de pagina niet gebruikt, wordt aangemerkt |
| **Rechts naar links** | Arabisch, Hebreeuws en andere talen worden getekend, met een richting voor de pagina, de regel of het stuk, opgeslagen in de tekst zelf zodat die meereist. Gemengde regels worden nog niet opnieuw geordend |
| **Labels** | Te doen, Belangrijk, Vraag, Onthouden, Definitie, Markeren, Contact, Adres, Telefoon, Website, Idee, Kritiek: opgeslagen als gewone tekst in de pagina, getekend als de tekens die je kent |
| **Diagrammen en grafieken** | Mermaid-diagrammen, in een omheind blok (Markdown) of `<pre class="mermaid">` (HTML), getekend in de pagina waar ze staan: stroomdiagrammen, sequentie-, klasse-, toestands-, ER-, Gantt-diagrammen, mindmaps, cirkel-, staaf- en lijndiagrammen. Klik om de bron te bewerken. Een diagram dat niet getekend kan worden, zegt waarom en blijft tekst |
| **Vergelijkingen** | TeX-formules in KaTeX-stijl, native getekend in echte wiskundige lettertypen, inline en in een eigen regel: breuken, wortels, sommen, integralen, matrices, gevallen, accenten, met een galerij om mee te beginnen |
| **Afbeeldingen en bestanden** | Zet een bestand op de pagina: kopieer het naar de map van de pagina of koppel het op zijn plek, en de app vraagt welke van de twee |
| **Kleuren** | Negen kleuren voor notitieboeken, sectiegroepen en secties, opgeslagen in de map |
| **Thema's** | 14 thema's, licht en donker in zeven accenten, met contrast dat door een test wordt gegarandeerd; een zon- en maanschakelaar |
| **Zoeken** | Zoeken in elke pagina van elk notitieboek, met fragmenten |
| **Lint** | Start, Invoegen en Beeld, met een tabblad Bron dat verschijnt met de bronweergave van de pagina; een bestandsscherm voor hele notitieboeken |
| **Veiligheid** | Automatisch opslaan via een tijdelijk bestand en een hernoeming; een controle van de mapregels; elke opdracht getest met ongeldige parameters |
| **Agents** | Een MCP-server op standaardinvoer en -uitvoer: de boom, zoeken, pagina's lezen en schrijven, notitieboeken maken, elke opdracht uitvoeren; met het venster open ziet hij ook wat jij ziet |
| **Importeren** | `notecraft-cli import onenote` zet een map met `.one`-sectiebestanden, die de Office-notitie-app op Windows schrijft, om in notitieboeken, secties, pagina's en subpagina's in beide paginaformaten, met afbeeldingen, bijlagen, handschrift en tekeningen. Met wachtwoord beveiligde secties worden nog niet gelezen |

Het eerlijke beeld staat in [docs/feature-parity.md](docs/feature-parity.md) (functie voor functie tegenover de app waar de meeste mensen vandaan komen)
en [docs/gaps.md](docs/gaps.md) (wat ontbreekt of niet bewezen is).

## Snelstart

Je hebt [Rust](https://rustup.rs) nodig.

```sh
cargo run --release -p notecraft                      # de app, op ~/Documents/NoteCraft
cargo run --release -p notecraft -- --notebooks ./my-notebooks
```

Probeer het op voorbeeldnotitieboeken zonder de jouwe aan te raken:

```sh
cargo run -p notecraft-cli -- --notebooks ./demo sample
cargo run --release -p notecraft -- --notebooks ./demo --expand-all
```

Om het welkomst-demonotitieboek uit de gegenereerde releasebestanden te proberen, kopieer je eerst één formaat naar de map `./my-notebooks`, die git negeert. De kopieertaak schrijft nooit naar `docs/demo/DemoNotebook`:

```sh
cargo xtask demo-copy html
cargo run -p notecraft -- --notebooks ./my-notebooks --expand-all
```

Gebruik `cargo xtask demo-copy cmgfm` voor de CMGFM-versie. `cargo xtask demo` bouwt de officiële demo opnieuw en vervangt daarna de HTML-werkkopie door die versie, dus wijzigingen in die kopie gaan verloren. Om de kopie bewust te vervangen zonder opnieuw te bouwen, gebruik je `cargo xtask demo-copy html --replace`; dat verwijdert ook de wijzigingen in die kopie.

## Hoe je notities worden opgeslagen

```text
Notes/                        de map met notitieboeken
  my-notebook/                notitieboek       _node.toml
    work/                     sectiegroep       _node.toml
      projects/               sectie            _node.toml
        project-x/            pagina            index.html + assets/
          index.html
          assets/diagram.png
          meeting-notes/      subpagina         index.md + assets/
    ideas/                    sectie            _node.toml (format = "cmgfm")
      format-ideas/
        index.md
```

Een pagina draagt zijn eigen metagegevens (titel, id, volgorde, aanmaak- en wijzigingsdatum) in de front matter of in `<meta>`-tags, zodat hij na kopiëren, verplaatsen of synchroniseren een pagina blijft. De regels, tot en met naamlengte en conflictkopieën, staan in [docs/folder-format.md](docs/folder-format.md).

## Voor agents en scripts

Elke actie die de gebruiker ziet, is een opdracht met een id, en elke frontend voert dezelfde opdrachten uit:

```sh
notecraft-cli commands                                  # elke opdracht en zijn parameters
notecraft-cli run notebook.create name=Work
notecraft-cli run node.create parent=work kind=page title="First page"
notecraft-cli tree
notecraft-cli search "quarterly"
notecraft-cli check work
```

Het draaiende venster kan via een loopback-poort worden aangestuurd; zo zijn de schermafbeeldingen hierboven gemaakt en werken de UI-tests:

```sh
notecraft --control 0        # drukt niets af; de poort en sleutel staan in control-key.local-PORT
```

Het spreekt JSON-regels: `engine.execute`, `ui.open`, `ui.caret`, `ui.click`, `ui.key`, `ui.text`, `ui.theme`, `ui.screenshot`, `ui.inspect`. Zie [docs/control-protocol.md](docs/control-protocol.md) en de opdrachtenlijst in [docs/commands.md](docs/commands.md), die een test gelijk houdt met de code.

Een assistent bereikt dezelfde opdrachten via het **Model Context Protocol**, op standaardinvoer en -uitvoer:

```sh
notecraft-cli mcp                  # alleen de map met notitieboeken, niets draaiend
notecraft-cli mcp --connect 54321  # een draaiend venster, zodat hij ziet wat jij ziet
```

Hulpmiddelen voor de boom, zoeken, pagina's lezen en schrijven, notitieboeken en knooppunten maken, een notitieboek controleren, en elke opdracht uitvoeren via zijn id; bronnen voor de boom, de opdrachten en elke pagina. Verwijderen is geen apart hulpmiddel. Het werkt alleen via stdio: geen netwerk, geen account, niets wordt geüpload. Zie [docs/mcp.md](docs/mcp.md).

## Architectuur

Een Cargo-werkruimte in lagen. `cargo xtask layers` zorgt dat een crate alleen van lagere lagen afhangt, en dat niets onder de UI-laag egui kent.

| Laag | Crate | Taak |
|---|---|---|
| L0 | `notecraft-model` | Knooppunttypen, paginaformaten, labels, naamregels, id's, tijd |
| L1 | `notecraft-formats` | HTML en CommonMark: front matter, parsen in blokken, blokken terugschrijven |
| L1 | `notecraft-math` | TeX-wiskunde gezet als tekenitems (RaTeX, met een eigen kleine engine als terugval) |
| L1 | `notecraft-onenote` | Leest `.one`-sectiebestanden: de revisieopslag en de objecten daarin |
| L2 | `notecraft-store` | Notitieboeken als mappen: de boom, pagina's, bijlagen, instellingen, zoeken, de controle |
| L4 | `notecraft-engine` | De sessie en het opdrachtenregister |
| L6 | `notecraft-ui-egui` | Het venster: de boom, het lint, de pagina en hoe erop geschreven wordt, thema's |
| apps | `notecraft`, `notecraft-cli` | Het bureaubladvenster en de opdrachtregel |
| tools | `xtask` | `cargo xtask ci` en de rest |

Meer in [docs/architecture.md](docs/architecture.md). Gidsen voor gebruik staan in [docs/how-to](docs/how-to): een notitieboek beginnen, een pagina schrijven, een regel labelen, afbeeldingen toevoegen, synchroniseren, het paginaformaat kiezen, het naar je zin maken, via scripts bedienen, en je notities overzetten met de importeur.

## Hoe het wordt getest

```sh
cargo xtask ci     # fmt, clippy -D warnings, alle tests, lagen, assets, links, tekststijl
```

292 tests. De interessantste:

- **Gepaarde pixeltests.** Elk pictogram wordt door de app en door een onafhankelijke referentie in dezelfde run getekend en pixel voor pixel vergeleken, met negatieve controles die moeten falen. Er worden geen gouden afbeeldingen vastgelegd, dus niets hoeft op een andere machine opnieuw gemaakt te worden.
- **Een echt venster, headless bestuurd.** De UI-tests openen het venster buiten het scherm, klikken, typen en lezen de pagina terug via het besturingskanaal.
- **Contrast.** Elke tekst- en accentkleur in alle 14 thema's wordt tegen zijn achtergrond gecontroleerd.
- **Vijandige invoer.** Elke opdracht draait met lege, enorme, pad-traverserende en absolute-padparameters; de lezers voor Markdown, HTML, TeX en `.one` worden met rommel gevoed. Niets mag crashen.
- **Heen-en-terugtests.** Wat de blokschrijver schrijft, leest de parser voor beide paginaformaten weer identiek, zodat bewerken van een pagina de inhoud niet stilletjes verandert.
- **De MCP-server over een pijp.** Een compleet gesprek, van `initialize` tot een aangemaakt, beschreven, doorzocht en gecontroleerd notitieboek, loopt door dezelfde stdio-lus die een client zou gebruiken.

[docs/testing.md](docs/testing.md) legt de methode uit, die de zusterapps van Craft volgt.

## Downloads

De [laatste release](https://github.com/AlienTechSoftware/notecraft/releases/latest) somt de onderstaande builds op, en [alle releases](https://github.com/AlienTechSoftware/notecraft/releases) bewaren de eerdere versies en hun notities.
`<ver>` in een bestandsnaam is het versienummer, en `SHA256SUMS.txt` geeft een controlesom voor elk bestand.

| Build | Installatieprogramma | Draagbaar |
|---|---|---|
| Windows x64 (64-bit Intel en AMD) | `notecraft-<ver>-windows-x64.msi` | `notecraft-<ver>-windows-x64-portable.zip` |
| Linux x64 (glibc, 64-bit Intel en AMD) | - | `notecraft-<ver>-linux-x86_64.tar.gz` |
| FreeBSD x86_64 (FreeBSD 15.1 of nieuwer, 64-bit Intel en AMD) | - | `notecraft-<ver>-freebsd-x86_64.tar.gz` |
| Android (64-bit ARM, Android 8 of nieuwer) | `notecraft-<ver>-android-arm64.apk` | - |

![Getest op FreeBSD, NoteCraft 0.0.25](docs/images/freebsd-0.0.25.png)
*Getest op FreeBSD, NoteCraft 0.0.25*

Windows x64-, Linux x64- en FreeBSD x86_64-builds zijn beschikbaar. Voor macOS zie de [Snelstart](#snelstart) om vanaf de broncode te bouwen.

**De builds zijn nog niet code-ondertekend.** Windows SmartScreen kan "Windows heeft je pc beschermd" tonen.
Kies Meer informatie en daarna Toch uitvoeren. Controleer de download met `SHA256SUMS.txt`, en voor een release die op GitHub is gebouwd met de build-attestatie:
`gh attestation verify <file> --repo AlienTechSoftware/notecraft`.

Het MSI-bestand zet het programma in Program Files en heeft beheerdersrechten nodig. De aparte installatiehulp zet bij de eerste start het optionele demonotitieboek in de gewone map met notitieboeken (standaard Documenten); de app zelf opent alleen mappen met notitieboeken. In de draagbare zip start je `notecraft-setup.exe` voor dezelfde installatiestroom, of `notecraft.exe` om zonder installatie te starten. Notitieboeken van gebruikers blijven gewone mappen, en het verwijderen laat ze staan.

Voor het Linux-tar-archief pak je het uit en voer je `usr/bin/notecraft` (de app) of `usr/bin/notecraft-cli` (de opdrachtregel) uit vanuit het uitgepakte pakket. Het archief bevat geen installatiehulp. Debian-pakketten en de AppImage starten de hulp vanuit hun applicatie-ingang.

Op FreeBSD 15.1 of nieuwer pak je het archief vanuit een root-shell uit in `/usr/local`. Gebruik de bestandsnaam die je hebt gedownload; bijvoorbeeld:

```sh
tar -xzf notecraft-0.0.25-freebsd-x86_64.tar.gz --strip-components 1 -C /usr/local
```

De loader van FreeBSD 14.5 kan deze build niet starten, omdat de vereiste `setgroups`-symboolversie ontbreekt.

De Android-APK is nieuw en nog niet op een telefoon gecontroleerd; [android/README.md](android/README.md) legt uit hoe hij werkt, en [docs/gaps.md](docs/gaps.md) wat hij nog niet kan. Sta installaties uit je browser of bestandsbeheer toe om hem te installeren. Zijn notitieboeken staan in de eigen opslag van de app, die Android samen met de app verwijdert. Op een telefoon toont het venster de notitieboeken of de pagina, één tegelijk.

Elke release is een alfa. Nachtelijke releases worden op GitHub als laatste gemarkeerd. [docs/releasing.md](docs/releasing.md) beschrijft de versienummers en hoe een release wordt gebouwd.

## Logboeken

De bureaubladapp schrijft `notecraft.log` naast zijn instellingen: op Windows `%APPDATA%\NoteCraft\`. Een start vanuit het Startmenu heeft geen terminal, dus dit bestand is wat je bij een foutrapport moet bijvoegen. Het legt de start vast (versie, mappen), het openen en sluiten van het venster, waarschuwingen en fouten van de grafische en venster-bibliotheken, en elke paniek met backtrace. Paginatekst wordt bewust niet gelogd, maar een paniekbericht kan citeren waarmee de code bezig was, dus controleer het voordat je het deelt. Een logbestand van meer dan 1 MB wordt verplaatst naar `notecraft.log.old`. `notecraft --version` en `notecraft-cli --version` tonen de versie en schrijven geen bestand.

## Status en wat er ontbreekt

NoteCraft is **alfa**, versie 0.0.33. Het is geen af product: het draait en is getest, maar het is niet af, er is weinig mee gewerkt, en een notitieboek waar je om geeft, moet een back-up hebben. Het mapformaat kan nog veranderen vóór 0.1. De andere Craft-apps beschrijven zichzelf op dezelfde manier. Wat ontbreekt:

- Gebouwd en gedraaid op **Windows en Linux**. De code vermijdt OS-functies, maar macOS is niet getest.
- **Rechts-naar-links-tekst is half af.** Arabisch en Hebreeuws worden getekend, en een pagina, een regel of een stuk kan een richting krijgen. Een regel die beide richtingen mengt, wordt nog in één volgorde getekend, en het venster is niet gespiegeld. Gemeten, niet aangenomen; de stappen staan in de roadmap.
- De cursor is van egui, dus er is **geen selectie over blokken heen**.
- **Importeren** kan voorlopig alleen vanaf de opdrachtregel en leest geen labels of met wachtwoord beveiligde secties.
- **Mermaid-diagrammen** worden in de pagina getekend, en een klik opent de bron. Ze worden getekend met een jonge renderer die op één versie is vastgezet, en een heel groot diagram wordt geweigerd.
- De koala-illustratie is gemaakt door de eigenaar met een gelicentieerde Windows Copilot (verklaring van de eigenaar); die valt niet onder de licentie hieronder. Zie [ATTRIBUTION.md](ATTRIBUTION.md).

**Versies.** De versie op `main` is 0.0.33. Een nachtelijke release neemt elke dag dat er nieuw werk is het volgende patchnummer; controleer dus [Releases](https://github.com/AlienTechSoftware/notecraft/releases) voor de nieuwste build. Elke andere wijziging heeft goedkeuring van de eigenaar nodig. NoteCraft volgt de versionering van de Craft-apps: `MAJOR.MINOR.PATCH`, nog altijd 0.x, tags zoals `v0.1.0`, en een streepje zoals in `0.2.0-rc.1` voor een pre-release. Een minor-release voegt functies toe, een patch-release herstelt alleen fouten of bouwt opnieuw. We hebben dit overgenomen uit de openbare tags en releasegidsen van de Craft-apps, niet uit een geschreven regel van hen. Nachtelijke releases zijn gewone GitHub-releases die als laatste zijn gemarkeerd. Zie [docs/releasing.md](docs/releasing.md).

[ROADMAP.md](ROADMAP.md) geeft de volgorde van het werk; [docs/gaps.md](docs/gaps.md) is de volledige lijst.

## Sponsors

<a href="https://github.com/sponsors/AlienTechSoftware"><img src="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/sponsor-button.svg" alt="Sponsor worden" height="32"></a>

[![GitHub Sponsors](https://img.shields.io/github/sponsors/AlienTechSoftware)](https://github.com/sponsors/AlienTechSoftware)

NoteCraft wordt gefinancierd door AlienTech Software.

<a href="https://alientech.software/"><img src="https://alientech.software/assets/alientech-software-badge.png" alt="AlienTech Software" height="40"></a>

## Vermeldingen

NoteCraft staat vermeld op [I Did My Own](https://idmo.app/p/notecraft) als open-source alternatief voor OneNote.

[![I did my own OneNote](https://idmo.app/badge/notecraft)](https://idmo.app/p/notecraft)

## Dankbetuigingen en licentie

Wil je meehelpen? Begin met de [bijdragegids](CONTRIBUTING.md), bekijk dan [`AGENTS.md`](AGENTS.md) voor de projectvaardigheden en [`README_DEV.md`](README_DEV.md) voor de ontwikkelworkflow.

NoteCraft is een clean-room project. De `.one`-lezer is gebouwd op de gepubliceerde specificaties van Microsoft ([MS-ONESTORE] en [MS-ONE]) en op het gebruik van de app die die bestanden schrijft, nooit op de code of assets daarvan. De notities over het werk aan het formaat staan in [docs/research](docs/research).

De pictogrammen in het venster worden in code getekend; er zijn geen pictogrambestanden. De lettertypen zijn die welke [egui](https://github.com/emilk/egui) meelevert. Alles in `assets/` en `docs/images/` heeft een regel in [ATTRIBUTION.md](ATTRIBUTION.md) die zegt waar het vandaan komt, en een controle laat de build mislukken als een regel ontbreekt.

NoteCraft is dubbel gelicentieerd onder [MIT](LICENSE-MIT) of [Apache-2.0](LICENSE-APACHE), naar keuze, net als de zusterapps van Craft. Copyright (c) 2026 AlienTech Software en de NoteCraft-bijdragers; de vereiste vermeldingen staan in [NOTICE](NOTICE). De koala-illustratie valt er niet onder: de eigenaar heeft hem gemaakt met een gelicentieerd AI-hulpmiddel, zie [ATTRIBUTION.md](ATTRIBUTION.md).
