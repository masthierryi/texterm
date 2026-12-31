# Todos os recursos

O que cada comando faz, como abrir e se usa a rede. A tecla é a de fábrica, e muda em
[`keybinds.toml`](configuration.md#atalhos). Todo comando também atende pelo nome na paleta de comandos
(`Ctrl+Shift+P`). As explicações e os limites estão em [Recursos](features.md), e o que é enviado, e
para onde, em [Privacidade e rede](privacy.md).

Um comando cujo módulo está desligado sai dos menus: veja [Módulos](configuration.md#módulos).

## Arquivos e projetos

| Recurso | Como abrir | O que faz | Usa a rede? |
| --- | --- | --- | --- |
| **Novo documento** | **Arquivo**, `Ctrl+N` | Um arquivo vazio, no formato escolhido ao salvar. | Não |
| **Criar arquivo temporário** | **Arquivo** | Um arquivo para testar algo, fora do projeto. | Não |
| **Novo projeto...** | **Arquivo** | Um projeto a partir de um modelo: os do programa, os seus ou os da galeria. | Só **Mais modelos** e **Importar**: o endereço da galeria nas configurações |
| **Abrir arquivo...** | **Arquivo**, `Ctrl+O` | Abre um `.tex`, `.typ`, `.md`, `.bib` ou outro arquivo de texto. | Não |
| **Abrir pasta (projeto)** | **Arquivo**, `Ctrl+Alt+O` | Abre uma pasta, com a árvore e o documento principal. | Não |
| **Ir para qualquer coisa** | `Ctrl+P` | Acha arquivos, títulos, rótulos e comandos ao digitar. | Não |
| **Paleta de comandos** | `Ctrl+Shift+P` | Executa pelo nome qualquer comando desta página. | Não |
| **Reabrir a aba fechada** | `Ctrl+Shift+T` ou a paleta de comandos | Traz de volta a última aba fechada. | Não |
| **Salvar** | **Arquivo**, `Ctrl+S` | Grava o arquivo. Uma comparação abre se outro programa o mudou. | Não |
| **Salvar como...** | **Arquivo**, `Ctrl+Shift+S` | Grava com outro nome. | Não |
| **Salvar automaticamente** | **Arquivo** | Salva sozinho quando a digitação para. | Não |
| **Salvar versão...** | **Arquivo**, `Ctrl+Alt+S` | Uma cópia do projeto com nome, no histórico local. | Não |
| **Histórico de versões...** | **Arquivo** | Compara as versões e restaura arquivo por arquivo. | Não |
| **Importar (Word, LibreOffice, HTML, EPUB e outros)...** | **Arquivo** | Converte o documento de outro programa para LaTeX, Typst ou Markdown, pelo Pandoc, e lista o que não atravessou. | Não |
| **Exportar (Word, LibreOffice, HTML, EPUB e outros)...** | **Arquivo** | O caminho inverso, pelo Pandoc. | Só se o documento citar uma imagem de outro endereço, que o Pandoc busca |
| **Árvore do projeto** | **Exibir**, `Ctrl+Shift+E` | Os arquivos: criar, renomear, mover, filtrar e mostrar na pasta do sistema. | Não |
| **Sair** | **Arquivo**, `Ctrl+Q` | Fecha o programa e pergunta sobre o que não foi salvo. | Não |

## Escrever

| Recurso | Como abrir | O que faz | Usa a rede? |
| --- | --- | --- | --- |
| **Desfazer** | **Editar**, `Ctrl+Z` | Desfaz a última edição. | Não |
| **Refazer** | **Editar**, `Ctrl+Y` | Refaz a edição. | Não |
| **Localizar** | `Ctrl+F` | Busca no documento. | Não |
| **Substituir...** | `Ctrl+H` | Troca o que foi achado, um por um ou tudo. | Não |
| **Localizar o próximo** | `Ctrl+F3` | A próxima ocorrência, sem abrir a busca. | Não |
| **Localizar o anterior** | `Ctrl+Shift+F3` | A ocorrência anterior. | Não |
| **Ir para a linha...** | `Ctrl+G` | Vai a uma linha pelo número. | Não |
| **Selecionar a linha** | `Ctrl+L` | De novo, pega também a linha seguinte. | Não |
| **Duplicar a linha** | `Shift+Alt+Down` | Copia a linha para baixo. | Não |
| **Excluir a linha** | `Ctrl+Shift+K` | Remove a linha. | Não |
| **Aumentar o recuo das linhas** | `Ctrl+]` | Um passo à direita. | Não |
| **Diminuir o recuo das linhas** | `Ctrl+[` | Um passo à esquerda. | Não |
| **Comentar linha** | `Ctrl+/` | Comenta as linhas, ou as traz de volta. | Não |
| **Negrito** | **Editar**, `Ctrl+B` | Com as marcas do formato. | Não |
| **Itálico** | **Editar**, `Ctrl+I` | Com as marcas do formato. | Não |
| **Cor do texto** | **Editar**, `Ctrl+Shift+C` | Colore a seleção, em LaTeX e Typst. | Não |
| **Recuo inteligente** | **Editar**, `Ctrl+Shift+I` | Recua o que está dentro de cada ambiente, em LaTeX. | Não |
| **Mostrar sugestões** | `Ctrl+Space` | Completa comandos, citações, rótulos e arquivos. | Não |
| **Mover a seleção para um arquivo novo...** | Botão direito no texto, `Ctrl+Shift+X` | A seleção vira um arquivo, incluído no lugar dela. | Não |
| **Estrutura** | **Exibir**, `Ctrl+Shift+O` | Os títulos do documento inteiro; um clique leva a um deles. | Não |
| **Recolher** | `Ctrl+Shift+[` ou a seta ao lado da linha | Esconde ou mostra uma seção ou um ambiente. | Não |
| **Recolher tudo** | `Ctrl+Alt+[` | Todos. | Não |
| **Expandir tudo** | `Ctrl+Alt+]` | Mostra tudo de novo. | Não |
| **Modo Vim** | **Editar** ou o nome do modo na barra de baixo | Normal, Inserção, Visual e comandos. | Não |
| **Corretor ortográfico** | **Editar** | Sublinha palavras desconhecidas, em vários idiomas ao mesmo tempo. | Só **Baixar** um dicionário: `raw.githubusercontent.com` |
| **Corretor gramatical** | **Editar** | Sublinha erros comuns, por uma tabela do programa. | Não |
| **Editar dicionário** | **Arquivo** | As palavras que você aceita. | Não |
| **Editar snippets** | **Arquivo** | As palavras curtas que viram um texto maior. | Não |

### Vim

Além dos movimentos, dos operadores `d c y > <`, dos objetos de texto, do `.` e dos registradores:

| Teclas | O que fazem |
| --- | --- |
| `:w` `:q` `:q!` | Salvar; fechar a aba; sair sem salvar. |
| `:wq` `:x` | Salvar e fechar a aba. |
| `:42` `:$` | Ir a uma linha, ou à última. |
| `/` `?` `n` `N` | Buscar para baixo ou para cima, e de novo no mesmo sentido ou no outro. |
| `*` `#` | O lugar seguinte ou o anterior da palavra sob o cursor. |
| `:s/a/b/` `:%s/a/b/g` | Substituir na linha, nas linhas selecionadas ou no documento inteiro. `:2,5s` e `:.,$s` dizem as linhas; as opções são `g`, `i` e `I`. |
| `f` `t` `F` `T` `;` `,` | Achar uma letra na linha, e de novo no mesmo sentido ou no outro. |
| `dj` `dk` `dG` `d}` `d{` | Apagar as linhas para baixo, para cima ou até o fim, ou até o fim ou o começo do parágrafo. O mesmo com `c` e `y`. |
| `>>` `<<` `>j` `<G` | Aumentar e diminuir o recuo de linhas. |

A busca é uma expressão regular, escrita como no Vim: `\(a\|b\)`, `x\+`, `\<palavra\>`, ou `(a|b)` depois de
`\v`. Na substituição, `&` é o que foi achado, `\1` o primeiro grupo e `\r` uma linha nova. O que não acha nada
como expressão é procurado como foi digitado, e assim `/\section` e `/\begin{` acham os comandos.

## Inserir

| Recurso | Como abrir | O que faz | Usa a rede? |
| --- | --- | --- | --- |
| **Símbolos...** | **Inserir**, `Alt+S` | Símbolos pelo desenho ou pelo nome. | Não |
| **Equação...** | **Inserir**, `Alt+E` | Uma equação, com prévia enquanto se escreve. | Não |
| **Tabela...** | **Inserir**, `Alt+T` | Tabelas e matrizes como em uma planilha. Edita a que está sob o cursor. | Não |
| **Referência...** | **Inserir**, `Alt+R` | Cita do projeto, do Zotero e do Mendeley, ou acha um artigo e o acrescenta. | Só a busca fora do projeto: `api.crossref.org`, `export.arxiv.org`, `doi.org`, `api.zotero.org`, `api.mendeley.com` |
| **Ajuda para escrever...** | **Ajuda**, ao lado da referência rápida; `Alt+H` | Acha como escrever algo pelo que você quer: *uma equação em cima da outra*, *duas imagens lado a lado*. Cada jeito traz o código para o documento aberto, com **Inserir**, e ao lado o mesmo em LaTeX ou Typst. | Não |
| **Colar imagem da área de transferência** | **Inserir**, `Ctrl+Alt+V` | Salva a imagem e escreve a figura. | Não |
| **Editar desenho em outro programa** | **Inserir** | O desenho em TikZ ou CeTZ sob o cursor, em outro programa, como o TikZiT, que [você instala à parte](configuration.md#desenhos). | Não |

## Compilar e o PDF

| Recurso | Como abrir | O que faz | Usa a rede? |
| --- | --- | --- | --- |
| **Compilar tudo** | **Compilação**, `Ctrl+Enter` | Gera o PDF, com tantas passadas quantas precisar. | Só o que o documento pede: pacotes do Typst (`packages.typst.org`), imagens de outros endereços em Markdown, e o MiKTeX, se configurado para instalar pacotes |
| **Rascunho** | **Compilação**, `F6` | Uma passada rápida, sem imagens, em LaTeX. | Como em **Compilar tudo** |
| **Compilar ao salvar** | **Compilação** | Compila cada vez que o arquivo é salvo. | Como em **Compilar tudo** |
| **Editar receitas** | **Arquivo**. A seta ao lado de compilar seleciona uma | As suas etapas de compilação. | Não |
| **Recompilar do zero** | **Compilação** | Compila sem o que as últimas compilações deixaram. | Como em **Compilar tudo** |
| **Limpar o cache deste projeto** | **Compilação** | Exclui os arquivos de compilação deste projeto, que ficam fora dele. | Não |
| **Definir como documento principal** | **Compilação** | Compila sempre este arquivo, seja qual for o aberto. | Não |
| **Limpar o documento principal selecionado** | **Compilação** | O principal volta a ser achado pela leitura do projeto. | Não |
| **Painel de problemas** | **Exibir**, `F7` | Erros e avisos com arquivo e linha, e o registro inteiro. | Não |
| **Próximo problema** | `Alt+F8` | Vai ao próximo no texto. | Não |
| **Problema anterior** | `Shift+Alt+F8` | Vai ao anterior. | Não |
| **Visualizador de PDF** | **Exibir**, `F8` | O PDF ao lado do texto. As teclas dele estão em **Ajuda > Guia da interface e do PDF**. | Só um clique em um link, que abre o navegador |
| **PDF em janela separada** | **Exibir** | Para um segundo monitor. | Não |
| **Mostrar no PDF** | `Ctrl+Alt+J` ou o botão direito no texto | Vai à palavra sob o cursor. Dois cliques no PDF fazem a volta. | Não |

## Modo Rápido

| Recurso | Como abrir | O que faz | Usa a rede? |
| --- | --- | --- | --- |
| **Modo Rápido** | **Compilação**, `Ctrl+Shift+V` ou **Código / Rápido** nas barras | O documento desenhado no próprio texto, sem compilar. | Não |
| **Renderizar** | `F5`, no Modo Rápido | Mostra o código e o desenha de novo. | Não |
| **Visão de página** | **Compilação** | Escrever em uma folha de papel. | Não |
| **Página ao lado do código** | **Compilação** | A folha à direita do código. | Não |
| **Faixa de visualização contínua** | **Exibir** | A fórmula sob o cursor, abaixo do texto. | Não |

## Trabalhar com outras pessoas

| Recurso | Como abrir | O que faz | Usa a rede? |
| --- | --- | --- | --- |
| **Sugerir uma mudança...** | **Editar** | Uma mudança na seleção, para alguém aceitar. Na primeira vez, pede o nome que os outros verão. | Em uma sessão, para os participantes. Fora dela, só quando você envia o projeto pelo Git ou por uma pasta na nuvem |
| **Sugestões...** | **Editar** ou **Revisar sugestões** no aviso | Um aviso diz quem sugeriu algo. Abre a comparação, com **Aceitar**, **Recusar**, **Pular** e a anterior ou a próxima. **1 de 5** lista todas. | Como acima |
| **Hospedar / Configurar colaboração** | **Ferramentas** | Abre este projeto a outras pessoas, que escrevem ao mesmo tempo. O módulo vem desligado. | Sim, para os participantes: Tailscale ou uma conexão direta, que pode usar um relay |
| **Entrar em um projeto...** | **Ferramentas** | Entra na sessão de outra pessoa, com o convite. | Sim, para o anfitrião |
| **Conversa da sessão** | **Ferramentas**, durante uma sessão | Mensagens entre os participantes. | Sim, para os participantes |
| **Painel do Git** | **Ferramentas**, `F10` | Mudanças, commits, ramos, histórico e conflitos. | Só buscar, receber e enviar, com o remoto do repositório |
| **Pessoas com acesso** | No painel do Git | Quem pode ler ou gravar no repositório, com convite e remoção. | Sim, para o servidor do repositório |

## IA

| Recurso | Como abrir | O que faz | Usa a rede? |
| --- | --- | --- | --- |
| **Assistente de IA** | **Ferramentas**, `F9` | Uma conversa sobre o documento. O que ela escreve abre como comparação. O módulo vem desligado. | Sim, para o endereço que você definir. Com o Ollama, fica neste computador |
| **Sugestão de IA** | **Ferramentas**; `Alt+\` pede uma agora | Sugere a continuação da frase. `Tab` aceita. | Como acima |
| **Explicar com a IA** | Em um problema | Pergunta sobre um erro da compilação. | Como acima |

## A janela

| Recurso | Como abrir | O que faz | Usa a rede? |
| --- | --- | --- | --- |
| **Configurações** | **Arquivo**, `Ctrl+,` | Todas as opções, com uma busca. | Não |
| **Importar estilo…** | **Configurações > Aparência** | Instala um estilo de interface a partir de um ZIP. | Não |
| **Modo offline** | **Configurações > Geral > Rede** | Recusa todo pedido que sairia do computador. | Não |
| **Tema...** | `Alt+Shift+T` | Seleciona as cores, com prévia. | Não |
| **Alternar entre claro e escuro** | `Alt+Shift+L` | O outro tema do par. | Não |
| **Editar temas** | **Arquivo** | O arquivo com as suas cores. | Não |
| **Editar atalhos** | **Arquivo** | O arquivo com os atalhos. | Não |
| **barra de menus** | **Exibir** | Sempre à vista, só com o ponteiro sobre ela, ou oculta. | Não |
| **Barra de estado** | **Exibir** | A barra de baixo. | Não |
| **Mostrar ou ocultar abas** | a paleta de comandos | As abas dos arquivos abertos. | Não |
| **Números de linha** | **Exibir** | Os números ao lado do texto. | Não |
| **Números de linha relativos** | **Exibir** | Contados a partir do cursor, para o Vim. | Não |
| **Quebrar linhas** | **Exibir**, `Alt+Z` | Linhas longas continuam abaixo. | Não |
| **Texto maior** | `Ctrl+Plus` | O tamanho do texto. | Não |
| **Texto menor** | `Ctrl+Minus` | O tamanho do texto. | Não |
| **Tamanho padrão do texto** | `Ctrl+0` | Volta ao tamanho de costume. | Não |
| **Alternar o lado esquerdo** | `F1` | Esconde ou mostra os painéis desse lado. | Não |
| **Alternar o lado inferior** | `F2` | O mesmo, embaixo. | Não |
| **Alternar o lado superior** | `F3` | O mesmo, em cima. | Não |
| **Alternar o lado direito** | `F4` | O mesmo, à direita. | Não |
| **Sempre no topo** | **Exibir** | Mantém a janela sobre as outras. | Não |

## Ajuda

| Recurso | Como abrir | O que faz | Usa a rede? |
| --- | --- | --- | --- |
| **Primeiros passos** | **Ajuda** | O essencial, em poucos cartões. | Não |
| **Guia de atalhos** | **Ajuda**, `F11` | Todos os atalhos, como estão agora. | Não |
| **Guia de snippets** | **Ajuda**, `F11` | Todos os snippets, com o que escrevem. | Não |
| **Guia da interface e do PDF** | **Ajuda** | As teclas dos painéis e do PDF. | Não |
| **Compiladores e instalação** | **Ajuda** | Quais programas cada formato precisa. | Não |
| **Sobre o texterm** | **Ajuda** | A versão, as licenças e o código-fonte. | Só um clique em um link, que abre o navegador |
