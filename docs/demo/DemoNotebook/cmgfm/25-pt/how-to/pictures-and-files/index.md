---
id: a21607d4f30dad8c4a50
title: "Imagens e arquivos"
order: 40
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

Arraste um arquivo do gerenciador de arquivos para esta página. O NoteCraft pergunta o que fazer com
ele:

- **Inserir a imagem**: uma cópia vai para a pasta `assets` desta página e a página a mostra.
- **Anexar o arquivo**: a mesma cópia, mostrada como um link.
- **Vincular ao arquivo onde ele está**: nada é copiado, e o link quebra se o arquivo se mover.

**Inserir**, depois **Imagem** ou **Arquivo**, faz o mesmo e pede para você soltar o arquivo.

## Onde ele vai

```text
pictures-and-files/
  index.md
  assets/
    diagram.png
    budget.xlsx
```

A imagem viaja com a página: mova a pasta, e a imagem vai junto. Os nomes são ajustados para serem
seguros em todos os sistemas operacionais, dois arquivos nunca compartilham um nome, e um arquivo
com mais de 512 MB é recusado.

## Colar

Uma tabela copiada de outro aplicativo de notas ou de uma planilha é colada como tabela. Para colar
uma imagem, clique na página e pressione **Ctrl+V**. O NoteCraft salva uma cópia na pasta `assets`
da página e a insere na nota.

## Impressões

Alguns aplicativos conseguem renderizar um PDF ou um documento como imagens na sua página. O
NoteCraft ainda não consegue; um PDF que você anexa é mantido como arquivo, e a caixa de diálogo
avisa.

A seguir: [Dois formatos de página](../page-formats/).

*Esta página foi traduzida por um modelo de inteligência artificial. Correções são bem-vindas.*

![Ink](ink.svg)
