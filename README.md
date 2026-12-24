# nanovg-deko3d-oxide

[![Sponsor](https://img.shields.io/badge/Sponsor-DevYukine-EA4AAA?logo=githubsponsors&logoColor=white)](https://github.com/sponsors/DevYukine)

nanovg-deko3d-oxide draws vector graphics and text on the Nintendo Switch, a Rust rewrite of [nanovg-deko3d](https://github.com/Adubbz/nanovg-deko3d) and not a binding to it.

It is incomplete. Filled shapes, linear and box gradients, one scissor rectangle and text with one font work. Strokes, images, transforms and blend modes are missing.

The crates are not on crates.io. Dependencies are paths, so put this repository, [libnx-oxide](https://github.com/homebrew-oxide/libnx-oxide) and [deko3d-oxide](https://github.com/homebrew-oxide/deko3d-oxide) in the same folder.

## Development

```sh
cargo test
```

The tests run on your computer and need no console.

## License

[Zlib](LICENSE), the license of nanovg-deko3d. The crate `stb-truetype` is [MIT](crates/stb-truetype/LICENSE). [NOTICE](NOTICE) names the upstream version.
