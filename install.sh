#!/usr/bin/env sh
set -eu

version=${FZAI_VERSION:-v0.3.0}
prefix=${FZAI_PREFIX:-"$HOME/.local"}
bin_dir="$prefix/bin"
share_dir="$prefix/share/fzai"
repo=${FZAI_REPOSITORY:-longle255/fzai}

os=$(uname -s | tr '[:upper:]' '[:lower:]')
arch=$(uname -m)
case "$os/$arch" in
  darwin/x86_64) target="x86_64-apple-darwin" ;;
  darwin/arm64|darwin/aarch64) target="aarch64-apple-darwin" ;;
  linux/x86_64|linux/amd64) target="x86_64-unknown-linux-gnu" ;;
  linux/arm64|linux/aarch64) target="aarch64-unknown-linux-gnu" ;;
  *) echo "fzai: unsupported platform $os/$arch" >&2; exit 1 ;;
esac

base="https://github.com/$repo/releases/download/$version"
archive="fzai-${version#v}-${target}.tar.gz"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM

fetch() {
  if command -v curl >/dev/null 2>&1; then curl -fsSL "$1" -o "$2"; else wget -q "$1" -O "$2"; fi
}

fetch "$base/$archive" "$tmp/$archive"
fetch "$base/$archive.sha256" "$tmp/$archive.sha256"
if command -v shasum >/dev/null 2>&1; then
  (cd "$tmp" && shasum -a 256 -c "$archive.sha256")
else
  (cd "$tmp" && sha256sum -c "$archive.sha256")
fi
mkdir -p "$bin_dir"
mkdir -p "$share_dir"
tar -xzf "$tmp/$archive" -C "$tmp"
install -m 0755 "$tmp/fzai" "$bin_dir/fzai"
install -m 0644 "$tmp/shell/fzai.zsh" "$share_dir/fzai.zsh"
install -m 0644 "$tmp/shell/fzai.bash" "$share_dir/fzai.bash"

echo "Installed fzai to $bin_dir/fzai"
echo "Add a shell binding explicitly:"
echo "  zsh:  source $prefix/share/fzai/fzai.zsh"
echo "  bash: source $prefix/share/fzai/fzai.bash"
echo "Set OPENAI_API_KEY before using the OpenAI provider."
