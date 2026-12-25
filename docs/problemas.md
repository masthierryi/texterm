# Perguntas e problemas

## O PDF não sai

**"Não foi encontrado no PATH nem nas pastas de costume".** O texterm procura no `PATH` e nas pastas onde
cada instalador põe os programas. Instale o que falta (veja o
[tutorial](tutorial.md#1-instalar)) e tente de novo, sem reiniciar. Em uma pasta fora
do comum, indique-a em **Configurações > LaTeX** ou **Typst e Markdown**.

**Falta um pacote de LaTeX.** No TeX Live: `tlmgr install nome`. O MiKTeX baixa
sozinho, exceto no modo offline.

**O Markdown não vira PDF.** O Pandoc lê o texto, mas quem desenha as páginas é outro
programa: LaTeX, Typst, WeasyPrint ou wkhtmltopdf. Instale um deles.

**A compilação não termina.** O TeX pode esperar uma resposta que ninguém dará.
**Parar** encerra todos os processos. Depois, veja a última linha do registro.

**Um erro que não faz sentido.** **Compilador > Recompilar do zero**. Se o
preâmbulo guardado é o motivo, desligue-o em **Configurações > LaTeX**.

**Funciona no terminal e não aqui.** O texterm compila fora da pasta do projeto. Um
documento que lê os próprios auxiliares por um caminho fixo precisa de uma
[receita](configuracao.md#receitas) própria.

## O PDF sai, mas não aparece

Falta o PDFium, que vem com o programa publicado: `pdfium.dll` ou `libpdfium.so` ao
lado do executável. Quem compila o código executa `packaging/pdfium.sh`.

## O salto cai no lugar errado

Em LaTeX, compile de novo: o mapa é do último PDF. Em Typst e Markdown não há mapa, e
o salto pode errar no que o documento gera (sumário, numeração, texto de uma função).

## A janela

**Tela preta ou lenta no Linux.** O texterm desenha pela placa de vídeo. Confira o
driver; em uma máquina virtual, `LIBGL_ALWAYS_SOFTWARE=1 texterm` usa o processador.

**A transparência não funciona.** No Windows, depende da opção de transparência do
sistema. No Linux, de um compositor.

**Escondi tudo e me perdi.** `F1` a `F4` trazem os painéis de volta. `Ctrl+Shift+P`
abre a lista de comandos, e `Ctrl+,` as configurações, sempre.

**Voltar ao de fábrica.** Feche o programa e renomeie a pasta de
[configuração](configuracao.md). Ela é criada de novo na próxima vez.

## A correção sublinha tudo, ou nada

O dicionário do idioma não está instalado, ou é outro idioma: **Configurações >
Editor**. Para aceitar uma palavra, botão direito sobre ela.

## A IA não responde

O modelo precisa estar rodando: `ollama serve` e `ollama pull llama3.2`. Em
**Configurações > Assistente de IA**, atualize a lista de modelos. O modo offline
recusa serviços de fora, mas não um modelo neste computador.

## Uma pasta sincronizada

OneDrive, Dropbox e semelhantes funcionam: os auxiliares ficam fora. Marque a pasta
como **sempre disponível neste dispositivo**. Duas pessoas no mesmo arquivo, ao mesmo
tempo, pedem uma [sessão](colaboracao.md).

## Perdi alguma coisa

- Não salvei e o programa caiu: ao abrir de novo, ele oferece o texto recuperado.
- Mudei e salvei: **Arquivo > Histórico de versões**.
- Atualizei e uma opção sumiu: procure `config.toml.v0.bak` na pasta de configuração.

## Atualizar de uma versão alfa

Instale por cima. Ajustes, atalhos e temas são convertidos, com cópia dos arquivos
antigos. As teclas `F1` a `F4` mudaram: escondem o lado esquerdo, o de baixo, o de cima
e o direito, na ordem de `h j k l`.

## Relatar um problema

**Ajuda > Sobre** mostra a versão. Abra uma
[issue](https://github.com/masthierryi/texterm/issues) com o menor documento que
repete o problema. O registro copiado já esconde o nome do usuário, chaves e
endereços; confira mesmo assim. Uma falha de segurança se relata em particular:
[SECURITY.md](https://github.com/masthierryi/texterm/blob/main/SECURITY.md).
