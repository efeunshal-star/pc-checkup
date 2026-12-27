# PC Check-up

Bilgisayarı baştan sona inceleyip "neden kasıyor / neden kasmıyor" sorusuna kanıtlı cevap veren tek dosyalık Windows programı (Windows 10/11, 64 bit).

Hiçbir ayarı değiştirmez, driver kurmaz, internete bağlanmaz. Yalnızca raporu yazar. Yerel ağı ölçmek için sadece modeme ping atar.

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

Program başka bir yönetici hesabıyla açılırsa rapor ortak masaüstüne (`C:\Users\Public\Desktop`) yazılır.

## Sınırlar

- İşlemci sıcaklığı ölçülmez: bunun için çekirdek sürücüsü gerekir, anti-cheat ve antivirüsler engeller.
- Ekran kartına yük testi yapılmaz; izleme modunda oyun oynarken ölçülür.
- RAM testi yalnızca boş belleğin yarısını (en çok 4 GB) dener.
- USB kutusundaki disklerin sağlık kaydı çoğunlukla okunamaz.
- İnternet olmadığı için "daha yeni driver var mı" bilinmez, yalnızca driver'ın yaşı gösterilir.

## Derleme

    rustup target add x86_64-pc-windows-gnu      # Linux'ta ayrıca: gcc-mingw-w64-x86-64
    cargo build --release --target x86_64-pc-windows-gnu
    cargo test
    cargo run --example ornek_rapor > ornek.html

Teşhis kuralları `src/rules/`, Windows'tan veri okuma `src/win/` altında.
