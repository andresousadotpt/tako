use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Earlier,
    Later,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Before,
    After,
}

pub fn side_it_lands_on(order: &[PathBuf], moved: &Path, target: &Path) -> Option<Side> {
    let (from, to) = (place_of(order, moved)?, place_of(order, target)?);
    match from.cmp(&to) {
        std::cmp::Ordering::Less => Some(Side::After),
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Greater => Some(Side::Before),
    }
}

pub fn dropped_on(order: &[PathBuf], moved: &Path, target: &Path) -> Option<Vec<PathBuf>> {
    let (from, to) = (place_of(order, moved)?, place_of(order, target)?);
    if from == to {
        return None;
    }
    let mut order = order.to_vec();
    let moved = order.remove(from);
    order.insert(to, moved);
    Some(order)
}

pub fn one_place(order: &[PathBuf], moved: &Path, direction: Direction) -> Option<Vec<PathBuf>> {
    let from = place_of(order, moved)?;
    let to = match direction {
        Direction::Earlier => from.checked_sub(1)?,
        Direction::Later => from + 1,
    };
    dropped_on(order, moved, order.get(to)?)
}

fn place_of(order: &[PathBuf], wanted: &Path) -> Option<usize> {
    order.iter().position(|listed| listed == wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(names: [&str; 3]) -> Vec<PathBuf> {
        names.map(PathBuf::from).to_vec()
    }

    fn drop_on(moved: &str, target: &str) -> Option<Vec<PathBuf>> {
        let start = order(["api", "sync", "web"]);
        dropped_on(&start, Path::new(moved), Path::new(target))
    }

    #[test]
    fn a_dropped_repo_takes_the_place_of_the_one_under_it() {
        assert_eq!(drop_on("web", "sync"), Some(order(["api", "web", "sync"])));
        assert_eq!(drop_on("web", "api"), Some(order(["web", "api", "sync"])));
        assert_eq!(drop_on("api", "web"), Some(order(["sync", "web", "api"])));
        assert_eq!(drop_on("sync", "sync"), None);
        assert_eq!(drop_on("gone", "sync"), None);
    }

    #[test]
    fn the_line_shows_on_the_side_it_lands_on() {
        let start = order(["api", "sync", "web"]);
        let side = |moved: &str, target: &str| {
            side_it_lands_on(&start, Path::new(moved), Path::new(target))
        };
        assert_eq!(side("web", "sync"), Some(Side::Before));
        assert_eq!(side("api", "sync"), Some(Side::After));
        assert_eq!(side("sync", "sync"), None);
    }

    #[test]
    fn a_key_moves_a_repo_one_place_and_stops_at_the_ends() {
        let start = order(["api", "sync", "web"]);
        let earlier = |moved: &str| one_place(&start, Path::new(moved), Direction::Earlier);
        let later = |moved: &str| one_place(&start, Path::new(moved), Direction::Later);
        assert_eq!(earlier("web"), Some(order(["api", "web", "sync"])));
        assert_eq!(later("api"), Some(order(["sync", "api", "web"])));
        assert_eq!((earlier("api"), later("web")), (None, None));
    }
}
