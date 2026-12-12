---
id: 52a5e081f7de730b83cb
title: "Діаграми, Vega і D3"
order: 84
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

NoteCraft малює блоки діаграм Mermaid просто на сторінці. Наведені нижче приклади це
відрендерені діаграми. Специфікації Vega і програми D3 теж добре описують діаграми, але
NoteCraft поки зберігає їх як код; він не виконує їх і не малює з них діаграм.

## Відрендерені діаграми

### Стовпці й лінія

```mermaid
xychart-beta
    title "Сторінок написано щомісяця"
    x-axis [Січ, Лют, Бер, Кві, Тра]
    y-axis "Сторінки" 0 --> 100
    bar [20, 38, 55, 72, 90]
    line [12, 29, 48, 68, 86]
```

### Кругова

```mermaid
pie title Як використовують нотатки
  "Письмо" : 45
  "Планування" : 30
  "Довідка" : 25
```

### Квадранти

```mermaid
quadrantChart
    title Ідеї для спроби
    x-axis Малі зусилля --> Великі зусилля
    y-axis Мала користь --> Велика користь
    quadrant-1 Робити далі
    quadrant-2 Планувати
    quadrant-3 Пропустити
    quadrant-4 Можливо
    Page links: [0.75, 0.82]
    Ink tools: [0.58, 0.72]
    Themes: [0.25, 0.3]
```

### Розклад

```mermaid
gantt
  title Невеликий проєкт блокнота
  dateFormat YYYY-MM-DD
  section Створити
  Ескіз :done, a1, 2026-10-01, 2d
  Написати :active, a2, after a1, 3d
  section Переглянути
  Поділитися :a3, after a2, 1d
```

## Джерело Vega: стовпцева діаграма

Цю специфікацію показано як джерело JSON, NoteCraft поки її не малює.

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v5.json",
  "data": {
    "values": [
      {"month": "Січ", "pages": 20},
      {"month": "Лют", "pages": 38},
      {"month": "Бер", "pages": 55}
    ]
  },
  "mark": "bar",
  "encoding": {
    "x": {"field": "month", "type": "ordinal"},
    "y": {"field": "pages", "type": "quantitative"}
  }
}
```

## Джерело Vega: лінійна діаграма

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v5.json",
  "data": {
    "values": [
      {"month": "Січ", "pages": 12},
      {"month": "Лют", "pages": 29},
      {"month": "Бер", "pages": 48}
    ]
  },
  "mark": "line",
  "encoding": {
    "x": {"field": "month", "type": "ordinal"},
    "y": {"field": "pages", "type": "quantitative"}
  }
}
```

## Джерело D3: стовпцева діаграма

Цей JavaScript це вихідний код діаграми D3. NoteCraft показує код, але не запускає його.

```javascript
const data = [
  { month: "Січ", pages: 20 },
  { month: "Лют", pages: 38 },
  { month: "Бер", pages: 55 }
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

## Джерело D3: лінійна діаграма

```javascript
const data = [
  { month: "Січ", pages: 12 },
  { month: "Лют", pages: 29 },
  { month: "Бер", pages: 48 }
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

Використовуйте відрендерені блоки Mermaid, щоб бачити діаграми на сторінці. Приклади Vega й D3
тримайте як код, доки NoteCraft не додасть підтримку цих форматів.

Далі: [Справа наліво](../right-to-left/).

*Цю сторінку переклав ШІ. Виправлення вітаються.*
