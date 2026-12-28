const status = document.querySelector("#engine-status");
const result = document.querySelector("#result");
const picker = document.querySelector("#flp-file");

let engine = null;
try {
  const wasm = await import("./pkg/flp_to_flm.js");
  await wasm.default();
  engine = wasm;
  status.textContent = `Motor Rust ${wasm.engine_version()} listo`;
} catch (error) {
  status.textContent = "Motor WASM pendiente de compilación";
  console.error("No se pudo cargar el motor WASM:", error);
}

picker.addEventListener("change", async () => {
  const file = picker.files?.[0];
  if (!file) return;
  if (!engine) {
    result.textContent = "El motor Rust/WASM todavía no está disponible. La compilación se realiza mediante GitHub Actions.";
    return;
  }

  try {
    const bytes = new Uint8Array(await file.arrayBuffer());
    const report = JSON.parse(engine.inspect_flp_header(bytes));
    result.textContent = JSON.stringify({ file: file.name, size: file.size, ...report }, null, 2);
  } catch (error) {
    result.textContent = `Error al inspeccionar el archivo: ${error.message}`;
  }
});
