cask "mabiao" do
  version "0.1.7"
  sha256 :no_check

  url "https://github.com/qqzhangyanhua/mabiao/releases/download/v0.1.7/Mabiao_#{version}_aarch64.dmg"
  name "Mabiao"
  desc "Local usage statistics for AI coding tools"
  homepage "https://github.com/qqzhangyanhua/mabiao"

  app "Mabiao.app"
end
