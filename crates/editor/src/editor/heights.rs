//! The height of each line, to scroll without jumps a text of different heights.
//!
//! The idea: the running sum of the heights. Finding the line at a height is a binary
//! search; changing a height redoes only the sum from there on, once for each frame. A
//! line not measured yet counts as one. In: measured heights. Out: the position of each
//! line.

/// The lines of the code hidden behind the drawing that is in their place.
pub struct CoveredLines {
    pub start: usize,
    pub end: usize,
    pub width: f32,
    pub height: f32,
}

// The positions have one more, for the bottom edge of the last line. The measures are
// gathered before redoing what comes after, once for each window.
#[derive(Default)]
pub struct HeightMap {
    line_heights: Vec<f32>,
    y_offsets: Vec<f32>,
    base: f32,
    dirty: usize,
}
impl HeightMap {
    pub fn new(lines: usize, base: f32) -> Self {
        Self {
            line_heights: vec![base; lines],
            y_offsets: (0..=lines).map(|i| i as f32 * base).collect(),
            base,
            dirty: lines,
        }
    }
    pub fn top(&self, line: usize) -> f32 {
        self.y_offsets.get(line).copied().unwrap_or_default()
    }
    pub fn at(&self, y: f32) -> usize {
        self.y_offsets
            .partition_point(|v| *v <= y)
            .saturating_sub(1)
            .min(self.line_heights.len().saturating_sub(1))
    }
    pub fn set(&mut self, line: usize, height: f32) {
        if self.line_heights[line] != height {
            self.line_heights[line] = height;
            self.dirty = self.dirty.min(line);
        }
    }
    pub fn replace_rows(&mut self, at: usize, removed: usize, inserted: usize) {
        self.line_heights
            .splice(at..at + removed, std::iter::repeat_n(self.base, inserted));
        self.y_offsets.resize(self.line_heights.len() + 1, 0.);
        self.dirty = self.dirty.min(at);
        self.commit();
    }
    /// An edit that changes the structure may also change the projection of the lines
    /// after it.
    pub fn invalidate_from(&mut self, first: usize, lines: usize) {
        let at = first.min(self.line_heights.len()).min(lines);
        self.replace_rows(at, self.line_heights.len() - at, lines - at);
    }
    /// The height of a line of a drawn block. In the editor each line keeps its own and
    /// the last takes what is left, so that the text does not move when the block opens;
    /// on the page (`is_tight`) they only share what the drawing takes.
    pub fn block_line(
        &self,
        line: usize,
        start: usize,
        end: usize,
        height: f32,
        is_tight: bool,
    ) -> f32 {
        debug_assert!(start <= end, "inverted preview row span {start}..={end}");
        if is_tight {
            height / (end + 1 - start) as f32
        } else if line == end {
            self.base.max(height - (end - start) as f32 * self.base)
        } else {
            self.base
        }
    }
    pub fn commit(&mut self) {
        let mut sum = self.y_offsets[self.dirty] as f64;
        for i in self.dirty..self.line_heights.len() {
            sum += self.line_heights[i] as f64;
            self.y_offsets[i + 1] = sum as f32;
        }
        self.dirty = self.line_heights.len();
    }
}

#[test]
fn last_line_absorbs_only_the_excess_height() {
    let mut map = HeightMap::new(12, 16.);
    for (start, end, height) in [(0, 0, 16.), (2, 2, 34.), (4, 6, 40.), (7, 10, 240.)] {
        for line in start..=end {
            map.set(line, map.block_line(line, start, end, height, false));
        }
    }
    map.commit();
    assert_eq!(
        map.line_heights,
        [16., 16., 34., 16., 16., 16., 16., 16., 16., 16., 192., 16.]
    );
    assert_eq!(map.top(7) - map.top(4), 48.);
    assert_eq!(map.top(11) - map.top(7), 240.);
    for (i, edges) in map.y_offsets.windows(2).enumerate() {
        assert!(edges[0] < edges[1]);
        assert_eq!(map.at(edges[0]), i);
        assert_eq!(map.at(edges[1] - 0.1), i);
    }
    assert_eq!(map.block_line(7, 7, 10, 48., true), 12.);
    map.set(2, 16.);
    map.commit();
    assert_eq!(map.top(7), 112.);
}
