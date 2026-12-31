//! What the targets of whole files share: a file that reads rightly, changed in some places. Random
//! bytes alone seldom get past a file's first bytes, so the readers behind them would go untried.

/// The most places of a file that one input changes.
const MOST_CHANGES: usize = 64;

/// The bytes to read for `data`: where its first byte numbers one of `files`, that file with a byte
/// changed for every four that follow, three for the place and one for the change, and cut there
/// where the change is none; else `data` as it is.
pub fn input(files: &[Vec<u8>], data: &[u8]) -> Vec<u8> {
    let Some((file, changes)) = data
        .split_first()
        .and_then(|(&first, changes)| Some((files.get(usize::from(first))?, changes)))
    else {
        return data.to_vec();
    };
    let mut file = file.clone();
    for &[high, middle, low, change] in changes.as_chunks::<4>().0.iter().take(MOST_CHANGES) {
        let place = u32::from_be_bytes([0, high, middle, low]) as usize % file.len().max(1);
        match (change, file.get_mut(place)) {
            (0, _) => file.truncate(place),
            (_, Some(byte)) => *byte ^= change,
            _ => {}
        }
    }
    file
}
