---
id: 16b6556df79b189d0ae9
title: "Wykresy, Vega i D3"
order: 84
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

NoteCraft rysuje bloki wykresów Mermaid bezpośrednio na stronie. Poniższe przykłady to wykresy
renderowane przez aplikację. Specyfikacje Vega i programy D3 również dobrze nadają się do
opisywania wykresów, jednak NoteCraft przechowuje je obecnie wyłącznie jako kod; nie uruchamia ich
ani nie rysuje z nich wykresów.

## Renderowane wykresy

### Słupki i linia

```mermaid
xychart-beta
    title "Strony zapisane w każdym miesiącu"
    x-axis [Sty, Lut, Mar, Kwi, Maj]
    y-axis "Strony" 0 --> 100
    bar [20, 38, 55, 72, 90]
    line [12, 29, 48, 68, 86]
```

### Wykres kołowy

```mermaid
pie title Jak wykorzystywane są notatki
  "Pisanie" : 45
  "Planowanie" : 30
  "Materiały źródłowe" : 25
```

### Wykres ćwiartkowy

```mermaid
quadrantChart
    title Pomysły do wypróbowania
    x-axis Mały nakład pracy --> Duży nakład pracy
    y-axis Mała wartość --> Duża wartość
    quadrant-1 Zrób jako pierwsze
    quadrant-2 Zaplanuj
    quadrant-3 Pomiń
    quadrant-4 Może później
    Linki do stron: [0.75, 0.82]
    Narzędzia pisma: [0.58, 0.72]
    Motywy: [0.25, 0.3]
```

### Harmonogram

```mermaid
gantt
  title Mały projekt notatnika
  dateFormat YYYY-MM-DD
  section Tworzenie
  Szkic :done, a1, 2026-10-01, 2d
  Pisanie :active, a2, after a1, 3d
  section Przegląd
  Udostępnienie :a3, after a2, 1d
```

## Źródło Vega: wykres słupkowy

Ta specyfikacja jest wyświetlana jako źródło JSON i nie jest jeszcze rysowana przez NoteCraft.

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v5.json",
  "data": {
    "values": [
      {"month": "Sty", "pages": 20},
      {"month": "Lut", "pages": 38},
      {"month": "Mar", "pages": 55}
    ]
  },
  "mark": "bar",
  "encoding": {
    "x": {"field": "month", "type": "ordinal"},
    "y": {"field": "pages", "type": "quantitative"}
  }
}
```

## Źródło Vega: wykres liniowy

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v5.json",
  "data": {
    "values": [
      {"month": "Sty", "pages": 12},
      {"month": "Lut", "pages": 29},
      {"month": "Mar", "pages": 48}
    ]
  },
  "mark": "line",
  "encoding": {
    "x": {"field": "month", "type": "ordinal"},
    "y": {"field": "pages", "type": "quantitative"}
  }
}
```

## Źródło D3: wykres słupkowy

Ten kod JavaScript stanowi źródło wykresu D3. NoteCraft wyświetla kod, ale go nie wykonuje.

```javascript
const data = [
  { month: "Sty", pages: 20 },
  { month: "Lut", pages: 38 },
  { month: "Mar", pages: 55 }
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

## Źródło D3: wykres liniowy

```javascript
const data = [
  { month: "Sty", pages: 12 },
  { month: "Lut", pages: 29 },
  { month: "Mar", pages: 48 }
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

Korzystaj z renderowanych bloków Mermaid, aby oglądać wykresy bezpośrednio na stronie. Przykłady
Vega i D3 przechowuj jako kod do czasu, aż NoteCraft doda obsługę tych formatów.

Dalej: [Od prawej do lewej](../right-to-left/).

*Ta strona została przetłumaczona przez model sztucznej inteligencji. Poprawki są mile widziane.*
