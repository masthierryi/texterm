# Recursos

O que o texterm faz, por assunto, com os limites de cada parte. O que ficou fora está em
[Scope](../en/scope.md), em inglês, e [cada comando](commands.md) tem a sua linha: como abrir e se usa a rede.
[Como cada recurso funciona](how-it-works.md) tem o uso, as opções e o que há por trás de cada um.

## Três formatos, um jeito de trabalhar

Menus, atalhos, snippets, cores, janelas de inserir e compilação seguem o arquivo aberto. O que um
formato não tem aparece apagado.

| | LaTeX | Typst | Markdown |
| --- | --- | --- | --- |
| PDF | Automático ou por receita | `typst` | Pandoc, com LaTeX, Typst, WeasyPrint ou wkhtmltopdf |
| Compilar ao salvar | ✅ | ✅ | ✅ |
| Modo Rápido | ✅ | O PDF é a prévia | ✅ |
| Rascunho, preâmbulo guardado, cache de TikZ | ✅ | — | — |
| Saltos entre texto e PDF | Palavra a palavra, pelo SyncTeX | Melhor esforço | Melhor esforço |

## 📝 Escrever

- Edição padrão ou **Vim** (Normal, Inserção, Visual e comandos).
- **Snippets** por formato, com campos encadeados e contexto: um pode valer só em fórmula, só em um
  ambiente ou só no começo da linha.
- **Sugestões** de comandos, ambientes, símbolos desenhados, citações, rótulos, arquivos e comandos
  do próprio projeto; em um `.bib`, dos tipos e campos de cada entrada.
- **Parênteses que crescem**: ao fechar um com uma fração dentro, os dois viram `\left( … \right)`.
  Digitar `(`, `[` ou `$` sobre uma seleção a envolve.
- **Janelas de inserir**: símbolos (`Alt+S`), equações com prévia (`Alt+E`), tabelas e matrizes como
  em uma planilha (`Alt+T`), referências (`Alt+R`), imagens coladas (`Ctrl+Alt+V`) ou arrastadas.
- **Ajuda para escrever** (`Alt+H`): diga o que quer, como *uma equação em cima da outra*, e ela mostra o
  código para o documento aberto, pronto para inserir, ao lado do mesmo em LaTeX ou Typst.
- **O desenho no programa dele.** *Inserir > Editar desenho em outro programa* abre o desenho em
  TikZ ou CeTZ sob o cursor no TikZiT, no KTikZ ou em outro, que
  [você instala à parte](configuration.md#desenhos); cada gravação lá volta como uma edição aqui.
- **Estrutura** do documento inteiro, **dobras**, e uma seleção que vira um arquivo próprio
  (botão direito ou `Ctrl+Shift+X`).
- **Ortografia** em vários idiomas ao mesmo tempo e **gramática** por uma tabela de erros comuns em
  português, inglês e espanhol. As duas sem rede.
- **Verificação ao digitar**: ambientes e chaves que não fecham, arquivos que faltam, rótulos
  repetidos, referências e citações que nada define, e comandos cujo pacote falta, acrescentado com
  um clique.

*Limite:* a verificação se cala quando não tem certeza, como em uma classe que não conhece.

## ⚡ Modo Rápido

![Modo Rápido](../../assets/screenshots/fast.png)

O documento desenhado no próprio texto, sem compilar: seções, fórmulas, tabelas, figuras, teoremas,
listas, bibliografia, sumário e, em Markdown, o que o GitHub mostra. O cursor entra em um bloco e o
código volta.

**Visão de página**: uma folha no lugar do código, para escrever nela, ou ao lado, para ler.

![Uma página ao lado do código](../../assets/screenshots/page-beside.png)

*Limite:* não é o TeX. As quebras são as escritas no texto, não as que o TeX calcularia, e o que ele
não conhece aparece como código.

## 🔧 Compilar

- **Automático**: motor, bibliografia e índice são escolhidos lendo o documento, sem Perl nem
  `latexmk`. As suas receitas ficam em [recipes.toml](configuration.md#receitas).
- Os auxiliares ficam fora do projeto: só o PDF volta.
- Tantas passadas quantas o TeX pedir; a bibliografia, só quando mudou.
- **Rascunho** (`F6`): uma passada, sem as figuras, o TikZ e as listagens que se escolher pular.
- Problemas com arquivo e linha, percorridos com `Alt+F8`, no idioma da interface; o registro
  inteiro ao lado.
- O Typst mantém o programa aberto, e a espera antes de cada compilação segue o que o documento
  custa.

## 📄 PDF

Uma página ou todas em coluna, seleção, links, cores do tema ou invertidas, um papel envelhecido
para leituras longas, e uma janela própria para um segundo monitor. Compilar de novo não muda a página nem a rolagem.

**Dois cliques em uma palavra levam à mesma palavra do outro lado.** Medido com TeX de verdade em
documentos que não serviram de ajuste: 99,80 % exatos do PDF para o texto e 99,88 % no outro
sentido. Em Typst e Markdown, cerca de 96 % em 36 documentos.

## 📁 Projeto

- **Versões locais**, com nome (`Ctrl+Alt+S`) e automáticas, comparadas e restauradas arquivo por
  arquivo, sem Git.
- **Git** (`F10`): mudanças, commits, ramos, histórico, conflitos e sincronização; e quem tem acesso
  ao repositório no GitHub, GitLab, Gitea e Forgejo.
- **Referências** do projeto, Crossref, arXiv, DOI, Zotero e Mendeley.
- **Modelos**: dezoito com o programa, uma galeria com mais, e os seus.
- **Outros programas**: importar do Word, LibreOffice, HTML, EPUB e outros e exportar para eles, pelo Pandoc. O
  que não atravessou é listado.
- Recuperação do que não foi salvo depois de uma queda, e comparação lado a lado quando outro
  programa muda um arquivo aberto.

*Limite:* o Mendeley, as pessoas do GitHub, GitLab e Gitea, e a galeria foram testados contra
imitações desses serviços, e não com contas reais.

## 👥 Colaboração online

O mesmo texto ao mesmo tempo, com cursores, comentários na margem, sugestões, chat e, se o anfitrião
permitir, compilação para quem não tem TeX. Sem conta e sem servidor nosso. Veja [Colaboração online](collaboration.md).

## 🤖 IA, só para quem quiser

Desligada de fábrica. Conversa (`F9`), sugestões ao digitar e **Explicar com a IA** em um problema,
com um modelo local ([Ollama](https://ollama.com)) ou um serviço que fale a API da OpenAI.

**Ela nunca escreve no documento sozinha.** Todo código sugerido abre como uma comparação, e só
**Aceitar** muda o texto, como uma edição que se desfaz.

![Uma correção como comparação](../../assets/screenshots/proposal.png)

*Limite:* testada contra um servidor simulado, e não com modelos reais.

## 🎨 Aparência

Sete estilos de interface, cada um com um tema escuro e um claro próprios; mais de trinta temas de
cores, e os do [Zed](https://zed.dev); painéis em qualquer lado; emoji em cores; português e inglês;
Mica e Acrylic no Windows. Sons opcionais.

![O estilo de terminal](../../assets/screenshots/tui.png)
