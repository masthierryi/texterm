# Configuração

Tudo o que a tela de configurações (`Ctrl+,`) muda está em arquivos de texto, e o que
se muda nos arquivos vale assim que são salvos, sem reiniciar. Comentários e a ordem
das linhas são preservados quando a interface grava uma opção.

| Pasta | Windows | Linux |
| --- | --- | --- |
| Configuração | `%APPDATA%\texterm` | `~/.config/texterm` |

| Arquivo | O que guarda | Abrir com |
| --- | --- | --- |
| `config.toml` | Opções e módulos | `Ctrl+,` |
| `keybinds.toml` | Atalhos | **Arquivo > Editar atalhos** |
| `snippets.toml` | Snippets, por formato | **Arquivo > Editar snippets** |
| `recipes.toml` | Receitas de compilação | **Arquivo > Editar receitas** |
| `themes.toml` e `themes/*.json` | Cores | **Arquivo > Editar temas** |
| `styles/*.toml` | Estilos da interface | **Configurações > Aparência** |
| `dictionary.toml` | Palavras aceitas pelo corretor | **Arquivo > Editar dicionário** |
| `templates/` | Modelos de documento | **Abrir a pasta de modelos**, na galeria |
| `locales/*.toml` | Idiomas da interface | — |
| `secrets.toml` | Chaves da IA e do Zotero, fora do resto | **Configurações** |

Os comentários dos arquivos explicam cada opção, no idioma da interface.

**Versão do formato.** Os arquivos começam com `schema_version`. Um arquivo de outra
versão ganha uma cópia ao lado (`config.toml.v0.bak`) e é escrito de novo com o que
ainda vale do antigo; um aviso lista as cópias. Quem vem de um alfa passa por isso
uma vez. Um arquivo com erro de digitação não é trocado: o programa abre com os
valores de fábrica e mostra a linha errada.

## Módulos

![Os módulos nas configurações](https://raw.githubusercontent.com/masthierryi/texterm/main/assets/screenshots/modules.png)

**Configurações > Módulos**, ou a tabela `[modules]` de `config.toml`. Um módulo
desligado não abre tarefas, não ocupa memória e some dos menus; religar é imediato.

| Grupo | Módulos |
| --- | --- |
| Formatos | LaTeX, Typst, Markdown (PDF e Modo Rápido, separados). Ao menos um fica ligado |
| Exibição | Modo Rápido, leitor de PDF, sons |
| Escrita | Sugestões, snippets, verificação ao digitar, dobras, símbolos, equações, tabelas, referências, modelos, imagens, TikZ |
| Correção | Ortografia, gramática |
| Projeto | Histórico, Git, IA, colaboração |

A IA, a colaboração e os sons vêm desligados.

## Atalhos

```toml
[build]
compile = "Ctrl+Enter | F5"   # duas teclas para o mesmo comando
draft_run = "F6"
clean_build = ""              # sem tecla
```

O arquivo lista todos os comandos, com e sem tecla. Dois comandos na mesma tecla são
apontados ao salvar. `F1` a `F4` escondem o que `hide_keys` diz, em `config.toml`: um
lado inteiro (`left`, `bottom`, `top`, `right`) ou um painel.

## Snippets

```toml
[tex]
Minhas = [
  { on = "ora", to = "Ora, $1.$0", about = "Começo de frase", options = "b" },
  { on = "lim", to = '\lim_{${1:n} \to ${2:\infty}} $0', options = "A", when = "math()" },
]
```

`[tex]`, `[typ]` e `[md]` valem cada um no seu formato. `$1`, `$2`… são os campos do
`Tab`, `$0` é onde o cursor termina e `${VISUAL}` é o texto que estava selecionado.
`A` expande sem `Tab`; `b`, só no começo da linha; `r` lê `on` como expressão regular.
`when` diz onde vale: `math()`, `text()`, `comment()`, `env("align")`, `tabular()`. O
começo do próprio arquivo explica o resto.

## Receitas

O modo **automático** lê o documento e basta para quase todos. Uma receita própria:

```toml
[duas_vezes]
name = "LuaLaTeX, duas vezes"
steps = ["lualatex -interaction=nonstopmode %DOC%", "lualatex %DOC%"]
```

Cada passo roda sem shell, na pasta do documento. `%DOC%` é o arquivo e
`%DOC_NO_EXT%`, o nome sem extensão. `options = ["optimized"]` guarda o preâmbulo e
pula as passadas que não mudam nada.

## Cores

Um tema precisa de dezenove cores em `themes.toml`; as outras são derivadas. Copie um
bloco `[[themes]]`, troque o nome e salve com a galeria aberta para ver o resultado.
Um tema do [Zed](https://zed.dev) funciona como está: ponha o `.json` em `themes/`.

O tema pode acompanhar o do sistema (`theme_mode = "system"`), com um claro e um
escuro escolhidos.

## Estilos

Um estilo muda a forma, nunca as cores: raios, espaços, botões, ícones, letras.

| Estilo | Caráter |
| --- | --- |
| Modern | Cinza neutro e linhas finas; a cor fica para o que tem significado |
| Orchard | Superfícies suaves e bastante espaço |
| Studio | Cantos retos e espaço compacto |
| Blocks | Letra de pixels e blocos com relevo |
| Doll | Paleta rosa e botões arredondados e brilhantes |
| TUI | A aparência de um terminal |

Para criar outro, **Configurações > Aparência** exporta o guia de estilo (`STYLE_SPEC.md`), com cada opção
e os seus valores, e um modelo. Copie-o para `styles/meu-estilo.toml`:

```toml
base_style = "modern_gui"
corner_radius = 4
icons_dir = "meu-estilo/icons"   # SVG; o que falta vem do programa
```

## Painéis

```toml
panels = ["tree:left", "chat:auto", "pdf:auto", "strip:bottom", "problems:bottom"]
```

A ordem vai da borda para o meio. `auto` decide pelo número de painéis, contando o
editor: se é par, à direita; se é ímpar, no lado mais vazio. Também se arruma em
**Configurações > Disposição**.

## Dicionário pessoal

```toml
pt = ["abntex", "olá-mundo"]
```

Uma linha por idioma, que só aparece com a primeira palavra. Ele não muda quando um
dicionário é trocado ou removido. No texto, o botão direito acrescenta uma palavra.

## Modelos

Uma pasta em `templates/` com um arquivo principal e, se quiser, `cover.png`; um
arquivo solto também vale. O nome e a descrição ficam nas primeiras linhas:

```tex
% name: Ata de reunião
% about: Pauta, decisões e responsáveis
```

Os dezoito que vêm com o programa são gravados ali uma vez. Depois são seus: podem ser
mudados e apagados, inclusive todos, e não voltam.

## Pela linha de comando

```
texterm [ARQUIVO ou PASTA]
texterm serve …                    hospeda uma sessão
texterm --install-dictionary pt    baixa um dicionário
texterm --bench ARQUIVO            mede neste computador
texterm --check-fast-mode ARQUIVO  lê o documento como o Modo Rápido
texterm --version | --help
```
