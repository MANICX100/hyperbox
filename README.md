# Hyperbox with S/MIME and contacts

[![Release](https://img.shields.io/github/v/release/MANICX100/hyperbox)](https://github.com/MANICX100/hyperbox/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/MANICX100/hyperbox/total)](https://github.com/MANICX100/hyperbox/releases)
[![CI](https://github.com/MANICX100/hyperbox/actions/workflows/ci.yml/badge.svg)](https://github.com/MANICX100/hyperbox/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](LICENSE)
[![Platforms](https://img.shields.io/badge/desktop-Linux%20%7C%20macOS%20%7C%20Windows-36569c)](#install)
[![Rust and Qt](https://img.shields.io/badge/Rust%20%2B%20Qt-OpenSSL-306b50)](#build-from-source)

This is [MANICX100’s fork](https://github.com/MANICX100/hyperbox) of [Hyperbox](https://github.com/daedlock/hyperbox), a desktop email client for Gmail, Microsoft accounts, IMAP and JMAP. It adds S/MIME signing and verification, offline address books, optional contact sync, one-click mailbox actions and an emoji panel. Installers and automatic updates use this fork’s GitHub releases.

Install on Linux or macOS in one line ([Windows and other options](#install)):

```sh
curl -fsSL https://github.com/MANICX100/hyperbox/releases/latest/download/install.sh | sh
```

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

## Tidy a mailbox

- **Mark all as read** is on the sidebar row of an inbox, the Archive, Spam or a folder with unread mail. One click marks all of that mailbox’s synced mail as read. Its toast has **Undo**.
- **Empty Trash** is on the Trash row. It asks first, then deletes the mail for good on the server and on your computer. It needs a connection. If the provider refuses, the mail stays in the Trash.

Both are also in the command palette for the mailbox on screen.

## Emoji

Press **Super+.** in a text field, or select the emoji button when you write a message. Hyperbox opens the emoji window of your system and uses its own panel where there is none.

| System | What opens |
| --- | --- |
| KDE Plasma, or a desktop with IBus running | The desktop’s emoji window. It copies the emoji, so paste it into your message. |
| Other Linux desktops | The Hyperbox panel, with search, groups and your recent emoji. |
| Windows | The Windows emoji panel. |
| macOS | The Character Viewer. The key is **Control+.** |

## Contacts

Open **Settings → Import and export → Contacts** in your normal profile. Choose **Import VCF** to use a UTF-8 vCard file (up to 64 MiB) immediately. No sign-in is needed for local contacts. Select **View contacts** to search, edit or add people. Their addresses are available in the composer.

Type **me** in To, Cc or Bcc to suggest your current From address first. Your own addresses and aliases can also match by name or email prefix. Set **Your name** in your account’s sending settings if it is missing.

To sync an import later, stay in that book and choose **Contact sync → Set up**. Each book links to one account. Use **New book** to keep work and personal contacts separate.

| Service | How to connect |
| --- | --- |
| Google | Enable the [People API](https://developers.google.com/people/v1/contacts) in your Google Cloud project. Choose the OAuth desktop client JSON or use the configured desktop client. Sign in through your browser and allow contacts access. A Gmail app password cannot authorize this API. |
| Microsoft | Enter your Entra desktop application ID or use the configured client. Enable the loopback redirect for desktop apps and delegated [Contacts.ReadWrite](https://learn.microsoft.com/graph/api/contact-update?view=graph-rest-1.0). This syncs the default Outlook contacts folder. |
| Apple iCloud | Use the email for your Apple Account and an [app-specific password](https://support.apple.com/en-us/102654). |
| Fastmail | Use your username and an app password with contacts access. |
| Yahoo | Try your Yahoo email and an app password. CardDAV availability varies by account. Use VCF if the service refuses access. |
| Other CardDAV | Enter an HTTPS server or address book URL and credentials. If discovery finds several books, enter the full collection URL. |
| Proton Mail | [Export contacts as VCF](https://proton.me/support/proton-contacts) in Proton, then import here. To copy edits back, export to a new VCF and import in Proton. Review duplicates there. [Proton Mail Bridge](https://proton.me/support/why-you-need-bridge) handles IMAP and SMTP. Contacts use manual file transfer. |

**Download** reads server changes and merges them locally. Check the counts and any conflicts. **Sync now → Confirm sync** also uploads additions, edits and queued deletions in the selected book. Enabling automatic sync includes future imports and runs every 30 minutes while the app is open. **Disconnect** stops sync and removes local credentials. Revoke provider access separately if required.

Hyperbox uses saved server IDs, vCard UIDs, email addresses and normalized phone numbers to match contacts. It skips ambiguous imports and flags conflicting edits for review. A contact missing online stays offline. A failed upload with an uncertain outcome is held until you check the server. Mail history and system contact suggestions are outside these books.

Sync covers display names, emails, phones and notes. Outlook and CardDAV also exchange categories. Google labels stay local. Embedded vCard photos become thumbnails. VCF export includes these supported fields and thumbnails. Keep your original file for full-resolution photos and other fields. Contact data and exports are ordinary local files. Store backups securely. Each book needs a separate VCF export as the Hyperbox settings backup excludes contacts.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/contacts-dark.png">
  <img alt="Offline contacts, Proton Mail vCard transfer and the address book" src="docs/images/contacts-light.png" width="660">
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
