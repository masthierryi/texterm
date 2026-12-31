# Privacidade e rede

> [!IMPORTANT]
> O texterm não tem conta, telemetria nem busca de atualizações. **Abrir o programa ou um projeto
> não envia nada.** O que sai do computador sai porque alguém pediu.

Não é só uma promessa: a cada mudança do código, um robô abre um projeto com todos os módulos
acordados, observa cada conexão que o programa tenta e falha se houver uma. A lista inteira de quem
usa a rede, quando, para onde e o que envia é uma página só:
**[NETWORK.md](https://github.com/masthierryi/texterm/blob/main/NETWORK.md)**, em inglês. A mesma
lista está no programa, em **Configurações > Geral > Rede**.

```mermaid
flowchart LR
    open[Abrir um projeto] --> no((nada))
    you[Um clique seu] --> door{{network.rs<br>a única porta}}
    door --> ref[Referências] & ai[IA] & git[Git] & ses[Sessão] & gal[Galeria, dicionários]
    off[Modo offline] -.->|fecha| door
    style no fill:#1a7f64,color:#fff,stroke:none
    style door fill:#3067f0,color:#fff,stroke:none
    style off fill:#c4483b,color:#fff,stroke:none
```

## Modo offline

**Configurações > Geral > Rede** tem uma chave que recusa todo pedido que sairia do computador. Nada
some da tela: o comando responde que o modo está ligado. O que roda aqui, como o Ollama ou o Zotero,
continua. Uma segunda chave deixa as sessões passarem com o resto fechado.

## Chaves

As chaves da IA, do Zotero, do Mendeley e dos servidores de Git são guardadas pelo próprio sistema,
cifradas com o seu login:

| Sistema | Onde |
| --- | --- |
| Windows | Gerenciador de Credenciais |
| macOS | Acesso às Chaves |
| Linux | Secret Service: GNOME Keyring ou KWallet |

Elas nunca estão em um arquivo de configuração, em um registro, em um convite ou em uma mensagem de
erro. Cada uma pertence a um endereço e só é enviada a ele: trocar o endereço da IA não leva a chave
antiga junto. Onde o sistema não tem esse cofre, a chave dura até o programa fechar, e a tela diz
isso.

Até a `0.6.0` elas ficavam em `secrets.toml`. A primeira abertura desta versão as leva para o cofre
e apaga o arquivo.

## O que fica no computador

| O quê | Windows | Linux | macOS |
| --- | --- | --- | --- |
| Configurações, atalhos, receitas, snippets, dicionários | `%APPDATA%\texterm` | `~/.config/texterm` | `~/Library/Application Support/texterm` |
| Compilações, que podem ser apagadas | `%LOCALAPPDATA%\texterm` | `~/.cache/texterm` | `~/Library/Caches/texterm` |
| Versões salvas, recuperação e sessões | `%LOCALAPPDATA%\texterm` | `~/.local/share/texterm` | `~/Library/Application Support/texterm` |

Na tela, no registro do compilador, nas mensagens de erro e no que uma sessão escreve, a sua pasta
pessoal vira `~`, e chaves, senhas, convites e endereços de rede viram `[REDACTED]`. **Configurações >
Geral > Privacidade** (`hide_user`) volta a mostrar o seu nome de usuário; o botão do registro é a mesma
chave. Um campo com um caminho o mostra inteiro enquanto você o edita, e **Copiar caminho** copia o
verdadeiro. Uma sugestão de mudança e uma sessão mostram o **Nome exibido** das configurações, nunca o
da sua conta: enquanto não há um, o texterm pergunta. Um commit sem nome no Git para com uma explicação, em
vez de usar o do computador.

No Windows, as primeiras compilações da 0.1.0 guardavam as configurações em `%USERPROFILE%\.config\texterm`. Nada
mais lê essa pasta, e ela pode ser apagada.

Para apagar tudo, desinstale, remova essas pastas e as entradas do texterm no cofre de credenciais.

## LGPD e GDPR

O autor do texterm não recebe nada, então o programa não é controlador nem operador dos seus dados.
Quem liga a IA ou uma sessão envia dados ao serviço ou às pessoas que escolheu, e valem os termos
deles.
