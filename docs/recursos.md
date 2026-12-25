# Recursos

O que o texterm faz, por assunto, com os limites de cada parte. O que ficou fora está
em [Escopo](escopo.md).

## Os três formatos

Menus, atalhos, snippets, cores, janelas de inserir e compilação seguem o arquivo
aberto. O que um formato não tem aparece apagado.

| | LaTeX | Typst | Markdown |
| --- | --- | --- | --- |
| PDF | Automático ou por receita | `typst` | Pandoc, com LaTeX, Typst, WeasyPrint ou wkhtmltopdf |
| Compilar ao salvar | Sim | Sim | Sim |
| Modo Rápido | Sim | Não: o PDF é a prévia | Sim |
| Rascunho, preâmbulo guardado, cache de TikZ | Sim | — | — |
| Saltos entre texto e PDF | Palavra a palavra, pelo SyncTeX | Melhor esforço | Melhor esforço |

## Escrever

- Edição padrão ou **Vim** (Normal, Inserção, Visual e comandos).
- **Snippets** por formato, com campos encadeados e contexto: uma sigla vale só em
  fórmula, só em um ambiente ou só no começo da linha.
- **Sugestões** de comandos, ambientes, símbolos desenhados, citações, rótulos,
  arquivos e comandos próprios do projeto.
- **Fórmulas que se fecham sozinhas**: escolher um trecho e digitar `(`, `[` ou `$` o
  envolve; ao fechar um parêntese com uma fração dentro, ele vira `\left( … \right)`.
- **Dobras** de seções, listagens, TikZ, comentários e ambientes.
- **Inserir**: símbolos pelo nome ou pela aparência (`Alt+S`), equações com prévia
  (`Alt+E`), tabelas e matrizes como em uma planilha (`Alt+T`), referências (`Alt+R`),
  imagens coladas (`Ctrl+Alt+V`) ou arrastadas.
- **Ortografia** em vários idiomas ao mesmo tempo e **gramática** por uma
  tabela de erros frequentes (concordância, crase, palavras trocadas ou repetidas), em
  português, inglês e espanhol; as duas sem rede.
- **Verificação ao digitar**: ambiente ou chave que não fecha, arquivo que falta,
  rótulo repetido.
- **Ir para qualquer coisa** (`Ctrl+P`) e **qualquer comando** (`Ctrl+Shift+P`).

## Modo Rápido

Desenha no próprio texto, sem compilar: seções, fórmulas, tabelas, figuras,
teoremas, listas, bibliografia, sumário e, em Markdown, tudo que o GitHub mostra. O
cursor entra em um bloco e o código volta.

**Visão de página**: a folha no lugar do código, para escrever nela, ou ao lado, para
ler: parágrafos inteiros, a letra da interface e as quebras de página e de coluna do
texto.

*Limite:* não é o TeX. As quebras são as escritas no texto, não as que o TeX
calcularia, e pacotes que ele não conhece aparecem como código.

## Compilar

- O modo **automático** escolhe motor, bibliografia e índice lendo o documento, sem
  Perl nem `latexmk`. Receitas próprias, em [recipes.toml](configuracao.md#receitas).
- Auxiliares fora da pasta do projeto: só o PDF volta, e uma pasta sincronizada
  continua limpa.
- O número de passadas é o que o TeX pede; a bibliografia só roda se mudou.
- **Rascunho** (`F6`): uma passada, sem figuras, TikZ e listagens, à escolha.
- Problemas com arquivo e linha, navegáveis por `Alt+F8`, no idioma da interface; o
  registro completo ao lado.
- Typst mantém o programa aberto; o PDF aparece cerca de 130 ms depois de salvar.

## PDF

Página única ou contínua, seleção de texto, links, busca de página, cores do tema ou
invertidas, transparência e janela própria para um segundo monitor. Recompilar não
muda a página nem a rolagem.

Dois cliques em uma palavra levam ao texto, e o contrário também. Medido com TeX de
verdade em documentos que não serviram de ajuste: 99,80 % das palavras no lugar exato
do PDF para o texto e 99,88 % no outro sentido. Em Typst e Markdown, cerca de 96 % em
36 documentos.

## Projeto

- **Versões locais** com nome (`Ctrl+Alt+S`) e automáticas, comparadas e restauradas
  arquivo por arquivo, sem Git.
- **Git** (`F10`): mudanças, commits, ramos, histórico, conflitos e sincronização.
- **Referências** do projeto, Crossref, arXiv, DOI e Zotero; **sincronizar a
  biblioteca** a espelha em `zotero.bib`.
- **Dezoito modelos** com capa, e os seus.
- Recuperação do que não foi salvo depois de uma queda, e aviso quando outro programa
  muda um arquivo aberto, com a comparação dos dois textos.

## Colaboração

Várias pessoas no mesmo texto, cursores, comentários na margem, chat com `@menções`
e, se o anfitrião quiser, compilação no computador dele. Sem conta e sem servidor de
terceiros. Veja [Colaboração](colaboracao.md).

## Inteligência artificial

Desligada de fábrica. Conversa (`F9`) e sugestões no texto com um modelo local
([Ollama](https://ollama.com)) ou um serviço compatível com a API da OpenAI.

*Limite:* testada contra um servidor simulado, não com modelos reais.

## Aparência

Vinte e sete temas de cores e os do Zed, claro e escuro conforme o sistema; seis
estilos de interface e os seus; painéis em qualquer lado; emoji em cores; interface em
português e inglês; no Windows, fundo Mica e Acrylic. Sons opcionais.
