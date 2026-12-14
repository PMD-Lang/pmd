class Pmd < Formula
  desc "128-bit binary programming language designed for AI agents"
  homepage "https://pmdlang.com"
  version "1.0.28"
  license "MIT OR Apache-2.0"

  on_macos do
    on_arm do
      url "https://github.com/PMD-Lang/pmd/releases/download/v1.0.28/pmd-1.0.28-macos-arm64.tar.gz"
      sha256 "2e984b24416abe1d037287874e2adf3e6ecd6d15dfec83415729680e6539947b"
    end
    on_intel do
      url "https://github.com/PMD-Lang/pmd/releases/download/v1.0.28/pmd-1.0.28-macos-x86_64.tar.gz"
      sha256 "8ae3662aca012695a50f65cac0d7e01cfd8927a32b9126cc915d44d56360ee11"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/PMD-Lang/pmd/releases/download/v1.0.28/pmd-1.0.28-linux-aarch64-glibc.tar.gz"
      sha256 "661c770bbde69e55b18d37e41661d903d27f8ce67e39757e0f67b9d64f550af0"
    end
    on_intel do
      url "https://github.com/PMD-Lang/pmd/releases/download/v1.0.28/pmd-1.0.28-linux-x86_64-glibc.tar.gz"
      sha256 "44dc6c2e5dc1dc8f775ccf5f34d9eb0dc03222f467d74da254633217d25d20f7"
    end
  end

  def install
    bin.install "pmd"
    doc.install "README.md", "SPEC.md", "CHANGELOG.md",
                "docs/AGENT_EXTENSIONS.md", "docs/DISTRIBUTION.md"
    pkgshare.install "examples", "skills", "agents"
  end

  test do
    assert_match "pmd 1.0.28", shell_output("#{bin}/pmd --version")
    (testpath/"hello.pds").write <<~PDS
      cap stdio
      %msg = const_str "hello"
      %p = print_str %msg
    PDS
    assert_match "hello", shell_output("#{bin}/pmd run #{testpath}/hello.pds")
  end
end
