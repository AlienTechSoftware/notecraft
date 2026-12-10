---
id: f336644c5154690fbaf7
title: "Sincronização e backup"
order: 60
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

O NoteCraft não tem sincronização própria nem conta. Um caderno é uma pasta de arquivos pequenos,
então coloque sua pasta de cadernos onde sua ferramenta de sincronização já procura: OneDrive,
Dropbox, Google Drive, iCloud Drive, Syncthing, um compartilhamento de rede ou um repositório git.
Nenhuma delas precisa entender o NoteCraft. Elas copiam arquivos.

## Por que funciona

- **Um arquivo por página.** Editar uma página reescreve um arquivo pequeno, então duas máquinas
  raramente tocam nos mesmos bytes.
- **Gravações atômicas.** Uma página é gravada em um arquivo temporário e renomeada sobre o antigo,
  então um cliente de sincronização nunca vê uma página pela metade.
- **Nomes curtos e seguros.** Nomes de pasta têm no máximo 64 caracteres, caminhos no máximo 255, e
  nada que o Windows recuse é gravado.
- **Cópias em conflito são percebidas.** Quando uma ferramenta de sincronização deixa uma cópia em
  conflito ao lado de uma página, o verificador a relata: **Arquivo**, depois **Verificar**, ou
  `notecraft-cli check` em um terminal.

## Backup

Um backup é uma cópia da pasta. Não há mais nada para exportar.

## Histórico da página

Abra **Histórico**, depois **Versões da página**, para revisar e restaurar cópias salvas desta
página. Para recuperar uma página, seção ou grupo de seções excluído, abra **Histórico**, depois
**Lixeira do caderno**. Essas ferramentas funcionam neste dispositivo e não substituem um backup
separado do caderno.

## O que não é tratado

O NoteCraft não mescla duas versões de uma página. Se sua ferramenta de sincronização criar uma
cópia em conflito, você decide qual versão manter.

A seguir: [Deixe do seu jeito](../make-it-yours/).

*Esta página foi traduzida por um modelo de inteligência artificial. Correções são bem-vindas.*
