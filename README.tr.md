# PC Check-up

### Bilgisayarın neden kasıyor? Kanıtıyla öğren.

[English](README.md)

Oyunda takılıyor mu? Sebepsiz yere yavaş mı? PC Check-up sürücüleri inceler, donanımı test eder ve kasma anını yakalar. Sonunda sade bir rapor verir: **sorun ne ve hangi ölçüm bunu gösteriyor.**

### [⬇ Windows için indir](https://github.com/efeunshal-star/pc-checkup/releases/latest/download/pc-checkup.zip)

Ücretsiz. Windows 10/11, 64 bit. Kurulum yok.

Hiçbir ayarı değiştirmez, sürücü kurmaz, internete bağlanmaz. Yalnızca raporu yazar. Yerel ağı ölçmek için sadece modeme ping atar.

## Kullanım

`pc-checkup.exe` dosyasına çift tıkla, yönetici iznini onayla, 1-2-3'ten birini seç. Rapor masaüstüne HTML olarak kaydedilir.

| Komut | Ne yapar |
|---|---|
| `--tam` | Tarama, 3 dakika izleme, işlemci/RAM/disk testi (6-7 dakika) |
| `--izle` | Enter'a basılana kadar ölçer. Kasma anında **Ctrl+F8** |
| `--hizli` | Yalnızca tarama (yaklaşık 1 dakika) |
| `--dakika N` | İzleme süresi |
| `--cikti KLASOR` | Raporu başka klasöre yazar |
| `--sessiz` | Sonunda soru sormaz |
| `--dil tr\|en` | Dil. Seçilmezse Windows'un dili kullanılır |

Program başka bir yönetici hesabıyla açılırsa rapor ortak masaüstüne (`C:\Users\Public\Desktop`) yazılır.

## Sınırlar

- İşlemci sıcaklığı ölçülmez: bunun için çekirdek sürücüsü gerekir, anti-cheat ve antivirüsler engeller.
- Ekran kartına yük testi yapılmaz; izleme modunda oyun oynarken ölçülür.
- RAM testi yalnızca boş belleğin yarısını (en çok 4 GB) dener.
- USB kutusundaki disklerin sağlık kaydı çoğunlukla okunamaz.
- İnternet olmadığı için "daha yeni driver var mı" bilinmez, yalnızca driver'ın yaşı gösterilir.

## Derleme

    cargo build --release
    cargo test
    cargo run --example ornek_rapor > ornek.html

Linux'ta `gcc-mingw-w64-x86-64` kurup `--target x86_64-pc-windows-gnu` ile derle.

Teşhis kuralları `src/rules/`, Windows'tan veri okuma `src/win/` altında. Her değişiklik GitHub'da gerçek bir Windows makinesinde derlenip denenir. `Cargo.toml` içindeki `version` değişince yeni sürüm yayımlanır.
