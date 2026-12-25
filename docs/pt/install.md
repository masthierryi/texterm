# Instalar

O texterm é um programa só. TeX, Typst e Pandoc não vêm dentro dele: instale apenas o que os seus
documentos pedem, e ele os encontra sozinho.

| Você escreve | Para o PDF, precisa de |
| --- | --- |
| LaTeX | TeX Live ou MiKTeX |
| Typst | `typst` |
| Markdown | Pandoc **e** um destes: LaTeX, Typst, WeasyPrint ou wkhtmltopdf |

Sem nenhum deles, continua sendo um editor com prévia: o Modo Rápido desenha LaTeX e Markdown sem
compilar.

## Windows

Baixe `texterm-…-windows-x64-setup.exe` nas [versões
publicadas](https://github.com/masthierryi/texterm/releases) e execute. Não pede administrador. Uma
página mostra o que já existe no computador e oferece o que falta:

| Escolha | Tamanho e tempo | Origem |
| --- | --- | --- |
| TeX Live | **Mais de 8 GB; pode levar horas** | Instalador oficial, em `tug.ctan.org` |
| MiKTeX | Menor; baixa cada pacote no primeiro uso | `winget` |
| Typst, Pandoc | Pequenos | `winget` |
| Dicionários | Pequenos | `github.com/wooorm/dictionaries` |

> [!NOTE]
> O programa não é assinado, e o SmartScreen avisa na primeira vez: **Mais informações > Executar
> assim mesmo**. Para conferir o arquivo antes, compare-o com o `SHA256SUMS.txt`: `Get-FileHash
> .\texterm-*-setup.exe -Algorithm SHA256`

Para não instalar, extraia o `.zip` e abra `texterm.exe`.

## Linux

```sh
tar xf texterm-*-linux-x64.tar.gz
cd texterm-*-linux-x64
./install.sh              # pergunta antes de cada programa que falta, com o comando à vista
./install.sh --uninstall  # as configurações ficam
```

A instalação fica na sua pasta. O pacote pede glibc 2.39 ou mais nova (Ubuntu 24.04, Fedora 40,
Debian 13); em um sistema mais antigo, compile o código.

## macOS

> [!WARNING]
> O pacote é montado e testado em um Mac do GitHub, no processo de publicação. **Ninguém do projeto
> o abriu em um Mac próprio ainda.** Um relato do que funciona, e do que não funciona, ajuda de
> verdade.

Extraia o `.zip` (`arm64` para Apple Silicon, `x64` para Intel) e arraste `texterm.app` para
Aplicativos. Ele não tem assinatura paga, e o macOS recusa a primeira abertura: em **Ajustes do
Sistema > Privacidade e Segurança**, escolha **Abrir Mesmo Assim**.

## Pelo código

Com um Rust estável recente:

```sh
packaging/linux/libraries.sh             # só Debian e Ubuntu
cargo build --release --locked
packaging/pdfium.sh linux-x64 pdfium     # windows-x64, macos-arm64 ou macos-x64
```

A última linha baixa a PDFium, que desenha o PDF; ponha a biblioteca dela ao lado do programa.
`cargo build --release --locked --no-default-features` deixa de fora as sessões diretas entre redes:
10 MB a menos e cerca de 230 crates a menos para compilar.

## Remover

| Sistema | Como |
| --- | --- |
| Windows | **Configurações > Aplicativos**; o desinstalador pergunta se as suas configurações também saem |
| Linux | `./install.sh --uninstall` |
| macOS | Arraste para o lixo |

As chaves ficam no cofre de credenciais do sistema, e não em arquivos, e continuam lá: remova as
entradas que começam com `texterm` no Gerenciador de Credenciais, no Acesso às Chaves ou no
chaveiro. [Privacidade](privacy.md) lista todas as pastas.
