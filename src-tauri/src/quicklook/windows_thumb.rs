//! Shell thumbnail extraction for video files. Uses the Windows thumbnail
//! provider (IShellItemImageFactory) so installed codecs can decode a frame.
//! When no codec or thumbnail handler exists, the preview just omits the frame.
//!
//! Extraction runs on its own single-threaded apartment: blocking worker
//! threads may already have COM initialized in another model, and the shell
//! thumbnail handlers expect an STA.

use std::path::Path;

#[cfg(target_os = "windows")]
pub fn thumbnail(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let owned = path.to_path_buf();
    std::thread::Builder::new()
        .name("lumen-video-thumbnail".into())
        .spawn(move || extract(&owned))
        .ok()?
        .join()
        .ok()?
}

#[cfg(target_os = "windows")]
fn extract(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, IBindCtx, COINIT, COINIT_APARTMENTTHREADED,
        COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
        SIIGBF_THUMBNAILONLY,
    };

    // `fs::canonicalize` returns extended-length paths (`\\?\C:\...`). The
    // shell item parser expects the normal form, so strip that prefix first.
    let raw = path.as_os_str().to_string_lossy();
    let normalized: std::borrow::Cow<'_, str> =
        if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{rest}").into()
        } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
            rest.to_string().into()
        } else {
            raw
        };
    let wide: Vec<u16> = normalized.encode_utf16().chain(std::iter::once(0)).collect();

    unsafe {
        let init = CoInitializeEx(
            None,
            COINIT(COINIT_APARTMENTTHREADED.0 | COINIT_DISABLE_OLE1DDE.0),
        );
        let should_uninitialize = init.is_ok();

        let result = (|| {
            let factory: IShellItemImageFactory =
                SHCreateItemFromParsingName::<PCWSTR, Option<&IBindCtx>, IShellItemImageFactory>(
                    PCWSTR(wide.as_ptr()),
                    None,
                )
                .ok()?;
            let bitmap = factory
                .GetImage(
                    SIZE { cx: 640, cy: 360 },
                    SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK,
                )
                .ok()?;
            crate::system::take_hbitmap_rgba(bitmap.0)
        })();

        if should_uninitialize {
            CoUninitialize();
        }
        result
    }
}

#[cfg(not(target_os = "windows"))]
pub fn thumbnail(_path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    None
}
