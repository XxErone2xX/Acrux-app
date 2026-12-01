#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

case "$(uname -m)" in
  x86_64) arch=x86_64; deb_arch=amd64 ;;
  aarch64) arch=aarch64; deb_arch=arm64 ;;
  *) echo "Unsupported Linux architecture: $(uname -m)" >&2; exit 1 ;;
esac

version=$(node -p 'require("./src-tauri/tauri.conf.json").version')
release_dir=src-tauri/target/release
output=out/packages/linux-$arch
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT

npm run build:linux -- --ci -- --locked
install -Dm755 "$release_dir/acrux" "$stage/Acrux/acrux"
install -m644 LICENSE "$stage/Acrux/LICENSE"
# The bundler stamps the executable with its package type. Archive the plain build first.
tar -C "$stage" -czf "$stage/Acrux-linux-$arch.tar.gz" Acrux
npm run tauri -- bundle --bundles deb,rpm --ci
cp "$release_dir/bundle/deb/Acrux_${version}_${deb_arch}.deb" "$stage/Acrux-linux-$arch.deb"
cp "$release_dir/bundle/rpm/Acrux-${version}-1.$arch.rpm" "$stage/Acrux-linux-$arch.rpm"
mkdir -p "$output"
mv "$stage"/Acrux-linux-* "$output/"
