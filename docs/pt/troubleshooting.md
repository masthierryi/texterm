# Problemas

## O PDF não sai

| Sinal | O que fazer |
| --- | --- |
| *Não foi encontrado no PATH nem nas pastas de costume* | Instale o que falta ([qual](install.md)) e tente de novo, sem reiniciar. Em uma pasta fora do comum, indique-a em **Configurações > LaTeX** ou **Typst e Markdown** |
| Falta um pacote de LaTeX | TeX Live: `tlmgr install nome`. O MiKTeX baixa sozinho, exceto no modo offline |
| O Markdown não vira PDF | O Pandoc lê o texto, mas outro programa desenha as páginas: instale LaTeX, Typst, WeasyPrint ou wkhtmltopdf |
| A compilação não termina | O TeX pode esperar uma resposta que ninguém dará. **Parar** encerra todos os processos; a última linha do registro diz onde |
| Um erro que não faz sentido | **Compilador > Recompilar do zero**. Se o preâmbulo guardado é o motivo, desligue-o em **Configurações > LaTeX** |
| Funciona no terminal e não aqui | O texterm compila fora da pasta do projeto. Um documento que lê os próprios auxiliares por um caminho fixo precisa de uma [receita](configuration.md#receitas) |

## O PDF sai, mas não aparece

Falta a PDFium. Ela vem com o programa publicado: `pdfium.dll`, `libpdfium.so` ou `libpdfium.dylib`
ao lado do executável. Quem compila o código executa `packaging/pdfium.sh`.

## Um salto cai no lugar errado

Em LaTeX, compile de novo: o mapa é do último PDF. Typst e Markdown não têm mapa, e um salto pode
errar no que o documento gera (sumário, numeração, texto de uma função).

## A janela

- **Preta ou lenta, no Linux.** O texterm desenha pela placa de vídeo. Confira o driver; em uma
  máquina virtual, `LIBGL_ALWAYS_SOFTWARE=1 texterm` usa o processador.
- **Não abre, ou o desenho sai errado.** O texterm escolhe DirectX 12, Vulkan ou Metal, e tenta o OpenGL
  sozinho quando isso falha. Para escolher à mão, defina a variável `WGPU_BACKEND` como `gl`, `vulkan` ou
  `dx12` antes de abri-lo.
- **A transparência não funciona.** No Windows ela segue a opção de transparência do sistema; no
  Linux, precisa de um compositor.
- **Escondi tudo.** `F1` a `F4` trazem os painéis de volta. `Ctrl+Shift+P` abre a lista de comandos
  e `Ctrl+,` as configurações, sempre.
- **Voltar ao de fábrica.** Feche o programa e renomeie a [pasta de configuração](configuration.md).
  Ela é criada de novo.

## Desligar módulos não diminuiu a memória

É esperado: um módulo só é carregado quando usado, então o que nunca se abriu não estava na memória.
Os [números](../en/performance.md#memory) mostram o que ocupa uma janela parada.

## A correção sublinha tudo, ou nada

O dicionário do idioma não está instalado, ou o texto é de outro: **Configurações > Editor**. Para
aceitar uma palavra, botão direito sobre ela.

## A IA não responde

O modelo precisa estar rodando: `ollama serve` e `ollama pull llama3.2`. Em **Configurações >
Assistente de IA**, atualize a lista de modelos. O modo offline recusa serviços de fora, mas não um
modelo neste computador.

## Uma sessão direta não conecta

Os dois lados precisam de internet, e o anfitrião precisa abrir a porta quando o convidado bate. Com
`collab_relay = "none"` ela só conecta quando há um caminho direto; volte a `public` para distinguir
os dois casos. Algumas empresas e universidades bloqueiam o que não é web: tente a
[Tailscale](collaboration.md#qual-rede) ou um retransmissor seu na porta 443.

## Uma chave é pedida de novo a cada vez

O sistema não tem um cofre de credenciais aberto. No Linux, instale e desbloqueie o GNOME Keyring ou
o KWallet; sem um, a chave dura até o programa fechar.

## Perdi alguma coisa

- Não salvei e o programa caiu: ao abrir de novo, ele oferece o texto recuperado.
- Mudei e salvei: **Arquivo > Histórico de versões**.
- Atualizei e uma opção sumiu: procure `config.toml.v0.bak` na pasta de configuração.

## Relatar um problema

**Ajuda > Sobre o texterm** mostra a versão. Abra uma
[issue](https://github.com/masthierryi/texterm/issues) com o menor documento que repete o problema.
O registro copiado já esconde o seu nome, chaves e endereços; confira mesmo assim. Uma falha de
segurança se relata em particular:
[SECURITY.md](https://github.com/masthierryi/texterm/blob/main/SECURITY.md).
