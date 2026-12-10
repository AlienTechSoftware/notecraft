---
id: f562f43182601864bb9c
title: "Gráficos, Vega e D3"
order: 84
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

O NoteCraft desenha blocos de gráfico Mermaid diretamente na página. Os exemplos abaixo são gráficos
renderizados. Especificações Vega e programas D3 também são formas úteis de descrever gráficos, mas
o NoteCraft atualmente os mantém como código; ele não os executa nem os renderiza como gráficos.

## Gráficos renderizados

### Barras e uma linha

```mermaid
xychart-beta
    title "Páginas escritas a cada mês"
    x-axis [Jan, Fev, Mar, Abr, Mai]
    y-axis "Páginas" 0 --> 100
    bar [20, 38, 55, 72, 90]
    line [12, 29, 48, 68, 86]
```

### Um gráfico de pizza

```mermaid
pie title Como as notas são usadas
  "Escrita" : 45
  "Planejamento" : 30
  "Referência" : 25
```

### Um quadrante

```mermaid
quadrantChart
    title Ideias para experimentar
    x-axis Baixo esforço --> Alto esforço
    y-axis Baixo valor --> Alto valor
    quadrant-1 Fazer em seguida
    quadrant-2 Planejar
    quadrant-3 Pular
    quadrant-4 Talvez
    Links de página: [0.75, 0.82]
    Ferramentas de tinta: [0.58, 0.72]
    Temas: [0.25, 0.3]
```

### Um cronograma

```mermaid
gantt
  title Um pequeno projeto de caderno
  dateFormat YYYY-MM-DD
  section Criar
  Esboçar :done, a1, 2026-10-01, 2d
  Escrever :active, a2, after a1, 3d
  section Revisar
  Compartilhar :a3, after a2, 1d
```

## Origem Vega: um gráfico de barras

Esta especificação é mostrada como código JSON, ainda não desenhada pelo NoteCraft.

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v5.json",
  "data": {
    "values": [
      {"month": "Jan", "pages": 20},
      {"month": "Feb", "pages": 38},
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

## Origem Vega: um gráfico de linhas

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v5.json",
  "data": {
    "values": [
      {"month": "Jan", "pages": 12},
      {"month": "Feb", "pages": 29},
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

## Origem D3: um gráfico de barras

Este JavaScript é o código-fonte de um gráfico D3. O NoteCraft exibe o código, mas não o executa.

```javascript
const data = [
  { month: "Jan", pages: 20 },
  { month: "Feb", pages: 38 },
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

## Origem D3: um gráfico de linhas

```javascript
const data = [
  { month: "Jan", pages: 12 },
  { month: "Feb", pages: 29 },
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

Use os blocos Mermaid renderizados para ver gráficos na página. Mantenha os exemplos Vega e D3 como
código até o NoteCraft oferecer suporte a esses formatos.

A seguir: [Da direita para a esquerda](../right-to-left/).

*Esta página foi traduzida por um modelo de inteligência artificial. Correções são bem-vindas.*
