# PC Check-up uygulama planı

**Spec:** ../specs/2026-12-27-pc-checkup-design.md. **Yürütme:** aynı oturumda, görev görev.

**Kısıtlar:** ayar değiştirme yok; internet yok (yalnız yerel ağ geçidine ping); çıktı Türkçe; diske yazma yalnız rapor.

**Review focus:** WMI bozuk/boş dönerse; Windows'un dili Türkçe/İngilizce olması; isimsiz (bilinmeyen) aygıt;
başka hesapla yönetici olunması (rapor yanlış masaüstüne düşer); SMART vermeyen USB disk.

- [x] 1. `model.rs`, `smart.rs`: veri yapıları, NVMe/ATA SMART ayrıştırma + test
- [x] 2. `rules/`: aygıt, disk, RAM, işlemci, ekran kartı, olay, sistem kuralları + test
- [x] 3. `rules/monitor.rs`: örneklerden kasma nedeni çıkarma + test
- [x] 4. `report/`: konsol ve HTML + test (HTML kaçışları dahil)
- [x] 5. `win/`: WMI, disk IOCTL, olay kaydı, PDH sayaçları, ekran, GPU sıcaklığı
- [x] 6. `win/` testleri: doğrulamalı işlemci yükü, RAM deseni, salt okunur disk okuma
- [x] 7. `main.rs`: menü, parametreler, yönetici manifesti; Windows derlemesi, Wine denemesi, README
