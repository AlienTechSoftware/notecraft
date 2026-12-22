---
id: d79495ea3f42af2df425
title: "Képek és fájlok"
order: 40
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

Húzz egy fájlt a fájlkezelődből erre az oldalra. A NoteCraft megkérdezi, mit tegyen vele:

- **A kép beszúrása**: egy másolat kerül az oldal `assets` mappájába, és az oldal megjeleníti.
- **A fájl csatolása**: ugyanaz a másolat, hivatkozásként megjelenítve.
- **Hivatkozás a fájlra a helyén**: semmi sem másolódik, és a hivatkozás megszakad, ha a fájl elmozdul.

A **Beszúrás**, majd a **Kép** vagy a **Fájl** ugyanezt teszi, és arra kér, hogy ejtsd rá a fájlt.

## Hová kerül

```text
pictures-and-files/
  index.md
  assets/
    diagram.png
    budget.xlsx
```

A kép az oldallal utazik: ha áthelyezed a mappát, a kép vele megy. A nevek minden operációs
rendszeren biztonságossá válnak, két fájlnak soha nincs azonos neve, és az 512 MB-nál nagyobb
fájlokat a program elutasítja.

## Beillesztés

Egy másik jegyzetkészítő alkalmazásból vagy táblázatkezelőből másolt táblázat táblázatként
illeszthető be. Kép beillesztéséhez kattints az oldalra, és nyomd meg a **Ctrl+V** billentyűket.
A NoteCraft egy másolatot ment az oldal `assets` mappájába, és beszúrja a jegyzetbe.

## Nyomatok

Egyes alkalmazások egy PDF-et vagy dokumentumot képekként tudnak megjeleníteni az oldalon. A
NoteCraft ezt még nem tudja; a csatolt PDF fájlként marad meg, és a párbeszédablak ezt jelzi is.

Következő: [Két oldalformátum](../page-formats/).

*Ezt az oldalt egy MI-modell fordította. A javításokat szívesen fogadjuk.*

![Ink](ink.svg)
