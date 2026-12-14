//! Liest Infos direkt aus Windows-.exe-Dateien: Produktname und Icon.

use std::path::{Path, PathBuf};

fn with_resources<T>(exe: &Path, f: impl FnOnce(pelite::resources::Resources) -> Option<T>) -> Option<T> {
    // Riesige Spiel-Binaries nicht komplett einlesen – Ressourcen brauchen aber die Datei.
    // Bis 512 MB ist das unkritisch und nur einmal pro Installation nötig.
    let meta = exe.metadata().ok()?;
    if meta.len() > 512 * 1024 * 1024 {
        return None;
    }
    let bytes = std::fs::read(exe).ok()?;
    let file = pelite::PeFile::from_bytes(&bytes).ok()?;
    let resources = file.resources().ok()?;
    f(resources)
}

/// "ProductName" bzw. "FileDescription" aus den Versionsinfos.
pub fn product_name(exe: &Path) -> Option<String> {
    with_resources(exe, |res| {
        let info = res.version_info().ok()?;
        let lang = *info.translation().first()?;
        ["ProductName", "FileDescription"]
            .iter()
            .filter_map(|key| info.value(lang, key))
            .map(|v| v.trim().trim_end_matches('\0').trim().to_string())
            .find(|v| !v.is_empty() && v.len() < 80)
    })
}

/// Speichert das größte Icon der .exe. PNG-Icons (modern, 256px) werden als
/// .png abgelegt, ältere als .ico – beides können KDE und GNOME anzeigen.
pub fn extract_icon(exe: &Path, target_stem: &Path) -> Option<PathBuf> {
    with_resources(exe, |res| {
        let (_, group) = res.icons().flatten().next()?;
        let size = |w: u8| if w == 0 { 256u32 } else { w as u32 };
        let best = group
            .entries()
            .iter()
            .max_by_key(|e| (size(e.bWidth), e.wBitCount))?;
        let data = group.image(best.nId).ok()?;

        if let Some(dir) = target_stem.parent() {
            std::fs::create_dir_all(dir).ok()?;
        }
        if data.starts_with(b"\x89PNG") {
            let path = target_stem.with_extension("png");
            std::fs::write(&path, data).ok()?;
            Some(path)
        } else {
            let mut ico = Vec::new();
            group.write(&mut ico).ok()?;
            let path = target_stem.with_extension("ico");
            std::fs::write(&path, ico).ok()?;
            Some(path)
        }
    })
}
