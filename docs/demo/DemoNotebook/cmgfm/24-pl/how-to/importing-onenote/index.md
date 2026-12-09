---
id: ddaa1b6e502e7dfadab8
title: "Importowanie z OneNote do NoteCraft"
order: 95
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

Natywny czytnik NoteCraft importuje obsługiwane sekcje OneNote do swojego zwykłego formatu
folderów. Pliki źródłowe pozostają nienaruszone. Sekcje, których nie udało się odczytać, są
wypisywane wraz z krokami naprawczymi: otwórz każdą z nich w OneNote i zapisz ją jako sekcję
`.one`, a następnie spróbuj ponownie. Sekcje chronione hasłem należy najpierw odblokować.

W menu **Plik > Otwórz** dostępne są dwie akcje importowania:

- **Importuj folder notatnika** importuje całe drzewo folderów.
- **Importuj plik** importuje pojedynczy plik sekcji `.one`.

![Akcje importowania](assets/import-open.png)

## Importuj folder notatnika

Wybierz **Importuj folder notatnika** i wskaż folder, na przykład `2026`. Nazwa folderu stanie się
nazwą notatnika. Zagnieżdżone foldery zamienią się w grupy sekcji, a pliki `.one` staną się
sekcjami. Strony i podstrony zachowują swoje nazwy oraz hierarchię.

## Importuj plik

Wybierz **Importuj plik** i wskaż jeden plik `.one`. NoteCraft utworzy notatnik o nazwie tego
pliku i umieści w nim zaimportowaną sekcję.

## Co dzieje się podczas importowania

NoteCraft tworzy miejsce docelowe w skonfigurowanym folderze notatników, po udanym imporcie
otwiera zaimportowany notatnik i dodaje go do listy Ostatnio otwierane. Oryginalne pliki OneNote
nigdy nie są modyfikowane. Okno postępu pokazuje aktualnie przetwarzany element i pozwala
bezpiecznie anulować operację.

Jeśli notatnik o takiej samej nazwie już istnieje, NoteCraft unika jego nadpisania, dodając
przyrostek w stylu systemu Windows: `2026`, `2026 (1)`, `2026 (2)` itd.

Import folderu przechodzi rekurencyjnie przez wszystkie zagnieżdżone foldery. Foldery stają się
grupami sekcji, pliki `.one` sekcjami, a strony i podstrony zachowują swoje nazwy i hierarchię.

![Widok notatnika](assets/imported-notebook.png)

Podczas trwania importu NoteCraft wyświetla jedno okno postępu dopasowane do motywu aplikacji,
zawierające nazwę bieżącej sekcji, licznik postępu oraz przycisk Anuluj import.

![Postęp importowania](assets/import-progress.png)

Zaszyfrowane lub nieobsługiwane sekcje są raportowane w pliku `import-errors.txt` w zaimportowanym
notatniku. Jeśli folder zawiera mieszankę plików możliwych do odczytania i nieobsługiwanych,
czytelne sekcje nadal się otworzą.

*Ta strona została przetłumaczona przez model sztucznej inteligencji. Poprawki są mile widziane.*
