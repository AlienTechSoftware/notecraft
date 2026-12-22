---
id: 942f3f8c65d31767e597
title: "Egyenletek"
order: 25
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

A NoteCraft maga rajzolja meg a TeX-képleteket, valódi matematikai betűtípusokkal. Az oldalon minden képlet egyszerű szöveg: nyomd meg a `< >` gombot a TeX-forrás megtekintéséhez.

## A sorban vagy önállóan

A sorban: $E = mc^2$, $\frac{a}{b}$ és $\sqrt{x^2+y^2}$ együtt folyik a szavakkal. Az önálló blokk nagyobb méretben jelenik meg:

$$
x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}
$$

## Törtek, gyökök, összegek és integrálok

$$
\sum_{n=1}^{\infty} \frac{1}{n^2} = \frac{\pi^2}{6}
$$

$$
\int_0^{\infty} e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}
$$

## Mátrixok, esetek és igazítás

$$
\begin{pmatrix} a & b \\ c & d \end{pmatrix}^{-1} = \frac{1}{ad-bc}\begin{pmatrix} d & -b \\ -c & a \end{pmatrix}
$$

$$
|x| = \begin{cases} x & x \ge 0 \\ -x & x < 0 \end{cases}
$$

$$
\begin{aligned} (a+b)^2 &= a^2 + 2ab + b^2 \\ (a-b)^2 &= a^2 - 2ab + b^2 \end{aligned}
$$

## Ékezetek, ábécék és szimbólumok

$$
\hat{x} + \vec{v} + \bar{y} \qquad x \in \mathbb{R}, \; \mathcal{L}\{f\}(s) = \int_0^\infty f(t)e^{-st}\,dt
$$

$$
\nabla \cdot \mathbf{E} = \frac{\rho}{\varepsilon_0} \qquad i\hbar\frac{\partial}{\partial t}\Psi = \hat{H}\Psi
$$

## Szavak a képletben

A matematikai betűtípusokból hiányzó betűket, például az arabot és a hébert, az oldal betűtípusa rajzolja meg, és helyesen kapcsolódnak össze:

$$
\text{المعادلة} \; x^2 = 4 \qquad \text{שלום} \; \pi r^2
$$

## Kezdés egy listából

A Beszúrás, majd az Egyenlet megnyit egy listát, amelyből kiindulhatsz. Válassz egyet, és a TeX-kódja a kurzor helyére kerül.

Ha egy képlet hibás, a NoteCraft a szövegét mutatja ahelyett, hogy elrejtené.

Következő: [Sor megcímkézése](../tag-a-line/).

*Ezt az oldalt egy MI-modell fordította. A javításokat szívesen fogadjuk.*
