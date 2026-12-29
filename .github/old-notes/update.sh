set -euo pipefail
cd "$(dirname "$0")"
releases="repos/$GITHUB_REPOSITORY/releases"
latest=$(gh api "$releases/latest" -q .tag_name)
sums() { tr -d '\r' | grep -E '^[0-9a-f]{64}  Glasspit' | sort; }
# Check every checksum before changing anything.
for f in v*.md; do
  diff <(gh api "$releases/tags/${f%.md}" -q .body | sums) <(sums < "$f") || { echo "Checksums differ for ${f%.md}"; exit 1; }
done
for f in $(ls v*.md | sort -V); do
  tag=${f%.md}
  id=$(gh api "$releases/tags/$tag" -q .id)
  # Without this, GitHub would mark each edited release as the latest one.
  if [ "$tag" = "$latest" ]; then make_latest=true; else make_latest=false; fi
  gh api -X PATCH "$releases/$id" -F body=@"$f" -f make_latest="$make_latest" -q .tag_name
done
test "$(gh api "$releases/latest" -q .tag_name)" = "$latest"
