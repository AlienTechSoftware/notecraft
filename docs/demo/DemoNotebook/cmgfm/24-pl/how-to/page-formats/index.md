---
id: 9900e409f02352da9326
title: "Dwa formaty stron"
order: 50
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

Ta strona jest plikiem **HTML**. Pozostałe strony w tej sekcji to pliki **Markdown**. Oba formaty edytuje się tak samo i na samej stronie nie sposób ich odróżnić; nazwa formatu wyświetla się w prawym górnym rogu, obok informacji o statusie zapisu.

| Format | Plik | Najlepszy do |
| --- | --- | --- |
| HTML, wbudowany format domyślny | index.html | Rozbudowanego układu oraz stron pochodzących z innych źródeł |
| CommonMark + GFM | index.md | Czytelnych różnic i scaleń zmian oraz czytania pliku niezależnie od aplikacji |

## Gdzie wybierany jest format

1. Format wybrany podczas tworzenia strony.
2. Najbliższy format ustawiony dla sekcji, grupy sekcji lub notatnika powyżej.
3. Ustawienie globalne: pole **Format domyślny** na górnym pasku.
4. Wbudowany format domyślny, czyli HTML.

Zmiana ustawienia dotyczy wyłącznie nowych stron. Istniejące strony zachowują swój format, rozpoznawany po nazwie pliku, więc do odczytania strony nie jest potrzebne żadne ustawienie.

## Zajrzyj do źródła tej strony

Kliknij przycisk `< >` obok strony. Nagłówek pliku przechowuje identyfikator i daty strony jako znaczniki `<meta name="notecraft:...">`; strona Markdown przechowuje te same dane w swoim nagłówku YAML (front matter). NoteCraft edytuje wyłącznie to, co znajduje się wewnątrz elementu `<body>`.

Dalej: [Synchronizacja i kopie zapasowe](../sync-and-backup/).

*Ta strona została przetłumaczona przez model sztucznej inteligencji. Poprawki są mile widziane.*
