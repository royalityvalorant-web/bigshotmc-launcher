use std::sync::Arc;
#[tokio::main]
async fn main() {
    let root = std::env::args().nth(1).expect("root");
    let d = bigshot_core::Dirs::new(std::path::Path::new(&root));
    let last = std::sync::Mutex::new(String::new());
    let r: bigshot_core::Report = Arc::new(move |p| {
        let line = format!("[{}] {}/{} {}", p.stage, p.done, p.total, p.msg);
        let mut l = last.lock().unwrap();
        if *l != line { println!("{line}"); *l = line; }
    });
    match bigshot_core::setup(&d, &r).await { Ok(()) => println!("OK"), Err(e) => println!("HATA: {e:#}") }
}
