// Накопительный журнал статистики: по каждой сессии хранится её вклад во все
// измерения статистики. Переживает удаление файла сессии — вклад остаётся.
//
// Ключ записи — id сессии (UUID из имени файла, см. stats::session_id), поэтому
// запись обновляется (insert), а не добавляется: повторный скан и продолжение
// сессии не удваивают суммы.

use crate::stats::Agg;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub type Ledger = BTreeMap<String, Agg>;

/// Версия схемы журнала. Неизвестная версия — журнал игнорируется (начинаем
/// заново), чтобы старый формат не превратился в битые суммы.
const LEDGER_VERSION: u32 = 1;

#[derive(Serialize)]
struct OutFile<'a> {
    version: u32,
    entries: &'a Ledger,
}

#[derive(Deserialize)]
struct InFile {
    version: u32,
    entries: Ledger,
}

/// Путь к журналу: `<config_dir>/PiTrayMonitor/stats-ledger.json` — рядом с
/// settings.json, через тот же `dirs::config_dir()`.
pub fn path() -> Option<PathBuf> {
    let mut p = dirs::config_dir()?;
    p.push("PiTrayMonitor");
    let _ = std::fs::create_dir_all(&p);
    p.push("stats-ledger.json");
    Some(p)
}

/// Загрузить журнал из конкретного файла. Файла нет / битый JSON / чужая
/// версия — пустой журнал, без падения (как `settings::load_from`).
pub fn load_from(p: &Path) -> Ledger {
    let bytes = match std::fs::read(p) {
        Ok(b) => b,
        Err(_) => return Ledger::new(),
    };
    match serde_json::from_slice::<InFile>(&bytes) {
        Ok(f) if f.version == LEDGER_VERSION => f.entries,
        Ok(f) => {
            eprintln!(
                "pi-tray: журнал {} версии {} — игнорирую, начинаю заново",
                p.display(),
                f.version
            );
            Ledger::new()
        }
        Err(e) => {
            eprintln!(
                "pi-tray: битый журнал {}: {e} — начинаю заново",
                p.display()
            );
            Ledger::new()
        }
    }
}

/// Сохранить журнал (best-effort: ошибки записи не роняют приложение).
pub fn save_to(ledger: &Ledger, p: &Path) {
    let out = OutFile {
        version: LEDGER_VERSION,
        entries: ledger,
    };
    if let Ok(bytes) = serde_json::to_vec(&out) {
        let _ = std::fs::write(p, bytes);
    }
}

/// Удалить файл журнала — сброс накопленной истории.
pub fn clear_at(p: &Path) {
    let _ = std::fs::remove_file(p);
}
