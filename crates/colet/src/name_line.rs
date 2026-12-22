//! A row's name, cut short inside when it does not fit: its start, an ellipsis, then its last letters with
//! a file's extension whole (`coletfx とて…案.txt`). Names of a kind often tell apart only by their ends, a
//! number or a date, and a cut at the end would hide that and what the file is.
use std::ops::Range;

use gpui_kit::*;
use unicode_segmentation::UnicodeSegmentation;

use crate::view::with_marks;

/// What stands for the letters left out.
const ELLIPSIS: &str = "…";
/// The longest an extension is taken to be: past it, what follows the last dot is part of the name.
const EXTENSION_MAX: usize = 8;

/// The name `name`, a file's if `file`, its search's `marks` in `mark`, cut short to the room it is laid
/// out in; see the module. As wide as the name where there is room, drawn in the text style it inherits.
pub(crate) fn name_line(name: &str, file: bool, marks: &[Range<usize>], mark: Hsla) -> NameLine {
    // One line, whatever a name kept in the settings holds; each stands for one byte, so the marks hold.
    NameLine { name: name.replace(['\n', '\r'], " ").into(), file, marks: marks.to_vec(), mark }
}

pub(crate) struct NameLine {
    name: SharedString,
    file: bool,
    marks: Vec<Range<usize>>,
    mark: Hsla,
}

/// How wide `text` is drawn in `style`.
fn drawn_width(text: &str, style: &TextStyle, window: &Window) -> Pixels {
    let size = style.font_size.to_pixels(window.rem_size());
    window.text_system().shape_line(text.to_owned().into(), size, &[style.to_run(text.len())], None).width
}

impl Element for NameLine {
    type RequestLayoutState = ();
    type PrepaintState = AnyElement;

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
        _: &mut App,
    ) -> (LayoutId, ()) {
        let style = window.text_style();
        let name = self.name.clone();
        let layout = window.request_measured_layout(Style::default(), move |known, available, window, _| {
            let whole = drawn_width(&name, &style, window).ceil();
            let width = known.width.unwrap_or(match available.width {
                AvailableSpace::Definite(room) => whole.min(room),
                _ => whole,
            });
            size(width, known.height.unwrap_or_else(|| style.line_height_in_pixels(window.rem_size())))
        });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let style = window.text_style();
        // Rounded to whole pixels as it is laid out: half a one over still fits, as `Fit` takes it.
        let room = f32::from(bounds.size.width) + 0.5;
        let (text, marks) = shortened(&self.name, self.file, &self.marks, room, |text| drawn_width(text, &style, window).into());
        let mut line =
            div().size_full().overflow_hidden().whitespace_nowrap().child(with_marks(&text, &marks, self.mark)).into_any_element();
        line.prepaint_as_root(bounds.origin, bounds.size.map(AvailableSpace::Definite), window, cx);
        line
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        line: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        line.paint(window, cx);
    }
}

/// `name` as it fits in `room`, `width` telling how wide a text is drawn, and its `marks` where they fall
/// in it: whole if it fits; else as many letters as fit round an ellipsis, a file's extension first, then
/// of the rest two at the start for each one at the end. A mark on letters left out is left out with them.
fn shortened(name: &str, file: bool, marks: &[Range<usize>], room: f32, width: impl Fn(&str) -> f32) -> (String, Vec<Range<usize>>) {
    if width(name) <= room {
        return (name.to_owned(), marks.to_vec());
    }
    // Where each letter starts, as it is read: an accent or a voicing mark stays with its letter.
    let starts: Vec<usize> = name.grapheme_indices(true).map(|(at, _)| at).collect();
    let extension = if file { extension_letters(name) } else { 0 };
    // The parts shown with `kept` letters in all: each only grows with it, so the most that fit is halved in on.
    let parts = |kept: usize| {
        let back = kept.min(extension) + kept.saturating_sub(extension) / 3;
        let head = starts.get(kept - back).copied().unwrap_or(name.len());
        let tail = starts.get(starts.len() - back).copied().unwrap_or(name.len());
        (head, tail)
    };
    let joined = |(head, tail): (usize, usize)| format!("{}{ELLIPSIS}{}", &name[..head], &name[tail..]);
    // At least one is left out; that none but the ellipsis fits is let be.
    let (mut fits, mut over) = (0, starts.len());
    while over - fits > 1 {
        let kept = fits + (over - fits) / 2;
        if width(&joined(parts(kept))) <= room { fits = kept } else { over = kept }
    }
    let (head, tail) = parts(fits);
    let shown = joined((head, tail));
    let shift = |at: usize| at + shown.len() - name.len();
    let marks = marks
        .iter()
        .flat_map(|m| {
            let in_head = (m.start < head).then(|| m.start..m.end.min(head));
            let in_tail = (m.end > tail).then(|| shift(m.start.max(tail))..shift(m.end));
            in_head.into_iter().chain(in_tail)
        })
        .collect();
    (shown, marks)
}

/// How many letters the extension of the file `name` has, its dot included; none for a name without one, or
/// with nothing before it, as `.gitignore`.
fn extension_letters(name: &str) -> usize {
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() && !extension.is_empty() && !extension.contains(char::is_whitespace) => {
            let letters = extension.graphemes(true).count();
            if letters <= EXTENSION_MAX { letters + 1 } else { 0 }
        }
        _ => 0,
    }
}

#[cfg(test)]
// A mark is a list of ranges, most often holding only one.
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::{extension_letters, shortened};
    use unicode_segmentation::UnicodeSegmentation;

    /// Every letter a unit wide.
    fn letters(text: &str) -> f32 {
        text.graphemes(true).count() as f32
    }

    fn file(name: &str, room: f32) -> String {
        shortened(name, true, &[], room, letters).0
    }

    #[test]
    fn keeps_a_name_that_fits_whole() {
        assert_eq!(shortened("a.txt", true, &[0..1], 5., letters), ("a.txt".to_owned(), vec![0..1]));
    }

    #[test]
    fn cuts_a_name_inside_keeping_its_end_and_extension() {
        assert_eq!(file("quarterly report 2026-12.xlsx", 15.), "quarte…-12.xlsx");
        // In a room too short for a third of it to hold the extension, that is whole still.
        assert_eq!(file("営業部の四半期報告書の最終版.xlsx", 8.), "営業….xlsx");
        // A folder has no extension.
        assert_eq!(shortened("project release v2.final", false, &[], 10., letters).0, "projec…nal");
    }

    #[test]
    fn takes_only_a_short_last_part_as_an_extension() {
        assert_eq!(extension_letters("a.tar.gz"), 3);
        for name in ["README", ".gitignore", "a.", "1. first of all", "v1.averylongtail"] {
            assert_eq!(extension_letters(name), 0, "{name}");
        }
    }

    #[test]
    fn fills_the_room_and_never_runs_past_it() {
        for name in ["営業部の四半期報告書の最終版.xlsx", "a name without one, long enough", "x.averylon"] {
            for room in 1..letters(name) as usize {
                assert_eq!(letters(&file(name, room as f32)), room as f32, "{name} in {room}");
            }
        }
        // No room at all: the ellipsis alone.
        assert_eq!(file("a.txt", 0.), "…");
    }

    #[test]
    fn cuts_no_letter_apart() {
        // か and a voicing mark of its own, as macOS writes が.
        let name = "か\u{3099}か\u{3099}か\u{3099}か\u{3099}か\u{3099}か\u{3099}";
        assert_eq!(shortened(name, true, &[], 4., letters).0, "か\u{3099}か\u{3099}…か\u{3099}");
    }

    #[test]
    fn keeps_the_marks_that_are_shown_where_they_are_shown() {
        // "quarterly", cut partly; "report", left out; "12.x", in the end.
        let name = "quarterly report 2026-12.xlsx";
        let (shown, marks) = shortened(name, true, &[0..9, 10..16, 22..26], 15., letters);
        assert_eq!(marks.iter().map(|m| &shown[m.clone()]).collect::<Vec<_>>(), ["quarte", "12.x"]);
    }
}
