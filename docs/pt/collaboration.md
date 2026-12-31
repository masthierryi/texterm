# Colaboração online

Edite o mesmo projeto em uma sessão ao vivo do texterm. O anfitrião executa a sessão no próprio
computador e os convidados entram com um convite. Todos usam texterm. O anfitrião precisa manter a
sessão aberta enquanto houver convidados conectados.

| Situação | Use | O convidado precisa de TeX? | O anfitrião fica ligado? |
| --- | --- | --- | --- |
| Uma pessoa por vez | Pasta na nuvem | Para compilar localmente | Não |
| Em momentos diferentes, com histórico | Git e sugestões | Para compilar localmente | Não |
| Editar ao mesmo tempo | Sessão do texterm | Não, se o anfitrião compilar | Sim |

![Duas pessoas no mesmo texto](../../assets/screenshots/session.gif)

## Iniciar uma sessão

### Anfitrião

1. Abra o projeto no texterm e salve as alterações pendentes.
2. Ative **Colaboração** em **Configurações > Módulos** e abra **Ferramentas > Hospedar / Configurar colaboração**.
3. Em **Rede**, escolha **Este computador**, **Tailscale** ou **Direta**. Consulte [Qual rede](#qual-rede).
   Confira a porta e, se necessário, ative **Compilar para os convidados**.
4. Selecione **Iniciar a sessão**. Quando a sessão estiver pronta, o convite será copiado. Use
   **Copiar convite** para copiá-lo novamente e envie-o em privado.
5. Mantenha a sessão aberta. Encerre-a ao terminar. **Trocar o convite** revoga as conexões que usam
   o convite antigo.

A interface inicia um processo separado para a sessão. As edições dos documentos abertos são
sincronizadas ao vivo. Salve o documento para gravar o texto no projeto. Para projetos em pastas sincronizadas, considere **Projeto em pasta na nuvem > Usar cópia
isolada**. A sessão trabalha em uma cópia local e compara as alterações com o original antes de devolvê-las.

### Convidado

1. Ative **Colaboração** em **Configurações > Módulos** se as ferramentas estiverem ocultas. Para
   Tailscale, configure a rede primeiro.
2. Abra **Ferramentas > Entrar em um projeto**, cole o convite completo e selecione **Entrar**.
3. Na sessão **Direta**, compare o código exibido com o do anfitrião por um canal confiável. O
   anfitrião escolhe **Permitir** ou **Recusar**. Aguarde o download do projeto.
4. Edite na sessão. Use **Ferramentas > Sair da sessão** para sair. Os arquivos baixados ficam em uma
   pasta temporária separada dos projetos pessoais.

Trate o convite como uma senha. Quem obtiver o link poderá tentar entrar. Evite publicá-lo em canais
abertos ou relatórios de erro.

## Qual rede

| Modo | Alcance | Porta e criptografia |
| --- | --- | --- |
| **Este computador** | Teste com outro processo do texterm no mesmo computador. Outros dispositivos não entram. | WebSocket em `127.0.0.1`, por padrão na porta TCP `8420`. |
| **Tailscale** | Instale e conecte o Tailscale nos dois dispositivos. O convidado precisa alcançar o anfitrião pela tailnet ou por compartilhamento autorizado. | O texterm usa o IPv4 ativo do Tailscale e a porta TCP escolhida (padrão `8420`). O Tailscale cifra o tráfego entre dispositivos. |
| **Direta** | Convide pessoas em outras redes pelo iroh. Normalmente dispensa conta Tailscale e encaminhamento manual de portas. Um retransmissor pode ajudar a estabelecer ou manter a conexão. | O iroh cifra a conexão de ponta a ponta. A porta WebSocket do texterm fica local no anfitrião; o transporte usa a conectividade UDP do iroh e, quando necessário, o retransmissor. |

Este computador e Tailscale usam o convite como credencial de acesso. Na interface, a sessão
Direta também pede autorização. A porta precisa estar livre no anfitrião. No Tailscale, permita a porta TCP escolhida no firewall e nas
regras de acesso da tailnet. Para mudar a porta, encerre e reinicie a sessão. Na conexão direta,
encaminhar a porta do texterm no roteador não configura o iroh.

### Configurar Tailscale

1. Instale o [Tailscale](https://tailscale.com/download) nos dois dispositivos. Entre na conta e
   conecte-os. Confira a conexão com `tailscale status` e `tailscale ip -4`.
2. Use a mesma tailnet ou compartilhe o dispositivo do anfitrião pelo Tailscale. Confira as regras
   de acesso se o convidado não conseguir alcançar o anfitrião.
3. No anfitrião, selecione **Tailscale**. Em **Só estas contas**, informe logins separados por
   vírgulas, como `ana@ufmg.br, *@ime.usp.br`. Deixe vazio para aceitar dispositivos acessíveis com
   o convite. Quando há uma lista, o texterm verifica a identidade no Tailscale; dispositivos
   identificados apenas por tags não correspondem a um login.
4. Inicie a sessão e envie o convite. O convidado permanece conectado ao Tailscale e entra pelo texterm.

O convite não concede acesso à tailnet. O compartilhamento e as regras de acesso são configurados
separadamente. O próprio Tailscale pode usar um retransmissor quando não há caminho direto.

### Configurar a conexão direta

1. Selecione **Direta**. Em **Retransmissor**, use **Público** para o serviço padrão da n0, **Nenhum** para
   desativar a retransmissão ou **Endereço próprio** para um retransmissor próprio.
2. Inicie a sessão e envie o convite em privado. O convidado precisa de uma versão do texterm com
   suporte direto e acesso à internet para usar o retransmissor público. Uma compilação com
   `--no-default-features` não inclui sessões diretas.
3. Quando o convidado entrar, confira o código e autorize a entrada. Uma reconexão na mesma sessão
   pode reutilizar a autorização anterior.

O retransmissor vê os endereços de rede, os horários e o volume de tráfego. Não lê o texto cifrado de
ponta a ponta. O serviço público da n0 não tem garantia de disponibilidade. Com **Nenhum**, a conexão
depende de um caminho direto. Redes restritivas podem exigir Tailscale ou um retransmissor próprio.

### Executar um retransmissor

[packaging/relay](https://github.com/masthierryi/texterm/tree/main/packaging/relay) contém a configuração
do Docker Compose. É necessário um servidor público e um nome DNS apontando para ele.

1. Edite `relay.toml` e substitua o nome do servidor e o e-mail de contato. Permita a emissão do
   certificado para esse nome.
2. Libere as portas TCP `80` e `443` e UDP `7842` conforme `compose.yaml`. A porta 80 é usada para
   emitir o certificado, 443 para HTTPS e 7842/UDP para descobrir endereços.
3. Nesse diretório, execute

   ```sh
   docker compose up -d
   ```

4. No anfitrião, selecione **Endereço próprio** em **Retransmissor** e informe a URL HTTPS, por exemplo `https://relay.example.org`.
   Inicie uma nova sessão e envie o novo convite. Ele contém o endereço do retransmissor do anfitrião.

O retransmissor encaminha tráfego cifrado e não hospeda o projeto. Para executar a sessão inteira em
um servidor, use `texterm serve` nesse servidor.

### Rede local e linha de comando

Para testar no mesmo computador, use **Este computador**. Para outros dispositivos, prefira Tailscale
ou Direta. A linha de comando também permite escutar em um endereço da rede local, mas `ws://` sem
proteção transmite o token e o texto em claro. Use uma rede cifrada confiável ou um proxy reverso TLS
configurado corretamente. Evite expor o serviço diretamente à internet.

Para testar na rede local, acrescente `--bind 192.168.1.20` ao primeiro comando, usando o endereço
do anfitrião. Libere a porta TCP 8420 (ou a escolhida) no firewall. O convidado entra com o convite
impresso em um dispositivo que alcance esse endereço. WebSockets sem criptografia expõem o convite
e o texto a quem puder interceptar o tráfego.

Exemplos para hospedar um projeto chamado `tese`

```sh
texterm serve --project tese --initialize --port 8420
texterm serve --project tese --initialize --tailscale --logins "ana@ufmg.br,*@ime.usp.br"
texterm serve --project tese --initialize --direct public
```

Execute um comando por vez. O primeiro escuta apenas no próprio computador. `--initialize` compartilha os arquivos elegíveis e os reconcilia ao reiniciar. O servidor imprime um
convite de editor. Sem `--stdio-control`, uma sessão direta aceita quem tem o convite sem pedir
aprovação interativa. Use a interface para receber pedidos de entrada ou integre `--stdio-control` a
um controlador que responda aos pedidos. Encerre com Ctrl+C. `texterm serve --help` lista as opções.

## Compilação no anfitrião

Convidados sem TeX podem pedir uma compilação quando **Compilar para os convidados** está ativado. O
anfitrião aprova ou recusa cada pedido e o PDF resultante é compartilhado. Isso executa o documento
do convidado no computador do anfitrião. Use apenas com colaboradores confiáveis e leia antes o
[modelo de ameaças](../en/security.md#builds-by-the-host---host-compile) (em inglês). As restrições de
compilação não são uma sandbox do sistema operacional.

## O que é compartilhado

São compartilhados apenas arquivos elegíveis do projeto, incluindo texto, bibliografias, classes,
estilos e figuras. Ajustes, receitas, snippets, `.latexmkrc`, `texmf.cnf` e `.git` ficam de fora.
Um PDF atravessa quando é uma figura ou um resultado de compilação autorizado.

O estado da sessão fica em um banco SQLite na pasta de dados do texterm, fora do projeto. Isso evita
que o banco fique em pastas sincronizadas. Um convidado desconectado pode voltar enquanto a sessão
estiver ativa. Convites e chat não são armazenados no banco da sessão.

### Problemas de conexão

- **Anfitrião não encontrado:** Confira se a sessão está aberta e se o convite está completo e atual.
- **Este computador:** O convite funciona apenas no computador anfitrião. Use Tailscale ou Direta para acesso remoto.
- **Tailscale:** Confira a conexão dos dispositivos, o compartilhamento, as regras de acesso e o firewall.
- **Direta:** Confira o pedido de autorização e o código. Se **Nenhum** falhar, tente **Público**. Redes restritivas podem exigir Tailscale ou um retransmissor próprio.
- **Convite recusado:** Peça o convite atual ao anfitrião. Trocar o convite revoga o anterior.

## Sugestões de mudança

Selecione um trecho e escolha **Editar > Sugerir uma mudança**. O documento não muda: a sugestão
espera até que alguém a revise. Um aviso diz quem sugeriu algo: **Revisar sugestões**, ou
**Editar > Sugestões**, vai direto à comparação, com o autor, o arquivo e o motivo acima dela.
**Aceitar** e **Recusar** passam à seguinte, e **Pular** a deixa esperando. **1 de 5** abre a lista, para
ir a outra; os arquivos de sugestões que não puderam ser lidos aparecem ali.

Na primeira vez, o texterm pergunta o nome que os outros verão.

- **Pelo Git ou por uma pasta na nuvem**, elas ficam em `suggestions/<nome>.toml`, um arquivo por
  pessoa, e duas pessoas nunca entram em conflito.
- **Em uma sessão**, a sugestão é uma conversa na margem.

Aceitar só funciona enquanto as palavras que a sugestão troca ainda existem. Quando elas somem, a
comparação mostra só a sugestão, que então só pode ser recusada.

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
