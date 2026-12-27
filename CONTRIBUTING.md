# Contributing

You need Rust, ffmpeg and [just](https://github.com/casey/just). On Linux, also install `libasound2-dev`.

```sh
git clone https://github.com/urmzd/native-editor.git
cd native-editor
just run templates/film.js
```

1. Make a branch, for example `feat/curves`.
2. Follow the rules in [AGENTS.md](AGENTS.md). It also shows how to add an effect.
3. Run `just check`.
4. If the window changed, run `just shots`, look at the pictures, and put them in the pull request.
5. Name the pull request with a [conventional commit](https://www.conventionalcommits.org/): `feat: ...`, `fix: ...`, `docs: ...`. It becomes the commit message, and the release reads it.

By contributing, you agree that your work is under the [Apache-2.0 license](LICENSE).
