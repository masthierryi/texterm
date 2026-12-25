# Privacidade e rede

O texterm não tem conta, telemetria nem busca de atualizações. Ao abrir o
programa ou um projeto ele não faz nenhum pedido à rede. Tudo o que sai do
computador sai porque alguém pediu, e está na tabela abaixo.

## O que usa a rede

| Quem | Quando | Para onde | O que envia |
| --- | --- | --- | --- |
| Referências | Ao procurar em **Inserir > Referências** | `api.crossref.org`, `export.arxiv.org` | O que foi digitado na busca, o nome e a versão do texterm |
| Zotero | Ao procurar ou sincronizar | `127.0.0.1:23119`; com chave, `api.zotero.org` | A busca, o número de usuário e a chave de quem a cadastrou |
| Dicionários | Ao selecionar **Baixar**, ou com `texterm --install-dictionary` | `raw.githubusercontent.com/wooorm/dictionaries` | O idioma |
| IA (desligada de fábrica) | Ao enviar uma mensagem, atualizar os modelos ou, se ativada, ao pausar a digitação | O endereço configurado; de fábrica, `localhost:11434` (Ollama) | A conversa, os arquivos anexados e o texto em volta do cursor, se permitido; a chave, no cabeçalho |
| Git | Ao buscar, receber ou enviar | O remoto do repositório | O que o `git` envia |
| Sessão (desligada de fábrica) | Enquanto a sessão está aberta | Os participantes, na rede local ou na Tailscale | O texto, as figuras, o cursor e o nome escolhido |
| Typst | Ao compilar um documento que importa `@preview/…` | `packages.typst.org`, pelo programa `typst` | O nome do pacote |
| Pandoc | Ao compilar um Markdown com imagem ou estilo de outro endereço | O endereço que está no documento | Um pedido comum |
| MiKTeX | Ao compilar com um pacote que falta | O repositório do MiKTeX | O nome do pacote |

A mesma lista está no programa, em **Configurações > Geral > Rede**. Ela é lida
dos módulos (`crates/core/src/modules.rs`), então não fica para trás.

## Modo offline

Em **Configurações > Geral > Rede** há duas chaves:

- **Modo offline** recusa todo pedido que sairia do computador. Nada some da
  tela: o comando responde que o modo está ligado. O que roda aqui mesmo, como o
  Ollama ou o Zotero em `localhost`, continua. Os compiladores recebem um proxy
  em uma porta fechada, e um pacote que falta vira um erro imediato.
- **O modo offline também bloqueia sessões**, ligada de fábrica. Desligada, a
  colaboração na rede local ou na Tailscale continua com o resto fora da rede.

Os pedidos passam por um lugar só, `crates/core/src/network.rs`. O bloqueio dos
programas de fora depende de eles respeitarem as variáveis de proxy; para uma
garantia, use o firewall do sistema.

## O que fica no computador

| O quê | Windows | Linux |
| --- | --- | --- |
| Configurações, atalhos, receitas, snippets, dicionários | `%APPDATA%\texterm` | `~/.config/texterm` |
| Compilações, versões salvas, recuperação e sessões | `%LOCALAPPDATA%\texterm` | `~/.cache/texterm` e `~/.local/share/texterm` |

As chaves da IA e do Zotero ficam em `secrets.toml`, separadas das configurações
e sem cifra, legíveis pelo usuário do computador. Quem prefere não gravá-las pode usar as variáveis
`OPENAI_API_KEY`, `GEMINI_API_KEY` e `OPENROUTER_API_KEY`. Exportar as
configurações não leva as chaves.

Nos registros do compilador, nas mensagens de erro e no que uma sessão escreve,
a pasta do usuário vira `~`, e chaves, senhas, convites e endereços de rede viram
`[REDACTED]` (`crates/core/src/privacy.rs`). No registro do compilador isso tem
um botão para mostrar o original.

## LGPD

O texterm não é operador nem controlador de dados: o autor do programa não
recebe nada. Quem liga a IA ou uma sessão envia dados ao serviço ou às pessoas
que escolheu, e valem os termos deles. Para apagar tudo, desinstale e remova as
pastas da tabela acima; o desinstalador do Windows pergunta se deve removê-las.
