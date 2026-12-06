fn main() {
    let data_dir = std::env::temp_dir().join("rembg-studio-desktop");
    let models_dir = data_dir.join("models");
    match lapk_runtime::start_with_router(
        app::APP_NAME,
        "127.0.0.1:8788",
        &data_dir,
        app::ASSETS,
        app::build_router(models_dir),
    ) {
        Ok(addr) => {
            println!("Rembg Studio 运行中: http://{addr}/");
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
