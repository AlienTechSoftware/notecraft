---
id: b7ad29e8ab7c7f21a8ed
title: "Obrazy i pliki"
order: 40
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

Przeciągnij plik z menedżera plików na tę stronę. NoteCraft zapyta, co z nim zrobić:

- **Wstaw obraz**: kopia trafia do folderu `assets` tej strony, a strona wyświetla obraz.
- **Załącz plik**: taka sama kopia, wyświetlana jako link.
- **Utwórz link do pliku w jego bieżącej lokalizacji**: nic nie jest kopiowane, a link przestanie działać, jeśli plik zostanie przeniesiony.

Wybór **Wstaw**, a następnie **Obraz** lub **Plik** działa tak samo i podpowiada, aby upuścić plik.

## Gdzie trafia plik

```text
pictures-and-files/
  index.md
  assets/
    diagram.png
    budget.xlsx
```

Obraz wędruje razem ze stroną: przenieś folder, a obraz przeniesie się razem z nim. Nazwy plików
są dostosowywane tak, aby były bezpieczne w każdym systemie operacyjnym, dwa pliki nigdy nie mają
tej samej nazwy, a pliki większe niż 512 MB są odrzucane.

## Wklejanie

Tabela skopiowana z innej aplikacji do notatek lub z arkusza kalkulacyjnego wkleja się jako tabela.
Aby wkleić obraz, kliknij na stronie i naciśnij **Ctrl+V**. NoteCraft zapisuje kopię w folderze
`assets` strony i wstawia ją do notatki.

## Wydruki dokumentów

Niektóre aplikacje potrafią zamienić plik PDF lub dokument na obrazy stron w notatce. NoteCraft
jeszcze tego nie potrafi; załączony plik PDF jest przechowywany jako zwykły plik, o czym informuje
okno dialogowe.

Dalej: [Dwa formaty stron](../page-formats/).

*Ta strona została przetłumaczona przez model sztucznej inteligencji. Poprawki są mile widziane.*

![Ink](ink.svg)
