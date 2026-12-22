---
id: 18c12cfd3ce97bcb2db3
title: "Oldal megnyitása hivatkozásból"
order: 90
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

## Tervezett: a NoteCraftot megnyitó hivatkozások

A NoteCraft tervezett funkciója, hogy támogassa az olyan hivatkozásokat, amelyek egy adott
jegyzetfüzet-oldalt nyitnak meg egy böngészőből, e-mailből, csevegésből vagy egy másik
alkalmazásból. Az operációs rendszer a `notecraft:` hivatkozástípussal indítja majd el a
NoteCraftot, és átadja neki a megnyitandó oldalt. Az operációs rendszertől és a böngészőtől
függően előfordulhat, hogy az alkalmazás megnyitása előtt meg kell erősítened.

Ez a funkció **még nem érhető el**. A NoteCraft jelenleg nem regisztrálja a `notecraft:` típust
az operációs rendszerben, és nem kezeli a külső hivatkozásokat úgy, hogy a hozzájuk tartozó
oldalra navigálna. Attól, hogy kimásolsz egy NoteCraft-oldalhivatkozást, ma még nem lehet
megnyitni egy böngészőből.

## Hogyan tervezzük a regisztrációt

- **Windows-telepítő:** regisztrálja a NoteCraftot a telepítéskor, és eltávolítja ezt a
  regisztrációt a NoteCraft eltávolításakor.
- **Hordozható Windows ZIP:** külön **NoteCraft-hivatkozások regisztrálása** művelet, amelyet
  csak akkor futtatsz, ha úgy döntesz, és egy lehetőség a visszavonására. A ZIP kicsomagolása
  önmagában nem regisztrálja a hivatkozást.
- **macOS:** a hivatkozástípus megadása a NoteCraft alkalmazáscsomagjában.
- **Linux:** asztali alkalmazás-társítás telepítése a hivatkozástípushoz.

A regisztráció csak azt mondja meg az operációs rendszernek, melyik alkalmazás fogadhat egy
hivatkozást. A NoteCraftnak ezen felül meg kell találnia a megfelelő jegyzetfüzetet és oldalt,
kezelnie kell a hivatkozásokat, amikor már fut, és világosan el kell magyaráznia, ha egy
jegyzetfüzet vagy oldal nem található. Ez a kezelés is a tervezett funkció része.

*Ezt az oldalt egy MI-modell fordította. A javításokat szívesen fogadjuk.*
