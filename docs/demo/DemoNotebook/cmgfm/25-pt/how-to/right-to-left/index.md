---
id: fd279646bb2f0d318809
title: "Da direita para a esquerda"
order: 80
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

Árabe, hebraico, persa e urdu são lidos da direita. O NoteCraft os desenha assim: as letras se unem,
uma linha delas pende da borda direita, e uma linha que mistura as duas direções é disposta pelo
algoritmo Unicode, então um preço mantém o número na ordem certa:

السعر 123 ريال

As fontes que tornam isso possível vêm com o aplicativo, então a linha acima parece a mesma em uma
máquina sem nenhuma fonte árabe instalada. Hebraico e hindi também têm suas próprias fontes
incluídas:

שלום עולם

नमस्ते दुनिया

## Três direções, três controles

| Controle | Onde | O que define |
|---|---|---|
| **Página** | **Página Inicial**, depois **Direção** | Em que sentido a página inteira é lida. Uma linha sem letras próprias segue essa direção |
| **Parágrafo** | O menu de alinhamento em **Texto básico** | Em que sentido o parágrafo em que está o cursor é lido |
| **Sequência de texto** | **Mais...** no grupo Direção | Em que sentido a seleção é lida, ou o que você digita em seguida |

A direção da página é própria do NoteCraft; os aplicativos de onde as pessoas vêm não têm essa
configuração, e um caderno escrito em árabe precisa de uma.

## Onde a configuração é guardada

No próprio texto. A direção de uma página é `dir: rtl` no front matter de uma página Markdown ou uma
tag meta em uma página HTML. A direção de um parágrafo é um caractere invisível no início, a marca
Unicode da direita para a esquerda ou da esquerda para a direita. As duas sobrevivem a qualquer outro
editor.

Os grupos árabe, persa, urdu e hebraico deste caderno são escritos da direita para a esquerda por
inteiro. Abra um em [a página inicial](../../../00-start/welcome/) e compare.

*Esta página foi traduzida por um modelo de inteligência artificial. Correções são bem-vindas.*
