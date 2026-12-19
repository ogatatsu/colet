//! The folder under a search result's name, cut short where folders part: what does not fit gives way
//! from the folders nearest the drive, which an ellipsis stands for (`C:\…\WER\ReportArchive`), so the
//! drive and the nearest folders stay whole. A cut through a folder's name (`…ogramData\Microsoft`) would
//! leave neither the drive nor a name to read.
use std::ops::Range;

use gpui_kit::*;

use crate::view::with_marks;

/// What stands for the folders left out.
const ELLIPSIS: &str = "…";
const SEPARATOR: char = '\\';

/// The folder `path`, its search's `marks` in `mark`, cut short to the width it is laid out to; see the
/// module. Laid out a line high and as wide as its parent, drawn in the text style it inherits.
pub(crate) fn folder_line(path: &str, marks: &[Range<usize>], mark: Hsla) -> FolderLine {
    FolderLine { path: path.into(), marks: marks.to_vec(), mark }
}

pub(crate) struct FolderLine {
    path: SharedString,
    marks: Vec<Range<usize>>,
    mark: Hsla,
}

impl Element for FolderLine {
    type RequestLayoutState = ();
    type PrepaintState = Option<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.text_style().line_height_in_pixels(window.rem_size()).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let text_system = window.text_system().clone();
        let width = |text: &str| {
            let run = style.to_run(text.len());
            f32::from(text_system.shape_line(SharedString::from(text.to_owned()), font_size, &[run], None).width)
        };
        let (text, marks) = shortened(&self.path, &self.marks, f32::from(bounds.size.width), width);
        // Cut short at its start past that, as when even its own folder is wider than the room.
        let mut line = div()
            .size_full()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis_start()
            .child(with_marks(&text, &marks, self.mark))
            .into_any_element();
        line.prepaint_as_root(bounds.origin, bounds.size.map(AvailableSpace::Definite), window, cx);
        Some(line)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        line: &mut Option<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(line) = line {
            line.paint(window, cx);
        }
    }
}

/// `path` as it fits in `room`, `width` telling how wide a text is drawn, and its `marks` where they fall
/// in it: whole if it fits; else its root (`C:\`, `\\server\share\`) and an ellipsis for the folders
/// nearest it, with as many of the rest as fit, the last at least; else the ellipsis and the last alone.
/// A mark in the folders left out is left out with them; one partly in them keeps what is shown.
pub(crate) fn shortened(path: &str, marks: &[Range<usize>], room: f32, width: impl Fn(&str) -> f32) -> (String, Vec<Range<usize>>) {
    if width(path) <= room {
        return (path.to_owned(), marks.to_vec());
    }
    let root = root_len(path);
    // Where each folder after the root starts, the first that may give way first.
    let starts: Vec<usize> = std::iter::once(root)
        .chain(path[root..].match_indices(SEPARATOR).map(|(at, _)| root + at + 1))
        .filter(|&at| at < path.len())
        .collect();
    // The root alone has nothing to leave out, nor a lone folder with no root before it.
    let Some(&last) = starts.last().filter(|_| root > 0 || starts.len() > 1) else { return (path.to_owned(), marks.to_vec()) };
    let joined = |head: &str, tail: usize| format!("{head}{ELLIPSIS}{SEPARATOR}{}", &path[tail..]);
    // The root kept, the ellipsis standing for at least the folder after it.
    let kept = starts[1..].iter().map(|&tail| (&path[..root], tail)).find(|&(head, tail)| width(&joined(head, tail)) <= room);
    let (head, tail) = kept.unwrap_or(("", last));
    let shown = joined(head, tail);
    let shift = |at: usize| at + shown.len() - path.len();
    let marks = marks
        .iter()
        .flat_map(|m| {
            let in_head = (m.start < head.len()).then(|| m.start..m.end.min(head.len()));
            let in_tail = (m.end > tail).then(|| shift(m.start.max(tail))..shift(m.end));
            in_head.into_iter().chain(in_tail)
        })
        .filter(|m| !m.is_empty())
        .collect();
    (shown, marks)
}

/// How long `path`'s root is, its separator after it included: `C:\`, or `\\server\share\` for a share;
/// none for a path with neither.
fn root_len(path: &str) -> usize {
    if let Some(share) = path.strip_prefix(r"\\") {
        // The server, then the share.
        let mut parts = share.match_indices(SEPARATOR).map(|(at, _)| 2 + at + 1);
        return parts.nth(1).unwrap_or(path.len());
    }
    match path.as_bytes() {
        [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic() => 3,
        _ => 0,
    }
}

#[cfg(test)]
// A mark is a list of ranges, most often holding only one.
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::shortened;

    /// Every character a unit wide.
    fn chars(text: &str) -> f32 {
        text.chars().count() as f32
    }

    const PATH: &str = r"C:\ProgramData\Microsoft\Windows\WER\ReportArchive";

    #[test]
    fn keeps_a_folder_that_fits_whole() {
        assert_eq!(shortened(PATH, &[0..2], chars(PATH), chars), (PATH.to_owned(), vec![0..2]));
    }

    #[test]
    fn leaves_out_the_folders_nearest_the_drive_first() {
        let shown = |room: &str| shortened(PATH, &[], chars(room), chars).0;
        assert_eq!(shown(r"C:\…\Microsoft\Windows\WER\ReportArchive"), r"C:\…\Microsoft\Windows\WER\ReportArchive");
        assert_eq!(shown(r"C:\…\Windows\WER\ReportArchive"), r"C:\…\Windows\WER\ReportArchive");
        // A room between two keeps the shorter.
        assert_eq!(shown(r"C:\…\Windows\WER\ReportArchiv"), r"C:\…\WER\ReportArchive");
        assert_eq!(shown(r"C:\…\ReportArchive"), r"C:\…\ReportArchive");
        // Past that, the drive gives way too, and the folder itself is cut short as it is drawn.
        assert_eq!(shown(r"…\ReportArchive"), r"…\ReportArchive");
        assert_eq!(shown("Report"), r"…\ReportArchive");
    }

    #[test]
    fn keeps_a_share_s_server_and_share_together() {
        let path = r"\\nas\media\photos\2026\summer";
        assert_eq!(shortened(path, &[], chars(r"\\nas\media\…\summer"), chars).0, r"\\nas\media\…\summer");
        // A share alone has no folder to leave out.
        assert_eq!(shortened(r"\\nas\media", &[], 3., chars).0, r"\\nas\media");
    }

    #[test]
    fn has_nothing_to_leave_out_of_a_drive_alone() {
        assert_eq!(shortened(r"C:\", &[], 1., chars).0, r"C:\");
        // One folder: the ellipsis stands for the drive alone.
        assert_eq!(shortened(r"C:\Windows", &[], 4., chars).0, r"…\Windows");
    }

    #[test]
    fn keeps_the_marks_that_are_shown_where_they_are_shown() {
        // "C" in the drive; "Program" in a folder left out; "\Win", reaching over the separator before a
        // folder kept; "Report".
        let marks = [0..1, 3..10, 24..28, 37..43];
        let (shown, kept) = shortened(PATH, &marks, chars(r"C:\…\Windows\WER\ReportArchive"), chars);
        assert_eq!(shown, r"C:\…\Windows\WER\ReportArchive");
        let marked: Vec<&str> = kept.iter().map(|m| &shown[m.clone()]).collect();
        assert_eq!(marked, ["C", "Win", "Report"]);
    }
}
