# Pumpkin Timber

Break the bottom log of a tree with an axe and the rest of it comes down.

![Timber felling a tree](docs/demo.gif)

Tested on [Pumpkin](https://github.com/Pumpkin-MC/Pumpkin) 0.3.0, Minecraft Java 26.4, Plugin API 0.2. Server-side only, clients need nothing.

## Install

1. Stop the server.
2. Download `pumpkin-timber-v1.0.0.wasm` from [Releases](https://github.com/denys-shatin/Pumpkin-Timber/releases/latest) and put it in `plugins/`. Remove any older Timber WASM from that folder.
3. Start the server and check `/plugins`.

## In game

Use an axe in Survival. Hold Shift to break just one log. If the axe breaks or another plugin blocks a log break, the cut stops. Logs drop where they break.

For a 2x2 trunk, chop any of the four bottom logs. This works with dark oak, pale oak, giant spruce (including mega pine), and giant jungle. All three poplar colors work too.

After a full cut, unsupported leaves decay quickly and drop their usual loot. Player-placed leaves and foliage still supported by another tree stay put.

### If a tree doesn't fall

Timber looks for a trunk rooted in soil and a matching canopy. It leaves the tree alone if the trunk is too large, merges into another tree, or reaches an unloaded chunk. The check only looks at shape, so a player-built structure shaped like a tree gets cut too.

## Build from source

Rust 1.100 or newer:

    rustup target add wasm32-wasip3
    cargo build --locked --release --target wasm32-wasip3
    cargo test --locked

Copy `target/wasm32-wasip3/release/pumpkin_timber.wasm` to the server's `plugins/` folder.

## License

[MIT](LICENSE)
