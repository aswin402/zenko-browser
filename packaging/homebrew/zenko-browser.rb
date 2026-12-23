cask "zenko-browser" do
  version "0.1.23"
  sha256 :no_check

  url "https://github.com/aswin402/zenko-browser/releases/download/v#{version}/Zenko-Browser-#{version}-macos-universal.dmg"
  name "Zenko Browser"
  desc "Ultra-light AI-native desktop browser built in Rust"
  homepage "https://github.com/aswin402/zenko-browser"

  depends_on macos: ">= :sonoma"

  app "Zenko Browser.app"
  binary "#{appdir}/Zenko Browser.app/Contents/MacOS/zenko-browser"

  zap trash: [
    "~/.zenko/browser_history.json",
    "~/.zenko/browser_bookmarks.json",
    "~/.zenko/profiles",
  ]
end
