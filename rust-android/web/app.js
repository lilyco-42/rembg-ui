(() => {
  const state = {
    origDataUrl: "",
    resultDataUrl: "",
    view: "result",
    bgHex: "transparent",
    rotateDeg: 0,
    busy: false,
    models: [],
    modelId: "builtin",
    pollTimer: null,
    taskStartMs: 0,
    deviceModel: "",
    lastElapsedMs: 0,
    lastResolution: "",
    lastFgRatio: null,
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
  const btnPublishCard = $("btn-publish-card");
  const tabResult = $("tab-result");
  const tabOrig = $("tab-orig");
  const modelSelect = $("model-select");
  const btnDownload = $("btn-download");
  const btnDeleteModel = $("btn-delete-model");
  const btnCopyQuark = $("btn-copy-quark");
  const btnTheme = $("btn-theme");
  const dropZone = $("drop-zone");
  const onnxInput = $("onnx-input");
  const modelHint = $("model-hint");
  const modelTier = $("model-tier");
  const modelStatePill = $("model-state-pill");
  const progressBox = $("progress-box");
  const progressLabel = $("progress-label");
  const progressPct = $("progress-pct");
  const progressFill = $("progress-fill");
  const progressDetail = $("progress-detail");
  const classicControls = $("classic-controls");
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

  function currentModel() {
    return state.models.find((m) => m.id === state.modelId) || null;
  }

  function startProgressPoll(fallbackLabel) {
    stopProgressPoll();
    state.taskStartMs = Date.now();
    progressBox.hidden = false;
    progressLabel.textContent = fallbackLabel;
    progressPct.textContent = "5%";
    progressFill.style.width = "5%";
    progressDetail.textContent = "正在启动任务…";

    state.pollTimer = setInterval(async () => {
      try {
        const res = await fetch("/api/progress");
        const p = await res.json();
        const elapsed = ((Date.now() - state.taskStartMs) / 1000).toFixed(1);
        if (p && p.phase && p.phase !== "idle") {
          progressLabel.textContent = p.label || fallbackLabel;
          progressPct.textContent = `${p.percent}%`;
          progressFill.style.width = `${Math.max(4, p.percent)}%`;
          progressDetail.textContent = `${p.detail} · 已耗时 ${elapsed}s`;
        } else {
          progressDetail.textContent = `处理中… 已耗时 ${elapsed}s`;
        }
      } catch {
        // 忽略瞬时轮询错误
      }
    }, 300);
  }

  function stopProgressPoll() {
    if (state.pollTimer) {
      clearInterval(state.pollTimer);
      state.pollTimer = null;
    }
    progressBox.hidden = true;
  }

  function renderModelControls() {
    const m = currentModel();
    const isBuiltin = !m;
    classicControls.hidden = !isBuiltin;
    btnDownload.hidden = isBuiltin || m.downloaded;
    btnDeleteModel.hidden = isBuiltin || !m.downloaded;
    btnDownload.disabled = state.busy;
    btnDeleteModel.disabled = state.busy;
    if (isBuiltin) {
      modelTier.textContent = "极速 (~5ms) · 零依赖 no_std";
      modelStatePill.textContent = "内置就绪";
      modelStatePill.className = "pill pill-ok";
      modelHint.textContent = "擅长纯色/棚拍背景、证件底色与白纸签名；复杂实景请切换下方 AI 模型";
    } else if (m.downloaded) {
      const mb = (m.size_bytes / (1024 * 1024)).toFixed(1);
      modelTier.textContent = m.speed_tier || "ONNX Runtime";
      modelStatePill.textContent = m.loaded ? `已驻留内存 (${mb} MB)` : `已下载 (${mb} MB)`;
      modelStatePill.className = "pill pill-ok";
      modelHint.textContent = `擅长：${m.specialty || "通用 AI 抠图"}`;
    } else {
      modelTier.textContent = m.speed_tier || "ONNX Runtime";
      modelStatePill.textContent = `未下载 · ${m.size_label}`;
      modelStatePill.className = "pill pill-warn";
      modelHint.textContent = `擅长：${m.specialty || "通用 AI 抠图"}（下载后永久离线运行）`;
    }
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
    const m = currentModel();
    btnRun.disabled = !state.origDataUrl || state.busy || (m && !m.downloaded);
    if (state.resultDataUrl) {
      btnSave.href = state.resultDataUrl;
      btnSave.setAttribute("aria-disabled", "false");
      if (btnPublishCard) btnPublishCard.disabled = state.busy;
    } else {
      btnSave.removeAttribute("href");
      btnSave.setAttribute("aria-disabled", "true");
      if (btnPublishCard) btnPublishCard.disabled = true;
    }
    renderModelControls();
  }

  function detectDeviceModel(info) {
    const ua = navigator.userAgent || "";
    const androidMatch = ua.match(/Android\s+[^;)]*;\s*([^;)]+?)(?:\s+Build\/|[;)])/i);
    const hw = androidMatch ? androidMatch[1].trim() : "";
    const plat = (info && info.platform) || "desktop";
    const arch = (info && info.arch) || "";
    if (hw && hw.toLowerCase() !== "k") {
      return `${hw} (${plat}${arch ? ` · ${arch}` : ""})`.slice(0, 80);
    }
    return (arch ? `${plat} · ${arch}` : plat).slice(0, 80);
  }

  async function loadRuntimeInfo() {
    try {
      const res = await fetch("/api/info");
      const info = await res.json();
      state.deviceModel = detectDeviceModel(info);
      badge.textContent = `Rust 已连接 · ${info.platform} · ${info.arch} · ONNX + no_std`;
    } catch {
      badge.textContent = "本地 Rust 引擎未响应";
    }
  }

  async function loadModels() {
    try {
      const res = await fetch("/api/models");
      const list = await res.json();
      state.models = Array.isArray(list) ? list : [];
      const prev = state.modelId;
      modelSelect.innerHTML = `<option value="builtin">⚡ 内置极速算法（no_std 零依赖 · 5ms）</option>`;
      const groups = new Map();
      for (const m of state.models) {
        const g = m.group || "其他模型";
        if (!groups.has(g)) groups.set(g, []);
        groups.get(g).push(m);
      }
      for (const [gName, items] of groups.entries()) {
        const og = document.createElement("optgroup");
        og.label = `${gName} (${items.length})`;
        for (const m of items) {
          const tag = m.downloaded ? "✓ 已就绪" : `未下载 · ${m.size_label}`;
          const opt = document.createElement("option");
          opt.value = m.id;
          opt.textContent = `${m.label} [${tag}]`;
          og.appendChild(opt);
        }
        modelSelect.appendChild(og);
      }
      if (state.models.some((m) => m.id === prev)) {
        state.modelId = prev;
      } else {
        const ready =
          state.models.find((m) => m.id === "silueta" && m.downloaded) ||
          state.models.find((m) => m.downloaded);
        state.modelId = ready ? ready.id : "builtin";
      }
      modelSelect.value = state.modelId;
      renderPreview();
    } catch (err) {
      setStatus(`读取 ONNX 模型列表失败：${err.message || err}`);
    }
  }

  async function downloadCurrentModel() {
    const m = currentModel();
    if (!m || state.busy) return;
    state.busy = true;
    renderPreview();
    startProgressPoll(`正在下载 ${m.id}.onnx (${m.size_label})`);
    setStatus(`正在下载 ${m.id}.onnx (${m.size_label})…`);
    try {
      const res = await fetch("/api/models/download", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ model_id: m.id }),
      });
      const data = await res.json();
      if (!res.ok) {
        throw new Error(data.message || `HTTP ${res.status}`);
      }
      stopProgressPoll();
      await loadModels();
      setStatus(`模型 ${m.id} 下载完成，正在使用 ONNX 引擎抠图…`);
      state.busy = false;
      await runCutout();
    } catch (err) {
      stopProgressPoll();
      setStatus(`模型下载失败：${err.message || err}`);
      state.busy = false;
      renderPreview();
    }
  }

  async function deleteCurrentModel() {
    const m = currentModel();
    if (!m || state.busy) return;
    state.busy = true;
    renderPreview();
    try {
      const res = await fetch("/api/models/delete", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ model_id: m.id }),
      });
      if (!res.ok) {
        const data = await res.json();
        throw new Error(data.message || `HTTP ${res.status}`);
      }
      await loadModels();
      setStatus(`已清理本地模型 ${m.id}.onnx`);
    } catch (err) {
      setStatus(`清理失败：${err.message || err}`);
    } finally {
      state.busy = false;
      renderPreview();
    }
  }

  async function runCutout() {
    if (!state.origDataUrl || state.busy) return;
    const m = currentModel();
    if (m && !m.downloaded) {
      setStatus(`请先点击「下载模型」获取 ${m.id}.onnx`);
      return;
    }
    state.busy = true;
    renderPreview();
    startProgressPoll(m ? `AI 推理中 (${m.id})` : "纯 Rust no_std 抠图中");
    setStatus(m ? `ONNX (${m.id}) 推理中…` : "纯 Rust no_std 引擎抠图中…");
    try {
      const payload = {
        image_base64: state.origDataUrl,
        model_id: state.modelId === "builtin" ? null : state.modelId,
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
      state.lastElapsedMs = Math.max(0, Math.min(600000, Math.round(Number(data.elapsed_ms) || 0)));
      state.lastResolution = `${data.stats.width}×${data.stats.height}`;
      state.lastFgRatio = Math.max(0, Math.min(100, Math.round(Number(data.stats.fg_ratio_pct) || 0)));
      stageMeta.textContent = `${data.stats.width}×${data.stats.height} · 主体 ${data.stats.fg_ratio_pct}% · ${data.elapsed_ms}ms`;
      setStatus(`完成：${data.engine}，耗时 ${data.elapsed_ms} ms`);
      await loadModels();
    } catch (err) {
      setStatus(`抠图失败：${err.message || err}`);
    } finally {
      stopProgressPoll();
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

  function downscaleImageIfNeeded(dataUrl, maxSide) {
    return new Promise((resolve) => {
      const img = new Image();
      img.onload = () => {
        const w = img.naturalWidth || img.width;
        const h = img.naturalHeight || img.height;
        if (!w || !h || Math.max(w, h) <= maxSide) {
          resolve({ dataUrl, w, h });
          return;
        }
        const scale = maxSide / Math.max(w, h);
        const nw = Math.max(1, Math.round(w * scale));
        const nh = Math.max(1, Math.round(h * scale));
        const canvas = document.createElement("canvas");
        canvas.width = nw;
        canvas.height = nh;
        const ctx = canvas.getContext("2d");
        if (!ctx) {
          resolve({ dataUrl, w, h });
          return;
        }
        ctx.drawImage(img, 0, 0, nw, nh);
        resolve({ dataUrl: canvas.toDataURL("image/jpeg", 0.92), w: nw, h: nh });
      };
      img.onerror = () => resolve({ dataUrl, w: 0, h: 0 });
      img.src = dataUrl;
    });
  }

  function handlePickedImage(file) {
    if (!file) return;
    const reader = new FileReader();
    reader.onload = async () => {
      const rawUrl = String(reader.result || "");
      const { dataUrl, w, h } = await downscaleImageIfNeeded(rawUrl, 1600);
      state.origDataUrl = dataUrl;
      state.resultDataUrl = "";
      state.view = "orig";
      const dim = w && h ? `${w}×${h}` : `${Math.round(file.size / 1024)} KB`;
      stageMeta.textContent = `${file.name} (${dim})`;
      renderPreview();
      runCutout();
    };
    reader.readAsDataURL(file);
  }

  fileInput.addEventListener("change", (ev) => {
    handlePickedImage(ev.target.files && ev.target.files[0]);
  });

  if (btnTheme) {
    btnTheme.addEventListener("click", () => {
      document.documentElement.classList.toggle("dark");
    });
  }

  if (dropZone) {
    dropZone.addEventListener("dragover", (e) => {
      e.preventDefault();
      dropZone.classList.add("drag-over");
    });
    dropZone.addEventListener("dragleave", () => dropZone.classList.remove("drag-over"));
    dropZone.addEventListener("drop", (e) => {
      e.preventDefault();
      dropZone.classList.remove("drag-over");
      const file = e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files[0];
      if (file && file.type.startsWith("image/")) {
        handlePickedImage(file);
      }
    });
  }

  modelSelect.addEventListener("change", () => {
    state.modelId = modelSelect.value;
    renderPreview();
    const m = currentModel();
    if (!m || m.downloaded) {
      runCutout();
    }
  });
  function readBlobAsDataUrl(blob) {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result || ""));
      reader.onerror = () => reject(new Error("读取本地文件分块失败"));
      reader.readAsDataURL(blob);
    });
  }

  btnDownload.addEventListener("click", downloadCurrentModel);
  btnDeleteModel.addEventListener("click", deleteCurrentModel);
  if (btnCopyQuark) {
    btnCopyQuark.addEventListener("click", async () => {
      const url = "https://pan.quark.cn/s/8569d7adef0f";
      try {
        await navigator.clipboard.writeText(url);
        setStatus("已复制夸克网盘模型包链接：" + url);
      } catch {
        setStatus("夸克网盘链接：" + url);
      }
    });
  }
  onnxInput.addEventListener("change", async (ev) => {
    const file = ev.target.files && ev.target.files[0];
    if (!file || state.busy) return;
    const modelId = file.name.replace(/\.onnx$/i, "").replace(/[^a-zA-Z0-9_-]/g, "_") || "custom";
    const chunkSize = 4 * 1024 * 1024;
    const totalChunks = Math.max(1, Math.ceil(file.size / chunkSize));
    const totalMb = (file.size / (1024 * 1024)).toFixed(1);

    state.busy = true;
    renderPreview();
    startProgressPoll(`正在导入 ${file.name} (${totalMb} MB)`);
    setStatus(`正在分块导入 ${file.name}（共 ${totalChunks} 块）…`);
    try {
      let lastData = null;
      for (let i = 0; i < totalChunks; i++) {
        const slice = file.slice(i * chunkSize, Math.min(file.size, (i + 1) * chunkSize));
        const dataUrl = await readBlobAsDataUrl(slice);
        const res = await fetch("/api/models/import-chunk", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            model_id: modelId,
            chunk_index: i,
            total_chunks: totalChunks,
            data_base64: dataUrl,
          }),
        });
        const data = await res.json();
        if (!res.ok) throw new Error(data.message || `HTTP ${res.status}`);
        lastData = data;
      }
      stopProgressPoll();
      state.modelId = lastData ? lastData.id : modelId;
      await loadModels();
      setStatus(`已导入本地 ONNX 模型：${state.modelId} (${totalMb} MB)`);
      state.busy = false;
      await runCutout();
    } catch (err) {
      stopProgressPoll();
      setStatus(`导入失败：${err.message || err}`);
      state.busy = false;
      renderPreview();
    } finally {
      onnxInput.value = "";
    }
  });
  btnSample.addEventListener("click", loadSampleAndRun);
  btnRun.addEventListener("click", runCutout);
  function compressDataUrlToWebp(dataUrl, maxSide = 1400, quality = 0.86) {
    return new Promise((resolve) => {
      const img = new Image();
      img.onload = () => {
        const w = img.naturalWidth || img.width;
        const h = img.naturalHeight || img.height;
        if (!w || !h) { resolve(dataUrl); return; }
        const scale = Math.max(w, h) > maxSide ? maxSide / Math.max(w, h) : 1;
        const nw = Math.max(1, Math.round(w * scale));
        const nh = Math.max(1, Math.round(h * scale));
        const canvas = document.createElement("canvas");
        canvas.width = nw;
        canvas.height = nh;
        const ctx = canvas.getContext("2d");
        if (!ctx) { resolve(dataUrl); return; }
        ctx.drawImage(img, 0, 0, nw, nh);
        const out = canvas.toDataURL("image/webp", quality);
        resolve(out.startsWith("data:image/webp") ? out : dataUrl);
      };
      img.onerror = () => resolve(dataUrl);
      img.src = dataUrl;
    });
  }

  if (btnPublishCard) {
    btnPublishCard.addEventListener("click", async () => {
      if (!state.resultDataUrl || state.busy) return;
      const title = window.prompt("作品卡标题（展示在月卡正反面）：", "我的 Rembg 离线抠图作品");
      if (!title || !title.trim()) return;
      const savedAuthor = localStorage.getItem("rembg_author_name") || "lilyco42";
      const author = window.prompt("作者昵称：", savedAuthor) || savedAuthor;
      localStorage.setItem("rembg_author_name", author.trim() || "lilyco42");
      const customBase = localStorage.getItem("rembg_gallery_url");
      const endpoints = customBase
        ? [customBase]
        : ["https://cutout.lilyco42.top", "https://cutout-gallery.pages.dev"];
      const isBuiltin = state.modelId === "builtin";
      const modelId = isBuiltin ? "no_std" : state.modelId;
      const deviceModel = state.deviceModel || "Rembg Studio";
      const cutoutParams = {
        mode: isBuiltin ? modeSelect.value : "onnx",
        ...(isBuiltin
          ? {
              tolerance: Math.max(0, Math.min(200, Math.round(Number(tolRange.value) || 0))),
              feather: Math.max(0, Math.min(16, Math.round(Number(featherRange.value) || 0))),
            }
          : {}),
        bg_hex: state.bgHex || "transparent",
        square: Boolean(chkSquare.checked),
        rotate_deg: Math.max(0, Math.min(270, Math.round(state.rotateDeg || 0))),
        ...(state.lastFgRatio !== null ? { fg_ratio_pct: state.lastFgRatio } : {}),
      };
      setStatus("正在压缩为透明 WebP 并发布作品卡到 Cutout Pass…");
      const compressedDataUrl = await compressDataUrlToWebp(state.resultDataUrl);
      const payloadJson = JSON.stringify({
        title: title.trim(),
        description: `由 Rembg Studio (${modelId}) 在 ${deviceModel} 离线抠图生成`,
        author_name: author.trim() || "lilyco42",
        image_base64: compressedDataUrl,
        backdrop: "comic",
        model_id: modelId,
        device_model: deviceModel,
        resolution: state.lastResolution || stageMeta.textContent.split("·")[0]?.trim() || "1024×1024",
        elapsed_ms: state.lastElapsedMs,
        cutout_params: cutoutParams,
        tags: ["RembgStudio", isBuiltin ? "极速去背" : state.modelId],
      });
      setStatus("正在发布作品卡到 Cutout Pass 社区…");
      let publishedBase = "";
      for (const base of endpoints) {
        try {
          const res = await fetch(`${base.replace(/\/$/, "")}/api/cards`, {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: payloadJson,
          });
          if (res.ok) {
            publishedBase = base;
            break;
          }
        } catch {
          // try next fallback endpoint
        }
      }
      if (publishedBase) {
        setStatus(`已成功发布到社区！访问 ${publishedBase} 查看你的 3D 翻转月卡`);
        window.open(publishedBase, "_blank", "noopener");
      } else {
        setStatus(`社区接口暂时不可达，已为你打开预览站：${endpoints[endpoints.length - 1]}`);
        window.open(endpoints[endpoints.length - 1], "_blank", "noopener");
      }
    });
  }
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
  loadModels().then(loadSampleAndRun);
})();
