//! JS-friendly wrapper around the wasm module's C ABI.
//!
//! Usage:
//!   import { EconomySim } from "./economy_sim.mjs";
//!   const sim = await EconomySim.load("economy_sim.wasm");
//!   const e = sim.newEconomy(300, 30, 7);
//!   e.setParam("productivity", 1.0);
//!   const ticks = e.step(100);        // array of tick objects
//!   const now = e.state();            // last tick (or null)
//!   e.free();

export class EconomySim {
  /** @private */
  constructor(instance) {
    this.instance = instance;
    this.exports = instance.exports;
    this.decoder = new TextDecoder();
    this.encoder = new TextEncoder();
  }

  /** Instantiate the wasm module from a path (Node), URL/fetch (browser),
   * or buffer of bytes. */
  static async load(source) {
    let bytes;
    if (source instanceof ArrayBuffer || ArrayBuffer.isView(source)) {
      bytes = source;
    } else if (typeof process !== "undefined" && process.versions?.node) {
      const { createRequire } = await import("module");
      const require = createRequire(import.meta.url);
      bytes = require("fs").readFileSync(source);
    } else {
      bytes = await (await fetch(source)).arrayBuffer();
    }
    const { instance } = await WebAssembly.instantiate(bytes, {});
    return new EconomySim(instance);
  }

  newEconomy(nHouseholds, nFirms, seed) {
    const handle = this.exports.econ_new(nHouseholds, nFirms, seed);
    if (handle === 0) {
      throw new Error("econ_new failed: sizes must be >= 1");
    }
    return new EconomyHandle(this, handle);
  }

  /** @private — read the JSON result of the last ABI call */
  readResult(ptr) {
    const len = this.exports.econ_result_len();
    return this.decoder.decode(
      new Uint8Array(this.exports.memory.buffer, ptr, len),
    );
  }

  /** @private — copy a UTF-8 string into the exported scratch buffer */
  writeScratch(s) {
    const bytes = this.encoder.encode(s);
    if (bytes.length > 256) {
      throw new Error("string too long for scratch buffer (max 256 bytes)");
    }
    const ptr = this.exports.ECON_SCRATCH.value;
    new Uint8Array(this.exports.memory.buffer, ptr, bytes.length).set(bytes);
    return [ptr, bytes.length];
  }
}

export class EconomyHandle {
  /** @private */
  constructor(sim, handle) {
    this.sim = sim;
    this.handle = handle;
    this.freed = false;
  }

  /** Advance `steps` ticks; returns the produced ticks as parsed JSON. */
  step(steps) {
    this.checkAlive();
    const ptr = this.sim.exports.econ_step(this.handle, steps);
    return JSON.parse(this.sim.readResult(ptr));
  }

  /** Snapshot of the last completed tick (null before the first step). */
  state() {
    this.checkAlive();
    const ptr = this.sim.exports.econ_state(this.handle);
    return JSON.parse(this.sim.readResult(ptr));
  }

  /** Set a numeric parameter at runtime. Returns true on success. */
  setParam(name, value) {
    this.checkAlive();
    const [ptr, len] = this.sim.writeScratch(name);
    return this.sim.exports.econ_set_param(this.handle, ptr, len, value) === 0;
  }

  /** Read a numeric parameter (NaN for unknown names). */
  getParam(name) {
    this.checkAlive();
    const [ptr, len] = this.sim.writeScratch(name);
    return this.sim.exports.econ_get_param(this.handle, ptr, len);
  }

  free() {
    if (!this.freed) {
      this.sim.exports.econ_free(this.handle);
      this.freed = true;
    }
  }

  checkAlive() {
    if (this.freed) {
      throw new Error("economy already freed");
    }
  }
}
