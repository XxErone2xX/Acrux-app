use serde::{Deserialize, Serialize};
use std::ops::Range;

// Pixels in the native capture. Never scale edge cells to fill the viewport.
pub(crate) const MINOR_PX: usize = 16;
pub(crate) const MAJOR_PX: usize = 8 * MINOR_PX;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
pub(crate) struct Tile {
    pub major: usize,
    pub minor: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct Grid {
    pub width: usize,
    pub height: usize,
}

impl Grid {
    pub fn at(self, x: usize, y: usize) -> Option<Tile> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let columns = self.width.div_ceil(MAJOR_PX);
        Some(Tile {
            major: (y / MAJOR_PX) * columns + x / MAJOR_PX + 1,
            minor: (y / MINOR_PX % 8) * 8 + x / MINOR_PX % 8 + 1,
        })
    }

    pub fn bounds(self, tile: Tile) -> Option<(Range<usize>, Range<usize>)> {
        let index = tile.major.checked_sub(1)?;
        let columns = self.width.div_ceil(MAJOR_PX);
        if columns == 0
            || !(1..=64).contains(&tile.minor)
            || index / columns >= self.height.div_ceil(MAJOR_PX)
        {
            return None;
        }
        let x = index % columns * MAJOR_PX + (tile.minor - 1) % 8 * MINOR_PX;
        let y = index / columns * MAJOR_PX + (tile.minor - 1) / 8 * MINOR_PX;
        (x < self.width && y < self.height).then(|| {
            (
                x..(x + MINOR_PX).min(self.width),
                y..(y + MINOR_PX).min(self.height),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_cells_keep_their_ids_and_cover_every_pixel_once() {
        for (width, height) in [(1, 1), (128, 128), (133, 130), (127, 129)] {
            let grid = Grid { width, height };
            let mut area = 0;
            for major in 1..=width.div_ceil(MAJOR_PX) * height.div_ceil(MAJOR_PX) {
                for minor in 1..=64 {
                    let tile = Tile { major, minor };
                    if let Some((xs, ys)) = grid.bounds(tile) {
                        area += xs.len() * ys.len();
                        for y in ys {
                            for x in xs.clone() {
                                assert_eq!(grid.at(x, y), Some(tile));
                            }
                        }
                    }
                }
            }
            assert_eq!(area, width * height);
            assert_eq!(grid.at(width, 0), None);
            assert_eq!(grid.at(0, height), None);
            assert!(grid
                .bounds(Tile {
                    major: usize::MAX,
                    minor: 64
                })
                .is_none());
        }
        let grid = Grid {
            width: 133,
            height: 130,
        };
        assert_eq!(
            grid.bounds(Tile { major: 4, minor: 1 }),
            Some((128..133, 128..130))
        );
        assert!(grid.bounds(Tile { major: 2, minor: 2 }).is_none());
        assert_eq!(grid.at(132, 16), Some(Tile { major: 2, minor: 9 }));
    }
}
