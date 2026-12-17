#!/bin/sh
# The public key is checksummed and attested alongside this build's package.
set -eu
rpm_file=${1:?expected an RPM path}
test -f "$rpm_file"
export GNUPGHOME
GNUPGHOME=$(mktemp -d)
cleanup() {
  gpgconf --kill gpg-agent || :
  rm -r "$GNUPGHOME"
}
trap cleanup EXIT
uid="Website Feed Check $(basename "$rpm_file") <57061347+sametcn99@users.noreply.github.com>"
gpg --batch --pinentry-mode loopback --passphrase '' --quick-generate-key "$uid" rsa3072 sign 0
key=$(gpg --batch --with-colons --list-secret-keys | awk -F: '$1=="fpr" {print $10; exit}')
test -n "$key"
gpg --batch --armor --export "$key" > "$rpm_file.asc"
rpmsign --define "__gpg $(command -v gpg)" --define "_gpg_name $key" \
  --define "_gpg_digest_algo sha256" --addsign "$rpm_file"
rpm --dbpath "$GNUPGHOME/db" --initdb
rpm --dbpath "$GNUPGHOME/db" --import "$rpm_file.asc"
rpm --dbpath "$GNUPGHOME/db" -Kv "$rpm_file" > "$GNUPGHOME/verification"
cat "$GNUPGHOME/verification"
grep -Eqi 'signature.*: OK' "$GNUPGHOME/verification"
