# Colaboração

Há três jeitos de escrever junto, e cada um serve a uma situação:

| Situação | Use | O convidado precisa de TeX? | O anfitrião fica ligado? |
| --- | --- | --- | --- |
| Um por vez, sem preparo | Pasta na nuvem | Sim | Não |
| Cada um no seu tempo, com histórico | Git | Sim | Não |
| Ao mesmo tempo | Sessão do texterm | Não, se o anfitrião compila | Sim |

## Pasta na nuvem

1. Compartilhe a pasta do projeto e mantenha-a sincronizada no computador. No
   OneDrive, marque **Sempre manter neste dispositivo**: um arquivo que só existe
   na nuvem falha ao compilar.
2. As compilações do texterm ficam fora da pasta, então `.aux`, `.log` e afins não
   são enviados.
3. Não editem o mesmo arquivo ao mesmo tempo: o serviço cria cópias em conflito ou
   grava uma versão por cima da outra.

## Git

`F10` abre o painel: mudanças, commits, ramos, receber e enviar. Um conflito é
mostrado arquivo por arquivo, com as escolhas ao lado. Antes de uma mudança que
troca os arquivos, o texterm guarda uma versão do projeto.

Ponha o PDF gerado no `.gitignore`. Entre Windows e Linux, um `.gitattributes`
com `* text=auto` evita diferenças que são só fim de linha.

## Sessão

Várias pessoas no mesmo texto, com os cursores, os comentários na margem e o chat.
Não há servidor de terceiros nem versão na web: o computador de quem hospeda é o
servidor, e todos usam o texterm.

**Para hospedar:** ligue o módulo **Colaboração** em **Configurações > Módulos**,
abra o projeto e selecione **Ferramentas > Hospedar / Configurar colaboração**. Envie o convite. Há
um para quem lê e outro para quem escreve; trocar o convite derruba quem usou o
antigo.

**Para entrar:** **Ferramentas > Entrar em um projeto**, e cole o convite.

A sessão escuta só neste computador até que se escolha outra rede. Para pessoas em
redes diferentes, o caminho é a [Tailscale](https://tailscale.com): instale nos
dois computadores, compartilhe a máquina que hospeda e escolha Tailscale nas
configurações da sessão. O tráfego vai cifrado e ninguém precisa abrir portas.

**Compilar no anfitrião** dispensa o TeX no computador dos convidados. Leia antes o
[modelo de ameaças](seguranca.md): isso roda o documento deles na sua máquina.

### Onde ela fica

O estado da sessão é um banco SQLite, `session.db`, na pasta de dados do texterm e
não na do projeto; uma pasta sincronizada não o corrompe. Ele permite que um
convidado que caiu volte sem perder o que escreveu. Sessões do formato antigo
(`collab_meta.json`) são lidas uma vez e convertidas.

Se o projeto está em uma pasta da nuvem, o texterm oferece trabalhar em uma cópia
e, no fim, compara cada arquivo com o do começo antes de devolver.

### Pela linha de comando

```sh
texterm serve --project tese --tailscale
```

`texterm serve --help` lista as opções. O convite sai na saída de erro ao começar.
