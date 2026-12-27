//! Diskin kendi sağlık kaydını (SMART) ayrıştırır. Girdi ham bayt, çıktı `Health`.
use crate::model::Health;

fn u128_at(b: &[u8], o: usize) -> u128 {
    u128::from_le_bytes(b[o..o + 16].try_into().unwrap())
}
fn sat(v: u128) -> u64 {
    v.min(u64::MAX as u128) as u64
}

/// NVMe "SMART / Health Information" (log 02h), 512 bayt.
pub fn parse_nvme(b: &[u8]) -> Option<Health> {
    if b.len() < 512 || b[..512].iter().all(|&x| x == 0) {
        return None;
    }
    let kelvin = u16::from_le_bytes([b[1], b[2]]) as i32;
    let (spare, threshold, used) = (b[3], b[4], b[5]);
    Some(Health {
        life_left_pct: Some(100u8.saturating_sub(used)),
        temp_c: (kelvin > 0).then_some(kelvin - 273),
        hours: Some(sat(u128_at(b, 128))),
        // Birim: 1000 adet 512 baytlık sektör
        written_tb: Some(u128_at(b, 48) as f64 * 512_000.0 / 1e12),
        media_errors: Some(sat(u128_at(b, 160))),
        critical_bits: b[0],
        spare_low: spare < threshold,
        unsafe_shutdowns: Some(sat(u128_at(b, 144))),
        ..Default::default()
    })
}

/// SATA SMART tablosu, 512 bayt: 2 bayt sürüm + 30 adet 12 baytlık kayıt.
pub fn parse_ata(b: &[u8], ssd: bool) -> Option<Health> {
    if b.len() < 362 {
        return None;
    }
    let mut h = Health::default();
    let mut any = false;
    let mut life: [Option<u8>; 4] = [None; 4];
    for r in b[2..362].chunks_exact(12) {
        let (id, value) = (r[0], r[3]);
        if id == 0 {
            continue;
        }
        any = true;
        let raw = u64::from_le_bytes([r[5], r[6], r[7], r[8], r[9], r[10], 0, 0]);
        let raw32 = raw & 0xFFFF_FFFF;
        match id {
            5 => h.reallocated = Some(raw32),
            // Üst baytlarda dakika/saniye saklayan modeller var
            9 => h.hours = Some(raw32),
            190 if h.temp_c.is_none() => h.temp_c = temp(r[5]),
            194 => h.temp_c = temp(r[5]).or(h.temp_c),
            197 => h.pending = Some(raw32),
            198 => h.uncorrectable = Some(raw32),
            199 => h.crc_errors = Some(raw32),
            // Kalan ömür: üreticiye göre farklı numarada, normalize değer 100'den aşağı iner
            231 => life[0] = Some(value),
            202 => life[1] = Some(value),
            177 => life[2] = Some(value),
            233 => life[3] = Some(value),
            _ => {}
        }
    }
    if ssd {
        h.life_left_pct = life.into_iter().flatten().find(|v| (1..=100).contains(v));
    }
    any.then_some(h)
}

fn temp(v: u8) -> Option<i32> {
    (1..=120).contains(&v).then_some(v as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nvme() -> Vec<u8> {
        let mut b = vec![0u8; 512];
        b[1..3].copy_from_slice(&311u16.to_le_bytes());
        b[3] = 100;
        b[4] = 10;
        b[5] = 6;
        b[48..56].copy_from_slice(&20_000_000u64.to_le_bytes());
        b[128..136].copy_from_slice(&4321u64.to_le_bytes());
        b
    }

    #[test]
    fn nvme_temel_alanlar() {
        let h = parse_nvme(&nvme()).unwrap();
        assert_eq!((h.life_left_pct, h.temp_c, h.hours), (Some(94), Some(38), Some(4321)));
        assert!((h.written_tb.unwrap() - 10.24).abs() < 0.001);
        assert!(!h.spare_low);
    }

    #[test]
    fn nvme_omru_asilmis_disk_eksiye_dusmez() {
        let mut b = nvme();
        b[5] = 180;
        assert_eq!(parse_nvme(&b).unwrap().life_left_pct, Some(0));
    }

    #[test]
    fn bos_veya_kisa_veri_okunamadi_sayilir() {
        assert_eq!(parse_nvme(&[0; 512]), None);
        assert_eq!(parse_nvme(&[1; 100]), None);
        assert_eq!(parse_ata(&[0; 512], true), None);
        assert_eq!(parse_ata(&[1; 10], true), None);
    }

    fn attr(b: &mut [u8], i: usize, id: u8, value: u8, raw: u64) {
        let o = 2 + i * 12;
        b[o] = id;
        b[o + 3] = value;
        b[o + 5..o + 11].copy_from_slice(&raw.to_le_bytes()[..6]);
    }

    #[test]
    fn ata_kotu_sektor_ve_sicaklik() {
        let mut b = vec![0u8; 512];
        attr(&mut b, 0, 5, 90, 24);
        attr(&mut b, 1, 197, 100, 8);
        // Sıcaklık ham değerinin üst baytlarında min/maks saklanır
        attr(&mut b, 2, 194, 60, 0x0032_0014_0028);
        attr(&mut b, 3, 177, 87, 150);
        let h = parse_ata(&b, true).unwrap();
        assert_eq!((h.reallocated, h.pending, h.temp_c), (Some(24), Some(8), Some(40)));
        assert_eq!(h.life_left_pct, Some(87));
        assert_eq!(parse_ata(&b, false).unwrap().life_left_pct, None);
    }
}
