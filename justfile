# Zenko Browser Build & Maintenance Recipes (Forge + Cargo fallback)

set shell := ["bash", "-euo", "pipefail", "-c"]

default:
    @just --list

check *args:
    ./scripts/build.sh check {{args}}

test *args:
    ./scripts/build.sh test {{args}}

build *args:
    ./scripts/build.sh build {{args}}

release *args:
    ./scripts/build.sh release {{args}}

install *args:
    ./scripts/build.sh release -j 1
    ./target/release/zenko-browser --install-desktop {{args}}

sweep:
    ./scripts/build.sh sweep

clean:
    ./scripts/build.sh clean
