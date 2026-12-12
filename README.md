# BigShotMC Launcher (Rust Edition)

Rust ile yazılmış (Tauri) BigShotMC launcher'ı. Oyunu **Horizon (Minecraft Java 26.3'ün Rust ile yeniden yazımı)** ile açar.
Ayrı bir Horizon launcher'ı kurulmaz; bu launcher gerekeni kendi klasörüne indirir ve `horizon-client`'ı doğrudan çalıştırır.

## Ayarlanacak sabitler
`src-tauri/src/main.rs` en üstünde: `SERVER` (oyun sunucusu), `API_BASE` (hesap API'si), `SITE` (Discord'da görünen site),
`DISCORD_APP_ID` (aşağıya bak), `NEWS_URL` (haberler).

## Ayarlanacak sabitler
`src-tauri/src/main.rs` en üstünde: `SERVER` (oyun sunucusu), `API_BASE` (hesap API'si), `SITE` (Discord'da görünen site),
`DISCORD_APP_ID` (aşağıya bak), `NEWS_URL` (haberler).

## Hesap sistemi (kayıt / giriş)
**Şu an kapalı** (`main.rs` içinde `const ACCOUNTS: bool = false;`): oyuncu sadece nick yazıp oynar. API hazır olunca `true` yap.

Launcher açılışta giriş/kayıt ekranı gösterir ve `API_BASE` ile JSON konuşur. Sözleşme: **API_SPEC.md**.
Oyuncu adı hesaptan gelir (elle girilemez). OYNA'ya basınca API'ye bildirim gider; API reddederse oyun açılmaz.
Sunucu da oyuncu girerken API'den doğrulama yapmalı (API_SPEC.md madde 6), yoksa launcher'sız girişi engelleyemezsin.

## Discord durumu (Rich Presence)
1. https://discord.com/developers/applications adresinde **New Application** de, adını `BigShotMC` yap (profilde büyük başlık bu olur).
2. **General Information → Application ID**'yi kopyala, `main.rs` içindeki `DISCORD_APP_ID`'ye yapıştır.
3. **Rich Presence → Art Assets**'e logoyu (`src-tauri/app-icon.png`) **`logo`** adıyla yükle (görünmesi birkaç dakika sürebilir).
4. Oyundayken profilde: başlık `BigShotMC`, ikinci satır `SITE`, üçüncü satır `PLAYING_TEXT`, yanında geçen süre.
`DISCORD_APP_ID` boşsa özellik kapalıdır. Oyuncu Ayarlar'dan da kapatabilir.

## Yasal durum
- **Minecraft EULA:** Oyun satın alınarak kullanılır, oyun dosyaları yetkili kaynaktan inmeli, Mojang'ın ürettiği içerik dağıtılamaz
  ve ticari kullanılamaz, üçüncü taraf araçlar resmi görünmemeli. Launcher oyun dosyalarını barındırmaz, doğrudan Mojang'dan indirir,
  arayüzde "resmi ürün değildir" uyarısı gösterir ve Mojang logosu/adını kullanmaz.
- **Horizon:** LGPL-3.0, bağımsız hayran projesi. Değiştirilmeden kendi sitesinden indirilir; lisans ve kaynak bağlantıları Ayarlar → Yasal'da.
  Horizon'un kendi launcher'ı oyunu yalnızca Minecraft: Java Edition'a sahip Microsoft hesabıyla açar ("owner gate"). Bu launcher o kontrolü
  yapmaz; ilk açılışta oyuncudan yasal kopyaya sahip olduğunu beyan etmesini ister. **Bu bir beyandır, doğrulama değildir.**
- Sunucunda mağaza/bağış varsa Mojang'ın ticari kullanım kurallarına (oyun avantajı satmamak vb.) ayrıca uymalısın.

## Oyun konsolu
Horizon'un konsol penceresi gizli açılır, çıktısı `.../instance/horizon.log` dosyasına yazılır. Oyun beklenmedik kapanırsa launcher
son satırları gösterir. Ayarlar → "Oyun konsolunu göster" ile eski davranışa dönebilirsin.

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
