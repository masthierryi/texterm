# Security policy

## Supported versions

texterm is alpha software. Security fixes go to the [latest release](https://github.com/masthierryi/texterm/releases/latest). Older releases do not receive backports.

## Reporting a vulnerability

Submit a vulnerability through [GitHub private vulnerability reporting](https://github.com/masthierryi/texterm/security/advisories/new). The same form is available under **Security > Report a vulnerability**.

If the form is unavailable, [open an issue](https://github.com/masthierryi/texterm/issues/new) stating only that a private security contact is needed. Do not include vulnerability details in a public issue.

Include the version (`texterm --version`), operating system, what an attacker controls, the impact, and a minimal reproduction. Remove personal paths, keys and session invites from the reproduction and logs.

## Disclosure process

The maintainers aim to acknowledge reports within 7 days. If no response arrives within that period, follow up in the private advisory. The maintainers will assess the report, discuss a fix and coordinate disclosure with the reporter. Please keep details private until a fix or mitigation is available. The disclosure timeline depends on the impact and the work needed for a fix.

## What counts

Code execution, file access outside the project or data sent without a request, starting from something another person controls: a document that is only opened, a picture, a session guest, a package file, a settings file.

Compiling a document runs TeX with your user, by design. A document that reads files or runs commands *through TeX* counts only when texterm said it would not, as in `texterm serve --host-compile`. The [threat model](docs/en/security.md) describes the security boundaries and the limits of compilation isolation.
