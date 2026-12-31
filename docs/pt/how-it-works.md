# Como cada recurso funciona

Cada recurso em três linhas: como **usar**, as **opções** e o que há **por trás**. Os limites estão em
[Recursos](features.md), e cada comando, com o uso da rede, em [Todos os recursos](commands.md).

As opções têm o nome que têm no [`config.toml`](configuration.md). O que está entre parênteses é o valor de fábrica;
em uma lista, é o primeiro. A maioria também está em **Configurações** (`Ctrl+,`), onde a busca as acha. As teclas
são as de fábrica, e [mudam em `keybinds.toml`](configuration.md#atalhos).

## Escrever

### Editor
- **Usar:** digite. `Alt+clique` ou `Ctrl+Alt+Up/Down` acrescenta um cursor, menos no modo Vim; `Alt+Up/Down` move a linha.
- **Opções:** `indent_width` (4), `word_wrap`, `line_numbers`, `relative_line_numbers`, `show_column_guide`,
  `editor_font_family`, `editor_font_size`, `undo_grouping` (`smart`, `character`).
- **Por trás:** o texto é uma *rope*, barata de copiar, e por isso desfazer guarda cópias inteiras em vez de uma lista
  de mudanças. Toda edição passa por uma função só. Só as linhas à vista são medidas e desenhadas.

### Modo Vim
- **Usar:** **Editar > Modo Vim**, ou um clique no nome do modo na barra de baixo.
- **Opções:** `editor_mode` (`standard`, `vim`). As teclas estão em [Vim](commands.md#vim).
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

## Ver o documento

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

## Compilar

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

## Projeto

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

## Com outras pessoas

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

## O programa

### Estilos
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
- **Opções:** `serve`, `--reset-style`, `--install-dictionary`, `--bench`, `--check-fast-mode`, `--version`, `--help`.
- **Por trás:** uma tabela em `cli.rs`, e `--help` a imprime.
