# Online collaboration

Edit the same project in a live texterm session. The host runs the session on their computer and
guests join with an invite. Everyone uses texterm. The host must remain online while guests connect.

| Situation | Use | Guests need TeX? | Host stays on? |
| --- | --- | --- | --- |
| One person at a time | A cloud folder | For local builds | No |
| Work at different times, with history | Git and suggestions | For local builds | No |
| Edit at the same time | A texterm session | No, if the host compiles for guests | Yes |

![Two people in the same text](../../assets/screenshots/session.gif)

## Start a session

### Host

1. Open the project in texterm and save pending edits.
2. Enable **Collaboration** in **Settings > Modules**, then open **Tools > Host / Collaboration Settings**.
3. Under **Network**, choose **This computer**, **Tailscale** or **Direct**. See [Which network](#which-network)
   before starting. Check the port and, if needed, enable **Compile for the guests**.
4. Select **Start session**. The invite is copied when the session is ready. Use **Copy Invite Link**
   to copy it again and send it privately to the intended guest.
5. Keep the session open. Use **End session** when finished. **Replace the invite** revokes old invites
   and disconnects their users.

The graphical host starts a separate session process. Open document edits synchronize live.
Save the document to write the current text to the project. For a synchronized project folder, consider **Project in a cloud folder > Use isolated copy**.
The session works on a local copy and compares changes with the original before writing them back.

### Guest

1. Enable **Collaboration** in **Settings > Modules** if the tools are hidden. For Tailscale, complete
   the network setup below first.
2. Open **Tools > Join Hosted Project**, paste the complete invite and select **Join**.
3. In **Direct** mode, compare the code shown while connecting with the host over a trusted channel.
   The host selects **Allow** or **Refuse**. Wait for the project to download.
4. Edit in the session. Use **Tools > Exit Session** to leave. Downloaded working files are kept
   separately from personal projects in a temporary folder.

Treat the invite like a password. Anyone who obtains it may attempt to join. Keep it out of public
channels and bug reports.

## Which network

| Mode | Setup and reach | Port and encryption |
| --- | --- | --- |
| **This computer** | Test with another texterm process on the host computer. Other devices cannot join. | WebSocket on `127.0.0.1`, default TCP port `8420`. No external network is needed. |
| **Tailscale** | Install and sign in to Tailscale on both devices. The guest needs access to the host through the tailnet or an authorized shared device. | texterm binds to the host's active Tailscale IPv4 address and selected TCP port (default `8420`). Tailscale encrypts traffic between devices. |
| **Direct** | Invite people on different networks through iroh. No Tailscale account or manual router forwarding is normally needed. A relay can help establish or carry the connection. | iroh encrypts the connection end to end. The texterm WebSocket port stays local to the host; internet transport uses iroh's UDP connectivity and, when needed, the relay. |

This computer and Tailscale use the invite as the access credential. Direct sessions in the
**graphical host** also ask for approval. The port must be available on the host. For Tailscale, allow the selected TCP port through the host
firewall and tailnet access policy. To change the port, end and restart the session. For Direct,
forwarding the texterm port on the router does not configure iroh.

### Tailscale setup

1. Install [Tailscale](https://tailscale.com/download) on both devices. Sign in and connect each
   device. Check with `tailscale status` and `tailscale ip -4`.
2. Use the same tailnet or share the host device with the guest through Tailscale. Check access rules
   if the guest cannot reach the host.
3. On the host select **Tailscale**. **Only these accounts** accepts comma-separated logins or domain
   patterns, for example `ana@ufmg.br, *@ime.usp.br`. Leave it empty to allow reachable devices with
   the invite. When set, texterm checks the Tailscale identity; tagged devices without a user login
   do not match.
4. Start the session and send the invite. The guest stays connected to Tailscale and joins in texterm.

An invite does not grant tailnet access. Configure sharing and access rules separately. Tailscale may
itself use a relay when a direct network path is unavailable.

### Direct setup

1. On the host select **Direct**. Set **Relay** to **Public** for the default n0 relay, **None** to
   disable relaying, or **Own address** for a separately operated relay.
2. Start the session and send the invite privately. The guest needs texterm with direct collaboration
   support and internet access for the public relay. A build made with `--no-default-features` omits
   direct sessions.
3. When the guest joins, verify the matching code and admit the guest. A reconnect within the same
   session can reuse the previous admission.

The relay can see network addresses, timing and traffic volume. It cannot read the end-to-end
encrypted text. The public relay is operated by n0 and has no service guarantee. With **None**, iroh
must establish a direct path. Restrictive firewalls or NATs may prevent this. A custom relay or
Tailscale may help when the public path is blocked.

### Run a relay

The repository's [packaging/relay](https://github.com/masthierryi/texterm/tree/main/packaging/relay)
contains a Docker Compose configuration. It requires a public server and a DNS name pointing to it.

1. Edit `relay.toml` and replace the hostname and contact email. Ensure the server can obtain a
   certificate for that name.
2. Allow inbound TCP ports `80` and `443` and UDP port `7842` as configured in `compose.yaml`.
   Port 80 is used for certificate issuance, 443 for HTTPS and 7842/UDP for address discovery.
3. From that directory run

   ```sh
   docker compose up -d
   ```

4. On the host set **Relay** to **Own address** and write the HTTPS URL, for example `https://relay.example.org`. Start a new
   session and share its new invite. The invite carries the host's relay address to the guest.

A relay forwards encrypted traffic and does not host the project. To keep the whole session on a
server, run `texterm serve` on that server instead.

### Local network and command line

For a same-computer test, use **This computer** and join on the same machine. For other devices,
prefer Tailscale or Direct. The command line also supports binding to a LAN address, but plain
`ws://` sends the token and text without encryption. Use a trusted encrypted network or a properly
configured TLS reverse proxy before exposing such a listener. Do not expose it directly to the
public internet.

For a LAN test, add `--bind 192.168.1.20` to the first command, using the host's
actual LAN address. Allow the chosen TCP port through the host firewall. The guest joins with the
printed invite from a device that can reach that address. Plain LAN WebSockets expose the invite
and text to anyone able to intercept the traffic.

Examples for a project directory named `thesis`

```sh
texterm serve --project thesis --initialize --port 8420
texterm serve --project thesis --initialize --tailscale --logins "ana@ufmg.br,*@ime.usp.br"
texterm serve --project thesis --initialize --direct public
```

Run one command at a time. The first listens on loopback. `--initialize` shares eligible project files
and reconciles them on restart. The server prints an editor invite. Without `--stdio-control`,
a direct session admits anyone with the invite without interactive host approval. Use the graphical
host for approval prompts, or integrate `--stdio-control` with a controller that answers admission
requests. Stop with Ctrl+C. `texterm serve --help` lists all options.

## Builds by the host

Guests without TeX can request a build when **Compile for the guests** is enabled. The host approves
or denies each request; the resulting PDF is shared with the session. This runs a guest's document
on the host machine. Use it only with trusted collaborators and read the
[threat model](security.md#builds-by-the-host---host-compile) first. Build restrictions are not an
operating-system sandbox.

## What is shared

Only eligible project files are shared, including text, bibliographies, classes, styles and figures.
Settings, recipes, snippets, `.latexmkrc`, `texmf.cnf` and `.git` are excluded. A PDF crosses only when
it is a figure or an authorized build result.

Session state is stored in a SQLite database in texterm's data folder, outside the project. A
disconnected guest can reconnect while the host session is still running. Invites and chat are not
stored in the session database.

### Connection problems

- **No host found:** Confirm the session is running and the invite is complete and current.
- **This computer:** The invite works only on the host computer. Choose Tailscale or Direct for a remote guest.
- **Tailscale:** Check both devices' connection status, sharing permissions, access rules and the
  host firewall for the chosen TCP port.
- **Direct:** Check the host's approval dialog and compare the code. If **None** fails, try **Public**.
  Restrictive networks may require Tailscale or a reachable custom relay.
- **Invite rejected:** Ask the host for the current invite. Replacing an invite revokes the old one.

## Suggested changes

Select a stretch and choose **Edit > Suggest a change**. The document does not change: the
suggestion waits until someone reviews it. A notice tells who suggested something: **Review
suggestions**, or **Edit > Suggestions**, goes straight to the comparison, with the author, the file and
the reason above it. **Accept** and **Reject** go on to the next one, and **Skip** leaves it waiting.
**1 of 5** opens the list, to jump to another; the files of suggestions that could not be read are told
there.

The first time, texterm asks for the name that the others will see.

- **Through Git or a cloud folder**, suggestions are in `suggestions/<name>.toml`, one file for each
  person, so two people never conflict.
- **In a session**, a suggestion is a conversation in the margin.

Accept only works while the words that the suggestion replaces still exist. When they are gone, the
comparison shows the suggestion alone, and it can only be rejected.

## Git

`F10` opens the panel: changes, commits, branches, pull and push. A conflict is shown file by file,
with the choices beside. Before anything that replaces files, texterm keeps a version of the
project.

**People with access**, in the same panel, lists who may read or write the repository on GitHub,
GitLab, Gitea or Forgejo, and invites or removes. It needs a token of that server; the button that
creates one opens the right page with the right permissions.

Put the generated PDF in `.gitignore`. Between Windows and Linux, a `.gitattributes` with `*
text=auto` avoids differences that are only line endings.

## Cloud folder

1. Share the folder and keep it on the computer. In OneDrive, mark **Always keep on this device**: a
   file that only exists in the cloud fails to compile.
2. texterm compiles outside the folder, so `.aux`, `.log` and the rest are not sent.
3. Do not edit the same file at the same time: the service makes conflicted copies, or writes one
   version over the other.
