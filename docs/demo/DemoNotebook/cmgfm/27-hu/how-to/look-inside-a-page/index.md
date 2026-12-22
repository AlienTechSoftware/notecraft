---
id: 2bcdb313d1e9766c5484
title: "Bepillantás egy oldalba"
order: 75
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

Sok jegyzetkészítő alkalmazás egy egész jegyzetfüzetet egyetlen bináris fájlban tárol, és egy
szövegszerkesztő csak zajt mutat. Egy NoteCraft-oldal egyszerű fájlokból álló mappa, és a
kódnézet ezt a mappát mutatja meg, fájlról fájlra. Próbáld ki most: nyomd meg az oldal melletti
`< >` gombot.

## Mit fogsz látni

Bal oldalon **Az oldal fájljai**: először az oldal saját fájlja, az `index.md` vagy az `index.html`, utána minden más,
ami a mappában van. Az a fájl, amelyet semmi sem használ az oldalon, *az oldal nem használja*
jelölést kap. Jobb oldalon a kiválasztott fájl látható. Ez az az oldal, amelyet olvasol, így a
megjelenítő a saját szövegét mutatja.

Az oldalfájl teljes egészében látszik: a **feje** (az oldal azonosítója, címe, sorrendje, dátumai
és beállításai), alatta pedig a **törzse**. Az egészet szerkesztheted. Nyomd meg újra ugyanazt a
gombot a nézet bezárásához, és az oldal újra megrajzolódik abból, amit írtál.

| Fájl | Mit mutat a megjelenítő | Gépelhetsz bele? |
|---|---|---|
| Az oldalfájl, `index.md` vagy `index.html` | A fejet, és a törzset pontosan úgy, ahogy mentve van | Az egészbe |
| Egy rajz, `ink.svg` | Az SVG-szöveget, a toll saját mért értékeivel | Igen, óvatosan |
| Egy kép | A képet | Nem |
| Más szöveg | A szövegét | Nem |
| Bármi más | A nevét, méretét és típusát | Nem |

A 256 KB-nál nagyobb fájlból csak az első rész látszik, és ezt jelzi is.

## Mit mutat meg

- A dobozokba rendezett oldalon minden doboz körül egy `div` van `class="nc-box"` értékkel.
- A rajz egy fájl, az `ink.svg`, és az oldal szövege egyetlen sorral nevezi meg.
- A címkék és a hivatkozások egyszerű szövegek.

Semmi sincs elrejtve: ha az oldal mutatja, akkor egy fájl tartalmazza ebben a mappában.

Következő: [Menük és mozgás](../menus-and-moving-around/).

*Ezt az oldalt egy MI-modell fordította. A javításokat szívesen fogadjuk.*
