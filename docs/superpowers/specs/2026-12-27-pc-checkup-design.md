# PC Check-up: tasarım (onaylandı: 27.12.2026)

**Neden:** Kullanıcı hem oyuncu (kendi ve arkadaşlarının bilgisayarları) hem de bir firmada IT.
"Bu bilgisayar neden kasıyor / neden arızalı?" sorusuna doktor check-up'ı gibi, kanıtlı cevap istiyor.

## Hedefler
- Tek exe, kurulumsuz, Türkçe. Çift tıkla, yönetici izni ver, çalışsın.
- Tüm aygıtlar ve driver'ları; işlemci, RAM, ekran kartı, diskler (SMART), pil, açılış programları, olay kayıtları.
- Tam check-up: tarama + 5 dakika (3 dk izleme, kalanında işlemci/RAM/disk testi). İzleme modu: kullanıcı durdurana kadar.
- "Neden kasıyor / neden kasmıyor" sıralı cevap. Her bulguda kanıt, sorunlarda çözüm.
- Rapor masaüstüne tek HTML dosyası.

## Olmayacaklar
- Ayar değiştirmek, driver kurmak, internete çıkmak. Diske yazan test yok (rapor dosyası hariç).
- Kendi çekirdek sürücüsü: antivirüs ve oyun anti-cheat'leri engelliyor.
- Uydurma puan ya da tahmin: okunamayan değer "okunamadı" yazılır.

## Yaklaşımlar
1. **Rust + doğrudan Windows API/WMI (seçilen):** tek dosya, hızlı, harici programa bağımlı değil.
2. PowerShell sarmalayıcı: yazması kolay; yavaş, firma politikalarında engelli olabiliyor.
3. Çekirdek sürücülü sensör kütüphanesi: işlemci sıcaklığını verir; anti-cheat/antivirüs engeline takılır.

## Mimari
`win/` ham veriyi toplar -> `model` düz yapılar -> `rules/` saf kurallar (Linux'ta test edilir) -> `report/` konsol ve HTML.
Bir toplayıcı hata verirse program durmaz; hata rapora "okunamadı" olarak girer.
