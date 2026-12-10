---
id: 11573b49c8a54329459d
title: "Veja dentro de uma página"
order: 75
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

Muitos aplicativos de notas guardam um caderno inteiro em um arquivo binário, e um editor de texto
mostra ruído. Uma página do NoteCraft é uma pasta de arquivos simples, e a visão de código mostra
essa pasta, arquivo por arquivo. Experimente agora: pressione o botão `< >` ao lado desta página.

## O que você verá

À esquerda, **Arquivos nesta página**: primeiro o arquivo da própria página, `index.md`, depois
qualquer outra coisa na pasta. Um arquivo que nada na página usa é marcado como *não usado pela
página*. À direita está o arquivo que você escolheu. Esta é a página que você está lendo, então o
visualizador mostra o próprio texto dela.

O arquivo da página é mostrado por inteiro: seu **cabeçalho** (o id, título, ordem, datas e
configurações da página) e, abaixo dele, o **corpo**. Você pode editar tudo. Pressione o mesmo botão
de novo para fechar a visão, e a página é redesenhada a partir do que você escreveu.

| Arquivo | O que o visualizador mostra | Você pode digitar nele? |
|---|---|---|
| O arquivo da página, `index.md` ou `index.html` | O cabeçalho, e o corpo exatamente como salvo | Tudo |
| Um desenho, `ink.svg` | O texto SVG, com as leituras da própria caneta | Sim, com cuidado |
| Uma imagem | A imagem | Não |
| Outro texto | O texto dele | Não |
| Qualquer outra coisa | O nome, tamanho e tipo | Não |

Um arquivo com mais de 256 KB mostra a primeira parte e avisa.

## O que isso mostra

- Uma página organizada em caixas tem um `div` com `class="nc-box"` em volta de cada caixa.
- Um desenho é um arquivo, `ink.svg`, e o texto da página o nomeia com uma linha.
- Etiquetas e links são texto simples.

Nada fica escondido: se a página mostra algo, um arquivo nesta pasta o contém.

A seguir: [Menus e navegação](../menus-and-moving-around/).

*Esta página foi traduzida por um modelo de inteligência artificial. Correções são bem-vindas.*
