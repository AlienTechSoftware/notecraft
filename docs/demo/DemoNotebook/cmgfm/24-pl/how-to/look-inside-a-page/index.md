---
id: 6b70c74eb1216cc8ebb0
title: "Zajrzyj do wnętrza strony"
order: 75
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

Wiele aplikacji do notatek trzyma cały notatnik w jednym pliku binarnym, w którym edytor tekstu
pokazuje tylko nieczytelny ciąg znaków. Strona NoteCraft to folder ze zwykłymi plikami, a widok
kodu pokazuje zawartość tego folderu plik po pliku. Wypróbuj to teraz: naciśnij przycisk `< >`
obok tej strony.

## Co zobaczysz

Po lewej stronie znajduje się lista **Pliki na tej stronie**: najpierw własny plik strony,
`index.md`, a potem wszystko inne w tym folderze. Plik, z którego nic na stronie nie korzysta,
jest oznaczony jako *nieużywany przez stronę*. Po prawej stronie wyświetla się wybrany plik. To
jest strona, którą właśnie czytasz, więc podgląd pokazuje jej własny tekst.

Plik strony wyświetlany jest w całości: jego **nagłówek** (identyfikator strony, tytuł, kolejność,
daty i ustawienia), a pod nim **treść**. Możesz edytować wszystko. Naciśnij ponownie ten sam
przycisk, aby zamknąć widok, a strona zostanie odrysowana na podstawie tego, co wpisałeś.

| Plik | Co pokazuje podgląd | Czy można w nim pisać? |
|---|---|---|
| Plik strony, `index.md` lub `index.html` | Nagłówek oraz treść dokładnie w zapisanej postaci | W całości |
| Rysunek, `ink.svg` | Tekst SVG z surowymi odczytami pióra | Tak, ostrożnie |
| Obraz | Podgląd obrazu | Nie |
| Inny plik tekstowy | Jego zawartość tekstową | Nie |
| Wszystko inne | Nazwę, rozmiar i typ pliku | Nie |

Dla pliku większego niż 256 KB wyświetlany jest jego początkowy fragment wraz ze stosowną
informacją.

## Co jeszcze widać

- Strona ułożona w polach ma element `div` z atrybutem `class="nc-box"` wokół każdego pola.
- Rysunek to osobny plik `ink.svg`, a tekst strony odwołuje się do niego jednym wierszem.
- Znaczniki i linki są zwykłym tekstem.

Nic nie jest ukryte: jeśli coś widać na stronie, przechowuje to jeden z plików w tym folderze.

Dalej: [Menu i poruszanie się](../menus-and-moving-around/).

*Ta strona została przetłumaczona przez model sztucznej inteligencji. Poprawki są mile widziane.*
