//! Where the tabs are and what they look like. The settings keep plain names, so a
//! name this version doesn't know falls back to the default instead of failing to load.
use super::Pal;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// Where the tabs are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// a row of their own above the toolbar
    Top,
    /// in the toolbar, which is then the only row
    Toolbar,
    /// a column on the left
    Side,
}

impl Place {
    pub fn named(name: &str) -> Self {
        match name {
            "toolbar" => Self::Toolbar,
            "side" => Self::Side,
            _ => Self::Top,
        }
    }
}

/// What the column of tabs becomes while it isn't used.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hide {
    Never,
    /// a strip of icons
    Icons,
    /// nothing at all
    Fully,
}

impl Hide {
    pub fn named(name: &str) -> Self {
        match name {
            "icons" => Self::Icons,
            "fully" => Self::Fully,
            _ => Self::Never,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    /// the open tab grows out of the toolbar, like Chrome's
    Chrome,
    /// loose rounded pills
    Pill,
    /// a line under the open tab
    Line,
    /// square tabs side by side, like a code editor's
    Block,
    /// tabs share the whole row, like Safari's
    Fill,
    /// only the open tab shows its name
    Icons,
}

/// Each style: its name in the settings file, and the one shown.
pub const STYLES: &[(&str, Style, &str)] = &[
    ("chrome", Style::Chrome, "Chrome"),
    ("pill", Style::Pill, "Pills"),
    ("line", Style::Line, "Underline"),
    ("block", Style::Block, "Blocks"),
    ("fill", Style::Fill, "Full width"),
    ("icons", Style::Icons, "Icons"),
];

/// What a pill leaves free of the tab row, in rem.
pub const PILL_GAP: f32 = 0.4375;
/// How much of its row stays free above the open tab in Chrome's style.
pub const CHROME_GAP: f32 = 0.14;

impl Style {
    pub fn named(name: &str) -> Self {
        STYLES.iter().find(|s| s.0 == name).map_or(Self::Chrome, |s| s.1)
    }

    /// What the tabs stand on. Chrome's need a shade that the open tab stands out from.
    pub fn strip(self, p: &Pal) -> Hsla {
        match self {
            Self::Chrome if p.dark => p.surface,
            Self::Chrome => rgb(0xe9e9e9).into(),
            _ => p.bg,
        }
    }

    /// The height of a tab in a row this high, in rem.
    pub fn height_in(self, row: f32) -> f32 {
        match self {
            Self::Chrome => row * (1. - CHROME_GAP),
            Self::Line | Self::Block => row,
            Self::Pill | Self::Fill | Self::Icons => row - PILL_GAP,
        }
    }

    /// Whether the tabs stand on the row's bottom.
    pub fn stands(self) -> bool {
        matches!(self, Self::Chrome | Self::Line | Self::Block)
    }
}

/// The open tab in Chrome's style: round above, and flowing out into the row below.
pub fn chrome_shape(colour: Hsla, radius: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let r = window.rem_size() * radius;
            let (l, t, rt, bt) = (b.left(), b.top(), b.right(), b.bottom());
            let mut path = PathBuilder::fill();
            path.move_to(point(l - r, bt));
            path.curve_to(point(l, bt - r), point(l, bt));
            path.line_to(point(l, t + r));
            path.curve_to(point(l + r, t), point(l, t));
            path.line_to(point(rt - r, t));
            path.curve_to(point(rt, t + r), point(rt, t));
            path.line_to(point(rt, bt - r));
            path.curve_to(point(rt + r, bt), point(rt, bt));
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, colour);
            }
        },
    )
    // from the tab's corner, not from inside its padding
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// A small drawing of three tabs over a toolbar, for the settings.
pub fn preview(style: Style, p: &Pal) -> Div {
    let p = *p;
    let tab = |i: usize| {
        let active = i == 1;
        let named = active || style != Style::Icons;
        let shape = active && style == Style::Chrome;
        div()
            .relative()
            .flex()
            .items_center()
            .gap_1()
            .px(px(6.))
            .h(rems(style.height_in(1.875) * 0.72))
            .when(style == Style::Fill, |d| d.flex_1())
            .when(style != Style::Fill, |d| d.w(px(if named { 44. } else { 20. })))
            .when(matches!(style, Style::Pill), |d| d.rounded_full())
            .when(matches!(style, Style::Fill | Style::Icons), |d| d.rounded(px(5.)))
            .when(style == Style::Fill, |d| d.bg(p.chip.opacity(0.6)))
            .when(active && !shape && style != Style::Line, |d| d.bg(p.hover))
            .when(style == Style::Block, |d| d.border_r_1().border_color(p.border))
            .when(shape, |d| d.child(chrome_shape(p.bg, 0.3)))
            .child(div().relative().flex_none().size(px(7.)).rounded_full().bg(if active { p.accent } else { p.text3 }))
            .when(named, |d| d.child(div().relative().h(px(4.)).flex_1().rounded_full().bg(if active { p.text } else { p.text3 }.opacity(0.7))))
            .when(active && style == Style::Line, |d| d.child(div().absolute().left_0().right_0().bottom_0().h(px(2.)).bg(p.accent)))
            .when(active && style == Style::Block, |d| d.child(div().absolute().left_0().right_0().top_0().h(px(2.)).bg(p.accent)))
    };
    div()
        .flex()
        .flex_col()
        .w_full()
        .h(px(50.))
        .rounded_md()
        .overflow_hidden()
        .border_1()
        .border_color(p.border)
        .bg(p.bg)
        .child(
            div()
                .flex()
                .h(px(26.))
                .px(px(6.))
                .when(style.stands(), |d| d.items_end())
                .when(!style.stands(), |d| d.items_center())
                .when(!matches!(style, Style::Block | Style::Chrome), |d| d.gap_1())
                .bg(style.strip(&p))
                .children((0..3).map(tab)),
        )
        .child(
            div()
                .flex()
                .flex_1()
                .items_center()
                .gap(px(5.))
                .px(px(8.))
                .children((0..2).map(|_| div().size(px(6.)).rounded_full().bg(p.text3)))
                .child(div().h(px(9.)).flex_1().rounded_full().bg(p.chip)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn unknown_names_give_the_defaults() {
        let s = crate::store::Settings::default();
        assert_eq!((Place::named(&s.tab_place), Style::named(&s.tab_style), Hide::named(&s.tab_hide)), (Place::Top, Style::Chrome, Hide::Never));
        assert_eq!((Place::named("?"), Style::named("?"), Hide::named("?")), (Place::Top, Style::Chrome, Hide::Never));
        for (name, style, _) in STYLES {
            assert_eq!(Style::named(name), *style);
        }
    }
}
