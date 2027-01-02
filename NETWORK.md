# Network

texterm has no account, no telemetry and no update check. **Opening the program or a
project sends nothing.** Whatever leaves the computer leaves because someone asked for
it, and it is in the table below.

Three things keep this true:

- every request passes one door, [`crates/core/src/network.rs`](crates/core/src/network.rs),
  and a test fails when a file reaches the network without it, or when an address in the
  code is missing from this page;
- on every change, [`bench/guard.py`](bench/guard.py) opens a project with all modules
  awake under `strace` and fails on any connection to another computer;
- the same list is inside the program, in **Settings > General > Network**.

## Who uses the network

| Module | When | Where to | What is sent |
| --- | --- | --- | --- |
| Writing Helper | On **CTAN docs** or **Typst docs** | `ctan.org` or `typst.app` opens in the browser | The package name in the page address when applicable; one page for each package |
| Reference search | On a search in **Insert > References** | `api.crossref.org`, `export.arxiv.org`, `doi.org` | The words of the search, the name and version of texterm |
| Reference search, Zotero | On a search or a sync | `127.0.0.1:23119`; with a key, `api.zotero.org` | The search, your user number and your key |
| Reference search, Mendeley | On connecting an account, a search or a copy | `api.mendeley.com`, with an application you register at `dev.mendeley.com`; its consent page opens in the browser | The ID and the secret of your application, and the permission you gave. The library comes whole and the search happens here |
| Templates | On **More templates**, in the new project page, and on **Import** | The address in `template_index`; from the start, the gallery of this repository in `raw.githubusercontent.com/masthierryi/texterm` | A plain request |
| Spell check | On **Download**, or with `texterm --install-dictionary` | `raw.githubusercontent.com/wooorm/dictionaries` | The language |
| AI assistant (off by default) | On a message, on a refresh of the models and, if you turn it on, when typing pauses | The address you set; from the start `localhost:11434` (Ollama). Shortcuts fill in `api.openai.com`, `generativelanguage.googleapis.com` or `openrouter.ai` | The conversation, the files you attach, the text around the cursor and, for the suggestion while typing, the titles, the first paragraph and the names that repeat in the document, up to about 2,000 characters, if allowed, and your key in the header |
| Git | On fetch, pull and push | The remote of the repository | What `git` sends |
| Git, people with access | On opening that list in the Git panel, inviting and removing | The server of the remote: `api.github.com`, or your GitLab, Gitea or Forgejo | The name of the repository, who you invite, and your token for that server. The page that creates a token opens in the browser, at `github.com` or in your server |
| Collaboration (off by default) | While a session is open | The participants, on this computer or on Tailscale | The text, the figures, the cursor and the name you chose |
| Collaboration, direct sessions | While a session with the mode **Direct** is open, or on joining one | The participants, on any network, through [iroh](https://iroh.computer); and one relay: the public ones of n0, `*.relay.n0.iroh.link`, or yours, or none (`collab_relay`) | To the participants, the same as above, encrypted from end to end. The relay sees the addresses of both computers, when and how much, and never the text. The invite has the addresses of the host |
| LaTeX, packages | On **Download and compile**, when the document uses a package that is not on this computer; without the question, if you choose so in **Settings > LaTeX** | `mirrors.ctan.org`, which passes to a mirror near you, by the `retex` program | The names of the packages |
| LaTeX, installers | On **Install** beside TeX Live or MiKTeX in **Settings > LaTeX**, or with `texterm --install-tex-live`; on Windows | TeX Live: `tug.ctan.org`. MiKTeX: the source of `winget` | A plain request |
| Typst | On compiling a document that imports `@preview/…` | `packages.typst.org`, by the `typst` program | The name of the package |
| Markdown to PDF | On compiling a document with an image or a style from another address | The address in the document, by Pandoc | A plain request |

MiKTeX may also download a missing package while it compiles; that is a setting of MiKTeX.

## Offline mode

Two switches in **Settings > General > Network**:

- **Offline mode** refuses every request that would leave the computer. Nothing disappears
  from the screen: the command answers that the mode is on. What runs here, such as Ollama
  or Zotero in `localhost`, keeps working. Compilers receive a proxy on a closed port, so
  a missing package becomes an immediate error.
- **Offline mode also blocks sessions**, on from the start. With it off, collaboration on
  the local network or Tailscale continues while the rest stays offline.

Stopping an outside program depends on it obeying the proxy variables. For a guarantee,
use the firewall of the system.
