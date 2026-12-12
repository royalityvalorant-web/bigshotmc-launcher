# BigShotMC Launcher (Rust Edition)

Rust ile yazılmış (Tauri) BigShotMC launcher'ı. Oyunu **Horizon (Minecraft Java 26.3'ün Rust ile yeniden yazımı)** ile açar.
Ayrı bir Horizon launcher'ı kurulmaz; bu launcher gerekeni kendi klasörüne indirir ve `horizon-client`'ı doğrudan çalıştırır.

## Sunucu adresini ayarla
`src-tauri/src/main.rs` içinde en üstteki `SERVER` sabitini değiştir:
```rust
const SERVER: &str = "play.bigshotmc.net";
```

## Derleme (Windows / Linux / Mac)
Kendi bilgisayarında Rust kurmana gerek yok, GitHub derlesin:
1. Bu klasörü bir GitHub deposuna yükle.
2. **Actions → Build launcher → Run workflow** de.
3. Bitince çıktılar (Windows `.exe` kurucu, Linux `.AppImage/.deb`, Mac `.dmg`) iş sonunda **Artifacts** bölümünde olur.

Kendin derlemek istersen: Rust + Node kur, sonra `npm install && npm run icons && npm run tauri -- build`.
(Linux'ta ayrıca `libwebkit2gtk-4.1-dev` gerekir.)

## Nasıl çalışır
İlk "KUR" tıklamasında sırayla:
1. Horizon istemcisi GitHub'dan indirilir (SHA-256 doğrulanır).
2. Mojang'ın herkese açık sunucularından 26.3 dosyaları (kütüphaneler, sesler, dokular) indirilir (SHA-1 doğrulanır).
3. Hazırlık adımı için Java çalışma zamanı indirilir.
4. `horizon-prepare` oyunu Rust Edition için hazırlar.

Sonrasında "OYNA" `horizon-client --name <nick> --server <SERVER>` komutunu çalıştırır.

## Bilmen gerekenler
- Horizon yalnızca **Minecraft 26.3** destekler; sunucun 26.3 ve **offline-mode** (cracked açık) olmalı.
- Java modları (Fabric/NeoForge) çalışmaz.
- Windows/Linux'ta Vulkan destekli ekran kartı gerekir.
- Sunucu durumu `api.mcstatus.io` üzerinden okunur (isteğe bağlı, kapalıysa arayüz sadece adı gösterir).

## Test durumu
Linux'ta derlendi; Horizon'u indirme/doğrulama/açma uçtan uca denendi. Henüz **gerçek makinede denenmedi**: Mojang indirmeleri,
Java kurulumu, `horizon-prepare` adımı, Windows ve Mac çalışması. `core/examples/setup.rs` ile adımları terminalden deneyebilirsin:
`cargo run -p bigshot-core --example setup -- ./test-klasoru`
