---
id: 1621167b87a3c556ad0c
title: "OneNote importálása a NoteCraftba"
order: 95
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

A NoteCraft saját olvasója a támogatott OneNote-szakaszokat a saját, egyszerű mappaformátumába
importálja. A forrás változatlan marad. Az olvashatatlan szakaszokat helyreállítási lépésekkel
együtt listázza; nyisd meg mindegyiket a OneNote-ban, és mentsd `.one` szakaszként, mielőtt újra
próbálkozol. A jelszóval védett szakaszok zárolását előbb oldd fel.

A **Fájl > Megnyitás** képernyőn használd a két importálási műveletet:

- A **Jegyzetfüzet-mappa importálása** egy teljes mappafát importál.
- A **Fájl importálása** egyetlen `.one` szakaszfájlt importál.

![Importálási műveletek](assets/import-open.png)

## Jegyzetfüzet-mappa importálása

Válaszd a **Jegyzetfüzet-mappa importálása** lehetőséget, és jelölj ki egy mappát, például a
`2026` nevűt. A mappa neve lesz a jegyzetfüzet neve. A beágyazott mappákból szakaszcsoportok,
a `.one` fájlokból szakaszok lesznek. Az oldalak és a beágyazott oldalak megtartják a nevüket és
a hierarchiájukat.

## Fájl importálása

Válaszd a **Fájl importálása** lehetőséget, és jelölj ki egy `.one` fájlt. A NoteCraft a fájlról
elnevezett jegyzetfüzetet hoz létre, és abba helyezi az importált szakaszt.

## Mi történik importáláskor

A NoteCraft a beállított jegyzetfüzet-mappában hozza létre a célt, sikeres importálás után
megnyitja az importált jegyzetfüzetet, és felveszi a Legutóbb megnyitott listába. Az eredeti
OneNote-fájlok soha nem változnak. Egy folyamatjelző párbeszédablak mutatja az aktuális szakaszt,
és lehetővé teszi a biztonságos megszakítást.

Ha már létezik azonos nevű jegyzetfüzet, a NoteCraft nem írja felül, hanem Windows-stílusú
utótagot fűz hozzá: `2026`, `2026 (1)`, `2026 (2)`, és így tovább.

A mappaimportálás a beágyazott mappákon is végigmegy. A mappákból szakaszcsoportok, a `.one`
fájlokból szakaszok lesznek, az oldalak és a beágyazott oldalak pedig megtartják a nevüket és a
hierarchiájukat.

![Jegyzetfüzet nézet](assets/imported-notebook.png)

Importálás közben a NoteCraft egyetlen, a témához illő folyamatjelző párbeszédablakot mutat az
aktuális szakasszal, a haladást jelző számlálóval és egy Importálás megszakítása gombbal.

![Importálás folyamata](assets/import-progress.png)

A titkosított vagy nem támogatott szakaszokat az importált jegyzetfüzet `import-errors.txt`
fájlja sorolja fel. Az olvasható szakaszok akkor is megnyílnak, ha egy mappában olvasható és nem
támogatott fájlok vegyesen vannak.

*Ezt az oldalt egy MI-modell fordította. A javításokat szívesen fogadjuk.*
