// SPDX-License-Identifier: LGPL-3.0-or-later
//! Surface damage compares consecutive frames in buffer coordinates.

/// The smallest rectangle containing all changes between two complete ARGB8888
/// buffers of the same size, or no damage if every pixel is the same.
pub(crate) fn changed(old: &[u8], new: &[u8], width: u16) -> Option<[u16; 4]> {
    if old == new {
        return None;
    }

    let stride = usize::from(width) * 4;
    let (mut left, mut right) = (usize::from(width), 0);
    let mut vertical = None;
    for (y, (old, new)) in old
        .chunks_exact(stride)
        .zip(new.chunks_exact(stride))
        .enumerate()
    {
        if old == new {
            continue;
        }
        vertical = Some((vertical.map_or(y, |(first, _)| first), y + 1));
        let old = old.as_chunks::<4>().0;
        let new = new.as_chunks::<4>().0;
        if let Some(x) = old[..left]
            .iter()
            .zip(&new[..left])
            .position(|(a, b)| a != b)
        {
            left = x;
        }
        if let Some(x) = old[right..]
            .iter()
            .zip(&new[right..])
            .rposition(|(a, b)| a != b)
        {
            right += x + 1;
        }
    }

    vertical.map(|(top, bottom)| {
        [
            left as u16,
            top as u16,
            (right - left) as u16,
            (bottom - top) as u16,
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_bounds_of_changed_pixels_across_sparse_rows() {
        let old = [0; 8 * 5 * 4];
        let mut new = old;
        assert_eq!(changed(&old, &new, 8), None);
        new[(8 + 5) * 4 + 3] = 192;
        assert_eq!(changed(&old, &new, 8), Some([5, 1, 1, 1]));
        new[(3 * 8 + 2) * 4 + 1] = 37;
        assert_eq!(changed(&old, &new, 8), Some([2, 1, 4, 3]));
        new[0] = 128;
        *new.last_mut().unwrap() = 63;
        assert_eq!(changed(&old, &new, 8), Some([0, 0, 8, 5]));
    }

    #[test]
    fn moving_on_from_an_alternated_buffer_also_damages_the_erased_pixel() {
        let mut older_slot = [0; 4 * 3 * 4];
        let mut committed_slot = older_slot;
        let mut next = older_slot;
        committed_slot[(4 + 1) * 4..][..4].fill(200);
        next[(4 + 2) * 4..][..4].fill(200);

        let [x, y, w, h] = changed(&committed_slot, &next, 4).unwrap();
        assert_eq!([x, y, w, h], [1, 1, 2, 1]);
        // A compositor keeping the previous frame only updates the damage.
        let mut composed = committed_slot;
        for row in usize::from(y)..usize::from(y + h) {
            let from = (row * 4 + usize::from(x)) * 4;
            let to = from + usize::from(w) * 4;
            composed[from..to].copy_from_slice(&next[from..to]);
        }
        older_slot.copy_from_slice(&next);
        assert_eq!(composed, older_slot);
    }
}
