class Squirminal < Formula
  desc "Local-AI terminal in the spirit of Warp"
  homepage "https://github.com/lokmac/Warp-Squirminal"
  url "https://github.com/lokmac/Warp-Squirminal/archive/refs/tags/v0.1.0-alpha.4.tar.gz"
  # Update after tagging: curl -sL <url> | sha256sum
  sha256 "a78d073780ecdc73fe9f4123f673d82a9ad33275d7762c45f24ad3fc24a350e4"
  license "AGPL-3.0-only"

  depends_on "cmake" => :build
  depends_on "rust" => :build

  def install
    system "cargo", "build", "--release", "--locked"
    bin.install "target/release/squirminal"
    bin.install "target/release/squirminal-tui"
  end

  test do
    assert_match "Warp Squirminal", shell_output("#{bin}/squirminal 2>&1")
  end
end
