# Writing together

| Situation | Use | Guests need TeX? | Host stays on? |
| --- | --- | --- | --- |
| One at a time, no setup | A cloud folder | Yes | No |
| Each at their own time, with history | Git, and suggestions | Yes | No |
| **At the same time** | A session of texterm | No, if the host compiles | Yes |

![Two people in the same text](../../assets/screenshots/session.gif)

## A session

There is no account, no server of ours and no version on the web: the computer of who hosts is the
server, and everybody uses texterm.

**To host.** Wake **Collaboration** in **Settings > Modules**, open the project and choose **Tools >
Host / Collaboration Settings**. Send the invite: there is one to read and another to write, and
changing it puts out who used the old one.

**To join.** **Tools > Join Hosted Project**, and paste the invite.

### Which network

```mermaid
flowchart TD
    q{Where are the others?} -->|on this computer, for a test| L[This computer]
    q -->|all have Tailscale| T[Tailscale]
    q -->|anywhere, nothing to install| D[Direct]
    style L fill:#5c5c5c,color:#fff,stroke:none
    style T fill:#1a7f64,color:#fff,stroke:none
    style D fill:#3067f0,color:#fff,stroke:none
```

| Mode | How it works | Who can enter |
| --- | --- | --- |
| **This computer** | Listens only on `127.0.0.1` | Nobody from outside |
| **Tailscale** | Through your [Tailscale](https://tailscale.com) network, which encrypts | Who has the invite; or only the accounts you list (`ana@ufmg.br, *@ime.usp.br`), confirmed by Tailscale. That is how the login of a university or company works here |
| **Direct** | Through [iroh](https://iroh.computer): the two computers find each other and talk encrypted from end to end, behind any router, with no account and nothing to configure | Who has the invite **knocks first**: you see a name and a code, the guest sees the same code, and you open the door or not |

> [!IMPORTANT]
> A direct session asks for help from a **relay** to make the two computers meet, and to pass on
> sealed packets when no direct path exists. The relay sees the addresses of both, when and how
> much. **It never sees the text.** From the start it is the public one of n0, who make iroh;
> `collab_relay` can be `none` (only works when a direct path exists) or the address of yours.

### A relay of your own

[`packaging/relay/`](https://github.com/masthierryi/texterm/tree/main/packaging/relay) has a
`compose.yaml` and its settings. It needs a machine with a public address and a name in the DNS:

```sh
docker compose up -d
```

Then `collab_relay = "https://relay.example.org"` in texterm, for host and guests.

<details>
<summary>Why iroh, and not a Docker container with the whole session?</summary>

A container needs a server, a domain and someone to look after them, before the first word. Most
people who write a paper together have none of the three. iroh needs nothing: it adds 10 MB to the
program and one meeting point that cannot read what passes. For who has a server, the container is
still worth it for the relay, and that is what `packaging/relay` is. `texterm serve` itself also
runs on a server, without a window, with the project in its disk.

</details>

### Builds by the host

Guests without TeX can ask the host to compile. Each request waits for an answer of the host, and
the PDF goes to everybody. **Read the [threat model](security.md#builds-by-the-host---host-compile)
first**: this runs their document on your machine.

### What is shared

Only the kinds of file a document uses: text, bibliography, classes, styles and figures. Your
recipes, settings, snippets, `.latexmkrc`, `texmf.cnf` and `.git` never cross, in either direction.
A PDF crosses only when it is a figure of some document.

The state of the session is a SQLite database in the data folder of texterm, not in the project, so
a synchronized folder does not damage it. A guest who falls comes back without losing what was
written. If the project is in a cloud folder, texterm offers to work on a copy and, at the end,
compares each file before giving it back.

### From the command line

```sh
texterm serve --project thesis --direct public      # or --tailscale
```

`texterm serve --help` lists the options.

## Suggested changes

Select a stretch and choose **Edit > Suggest a change**. The document does not change: the
suggestion waits until someone opens **Edit > Suggestions**, sees it as a comparison and accepts it
or not.

- **Through Git or a cloud folder**, suggestions are in `suggestions/<name>.toml`, one file for each
  person, so two people never conflict.
- **In a session**, a suggestion is a conversation in the margin.

Accept only works while the text still is the one the suggestion was made for. If it changed, the
suggestion says so instead of guessing.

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
