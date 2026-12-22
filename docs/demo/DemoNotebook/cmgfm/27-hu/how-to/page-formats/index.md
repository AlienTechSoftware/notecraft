---
id: 3ae5cda03c41c8be2c5e
title: "Két oldalformátum"
order: 50
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

Egy NoteCraft-oldal **HTML**- vagy **Markdown**-fájl lehet. Ennek a jegyzetfüzetnek minden oldala ugyanazt a formátumot használja. A két formátumot ugyanúgy szerkesztheted, és az oldalon nem lehet megkülönböztetni őket; a formátum az ablak alján lévő állapotsorban látható, amellett, hogy az oldal mentve van-e.

| Formátum | Fájl | Mire jó |
| --- | --- | --- |
| HTML, a beépített alapértelmezés | index.html | Gazdag elrendezés, és máshonnan érkezett oldalak |
| CommonMark + GFM | index.md | Tiszta eltérések és összefésülések, és a fájl önálló olvasása |

## Hol dől el a választás

1. Az a formátum, amelyet az oldal létrehozásakor választasz.
2. A legközelebbi formátum, amelyet egy fölötte lévő szakaszon, csoporton vagy jegyzetfüzeten beállítottak.
3. A globális beállítás, az **Alapértelmezett formátum** mező az ablak alján lévő állapotsorban.
4. A beépített alapértelmezés, a HTML.

A beállítás csak az új oldalakat változtatja meg. A meglévő oldalaid megtartják a formátumukat, amely a fájlnévből látszik, így egy oldal olvasásához soha nincs szükség beállításra.

## Nézd meg az oldal forrását

Kattints az oldal melletti `< >` gombra. Egy HTML-oldal feje `<meta name="notecraft:...">` címkékként tartalmazza az oldal azonosítóját és dátumait; egy Markdown-oldal ugyanezt az elején lévő fejlécben tárolja. Az oldalon a szerkesztő csak a törzset módosítja, HTML-ben azt, ami a `<body>` elemen belül van. A kódnézetben viszont a teljes fájlt szerkesztheted, a fejet is.

Következő: [Szinkronizálás és biztonsági mentés](../sync-and-backup/).

*Ezt az oldalt egy MI-modell fordította. A javításokat szívesen fogadjuk.*
