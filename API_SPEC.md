# BigShotMC hesap API sözleşmesi

Launcher, `https://api.nta.llc` ile JSON konuşur (adres `src-tauri/src/main.rs` içindeki `API_BASE`).
Bu belge, API tarafında yapılması gerekenleri tarif eder. Yollar farklıysa `core/src/auth.rs` içinde değiştirilir.

Genel kurallar: HTTPS zorunlu, `Content-Type: application/json`, kimlik gerektiren isteklerde `Authorization: Bearer <token>`.
Başarı: HTTP 2xx. Hata: 4xx/5xx ve gövdede `{ "ok": false, "code": "...", "message": "Kullanıcıya gösterilecek Türkçe metin" }`.
Launcher `message` alanını olduğu gibi ekranda gösterir; yoksa HTTP durumuna göre genel bir metin kullanır.

## 1) Kayıt
`POST /v1/auth/register`
```json
{ "username": "Efe_1", "email": "efe@mail.com", "password": "********", "client": { "version": "0.3.0", "os": "windows" } }
```
Başarı `201`: `{ "ok": true, "token": "…", "username": "Efe_1" }`
Hata örnekleri: `409` kullanıcı adı/e-posta kayıtlı, `422` geçersiz alan, `429` çok deneme.

## 2) Giriş
`POST /v1/auth/login`
```json
{ "username": "Efe_1", "password": "********", "client": { "version": "0.3.0", "os": "windows" } }
```
Başarı `200`: `{ "ok": true, "token": "…", "username": "Efe_1" }` (`username` büyük/küçük harfiyle kayıtlı hali).
Hata: `401` hatalı bilgi, `403` yasaklı hesap (`message`: "Hesabın yasaklandı: …"), `429`.

## 3) Oturum doğrulama (launcher her açılışta çağırır)
`POST /v1/auth/session` + `Bearer` → `200 { "ok": true, "username": "Efe_1" }` (isteğe bağlı yeni `token` dönebilir).
`401/403` dönerse launcher oturumu siler ve giriş ekranını gösterir.

## 4) Çıkış
`POST /v1/auth/logout` + `Bearer` → token'ı geçersiz kıl. Yanıt önemsiz.

## 5) Oyuna giriş bildirimi (OYNA'ya basılınca)
`POST /v1/game/launch` + `Bearer`
```json
{ "server": "play.bigshotmc.net", "client": { "version": "0.3.0", "os": "windows" } }
```
`200` ise launcher oyunu açar. Başka bir yanıt gelirse oyun AÇILMAZ ve `message` gösterilir (ör. yasaklı hesap, bakım).
API bu çağrıda `{kullanıcı adı, istemcinin IP'si, zaman}` kaydı tutar (ör. 120 sn geçerli, tek kullanımlık).

## 6) Oyun sunucusu doğrulaması (sunucu ↔ API)
Sunucu offline-mode olduğu için herkes istediği adla girebilir. Bunu kapatmak için oyuncu sunucuya girerken
sunucu eklentisi API'ye sorar:

`POST /v1/server/verify` — başlık: `X-Server-Key: <sunucuya özel gizli anahtar>`
```json
{ "username": "Efe_1", "ip": "203.0.113.7" }
```
`200 { "ok": true, "allowed": true }` → oyuncu girer. `allowed: false` ya da hata → eklenti oyuncuyu atar
("Lütfen BigShotMC Launcher ile gir"). Launcher kaydı (madde 5) yoksa ya da süresi dolmuşsa `allowed: false` olmalı.

Böylece: launcher'sız giriş ve başkasının adını kullanma engellenir; kayıtlı hesabın yasaklanınca oyuna da giremez.

## 7) Oyun içi kayıt/giriş (isteğe bağlı)
Sunucudaki `/register` ve `/login` komutları aynı API'yi (sunucu anahtarıyla) çağırırsa tek hesap her yerde geçerli olur.

## Güvenlik notları (API tarafı)
- Şifreleri Argon2id ya da bcrypt ile hash'le, asla düz saklama/loglama.
- `token`: rastgele, uzun ömürlü ama iptal edilebilir; sunucuda hash'li sakla.
- Giriş/kayıt için IP ve hesap başına hız sınırı koy (429).
- `X-Server-Key` sadece sunucudan gelen isteklerde geçerli olsun, launcher'a asla verilmez.
- Launcher yalnızca `Bearer token` taşır; şifre diske yazılmaz.
