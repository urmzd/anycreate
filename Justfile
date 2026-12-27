default: check

check:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace

# Pictures of every state of the window
shots:
    NATIVE_EDITOR_SHOTS="{{justfile_directory()}}/target/shots" cargo test -p native-editor --test window

# Pictures of everything in the built-in pack
packs:
    cargo run --release -p native-editor -- pack check packs/basics --pictures target/packs

# How well the window keeps up with a real film
playback film:
    NATIVE_EDITOR_FILM="$(realpath {{film}})" cargo test --release -p native-editor --test window -- --ignored playback --nocapture

run *args:
    cargo run --release -p native-editor -- {{args}}

install:
    cargo install --path crates/app --locked --force
