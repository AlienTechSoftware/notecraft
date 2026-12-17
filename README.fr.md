<p align="center">
  <a href="README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.zh.md">中文</a> · <a href="README.ru.md">Русский</a> · <a href="README.ja.md">日本語</a> · <b>Français</b> · <a href="README.de.md">Deutsch</a> · <a href="README.ar.md">العربية</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.fa.md">فارسی</a> · <a href="README.he.md">עברית</a> · <a href="README.ur.md">اردو</a>
</p>


<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/notecraft-social-dark.png">
    <img alt="NoteCraft. Une recréation propre d'OneNote pour les fichiers locaux et une synchronisation à votre façon." src="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/notecraft-social-light.png" width="100%">
  </picture>
</p>

<p align="center">
  <sub>Rejoignez notre communauté sur le <a href="https://discord.gg/KZfCj8SDr">Discord de NoteCraft</a>. NoteCraft est un projet open source indépendant et tiers. Il n'est ni affilié, ni approuvé, ni parrainé par ArtCraft, <a href="https://getartcraft.com/">getartcraft.com</a> ou leur <a href="https://discord.com/invite/artcraft">Discord ArtCraft</a>.</sub>
</p>

<p align="center">
  <b>Une recréation propre d'OneNote pour les fichiers locaux et une synchronisation à votre façon.</b>
</p>

<p align="center">
  NoteCraft est une recréation open source, écrite de zéro, de l'expérience des carnets OneNote. Il conserve carnets, sections, pages, images et pièces jointes sous forme de dossiers et de fichiers ordinaires sur votre appareil. Vous choisissez comment les synchroniser et les sauvegarder, avec les outils de votre choix, sans serveur ni compte NoteCraft.
</p>

<p align="center">
  <a href="https://notecraft.cloud/"><img src="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/try-notecraft-badge.png" alt="Essayez NoteCraft !" height="40"></a>
  <br>
</p>

<p align="center">
  <a href="https://github.com/AlienTechSoftware/notecraft/actions/workflows/ci.yml"><img alt="État de la CI sur main" src="https://github.com/AlienTechSoftware/notecraft/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="https://github.com/AlienTechSoftware/notecraft/releases/latest"><img alt="Dernière version, lue depuis GitHub" src="https://img.shields.io/github/v/release/AlienTechSoftware/notecraft?style=flat-square&color=3b5bdb&label=latest%20release"></a>
  <a href="docs/coverage.json"><img alt="Couverture des lignes sous Windows, depuis docs/coverage.json" src="https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fraw.githubusercontent.com%2FAlienTechSoftware%2Fnotecraft%2Fmain%2Fdocs%2Fcoverage.json&query=%24.badges.windows&label=coverage%20%C2%B7%20windows&color=2f9e44&style=flat-square&cb=2"></a>
  <a href="docs/coverage.json"><img alt="Couverture des lignes sous Linux, depuis docs/coverage.json" src="https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fraw.githubusercontent.com%2FAlienTechSoftware%2Fnotecraft%2Fmain%2Fdocs%2Fcoverage.json&query=%24.badges.linux&label=coverage%20%C2%B7%20linux&color=2f9e44&style=flat-square&cb=2"></a>
  <img alt="Écrit en Rust" src="https://img.shields.io/badge/written%20in-Rust-2b47b5?style=flat-square&logo=rust&logoColor=white">
  <img alt="Fonctionne sous Windows et Linux" src="https://img.shields.io/badge/runs%20on-Windows%20%26%20Linux-3b5bdb?style=flat-square">
  <img alt="Licence MIT ou Apache-2.0, au choix" src="https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-3b5bdb?style=flat-square">
  <img alt="Pilotable depuis une ligne de commande, un canal de contrôle et un serveur MCP" src="https://img.shields.io/badge/agents-CLI%20%C2%B7%20control%20channel%20%C2%B7%20MCP-3b5bdb?style=flat-square">
</p>

<p align="center">
  <img src="docs/images/hero.png" alt="NoteCraft avec une bande de titre violette en haut, qui affiche la barre d'outils d'accès rapide, le titre de la page et les noms des onglets, et l'onglet Accueil du ruban ouvert. À gauche, un arbre présente deux carnets : un carnet bleu « Mon carnet » avec un groupe de sections orange « Travail », et une section turquoise « Idées ». La page sélectionnée « Idées de format » commence par son titre, suivi d'une liste de cases à cocher, d'une liste numérotée, d'une citation, d'un tableau et d'une équation. Son format et son état d'enregistrement apparaissent dans la barre d'état." width="100%">
  <br><sub><b>Les carnets d'exemple.</b> Le ruban, les carnets et sections colorés, et une page rédigée dans la police dans laquelle elle sera lue.</sub>
</p>

<p align="center">
  <a href="#visite-guidée">Visite guidée</a> ·
  <a href="#pourquoi-notecraft">Pourquoi NoteCraft</a> ·
  <a href="#ce-qui-fonctionne-aujourdhui">Ce qui fonctionne aujourd'hui</a> ·
  <a href="#démarrage-rapide">Démarrage rapide</a> ·
  <a href="#téléchargements">Téléchargements</a> ·
  <a href="#comment-vos-notes-sont-stockées">Comment vos notes sont stockées</a> ·
  <a href="docs/how-to">Guides pratiques</a> ·
  <a href="#pour-les-agents-et-les-scripts">Pour les agents et les scripts</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#comment-cest-testé">Comment c'est testé</a> ·
  <a href="#état-et-ce-qui-manque">État</a> ·
  <a href="#crédits-et-licence">Crédits et licence</a>
</p>

## Visite guidée

La dictée vocale locale facultative est disponible avec `cargo build -p notecraft --features voice`.
Utilisez votre propre whisper-cli et votre modèle, relisez la transcription, puis insérez-la avec l'annulation habituelle
et l'enregistrement automatique. Voir [configuration et limites de la dictée](docs/how-to/dictate.md).
La fonction est désactivée par défaut. La validation sur matériel et modèle, ainsi que la dictée sous Windows et macOS,
n'ont pas encore été vérifiées.

Chaque image ci-dessous est NoteCraft lui-même, dessiné hors écran par son propre outil de test (`cargo xtask screenshots`),
et non une maquette.

<table>
<tr>
<td width="50%" valign="top"><img src="docs/images/ribbon-home.png" alt="L'onglet Accueil du ruban avec les groupes Presse-papiers, Texte de base, Styles, Balises, Courriel et Réunions ; la zone Styles présente Titre 1 et Titre 2, et la zone Balises affiche À faire et Important" width="100%"><p align="center"><sub><b>Accueil.</b> Un ruban à la manière d'Office : des groupes, des galeries de styles et de balises, et les commandes pas encore créées le disent.</sub></p></td>
<td width="50%" valign="top"><img src="docs/images/tags.png" alt="Une page nommée Voyage avec deux cases à cocher dont une cochée, et cinq lignes balisées : une étoile pour Important, un point d'interrogation, une ampoule pour Idée, un téléphone et un globe" width="100%"><p align="center"><sub><b>Balises.</b> À faire, Important, Question, Idée et les autres, écrites dans la page sous forme de texte et représentées par les marques que vous connaissez.</sub></p></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/images/equations.png" alt="Une page d'équations : une fraction et une racine carrée en ligne avec le texte, et deux équations en bloc, la formule quadratique et une somme avec une intégrale, dessinées dans un encadré teinté" width="100%"><p align="center"><sub><b>Équations.</b> Un sous-ensemble de TeX dessiné nativement : fractions, racines, sommes, intégrales et parenthèses extensibles.</sub></p></td>
<td width="50%" valign="top"><img src="docs/images/dark-default.png" alt="La même fenêtre avec le thème sombre par défaut : surfaces sombres, texte clair et accents violets" width="100%"><p align="center"><sub><b>14 thèmes.</b> Clairs et sombres, sept accents chacun, chaque couleur vérifiée pour le contraste par un test.</sub></p></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/images/file-screen.png" alt="L'écran Fichier listant deux carnets avec leurs couvertures colorées, le dossier où se trouve chacun, un bouton Ouvrir le dossier et une note indiquant que les carnets en ligne ne sont pas encore disponibles" width="100%"><p align="center"><sub><b>Fichier.</b> Vos carnets et l'endroit où ils se trouvent sur le disque. Ce qui n'est pas encore disponible le dit, au lieu de se cacher.</sub></p></td>
<td width="50%" valign="top"><img src="docs/images/html-page.png" alt="Une page HTML telle qu'elle se lit : un titre, du texte en gras et en italique, un lien, une liste à puces, une ligne de tâche, un tableau, une citation, une équation en ligne et un diagramme Mermaid dessiné sous forme de boîtes reliées. La navigation montre des sous-pages imbriquées." width="100%"><p align="center"><sub><b>Les deux formats.</b> Une page est en HTML ou en CommonMark ; le même éditeur, le même aspect, et le fichier garde son propre format.</sub></p></td>
</tr>
<tr>
<td colspan="2" valign="top"><img src="docs/images/page-source.png" alt="La vue source de la page : à gauche, la liste des fichiers de la page, index.md et assets/koala.png ; à droite, tout le fichier de la page en texte, avec son en-tête (identifiant, titre, ordre et dates) au-dessus du corps en Markdown" width="100%"><p align="center"><sub><b>À l'intérieur d'une page.</b> Les fichiers qu'une page possède et le contenu de chacun : le fichier de page complet, en-tête et corps, à lire et à modifier.</sub></p></td>
</tr>
<tr>
<td colspan="2" valign="top"><img src="docs/images/diagrams.png" alt="Une page avec deux diagrammes Mermaid dessinés à leur place : un camembert des pages par format, et un graphique en barres et en courbes des pages par mois, aux couleurs du thème" width="100%"><p align="center"><sub><b>Diagrammes et graphiques.</b> La source Mermaid est dans la page, dessinée à sa place ; un clic permet de la modifier : organigrammes, diagrammes de séquence, camemberts, barres et courbes, et d'autres.</sub></p></td>
</tr>
</table>

## Pourquoi NoteCraft

- **Vos notes sont des fichiers.** Un carnet est un dossier. Une page est un `index.html` ou un `index.md`, avec ses images à côté.
  Ouvrez-les dans n'importe quel éditeur, recherchez-y du texte, placez-les dans git, ou supprimez l'application.
- **Vous pouvez regarder à l'intérieur.** Une section OneNote est un seul fichier binaire, et un éditeur de texte n'y voit que du bruit.
  La vue source d'une page de NoteCraft liste chaque fichier qu'une page possède et montre ce qu'il contient : le texte de la page
  avec son en-tête, le dessin, les images. Vous pouvez donc vérifier ce que contiennent vos notes sans avoir à faire confiance à personne.
  Voir [Regarder à l'intérieur d'une page](docs/how-to/look-inside-a-page.md).
- **La synchronisation est la vôtre.** Placez un carnet dans le dossier que surveillent déjà OneDrive, Google Drive, Dropbox, kDrive, Nextcloud, ownCloud, Syncthing ou iCloud. Sous Windows, macOS et Linux, Fichier > Nouveau et Fichier > Ouvrir trouvent pour vous les dossiers OneDrive, Google Drive, Dropbox, kDrive, Nextcloud, ownCloud et iCloud. Un dossier introuvable, comme celui de Syncthing ou celui qu'une application de synchronisation garde sur Android, s'ouvre avec Parcourir. Il n'y a ni serveur NoteCraft ni compte.
- **Aucune limite de profondeur.** Les applications de notes limitent souvent les sous-pages à un ou trois niveaux, parce que leur format de fichier l'impose.
  Ici, une page est un dossier : les pages peuvent s'imbriquer aussi profondément que vous le souhaitez.
- **Familier.** Le ruban à la manière d'Office, l'écran Fichier, les carnets et sections colorés, les balises, les cases à cocher et une page sur laquelle on écrit directement.
  Rien de nouveau à apprendre.
- **Rapide et léger.** Un seul binaire Rust qui s'appuie sur le GPU via [egui](https://github.com/emilk/egui).
  Ni Electron, ni moteur de navigateur, ni base de données.
- **Pilotable par scripts.** Chaque action est une commande avec un identifiant, partagée par la fenêtre, une ligne de commande,
  un canal de contrôle en boucle locale et un serveur MCP, si bien qu'un assistant peut utiliser vos notes sans compte cloud.
- **Honnête.** Tout ce qui reste à faire est écrit dans [docs/gaps.md](docs/gaps.md) et [ROADMAP.md](ROADMAP.md).
  L'application affiche « non disponible » là où c'est le cas.

## Ce qui fonctionne aujourd'hui

| Domaine | Ce que vous obtenez |
|---|---|
| **Structure** | Carnets, groupes de sections, sections et pages sont des dossiers ; des sous-pages à n'importe quelle profondeur ; réduction et développement à chaque niveau ; un nouveau carnet commence avec une section et une page, comme on s'y attend |
| **Rédaction** | Écrivez directement sur la page dans son rendu final : titres, gras, italique, liens, citations, listes. Entrée coupe la ligne au point d'insertion, Tab décale un élément de liste, Retour arrière fusionne les lignes |
| **Deux formats** | HTML (par défaut) et CommonMark + GFM, choisis par page, par section, par carnet ou globalement ; le fichier garde son format quand vous le modifiez |
| **Conteneurs** | Une page est une feuille de blocs, pas une seule colonne : déplacez un bloc par sa barre supérieure, redimensionnez-le par son bord droit ; sélectionnez-le entier pour le couper, le copier ou le supprimer ; chaque bloc est un élément du texte de la page |
| **Source de la page** | Le bouton `< >` ouvre le dossier de la page : à gauche, chaque fichier que possède la page ; à droite, celui que vous choisissez. Le fichier de page montre son en-tête (identifiant, titre, dates) au-dessus du corps, que vous pouvez modifier ; le SVG d'un dessin s'affiche comme texte, les images comme images, et un fichier qu'aucun élément de la page n'utilise est signalé |
| **Droite à gauche** | L'arabe, l'hébreu et les autres langues s'affichent, avec une direction pour la page, la ligne ou le passage, conservée dans le texte lui-même pour la suivre. Les lignes mixtes ne sont pas encore réordonnées |
| **Balises** | À faire, Important, Question, Retenir, Définition, Surligner, Contact, Adresse, Téléphone, Site web, Idée, Critique : stockées comme texte dans la page, affichées avec les marques que vous connaissez |
| **Diagrammes et graphiques** | Diagrammes Mermaid, dans un bloc délimité (Markdown) ou `<pre class="mermaid">` (HTML), dessinés dans la page à leur place : organigrammes, séquences, classes, états, ER, Gantt, cartes mentales, camemberts, barres et courbes. Cliquez pour modifier la source. Un diagramme qui ne peut pas être dessiné indique pourquoi et reste du texte |
| **Équations** | Des formules TeX de style KaTeX, dessinées nativement avec de vraies polices mathématiques, en ligne et en affichage : fractions, racines, sommes, intégrales, matrices, cas, accents, avec une galerie pour démarrer |
| **Images et fichiers** | Déposez un fichier sur la page : copiez-le dans le dossier de la page ou liez-le à son emplacement, et l'application demande lequel |
| **Couleurs** | Neuf couleurs pour les carnets, les groupes de sections et les sections, enregistrées dans le dossier |
| **Thèmes** | 14 thèmes, clairs et sombres dans sept accents, avec un contraste garanti par un test ; un bouton soleil-lune |
| **Recherche** | Recherche dans toutes les pages de tous les carnets, avec des extraits |
| **Ruban** | Accueil, Insertion et Affichage, avec un onglet Source qui apparaît avec la vue source de la page ; un écran Fichier pour des carnets entiers |
| **Sécurité** | Enregistrement automatique via un fichier temporaire puis un renommage ; un vérificateur des règles du dossier ; chaque commande testée avec des paramètres invalides |
| **Agents** | Un serveur MCP sur l'entrée et la sortie standard : l'arbre, la recherche, la lecture et l'écriture des pages, la création de carnets, l'exécution de n'importe quelle commande ; avec la fenêtre ouverte, il voit aussi ce que vous voyez |
| **Import** | `notecraft-cli import onenote` transforme un dossier de fichiers de section `.one`, ceux qu'écrit l'application de notes d'Office sous Windows, en carnets, sections, pages et sous-pages, dans l'un ou l'autre format de page, avec les images, pièces jointes, écriture manuscrite et dessins. Les sections protégées par mot de passe ne sont pas encore lues |

La comparaison détaillée se trouve dans [docs/feature-parity.md](docs/feature-parity.md) (fonctionnalité par fonctionnalité,
face à l'application que la plupart des gens quittent) et dans [docs/gaps.md](docs/gaps.md) (ce qui manque ou n'est pas prouvé).

## Démarrage rapide

Il vous faut [Rust](https://rustup.rs).

```sh
cargo run --release -p notecraft                      # l'application, dans ~/Documents/NoteCraft
cargo run --release -p notecraft -- --notebooks ./my-notebooks
```

Essayez-la sur des carnets d'exemple sans toucher aux vôtres :

```sh
cargo run -p notecraft-cli -- --notebooks ./demo sample
cargo run --release -p notecraft -- --notebooks ./demo --expand-all
```

Pour essayer le carnet de démonstration de bienvenue à partir de ses fichiers de version générés, copiez d'abord un format dans le dossier
`./my-notebooks`, ignoré par git. La tâche de copie n'écrit jamais dans `docs/demo/DemoNotebook` :

```sh
cargo xtask demo-copy html
cargo run -p notecraft -- --notebooks ./my-notebooks --expand-all
```

Utilisez `cargo xtask demo-copy cmgfm` pour la version CMGFM. `cargo xtask demo` reconstruit la démonstration officielle, puis remplace par elle la copie de travail HTML : les modifications faites dans cette copie sont perdues. Pour remplacer la copie volontairement sans reconstruire, utilisez `cargo xtask demo-copy html --replace` ; cela supprime aussi les modifications de cette copie.

## Comment vos notes sont stockées

```text
Notes/                        le dossier des carnets
  my-notebook/                carnet            _node.toml
    work/                     groupe de sections _node.toml
      projects/               section           _node.toml
        project-x/            page              index.html + assets/
          index.html
          assets/diagram.png
          meeting-notes/      sous-page         index.md + assets/
    ideas/                    section           _node.toml (format = "cmgfm")
      format-ideas/
        index.md
```

Une page porte ses propres métadonnées (titre, identifiant, ordre, dates de création et de modification) dans le front matter ou dans des balises
`<meta>`, si bien qu'elle reste une page après avoir été copiée, déplacée ou synchronisée. Les règles, jusqu'à la longueur des noms et aux copies
de conflit, sont dans [docs/folder-format.md](docs/folder-format.md).

## Pour les agents et les scripts

Chaque action visible par l'utilisateur est une commande avec un identifiant, et chaque interface exécute les mêmes commandes :

```sh
notecraft-cli commands                                  # toutes les commandes et leurs paramètres
notecraft-cli run notebook.create name=Work
notecraft-cli run node.create parent=work kind=page title="First page"
notecraft-cli tree
notecraft-cli search "quarterly"
notecraft-cli check work
```

La fenêtre en cours d'exécution peut être pilotée par un port en boucle locale, c'est ainsi que sont faites les captures ci-dessus et que fonctionnent les tests d'interface :

```sh
notecraft --control 0        # n'affiche rien ; le port et la clé sont dans control-key.local-PORT
```

Il parle un protocole de lignes JSON : `engine.execute`, `ui.open`, `ui.caret`, `ui.click`, `ui.key`, `ui.text`,
`ui.theme`, `ui.screenshot`, `ui.inspect`. Voir [docs/control-protocol.md](docs/control-protocol.md)
et la liste des commandes dans [docs/commands.md](docs/commands.md), qu'un test tient à jour avec le code.

Un assistant accède aux mêmes commandes par le **Model Context Protocol**, sur l'entrée et la sortie standard :

```sh
notecraft-cli mcp                  # le dossier des carnets, rien d'autre en cours
notecraft-cli mcp --connect 54321  # une fenêtre en cours, pour qu'il voie ce que vous voyez
```

Des outils pour l'arbre, la recherche, la lecture et l'écriture des pages, la création de carnets et de nœuds, la vérification d'un carnet,
et l'exécution de n'importe quelle commande par identifiant ; des ressources pour l'arbre, les commandes et n'importe quelle page.
La suppression n'est pas un outil à part. Il fonctionne uniquement en entrée et sortie standard : pas de réseau, pas de compte, rien n'est envoyé.
Voir [docs/mcp.md](docs/mcp.md).

## Architecture

Un espace de travail Cargo organisé en couches. `cargo xtask layers` vérifie qu'une crate ne dépend que des couches inférieures,
et que rien sous la couche d'interface ne connaît egui.

| Couche | Crate | Rôle |
|---|---|---|
| L0 | `notecraft-model` | Types de nœuds, formats de page, balises, règles de nommage, identifiants, temps |
| L1 | `notecraft-formats` | HTML et CommonMark : front matter, analyse en blocs, écriture des blocs |
| L1 | `notecraft-math` | Mathématiques TeX mises en page sous forme d'éléments de dessin (RaTeX, avec un petit moteur propre en secours) |
| L1 | `notecraft-onenote` | Lit les fichiers de section `.one` : le magasin de révisions et ses objets |
| L2 | `notecraft-store` | Carnets comme dossiers : l'arbre, les pages, les pièces jointes, les réglages, la recherche, le vérificateur |
| L4 | `notecraft-engine` | La session et le registre des commandes |
| L6 | `notecraft-ui-egui` | La fenêtre : arbre, ruban, la page et la façon d'y écrire, thèmes |
| apps | `notecraft`, `notecraft-cli` | La fenêtre de bureau et la ligne de commande |
| tools | `xtask` | `cargo xtask ci` et compagnie |

Pour en savoir plus, voir [docs/architecture.md](docs/architecture.md). Les guides d'utilisation sont dans
[docs/how-to](docs/how-to) : créer un carnet, rédiger une page, baliser une ligne, ajouter des images, synchroniser,
choisir le format de page, personnaliser, piloter par scripts, et transférer vos notes avec l'importeur.

## Comment c'est testé

```sh
cargo xtask ci     # fmt, clippy -D warnings, tous les tests, couches, ressources, liens, style du texte
```

292 tests. Les plus intéressants :

- **Tests de pixels appariés.** Chaque icône est dessinée par l'application et par une référence indépendante dans la même exécution, puis comparée pixel par pixel,
  avec des contrôles négatifs qui doivent échouer. Aucune image de référence n'est versionnée, donc rien n'a besoin d'être régénéré sur une autre machine.
- **Une vraie fenêtre, pilotée sans affichage.** Les tests d'interface ouvrent la fenêtre hors écran, cliquent, tapent et relisent la page par le canal de contrôle.
- **Contraste.** Chaque couleur de texte et d'accent des 14 thèmes est vérifiée par rapport à son fond.
- **Entrées hostiles.** Chaque commande est exécutée avec des paramètres vides, énormes, contenant des parcours de répertoires ou des chemins absolus ;
  les lecteurs de Markdown, HTML, TeX et `.one` reçoivent des données aléatoires. Rien ne doit provoquer de plantage.
- **Allers-retours.** Ce que le writer de blocs écrit, l'analyseur le relit à l'identique, pour les deux formats de page ;
  modifier une page ne peut donc pas changer son contenu discrètement.
- **Le serveur MCP sur un tube.** Une conversation complète, de `initialize` jusqu'à un carnet créé, écrit, recherché et vérifié,
  passe par la même boucle d'entrée-sortie qu'utiliserait un client.

[docs/testing.md](docs/testing.md) explique la méthode, qui suit celle des applications Craft sœurs.

## Téléchargements

La [dernière version](https://github.com/AlienTechSoftware/notecraft/releases/latest) répertorie les builds ci-dessous, et
[toutes les versions](https://github.com/AlienTechSoftware/notecraft/releases) conservent les précédentes avec leurs notes.
Le `<ver>` dans un nom de fichier est le numéro de version, et `SHA256SUMS.txt` donne une somme de contrôle pour chaque fichier.

| Build | Programme d'installation | Portable |
|---|---|---|
| Windows x64 (Intel et AMD 64 bits) | `notecraft-<ver>-windows-x64.msi` | `notecraft-<ver>-windows-x64-portable.zip` |
| Linux x64 (glibc, Intel et AMD 64 bits) | - | `notecraft-<ver>-linux-x86_64.tar.gz` |
| FreeBSD x86_64 (FreeBSD 15.1 ou plus récent, Intel et AMD 64 bits) | - | `notecraft-<ver>-freebsd-x86_64.tar.gz` |
| Android (ARM 64 bits, Android 8 ou plus récent) | `notecraft-<ver>-android-arm64.apk` | - |

![Testé sous FreeBSD, NoteCraft 0.0.25](docs/images/freebsd-0.0.25.png)
*Testé sous FreeBSD, NoteCraft 0.0.25*

Les builds Windows x64, Linux x64 et FreeBSD x86_64 sont disponibles. Pour macOS, voir le [Démarrage rapide](#démarrage-rapide)
pour compiler depuis les sources.

**Les builds ne sont pas encore signés.** Windows SmartScreen peut afficher « Windows a protégé votre PC ».
Choisissez Informations complémentaires, puis Exécuter quand même. Vérifiez le téléchargement avec `SHA256SUMS.txt`, et, pour une version
compilée sur GitHub, avec son attestation de build :
`gh attestation verify <file> --repo AlienTechSoftware/notecraft`.

Le MSI installe le programme dans Program Files et demande les droits d'administrateur. Son assistant de configuration séparé
place le carnet de démonstration facultatif dans le dossier de carnets habituel (Documents par défaut) au premier lancement ; l'application elle-même
se contente d'ouvrir des dossiers de carnets. Dans le zip portable, lancez `notecraft-setup.exe` pour le même parcours de configuration,
ou `notecraft.exe` pour démarrer sans configuration. Vos carnets restent des dossiers ordinaires, et la désinstallation les laisse en place.

Pour l'archive tar Linux, décompressez-la puis lancez `usr/bin/notecraft` (l'application) ou `usr/bin/notecraft-cli` (la ligne de commande) depuis le paquet extrait. L'archive ne contient pas d'assistant de configuration.
Les paquets Debian et l'AppImage lancent l'assistant depuis leur entrée d'application.

Sous FreeBSD 15.1 ou plus récent, extrayez l'archive dans `/usr/local` depuis un shell root. Utilisez le nom du fichier téléchargé ; par exemple :

```sh
tar -xzf notecraft-0.0.25-freebsd-x86_64.tar.gz --strip-components 1 -C /usr/local
```

Le chargeur de FreeBSD 14.5 ne peut pas démarrer ce build, car il lui manque la version de symbole `setgroups` requise.

L'APK Android est nouveau et n'a pas encore été testé sur un téléphone ; [android/README.md](android/README.md) explique son fonctionnement,
et [docs/gaps.md](docs/gaps.md) ce qu'il ne peut pas encore faire. Autorisez les installations depuis votre navigateur ou votre gestionnaire de fichiers pour l'installer.
Ses carnets vivent dans le stockage propre à l'application, que Android supprime avec elle. Sur téléphone, la fenêtre affiche les carnets ou la page, un à la fois.

Chaque version est une alpha. Les versions nocturnes sont marquées comme les dernières sur GitHub. [docs/releasing.md](docs/releasing.md) décrit
la numérotation des versions et la façon dont une version est construite.

## Journaux

L'application de bureau écrit `notecraft.log` à côté de ses réglages : `%APPDATA%\NoteCraft\` sous Windows. Un lancement depuis le menu Démarrer n'a pas de terminal,
donc c'est ce fichier qu'il faut joindre à un rapport de bogue. Il enregistre le démarrage (version, dossiers), l'ouverture et la fermeture de la fenêtre,
les avertissements et erreurs des bibliothèques graphiques et de fenêtrage, ainsi que tout plantage avec sa trace. Le texte des pages n'est pas journalisé
volontairement, mais un message de plantage peut citer ce que le code traitait, donc relisez-le avant de le partager. Un journal de plus de 1 Mo est déplacé vers
`notecraft.log.old`. `notecraft --version` et `notecraft-cli --version` affichent la version et n'écrivent aucun fichier.

## État et ce qui manque

NoteCraft est en **alpha**, version 0.0.33. Ce n'est pas un produit fini : il fonctionne et il est testé, mais il n'est pas achevé, il a très peu servi,
et un carnet qui vous tient à cœur doit avoir une sauvegarde. Le format de dossier peut encore changer avant la 0.1. Les autres applications Craft se décrivent de la même façon.
Ce qui manque :

- Construit et exécuté sur **Windows et Linux**. Le code évite les fonctions propres au système, mais macOS n'est pas testé.
- **Le texte de droite à gauche est à moitié fait.** L'arabe et l'hébreu s'affichent, et une page, une ligne ou un passage peut recevoir une direction.
  Une ligne qui mêle les deux directions est encore dessinée dans un seul ordre, et la fenêtre n'est pas mise en miroir. Mesuré, non supposé ; les étapes sont dans la feuille de route.
- Le curseur appartient à egui, donc **il n'y a pas de sélection à travers les blocs**.
- **L'import** ne fonctionne qu'en ligne de commande pour l'instant, et ne lit ni les balises ni les sections protégées par mot de passe.
- **Les diagrammes Mermaid** sont dessinés dans la page, et un clic ouvre la source. Ils sont dessinés par un moteur récent, figé sur une version, et un diagramme très grand est refusé.
- Les illustrations de koala ont été générées par le propriétaire avec un Copilot Windows sous licence (déclaration du propriétaire) ; elles ne sont pas couvertes par la licence ci-dessous. Voir [ATTRIBUTION.md](ATTRIBUTION.md).

**Versions.** La version sur `main` est 0.0.33. Une version nocturne prend le numéro de correctif suivant chaque jour où il y a du nouveau travail ; consultez donc
[Releases](https://github.com/AlienTechSoftware/notecraft/releases) pour le build le plus récent. Toute autre modification nécessite l'approbation du propriétaire. NoteCraft suit la numérotation des applications Craft :
`MAJOR.MINOR.PATCH`, toujours en 0.x, avec des étiquettes comme `v0.1.0`, et un tiret comme dans `0.2.0-rc.1` pour une préversion. Une version mineure ajoute des fonctions,
une version de correctif ne fait que corriger des bogues ou reconstruire. Nous avons repris cela des étiquettes publiques et des guides de publication des applications Craft, et non d'une règle écrite de leur part.
Les versions nocturnes sont des versions GitHub ordinaires marquées comme les dernières. Voir [docs/releasing.md](docs/releasing.md).

[ROADMAP.md](ROADMAP.md) donne l'ordre des travaux ; [docs/gaps.md](docs/gaps.md) est la liste complète.

## Parrains

<a href="https://github.com/sponsors/AlienTechSoftware"><img src="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/sponsor-button.svg" alt="Parrainer" height="32"></a>

[![GitHub Sponsors](https://img.shields.io/github/sponsors/AlienTechSoftware)](https://github.com/sponsors/AlienTechSoftware)

NoteCraft est financé par AlienTech Software.

<a href="https://alientech.software/"><img src="https://alientech.software/assets/alientech-software-badge.png" alt="AlienTech Software" height="40"></a>

## Mentions

NoteCraft est référencé sur [I Did My Own](https://idmo.app/p/notecraft) comme alternative open source à OneNote.

[![I did my own OneNote](https://idmo.app/badge/notecraft)](https://idmo.app/p/notecraft)

## Crédits et licence

Vous souhaitez contribuer ? Commencez par le [guide du contributeur](CONTRIBUTING.md), puis consultez
[`AGENTS.md`](AGENTS.md) pour les compétences du projet et [`README_DEV.md`](README_DEV.md) pour le flux de travail de développement.

NoteCraft est un projet réalisé en salle blanche. Le lecteur `.one` a été construit à partir des spécifications publiées par Microsoft
([MS-ONESTORE] et [MS-ONE]) et de l'utilisation de l'application qui écrit ces fichiers, jamais à partir de son code ou de ses ressources.
Les notes sur le travail autour du format sont dans [docs/research](docs/research).

Les icônes de la fenêtre sont dessinées par du code ; il n'existe aucun fichier d'icône. Les polices sont celles qu'[egui](https://github.com/emilk/egui) embarque.
Tout ce qui se trouve dans `assets/` et `docs/images/` a une ligne dans [ATTRIBUTION.md](ATTRIBUTION.md) qui indique sa provenance,
et une vérification fait échouer le build si une ligne manque.

NoteCraft est distribué sous double licence [MIT](LICENSE-MIT) ou [Apache-2.0](LICENSE-APACHE), au choix, comme les applications Craft sœurs.
Copyright (c) 2026 AlienTech Software et les contributeurs de NoteCraft ; les mentions requises figurent dans [NOTICE](NOTICE).
L'illustration du koala n'est pas couverte par cette licence : le propriétaire l'a générée avec un outil d'IA sous licence, voir [ATTRIBUTION.md](ATTRIBUTION.md).
