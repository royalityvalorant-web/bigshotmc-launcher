// Deneme: cargo run -p bigshot-core --example auth -- http://127.0.0.1:8765 ./test-klasoru
use bigshot_core::{auth, Dirs};
#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (api, d) = (a[1].clone(), Dirs::new(std::path::Path::new(&a[2])));
    println!("kayıt(taken)   -> {:?}", auth::register(&api, &d, "taken", "a@b.c", "12345678").await.map(|s| s.username).map_err(|e| (e.status, e.msg)));
    println!("kayıt(yeni)    -> {:?}", auth::register(&api, &d, "Efe_1", "a@b.c", "12345678").await.map(|s| s.username).map_err(|e| (e.status, e.msg)));
    println!("giriş(yanlış)  -> {:?}", auth::login(&api, &d, "Efe_1", "wrong").await.map(|s| s.username).map_err(|e| (e.status, e.msg)));
    println!("giriş(doğru)   -> {:?}", auth::login(&api, &d, "Efe_1", "12345678").await.map(|s| s.username).map_err(|e| (e.status, e.msg)));
    println!("restore        -> {:?}", auth::restore(&api, &d).await.map(|s| s.map(|s| s.username)).map_err(|e| (e.status, e.msg)));
    println!("launch         -> {:?}", auth::announce_launch(&api, &d, "play.bigshotmc.net").await.map(|s| s.username).map_err(|e| (e.status, e.msg)));
    auth::logout(&api, &d).await;
    println!("logout sonrası -> {:?}", auth::load(&d).map(|s| s.username));
    println!("http (uzak)    -> {:?}", auth::login("http://evil.example", &d, "x", "y").await.map(|s| s.username).map_err(|e| (e.status, e.msg)));
    println!("API kapalı     -> {:?}", auth::login("http://127.0.0.1:1", &d, "x", "y").await.map(|s| s.username).map_err(|e| (e.status, e.msg)));
}
