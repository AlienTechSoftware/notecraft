---
id: 249c650ac1046281cb51
title: "Diagramok, Vega és D3"
order: 84
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

A NoteCraft a Mermaid-diagramblokkokat közvetlenül az oldalon rajzolja meg. Az alábbi példák
megjelenített diagramok. A Vega-specifikációk és a D3-programok szintén hasznos módjai a diagramok
leírásának, de a NoteCraft ezeket jelenleg kódként tárolja; nem futtatja és nem jeleníti meg őket
diagramként.

## Megjelenített diagramok

### Oszlopok és egy vonal

```mermaid
xychart-beta
    title "Havonta írt oldalak"
    x-axis [Jan, Febr, Márc, Ápr, Máj]
    y-axis "Oldalak" 0 --> 100
    bar [20, 38, 55, 72, 90]
    line [12, 29, 48, 68, 86]
```

### Kördiagram

```mermaid
pie title Mire használjuk a jegyzeteket
  "Írás" : 45
  "Tervezés" : 30
  "Referencia" : 25
```

### Negyedes diagram

```mermaid
quadrantChart
    title Kipróbálandó ötletek
    x-axis Kis ráfordítás --> Nagy ráfordítás
    y-axis Kis érték --> Nagy érték
    quadrant-1 Következő lépés
    quadrant-2 Tervezd meg
    quadrant-3 Hagyd ki
    quadrant-4 Talán
    Oldalhivatkozások: [0.75, 0.82]
    Tintaeszközök: [0.58, 0.72]
    Témák: [0.25, 0.3]
```

### Ütemterv

```mermaid
gantt
  title Egy kis jegyzetfüzet-projekt
  dateFormat YYYY-MM-DD
  section Készítés
  Vázlat :done, a1, 2026-10-01, 2d
  Írás :active, a2, after a1, 3d
  section Áttekintés
  Megosztás :a3, after a2, 1d
```

## Vega-forrás: oszlopdiagram

Ez a specifikáció JSON-forrásként látszik, a NoteCraft még nem rajzolja meg.

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v5.json",
  "data": {
    "values": [
      {"month": "Jan", "pages": 20},
      {"month": "Febr", "pages": 38},
      {"month": "Márc", "pages": 55}
    ]
  },
  "mark": "bar",
  "encoding": {
    "x": {"field": "month", "type": "ordinal"},
    "y": {"field": "pages", "type": "quantitative"}
  }
}
```

## Vega-forrás: vonaldiagram

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v5.json",
  "data": {
    "values": [
      {"month": "Jan", "pages": 12},
      {"month": "Febr", "pages": 29},
      {"month": "Márc", "pages": 48}
    ]
  },
  "mark": "line",
  "encoding": {
    "x": {"field": "month", "type": "ordinal"},
    "y": {"field": "pages", "type": "quantitative"}
  }
}
```

## D3-forrás: oszlopdiagram

Ez a JavaScript egy D3-diagram forráskódja. A NoteCraft megjeleníti a kódot, de nem futtatja.

```javascript
const data = [
  { month: "Jan", pages: 20 },
  { month: "Febr", pages: 38 },
  { month: "Márc", pages: 55 }
];

const svg = d3.select("svg")
  .attr("width", 400)
  .attr("height", 260);
const x = d3.scaleBand()
  .domain(data.map(d => d.month))
  .range([0, 360])
  .padding(0.15);
const y = d3.scaleLinear()
  .domain([0, d3.max(data, d => d.pages)])
  .range([220, 0]);

svg.selectAll("rect")
  .data(data)
  .join("rect")
  .attr("x", d => x(d.month))
  .attr("y", d => y(d.pages))
  .attr("width", x.bandwidth())
  .attr("height", d => 220 - y(d.pages));
```

## D3-forrás: vonaldiagram

```javascript
const data = [
  { month: "Jan", pages: 12 },
  { month: "Febr", pages: 29 },
  { month: "Márc", pages: 48 }
];

const svg = d3.select("svg")
  .attr("width", 400)
  .attr("height", 260);
const x = d3.scalePoint()
  .domain(data.map(d => d.month))
  .range([20, 360]);
const y = d3.scaleLinear()
  .domain([0, d3.max(data, d => d.pages)])
  .range([220, 0]);
const line = d3.line()
  .x(d => x(d.month))
  .y(d => y(d.pages));

svg.append("path")
  .datum(data)
  .attr("fill", "none")
  .attr("stroke", "currentColor")
  .attr("d", line);
```

A diagramokat a megjelenített Mermaid-blokkokban láthatod az oldalon. A Vega- és D3-példákat tartsd
meg kódként, amíg a NoteCraft nem támogatja ezeket a formátumokat.

Következő: [Jobbról balra](../right-to-left/).

*Ezt az oldalt egy MI-modell fordította. A javításokat szívesen fogadjuk.*
