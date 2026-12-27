# anycreate

Edit video, motion graphics, images and sound with code. A film is a short JavaScript file. A native engine draws every change at once.

![The window: a film script on the left, the picture on the right, and the timeline below](https://raw.githubusercontent.com/urmzd/anycreate/main/docs/images/window.png)

You need ffmpeg.

```sh
cargo install anycreate --locked
anycreate init     # writes film.js, a first film that needs no footage
anycreate          # opens film.js
```

```js
film({ size: [1080, 1920], fps: 30, duration: 4 });

gradient({ colors: ['#14283d', '#a34a2c', '#f2b760'], angle: 90 });
text('See it at once.', { at: 1, size: 120, reveal: 'words' });
adjustment([vignette(0.4), grain(5)]);
```

`anycreate library` lists every layer, effect and look with its options. `anycreate bootstrap` teaches the AI tools on your computer to make films.

Titles, captions, effects and whole films can be shared as packs. The [documentation](https://github.com/urmzd/anycreate#readme) explains the language, sound, clips and packs.
