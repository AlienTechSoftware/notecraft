---
id: 9340046917414fc209c0
title: "Jobbról balra"
order: 80
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

Az arab, a héber, a perzsa és az urdu jobbról olvasandó. A NoteCraft így is rajzolja meg őket: a
betűk összekapcsolódnak, a soruk a jobb szélről indul, és a két irányt keverő sort a Unicode
algoritmusa rendezi el, így egy ár a számát helyes irányban tartja:

السعر 123 ريال

Az ezt lehetővé tevő betűtípusok az alkalmazással együtt érkeznek, így a fenti sor ugyanúgy néz
ki egy olyan gépen is, amelyre nincs arab betűtípus telepítve. A hébernek és a hindinek is
megvannak a saját beépített betűtípusai:

שלום עולם

नमस्ते दुनिया

## Három irány, három vezérlő

| Vezérlő | Hol | Mit állít be |
|---|---|---|
| **Oldal** | **Kezdőlap**, majd az **Alapszöveg** csoport **Oldalbeállítás** menüje | Merre olvasandó az egész oldal. A saját betű nélküli sor ezt követi |
| **Bekezdés** | Az igazítás menüje vagy az **Oldalbeállítás** menü az **Alapszöveg** csoportban | Merre olvasandó az a bekezdés, amelyben a kurzor áll |
| **Szövegrész** | **Továbbiak...** az **Alapszöveg** csoportban | Merre olvasandó a kijelölés, vagy amit legközelebb gépelsz |

Az oldal iránya a NoteCraft saját beállítása; azokban az alkalmazásokban, ahonnan az emberek
érkeznek, nincs ilyen beállítás, egy arabul írt jegyzetfüzetnek pedig szüksége van rá.

## Hol tárolódik a beállítás

Magában a szövegben. Az oldal iránya egy Markdown-oldal elején lévő fejlécben `dir: rtl`, egy
HTML-oldalon pedig egy meta címke. A bekezdés iránya egyetlen láthatatlan karakter az elején, a
Unicode jobbról balra vagy balról jobbra jele. Mindkettő túlél bármely más szerkesztőt.

Ennek a jegyzetfüzetnek az arab, perzsa, urdu és héber csoportja végig jobbról balra íródott.
Nyisd meg az egyiket [a kezdőoldalról](../../../00-start/welcome/), és hasonlítsd össze.

*Ezt az oldalt egy MI-modell fordította. A javításokat szívesen fogadjuk.*
