# The source of this file is packaging/homebrew/hyperbox.rb in https://github.com/MANICX100/hyperbox.
# packaging/publish-manifest.sh sets the version and the checksums for a release.
cask "hyperbox" do
  arch arm: "arm64", intel: "x86_64"

  version "@VERSION@"
  sha256 arm:   "@SHA_macos-arm64@",
         intel: "@SHA_macos-x86_64@"

  url "https://github.com/MANICX100/hyperbox/releases/download/v#{version}/Hyperbox-#{version}-macos-#{arch}.dmg"
  name "Hyperbox"
  desc "Desktop email client with S/MIME signatures"
  homepage "https://github.com/MANICX100/hyperbox"

  livecheck do
    url :url
    strategy :github_latest
  end

  # The app updates itself (Velopack).
  auto_updates true
  depends_on macos: :sequoia

  app "Hyperbox.app"

  zap trash: [
    "~/.hyperbox",
    "~/Library/Saved Application State/email.hyperbox.Hyperbox.savedState",
  ]

  caveats <<~EOS
    Hyperbox is not yet notarized by Apple. The first time you open it, macOS stops it:
    open System Settings > Privacy & Security and click "Open Anyway".
    See https://github.com/MANICX100/hyperbox/blob/main/README.md
  EOS
end
