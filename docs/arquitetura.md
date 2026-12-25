# Arquitetura

O núcleo se lê em um fim de semana. Comece por `src/app.rs`, `buffer.rs`,
`highlight.rs`, `runner.rs` e `parser.rs`: são o caminho de uma tecla até a tela e o
de um salvamento até o PDF. Cada arquivo abre dizendo o que resolve, a ideia central,
o que entra e o que sai.

## As camadas

```mermaid
flowchart TD
    app["texterm (src)<br>o quadro, as teclas, as ações"] --> interface
    interface["interface<br>painéis, estilos, Modo Rápido, leitor de PDF"] --> services
    services["services<br>sessão, Git, IA, referências, Zotero"] --> editor
    editor["editor<br>texto, Vim, snippets, compilação, SyncTeX, correção"] --> core
    core["core<br>arquivos, ajustes, temas, histórico, módulos, rede"]
```

Cada camada usa só as de baixo. As dependências pesadas ficam onde são usadas: `yrs`
e `rusqlite` em `services`, PDFium e `resvg` em `interface`. Mudar um painel não
recompila o editor.

Dados simples e funções livres. Uma abstração só existe quando o terceiro caso
aparece; duas que restaram são `UiStyle`, um desenho para cada estilo de interface, e
`Panel`, uma janela do menu Inserir. `tools/loc.py --check` mede as linhas de cada
módulo e falha se o total passar do limite: aumentar o limite é uma decisão que
aparece na revisão.

## Um quadro

```mermaid
sequenceDiagram
    participant S as Sistema
    participant A as Texterm (app.rs)
    participant T as Tarefas de fundo
    S->>A: teclas, mouse, arquivo mudou
    T-->>A: canais: compilação, PDF, Git, rede
    A->>A: a tecla vira uma Action (input.rs)
    A->>A: apply_edit muda a corda do texto
    A->>S: desenha só o que está à vista
    A->>T: pede trabalho novo
```

- **Um dono.** `Texterm` tem todo o estado. Uma tela devolve uma `Action`; quem a
  cumpre está em `src/app/`, um arquivo por assunto.
- **Nada espera na tela.** Compilar, desenhar uma página, Git e rede correm fora e
  respondem por canais. Sem novidade não há quadro novo, e o programa parado não usa a CPU.
- **As teclas chegam antes do egui.** Ele responde a todo Ctrl com C, X ou V como "copiar"
  e "colar"; `keys.rs` fica entre a janela e ele e guarda as que são atalhos nossos.
- **Uma tabela.** Atalho, menu, paleta e referência rápida leem a mesma lista
  (`keybinds.rs`): não há como um deles mentir.

## O texto

`DocumentBuffer` guarda uma `Rope` ([ropey](https://docs.rs/ropey)). Copiar a corda é
quase de graça, então **desfazer guarda a corda inteira**, e uma tarefa de fundo lê
uma cópia enquanto se digita. Tudo que muda o texto passa por `apply_edit`. Posições
são caracteres, nunca bytes; os testes usam `ç ã é` e emoji.

A tela mostra uma **projeção** do texto (`folding.rs`): dobras e blocos do Modo Rápido
são vãos entre as linhas. Só as linhas à vista são medidas, e cada uma fica guardada
até mudar.

## Modo Rápido

`parser.rs` corta o documento em blocos; `renderer.rs` mede e desenha cada um no
lugar das linhas de onde saiu; `math.rs` compõe as fórmulas com a tabela MATH da
fonte. Não é o TeX: o que não se reconhece aparece como foi escrito. O bloco que não
mudou passa do cache antigo para o novo sem ser lido nem copiado. Os três formatos
chegam aos mesmos tipos de bloco. A **visão de página** é o mesmo desenho em uma folha.

## Compilar

```mermaid
flowchart LR
    texto[Documento] --> detect["detect.rs<br>motor e bibliografia"]
    receita[recipes.toml] --> runner
    detect --> runner["runner.rs<br>pasta própria, passadas<br>até o TeX parar de pedir"]
    runner -->|registro| diagnostics["diagnostics.rs<br>problemas com linha"]
    runner -->|PDF pronto e inteiro| copia[Cópia para o projeto]
    runner --> mapa[SyncTeX]
    mapa --> alignment["alignment.rs<br>palavra a palavra"]
```

Compila-se fora do projeto, em uma pasta por documento, e só o PDF volta. O formato
do preâmbulo (`.fmt`) e as figuras TikZ podem ficar guardados. Parar derruba o grupo
de processos inteiro. O `typst` fica aberto entre uma compilação e outra (`typst
watch`), que é o que leva de 750 ms para 130 ms.

**Saltos.** O SyncTeX dá linhas e caixas, não palavras. `alignment.rs` lê a página
inteira e a associa ao texto como quem compara dois arquivos, então a décima cópia de
uma palavra leva à décima. Em Typst e Markdown não há mapa e só as palavras contam.

## Módulos

`modules.rs` é um conjunto de bits e uma tabela. `config.has(Module::Git)` é a única
pergunta que o resto faz: um módulo que dorme não abre tarefa, não vigia arquivo, não
carrega dicionário e não aparece. Ao menos um formato fica acordado. Não há *Cargo
features*: tudo está no binário e volta com um clique.

## Sessão

```mermaid
flowchart LR
    A[Anfitrião: editor] <-->|WebSocket local| S["texterm serve<br>outro processo"]
    S <-->|WebSocket| B[Convidado]
    S <--> D[(session.db<br>SQLite)]
    S --> P[Pasta do projeto]
```

O texto é um CRDT ([yrs](https://docs.rs/yrs)): duas edições simultâneas se juntam
sem conflito. O banco guarda uma linha por arquivo e só escreve a que mudou, em uma
transação; uma revisão em um projeto de 40 arquivos foi de 27 ms para 3 ms. PDFs
ficam fora dele, com o nome do próprio SHA-256. Convites, senhas e o chat nunca são
gravados. O papel de cada convidado é conferido a cada mensagem
([modelo de ameaças](seguranca.md)).

O SQLite existe só aqui. Versões locais e ajustes são arquivos, que se abrem, copiam
e comparam com qualquer programa.

## Rede e dados pessoais

Todo pedido passa por `network.rs`, e o modo offline o recusa ali. Todo registro
mostrado ou gravado passa por `privacy.rs`. Uma porta para cada um: conferir a
promessa é ler um arquivo ([privacidade](privacidade.md)).

## Acrescentar algo

| Para acrescentar | Mude |
| --- | --- |
| Um comando | `Action`, uma linha em `KEYS` (`keybinds.rs`) e um caso em `action` (`input.rs`) |
| Uma janela do menu Inserir | Um arquivo em `ui/tools/` com um `Panel` |
| Um símbolo | Uma linha em `crates/core/data/symbols.txt` |
| Um ambiente do Modo Rápido | O nome em `BLOCKS` e um caso em `environment` (`parser.rs`) |
| Uma regra da escolha automática | Um caso em `detect.rs`, com teste |
| Um módulo | Uma linha em `LIST` (`modules.rs`) |
| Um idioma da interface | `crates/core/locales/<código>.toml` e uma linha em `SHIPPED` (`i18n.rs`) |
| Um estilo de interface | Uma linha em `LOOKS` (`styles/graphic.rs`), ou um `.toml` na pasta da pessoa |

## Testes

`cargo test` roda sem TeX, sem tela e sem rede: o programa inteiro é montado sem
janela e recebe eventos. Os marcados `#[ignore]` pedem programas de verdade ou medem:

```sh
cargo test                                          # tudo que não depende do computador
cargo test -- --ignored engine                      # TeX, Typst e Pandoc de verdade
cargo test -- --ignored the_monkey                  # teclas e cliques ao acaso
cargo test --release frame_speed -- --ignored --nocapture
```
