# Escopo da versão 0.6.0-alpha.1

O que ficou fora, e por quê. O que não está aqui nem em [Recursos](recursos.md) não
foi implementado; se um texto do projeto disser o contrário, é um erro a relatar.

| Fora | Motivo |
| --- | --- |
| Controle de alterações (*track changes*) | Exige um segundo documento CRDT só com sugestões e regras aplicadas pelo anfitrião. Feito pela metade, perderia texto. O Git, as versões locais e a comparação lado a lado cobrem a revisão por enquanto |
| Busca no Semantic Scholar | Crossref, arXiv, DOI e Zotero já respondem à mesma pergunta. Saiu também do roadmap |
| macOS verificado | Ninguém do projeto testou em um Mac. O código que trata do macOS continua, sem promessa e sem binário publicado |
| Assinatura de código e MSIX | Um certificado custa e pertence a uma pessoa ou empresa. Sem ele, o SmartScreen do Windows avisa na primeira vez; o `SHA256SUMS.txt` permite conferir o arquivo |
| TeX, Typst e Pandoc dentro do instalador | São programas grandes, com atualizações próprias. O instalador oferece instalar cada um pela origem oficial |
| Modo Rápido (*Fast Mode*) para Typst | O PDF do Typst leva cerca de 130 ms entre salvar e aparecer; ele é a prévia |
| Mapa exato de saltos em Typst e Markdown | Nem o `typst` nem o `pandoc` escrevem um mapa como o SyncTeX. O salto associa as palavras do PDF às do texto e pode errar no que o documento gera |
| Versões reduzidas com *Cargo features* | Retirar código do binário impediria a pessoa de voltar atrás. Os módulos dormem durante o uso e voltam com um clique ([Configuração](configuracao.md#módulos)) |
| Cliente na web e servidor de terceiros | A colaboração é entre computadores de quem escreve |
