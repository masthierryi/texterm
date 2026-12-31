# Privacy and network

> [!IMPORTANT]
> texterm has no account, no telemetry and no update check. **Opening the program or a project sends
> nothing.** What leaves the computer leaves because someone asked for it.

This is not only a promise: on every change of the code, a robot opens a project with every module
awake, watches each connection the program tries, and fails if there is one. The whole list of who
uses the network, when, where to and what is sent is one page:
**[NETWORK.md](https://github.com/masthierryi/texterm/blob/main/NETWORK.md)**. The same list is in
the program, in **Settings > General > Network**.

```mermaid
flowchart LR
    open[Opening a project] --> no((nothing))
    you[Your click] --> door{{network.rs<br>the only door}}
    door --> ref[References] & ai[AI] & git[Git] & ses[Session] & gal[Gallery, dictionaries]
    off[Offline mode] -.->|closes| door
    style no fill:#1a7f64,color:#fff,stroke:none
    style door fill:#3067f0,color:#fff,stroke:none
    style off fill:#c4483b,color:#fff,stroke:none
```

## Offline mode

**Settings > General > Network** has one switch that refuses every request that would leave the
computer. Nothing disappears from the screen: the command answers that the mode is on. What runs
here, such as Ollama or Zotero, keeps working. A second switch lets sessions pass while the rest
stays closed.

## Keys and tokens

The keys of the AI, Zotero, Mendeley and the Git servers are kept by the system itself, encrypted
with your login:

| System | Where |
| --- | --- |
| Windows | Credential Manager |
| macOS | Keychain |
| Linux | Secret Service: GNOME Keyring or KWallet |

They are never in a settings file, in a log, in an invite or in an error message. Each one belongs
to an address and is only sent to it: changing the address of the AI does not take the old key
along. Where the system has no such store, a key lasts until the program closes, and the screen says
so.

Until `0.6.0` they were in `secrets.toml`. The first opening of this version moves them and deletes
that file.

## What stays on the computer

| What | Windows | Linux | macOS |
| --- | --- | --- | --- |
| Settings, shortcuts, recipes, snippets, dictionaries | `%APPDATA%\texterm` | `~/.config/texterm` | `~/Library/Application Support/texterm` |
| Builds, that can be deleted | `%LOCALAPPDATA%\texterm` | `~/.cache/texterm` | `~/Library/Caches/texterm` |
| Saved versions, recovery and sessions | `%LOCALAPPDATA%\texterm` | `~/.local/share/texterm` | `~/Library/Application Support/texterm` |

On the screen, in the log of the compiler, in error messages and in what a session writes, your home
folder becomes `~`, and keys, passwords, invites and network addresses become `[REDACTED]`. **Settings >
General > Privacy** (`hide_user`) shows your user name again; the button of the log is the same switch. A
field with a path shows it whole while you edit it, and **Copy path** copies the real one. A suggested
change and a session show the **Display name** of the settings, never the one of your account: while there is
none, texterm asks for it. A commit without a name in Git stops with an explanation, instead of using the
one of the computer.

On Windows, the first builds of 0.1.0 kept the settings in `%USERPROFILE%\.config\texterm`. Nothing reads that
folder any more, and it can be deleted.

To erase everything, uninstall, remove these folders and the entries of texterm in the credential
store.

## GDPR and LGPD

The author of texterm receives nothing, so the program is neither a controller nor a processor of
your data. Who turns on the AI or a session sends data to the service or the people they chose,
under the terms of those.
