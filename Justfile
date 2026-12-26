import 'run-sub.just'

default: check

check: check-nix-fmt check-typos
    @just run-sub lib/core check
    @just run-sub lib/effect check
    @just run-sub firmware check
    @just run-sub effects check
    @just run-sub web-legacy check
    @just run-sub web check

build:
    @just run-sub firmware build
    @just run-sub effects dist
    @just run-sub web-legacy build
    @just run-sub web build

check-nix-fmt:
    alejandra -q -c .

check-typos:
    typos

fmt: fmt-nix

fmt-nix:
    alejandra -q .

size-report:
    #!/usr/bin/env bash
    set -euo pipefail
    just build >&2
    fmt_num() {
        echo "$1" | sed ':a;s/\B[0-9]\{3\}\>/,&/;ta'
    }
    echo "### Firmware"
    echo ""
    echo "| Flavour | \`text\` | \`data\` | \`bss\` |"
    echo "| :--- | ---: | ---: | ---: |"
    for elf in firmware/target/thumbv8m.main-none-eabihf/release/bled-*; do
        [ -f "$elf" ] || continue
        case "$elf" in
            *.uf2|*.d) continue ;;
        esac
        flavour="${elf##*bled-}"
        read -r text data bss _ < <(size "$elf" | tail -n 1)
        printf "| \`%s\` | %s | %s | %s |\n" \
            "$flavour" \
            "$(fmt_num "$text")" \
            "$(fmt_num "$data")" \
            "$(fmt_num "$bss")"
    done
    echo ""
    echo "### Effect WASM Modules"
    echo ""
    echo "| Effect | Size (bytes) | Size |"
    echo "| :--- | ---: | ---: |"
    for cargo_toml in effects/*/Cargo.toml; do
        [ -f "$cargo_toml" ] || continue
        dir=$(dirname "$cargo_toml")
        effect=$(basename "$dir")
        name=$(echo "$effect" | tr '-' '_')
        wasm="$dir/target/wasm32-unknown-unknown/release/$name.wasm"
        if [ -f "$wasm" ]; then
            bytes=$(stat -c "%s" "$wasm")
            human=$(awk -v b="$bytes" 'BEGIN { printf "%.1f KiB", b / 1024 }')
            printf "| \`%s\` | %s | %s |\n" "$effect" "$(fmt_num "$bytes")" "$human"
        fi
    done

pcbs:
    @just run-sub pcb
