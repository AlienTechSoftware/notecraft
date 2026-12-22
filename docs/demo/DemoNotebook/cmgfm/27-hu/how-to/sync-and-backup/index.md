---
id: 51c3dbd2097ac5149a7a
title: "Szinkronizálás és biztonsági mentés"
order: 60
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

A NoteCraftnak nincs saját szinkronizálása és fiókja. A jegyzetfüzet kis fájlokból álló mappa,
ezért tedd a jegyzetfüzeteid mappáját oda, ahol a szinkronizáló eszközöd már keres: OneDrive,
Dropbox, Google Drive, iCloud Drive, Syncthing, hálózati megosztás vagy git-tároló. Egyiknek sem
kell értenie a NoteCrafthoz. Fájlokat másolnak.

## Miért működik

- **Oldalanként egy fájl.** Egy oldal szerkesztése egyetlen kis fájlt ír újra, így két gép
  ritkán nyúl ugyanazokhoz a bájtokhoz.
- **Atomi írás.** Az oldal egy ideiglenes fájlba íródik, majd a régi helyére nevezik át, így a
  szinkronizáló kliens soha nem lát félig megírt oldalt.
- **Rövid, biztonságos nevek.** A mappanevek legfeljebb 64, az elérési utak legfeljebb 255
  karakteresek, és soha nem íródik ki semmi, amit a Windows elutasít.
- **Az ütközési másolatok nem maradnak észrevétlenek.** Ha egy szinkronizáló eszköz ütközési
  másolatot hagy egy oldal mellett, az ellenőrző jelzi: **Fájl**, majd **Ellenőrzés**, vagy
  `notecraft-cli check` egy terminálból.

## Biztonsági mentés

A biztonsági mentés a mappa másolata. Semmi mást nem kell exportálni.

## Az oldal előzményei

Nyisd meg az **Előzmények**, majd az **Oldalverziók** elemet az oldal mentett másolatainak
áttekintéséhez és visszaállításához. Egy törölt oldal, szakasz vagy szakaszcsoport
visszaállításához nyisd meg az **Előzmények**, majd a **Jegyzetfüzet lomtára** elemet. Ezek az
eszközök ezen az eszközön működnek, és nem helyettesítik a jegyzetfüzet külön biztonsági mentését.

## Amit nem kezel

A NoteCraft nem fésüli össze egy oldal két változatát. Ha a szinkronizáló eszközöd ütközési
másolatot készít, te döntöd el, melyik változatot tartod meg.

Következő: [Tedd a magadévá](../make-it-yours/).

*Ezt az oldalt egy MI-modell fordította. A javításokat szívesen fogadjuk.*
