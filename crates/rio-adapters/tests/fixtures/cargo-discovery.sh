#!/bin/sh

bin=${0%/*}
tool=${0##*/}
case "${bin##*/}:$tool" in
    failed-version:cargo) exit 2 ;;
    missing-toolchain:rustup) exit 1 ;;
esac

case "$tool" in
    cargo)
        [ "$*" = --version ] && [ "$RUSTUP_AUTO_INSTALL" = 0 ] && [ "$RUSTUP_TOOLCHAIN" = installed ] || exit 90
        echo cargo-path
        ;;
    selected-cargo)
        [ "$*" = --version ] && [ "$RUSTUP_TOOLCHAIN" = installed ] || exit 91
        echo cargo-selected
        ;;
    rustup)
        [ "$*" = 'which cargo --toolchain installed' ] && [ "$RUSTUP_AUTO_INSTALL" = 0 ] || exit 92
        printf '%s/selected-cargo\n' "$bin"
        ;;
    *) exit 93 ;;
esac
