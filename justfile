# Zenko Browser Build & Maintenance Recipes (Forge primary + Cargo fallback)

set shell := ["bash", "-euo", "pipefail", "-c"]

default:
    @just --list

check *args:
    ./scripts/build.sh check {{args}}

clippy *args:
    ./scripts/build.sh clippy {{args}}

test *args:
    ./scripts/build.sh test {{args}}

build *args:
    ./scripts/build.sh build {{args}}

release *args:
    ./scripts/build.sh release {{args}}

install *args:
    ./scripts/build.sh install {{args}}

sweep:
    ./scripts/build.sh sweep

clean:
    ./scripts/build.sh clean
