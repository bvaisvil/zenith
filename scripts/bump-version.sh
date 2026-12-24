#!/bin/sh
#
# Set the version for a new release:
#
#   scripts/bump-version.sh 0.16.0
#
# Updates Cargo.toml, Cargo.lock, Changes.md and debian/changelog. Nothing is
# committed or tagged, and nothing is written unless every file can be updated.

set -eu
export LC_ALL=C

die() {
  echo "error: $*" >&2
  exit 1
}

[ $# -eq 1 ] || die "usage: $0 X.Y.Z"
new=$1
echo "$new" | grep -Eq '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$' ||
  die "'$new' is not a version like 0.16.0"

cd "$(dirname "$0")/.."

old=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
[ -n "$old" ] || die "no version found in Cargo.toml"
[ "$new" != "$old" ] || die "the version is already $old"
[ "$(printf '%s\n%s\n' "$old" "$new" | sort -V | tail -n 1)" = "$new" ] ||
  die "$new is older than the current version, $old"
if git rev-parse -q --verify "refs/tags/$new" >/dev/null; then
  die "tag $new already exists"
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Cargo.toml: the version in [package]
awk -v new="$new" '
  /^\[/ { in_package = ($0 == "[package]") }
  in_package && !done && /^version = / { $0 = "version = \"" new "\""; done = 1 }
  { print }
  END { exit !done }
' Cargo.toml >"$tmp/Cargo.toml" || die "could not update Cargo.toml"

# Cargo.lock: the version on the line after our own name
awk -v new="$new" '
  ours && /^version = / { $0 = "version = \"" new "\""; done = 1 }
  { ours = ($0 == "name = \"zenith\""); print }
  END { exit !done }
' Cargo.lock >"$tmp/Cargo.lock" || die "could not update Cargo.lock"

# Changes.md: move everything under [Unreleased] into a section for this version
awk '
  /^## / { unreleased = ($0 == "## [Unreleased]"); next }
  unreleased && /^- / { found = 1 }
  END { exit !found }
' Changes.md || die "Changes.md has nothing listed under [Unreleased]"
awk -v heading="## [$new] - $(date +%Y-%m-%d)" '
  { print }
  $0 == "## [Unreleased]" { print ""; print heading }
' Changes.md >"$tmp/Changes.md"

# debian/changelog: finish the UNRELEASED entry if there is one, or add an entry
maintainer=$(sed -n 's/^Maintainer: //p' debian/control)
[ -n "$maintainer" ] || die "no Maintainer found in debian/control"
top="zenith ($new-1) unstable; urgency=medium"
signature=" -- $maintainer  $(date '+%a, %d %b %Y %H:%M:%S %z')"
if head -n 1 debian/changelog | grep -q ') UNRELEASED;'; then
  awk -v top="$top" -v signature="$signature" '
    NR == 1 { $0 = top }
    !done && /^ -- / { $0 = signature; done = 1 }
    { print }
    END { exit !done }
  ' debian/changelog >"$tmp/changelog" || die "could not update debian/changelog"
else
  {
    printf '%s\n\n  * Update to new upstream release.\n\n%s\n\n' "$top" "$signature"
    cat debian/changelog
  } >"$tmp/changelog"
fi

# Write through the existing files to keep their permissions
cat "$tmp/Cargo.toml" >Cargo.toml
cat "$tmp/Cargo.lock" >Cargo.lock
cat "$tmp/Changes.md" >Changes.md
cat "$tmp/changelog" >debian/changelog

cat <<EOF
Updated $old -> $new in Cargo.toml, Cargo.lock, Changes.md and debian/changelog.

Next: review with "git diff", then commit and merge to master. After that:

  git switch master && git pull
  git tag $new && git push origin $new
EOF
