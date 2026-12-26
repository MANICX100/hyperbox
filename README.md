# Hyperbox with S/MIME

[![Release](https://img.shields.io/github/v/release/MANICX100/hyperbox)](https://github.com/MANICX100/hyperbox/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/MANICX100/hyperbox/total)](https://github.com/MANICX100/hyperbox/releases)
[![CI](https://github.com/MANICX100/hyperbox/actions/workflows/ci.yml/badge.svg)](https://github.com/MANICX100/hyperbox/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](LICENSE)
[![Platforms](https://img.shields.io/badge/desktop-Linux%20%7C%20macOS%20%7C%20Windows-36569c)](#install)
[![Rust and Qt](https://img.shields.io/badge/Rust%20%2B%20Qt-OpenSSL-306b50)](#build-from-source)

This is [MANICX100’s fork](https://github.com/MANICX100/hyperbox) of [Hyperbox](https://github.com/daedlock/hyperbox), a desktop email client for Gmail, Microsoft accounts, IMAP and JMAP. It adds S/MIME signing and verification. Installers and automatic updates use this fork’s GitHub releases.

## Sign your mail

1. In **Settings → Accounts**, select your account. Under **S/MIME**, choose a PKCS#12 file (`.p12` or `.pfx`) containing your certificate and private key. Enter the password and save.
2. For one message, open the menu next to **Send** and select **Sign with S/MIME**. To make signing the default, enable **Sign all messages with S/MIME** under **Settings → Appearance → Compose**. You can override it in the Send menu.
3. Keep the file in place. Hyperbox keeps its path, fingerprint and password in the system keyring. Select it again after replacing it. **Forget** removes the keyring entry and leaves the file on disk.

Each account uses one certificate. It must cover the account address and the From address used for a send. A failed signing attempt leaves the message in the Outbox. Scheduled messages keep their signing choice. Large Microsoft Graph messages that require splitting cannot be signed. Signing protects the MIME content and attachments. It provides no encryption and does not authenticate outer headers such as the subject.

## Read signed mail

The list shows the result for the latest message. Open a conversation to check each message separately. Hyperbox checks detached and opaque S/MIME signatures when it receives the full MIME body and caches the result.

| Badge | Meaning |
| --- | --- |
| Verified | The signature passed and the certificate was valid for email signing, trusted and matched the From mailbox at verification time. |
| Untrusted | The signature passed but the certificate or sender could not be authenticated. |
| Invalid | The signature or the signed content could not be verified. |
| No badge | No result is available. This includes unsigned mail, summaries and older cached mail until fetched again. |

Trust follows the OpenSSL trust store. Set `SSL_CERT_FILE` to a trusted PEM bundle before launch if your build lacks configured roots or you use a private CA. This is especially relevant for static builds on Windows and macOS. Hyperbox does not make online revocation checks.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/smime-dark.png">
  <img alt="S/MIME results in the message list and on a verified message" src="docs/images/smime-light.png" width="660">
</picture>

## Install

The following commands require a published release of **MANICX100/hyperbox** with the corresponding assets. [Review the installers](packaging) or [download files and SHA256SUMS](https://github.com/MANICX100/hyperbox/releases) directly. Release packages share the normal Hyperbox profile and install locations. Close Hyperbox and back up your profile before switching builds. For an isolated profile, use the source build below.

### Linux and macOS

```sh
curl -fsSL https://github.com/MANICX100/hyperbox/releases/latest/download/install.sh | sh
```

On Fedora, install the prerequisites and run the installer as your own user in one line. Systems configured for `sudo` can substitute it for `doas`.

```sh
doas dnf install -y curl fuse3 && curl -fsSL https://github.com/MANICX100/hyperbox/releases/latest/download/install.sh | sh
```

On macOS 15 or later, Homebrew users can install the release cask in a local tap.

```sh
(test -d "$(brew --repository)/Library/Taps/manicx100/homebrew-hyperbox" || brew tap-new manicx100/hyperbox) && tap="$(brew --repository manicx100/hyperbox)" && mkdir -p "$tap/Casks" && curl -fsSL https://github.com/MANICX100/hyperbox/releases/latest/download/hyperbox.rb -o "$tap/Casks/hyperbox.rb" && brew install --cask manicx100/hyperbox/hyperbox
```

### Windows

Run in PowerShell.

```powershell
irm https://github.com/MANICX100/hyperbox/releases/latest/download/install.ps1 | iex
```

Or install the portable build with Scoop.

```powershell
scoop install https://github.com/MANICX100/hyperbox/releases/latest/download/hyperbox.json
```

## Build from source

Use Rust, Qt 6 and the [project build dependencies](CONTRIBUTING.md). Linux also needs OpenSSL development headers and pkg-config. Source builds may require your own OAuth clients. The following builds a separate Smime profile on Linux with its own settings and mail under `~/.hyperbox-smime`.

```sh
git clone --depth=2 https://github.com/MANICX100/hyperbox.git
cd hyperbox
HYPERBOX_PROFILE=Smime CARGO_BUILD_RUSTC_WRAPPER="" cargo build --release --locked --bin hyperbox
./target/release/hyperbox
```

Run `python3 tools/hb.py gate` for the project checks. The [architecture decisions](docs/adr/) and [project glossary](CONTEXT.md) describe the shared codebase. Hyperbox is distributed under the [GNU GPL v3 or later](LICENSE).
