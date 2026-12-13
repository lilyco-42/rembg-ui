//! Rembg Studio Android `cdylib` 入口与本地 OpenAPI/REST 业务路由（含纯 Rust ONNX 推理）。

pub mod codec;
pub mod onnx;

use std::path::PathBuf;
use std::sync::Arc;

use lapk_runtime::{ApiRouter, StaticFile};
use onnx::{ModelActionReq, ModelHub, ModelImportChunkReq, ModelImportReq};

pub const APP_NAME: &str = "Rembg Studio";

pub static ASSETS: &[StaticFile] = &[
    StaticFile {
        path: "/index.html",
        content_type: "text/html; charset=utf-8",
        bytes: include_bytes!("../../../web/index.html"),
    },
    StaticFile {
        path: "/style.css",
        content_type: "text/css; charset=utf-8",
        bytes: include_bytes!("../../../web/style.css"),
    },
    StaticFile {
        path: "/app.js",
        content_type: "application/javascript; charset=utf-8",
        bytes: include_bytes!("../../../web/app.js"),
    },
];

pub fn build_router(models_dir: PathBuf) -> ApiRouter {
    let hub = Arc::new(ModelHub::new(models_dir));
    let h_list = Arc::clone(&hub);
    let h_prog = Arc::clone(&hub);
    let h_dl = Arc::clone(&hub);
    let h_imp = Arc::clone(&hub);
    let h_chunk = Arc::clone(&hub);
    let h_del = Arc::clone(&hub);
    let h_run = Arc::clone(&hub);

    ApiRouter::new()
        .get("/api/openui", || {
            Ok(serde_json::json!({
                "schema": "lilyco.openui/v1",
                "app": APP_NAME,
                "design_system": "kuake-studio-oklch",
                "platforms": ["windows", "linux", "android"],
                "actions": [
                    { "id": "remove_bg", "method": "POST", "path": "/api/remove-bg" },
                    { "id": "list_models", "method": "GET", "path": "/api/models" },
                    { "id": "download_model", "method": "POST", "path": "/api/models/download" },
                    { "id": "import_chunk", "method": "POST", "path": "/api/models/import-chunk" },
                    { "id": "progress", "method": "GET", "path": "/api/progress" }
                ]
            }))
        })
        .get("/api/modes", || Ok(codec::catalog()))
        .get("/api/models", move || Ok(h_list.list_models()))
        .get("/api/progress", move || Ok(h_prog.progress()))
        .post("/api/models/download", move |req: ModelActionReq| {
            h_dl.download_model(&req.model_id)
        })
        .post("/api/models/import", move |req: ModelImportReq| {
            h_imp.import_model(req)
        })
        .post(
            "/api/models/import-chunk",
            move |req: ModelImportChunkReq| h_chunk.import_chunk(req),
        )
        .post("/api/models/delete", move |req: ModelActionReq| {
            h_del.delete_model(&req.model_id)?;
            Ok(serde_json::json!({ "ok": true, "model_id": req.model_id }))
        })
        .get("/api/sample", codec::generate_sample_png)
        .post("/api/remove-bg", move |req: codec::RemoveBgReq| {
            codec::handle_remove_bg(req, &h_run)
        })
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_org_lilyco_shell_WebViewActivity_nativeStart<'local>(
    mut env: jni::JNIEnv<'local>,
    _class: jni::objects::JClass<'local>,
    files_dir: jni::objects::JString<'local>,
) -> jni::sys::jstring {
    let dir_str: String = env
        .get_string(&files_dir)
        .map(|s| s.into())
        .unwrap_or_else(|_| "/data/local/tmp".to_string());
    let models_dir = PathBuf::from(&dir_str).join("models");
    lapk_runtime::android_native_start_with_router(
        env,
        files_dir,
        APP_NAME,
        ASSETS,
        build_router(models_dir),
    )
}
