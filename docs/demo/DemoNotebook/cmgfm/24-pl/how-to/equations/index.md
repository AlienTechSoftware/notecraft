---
id: 29ed7754a1b48b3bc3bb
title: "Równania"
order: 25
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

NoteCraft samodzielnie rysuje zapis matematyczny TeX przy użyciu prawdziwych czcionek matematycznych. Każdy wzór na tej stronie jest zwykłym tekstem: naciśnij przycisk `< >`, aby zobaczyć jego kod TeX.

## W wierszu lub w osobnym bloku

W wierszu: $E = mc^2$, $\frac{a}{b}$ oraz $\sqrt{x^2+y^2}$ płyną razem ze słowami. Osobny blok jest składany większym stopniem pisma:

$$
x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}
$$

## Ułamki, pierwiastki, sumy i całki

$$
\sum_{n=1}^{\infty} \frac{1}{n^2} = \frac{\pi^2}{6}
$$

$$
\int_0^{\infty} e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}
$$

## Macierze, przypadki i wyrównanie

$$
\begin{pmatrix} a & b \\ c & d \end{pmatrix}^{-1} = \frac{1}{ad-bc}\begin{pmatrix} d & -b \\ -c & a \end{pmatrix}
$$

$$
|x| = \begin{cases} x & x \ge 0 \\ -x & x < 0 \end{cases}
$$

$$
\begin{aligned} (a+b)^2 &= a^2 + 2ab + b^2 \\ (a-b)^2 &= a^2 - 2ab + b^2 \end{aligned}
$$

## Akcenty, alfabety i symbole

$$
\hat{x} + \vec{v} + \bar{y} \qquad x \in \mathbb{R}, \; \mathcal{L}\{f\}(s) = \int_0^\infty f(t)e^{-st}\,dt
$$

$$
\nabla \cdot \mathbf{E} = \frac{\rho}{\varepsilon_0} \qquad i\hbar\frac{\partial}{\partial t}\Psi = \hat{H}\Psi
$$

## Słowa wewnątrz wzoru

Litery, których nie ma w czcionkach matematycznych, takie jak arabskie i hebrajskie, są rysowane czcionką strony i łączą się tak, jak powinny:

$$
\text{المعادلة} \; x^2 = 4 \qquad \text{שלום} \; \pi r^2
$$

## Zacznij od listy

Wybór **Wstaw**, a następnie **Równanie** otwiera listę gotowych równań na start. Wybierz jedno z nich, a jego kod TeX zostanie wstawiony w miejscu kursora.

Jeśli wzór zawiera błąd, NoteCraft wyświetla jego tekst zamiast go ukrywać.

Dalej: [Oznacz wiersz](../tag-a-line/).

*Ta strona została przetłumaczona przez model sztucznej inteligencji. Poprawki są mile widziane.*
