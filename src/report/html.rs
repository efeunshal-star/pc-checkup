//! Tek dosyalık, internetsiz açılan ve yazdırılabilen rapor.
use super::*;
use crate::rules::{date, devices, max, num, pct, verdict};
use crate::{s, t};
use std::fmt::Write;

pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o += "&amp;",
            '<' => o += "&lt;",
            '>' => o += "&gt;",
            '"' => o += "&quot;",
            '\'' => o += "&#39;",
            c if c.is_control() => o.push(' '),
            c => o.push(c),
        }
    }
    o
}

fn class(l: Level) -> &'static str {
    match l {
        Level::Problem => "p",
        Level::Warning => "w",
        Level::Unknown => "u",
        Level::Info => "i",
        Level::Good => "g",
    }
}

pub fn render(s: &Snapshot, f: &[Finding], samples: &[Sample], m: &Meta) -> String {
    let mut o = String::with_capacity(64 * 1024);
    let c = &s.computer;
    let (v, why) = verdict(f);
    let _ = write!(
        o,
        "<!doctype html><html lang={lang}><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>\
         <title>Check-up: {name}</title><style>{CSS}</style><main>\
         <header><div><h1>{name}</h1><p>{model}</p></div><p class=when>{mode}<br>{when}<br>{min}<br>PC Check-up {version}</p></header>\
         <section class=verdict><p class=big>{head}</p><h2>{vt}</h2>",
        name = esc(&c.name),
        model = esc(format!("{} {}, {}", c.maker, c.model, c.os).trim()),
        mode = m.mode,
        when = esc(&m.when),
        version = env!("CARGO_PKG_VERSION"),
        min = t!("{} dakika", "{} min", num(m.minutes, 0)),
        lang = s!("tr", "en"),
        head = headline(f),
        vt = verdict_title(v),
    );
    if why.is_empty() {
        let _ = write!(o, "<p>{}</p>", s!("Karar verecek kadar ölçüm alınamadı.", "Not enough could be measured to decide."));
    } else {
        o += "<ol>";
        for x in why.iter().take(8) {
            let _ = write!(o, "<li><b>{}</b>", esc(&x.title));
            if let Some(e) = x.evidence.first() {
                let _ = write!(o, "<span>{}</span>", esc(e));
            }
            o += "</li>";
        }
        o += "</ol>";
    }
    o += "</section>";

    charts(&mut o, samples);

    for a in Area::ALL {
        let list: Vec<_> = f.iter().filter(|x| x.area == a).collect();
        if list.is_empty() {
            continue;
        }
        let _ = write!(o, "<section><h2>{}</h2>", a.label());
        for x in list {
            let _ = write!(o, "<article class={}><span class=tag>{}</span><div><h3>{}</h3>", class(x.level), x.level.label(), esc(&x.title));
            if !x.evidence.is_empty() {
                o += "<ul>";
                for e in &x.evidence {
                    let _ = write!(o, "<li>{}</li>", esc(e));
                }
                o += "</ul>";
            }
            if let Some(t) = &x.fix {
                let _ = write!(o, "<p class=fix><b>{}</b> {}</p>", s!("Çözüm:", "Fix:"), esc(t));
            }
            o += "</div></article>";
        }
        o += "</section>";
    }
    tables(&mut o, s);
    let _ = write!(
        o,
        "<footer>{}</footer></main>",
        s!(
            "Bu program hiçbir ayarı değiştirmedi ve internete bağlanmadı. Raporda seri numaraları ve program adları bulunur; paylaşırken dikkat et.",
            "This program changed no settings and did not go online. The report contains serial numbers and program names; be careful when sharing it."
        )
    );
    let _ = write!(o, "<script>{JS}</script></html>");
    o
}

fn charts(o: &mut String, w: &[Sample]) {
    if w.len() < 10 {
        return;
    }
    let each = |g: fn(&Sample) -> Option<f64>| w.iter().map(g).collect::<Vec<_>>();
    let series: [(&str, Vec<Option<f64>>); 4] = [
        (s!("İşlemci", "CPU"), each(|x| x.cpu)),
        ("RAM", each(|x| x.ram_used_pct)),
        (s!("Disk (en meşgul)", "Disk (busiest)"), each(|x| max(x.disks.iter().map(|d| d.busy)))),
        (s!("Ekran kartı", "Graphics card"), each(|x| max(x.gpus.iter().map(|g| g.load)))),
    ];
    let _ = write!(
        o,
        "<section><h2>{}</h2><p class=note>{}</p><div class=charts>",
        s!("Ölçümler", "Measurements"),
        s!("Kullanım yüzdesi. Gri alan, programın bilgisayarı bilerek yorduğu test süresidir.", "Usage in percent. The gray area is the test period, when the program loads the computer on purpose.")
    );
    for (name, v) in &series {
        let known: Vec<f64> = v.iter().flatten().copied().collect();
        if known.is_empty() {
            let _ = write!(o, "<figure><figcaption>{name}<b>{}</b></figcaption></figure>", s!("okunamadı", "unreadable"));
            continue;
        }
        let mean = known.iter().sum::<f64>() / known.len() as f64;
        let _ = write!(
            o,
            "<figure data-v='{}' data-t='{}'><figcaption>{name}<b>{}</b></figcaption>\
             <svg viewBox='0 0 300 100' preserveAspectRatio=none role=img aria-label='{name}'>",
            v.iter().map(|x| x.map(|x| format!("{x:.0}")).unwrap_or_default()).collect::<Vec<_>>().join(","),
            w.iter().map(|x| esc(&x.clock)).collect::<Vec<_>>().join(","),
            t!("ortalama {}, en yüksek {}", "average {}, highest {}", pct(mean), pct(max(known.iter().copied()).unwrap_or(0.0))),
        );
        let n = (w.len() - 1) as f64;
        if let Some(a) = w.iter().position(|x| x.phase != Phase::Watch) {
            let b = w.iter().rposition(|x| x.phase != Phase::Watch).unwrap_or(a);
            let _ = write!(o, "<rect class=test x={:.1} y=0 width={:.1} height=100 />", a as f64 / n * 300.0, (b - a) as f64 / n * 300.0);
        }
        o.push_str("<path class=grid d='M0 .5H300M0 50H300M0 99.5H300'/><path class=line d='");
        // Uzun izlemelerde en çok 600 dilim çizilir; her dilimin en yükseği alınır ki sıçramalar kaybolmasın
        let step = v.len().div_ceil(600);
        let mut pen = false;
        for (i, ch) in v.chunks(step).enumerate() {
            match max(ch.iter().flatten().copied()) {
                Some(y) => {
                    let _ = write!(o, "{}{:.1} {:.1}", if pen { 'L' } else { 'M' }, (i * step) as f64 / n * 300.0, 100.0 - y.clamp(0.0, 100.0));
                    pen = true;
                }
                None => pen = false,
            }
        }
        o.push_str("'/></svg><i class=x></i><span class=tip></span></figure>");
    }
    o.push_str("</div></section>");
}

fn tables(o: &mut String, s: &Snapshot) {
    let row = |o: &mut String, cells: &[String]| {
        o.push_str("<tr>");
        for c in cells {
            let _ = write!(o, "<td>{}</td>", esc(c));
        }
        o.push_str("</tr>");
    };
    if !s.disks.is_empty() {
        o.push_str(s!(
            "<details><summary>Disk kimlikleri</summary><div class=scroll><table><tr><th>Model<th>Seri no<th>Firmware<th>Bağlantı<th>Boyut</tr>",
            "<details><summary>Disk details</summary><div class=scroll><table><tr><th>Model<th>Serial no.<th>Firmware<th>Connection<th>Size</tr>"
        ));
        for d in &s.disks {
            row(o, &[d.model.clone(), d.serial.clone(), d.firmware.clone(), d.bus.clone(), format!("{} GB", d.size_gb)]);
        }
        o.push_str("</table></div></details>");
    }
    if !s.devices.is_empty() {
        *o += &t!(
            "<details><summary>Tüm aygıtlar ({})</summary><div class=scroll><table><tr><th>Aygıt<th>Tür<th>Driver sürümü<th>Tarih<th>Sağlayan<th>Hata kodu</tr>",
            "<details><summary>All devices ({})</summary><div class=scroll><table><tr><th>Device<th>Type<th>Driver version<th>Date<th>Provider<th>Error code</tr>",
            s.devices.len()
        );
        let mut v: Vec<_> = s.devices.iter().collect();
        v.sort_by_key(|d| (d.error_code == 0, d.class.clone(), d.name.clone()));
        for d in v {
            let x = d.driver.clone().unwrap_or_default();
            let name = if d.name.is_empty() { d.id.clone() } else { d.name.clone() };
            let kind = if d.class.is_empty() && d.error_code == 0 { String::new() } else if d.class.is_empty() { devices::classify(d).label().to_string() } else { d.class.clone() };
            row(o, &[name, kind, x.version, x.date.map(date).unwrap_or_default(), x.provider, if d.error_code == 0 { String::new() } else { d.error_code.to_string() }]);
        }
        o.push_str("</table></div></details>");
    }
    if !s.startup.is_empty() {
        o.push_str(s!(
            "<details><summary>Açılışta başlayan programlar</summary><div class=scroll><table><tr><th>Ad<th>Komut</tr>",
            "<details><summary>Programs that start with Windows</summary><div class=scroll><table><tr><th>Name<th>Command</tr>"
        ));
        for i in &s.startup {
            row(o, &[i.name.clone(), i.command.clone()]);
        }
        o.push_str("</table></div></details>");
    }
}

const CSS: &str = "
:root{color-scheme:light dark;--page:#f9f9f9;--card:#fff;--ink:#191919;--ink2:#666;--rule:#e7e7e7;--test:#efefef;--line:#257de0;--p:#dc3c3d;--w:#fbb315;--g:#0aac23;--i:#257de0;--u:#8a8a8a}
@media(prefers-color-scheme:dark){:root{--page:#0b0b0b;--card:#191919;--ink:#efefef;--ink2:#9c9c9c;--rule:#303030;--test:#2a2a2a;--line:#338ced;--i:#338ced}}
*{box-sizing:border-box}body{margin:0;background:var(--page);color:var(--ink);font:16px/1.5 'Segoe UI Variable Text','Segoe UI',system-ui,sans-serif}
main{max-width:920px;margin:0 auto;padding:40px 24px 64px}
header{display:flex;justify-content:space-between;gap:24px;align-items:flex-start;padding-bottom:20px;border-bottom:2px solid var(--ink)}
h1{font-size:28px;line-height:1.2;margin:0;overflow-wrap:anywhere}header p{margin:4px 0 0;color:var(--ink2)}.when{text-align:right;white-space:nowrap;font-size:14px}
h2{font-size:20px;margin:0 0 12px}h3{font-size:16px;font-weight:600;margin:0}section{margin-top:40px}
.verdict{margin-top:28px}.big{font-size:40px;line-height:1.15;font-weight:600;margin:0 0 20px;letter-spacing:-.01em}
.verdict ol{margin:0;padding:0;list-style:none;counter-reset:n}.verdict li{counter-increment:n;display:grid;grid-template-columns:32px 1fr;padding:10px 0;border-top:1px solid var(--rule)}
.verdict li:before{content:counter(n);color:var(--ink2);font-variant-numeric:tabular-nums}.verdict li span{grid-column:2;color:var(--ink2);font-size:14px;overflow-wrap:anywhere}
article{display:grid;grid-template-columns:112px 1fr;gap:16px;padding:14px 0;border-top:1px solid var(--rule);break-inside:avoid}article>div{min-width:0}
.tag{font-size:13px;font-weight:600;display:flex;gap:8px;align-items:baseline}.tag:before{content:'';width:10px;height:10px;flex:none;background:var(--c)}
.p{--c:var(--p)}.w{--c:var(--w)}.g{--c:var(--g)}.i{--c:var(--i)}.u{--c:var(--u)}.g .tag:before,.i .tag:before{border-radius:50%}.u .tag:before{background:none;border:2px solid var(--c)}
article ul{margin:4px 0 0;padding:0;list-style:none;color:var(--ink2);font-size:14px;overflow-wrap:anywhere}.fix{margin:8px 0 0;max-width:68ch}
.note{color:var(--ink2);font-size:14px;margin:-6px 0 14px}.charts{display:grid;grid-template-columns:1fr 1fr;gap:24px}
figure{margin:0;position:relative}figcaption{display:flex;justify-content:space-between;gap:8px;font-size:14px;margin-bottom:6px}figcaption b{font-weight:400;color:var(--ink2)}
svg{display:block;width:100%;height:110px}.line{fill:none;stroke:var(--line);stroke-width:2;vector-effect:non-scaling-stroke;stroke-linejoin:round}.grid{stroke:var(--rule);vector-effect:non-scaling-stroke;fill:none}.test{fill:var(--test)}
.x{position:absolute;bottom:0;height:110px;width:1px;background:var(--ink2);display:none;pointer-events:none}.tip{position:absolute;top:26px;background:var(--ink);color:var(--card);font-size:13px;padding:3px 8px;border-radius:4px;display:none;white-space:nowrap;pointer-events:none}
details{margin-top:16px;border-top:1px solid var(--rule);padding-top:12px}summary{cursor:pointer;font-weight:600}section+details{margin-top:40px}.scroll{overflow-x:auto}
table{border-collapse:collapse;font-size:13px;margin-top:10px;width:100%}th,td{text-align:left;padding:6px 12px 6px 0;border-bottom:1px solid var(--rule);vertical-align:top}th{color:var(--ink2);font-weight:600;white-space:nowrap}td{overflow-wrap:anywhere;min-width:70px}
footer{margin-top:48px;color:var(--ink2);font-size:14px}
@media(max-width:640px){main{padding:24px 16px}header{flex-direction:column}.when{text-align:left}.charts{grid-template-columns:1fr}article{grid-template-columns:1fr;gap:4px}.big{font-size:32px}}
@media print{:root{--page:#fff;--card:#fff;--ink:#000;--ink2:#444}.tag:before,.test{print-color-adjust:exact;-webkit-print-color-adjust:exact}main{padding:0;max-width:none}}
";

const JS: &str = "
document.querySelectorAll('figure[data-v]').forEach(f=>{const v=f.dataset.v.split(','),t=f.dataset.t.split(','),x=f.querySelector('.x'),p=f.querySelector('.tip'),s=f.querySelector('svg');
s.addEventListener('pointermove',e=>{const r=s.getBoundingClientRect(),i=Math.max(0,Math.min(v.length-1,Math.round((e.clientX-r.left)/r.width*(v.length-1)))),l=i/(v.length-1)*r.width;
x.style.display=p.style.display='block';x.style.left=l+'px';p.textContent=(v[i]===''?'?':document.documentElement.lang=='en'?v[i]+'%':'%'+v[i])+'  '+t[i];p.style.left=Math.min(l+8,r.width-p.offsetWidth)+'px'});
s.addEventListener('pointerleave',()=>{x.style.display=p.style.display='none'})});
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aygit_adi_html_calistiramaz() {
        let mut s = Snapshot::default();
        s.computer.name = "<script>alert(1)</script>".into();
        s.devices.push(Device { name: "'><img src=x onerror=1>".into(), error_code: 28, ..Default::default() });
        let f = crate::rules::run(&s, &[]);
        let h = render(&s, &f, &[], &Meta { mode: "Test", when: "x".into(), minutes: 1.0 });
        assert!(!h.contains("<script>alert") && !h.contains("<img"));
    }

    #[test]
    fn grafik_eksik_olcumde_cizgiyi_keser() {
        let w: Vec<Sample> = (0..20).map(|i| Sample { cpu: (i != 10).then_some(50.0), ..Default::default() }).collect();
        let mut o = String::new();
        charts(&mut o, &w);
        let line = o.split("class=line d='").nth(1).unwrap().split('\'').next().unwrap();
        assert_eq!(line.matches('M').count(), 2);
        assert!(o.contains("okunamadı")); // Diğer üç ölçüm hiç yok
    }
}
