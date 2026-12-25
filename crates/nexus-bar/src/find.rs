//! Documents by what is written in them, asked to the index that Windows already keeps.

use crate::tasks::text;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Storage::EnhancedStorage::PKEY_Search_Contents;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Search::Common::{COP_WORD_STARTSWITH, CT_AND_CONDITION};
use windows::Win32::System::Search::{
    CONDITION_CREATION_DEFAULT, ConditionFactory, ICondition, IConditionFactory2,
};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_Profile, IEnumShellItems, ISearchFolderItemFactory, IShellItem,
    IShellItemArray, KF_FLAG_DEFAULT, SHCreateShellItemArrayFromShellItem, SHGetKnownFolderItem,
    SIGDN_FILESYSPATH, SearchFolderItemFactory,
};
use windows::core::HSTRING;

const MOST: usize = 40;
/// It reads for this long at most.
const TIME: Duration = Duration::from_millis(1200);

/// The paths of the documents with all these words. It blocks. A new search stops the one before,
/// which returns nothing.
pub fn inside(words: &str) -> Vec<String> {
    static LAST: AtomicU32 = AtomicU32::new(0);
    let turn = LAST.fetch_add(1, Ordering::Relaxed) + 1;
    let words: Vec<&str> = words.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let stop = || LAST.load(Ordering::Relaxed) != turn;
    let mut paths = search(&words, stop).unwrap_or_else(|e| {
        tracing::warn!("search in the documents: {e}");
        Vec::new()
    });
    if stop() {
        paths.clear();
    }
    paths
}

fn search(words: &[&str], stop: impl Fn() -> bool) -> windows::core::Result<Vec<String>> {
    let start = Instant::now();
    let mut found = Vec::new();
    // SAFETY: the pointers live for the whole call; what Windows returns frees itself, and `text`
    // frees the names.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let home: IShellItem = SHGetKnownFolderItem(&FOLDERID_Profile, KF_FLAG_DEFAULT, None)?;
        let home: IShellItemArray = SHCreateShellItemArrayFromShellItem(&home)?;
        let make: IConditionFactory2 =
            CoCreateInstance(&ConditionFactory, None, CLSCTX_INPROC_SERVER)?;
        let each = words.iter().map(|word| {
            make.CreateStringLeaf::<_, _, ICondition>(
                &PKEY_Search_Contents,
                COP_WORD_STARTSWITH,
                &HSTRING::from(*word),
                None,
                CONDITION_CREATION_DEFAULT,
            )
            .map(Some)
        });
        let each = each.collect::<windows::core::Result<Vec<_>>>()?;
        let all: ICondition =
            make.CreateCompoundFromArray(CT_AND_CONDITION, &each, CONDITION_CREATION_DEFAULT)?;
        let folder: ISearchFolderItemFactory =
            CoCreateInstance(&SearchFolderItemFactory, None, CLSCTX_INPROC_SERVER)?;
        folder.SetScope(&home)?;
        folder.SetCondition(&all)?;
        let folder: IShellItem = folder.GetShellItem()?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        while found.len() < MOST && start.elapsed() < TIME && !stop() {
            let mut some = [const { None }; 4];
            let mut count = 0;
            let _ = items.Next(&mut some, Some(&mut count));
            if count == 0 {
                break;
            }
            for item in some.into_iter().flatten() {
                let path = item.GetDisplayName(SIGDN_FILESYSPATH).ok();
                found.extend(path.and_then(|p| text(p)));
            }
        }
    }
    found.truncate(MOST);
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The index may be off: it only has to answer without failing.
    #[test]
    fn windows_answers() {
        assert!(search(&["a", "b"], || false).is_ok());
        assert!(inside("  ").is_empty());
    }
}
