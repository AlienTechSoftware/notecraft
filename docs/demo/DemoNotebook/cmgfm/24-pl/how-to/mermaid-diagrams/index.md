---
id: 4522ac4675d5d31c6018
title: "Diagramy Mermaid"
order: 82
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

Napisz diagram jako tekst Mermaid wewnątrz bloku kodu. NoteCraft narysuje ten blok bezpośrednio na
stronie w bieżącym motywie; otwórz źródło strony przyciskiem **< >**, aby edytować jego treść.

## Schemat blokowy

```mermaid
flowchart TD
  Start[Napisz notatkę] --> Save{Zapisano?}
  Save -->|tak| Ready[Pisz dalej]
  Save -->|jeszcze nie| Wait[Zrób krótką przerwę]
  Wait --> Save
```

## Diagram sekwencji

```mermaid
sequenceDiagram
  Autor->>Strona: Wpisz wiersz
  Strona->>Pliki: Zapisz stronę
  Pliki-->>Strona: Zapisano
  Strona-->>Autor: Pisz dalej
```

## Mapa myśli

```mermaid
mindmap
  root((Notatnik))
    Strony
      Słowa
      Równania
    Rysunki
      Kształty
      Pismo odręczne
    Pliki
      Obrazy
      Załączniki
```

## Diagram stanów

```mermaid
stateDiagram-v2
  [*] --> Gotowa
  Gotowa --> Edycja: pisanie
  Edycja --> Zapisana: pauza
  Zapisana --> Edycja: ponowne pisanie
  Zapisana --> [*]
```

## Wykres kołowy

```mermaid
pie title Strony w tym przewodniku
  "Pisanie" : 4
  "Rysowanie" : 2
  "Pliki" : 2
```

Każdy blok to osobny diagram. Tekst pozostaje w pliku strony, więc można go zmienić lub skopiować
bez użycia edytora grafiki.

Dalej: [Wykresy, Vega i D3](../charts-vega-d3/).

*Ta strona została przetłumaczona przez model sztucznej inteligencji. Poprawki są mile widziane.*
