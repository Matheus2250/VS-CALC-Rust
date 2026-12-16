# VS Calc

Desktop calculators for the [VS Battles Wiki](https://vsbattles.fandom.com/wiki/VS_Battles_Wiki).
Turn a feat into energy, speed and tier, with the steps and wiki markup ready to paste.

## Download

Get the Windows installer from the [latest release](https://github.com/Matheus2250/VS-CALC-Rust/releases/latest).
The app updates itself.

Windows may show a SmartScreen warning because the installer is not signed yet.

## What it does

- **Energy:** kinetic, potential, thermal and explosions
- **Destruction:** materials, earthquakes, storms, meteors, GBE and black holes
- **Scaling:** pixel scaling, volume, mass, and measuring directly on images
- **Physics:** speed, force, inverse square and unit conversions
- **3D previews** for volumes and blast radius
- **Posts:** publish calcs, comment and get them reviewed

The calculators work offline. Posts need an account.

## Build from source

Needs [Rust](https://rustup.rs).

```bash
cargo run --release
```

Builds from source come without the posts service.

## License

[MIT](LICENSE). The Rubik font is under the [SIL Open Font License](assets/fonts/OFL.txt).
