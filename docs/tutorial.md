# Tutorial

Do zero ao primeiro PDF em cada formato. Os nomes dos menus são os da interface em
português; o idioma se escolhe em **Configurações > Geral**.

## 1. Instalar

**Windows.** Execute `texterm-…-setup.exe`. Não pede administrador. A página dos
programas mostra o que já existe no computador e oferece o que falta:

| Escolha | Serve para | Origem |
| --- | --- | --- |
| TeX Live | LaTeX, com todos os pacotes. **Pode levar horas e ocupar mais de 8 GB** | Instalador oficial, de `tug.ctan.org` |
| MiKTeX | LaTeX, menor: baixa cada pacote no primeiro uso | `winget` |
| Typst | Arquivos `.typ` | `winget` |
| Pandoc | Markdown para PDF. **Sozinho não gera PDF**: precisa também do LaTeX, do Typst ou do WeasyPrint | `winget` |
| Dicionários | Correção ortográfica | `github.com/wooorm/dictionaries` |

Sem nenhum deles o texterm funciona como editor com prévia. Se o `winget` não existe
ou uma instalação falha, o instalador oferece abrir a página oficial.

O programa não é assinado, e o SmartScreen pode avisar: **Mais informações >
Executar assim mesmo**. Antes, confira o arquivo com o `SHA256SUMS.txt`:

```powershell
Get-FileHash .\texterm-*-setup.exe -Algorithm SHA256
```

Quem prefere não instalar extrai o `.zip` e abre `texterm.exe`.

**Linux.** Extraia o `.tar.gz` e execute `./install.sh`. A instalação fica na pasta do
usuário; os programas que faltam são oferecidos pelo gerenciador de pacotes da
distribuição, com o comando à vista antes de rodar.

## 2. LaTeX

1. **Arquivo > Novo projeto**, escolha *Artigo* e uma pasta.
2. Escreva. Digite `sec` e `Tab` no começo de uma linha: aparece uma seção com o
   título selecionado. `F11` mostra os outros snippets.
3. `F5` compila. O texterm lê o documento e escolhe o motor (pdfLaTeX, XeLaTeX ou
   LuaLaTeX) e o programa da bibliografia. O PDF abre ao lado.
4. Clique duas vezes em uma palavra do PDF: o cursor vai até ela no texto. No
   sentido contrário, clique duas vezes na palavra do texto.
5. Escreva um erro de propósito (`\secton{x}`) e compile. `F7` abre os problemas;
   `Alt+F8` vai de um ao outro.

**Rascunho** (`F6`) compila uma vez só, sem figuras nem TikZ, para conferir o texto.

### Uma fórmula, de três jeitos

- **Snippets:** `mk` abre `$ $`; dentro, `//` vira uma fração e `sr`, o quadrado.
- **Janela:** `Alt+E` monta a fórmula com prévia; `Alt+S` acha o símbolo pelo nome
  ("somatório") ou pela aparência.
- **À mão:** `\` abre as sugestões com o desenho de cada símbolo.

O Modo Rápido (`Ctrl+Shift+V`) desenha fórmulas, tabelas e figuras no próprio texto,
sem compilar. **Compilador > Página ao lado do código** mostra a folha à direita.

### Uma referência

`Alt+R`, digite parte do título, do autor ou o DOI. A entrada vai para o `.bib` do
projeto e a citação, para o cursor. Com o Zotero aberto, a biblioteca dele aparece
na mesma busca, e **Sincronizar biblioteca** a espelha em `zotero.bib`.

## 3. Typst

1. **Arquivo > Novo projeto**, um dos marcados *Typst*.
2. Marque **Compilador > Compilar ao salvar** e, no menu **Arquivo**, **Salvar
   automaticamente**. O PDF acompanha a digitação: o programa `typst` fica aberto
   entre uma compilação e outra.
3. Os mesmos atalhos escrevem as marcas do Typst: `Ctrl+B` põe `*…*`; `Alt+T` edita
   `#table`.

## 4. Markdown

1. Crie `notas.md`. O Modo Rápido já o mostra formatado: títulos, listas, tarefas,
   tabelas, código, fórmulas e notas.
2. `F5` gera o PDF pelo Pandoc. Em **Configurações > Typst e Markdown** estão o motor
   (LaTeX, Typst, WeasyPrint ou wkhtmltopdf) e o estilo (GitHub, acadêmico ou seu).
3. HTML e CSS dentro do `.md` funcionam como em um README do GitHub:

```markdown
<div align="center">

# Relatório

</div>

<details open><summary>Método</summary>

Texto com <mark>destaque</mark> e H<sub>2</sub>O.

</details>
```

Scripts nunca são executados, e arquivos fora da pasta do projeto são recusados.

## 5. Um projeto com vários arquivos

Abra a pasta com `Ctrl+Alt+O`. O documento principal é achado sozinho; para fixar
outro, clique nele com o botão direito e escolha **Definir como documento principal**.

- `Ctrl+P` acha arquivos, seções, rótulos e comandos do projeto inteiro. `#` filtra
  seções, `@` rótulos e `>` comandos.
- `Ctrl+Alt+S` guarda uma versão com nome. **Arquivo > Histórico de versões**
  compara e restaura.
- `F10` abre o Git.

## 6. Deixar do seu jeito

- `F1` a `F4` escondem os painéis da esquerda, de baixo, de cima e da direita, na
  ordem de `h j k l` do Vim. **Configurações > Disposição** muda o lado de cada um.
- `Alt+Shift+T` troca as cores, mostradas na janela inteira enquanto se escolhe.
- **Configurações > Aparência** troca o estilo: cinco estilos gráficos, um de
  terminal, e os seus.
- **Configurações > Módulos** põe para dormir o que não se usa.

O resto está em [Configuração](configuracao.md).
