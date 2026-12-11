//! Espacio libre en disco: la guarda de lo que no tiene un tope fijo (overlays personalizados, sus archivos y su
//! estado). En vez de un número arbitrario («50 MB»), se escribe mientras quede un margen libre en el disco
//! ([`RESERVE_BYTES`]): así un paquete enorme o un overlay que guarda sin parar nunca llenan el disco del equipo.

use std::path::Path;

use crate::error::{AppError, Result};

/// Espacio que se deja siempre libre en el disco de destino.
pub const RESERVE_BYTES: u64 = 512 * 1024 * 1024;

/// Bytes libres para este usuario en el disco de `path` (o de su carpeta existente más cercana). `None` si el sistema
/// no lo dice: entonces no se limita nada (mejor que bloquear por no saber).
pub fn available(path: &Path) -> Option<u64> {
    let mut p = path;
    // La carpeta de destino puede no existir todavía: se mira la primera que sí exista.
    while !p.exists() {
        p = p.parent()?;
    }
    imp::available(p)
}

/// Lo que se puede escribir en el disco de `path` sin bajar del margen. `None` = sin límite conocido.
pub fn budget(path: &Path) -> Option<u64> {
    available(path).map(|free| free.saturating_sub(RESERVE_BYTES))
}

/// Error si escribir `bytes` más en el disco de `path` dejaría menos del margen libre.
pub fn ensure_room(path: &Path, bytes: u64) -> Result<()> {
    match budget(path) {
        Some(room) if bytes > room => Err(full(room)),
        _ => Ok(()),
    }
}

/// Error de disco lleno (`room` = lo que quedaba por escribir).
pub fn full(room: u64) -> AppError {
    let mb = (RESERVE_BYTES / (1024 * 1024)).to_string();
    AppError::coded("disk.full", format!("no queda espacio en el disco (se dejan libres {mb} MB; quedaban {} MB)", room / (1024 * 1024)))
        .with("reserve", mb)
}

#[cfg(windows)]
mod imp {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    pub fn available(path: &Path) -> Option<u64> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let mut free: u64 = 0;
        // SAFETY: `wide` termina en 0 y vive durante la llamada; los punteros de salida son válidos o nulos.
        let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
        (ok != 0).then_some(free)
    }
}

#[cfg(unix)]
mod imp {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    pub fn available(path: &Path) -> Option<u64> {
        let c = CString::new(path.as_os_str().as_bytes()).ok()?;
        // SAFETY: `c` es una cadena C válida y `stat` es memoria propia que `statvfs` rellena.
        let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c.as_ptr(), &mut stat) } != 0 {
            return None;
        }
        #[allow(clippy::unnecessary_cast)]
        Some((stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
    }
}

#[cfg(not(any(windows, unix)))]
mod imp {
    pub fn available(_path: &std::path::Path) -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_free_space_of_an_existing_or_future_folder_is_known() {
        let dir = tempfile::tempdir().expect("tmp");
        let here = available(dir.path()).expect("el sistema informa del espacio libre");
        assert!(here > 0);
        // Una carpeta que aún no existe se mide por la existente más cercana.
        assert_eq!(available(&dir.path().join("a/b/c")).map(|_| ()), Some(()));
    }

    #[test]
    fn writing_more_than_the_disk_holds_is_refused() {
        let dir = tempfile::tempdir().expect("tmp");
        assert!(ensure_room(dir.path(), 1).is_ok());
        match ensure_room(dir.path(), u64::MAX) {
            Err(AppError::Coded { code, .. }) => assert_eq!(code, "disk.full"),
            other => panic!("se esperaba disk.full: {other:?}"),
        }
    }
}
