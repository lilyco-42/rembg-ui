//! Rembg Studio Android `cdylib` 入口与本地 OpenAPI/REST 业务路由。

pub mod codec;

use lapk_runtime::{ApiRouter, StaticFile};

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

pub fn build_router() -> ApiRouter {
    ApiRouter::new()
        .get("/api/modes", || Ok(codec::catalog()))
        .get("/api/sample", codec::generate_sample_png)
        .post("/api/remove-bg", codec::handle_remove_bg)
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_org_lilyco_shell_WebViewActivity_nativeStart<'local>(
    env: jni::JNIEnv<'local>,
    _class: jni::objects::JClass<'local>,
    files_dir: jni::objects::JString<'local>,
) -> jni::sys::jstring {
    lapk_runtime::android_native_start_with_router(env, files_dir, APP_NAME, ASSETS, build_router())
}
