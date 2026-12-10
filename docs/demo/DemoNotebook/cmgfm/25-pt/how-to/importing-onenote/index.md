---
id: b8d0ad718335d5155595
title: "Importar o OneNote para o NoteCraft"
order: 95
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

O leitor nativo do NoteCraft importa seções do OneNote compatíveis para o seu formato de pastas
simples. A origem permanece inalterada. As seções que ele não consegue ler são listadas com passos
de recuperação; abra cada uma no OneNote e salve-a como uma seção `.one` antes de tentar de novo.
Desbloqueie primeiro as seções protegidas por senha.

Em **Arquivo > Abrir**, use as duas ações de importação:

- **Importar pasta de cadernos** importa uma árvore de pastas completa.
- **Importar arquivo** importa um único arquivo de seção `.one`.

![Ações de importação](assets/import-open.png)

## Importar pasta de cadernos

Escolha **Importar pasta de cadernos** e selecione uma pasta como `2026`. O nome da pasta vira o nome
do caderno. Pastas aninhadas viram grupos de seções, e arquivos `.one` viram seções. Páginas e
páginas aninhadas mantêm seus nomes e hierarquia.

## Importar arquivo

Escolha **Importar arquivo** e selecione um arquivo `.one`. O NoteCraft cria um caderno com o nome do
arquivo e coloca a seção importada dentro dele.

## O que acontece durante a importação

O NoteCraft cria o destino dentro da pasta de cadernos configurada, abre o caderno importado após uma
importação bem-sucedida e o adiciona a Abertos recentemente. Os arquivos originais do OneNote nunca
são alterados. Uma caixa de diálogo de progresso mostra a seção atual e permite cancelar com
segurança.

Se já existe um caderno com o mesmo nome, o NoteCraft evita sobrescrevê-lo adicionando um sufixo no
estilo do Windows: `2026`, `2026 (1)`, `2026 (2)` e assim por diante.

As importações de pasta percorrem pastas aninhadas. Pastas viram grupos de seções, arquivos `.one`
viram seções, e páginas e páginas aninhadas mantêm seus nomes e hierarquia.

![Visão do caderno](assets/imported-notebook.png)

Enquanto uma importação está em andamento, o NoteCraft mostra uma caixa de diálogo de progresso com o
tema atual, a seção atual, a contagem de progresso e um botão Cancelar importação.

![Progresso da importação](assets/import-progress.png)

Seções criptografadas ou sem suporte são relatadas no `import-errors.txt` do caderno importado. As
seções legíveis ainda abrem quando uma pasta contém uma mistura de arquivos legíveis e sem suporte.

*Esta página foi traduzida por um modelo de inteligência artificial. Correções são bem-vindas.*
