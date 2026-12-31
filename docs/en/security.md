# Threat model

What texterm protects, from whom, and what it does not protect.

## Opening and compiling the project of another person

A TeX document is a program. texterm does not run it on opening; Fast Mode reads the text with its
own reader, without TeX. **Compiling** is what runs code.

| Risk | Protection | What remains |
| --- | --- | --- |
| The document calls commands of the system | The default of the distribution, restricted `shell_escape`. texterm only passes `-shell-escape` with **Externalize TikZ**, which comes off and says so | With it on, a document can run any command |
| A `.latexmkrc` of the project runs Perl | The automatic mode does not use `latexmk` | A recipe with `latexmk` reads the `.latexmkrc`, as in a terminal |
| LuaLaTeX reads files through Lua | — | A LuaLaTeX document reads what you can read. Do not compile what you do not trust |
| A Markdown includes files from outside | The filter refuses paths outside the project and, offline, network addresses | — |
| A document to import or export | Pandoc reads it in its `--sandbox`; figures from outside the project become a note | Pandoc itself |
| A template of the gallery | Only names a session could share, limited sizes, and the SHA-256 of the list for each file. It is compiled with the same limits as any document | Who controls the address in `template_index` controls the list |
| A very large or malformed file | Pictures have a size limit; PDFs are read by PDFium | PDFium is native code in the same process |
| A suggestion of the AI | It opens as a comparison, and only **Accept** writes it | What the AI says may be wrong |

## `texterm serve`

**What is worth protecting:** the text of the project, the other files of the computer, and running
programs on it. **Trust:** who has the invite is a chosen collaborator; the network between the two
is not trusted.

| Attacker | Tries to | Protection |
| --- | --- | --- |
| Somebody on the network, without an invite | Enter | The default only listens on `127.0.0.1`. The invite has a secret of 256 bits; the server keeps only its SHA-256 and compares in constant time. After 6 attempts, one every 10 seconds for each address |
| Somebody with a leaked invite of a direct session | Enter | The invite only lets one knock. A person at the host sees the name and a code, the same on both screens, and opens or not |
| Somebody with a leaked invite, on Tailscale | Enter | With `collab_logins`, the account confirmed by Tailscale has to be on the list |
| Somebody on the network | Read what passes | Tailscale and direct sessions encrypt. A plain `ws://` on another address does not, and the program says so |
| The relay of a direct session | Read or change the text | It only passes sealed packets; the key of the host is in the invite. It does see addresses, times and sizes |
| A guest who only reads | Write | Each invite has a role, checked on every message |
| A guest who writes | Leave the folder of the project | Every name goes through `confined_path`: no `..`, absolute path, symbolic link, reserved name of Windows, `.git`, `.texterm`, `.latexmkrc` or `texmf.cnf`; no two names that differ only in case |
| A guest who writes | Exhaust the computer | 16 MiB for each file, 128 MiB for the project, messages of 32 MiB for a text and 128 KiB for the rest, 32 a second |
| A former guest | Come back | Changing the invite puts out who used the old one |

### Builds by the host (`--host-compile`)

Off from the start. On, the document of a guest is compiled here, and each request waits for the
answer of the host. The recipe is fixed: `latexmk -norc -no-shell-escape`, with `openin_any=p`,
`openout_any=p`, `shell_escape=f`, a time limit, and a copy of the project outside the original
folder. The guest receives the PDF and the map of jumps; of the log, only a fixed message.

> [!CAUTION]
> **This is not a sandbox.** TeX runs with your user, and LuaLaTeX can read what you can read. For
> more than trusted people, run the host in a virtual machine or a container.

## Dragging, pasting and attaching

A picture dropped in the editor is copied to the figures folder; if a part of the path is a symbolic
link that leads outside the project, the copy is refused. The files the AI may receive are the ones
of the project, one by one, chosen by who writes; `.git` and `.texterm` stay out.

## Reporting a flaw

See [SECURITY.md](https://github.com/masthierryi/texterm/blob/main/SECURITY.md).
