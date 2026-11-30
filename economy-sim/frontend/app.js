// Thin browser glue: hosts economy_sim.wasm (the Rust simulator) and
// renders the results. All simulation logic runs in the wasm module.

const PARAMS = [
  { name: "productivity", min: 0.4, max: 3.0, step: 0.1 },
  { name: "propensity_to_consume", min: 0.3, max: 1.0, step: 0.05 },
  { name: "wage_flex", min: 0.0, max: 0.1, step: 0.005 },
  { name: "price_flex", min: 0.0, max: 0.2, step: 0.01 },
  { name: "markup_ceiling", min: 1.05, max: 3.0, step: 0.05 },
];

let econ = null;        // wasm handle
let history = [];        // ticks
let playing = false;

// ---------------------------------------------------------------- wasm ABI

function readJson(wasm, ptr) {
  const len = wasm.econ_result_len();
  const bytes = new Uint8Array(wasm.memory.buffer, ptr, len);
  return JSON.parse(new TextDecoder().decode(bytes));
}

function writeScratch(wasm, s) {
  const bytes = new TextEncoder().encode(s);
  const ptr = wasm.ECON_SCRATCH.value;
  new Uint8Array(wasm.memory.buffer, ptr, bytes.length).set(bytes);
  return [ptr, bytes.length];
}

async function init() {
  const { instance } = await WebAssembly.instantiateStreaming(
    fetch("economy_sim.wasm"),
  );
  return instance.exports;
}

// ---------------------------------------------------------------- simulation

function newEconomy(wasm) {
  const households = clampInt("households", 1, 100000) || 300;
  const firms = clampInt("firms", 1, 10000) || 30;
  econ = wasm.econ_new(households, firms, 7);
  history = [];
  renderState();
}

function clampInt(id, lo, hi) {
  const v = parseInt(document.getElementById(id).value, 10);
  if (Number.isNaN(v)) return 0;
  return Math.min(hi, Math.max(lo, v));
}

function step(wasm, n) {
  if (econ === null) return;
  const ptr = wasm.econ_step(econ, n);
  const ticks = readJson(wasm, ptr);
  history.push(...ticks);
  renderState();
}

// ---------------------------------------------------------------- rendering

const fmt = (x) => (typeof x === "number" ? x.toFixed(3) : "–");

function renderState() {
  if (econ === null) return;
  const ptr = wasm.econ_state(econ);
  const t = readJson(wasm, ptr);
  if (!t) return;
  document.getElementById("tick").textContent = t.tick;
  document.getElementById("gdp").textContent = t.gdp.toFixed(1);
  document.getElementById("unemployment").textContent = fmt(t.unemployment);
  document.getElementById("price").textContent = fmt(t.priceLevel);
  document.getElementById("wage").textContent = fmt(t.wageLevel);
  document.getElementById("labor").textContent = fmt(t.laborShare);
  document.getElementById("gini").textContent = fmt(t.gini);
  document.getElementById("firms-alive").textContent = t.firmsAlive;
  drawChart();
}

function drawChart() {
  const canvas = document.getElementById("chart");
  const ctx = canvas.getContext("2d");
  const w = canvas.width, h = canvas.height;
  ctx.clearRect(0, 0, w, h);
  if (history.length < 2) return;

  const n = history.length;
  const gdp = history.map((t) => t.gdp);
  const unemp = history.map((t) => t.unemployment);
  const maxGdp = Math.max(...gdp, 1);
  const series = [
    { data: gdp, color: "#4cc2ff", max: maxGdp },
    { data: unemp, color: "#ff6b6b", max: 1 },
  ];
  for (const s of series) {
    ctx.strokeStyle = s.color;
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    history.forEach((t, i) => {
      const x = (i / (n - 1)) * w;
      const y = h - (t && s.data[i] / s.max) * (h - 10) - 5;
      i === 0 ? ctx.moveTo(x, y) : ctx.lineTo(x, y);
    });
    ctx.stroke();
  }
  // legend
  ctx.fillStyle = "#4cc2ff";
  ctx.fillText("GDP", 8, 14);
  ctx.fillStyle = "#ff6b6b";
  ctx.fillText("unemployment", 52, 14);
  ctx.fillStyle = "#7d8ba0";
  ctx.fillText(`${n} ticks`, w - 70, 14);
}

// ---------------------------------------------------------------- controls

function bindControls(wasm) {
  const paramsEl = document.getElementById("params");
  for (const p of PARAMS) {
    p.default = wasm.econ_get_param(econ, ...writeScratch(wasm, p.name));
    const div = document.createElement("div");
    div.className = "param";
    div.innerHTML = `
      <div class="label"><span>${p.name}</span><span class="value"></span></div>
      <input type="range" min="${p.min}" max="${p.max}" step="${p.step}" value="${p.default}">`;
    const valueEl = div.querySelector(".value");
    const input = div.querySelector("input");
    valueEl.textContent = p.default.toFixed(2);
    input.addEventListener("input", () => {
      const v = parseFloat(input.value);
      valueEl.textContent = v.toFixed(2);
      wasm.econ_set_param(econ, ...writeScratch(wasm, p.name), v);
    });
    paramsEl.appendChild(div);
  }

  const click = (id, fn) =>
    document.getElementById(id).addEventListener("click", fn);
  click("step-1", () => step(wasm, 1));
  click("step-10", () => step(wasm, 10));
  click("step-100", () => step(wasm, 100));
  click("reset", () => { playing = false; syncPlay(); newEconomy(wasm); });
  click("play", () => { playing = !playing; syncPlay(); });

  function syncPlay() {
    document.getElementById("play").textContent = playing ? "Pause" : "Play";
  }
  setInterval(() => { if (playing) step(wasm, 1); }, 50);
}

// ---------------------------------------------------------------- api status

async function pingApi() {
  const el = document.getElementById("api-status");
  try {
    const r = await fetch("http://localhost:8008/health");
    el.textContent = r.ok ? "api: up on :8008" : `api: status ${r.status}`;
  } catch {
    el.textContent = "api: unreachable on :8008";
  }
}

// ---------------------------------------------------------------- boot

let wasm;
init()
  .then((exports) => {
    wasm = exports;
    newEconomy(wasm);
    bindControls(wasm);
    pingApi();
    setInterval(pingApi, 5000);
  })
  .catch((e) => {
    document.getElementById("api-status").textContent =
      "failed to load economy_sim.wasm — run ./run.sh";
    console.error(e);
  });
