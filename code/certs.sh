#!/bin/sh
# Make an office that signs papers, and two papers signed by it:
# one for the server, one that only your laptop keeps. The servers are
# known as localhost, or as the name after ./certs.sh
set -e
at=${1:-localhost}
paper() { # file name, then the names that stand on the paper
    openssl req -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes \
        -keyout "$1-key.pem" -out "$1.csr" -subj "/CN=$1" 2>/dev/null
    printf 'subjectAltName=%s\nbasicConstraints=CA:FALSE\n' "$2" > "$1.ext"
    openssl x509 -req -in "$1.csr" -CA office.pem -CAkey office-key.pem \
        -CAcreateserial -days 90 -extfile "$1.ext" -out "$1.pem" 2>/dev/null
    rm "$1.csr" "$1.ext"
}
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes \
    -keyout office-key.pem -out office.pem -days 90 -subj "/CN=our office" \
    -addext "keyUsage=critical,keyCertSign" 2>/dev/null
paper server "DNS:$at,DNS:lunch.$at,DNS:meera.$at"
paper laptop "DNS:lunch.$at"
rm -f office.srl
chmod 600 ./*-key.pem
echo "made office.pem, server.pem and laptop.pem, each with its key"
