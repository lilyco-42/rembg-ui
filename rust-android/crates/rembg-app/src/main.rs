use std::path::PathBuf;
use std::process::Command;

fn resolve_data_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let portable = dir.join("rembg-data");
            if std::fs::create_dir_all(&portable).is_ok() {
                return portable;
            }
        }
    }
    std::env::temp_dir().join("rembg-studio-desktop")
}

fn open_browser(url: &str) {
    #[cfg(target_os = "windows")]
    let _ = Command::new("cmd").args(["/C", "start", "", url]).spawn();
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = Command::new("xdg-open").arg(url).spawn();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let no_open = args.iter().any(|a| a == "--no-open");
    let data_dir = resolve_data_dir();
    let models_dir = data_dir.join("models");

    let addr = lapk_runtime::start_with_router(
        app::APP_NAME,
        "127.0.0.1:8788",
        &data_dir,
        app::ASSETS,
        app::build_router(models_dir.clone()),
    )
    .or_else(|_| {
        lapk_runtime::start_with_router(
            app::APP_NAME,
            "127.0.0.1:0",
            &data_dir,
            app::ASSETS,
            app::build_router(models_dir),
        )
    });

    match addr {
        Ok(addr) => {
            let url = format!("http://{addr}/");
            println!("Rembg Studio (Lilyco OpenUI) 运行中: {url}");
            println!("按 Ctrl+C 退出服务");
            if !no_open {
                open_browser(&url);
            }
            loop {
                std::thread::park();
            }
        }
        Err(e) => {
            eprintln!("启动失败: {e}");
            std::process::exit(1);
        }
    }
}
