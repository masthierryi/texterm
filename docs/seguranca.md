# Modelo de ameaças

O que o texterm protege, de quem, e o que ele não protege.

## Abrir e compilar um projeto de outra pessoa

Um documento TeX é um programa. O texterm não o executa ao abrir; o Modo Rápido lê
o texto com um leitor próprio, sem TeX. **Compilar** é que roda código.

| Risco | Proteção | O que resta |
| --- | --- | --- |
| O documento chama comandos do sistema | Vale o padrão da distribuição, `shell_escape` restrito. O texterm só passa `-shell-escape` com **Externalizar TikZ**, que vem desligada e avisa disso | Com ela ligada, um documento pode rodar qualquer comando |
| Um `.latexmkrc` do projeto roda Perl | O modo automático não usa `latexmk` | Uma receita com `latexmk` lê o `.latexmkrc`, como no terminal |
| LuaLaTeX lê arquivos pelo Lua | — | Um documento LuaLaTeX lê o que o usuário lê. Não compile o que não confia |
| Um Markdown inclui arquivos de fora | O filtro recusa caminhos fora do projeto e, offline, endereços da rede | — |
| Um arquivo muito grande ou malfeito | O PDF é lido pelo PDFium na própria máquina; imagens têm limite de tamanho | O PDFium é código nativo e roda no mesmo processo |

## `texterm serve`

**Bens:** o texto do projeto, os outros arquivos do computador e a possibilidade
de rodar programas nele. **Confiança:** quem tem o convite é um colaborador
escolhido; a rede entre os dois não é confiável.

| Quem ataca | O que tenta | Proteção |
| --- | --- | --- |
| Alguém na rede, sem convite | Entrar | O padrão escuta só em `127.0.0.1`. O convite tem um segredo de 256 bits; o servidor guarda só o seu SHA-256 e compara em tempo constante. Depois de 6 tentativas, uma a cada 10 segundos por endereço |
| Alguém na rede | Ler o que passa | O `ws://` não é cifrado. Use `--tailscale`, que cifra, ou um proxy com TLS; ao escutar em outro endereço, o programa avisa |
| Um convidado que só lê | Escrever | Cada convite tem um papel, conferido a cada mensagem |
| Um convidado que escreve | Sair da pasta do projeto | Todo nome passa por `confined_path`: nada de `..`, caminho absoluto, link simbólico, nome reservado do Windows, `.git`, `.texterm` ou `texmf.cnf` |
| Um convidado que escreve | Esgotar o computador | 16 MiB por arquivo, 128 MiB por projeto, mensagens de 128 KiB, 32 por segundo |
| Um ex-convidado | Voltar | Trocar o convite derruba quem entrou com o antigo |

### Compilação no anfitrião (`--host-compile`)

Desligada de fábrica. Ligada, o documento de um convidado é compilado aqui. Pelo
programa, cada pedido espera a resposta de quem hospeda. A receita é fixa: `latexmk -norc
-no-shell-escape`, com `openin_any=p`, `openout_any=p` e `shell_escape=f`, um
tempo limite e uma cópia do projeto fora da pasta original. O convidado recebe o
PDF e o mapa de saltos; do registro, só uma mensagem fixa.

**Isto não é uma caixa de areia.** O TeX roda com o seu usuário. `--allow-latexmkrc`
libera Perl do projeto e só faz sentido entre pessoas que já trocariam um
programa entre si. Para mais que isso, rode o anfitrião em uma máquina virtual ou
em um contêiner.

## Arrastar, colar e anexar

Uma imagem solta no editor é copiada para a pasta de figuras; se um componente
do caminho for um link simbólico que leva para fora do projeto, a cópia é
recusada. Os arquivos que a IA pode receber são os do projeto, um a um, escolhidos
por quem escreve; `.git` e `.texterm` ficam de fora.

## Relatar uma falha

Veja [SECURITY.md](https://github.com/masthierryi/texterm/blob/main/SECURITY.md).
