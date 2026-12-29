# Escrever com outras pessoas

| Situação | Use | O convidado precisa de TeX? | O anfitrião fica ligado? |
| --- | --- | --- | --- |
| Um por vez, sem preparo | Uma pasta na nuvem | Sim | Não |
| Cada um no seu tempo, com histórico | Git, e sugestões | Sim | Não |
| **Ao mesmo tempo** | Uma sessão do texterm | Não, se o anfitrião compila | Sim |

![Duas pessoas no mesmo texto](../../assets/screenshots/session.gif)

## Uma sessão

Não há conta, servidor nosso nem versão na web: o computador de quem hospeda é o servidor, e todos
usam o texterm.

**Para hospedar.** Acorde **Colaboração** em **Configurações > Módulos**, abra o projeto e selecione
**Ferramentas > Hospedar / Configurar colaboração**. Envie o convite: há um para ler e outro para
escrever, e trocá-lo derruba quem usou o antigo.

**Para entrar.** **Ferramentas > Entrar em um projeto**, e cole o convite.

### Qual rede

```mermaid
flowchart TD
    q{Onde estão os outros?} -->|neste computador, para testar| L[Este computador]
    q -->|todos têm Tailscale| T[Tailscale]
    q -->|em qualquer lugar, sem instalar nada| D[Direta]
    style L fill:#5c5c5c,color:#fff,stroke:none
    style T fill:#1a7f64,color:#fff,stroke:none
    style D fill:#3067f0,color:#fff,stroke:none
```

| Modo | Como funciona | Quem entra |
| --- | --- | --- |
| **Este computador** | Escuta só em `127.0.0.1` | Ninguém de fora |
| **Tailscale** | Pela sua rede da [Tailscale](https://tailscale.com), que cifra | Quem tem o convite; ou só as contas que você listar (`ana@ufmg.br, *@ime.usp.br`), confirmadas pela Tailscale. É assim que o login de uma universidade ou empresa funciona aqui |
| **Direta** | Pelo [iroh](https://iroh.computer): os dois computadores se acham e conversam cifrados de ponta a ponta, atrás de qualquer roteador, sem conta e sem nada a configurar | Quem tem o convite **bate à porta primeiro**: você vê um nome e um código, o convidado vê o mesmo código, e você abre ou não |

> [!IMPORTANT]
> Uma sessão direta pede ajuda a um **retransmissor** para os dois computadores se encontrarem, e
> para passar adiante pacotes lacrados quando não há caminho direto. Ele vê os endereços dos dois,
> quando e quanto. **Ele nunca vê o texto.** De fábrica é o público da n0, que faz o iroh;
> `collab_relay` pode ser `none` (só funciona quando há um caminho direto) ou o endereço do seu.

### Um retransmissor seu

[`packaging/relay/`](https://github.com/masthierryi/texterm/tree/main/packaging/relay) tem um
`compose.yaml` e a configuração dele. Precisa de uma máquina com endereço público e um nome no DNS:

```sh
docker compose up -d
```

Depois, `collab_relay = "https://relay.example.org"` no texterm, para o anfitrião e os convidados.

<details>
<summary>Por que iroh, e não um contêiner do Docker com a sessão inteira?</summary>

Um contêiner pede um servidor, um domínio e alguém que cuide deles, antes da primeira palavra. A
maioria de quem escreve um artigo em dupla não tem nenhum dos três. O iroh não pede nada: acrescenta
10 MB ao programa e um ponto de encontro que não lê o que passa. Para quem tem um servidor, o
contêiner ainda vale para o retransmissor, e é isso que `packaging/relay` é. O próprio `texterm
serve` também roda em um servidor, sem janela, com o projeto no disco dele.

</details>

### Compilação no anfitrião

Convidados sem TeX podem pedir que o anfitrião compile. Cada pedido espera a resposta dele, e o PDF
vai para todos. **Leia antes o [modelo de
ameaças](../en/security.md#builds-by-the-host---host-compile)** (em inglês): isso roda o documento
deles na sua máquina.

### O que é compartilhado

Só os tipos de arquivo que um documento usa: texto, bibliografia, classes, estilos e figuras. As
suas receitas, ajustes, snippets, `.latexmkrc`, `texmf.cnf` e `.git` nunca atravessam, em nenhum
sentido. Um PDF só atravessa quando é figura de algum documento.

O estado da sessão é um banco SQLite na pasta de dados do texterm, e não na do projeto, então uma
pasta sincronizada não o corrompe. Um convidado que cai volta sem perder o que escreveu. Se o
projeto está em uma pasta na nuvem, o texterm oferece trabalhar em uma cópia e, no fim, compara cada
arquivo antes de devolver.

### Pela linha de comando

```sh
texterm serve --project tese --direct public      # ou --tailscale
```

`texterm serve --help` lista as opções.

## Sugestões de mudança

Selecione um trecho e escolha **Editar > Sugerir uma mudança**. O documento não muda: a sugestão
espera até que alguém abra **Editar > Sugestões**, veja a comparação e aceite ou não.

- **Pelo Git ou por uma pasta na nuvem**, elas ficam em `suggestions/<nome>.toml`, um arquivo por
  pessoa, e duas pessoas nunca entram em conflito.
- **Em uma sessão**, a sugestão é uma conversa na margem.

Aceitar só funciona enquanto o texto ainda é aquele para o qual ela foi feita. Se ele mudou, a
sugestão diz isso em vez de adivinhar.

## Git

`F10` abre o painel: mudanças, commits, ramos, receber e enviar. Um conflito é mostrado arquivo por
arquivo, com as escolhas ao lado. Antes de algo que troca arquivos, o texterm guarda uma versão do
projeto.

**Pessoas com acesso**, no mesmo painel, lista quem pode ler ou escrever no repositório do GitHub,
GitLab, Gitea ou Forgejo, e convida ou remove. Precisa de um token daquele servidor; o botão que
cria um abre a página certa, com as permissões certas.

Ponha o PDF gerado no `.gitignore`. Entre Windows e Linux, um `.gitattributes` com `* text=auto`
evita diferenças que são só fim de linha.

## Pasta na nuvem

1. Compartilhe a pasta e mantenha-a no computador. No OneDrive, marque **Sempre manter neste
   dispositivo**: um arquivo que só existe na nuvem falha ao compilar.
2. O texterm compila fora da pasta, então `.aux`, `.log` e afins não são enviados.
3. Não editem o mesmo arquivo ao mesmo tempo: o serviço cria cópias em conflito ou grava uma versão
   por cima da outra.
