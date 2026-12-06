#!/usr/bin/env bash
# Local stand-in for the Gitea release API and public downloads. Never uses the network.
set -euo pipefail
api=https://mirror.invalid/api/v1/repos/chl/atvprep-rs/releases
public=https://mirror.invalid/chl/atvprep-rs/releases/download
method=GET
output=/dev/stdout
body= attachment=
while [ "$#" -gt 1 ]; do
    case "$1" in
        -H | --proto) shift 2 ;;
        -o) output=$2; shift 2 ;;
        -X) method=$2; shift 2 ;;
        -d) body=$2; [ "$method" != GET ] || method=POST; shift 2 ;;
        -F) attachment=${2#attachment=@}; method=POST; shift 2 ;;
        -fsS | -fsSL) shift ;;
        *) exit 2 ;;
    esac
done
url=$1
cd "$FAKE_GITEA"
if [ "$method" != GET ]; then printf '%s %s\n' "$method" "$url" >> writes; fi
case "$method $url" in
    "GET $api?"*)
        page=1
        case "$url" in *'&page='*) page=${url##*&page=} ;; esac
        # Serve at most one release per page, newest created first.
        shopt -s nullglob
        releases=(id-*/release.json)
        index=$((${#releases[@]} - page))
        if [ "$index" -ge 0 ]; then jq -s . "${releases[$index]}"; else echo '[]'; fi
        ;;
    "POST $api")
        tag=$(jq -er .tag_name <<< "$body")
        id=1
        while [ -L "id-$id" ]; do id=$((id + 1)); done
        mkdir -p "$tag/assets"
        ln -s "$tag" "id-$id"
        jq --argjson id "$id" '. + {id:$id}' <<< "$body" | tee "$tag/release.json"
        ;;
    "POST $api/"*'/assets?name='*)
        name=${url##*name=}
        id=${url#"$api/"}; id=${id%%/*}
        if [ "${DROP_RELEASE_FILE:-}" != "$name" ]; then cp "$attachment" "id-$id/assets/$name"; fi
        ;;
    "GET $api/"*)
        id=${url#"$api/"}
        shopt -s nullglob
        {
            for file in "id-$id/assets/"*; do
                jq -n --arg name "${file##*/}" --argjson size "$(wc -c < "$file")" '{name:$name,size:$size}'
            done
        } | jq -s --slurpfile release "id-$id/release.json" '$release[0] + {assets:.}'
        ;;
    "PATCH $api/"*)
        id=${url#"$api/"}
        jq --argjson body "$body" '. + $body' "id-$id/release.json" > "id-$id/updated.json"
        mv "id-$id/updated.json" "id-$id/release.json"
        ;;
    "DELETE $api/"*)
        id=${url#"$api/"}
        target=$(readlink "id-$id")
        rm -r "$target" "id-$id"
        ;;
    "GET $public/"*)
        path=${url#"$public/"}; tag=${path%%/*}; name=${path##*/}
        jq -e '.draft == false' "$tag/release.json" > /dev/null
        cp "$tag/assets/$name" "$output"
        if [ "${CORRUPT_DOWNLOAD:-}" = "$name" ]; then
            printf '#' | dd of="$output" bs=1 count=1 seek=1 conv=notrunc 2>/dev/null
        fi
        ;;
    *) printf 'unexpected request: %s %s\n' "$method" "$url" >&2; exit 2 ;;
esac
