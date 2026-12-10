---
id: 6bdb105625ff72644ff6
title: "Equações"
order: 25
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

O NoteCraft desenha a matemática TeX por conta própria, com fontes matemáticas reais. Toda fórmula
nesta página é texto simples: pressione o botão `< >` para ver o TeX dela.

## Em uma linha, ou sozinha

Na linha: $E = mc^2$, $\frac{a}{b}$ e $\sqrt{x^2+y^2}$ fluem com as palavras. Um bloco próprio é
composto em tamanho maior:

$$
x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}
$$

## Frações, raízes, somas e integrais

$$
\sum_{n=1}^{\infty} \frac{1}{n^2} = \frac{\pi^2}{6}
$$

$$
\int_0^{\infty} e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}
$$

## Matrizes, casos e alinhamento

$$
\begin{pmatrix} a & b \\ c & d \end{pmatrix}^{-1} = \frac{1}{ad-bc}\begin{pmatrix} d & -b \\ -c & a \end{pmatrix}
$$

$$
|x| = \begin{cases} x & x \ge 0 \\ -x & x < 0 \end{cases}
$$

$$
\begin{aligned} (a+b)^2 &= a^2 + 2ab + b^2 \\ (a-b)^2 &= a^2 - 2ab + b^2 \end{aligned}
$$

## Acentos, alfabetos e símbolos

$$
\hat{x} + \vec{v} + \bar{y} \qquad x \in \mathbb{R}, \; \mathcal{L}\{f\}(s) = \int_0^\infty f(t)e^{-st}\,dt
$$

$$
\nabla \cdot \mathbf{E} = \frac{\rho}{\varepsilon_0} \qquad i\hbar\frac{\partial}{\partial t}\Psi = \hat{H}\Psi
$$

## Palavras dentro de uma fórmula

Letras que as fontes matemáticas não têm, como árabe e hebraico, são desenhadas na fonte da página e
se unem como devem:

$$
\text{المعادلة} \; x^2 = 4 \qquad \text{שלום} \; \pi r^2
$$

## Comece a partir de uma lista

Inserir, depois Equação, abre uma lista de equações para começar. Escolha uma e o TeX dela entra no
cursor.

Se uma fórmula estiver errada, o NoteCraft mostra o texto dela em vez de escondê-la.

A seguir: [Etiquetar uma linha](../tag-a-line/).

*Esta página foi traduzida por um modelo de inteligência artificial. Correções são bem-vindas.*
