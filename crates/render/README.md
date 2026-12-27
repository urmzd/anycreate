# anycreate-render

The engine of [anycreate](https://github.com/urmzd/anycreate). It takes a film from [anycreate-core](https://crates.io/crates/anycreate-core), draws it on the GPU with `wgpu`, mixes its sound, and exports an MP4.

It needs `ffmpeg` and `ffprobe` on the computer, to read clips and to write files.

The interface can change in any release before 1.0. To make films, install the program: `cargo install anycreate --locked`.
