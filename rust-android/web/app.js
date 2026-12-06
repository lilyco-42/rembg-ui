(() => {
  const state = {
    origDataUrl: "",
    resultDataUrl: "",
    view: "result",
    bgHex: "transparent",
    rotateDeg: 0,
    busy: false,
  };

  const $ = (id) => document.getElementById(id);
  const badge = $("runtime-badge");
  const stageMeta = $("stage-meta");
  const previewImg = $("preview-img");
  const emptyHint = $("empty-hint");
  const fileInput = $("file-input");
  const btnSample = $("btn-sample");
  const btnRun = $("btn-run");
  const btnSave = $("btn-save");
  const tabResult = $("tab-result");
  const tabOrig = $("tab-orig");
  const modeSelect = $("mode-select");
  const tolRange = $("tol-range");
  const tolVal = $("tol-val");
  const featherRange = $("feather-range");
  const featherVal = $("feather-val");
  const chkSquare = $("chk-square");
  const btnRotate = $("btn-rotate");
  const rotVal = $("rot-val");
  const statusBar = $("status-bar");

  function setStatus(msg) {
    statusBar.textContent = msg;
  }

  function renderPreview() {
    const src = state.view === "orig" ? state.origDataUrl : (state.resultDataUrl || state.origDataUrl);
    if (src) {
      previewImg.src = src;
      previewImg.hidden = false;
      emptyHint.hidden = true;
    } else {
      previewImg.hidden = true;
      emptyHint.hidden = false;
    }
    tabResult.classList.toggle("active", state.view === "result");
    tabOrig.classList.toggle("active", state.view === "orig");
    btnRun.disabled = !state.origDataUrl || state.busy;
    if (state.resultDataUrl) {
      btnSave.href = state.resultDataUrl;
      btnSave.setAttribute("aria-disabled", "false");
    } else {
      btnSave.removeAttribute("href");
      btnSave.setAttribute("aria-disabled", "true");
    }
  }

  async function loadRuntimeInfo() {
    try {
      const res = await fetch("/api/info");
      const info = await res.json();
      badge.textContent = `Rust 已连接 · ${info.platform} · ${info.arch} · no_std 核心`;
    } catch {
      badge.textContent = "本地 Rust 引擎未响应";
    }
  }

  async function runCutout() {
    if (!state.origDataUrl || state.busy) return;
    state.busy = true;
    renderPreview();
    setStatus("纯 Rust no_std 引擎抠图中…");
    try {
      const payload = {
        image_base64: state.origDataUrl,
        cutout: {
          mode: modeSelect.value,
          tolerance: Number(tolRange.value),
          feather: Number(featherRange.value),
          key_hex: "#ffffff",
        },
        product: {
          square: chkSquare.checked,
          margin_pct: 10,
          rotate_deg: state.rotateDeg,
          bg_hex: state.bgHex,
        },
      };
      const res = await fetch("/api/remove-bg", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });
      const data = await res.json();
      if (!res.ok) {
        throw new Error(data.message || `HTTP ${res.status}`);
      }
      state.resultDataUrl = data.image_base64;
      state.view = "result";
      stageMeta.textContent = `${data.stats.width}×${data.stats.height} · 主体 ${data.stats.fg_ratio_pct}% · ${data.elapsed_ms}ms`;
      setStatus(`完成：${data.engine}，耗时 ${data.elapsed_ms} ms`);
    } catch (err) {
      setStatus(`抠图失败：${err.message || err}`);
    } finally {
      state.busy = false;
      renderPreview();
    }
  }

  async function loadSampleAndRun() {
    setStatus("正在生成示例商品图…");
    try {
      const res = await fetch("/api/sample");
      const data = await res.json();
      state.origDataUrl = data.image_base64;
      state.resultDataUrl = "";
      stageMeta.textContent = `示例图 ${data.width}×${data.height}`;
      renderPreview();
      await runCutout();
    } catch (err) {
      setStatus(`示例加载失败：${err.message || err}`);
    }
  }

  fileInput.addEventListener("change", (ev) => {
    const file = ev.target.files && ev.target.files[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      state.origDataUrl = String(reader.result || "");
      state.resultDataUrl = "";
      state.view = "orig";
      stageMeta.textContent = `${file.name} (${Math.round(file.size / 1024)} KB)`;
      renderPreview();
      runCutout();
    };
    reader.readAsDataURL(file);
  });

  btnSample.addEventListener("click", loadSampleAndRun);
  btnRun.addEventListener("click", runCutout);
  tabResult.addEventListener("click", () => { state.view = "result"; renderPreview(); });
  tabOrig.addEventListener("click", () => { state.view = "orig"; renderPreview(); });

  tolRange.addEventListener("input", () => { tolVal.textContent = tolRange.value; });
  featherRange.addEventListener("input", () => { featherVal.textContent = featherRange.value; });
  tolRange.addEventListener("change", runCutout);
  featherRange.addEventListener("change", runCutout);
  modeSelect.addEventListener("change", runCutout);
  chkSquare.addEventListener("change", runCutout);

  btnRotate.addEventListener("click", () => {
    state.rotateDeg = (state.rotateDeg + 90) % 360;
    rotVal.textContent = String(state.rotateDeg);
    runCutout();
  });

  document.querySelectorAll("#bg-chips .chip").forEach((chip) => {
    chip.addEventListener("click", () => {
      document.querySelectorAll("#bg-chips .chip").forEach((c) => c.classList.remove("active"));
      chip.classList.add("active");
      state.bgHex = chip.dataset.bg || "transparent";
      runCutout();
    });
  });

  loadRuntimeInfo();
  loadSampleAndRun();
})();
