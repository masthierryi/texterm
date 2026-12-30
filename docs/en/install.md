# Install

texterm is one program. TeX, Typst and Pandoc are not inside it: install only what your documents
need, and it finds them by itself.

| You write | You need for the PDF |
| --- | --- |
| LaTeX | TeX Live or MiKTeX |
| Typst | `typst` |
| Markdown | Pandoc **and** one of LaTeX, Typst, WeasyPrint or wkhtmltopdf |

Without any of them it is still an editor with a live preview: Fast Mode draws LaTeX and Markdown
without compiling.

## Windows

Download `texterm-…-windows-x64-setup.exe` from the
[releases](https://github.com/masthierryi/texterm/releases) and run it. It needs no administrator.
One page shows what the computer already has and offers what is missing:

| Choice | Size and time | From |
| --- | --- | --- |
| TeX Live | **More than 8 GB, maybe hours** | Its official installer, at `tug.ctan.org` |
| MiKTeX | Smaller; downloads each package on first use | `winget` |
| Typst, Pandoc | Small | `winget` |
| Dictionaries | Small | `github.com/wooorm/dictionaries` |

> [!NOTE]
> The program is not signed, so SmartScreen warns the first time: **More info > Run anyway**. To
> check the file first, compare it with `SHA256SUMS.txt`: `Get-FileHash .\texterm-*-setup.exe
> -Algorithm SHA256`

The installer does not add texterm to the shell PATH. With the default installation folder,
PowerShell can run the CLI by its full path.

```powershell
& "$env:LOCALAPPDATA\Programs\texterm\texterm.exe" --version
& "$env:LOCALAPPDATA\Programs\texterm\texterm.exe" --help
```

For a custom installation folder, substitute its path. To use `texterm` in the current
PowerShell session, add that folder to `$env:Path`.

Rather not install? Extract the `.zip` and open `texterm.exe`.

## Linux

```sh
tar xf texterm-*-linux-x64.tar.gz
cd texterm-*-linux-x64
./install.sh              # asks before each missing program, showing the command
./install.sh --uninstall  # your settings stay
```

It installs in your own folder. The package needs glibc 2.39 or later (Ubuntu 24.04, Fedora 40,
Debian 13); on an older system, build from source.

## macOS

> [!WARNING]
> The release workflow builds the package and runs the tests on a Mac of GitHub. **Nobody of the
> project has opened it on a Mac of their own yet.** A report of what works, and of what does not,
> is a real help.

Extract the `.zip` (`arm64` for Apple Silicon, `x64` for Intel) and drag `texterm.app` to
Applications. It has no paid signature, so macOS refuses the first start: go to **System Settings >
Privacy & Security** and choose **Open Anyway**.

## From source

With a recent stable Rust:

```sh
packaging/linux/libraries.sh             # only Debian and Ubuntu
cargo build --release --locked
packaging/pdfium.sh linux-x64 pdfium     # windows-x64, macos-arm64 or macos-x64
```

The last line downloads PDFium, which draws the PDF; put its library beside the program. `cargo
build --release --locked --no-default-features` leaves out direct sessions between networks: 10 MB
less, and about 230 crates fewer to compile.

## Remove

| System | How |
| --- | --- |
| Windows | **Settings > Apps**; the uninstaller asks whether your settings go too |
| Linux | `./install.sh --uninstall` |
| macOS | Drag it to the trash |

Keys and tokens are in the credential store of the system, not in files, and stay there: remove the
entries that start with `texterm` in the Credential Manager, Keychain Access or the keyring.
[Privacy](privacy.md) lists every folder.
