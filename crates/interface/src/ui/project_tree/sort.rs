//! Order the visible project rows while keeping each folder beside its contents.
//!
//! In: rows and directories. Out: the same rows in the selected sibling order.
use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    path::PathBuf,
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Order {
    #[default]
    Alphabetical,
    Modified,
}

pub(super) struct Sort {
    pub order: Order,
    pub folders_first: bool,
    pub reverse: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Self {
            order: Order::default(),
            folders_first: true,
            reverse: false,
        }
    }
}

impl Sort {
    pub fn order(&self, rows: &mut [(&PathBuf, bool)], dirs: &HashSet<PathBuf>) {
        let times: HashMap<_, _> = if self.order == Order::Modified {
            rows.iter()
                .map(|(p, _)| (*p, p.metadata().and_then(|m| m.modified()).ok()))
                .collect()
        } else {
            HashMap::new()
        };
        rows.sort_by(|(a, _), (b, _)| {
            let mut left: Vec<_> = a.ancestors().collect();
            let mut right: Vec<_> = b.ancestors().collect();
            left.reverse();
            right.reverse();
            for (a, b) in left.iter().zip(&right) {
                if a == b {
                    continue;
                }
                let folder = dirs.contains(*b).cmp(&dirs.contains(*a));
                if self.folders_first && folder != Ordering::Equal {
                    return folder;
                }
                let modified = if self.order == Order::Modified {
                    times
                        .get(&a.to_path_buf())
                        .cmp(&times.get(&b.to_path_buf()))
                        .reverse()
                } else {
                    Ordering::Equal
                };
                let order = modified
                    .then_with(|| a.file_name().cmp(&b.file_name()))
                    .then_with(|| a.cmp(b));
                return if self.reverse { order.reverse() } else { order };
            }
            left.len().cmp(&right.len())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_and_children_stay_together_in_reverse_order() {
        let paths = ["root/a", "root/a/z", "root/b", "root/c"].map(std::path::PathBuf::from);
        let dirs = std::collections::HashSet::from([paths[0].clone(), paths[2].clone()]);
        let mut rows: Vec<_> = paths.iter().map(|p| (p, false)).collect();
        Sort {
            reverse: true,
            ..Default::default()
        }
        .order(&mut rows, &dirs);
        assert_eq!(
            rows.iter().map(|r| r.0).collect::<Vec<_>>(),
            [&paths[2], &paths[0], &paths[1], &paths[3]]
        );
    }
}
