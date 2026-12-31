# Configuração

Tudo o que a janela de configurações (`Ctrl+,`) muda está em arquivos de texto, e o que se muda nos
arquivos vale assim que são salvos, sem reiniciar. Os seus comentários e a ordem das linhas ficam
quando o programa grava uma opção.

| | Pasta |
| --- | --- |
| Windows | `%APPDATA%\texterm` |
| Linux | `~/.config/texterm` |
| macOS | `~/Library/Application Support/texterm` |

| Arquivo | O que guarda | Abrir com |
| --- | --- | --- |
| `config.toml` | Opções e módulos | `Ctrl+,` |
| `keybinds.toml` | Atalhos | **Arquivo > Editar atalhos** |
| `snippets.toml` | Snippets de cada formato | **Arquivo > Editar snippets** |
| `recipes.toml` | Jeitos de compilar | **Arquivo > Editar receitas** |
| `themes.toml`, `themes/*.json` | Cores | **Arquivo > Editar temas** |
| `styles/*.toml` | Estilos da interface | **Configurações > Aparência** |
| `dictionary.toml` | Palavras aceitas pelo corretor | **Arquivo > Editar dicionário** |
| `templates/` | Modelos de documento | **Abrir a pasta de modelos**, na galeria |
| `locales/*.toml` | Idiomas da interface | — |

Os comentários dos arquivos explicam cada opção, no idioma da interface. Para levar os ajustes a
outro computador, copie a pasta. As chaves não estão nela: [ficam no cofre de
credenciais](privacy.md#chaves).

> [!NOTE]
> Os arquivos começam com `schema_version`. Um de outra versão ganha uma cópia ao lado
> (`config.toml.v0.bak`) e é escrito de novo com o que ainda vale. Um arquivo com erro de digitação
> nunca é trocado: o programa abre com os valores de fábrica e mostra a linha.

Cada aba das configurações mostra as opções comuns. **Opções avançadas**, no alto da aba, mostra o
resto, e cada aba lembra a sua (`advanced_tabs`). A busca encontra todas de qualquer modo.

## Módulos

![Os módulos nas configurações](../../assets/screenshots/modules.png)

**Configurações > Módulos**, ou a tabela `[modules]` de `config.toml`. Um módulo que dorme não abre
tarefas, não carrega nada e some dos menus. Acordá-lo é imediato.

| Grupo | Módulos |
| --- | --- |
| Formatos | LaTeX, Typst, Markdown (PDF e Modo Rápido, separados). Ao menos um fica acordado |
| Visualização | Modo Rápido, leitor de PDF, sons |
| Escrita | Sugestões, snippets, verificação ao digitar, dobras, estrutura, símbolos, equações, tabelas, referências, modelos, imagens, TikZ |
| Correção | Ortografia, gramática |
| Projeto | Histórico, Git, IA, colaboração |

A IA, a colaboração e os sons vêm dormindo.

> [!TIP]
> **Pôr módulos para dormir quase não muda a memória da janela parada, e isso é esperado.** Um
> módulo só é carregado quando usado, então o que nunca se usa já custa quase nada. O que ocupa uma
> janela parada é o driver de vídeo, as fontes e o próprio programa. A exceção é o corretor: de 8 a
> 20 MB por dicionário. Os números estão em [Performance](../en/performance.md#memory).

## Atalhos

```toml
[build]
compile = "Ctrl+Enter | F5"   # duas teclas para o mesmo comando
draft_run = "F6"
clean_build = ""              # sem tecla
```

O arquivo lista todos os comandos, com e sem tecla. Dois comandos na mesma tecla são apontados ao
salvar. O que `F1` a `F4` escondem é `hide_keys`, em `config.toml`: um lado inteiro (`left`,
`bottom`, `top`, `right`) ou um painel.

## Snippets

```toml
[tex]
Meus = [
  { on = "spg", to = "Sem perda de generalidade, $0", about = "Começo de prova", options = "b" },
  { on = "lim", to = '\lim_{${1:n} \to ${2:\infty}} $0', options = "A", when = "math()" },
]
```

| | |
| --- | --- |
| `[tex]` `[typ]` `[md]` | O formato em que valem |
| `$1` `$2` · `$0` · `${VISUAL}` | Os campos do `Tab` · onde o cursor termina · o texto que estava selecionado |
| `options` | `A` expande sem `Tab`; `b`, só no começo da linha; `r` lê `on` como expressão regular |
| `when` | `math()`, `text()`, `comment()`, `env("align")`, `tabular()` |

## Receitas

O modo automático lê o documento e basta para quase todos. Uma receita sua:

```toml
[duas_vezes]
name = "LuaLaTeX, duas vezes"
steps = ["lualatex -interaction=nonstopmode %DOC%", "lualatex %DOC%"]
```

Cada passo roda sem shell, na pasta do documento. `%DOC%` é o arquivo e `%DOC_NO_EXT%`, o nome sem
extensão. `options = ["optimized"]` guarda o preâmbulo e pula as passadas que não mudariam nada.

## Cores

![Escolha de um tema](../../assets/screenshots/themes.png)

Um tema precisa de dezenove cores em `themes.toml`; as outras são derivadas. Copie um bloco
`[[themes]]`, troque o nome e salve com a galeria aberta para ver o resultado. Um tema do
[Zed](https://zed.dev) funciona como está: ponha o `.json` em `themes/`. Com `theme_mode =
"system"`, um claro e um escuro seguem o sistema.

## Estilos

![Troca de estilo](../../assets/screenshots/styles.gif)

Um estilo é a forma da interface: cantos, espaços, botões, ícones e letras. Cada um abre com um tema
escuro e um claro feitos para ele, e lembra as próprias opções. Code e TUI vêm com o programa. Os outros
são pacotes: baixe o ZIP de [`styles/`](https://github.com/masthierryi/texterm/tree/main/styles) e escolha
**Configurações > Aparência > Importar estilo…**. Quem já usava um deles mantém a escolha, e vê o Code até
importar.

| Estilo | |
| --- | --- |
| Code | A disposição dos editores de código mais comuns: abas curvas, menus compactos e o projeto no meio da barra |
| TUI | Um terminal, como o Neovim e o zathura |
| Modern (`modern_gui.zip`) | Cinza neutro e fios finos; a cor fica para o que tem significado |
| Orchard | Vidro, superfícies suaves e espaço |
| Studio | Uma prancheta de desenho: cantos retos e compacto |
| Blocks | Uma sala de carvalho e pedra, com as ferramentas em um inventário, um coração para cada dois erros e as linhas escritas como experiência |
| Doll | Uma caixa de brinquedos: rosa, redondo e brilhante |

Para mudar as opções de um e guardar o resultado com um nome, **Configurações > Aparência** exporta um guia
(`STYLE_SPEC.md`), com cada opção, e um modelo. Copie-o para `styles/meu-estilo.toml`:

```toml
base_style = "code"               # tui, code ou um pacote instalado
corner_radius = 4
icons_dir = "meu-estilo/icons"   # SVG; o que falta vem do programa
```

Para mudar como cada peça é desenhada, ou copiar uma captura de tela à mão ou com um assistente de IA, faça
um pacote: o [RICING.md](https://github.com/masthierryi/texterm/blob/main/RICING.md), em inglês, tem o
formato inteiro.

## Painéis

```toml
panels = ["tree:left", "outline:left", "chat:auto", "pdf:auto", "strip:bottom", "problems:bottom"]
```

Da borda da janela para o meio. `auto` equilibra: com um número par de painéis, contando o editor,
vai para a direita; com um ímpar, para o lado mais vazio. **Configurações > Disposição** faz o mesmo
com o mouse.

## Zotero e Mendeley

Os dois ficam na janela de referências (`Alt+R`), cada um em uma aba.

O **Zotero** aberto neste computador responde sem preparo; permita em *Zotero > Configurações >
Avançado > Permitir que outros aplicativos*. Para uma biblioteca do zotero.org, a janela pede o
número de usuário e uma chave. **Sincronizar biblioteca** a grava inteira em `zotero.bib`, e só pede
de novo quando ela muda.

O **Mendeley** só responde a aplicativos registrados, e o texterm não tem um, porque o segredo dele
ficaria público neste repositório. Registre o seu, de graça, em um minuto:

1. Abra [dev.mendeley.com/myapps.html](https://dev.mendeley.com/myapps.html) e crie um aplicativo
   com o endereço de retorno `http://localhost:27182/mendeley`.
2. Informe o ID e o segredo na aba Mendeley e selecione **Conectar**; a página de permissão abre no
   navegador.

## Desenhos

**O texterm não desenha: é preciso outro programa, instalado à parte.** *Inserir > Editar desenho em
outro programa* abre nele o desenho sob o cursor, e cada gravação lá volta para o documento.

1. Instale um: [TikZiT](https://tikzit.github.io) para diagramas de nós e arestas (ele lê só uma parte
   do TikZ), ou [KTikZ / QtikZ](https://github.com/fhackenberger/ktikz) ou TikzEdt, em que se escreve o
   código ao lado da figura.
2. O texterm os encontra sozinho, no `PATH` e nas pastas de costume. **Configurações > LaTeX >
   Desenhos** mostra qual foi encontrado.
3. Se nenhum foi, ou se você quer outro, cole ali o caminho do programa, como
   `C:\tikzit\tikzit.exe`. O caminho com aspas de *Copiar como caminho* também serve. No arquivo é
   `drawing_program`.

Um desenho em CeTZ, do Typst, abre no programa escolhido ou, sem um, no que o sistema usa para arquivos
`.typ`: os editores de TikZ não o leem.

## Dicionário

```toml
pt = ["abntex", "olá-mundo"]
en = ["eigenbasis"]
```

Uma linha por idioma. No texto, o botão direito acrescenta uma palavra.

## Modelos

Uma pasta em `templates/` com um arquivo principal e, se quiser, `cover.png`; um arquivo solto
também vale. O nome e a descrição ficam nas primeiras linhas:

```tex
% name: Ata de reunião
% about: Pauta, decisões e responsáveis
```

Os dezoito do programa são gravados ali uma vez. Depois são seus: podem ser mudados e apagados,
inclusive todos, e não voltam. **Mais modelos** abre uma galeria na internet; `template_index` pode
apontar para a do seu grupo ou universidade ([como fazer
uma](https://github.com/masthierryi/texterm/tree/main/gallery), em inglês).

## Linha de comando

```
texterm [ARQUIVO ou PASTA]
texterm serve …                    hospeda uma sessão
texterm --install-dictionary pt    baixa um dicionário
texterm --bench ARQUIVO            mede neste computador
texterm --check-fast-mode ARQUIVO  lê o documento como o Modo Rápido
texterm --version | --help
```
