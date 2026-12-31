# Tutorial

Do zero ao primeiro PDF em cada formato. Ainda não instalou? [Instalar](install.md). O idioma da
interface se escolhe em **Configurações > Geral**.

## 1. A primeira página

![A página inicial](../../assets/screenshots/home.png)

Há quatro começos: um **projeto em branco**, um **modelo**, uma pasta ou um arquivo solto. O projeto
em branco pede o formato (LaTeX, Typst ou Markdown) e um nome, e cria a pasta com o arquivo
principal. `Ctrl+N` começa um documento solto a qualquer momento.

## 2. LaTeX

1. Crie um projeto LaTeX em branco, ou use o modelo *Artigo*.
2. Digite `sec` e `Tab` no começo de uma linha: aparece uma seção com o título selecionado. `F11`
   mostra os outros snippets.
3. `F5` compila. O texterm lê o documento, escolhe o motor (pdfLaTeX, XeLaTeX ou LuaLaTeX) e o
   programa da bibliografia, e abre o PDF ao lado do texto.
4. **Clique duas vezes em uma palavra do PDF**: o cursor vai até ela. Também funciona do texto para
   o PDF.
5. Escreva um erro de propósito (`\secton{x}`) e compile. `F7` abre os problemas, e `Alt+F8` vai de
   um ao outro.

![Saltos entre o PDF e o texto](../../assets/screenshots/jumps.gif)

> [!TIP]
> `F6` é um **rascunho**: uma passada só, sem figuras nem TikZ, para conferir o texto depressa.

### Uma fórmula, de três jeitos

- **Snippets.** `mk` abre `$ $`; dentro, `//` vira uma fração e `sr`, um quadrado.
- **Uma janela.** `Alt+E` monta a fórmula com prévia. `Alt+S` acha um símbolo pelo nome ("não
  igual") ou pela aparência.
- **À mão.** `\` abre as sugestões, com o desenho de cada símbolo.

`Ctrl+Shift+V` liga o **Modo Rápido**: fórmulas, tabelas e figuras são desenhadas no próprio texto,
sem compilar. Com o cursor em uma delas, o código volta.

![Uma fórmula no Modo Rápido](../../assets/screenshots/fast-mode.gif)

### Uma tabela

`Alt+T` abre uma grade que funciona como uma planilha. Cole células copiadas do Excel ou do
LibreOffice, mescle, alinhe e insira. Com o cursor em uma tabela do documento, as mesmas teclas
abrem essa tabela.

![O editor de tabelas](../../assets/screenshots/tables.gif)

### Uma referência

`Alt+R` e parte do título, do autor ou o DOI. A entrada vai para o `.bib` do projeto e a citação,
para o cursor. Uma biblioteca do Zotero ou do Mendeley responde na mesma busca ([como
conectar](configuration.md#zotero-e-mendeley)).

## 3. Typst

1. Crie um projeto Typst em branco.
2. Ligue **Compilação > Compilar ao salvar** e **Arquivo > Salvar automaticamente**. O PDF acompanha
   a digitação, porque o programa `typst` fica aberto entre uma compilação e outra.
3. Os mesmos atalhos escrevem as marcas do Typst: `Ctrl+B` põe `*…*`, e `Alt+T` edita `#table`.

![Typst enquanto se escreve](../../assets/screenshots/typst.gif)

## 4. Markdown

1. Crie `notas.md`. O Modo Rápido o mostra formatado: títulos, listas, tarefas, tabelas, código,
   fórmulas e notas.
2. `F5` gera o PDF pelo Pandoc. O motor e a aparência (GitHub, acadêmico ou seu) estão em
   **Configurações > Typst e Markdown**.
3. HTML dentro do `.md` funciona como em um README do GitHub:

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

Abra a pasta com `Ctrl+Alt+O`. O documento principal é achado sozinho; para fixar outro, clique nele
com o botão direito e escolha **Definir como documento principal**.

| Tecla | |
| --- | --- |
| `Ctrl+P` | Arquivos, seções (`#`), rótulos (`@`), comandos (`>`) e linhas (`:`) do projeto inteiro |
| `Ctrl+Shift+O` | A estrutura: os títulos do documento, em todos os seus arquivos |
| `Ctrl+Shift+X` | Leva a seleção para um arquivo novo, incluído no lugar dela |
| `Ctrl+Alt+S` | Guarda uma versão com nome. **Arquivo > Histórico de versões** compara e restaura |
| `F10` | Git |

## 6. Colaboração online

Neste exercício, use dois computadores conectados pelo Tailscale. O anfitrião precisa do projeto e
ambos os computadores precisam do texterm. Para outras redes, consulte
[Colaboração online](collaboration.md).

1. Instale e conecte o [Tailscale](https://tailscale.com/download) nos dois computadores. Confirme
   que o convidado tem acesso ao anfitrião pela tailnet ou por compartilhamento autorizado.
2. No anfitrião, abra o projeto, salve as alterações e ative **Colaboração** em
   **Configurações > Módulos**. Abra **Ferramentas > Hospedar / Configurar colaboração**.
3. Em **Rede**, selecione **Tailscale**. Deixe **Só estas contas** vazio para o teste ou informe
   o login Tailscale do convidado. Mantenha a porta TCP `8420` se estiver livre e permitida no
   firewall e nas regras da tailnet. Selecione **Iniciar a sessão**.
4. Envie o convite copiado em privado. No convidado, ative **Colaboração**, abra
   **Ferramentas > Entrar em um projeto**, cole o convite e selecione **Entrar**.
5. Abra o mesmo documento nos dois computadores. Digite uma frase e observe a alteração no outro
   editor. Salve o documento para gravar o texto atual no projeto.
6. O convidado seleciona **Ferramentas > Sair da sessão**. O anfitrião encerra a sessão ao terminar.

Para um convidado fora da tailnet, o anfitrião pode selecionar **Direta**. O retransmissor público
padrão ajuda a estabelecer a conexão cifrada. Compare o código do convidado com o da janela de
aprovação do anfitrião antes de selecionar **Permitir**. Consulte
[Colaboração online](collaboration.md#qual-rede) para opções de retransmissor, portas e segurança.

## 7. Do seu jeito

- `F1` a `F4` escondem os painéis da esquerda, de baixo, de cima e da direita, como `h j k l` no
  Vim. **Configurações > Disposição** muda o lado de cada um.
- `Alt+Shift+T` troca as cores, mostradas na janela inteira enquanto se escolhe.
- **Configurações > Aparência** troca o estilo: Code, o de terminal (TUI) ou um pacote importado, como
  Modern, Orchard, Studio, Blocks e Doll.
- **Configurações > Módulos** põe para dormir o que não se usa.

![Troca de estilo](../../assets/screenshots/styles.gif)

O resto está em [Configuração](configuration.md).
