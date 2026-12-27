default: check

check:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace

# The tools of the edit-montage skill
skills:
    cargo build -p anycreate
    ANYCREATE="${CARGO_TARGET_DIR:-{{justfile_directory()}}/target}/debug/anycreate" uv run --no-project --with numpy --with scipy --with opencv-python-headless --with pillow python -m unittest discover -s crates/app/skills/edit-montage/evals
    uvx ruff@0.14.5 check --no-cache --line-length 130 crates/app/skills/edit-montage

# Pictures of every state of the window
shots:
    ANYCREATE_SHOTS="{{justfile_directory()}}/target/shots" cargo test -p anycreate --test window

# Pictures of everything in the built-in pack
packs:
    cargo run --release -p anycreate -- pack check packs/basics --pictures target/packs

# How well the window keeps up with a real film
playback film:
    ANYCREATE_FILM="$(realpath {{film}})" cargo test --release -p anycreate --test window -- --ignored playback --nocapture

run *args:
    cargo run --release -p anycreate -- {{args}}

install:
    cargo install --path crates/app --locked --force
