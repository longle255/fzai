class Fzai < Formula
  desc "Shell-native terminal assistant for generating reviewable commands"
  homepage "https://github.com/longle255/fzai"
  version "0.1.0"
  license "MIT"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/longle255/fzai/releases/download/v#{version}/fzai-#{version}-aarch64-apple-darwin.tar.gz"
      sha256 "81138e13cd0e04a5618bf7ea192768f9cb2eac3bb68e6b01d5259334cb58f462"
    else
      url "https://github.com/longle255/fzai/releases/download/v#{version}/fzai-#{version}-x86_64-apple-darwin.tar.gz"
      sha256 "836438335c192e33bb29c4591182d4b2a9d3d982cf66483ed3d41724c912e0a0"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/longle255/fzai/releases/download/v#{version}/fzai-#{version}-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "f6f1bdc998cb6587a450b03a6287295baa19526d9411e720924038464cf0f677"
    else
      url "https://github.com/longle255/fzai/releases/download/v#{version}/fzai-#{version}-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "9fec95ff3fac967fa1d6228de810dd08531c998f0524e13cd1c7baf81dc01021"
    end
  end

  def install
    bin.install "fzai"
    share.install "shell/fzai.zsh", "shell/fzai.bash"
  end

  def caveats
    <<~EOS
      Source one shell integration explicitly:
        zsh:  source #{share}/fzai.zsh
        bash: source #{share}/fzai.bash
    EOS
  end

  test do
    assert_match "fzai-shell-protocol=1", shell_output("#{bin}/fzai protocol")
  end
end
