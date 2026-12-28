# FLP to FLM

Herramientas web para inspeccionar y convertir proyectos de FL Studio, con un motor Rust compilado a WebAssembly.

## Estructura

- `HTML/`: conserva la versión V4 original como referencia funcional.
- `src/flp/`: lectura de proyectos FL Studio Desktop.
- `src/flm/`: lectura y escritura de proyectos FL Studio Mobile.
- `src/dwp/`: instrumentos DirectWave.
- `src/wav/`: inspección y procesamiento WAV/PCM.
- `src/downgrader/`: transformaciones conservadoras de versión FLP.
- `web/`: interfaz web publicada en GitHub Pages.

## Estado

La migración comienza con la inspección segura de la cabecera FLP. Los conversores FLM, DWP y downgrade se implementarán por etapas y se validarán con archivos reales antes de sustituir las funciones de V4.

## Desarrollo

Requiere Rust y wasm-pack:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-pack
wasm-pack build --target web --out-dir web/pkg --out-name flp_to_flm
```

Para publicar, habilita GitHub Pages con **GitHub Actions** como source. El workflow `.github/workflows/pages.yml` compila WASM y despliega `web/`.
