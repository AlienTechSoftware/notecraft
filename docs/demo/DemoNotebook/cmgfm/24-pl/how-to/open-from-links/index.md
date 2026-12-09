---
id: 3bf711defd1646f700f7
title: "Otwieranie strony z linku"
order: 90
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

## Planowane: linki otwierające NoteCraft

Planujemy dodać do NoteCraft obsługę linków otwierających konkretną stronę notatnika z poziomu
przeglądarki, poczty e-mail, komunikatora lub innej aplikacji. System operacyjny użyje schematu
linków `notecraft:`, aby uruchomić NoteCraft i przekazać mu stronę do otwarcia. Zależnie od
systemu operacyjnego i przeglądarki możesz zostać poproszony o potwierdzenie przed uruchomieniem
aplikacji.

Ta funkcja **nie jest jeszcze dostępna**. NoteCraft nie rejestruje obecnie schematu `notecraft:`
w systemie operacyjnym ani nie przechodzi do strony po wywołaniu linku zewnętrznego. Skopiowanie
linku do strony NoteCraft nie oznacza, że można go dziś otworzyć z poziomu przeglądarki.

## Jak planujemy działanie rejestracji

- **Instalator Windows:** zarejestruje NoteCraft podczas instalacji i usunie tę rejestrację przy
  odinstalowywaniu aplikacji.
- **Przenośne archiwum ZIP dla Windows:** udostępni osobne polecenie **Zarejestruj linki
  NoteCraft**, które możesz uruchomić według uznania, oraz możliwość cofnięcia tej operacji. Samo
  rozpakowanie archiwum ZIP nie zarejestruje linku.
- **macOS:** zadeklaruje typ linku w pakiecie aplikacji NoteCraft.
- **Linux:** zainstaluje powiązanie aplikacji desktopowej dla tego typu linku.

Sama rejestracja informuje system operacyjny jedynie o tym, która aplikacja potrafi obsłużyć dany
link. NoteCraft musi ponadto odnaleźć właściwy notatnik i stronę, przekazać link do już działającej
instancji aplikacji oraz jasno wyjaśnić sytuację, gdy notatnika lub strony nie da się odnaleźć. Ta
obsługa również wchodzi w zakres planowanej funkcji.

*Ta strona została przetłumaczona przez model sztucznej inteligencji. Poprawki są mile widziane.*
