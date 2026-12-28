class Squirm < Formula
  desc "Local-AI terminal in the spirit of Warp"
  homepage "https://github.com/lokmac/Warp-Squirminal"
  url "https://github.com/lokmac/Warp-Squirminal/archive/refs/tags/v0.1.0-alpha.3.tar.gz"
  # Update after tagging: curl -sL <url> | sha256sum
  sha256 "bc555de88942929f7de6906fc7cd744aae2f63a66f78d097df9debd7d90ec35d"
  license "AGPL-3.0-only"

  depends_on "cmake" => :build
  depends_on "rust" => :build

  def install
    system "cargo", "build", "--release", "--locked"
    bin.install "target/release/squirm"
    bin.install "target/release/squirm-tui"
  end

  test do
    assert_match "Warp Squirminal", shell_output("#{bin}/squirm 2>&1")
  end
end
