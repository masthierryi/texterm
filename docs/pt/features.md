# Recursos

Recursos, limites, opções e comandos. Consulte [Escopo](../en/scope.md) para as exclusões.

## Índice

- Visão geral
  - [Três formatos, um jeito de trabalhar](#overview-0)
  - [📝 Escrever](#overview-1)
  - [⚡ Modo Rápido](#overview-2)
  - [🔧 Compilar](#overview-3)
  - [📄 PDF](#overview-4)
  - [📁 Projeto](#overview-5)
  - [👥 Colaboração online](#overview-6)
  - [🤖 IA, só para quem quiser](#overview-7)
  - [🎨 Aparência](#overview-8)
- Como funciona
  - [Escrever](#guide-0)
  - [Ver o documento](#guide-1)
  - [Compilar](#guide-2)
  - [Projeto](#guide-3)
  - [Com outras pessoas](#guide-4)
  - [O programa](#guide-5)
- Comandos
  - [Arquivos e projetos](#command-0)
  - [Escrever](#command-1)
  - [Inserir](#command-2)
  - [Compilar e o PDF](#command-3)
  - [Modo Rápido](#command-4)
  - [Trabalhar com outras pessoas](#command-5)
  - [IA](#command-6)
  - [A janela](#command-7)
  - [Ajuda](#command-8)

<a id="overview-0"></a>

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

<a id="overview-1"></a>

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

<a id="overview-2"></a>

## ⚡ Modo Rápido

![Modo Rápido](../../assets/screenshots/fast.png)

O documento desenhado no próprio texto, sem compilar: seções, fórmulas, tabelas, figuras, teoremas,
listas, bibliografia, sumário e, em Markdown, o que o GitHub mostra. O cursor entra em um bloco e o
código volta.

**Visão de página**: uma folha no lugar do código, para escrever nela, ou ao lado, para ler.

![Uma página ao lado do código](../../assets/screenshots/page-beside.png)

*Limite:* não é o TeX. As quebras são as escritas no texto, não as que o TeX calcularia, e o que ele
não conhece aparece como código.

<a id="overview-3"></a>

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

<a id="overview-4"></a>

## 📄 PDF

Uma página ou todas em coluna, seleção, links, cores do tema ou invertidas, um papel envelhecido
para leituras longas, e uma janela própria para um segundo monitor. Compilar de novo não muda a página nem a rolagem.

**Dois cliques em uma palavra levam à mesma palavra do outro lado.** Medido com TeX de verdade em
documentos que não serviram de ajuste: 99,80 % exatos do PDF para o texto e 99,88 % no outro
sentido. Em Typst e Markdown, cerca de 96 % em 36 documentos.

<a id="overview-5"></a>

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

<a id="overview-6"></a>

## 👥 Colaboração online

O mesmo texto ao mesmo tempo, com cursores, comentários na margem, sugestões, chat e, se o anfitrião
permitir, compilação para quem não tem TeX. Sem conta e sem servidor nosso. Veja [Colaboração online](collaboration.md).

<a id="overview-7"></a>

## 🤖 IA, só para quem quiser

Desligada de fábrica. Conversa (`F9`), sugestões ao digitar e **Explicar com a IA** em um problema,
com um modelo local ([Ollama](https://ollama.com)) ou um serviço que fale a API da OpenAI.

**Ela nunca escreve no documento sozinha.** Todo código sugerido abre como uma comparação, e só
**Aceitar** muda o texto, como uma edição que se desfaz.

![Uma correção como comparação](../../assets/screenshots/proposal.png)

*Limite:* testada contra um servidor simulado, e não com modelos reais.

<a id="overview-8"></a>

## 🎨 Aparência

Sete estilos de interface, cada um com um tema escuro e um claro próprios; mais de trinta temas de
cores, e os do [Zed](https://zed.dev); painéis em qualquer lado; emoji em cores; português e inglês;
Mica e Acrylic no Windows. Sons opcionais.

![O estilo de terminal](../../assets/screenshots/tui.png)

## Como funciona

<a id="guide-0"></a>
<details>
<summary>Escrever</summary>

### Editor
- **Usar:** digite. `Alt+clique` ou `Ctrl+Alt+Up/Down` acrescenta um cursor, menos no modo Vim; `Alt+Up/Down` move a linha.
- **Opções:** `indent_width` (4), `word_wrap`, `line_numbers`, `relative_line_numbers`, `show_column_guide`,
  `editor_font_family`, `editor_font_size`, `undo_grouping` (`smart`, `character`).
- **Por trás:** o texto é uma *rope*, barata de copiar, e por isso desfazer guarda cópias inteiras em vez de uma lista
  de mudanças. Toda edição passa por uma função só. Só as linhas à vista são medidas e desenhadas.

### Modo Vim
- **Usar:** **Editar > Modo Vim**, ou um clique no nome do modo na barra de baixo.
- **Opções:** `editor_mode` (`standard`, `vim`). As teclas estão em [Vim](#command-vim).
- **Por trás:** as teclas se juntam até formar uma frase, verbo, quantidade e alvo, e assim cada movimento novo serve a
  todos os verbos. Os padrões do Vim são traduzidos para a biblioteca `regex`.

### Snippets
- **Usar:** digite a palavra curta e `Tab`; outro `Tab` percorre os campos. `F11` lista todos.
- **Opções:** [`snippets.toml`](configuration.md#snippets): os seus, por formato, com um contexto como `math()`.
- **Por trás:** uma leitura do começo do documento até o cursor diz se ele está em uma fórmula, um ambiente ou um
  comentário. Campos com o mesmo número são espelhos. Nenhum código de snippet é executado.

### Sugestões de comandos
- **Usar:** a lista abre ao digitar; `Ctrl+Space` a pede.
- **Opções:** o módulo `autocomplete`.
- **Por trás:** o que vem antes do cursor diz o que se quer: dentro de `\cite{`, só citações. Os nomes do projeto são
  reunidos em segundo plano, com o que ainda não foi salvo.

### Parênteses que crescem
- **Usar:** feche um parêntese com uma fração dentro, ou digite `(` sobre uma seleção.
- **Opções:** `math_delimiters` (`smart`, `always`, `plain`).
- **Por trás:** ao fechar, o conteúdo é examinado, e só algo alto transforma o par em `\left( … \right)`.

### Ajuda para escrever
- **Usar:** `Alt+H`, diga o que quer, **Inserir**.
- **Opções:** nenhuma.
- **Por trás:** uma tabela de intenções nos dois idiomas, `writing.txt`, com o código em LaTeX e Typst e os pacotes de
  que ele precisa. Sem IA e sem rede.

### Símbolos, equações, tabelas
- **Usar:** `Alt+S`, `Alt+E`, `Alt+T`. Com o cursor em uma equação ou tabela, a janela dela a abre.
- **Opções:** os módulos `symbols`, `equations` e `tables`.
- **Por trás:** as janelas trabalham com uma fórmula ou uma grade, e a escrevem no formato do documento. O que uma
  janela não consegue ler inteiro ela não abre, e assim nada se perde ao gravar.

### Imagens
- **Usar:** `Ctrl+Alt+V` cola uma; ou arraste um arquivo para o texto.
- **Opções:** `image_default_dir` (`images`), `image_default_width` (`0.5`), `image_placement` (`htbp`),
  `image_drop_figure`, `image_include_caption`, `image_include_label`.
- **Por trás:** a imagem é gravada dentro do projeto e a figura dela é escrita. Um nome já usado vira pergunta, com as
  duas imagens à vista.

### Desenhos
- **Usar:** cursor em um desenho TikZ ou CeTZ, **Inserir > Editar desenho em outro programa**.
- **Opções:** `drawing_program` (vazio: achado sozinho). O programa é [instalado à parte](configuration.md#desenhos).
- **Por trás:** o desenho vai para um arquivo à parte; cada gravação lá o troca aqui, como uma edição que se desfaz. Se
  ele também mudou aqui, o texto fica e um aviso conta.

### Estrutura e dobras
- **Usar:** `Ctrl+Shift+O` mostra os títulos; `Ctrl+Shift+[` recolhe; `Ctrl+Shift+X` leva a seleção para um arquivo.
- **Opções:** `show_outline`; `fold_section`, `fold_tikz`, `fold_math` e as outras `fold_…` dizem o que recolhe.
- **Por trás:** uma leitura a partir do arquivo principal, seguindo `\input` e `#include`, dá os títulos de todos os
  arquivos. Uma dobra é um vão no que se mostra: o texto não muda.

### Localizar e ir para
- **Usar:** `Ctrl+F`, `Ctrl+H`; `Ctrl+P` acha arquivos, títulos, rótulos e texto; `Ctrl+Shift+P` executa comandos.
- **Opções:** `search_match_case`, `search_match_accents`. No `Ctrl+P`, o primeiro sinal filtra: `>` comandos,
  `#` seções, `@` rótulos, `%` texto, `:` uma linha.
- **Por trás:** uma lista única, ordenada de novo a cada tecla. O texto dos arquivos é lido em outra thread.

### Ortografia
- **Usar:** ela sublinha; o botão direito propõe, e ensina uma palavra.
- **Opções:** `spell_check`, `spell_languages` (`pt`, `en`), [`dictionary.toml`](configuration.md#dicionário).
- **Por trás:** dicionários do Hunspell, baixados com um clique e lidos aqui. Uma palavra está certa se um dos idiomas a
  aceita. Comandos, fórmulas e código ficam de fora.

### Gramática
- **Usar:** ela sublinha erros comuns, como *haviam muitos*, com o motivo.
- **Opções:** `grammar_check`.
- **Por trás:** uma tabela de sequências curtas de palavras, em português, inglês e espanhol. Sem modelo e sem rede.

### Verificação ao digitar
- **Usar:** os problemas aparecem no texto e no `F7`; um pacote que falta tem um botão que o acrescenta.
- **Opções:** o módulo `linter`.
- **Por trás:** poucos erros, e certos, procurados em segundo plano. Referências, citações e comandos são comparados com
  o que o projeto inteiro define.

</details>

<a id="guide-1"></a>
<details>
<summary>Ver o documento</summary>

### Modo Rápido
- **Usar:** `Ctrl+Shift+V`. O cursor entra em um bloco e o código volta; `F5` mostra todo o código.
- **Opções:** `equation_alignment`, `title_alignment`, `caption_alignment`, `fast_blocks_opacity`,
  `fast_comment_opacity`. Só em LaTeX e Markdown.
- **Por trás:** um leitor próprio corta o texto em blocos e desenha cada um no lugar das linhas dele. Não é o TeX: o que
  ele não conhece continua como código. Um bloco que não mudou não é lido de novo.

### Visão de página
- **Usar:** **Compilação > Visão de página**, para escrever em uma folha, ou **Página ao lado do código**, para ler.
- **Opções:** `page_view` (`off`, `single`, `beside`), `page_columns` (84), `page_share` (0.5).
- **Por trás:** o desenho do Modo Rápido sobre uma folha. Só aparecem as quebras escritas no texto.

### Faixa de visualização contínua
- **Usar:** **Exibir > Faixa de visualização contínua**: a fórmula ou tabela sob o cursor, abaixo do texto.
- **Opções:** `live_preview_strip`.
- **Por trás:** o Modo Rápido, para um bloco só, a cada letra.

### Visualizador de PDF
- **Usar:** `F8`. Com o foco nele: `F` ajusta à largura, `H` à página, `M` uma página ou todas, `I` inverte.
- **Opções:** `pdf_view_mode` (`single`), `pdf_window`, `pdf_bar` (`bottom`, `top`), `pdf_invert_colors`,
  `pdf_recolor_enabled`, `pdf_aged_paper`, `pdf_scrollbar`.
- **Por trás:** o PDFium, em uma thread própria. A página à vista vai primeiro e as vizinhas são preparadas. Cores e papel
  envelhecido existem só na tela: o arquivo não muda.

### Saltos entre texto e PDF
- **Usar:** dois cliques em uma palavra do PDF; `Ctrl+Alt+J` faz o caminho inverso.
- **Opções:** `synctex_focus_editor`, `synctex_focus_pdf`, `synctex_color`.
- **Por trás:** o SyncTeX só sabe a linha. As palavras da página são pareadas com as do código, e assim a décima cópia de
  uma palavra leva à décima. As edições posteriores são seguidas. Typst e Markdown não têm mapa, e só as palavras contam.

</details>

<a id="guide-2"></a>
<details>
<summary>Compilar</summary>

### Compilação
- **Usar:** `Ctrl+Enter`.
- **Opções:** `active_recipe` (`auto`, o nome de [uma sua](configuration.md#receitas), `last_used`),
  `auto_compile_on_save`, `tex_distribution` (`Auto`, `MiKTeX`, `TeX Live`, `Custom`).
- **Por trás:** `auto` lê o preâmbulo para escolher o motor e o programa de bibliografia, sem `latexmk`. Compila em uma
  pasta fora do projeto, repete enquanto o TeX pedir, e traz de volta só o PDF.

### Rascunho
- **Usar:** `F6`.
- **Opções:** `draft_show_images`, `draft_show_tikz`, `draft_show_tables`, `draft_show_listings`,
  `draft_resolve_references`.
- **Por trás:** uma passada do TeX, sem as partes desligadas. Só em LaTeX.

### Compilações mais rápidas
- **Usar:** ligue as opções; depois compile como sempre.
- **Opções:** `precompile_preamble`, `tikz_externalize` (as duas desligadas), `auto_prune_build_cache` (ligada).
- **Por trás:** o TeX grava o estado dele depois do preâmbulo em um `.fmt`, e as próximas compilações partem daí. As
  figuras TikZ ficam guardadas já compiladas. O cache é limpo depois de 50 dias ou 600 MB.

### Typst
- **Usar:** abra um `.typ` e compile. Precisa do programa `typst`.
- **Opções:** `typst_program`, `typst_root`, `typst_font_path`, `typst_pdf_standard` (como `a-2b`), `typst_features`.
- **Por trás:** o `typst watch` fica aberto entre as compilações e refaz só o que mudou.

### Markdown para PDF
- **Usar:** abra um `.md` e compile. Precisa do Pandoc e de um motor.
- **Opções:** `markdown_engine` (`auto`, `lualatex`, `xelatex`, `pdflatex`, `typst`, `weasyprint`, `wkhtmltopdf`),
  `markdown_style` (`github`, `academic`, `plain`), `markdown_style_file`.
- **Por trás:** o Pandoc, com um filtro nosso que desenha o HTML de um README e recusa arquivos de fora do projeto.

### Problemas
- **Usar:** `F7` lista; `Alt+F8` vai ao próximo.
- **Opções:** `show_problems_panel`, `hide_user`.
- **Por trás:** o registro é lido uma vez, acompanhando qual arquivo está aberto, e cada mensagem conhecida vira um texto
  claro no comando recusado. A sua pasta e as chaves ficam ocultas no registro que você copia.

</details>

<a id="guide-3"></a>
<details>
<summary>Projeto</summary>

### Arquivos e gravação
- **Usar:** `Ctrl+Alt+O` abre uma pasta; `Ctrl+S` salva. **Arquivo > Criar arquivo temporário** é para um texto rápido.
- **Opções:** `auto_save` (desligada), com `auto_save_on_pause`, `auto_save_delay_ms` (800), `auto_save_on_switch`,
  `auto_save_on_focus_lost`; `open_last_project`, `hide_build_files`.
- **Por trás:** salvar escreve um arquivo ao lado e só então ele toma o nome, e assim uma queda de energia deixa o antigo
  ou o novo, inteiro. O que não foi salvo vai para um arquivo de recuperação no máximo a cada 15 segundos. Arquivos
  temporários expiram em três dias.

### Versões locais
- **Usar:** `Ctrl+Alt+S` dá nome a uma; **Arquivo > Histórico de versões** compara e restaura.
- **Opções:** `history_interval_mins` (20), `history_max_unpinned` (200).
- **Por trás:** cada conteúdo é guardado uma vez, com o SHA-256 por nome, e uma versão custa só o que mudou. Restaurar
  salva antes o estado de agora.

### Git
- **Usar:** `F10`. **Pessoas com acesso**, dentro dele, convida e remove.
- **Opções:** `git_mode` (`advanced`, `simple`), `git_sync_on_session_end`.
- **Por trás:** o `git` que você tem instalado. O que pode perder algo guarda antes uma versão do projeto. As pessoas vêm
  da API do GitHub, GitLab, Gitea ou Forgejo, com o seu token.

### Referências
- **Usar:** `Alt+R`, busque, cite. Um DOI ou número do arXiv colado é achado direto.
- **Opções:** `zotero_user`, `mendeley_app` ([como conectar](configuration.md#zotero-e-mendeley)).
- **Por trás:** cada biblioteca é lida para o mesmo tipo de entrada BibTeX e escrita no `.bib` do projeto. O Zotero aberto
  neste computador responde sem internet.

### Modelos
- **Usar:** **Arquivo > Novo projeto**.
- **Opções:** a pasta [`templates/`](configuration.md#modelos); `template_index`, o endereço da galeria.
- **Por trás:** arquivos comuns, escritos uma vez e seus daí em diante. Um da galeria só entra se o SHA-256 conferir.

### Importar e exportar
- **Usar:** **Arquivo > Importar** e **Exportar**: Word, LibreOffice, HTML, EPUB e outros.
- **Opções:** `pandoc_program` (vazio: achado sozinho).
- **Por trás:** o Pandoc, dentro do *sandbox* dele. Arquivos de fora do projeto são recusados, e o que não atravessou é
  listado.

</details>

<a id="guide-4"></a>
<details>
<summary>Com outras pessoas</summary>

### Colaboração online
- **Usar:** ligue o módulo, depois **Ferramentas > Hospedar / Configurar colaboração** ou **Entrar em um projeto**.
  [Passo a passo](collaboration.md).
- **Opções:** `collab_bind_mode` (`Localhost`, `Tailscale`, `Direct`), `collab_port` (8420), `collab_logins`,
  `collab_relay` (`public`, `none`, um endereço), `collab_host_compile`, `collab_isolated_copy`, `display_name`.
- **Por trás:** outro processo, `texterm serve`, no computador do anfitrião. O texto é um CRDT (`yrs`), e edições
  simultâneas se juntam sem conflito. **Direct** é um túnel cifrado do [iroh](https://iroh.computer).

### Sugestões de mudança
- **Usar:** selecione e **Editar > Sugerir uma mudança**; os outros revisam em **Editar > Sugestões**.
- **Opções:** `display_name`, o nome que eles veem.
- **Por trás:** um arquivo por pessoa, `suggestions/<nome>.toml`, que viaja pelo Git; em uma sessão, um comentário na
  margem. Ela leva as palavras que substitui, para achá-las de novo. Só **Aceitar** muda o texto.

### IA
- **Usar:** ligue o módulo. `F9` conversa, e um problema tem **Explicar com a IA**. Com **Ferramentas > Sugestão de IA**
  ligada, uma sugestão vem quando a digitação para ou com `Alt+\`, e `Tab` a aceita.
- **Opções:** `ai_base_url` (o Ollama, neste computador), `ai_model`, `ghost_text_enabled` (desligada),
  `ai_include_active_context`.
- **Por trás:** qualquer serviço que fale a API da OpenAI. Ele recebe a sua mensagem, o que você anexa e, se permitido, o
  texto em volta do cursor; para a sugestão ao digitar, também os títulos, o primeiro parágrafo e os nomes que se
  repetem. O que ele escreve abre como uma comparação, e só **Aceitar** muda o documento.

</details>

<a id="guide-5"></a>
<details>
<summary>O programa</summary>

### Estilos
- **Linha de comando:** `texterm --import-style styles/orchard`, a partir da raiz do repositório, instala e ativa o ZIP local. A extensão `.zip` é opcional. O pacote fica na pasta de configuração do Texterm; o ZIP original permanece intacto.
- **Usar:** **Configurações > Aparência**. Code e TUI vêm com o programa; os outros são ZIPs de
  [`styles/`](https://github.com/masthierryi/texterm/tree/main/styles), trazidos por **Importar estilo…**.
- **Opções:** `ui_style`, e as de cada estilo, como `corner_radius` e `border_width`.
- **Por trás:** um pacote é só texto e imagens, lido pelo mesmo código que desenha o Code. Não tem código nem endereço, e
  é conferido antes de qualquer gravação. [Faça um](https://github.com/masthierryi/texterm/blob/main/RICING.md), em inglês.
  `texterm --reset-style` volta ao Code.

### Temas de cores
- **Usar:** `Alt+Shift+T` escolhe, com prévia; `Alt+Shift+L` alterna entre claro e escuro.
- **Opções:** `theme`, `theme_mode` (`single`, `system`), `theme_light`, `theme_dark`,
  [`themes.toml`](configuration.md#cores).
- **Por trás:** um tema diz algumas cores e as outras são derivadas. Os temas do Zed são lidos como são.

### Painéis
- **Usar:** `F1` a `F4` escondem a esquerda, a parte de baixo, a de cima e a direita. **Configurações > Disposição** move
  os painéis.
- **Opções:** [`panels`](configuration.md#painéis), `hide_keys`, `menu_bar_mode` (`hidden`, `hover`, `always`),
  `show_status_bar`.
- **Por trás:** uma lista única, da borda para o meio; cada painel toma a sua parte e o editor fica com o resto. Os
  tamanhos são guardados por projeto.

### Módulos
- **Usar:** **Configurações > Módulos**.
- **Opções:** a tabela [`[modules]`](configuration.md#módulos). IA, colaboração e sons vêm desligados.
- **Por trás:** um bit para cada um. Desligado, um módulo não abre thread, não carrega nada e sai dos menus.

### Arquivos de configuração
- **Usar:** `Ctrl+,`, ou edite os [arquivos](configuration.md): eles valem ao salvar.
- **Opções:** `language` (`auto`), `advanced_tabs`.
- **Por trás:** TOML comum. O programa mantém os seus comentários, e um arquivo com erro nunca é substituído.

### Rede e chaves
- **Usar:** **Configurações > Geral > Rede** tem o modo offline e a lista de quem usa a rede.
- **Opções:** `offline` (desligada), `offline_blocks_session` (ligada).
- **Por trás:** todo pedido passa por uma porta só, `network.rs`, e um teste falha se algum não passar. As chaves ficam no
  cofre do sistema, nunca em um arquivo. [Privacidade](privacy.md).

### Linha de comando
- **Usar:** `texterm ARQUIVO` ou `texterm PASTA`.
- **Opções:** `serve`, `--import-style ZIP_OR_NAME`, `--reset-style`, `--install-dictionary`, `--bench`, `--check-fast-mode`, `--version`, `--help`.
- **Por trás:** uma tabela em `cli.rs`, e `--help` a imprime.

</details>

## Comandos

<a id="command-0"></a>
<details>
<summary>Arquivos e projetos</summary>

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

</details>

<a id="command-1"></a>
<details>
<summary>Escrever</summary>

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

<a id="command-vim"></a>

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

</details>

<a id="command-2"></a>
<details>
<summary>Inserir</summary>

| Recurso | Como abrir | O que faz | Usa a rede? |
| --- | --- | --- | --- |
| **Símbolos...** | **Inserir**, `Alt+S` | Símbolos pelo desenho ou pelo nome. | Não |
| **Equação...** | **Inserir**, `Alt+E` | Uma equação, com prévia enquanto se escreve. | Não |
| **Tabela...** | **Inserir**, `Alt+T` | Tabelas e matrizes como em uma planilha. Edita a que está sob o cursor. | Não |
| **Referência...** | **Inserir**, `Alt+R` | Cita do projeto, do Zotero e do Mendeley, ou acha um artigo e o acrescenta. | Só a busca fora do projeto: `api.crossref.org`, `export.arxiv.org`, `doi.org`, `api.zotero.org`, `api.mendeley.com` |
| **Ajuda para escrever...** | **Ajuda**, ao lado da referência rápida; `Alt+H` | Acha como escrever algo pelo que você quer: *uma equação em cima da outra*, *duas imagens lado a lado*. Cada jeito traz o código para o documento aberto, com **Inserir**, e ao lado o mesmo em LaTeX ou Typst. | Não |
| **Colar imagem da área de transferência** | **Inserir**, `Ctrl+Alt+V` | Salva a imagem e escreve a figura. | Não |
| **Editar desenho em outro programa** | **Inserir** | O desenho em TikZ ou CeTZ sob o cursor, em outro programa, como o TikZiT, que [você instala à parte](configuration.md#desenhos). | Não |

</details>

<a id="command-3"></a>
<details>
<summary>Compilar e o PDF</summary>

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

</details>

<a id="command-4"></a>
<details>
<summary>Modo Rápido</summary>

| Recurso | Como abrir | O que faz | Usa a rede? |
| --- | --- | --- | --- |
| **Modo Rápido** | **Compilação**, `Ctrl+Shift+V` ou **Código / Rápido** nas barras | O documento desenhado no próprio texto, sem compilar. | Não |
| **Renderizar** | `F5`, no Modo Rápido | Mostra o código e o desenha de novo. | Não |
| **Visão de página** | **Compilação** | Escrever em uma folha de papel. | Não |
| **Página ao lado do código** | **Compilação** | A folha à direita do código. | Não |
| **Faixa de visualização contínua** | **Exibir** | A fórmula sob o cursor, abaixo do texto. | Não |

</details>

<a id="command-5"></a>
<details>
<summary>Trabalhar com outras pessoas</summary>

| Recurso | Como abrir | O que faz | Usa a rede? |
| --- | --- | --- | --- |
| **Sugerir uma mudança...** | **Editar** | Uma mudança na seleção, para alguém aceitar. Na primeira vez, pede o nome que os outros verão. | Em uma sessão, para os participantes. Fora dela, só quando você envia o projeto pelo Git ou por uma pasta na nuvem |
| **Sugestões...** | **Editar** ou **Revisar sugestões** no aviso | Um aviso diz quem sugeriu algo. Abre a comparação, com **Aceitar**, **Recusar**, **Pular** e a anterior ou a próxima. **1 de 5** lista todas. | Como acima |
| **Hospedar / Configurar colaboração** | **Ferramentas** | Abre este projeto a outras pessoas, que escrevem ao mesmo tempo. O módulo vem desligado. | Sim, para os participantes: Tailscale ou uma conexão direta, que pode usar um relay |
| **Entrar em um projeto...** | **Ferramentas** | Entra na sessão de outra pessoa, com o convite. | Sim, para o anfitrião |
| **Conversa da sessão** | **Ferramentas**, durante uma sessão | Mensagens entre os participantes. | Sim, para os participantes |
| **Painel do Git** | **Ferramentas**, `F10` | Mudanças, commits, ramos, histórico e conflitos. | Só buscar, receber e enviar, com o remoto do repositório |
| **Pessoas com acesso** | No painel do Git | Quem pode ler ou gravar no repositório, com convite e remoção. | Sim, para o servidor do repositório |

</details>

<a id="command-6"></a>
<details>
<summary>IA</summary>

| Recurso | Como abrir | O que faz | Usa a rede? |
| --- | --- | --- | --- |
| **Assistente de IA** | **Ferramentas**, `F9` | Uma conversa sobre o documento. O que ela escreve abre como comparação. O módulo vem desligado. | Sim, para o endereço que você definir. Com o Ollama, fica neste computador |
| **Sugestão de IA** | **Ferramentas**; `Alt+\` pede uma agora | Sugere a continuação da frase. `Tab` aceita. | Como acima |
| **Explicar com a IA** | Em um problema | Pergunta sobre um erro da compilação. | Como acima |

</details>

<a id="command-7"></a>
<details>
<summary>A janela</summary>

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

</details>

<a id="command-8"></a>
<details>
<summary>Ajuda</summary>

| Recurso | Como abrir | O que faz | Usa a rede? |
| --- | --- | --- | --- |
| **Primeiros passos** | **Ajuda** | O essencial, em poucos cartões. | Não |
| **Guia de atalhos** | **Ajuda**, `F11` | Todos os atalhos, como estão agora. | Não |
| **Guia de snippets** | **Ajuda**, `F11` | Todos os snippets, com o que escrevem. | Não |
| **Guia da interface e do PDF** | **Ajuda** | As teclas dos painéis e do PDF. | Não |
| **Compiladores e instalação** | **Ajuda** | Quais programas cada formato precisa. | Não |
| **Sobre o texterm** | **Ajuda** | A versão, as licenças e o código-fonte. | Só um clique em um link, que abre o navegador |

</details>
