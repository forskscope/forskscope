# Installation

Every release publishes four artifacts plus a source archive on the
[Releases page](https://github.com/forskscope/forskscope/releases). Pick the one
that matches your platform.

ForskScope runs entirely on your machine, has no accounts, and collects no
telemetry. It makes no network requests unless you click **Check for
updates** in the About dialog (ℹ, in Settings) — that sends one request to
GitHub to read the latest version number. Like any web request it carries
your IP address, and it identifies itself as `ForskScope/<version>`.
Nothing else is sent, and nothing runs in the background.

---

## Linux

### Prebuilt binary

```sh
# Resolves the newest release automatically -- no version to keep in step.
url=$(curl -s https://api.github.com/repos/forskscope/forskscope/releases/latest \
  | grep -o 'https://[^"]*-linux-x86_64\.tar\.gz')
curl -LO "$url"
tar -xzf forskscope-v*-linux-x86_64.tar.gz
./forskscope
```

The tarball also extracts a `forskscope-licenses/` folder beside the
binary, holding `LICENSE`, `NOTICE`, and `THIRD-PARTY-LICENSES.txt`.

You need WebKitGTK 4.1 and GTK 3 at runtime:

```sh
sudo apt-get install libwebkit2gtk-4.1-0 libgtk-3-0    # Debian / Ubuntu
sudo dnf install webkit2gtk4.1 gtk3                     # Fedora
sudo pacman -S webkit2gtk-4.1 gtk3                      # Arch
```

> **Built on Ubuntu.** The prebuilt tarball is built on Ubuntu, so it needs a
> glibc at least as new as that build runner's. Measured on an Arch-based
> machine: it starts there too. It has not been run on other distributions.

### Arch Linux

ForskScope is on the AUR: **[`forskscope`](https://aur.archlinux.org/packages/forskscope)**.

```sh
paru -S forskscope      # or: yay -S forskscope
```

It is a **source** package — it compiles on your machine and links your own
system libraries, rather than Ubuntu's.

> **You may be asked to choose a `cargo` provider, even with Rust already
> installed.**
>
> ```text
> :: There are 2 providers available for cargo:
> :: Repository extra:
>    1) rust  2) rustup
> ```
>
> **Nothing is wrong, and you do not need to change how you installed Rust.**
> This affects every Rust package on the AUR, not just ForskScope. `cargo` is a
> *virtual* dependency that both the `rust` and `rustup` packages provide, so
> `pacman` has to be told which package to use.
>
> It appears even when Rust is already installed **through `rustup.sh`**,
> because that installs into `~/.cargo/` and `pacman` keeps no record of it.
> `pacman` is not ignoring your toolchain — it cannot see it.
>
> **If you installed Rust with `rustup.sh` and want nothing extra installed,**
> tell `pacman` the dependency is already met:
>
> ```sh
> paru -S --assume-installed cargo forskscope
> ```
>
> **If you would rather just answer the prompt,** either option builds
> ForskScope correctly. `rustup` reads the same `~/.rustup` toolchains you
> already have; `rust` is a self-contained toolchain managed by `pacman`.
> Neither replaces or interferes with an existing `rustup.sh` installation.

The [`PKGBUILD`](https://github.com/forskscope/forskscope/blob/main/packaging/linux/PKGBUILD)
also ships in the repository, but it is a **template**, not something to copy
and build directly: `sha256sums=('SKIP')` is permanent there, filled in with a
real, verified hash only by the automation that publishes to the AUR on each
release, which also builds the package and runs `namcap` on it before
publishing — the AUR copy is what is actually checked, not this file. Building
this exact copy by hand with `makepkg -si` skips that verification entirely.

### Build from source

The only option on non-x86_64 hardware, or on a distribution whose glibc is
older than the prebuilt binary's Ubuntu build runner.

```sh
# Prerequisites: Rust 1.91 or newer
sudo apt-get install libwebkit2gtk-4.1-dev libgtk-3-dev pkg-config libssl-dev

git clone https://github.com/forskscope/forskscope
cd forskscope
cargo build --release -p forskscope
./target/release/forskscope
```

Our release testing covers x86_64 only. On other hardware or older
distributions, building from source is untested.

---

## Windows

### Microsoft Store

[**ForskScope on the Microsoft Store**](https://apps.microsoft.com/detail/9p63f7npc3mh)

The Store listing is **not updated with each release yet**. The zip below is
always the newest build; check the Store's version against the
[latest release](https://github.com/forskscope/forskscope/releases/latest)
before relying on it.

### Zip

Download `forskscope-vX.Y.Z-windows-x64.zip` from the
[Releases page](https://github.com/forskscope/forskscope/releases), extract, and
run `forskscope.exe`. The archive also contains the README, license, notice,
third-party license credits, and changelog.

**Tested on Windows 11.** ForskScope will *install* on Windows 10 version
1809 or later — that is the Store manifest's declared `MinVersion`, and the
zip has no floor at all — but it is **not tested there**, and Windows 10
reached end of support on 2025-10-14. Treat it as unsupported.

ForskScope renders through the **WebView2 runtime**, which Windows 11
preinstalls. If it is missing, ForskScope detects this at startup and shows a
message box offering to open the download page; choosing not to still closes
the app (exit code 3), since there is nothing to render into otherwise. Install
the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)
if that happens.

**Nothing else is needed.** ForskScope carries its own C++ runtime, so the
Visual C++ redistributable doesn't have to be installed (since `0.193.0`).

---

## macOS

Download `forskscope-vX.Y.Z-macos-aarch64.dmg` (Apple silicon), open it, and drag
ForskScope to Applications. Requires **macOS 13.0 or later** (matches
`Info.plist`'s `LSMinimumSystemVersion`, which macOS enforces at launch).
The license, notice, and third-party license credits are inside the app
bundle, at `ForskScope.app/Contents/Resources/`.

> **The build is signed ad hoc (from `0.206.0`), not with an Apple Developer
> ID, and not notarized,** so macOS still refuses to open a copy downloaded
> with a web browser. The message reads like this:
>
> *"ForskScope" Not Opened. Apple could not verify "ForskScope" is free of
> malware that may harm your Mac or compromise your privacy.*
>
> **This means Apple hasn't checked the app. It doesn't mean a problem was
> found.** macOS says this about any downloaded app with no verified
> developer identity, signed or not. To be sure your copy is the one we
> published, see [Verifying your download](#verifying-your-download).
>
> Choose **Done**, not **Move to Trash**. Then run this once in Terminal, and
> open ForskScope as usual:
>
> ```sh
> xattr -d com.apple.quarantine /Applications/ForskScope.app
> ```
>
> **Before `0.206.0`,** the bundle wasn't signed at all, and macOS showed a
> different message instead — *"ForskScope" is damaged and can't be opened.*
> — with **Cancel** in place of **Done**; the same `xattr` command fixes it.

---

## Running portably

Three ways to keep ForskScope from writing to your home folder — a shared
machine, a locked-down one where home is not writable, or a copy you carry on
a USB drive: a `forskscope-data` folder beside the program, `--data-dir`, and
`--private`. **Windows and Linux only.** On macOS, the system web view keeps its
own cache in your home folder regardless, so none of them can keep its promise
there: `--data-dir` and `--private` refuse to start rather than run with a
promise that silently does not hold, and a `forskscope-data` folder is not
looked for.

On Windows, one thing outside ForskScope's control still touches your home
folder: Microsoft's web view component (WebView2) may update a few small
files in Windows' own account-token cache, `%LOCALAPPDATA%\Microsoft\TokenBroker`.
Everything of ForskScope's own (settings, session, and the web view's data)
stays in the folder you chose. ForskScope doesn't read those cache files and
can't prevent the write.

**A `forskscope-data` folder beside the program.** Create an empty folder
named `forskscope-data` next to `forskscope`/`forskscope.exe` — the
downloaded Linux and Windows binaries only; the program folder is not
writable (and so this marker folder cannot exist there) on an AUR or
Microsoft Store install. The next launch finds it and keeps everything
inside it.

**`--data-dir <path>`**, on Windows and Linux:

```sh
forskscope --data-dir /path/to/folder
```

Keeps everything inside `<path>` instead, created if it does not already
exist. Combines with a normal comparison: `forskscope --data-dir
/path/to/folder left.txt right.txt`.

**What either one keeps inside the folder:** `settings.json`, `session.json`,
batch-copy restore manifests, and the web view's own storage — nothing of
ForskScope's own goes to the usual platform locations. If the folder (or the
drive it is on) is not writable, ForskScope still starts with whatever
settings it can read, and does not fall back to writing your home folder
instead.

On Windows, the system web view can't run without somewhere to write, so in
that case it uses a temporary folder, which ForskScope removes when it quits.

**Moving existing settings in:** copy your current `settings.json` into the
new folder — see [Where your settings and session are
stored](settings.md#where-your-settings-and-session-are-stored) for its
current location. This is the only step; ForskScope does not import or sync
it for you, on purpose, so a portable copy never silently carries a surprise
copy of someone else's settings.

**`--private`**, on Windows and Linux, starts from default settings and
keeps nothing:

```sh
forskscope --private
```

No settings file and no session file are read or written — a run under
`--private` starts the same way whether or not a settings file already
exists anywhere. Changes made in Settings apply for that run only. The web
view still needs somewhere to write while it runs; that is a temporary
folder removed when ForskScope exits. On Windows, while it runs, a second,
small ForskScope process waits to remove that folder after it quits. The
files you compare and save are still your own files, read and written
exactly as normal — `--private` is about ForskScope's own records, not
about your documents.

`--private` and `--data-dir` cannot be combined — see [CLI
reference](../intermediate/cli.md) for the exact error and exit code.

---

## Verifying your download

Every release publishes a fourth file, **`SHA256SUMS`**, listing a SHA-256
digest for each of the three platform assets, in the standard `sha256sum`
format:

```sh
# Linux — download forskscope-v*-linux-x86_64.tar.gz and SHA256SUMS first
sha256sum -c SHA256SUMS --ignore-missing

# macOS — download the .dmg and SHA256SUMS first
grep macos-aarch64 SHA256SUMS | shasum -a 256 -c
```

```powershell
# Windows
Get-FileHash forskscope-vX.Y.Z-windows-x64.zip -Algorithm SHA256
# then compare against the matching line in SHA256SUMS by hand
```

Both commands check only the file you downloaded. Without `--ignore-missing`
(Linux) or the `grep` (macOS), they would also try the two platform assets you
did not download and report them as `FAILED`, even though your file is fine.

**This protects against a corrupted or incomplete download, not against
the build host being compromised** — `SHA256SUMS` is computed on the same CI
runner that builds the assets, by the same workflow. It confirms the file
you have matches what that build produced, not who produced it. Nothing
in this release signs a build independently of GitHub's own hosting.
Signing is a separate, open question (F46) and is not part of this
release.

Each file on a release's page also shows its own SHA-256 digest, which
GitHub computes independently when the file is uploaded — a second,
independent source for the same number, if you want to cross-check
`SHA256SUMS` itself rather than trust the file that names it.

---

## Next steps

- [Quick start](./quick-start.md) — your first comparison
- [CLI usage](../intermediate/cli.md) — arguments and exit codes
- [Git integration](../intermediate/git-integration.md) — difftool and mergetool setup
- [Troubleshooting](./troubleshooting.md) — if something does not start
