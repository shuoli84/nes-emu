# nes-emu

A standalone Rust library for running iNES cartridges on native and `wasm32-unknown-unknown` hosts. It includes a CPU, PPU, APU, cartridge mappers and two controllers. The caller owns input, display, audio playback and battery-save persistence.

## Using the core

```rust
use nes_emu::{NesCore, btn};

fn run_frame(rom: &[u8]) -> Result<(), nes_emu::rom::RomError> {
    let mut core = NesCore::new(rom)?;
    core.set_pressed_mask(btn::START);
    core.set_pad2_mask(0);
    core.step_frame(0);
    let (width, height, rgba) = core.framebuffer_rgba(false);
    let mono = core.audio_samples();
    // Present the RGBA pixels and queue the 44,100 Hz i16 samples here.
    core.clear_audio();
    Ok(())
}
```

Keep the core alive between frames. Pass a complete cartridge image. Use `load_save` to restore battery RAM and copy `take_dirty_save()` to persistent storage after writes. Palette indices 0–2 select the default, warm and vivid palettes. `ram_crc16()` checks the 2 KiB CPU RAM for deterministic playback comparisons.

## Development

```sh
cargo test
cargo build --release --target wasm32-unknown-unknown
```

The tests use synthetic input. No game ROMs are included. This MIT-licensed adaptation is based on [ChaoswareHQ/x-nes](https://github.com/ChaoswareHQ/x-nes/tree/99121896) with a frame-based interface and standalone RAM checksum. See [LICENSE](LICENSE) for the upstream notice.
