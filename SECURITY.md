# Security policy

## Supported versions

texterm is alpha software. Fixes go to the latest release only.

## Reporting a vulnerability

Use **Security > Report a vulnerability** on the GitHub repository, so the report stays private until there is a fix. If that option is not available, open an issue that says only that you have a security report, without details, and wait for a private channel.

Include the version (`texterm --version`), the system, what an attacker controls, what they get, and the smallest project or message that shows it. Please remove personal paths, keys and invites first.

## What counts

Code execution, file access outside the project or data sent without a request, starting from something another person controls: a document that is only opened, a picture, a session guest, a package file, a settings file.

Compiling a document runs TeX with your user, by design. A document that reads files or runs commands *through TeX* counts only when texterm said it would not, as in `texterm serve --host-compile`. The threat model is in [docs/seguranca.md](docs/seguranca.md) (Portuguese).
