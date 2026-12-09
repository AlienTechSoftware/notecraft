---
id: 83b5778a0f6626feb41c
title: "Od prawej do lewej"
order: 80
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

Języki arabski, hebrajski, perski i urdu czyta się od prawej do lewej. NoteCraft rysuje je w ten
właśnie sposób: litery łączą się ze sobą, wiersz zaczyna się przy prawej krawędzi, a wiersz
łączący oba kierunki jest układany zgodnie z algorytmem Unicode, dzięki czemu cena zachowuje
prawidłową kolejność cyfr:

السعر 123 ريال

Czcionki, które to umożliwiają, są dostarczane razem z aplikacją, więc powyższy wiersz wygląda tak
samo nawet na komputerze bez zainstalowanych czcionek arabskich. Języki hebrajski i hindi również
mają własne dołączone czcionki:

שלום עולם

नमस्ते दुनिया

## Trzy kierunki, trzy ustawienia

| Ustawienie | Gdzie je znaleźć | Co określa |
|---|---|---|
| **Strona** | **Start**, następnie **Kierunek** | Kierunek czytania całej strony. Wiersz bez własnych liter przejmuje to ustawienie |
| **Akapit** | Menu wyrównania w grupie **Tekst podstawowy** | Kierunek czytania akapitu, w którym znajduje się kursor |
| **Fragment tekstu** | **Więcej...** w grupie Kierunek | Kierunek czytania zaznaczenia lub tekstu, który zaraz wpiszesz |

Kierunek całej strony to własna funkcja NoteCraft; aplikacje, z których przechodzą użytkownicy,
nie mają takiego ustawienia, a notatnik pisany po arabsku go potrzebuje.

## Gdzie zapisywane jest ustawienie

W samym tekście. Kierunek strony zapisywany jest jako `dir: rtl` w nagłówku strony Markdown lub
jako znacznik meta na stronie HTML. Kierunek akapitu to jeden niewidoczny znak na jego początku:
znak Unicode kierunku od prawej do lewej lub od lewej do prawej. Oba zapisy przetrwają otwarcie
w dowolnym innym edytorze.

Grupy arabska, perska, urdu i hebrajska w tym notatniku są napisane w całości od prawej do lewej.
Otwórz jedną z nich ze [strony początkowej](../../../00-start/welcome/) i porównaj.

*Ta strona została przetłumaczona przez model sztucznej inteligencji. Poprawki są mile widziane.*
