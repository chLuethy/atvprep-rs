#!/usr/bin/env bash
# Mirror the published GitHub release v$RELEASE_VERSION to Gitea (ADR 0009).
# Usage: scripts/mirror-release.sh ASSET_DIR   (ASSET_DIR holds the five files downloaded from GitHub)
#
# Checks the downloaded files against the signed manifest at the tag before anything goes to Gitea,
# pushes the tag and its commit as Gitea `main` without force, uploads the signed files and the
# tagged installer as a draft, publishes it and compares the public download bytes.
# Re-running after success only verifies the release.
set -euo pipefail
: "${GITEA_TOKEN:?}"
: "${GITEA_URL:?}"
: "${GITEA_REPO:?}"
: "${RELEASE_TRUSTED_KEY:?}"
: "${RELEASE_VERSION:?}"
GITEA_URL=${GITEA_URL%/}
case "$GITEA_URL" in https://*) ;; *) echo "GITEA_URL must start with https://" >&2; exit 1 ;; esac
assets=$(cd "${1:?usage: mirror-release.sh ASSET_DIR}" && pwd)
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tag="v$RELEASE_VERSION"
names=(release.json release.json.sig release.pub atvprep-linux-x86_64 atvprep-linux-aarch64)
api="$GITEA_URL/api/v1/repos/$GITEA_REPO"
auth="Authorization: token $GITEA_TOKEN"

# 1. The bytes to mirror are the signed release: manifest, signature and key as committed at the
#    tag, signature valid for the trusted key, binaries matching the manifest's hashes and sizes.
for name in release.json release.json.sig release.pub; do
  git -C "$root" show "$tag:release/$name" | cmp - "$assets/$name"
done
printf 'atvprep %s\n' "$RELEASE_TRUSTED_KEY" > "$work/allowed-signers"
ssh-keygen -Y verify -f "$work/allowed-signers" -I atvprep -n atvprep-release \
  -s "$assets/release.json.sig" < "$assets/release.json"
test "$(jq -er '.version' "$assets/release.json")" = "$RELEASE_VERSION"
for platform in linux-x86_64 linux-aarch64; do
  file="$assets/atvprep-$platform"
  jq -e --arg p "$platform" --arg sha "$(sha256sum "$file" | cut -d' ' -f1)" --argjson size "$(wc -c < "$file")" \
    '[.assets[] | select(.platform == $p and .sha256 == $sha and .size == $size)] | length == 1' \
    "$assets/release.json" > /dev/null
done
echo "Assets match the signed manifest of $tag"

# 2. Only tags with a renderer supply the additional, unsigned installer download.
renderer="scripts/render-gitea-installer.sh"
if git -C "$root" cat-file -e "$tag:$renderer"; then
  git -C "$root" show "$tag:$renderer" > "$work/render.sh"
  git -C "$root" show "$tag:scripts/install.sh" | sh "$work/render.sh" "$tag" > "$work/install.sh"
  names+=(install.sh)
fi
release_file_path() {
  case "$1" in
    install.sh) printf '%s\n' "$work/install.sh" ;;
    *) printf '%s\n' "$assets/$1" ;;
  esac
}
verify_public() {
  for name in "${names[@]}"; do
    curl -fsSL --proto '=https' -o "$work/public-$name" "$GITEA_URL/$GITEA_REPO/releases/download/$tag/$name"
    cmp "$(release_file_path "$name")" "$work/public-$name"
  done
}

# 3. Check existing releases before pushing: main may be newer than a historical tag.
page=1
while :; do
  curl -fsS -H "$auth" "$api/releases?limit=50&page=$page" > "$work/releases.json"
  existing=$(jq -er --arg tag "$tag" '
    if length == 0 then "none" else
      [.[] | select(.tag_name == $tag)] |
      if length == 0 then "next" elif length != 1 then "several"
      elif .[0].draft then "draft \(.[0].id)" else "published" end
    end' "$work/releases.json")
  [ "$existing" = next ] || break
  page=$((page + 1))
done
case "$existing" in
  none | draft\ *) ;;
  published)
    verify_public
    echo "Gitea already has $tag with identical bytes; nothing to do."
    exit 0 ;;
  *) echo "Unexpected Gitea releases for $tag" >&2; exit 1 ;;
esac

# The tagged commit becomes Gitea main. No force: a diverged mirror stops the run.
remote="https://oauth2:$GITEA_TOKEN@${GITEA_URL#https://}/$GITEA_REPO.git"
git -C "$root" push "$remote" "$(git -C "$root" rev-parse "$tag^{commit}"):refs/heads/main" "refs/tags/$tag"

if [[ "$existing" == draft\ * ]]; then
  echo "Deleting leftover unpublished Gitea draft ${existing#draft }."
  curl -fsS -X DELETE -H "$auth" "$api/releases/${existing#draft }"
fi

body=$(jq -n --arg tag "$tag" '{tag_name:$tag,name:$tag,draft:true,prerelease:($tag | contains("-"))}')
id=$(curl -fsS -H "$auth" -H 'Content-Type: application/json' -d "$body" "$api/releases" | jq -er '.id')
echo "Created Gitea draft $id"
for name in "${names[@]}"; do
  curl -fsS -H "$auth" -F "attachment=@$(release_file_path "$name")" "$api/releases/$id/assets?name=$name" > /dev/null
done
curl -fsS -H "$auth" "$api/releases/$id" > "$work/release.json"
jq -e --argjson count "${#names[@]}" '(.assets | length) == $count' "$work/release.json" > /dev/null
for name in "${names[@]}"; do
  jq -e --arg name "$name" --argjson size "$(wc -c < "$(release_file_path "$name")")" \
    '[.assets[] | select(.name == $name and .size == $size)] | length == 1' "$work/release.json" > /dev/null
done
curl -fsS -X PATCH -H "$auth" -H 'Content-Type: application/json' -d '{"draft":false}' "$api/releases/$id" > /dev/null
verify_public
echo "Mirrored $tag to $GITEA_URL/$GITEA_REPO"
