fn main() {
    println!("cargo:rerun-if-changed=web/dist");
    let dist = std::path::Path::new("web/dist");
    if !dist.join("index.html").exists() {
        std::fs::create_dir_all(dist).expect("membuat web/dist");
        std::fs::write(
            dist.join("index.html"),
            "<!doctype html><meta charset=\"utf-8\"><title>Monitoring Rust</title><p>Frontend belum dibangun. Jalankan <code>npm install && npm run build</code> di <code>web/</code>.</p>",
        )
        .expect("menulis placeholder web/dist/index.html");
    }
}
