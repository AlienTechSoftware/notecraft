---
id: 653cfa6b9e886d19b7f5
title: "Diagramas Mermaid"
order: 82
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

Escreva um diagrama como texto Mermaid em um bloco cercado. O NoteCraft desenha o bloco na página no
tema atual; abra a origem da página com **< >** para editar o texto.

## Fluxograma

```mermaid
flowchart TD
  Start[Escrever uma nota] --> Save{Salvo?}
  Save -->|sim| Ready[Continuar]
  Save -->|ainda não| Wait[Pausar um instante]
  Wait --> Save
```

## Sequência

```mermaid
sequenceDiagram
  Writer->>Page: Digitar uma linha
  Page->>Files: Salvar a página
  Files-->>Page: Salvo
  Page-->>Writer: Continuar escrevendo
```

## Mapa mental

```mermaid
mindmap
  root((Um caderno))
    Páginas
      Palavras
      Equações
    Desenhos
      Formas
      Tinta
    Arquivos
      Imagens
      Anexos
```

## Diagrama de estados

```mermaid
stateDiagram-v2
  [*] --> Pronto
  Pronto --> Editando: digitar
  Editando --> Salvo: pausa
  Salvo --> Editando: digitar de novo
  Salvo --> [*]
```

## Gráfico de pizza

```mermaid
pie title Páginas neste guia
  "Escrita" : 4
  "Desenho" : 2
  "Arquivos" : 2
```

Cada bloco é um diagrama próprio. O texto fica no arquivo da página, então pode ser alterado ou
copiado sem um editor de imagens.

A seguir: [Gráficos, Vega e D3](../charts-vega-d3/).

*Esta página foi traduzida por um modelo de inteligência artificial. Correções são bem-vindas.*
