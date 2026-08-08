#!/usr/bin/env sh
set -eu

target=${1:?usage: package.sh TARGET VERSION [OUTPUT_DIR]}
version=${2:?usage: package.sh TARGET VERSION [OUTPUT_DIR]}
output_dir=${3:-dist}
binary="target/$target/release/fzai"
archive="fzai-${version#v}-${target}.tar.gz"
staging=$(mktemp -d)
trap 'rm -rf "$staging"' EXIT INT TERM

test -x "$binary" || {
  echo "fzai: missing release binary $binary" >&2
  exit 1
}

mkdir -p "$staging/shell" "$output_dir"
install -m 0755 "$binary" "$staging/fzai"
install -m 0644 shell/fzai.zsh shell/fzai.bash "$staging/shell/"
install -m 0644 README.md LICENSE "$staging/"
tar -C "$staging" -czf "$output_dir/$archive" .

if command -v shasum >/dev/null 2>&1; then
  (cd "$output_dir" && shasum -a 256 "$archive" > "$archive.sha256")
else
  (cd "$output_dir" && sha256sum "$archive" > "$archive.sha256")
fi

echo "$output_dir/$archive"
