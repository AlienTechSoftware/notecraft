---
id: 2443e92db54b2a501692
title: "Abrir uma página a partir de um link"
order: 90
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

## Planejado: links que abrem o NoteCraft

Está planejado que o NoteCraft ofereça suporte a links que abrem uma página específica de um caderno
a partir de um navegador, e-mail, chat ou outro aplicativo. O sistema operacional usará o tipo de
link `notecraft:` para iniciar o NoteCraft e passar a ele a página a abrir. Dependendo do seu sistema
operacional e navegador, pode ser solicitado que você confirme antes de o aplicativo abrir.

Este recurso **ainda não está disponível**. O NoteCraft atualmente não registra `notecraft:` no seu
sistema operacional nem trata um link externo navegando até a página dele. Copiar o link de uma
página do NoteCraft não significa que ele possa ser aberto a partir de um navegador hoje.

## Como o registro está planejado para funcionar

- **Instalador do Windows:** registrar o NoteCraft durante a instalação e remover esse registro
  quando o NoteCraft for desinstalado.
- **ZIP portátil do Windows:** oferecer uma ação separada **Registrar links do NoteCraft** que você
  escolhe executar, além de uma forma de desfazê-la. Apenas extrair o ZIP não registrará o link.
- **macOS:** declarar o tipo de link no pacote do aplicativo NoteCraft.
- **Linux:** instalar uma associação de aplicativo de desktop para o tipo de link.

O registro apenas informa ao sistema operacional qual aplicativo pode receber um link. O NoteCraft
também precisa encontrar o caderno e a página correspondentes, tratar links quando já está em
execução e explicar com clareza quando um caderno ou uma página não for encontrado. Esse tratamento
também faz parte do recurso planejado.

*Esta página foi traduzida por um modelo de inteligência artificial. Correções são bem-vindas.*
