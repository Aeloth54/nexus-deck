//! The fonts installed on the PC, with the names web pages know them by.

use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection,
};
use windows::core::{BOOL, Result, w};

/// In alphabetical order; empty if Windows doesn't say.
pub fn families() -> Vec<String> {
    let mut all = read().unwrap_or_default();
    all.sort_by_key(|name| name.to_lowercase());
    all.dedup();
    all
}

fn read() -> Result<Vec<String>> {
    // SAFETY: plain creation of the shared factory, released by its owner.
    let factory: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
    let mut fonts: Option<IDWriteFontCollection> = None;
    // SAFETY: the destination lives as long as the call.
    unsafe { factory.GetSystemFontCollection(&mut fonts, false)? };
    let Some(fonts) = fonts else {
        return Ok(Vec::new());
    };
    // SAFETY: the collection is alive.
    let count = unsafe { fonts.GetFontFamilyCount() };
    Ok((0..count)
        .filter_map(|i| name(&fonts, i).ok())
        .filter(|name| !name.is_empty())
        .collect())
}

fn name(fonts: &IDWriteFontCollection, index: u32) -> Result<String> {
    // SAFETY: the index is one of the collection's, and each destination lives as long as its call;
    // the text has room for the zero at the end.
    unsafe {
        let names = fonts.GetFontFamily(index)?.GetFamilyNames()?;
        let (mut at, mut found) = (0, BOOL(0));
        names.FindLocaleName(w!("en-us"), &mut at, &mut found)?;
        if !found.as_bool() {
            at = 0;
        }
        let mut text = vec![0; names.GetStringLength(at)? as usize + 1];
        names.GetString(at, &mut text)?;
        text.pop();
        Ok(String::from_utf16_lossy(&text))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn windows_has_its_own_fonts() {
        let all = super::families();
        assert!(all.iter().any(|name| name == "Segoe UI"), "{all:?}");
    }
}
