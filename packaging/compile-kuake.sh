#!/bin/sh
# Run from the extracted kuake_cli directory. No downloads or Git checkout required.
set -eu
export GOTOOLCHAIN=local GOWORK=off GOFLAGS= GOPROXY=off CGO_ENABLED=0
export GOOS=linux GOARCH="${1:-$(go env GOHOSTARCH)}" GOAMD64=v1
go build -mod=vendor -trimpath -buildvcs=false -ldflags='-s -w' -o kuake ./cmd
