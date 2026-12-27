//! WMI sorguları. Bozuk WMI sonsuza dek bekletebilir; her iş kendi iş parçacığında ve süreli çalışır.
use crate::t;
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::Duration;
use wmi::{Variant, WMIConnection};

pub struct Row(HashMap<String, Variant>);

impl Row {
    /// Alan adlarının yazımı Windows sürümüne göre değişebilir (DeviceID / DeviceId)
    fn new(m: HashMap<String, Variant>) -> Self {
        Row(m.into_iter().map(|(k, v)| (k.to_ascii_lowercase(), v)).collect())
    }
    fn get(&self, k: &str) -> Option<&Variant> {
        self.0.get(&k.to_ascii_lowercase())
    }
    pub fn str(&self, k: &str) -> String {
        match self.get(k) {
            Some(Variant::String(s)) => s.trim().to_string(),
            _ => String::new(),
        }
    }
    pub fn num(&self, k: &str) -> Option<u64> {
        num(self.get(k)?)
    }
    pub fn strs(&self, k: &str) -> Vec<String> {
        match self.get(k) {
            Some(Variant::Array(v)) => v.iter().filter_map(|x| if let Variant::String(s) = x { Some(s.clone()) } else { None }).collect(),
            _ => vec![],
        }
    }
    pub fn nums(&self, k: &str) -> Vec<u64> {
        match self.get(k) {
            Some(Variant::Array(v)) => v.iter().filter_map(num).collect(),
            _ => vec![],
        }
    }
}

fn num(v: &Variant) -> Option<u64> {
    Some(match v {
        Variant::UI1(x) => *x as u64,
        Variant::UI2(x) => *x as u64,
        Variant::UI4(x) => *x as u64,
        Variant::UI8(x) => *x,
        Variant::I1(x) => u64::try_from(*x).ok()?,
        Variant::I2(x) => u64::try_from(*x).ok()?,
        Variant::I4(x) => u64::try_from(*x).ok()?,
        Variant::I8(x) => u64::try_from(*x).ok()?,
        // 64 bit sayılar WMI'da metin olarak gelir
        Variant::String(s) => s.trim().parse().ok()?,
        _ => return None,
    })
}

pub struct Wmi(WMIConnection);

impl Wmi {
    pub fn query(&self, q: &str) -> Result<Vec<Row>, String> {
        self.0.raw_query::<HashMap<String, Variant>>(q).map(|v| v.into_iter().map(Row::new).collect()).map_err(|e| e.to_string())
    }
    /// Hata önemsizse: boş liste
    pub fn rows(&self, q: &str) -> Vec<Row> {
        self.query(q).unwrap_or_default()
    }
}

pub struct Job<T> {
    rx: mpsc::Receiver<Result<T, String>>,
    what: &'static str,
}

/// `f`'yi verilen WMI alanına bağlı olarak arka planda başlatır.
pub fn start<T: Send + 'static>(what: &'static str, ns: &'static str, f: impl FnOnce(&Wmi) -> Result<T, String> + Send + 'static) -> Job<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let r = WMIConnection::with_namespace_path(ns).map_err(|e| e.to_string()).and_then(|c| f(&Wmi(c)));
        let _ = tx.send(r);
    });
    Job { rx, what }
}

impl<T> Job<T> {
    pub fn wait(self, unread: &mut Vec<String>) -> Option<T> {
        match self.rx.recv_timeout(Duration::from_secs(90)) {
            Ok(Ok(v)) => Some(v),
            Ok(Err(e)) => {
                unread.push(t!("{} okunamadı: {e}", "{} could not be read: {e}", self.what));
                None
            }
            Err(_) => {
                unread.push(t!("{} okunamadı: Windows 90 saniyede cevap vermedi", "{} could not be read: Windows did not respond within 90 seconds", self.what));
                None
            }
        }
    }
}
