# Desempenho

Cada número daqui tem um comando que o repete. Nenhum diz que o texterm é mais rápido
do que outro editor: para isso seria preciso medir os dois no mesmo computador, com o
mesmo documento, o mesmo motor e o mesmo cache ([comparações](#comparações)).

**Ambiente.** texterm 0.6.0-alpha.1, perfil `dist`, 24 de dezembro de 2026. Máquina virtual com 2
núcleos de um Intel Xeon a 2,30 GHz, 16 GB, sem placa de vídeo, Ubuntu 24.04, TeX Live
2023, Typst 0.15.1. **Sem placa, quem desenha é o processador**: em um computador
comum, o que depende da tela tende a ser menor.

## Abrir, memória e CPU parada

@@WINDOW@@

```sh
bench/window.py target/dist/texterm examples/thesis_benchmark/main.tex
```

A janela tem 900 × 640. "Memória própria" é a que só o programa usa; a outra coluna soma a
parte dele nas bibliotecas divididas. Dos cerca de 60 MiB que o programa pede em memória
dinâmica, 48 são do driver que faz as vezes da placa de vídeo, 8 do dicionário de inglês e
o resto, uns 4, do editor (medido com `heaptrack`, em uma versão anterior deste mês).

**Módulos dormindo** poupam cerca de 10 MiB com um dicionário carregado; cada dicionário a
mais custa entre 8 e 20 MiB. Parado, o programa não desenha nada, com ou sem PDF. O
cursor pisca por dez segundos depois da última tecla.

Não há medida de uma "versão enxuta" feita com *Cargo features*, porque ela [não
existe](escopo.md).

## Uma letra

Da tecla ao desenho pronto para a placa, com o programa inteiro e a janela em 1440 × 900. A
60 quadros por segundo há 16,7 ms para tudo.

@@FRAME@@

```sh
cargo test --release frame_speed -- --ignored --nocapture
```

O documento é um arquivo só; uma tese de verdade se divide em capítulos de algumas
centenas de linhas. No de 20.401 linhas, o Modo Rápido relê o texto inteiro a cada letra,
mas só interpreta o parágrafo que mudou.

## Compilar

@@BENCH@@

```sh
target/dist/texterm --bench examples/thesis_benchmark/main.tex
```

O tempo é quase todo do TeX. O texterm acrescenta a leitura do documento e a cópia do
PDF, e tira as passadas que não mudariam nada.

**Compilar ao salvar.** Com o salvamento automático, a compilação começa 800 ms depois da
última tecla (`auto_save_delay_ms`).

**Typst.** De salvar ao PDF pronto, em um documento de 200 seções:

@@TYPST@@

```sh
cargo test --release -p texterm-editor only_what_changed_is_compiled_again -- --ignored --nocapture
```

Antes, um processo novo a cada vez levava 750 ms. O PDF aparece na tela logo depois: o
programa é avisado do arquivo novo e desenha a página à vista antes das outras.

## Saltos

Exatidão, com TeX de verdade, em documentos que não serviram de ajuste. Cada documento é
compilado duas vezes, a segunda com uma cor para cada palavra, e a cor diz de onde a palavra
veio:

| | Lugar exato |
| --- | ---: |
| Do PDF para o texto, LaTeX | 99,80 % |
| Do texto para o PDF, LaTeX | 99,88 % |
| Typst e Markdown, sem mapa | cerca de 96 % |

Tempo, com o PDF na janela ou destacado:

| | Antes | Agora |
| --- | ---: | ---: |
| Typst, 129 páginas | 331 s | 55 ms |
| LaTeX, 175 páginas | 558 ms | 74 ms |

```sh
cargo test --release -p texterm-interface accuracy -- --ignored --nocapture
```

## Outros caminhos

| | Antes | Agora | Medida |
| --- | ---: | ---: | --- |
| Verificar a estrutura de 1 MB de LaTeX | 28,7 ms | 3,8 ms | `scan_speed` |
| Revisar a gramática de 902 KB | — | 44 ms | `grammar_speed` |
| Gravar uma revisão da sessão, 40 arquivos | 27 ms | 3 ms | `storage_speed` |
| Emoji em cores, por quadro | — | 0,02 a 0,04 ms | `emoji_speed` |

## O que não foi medido

- **IA**: o tempo é do modelo. As sugestões foram testadas com um servidor simulado, e um
  número sem modelo, quantização e placa não diria nada.
- **Colaboração em rede real**: só entre processos do mesmo computador.
- **Windows** com esta versão. Os números de [bench/COMPARISON.md](https://github.com/masthierryi/texterm/blob/main/bench/COMPARISON.md)
  são do alfa 0.1.0, em outra máquina.

## Comparações

Para comparar com o Overleaf, o VS Code ou o TeXworks, à mão:

1. O mesmo projeto, `examples/thesis_benchmark`, no mesmo computador; no Overleaf, anote o
   plano e a velocidade da rede.
2. O mesmo motor e a mesma receita, com o cache vazio na primeira vez e cheio nas outras.
3. Grave a tela e conte os quadros da tecla de salvar até a página nova. Ao menos cinco
   vezes, e publique todas.
4. Memória: a soma dos processos do programa, com o mesmo arquivo e o mesmo PDF abertos.
