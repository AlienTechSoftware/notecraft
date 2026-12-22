---
title: Mermaid-diagramok
---

# Mermaid-diagramok

Írj egy diagramot Mermaid-szövegként egy kerített blokkba. A NoteCraft az aktuális témában
rajzolja meg a blokkot az oldalon; a szöveg szerkesztéséhez nyisd meg az oldal forrását a **< >**
gombbal.

## Folyamatábra

```mermaid
flowchart TD
  Start[Írj egy jegyzetet] --> Save{Mentve?}
  Save -->|igen| Ready[Folytasd]
  Save -->|még nem| Wait[Várj egy kicsit]
  Wait --> Save
```

## Szekvencia

```mermaid
sequenceDiagram
  Író->>Oldal: Gépelj be egy sort
  Oldal->>Fájlok: Az oldal mentése
  Fájlok-->>Oldal: Mentve
  Oldal-->>Író: Írj tovább
```

## Gondolattérkép

```mermaid
mindmap
  root((Egy jegyzetfüzet))
    Oldalak
      Szavak
      Egyenletek
    Rajzok
      Alakzatok
      Tinta
    Fájlok
      Képek
      Mellékletek
```

## Állapotdiagram

```mermaid
stateDiagram-v2
  [*] --> Kész
  Kész --> Szerkesztés: gépelés
  Szerkesztés --> Mentve: szünet
  Mentve --> Szerkesztés: újabb gépelés
  Mentve --> [*]
```

## Kördiagram

```mermaid
pie title Oldalak ebben a bemutatóban
  "Írás" : 4
  "Rajzolás" : 2
  "Fájlok" : 2
```

Minden blokk önálló diagram. A szöveg az oldalfájlban marad, így képszerkesztő nélkül is
módosítható vagy másolható.

Következő: [Diagramok, Vega és D3](../charts-vega-d3/).

*Ezt az oldalt egy MI-modell fordította. A javításokat szívesen fogadjuk.*
