//! View helper: draws a node label with its namespace prefix dimmed.
//!
//! The prefix (`item:`, `app:`, `native:`) is what a locator has to write, but
//! the role is what the eye looks for, so the prefix is drawn in the weak text
//! colour. The label stays one text: egui names a `Label` by its galley's text,
//! so the accessible name and copied text keep the prefix.

use eframe::egui::text::LayoutJob;
use eframe::egui::{Align, Color32, FontSelection, Stroke, Style, TextFormat};

use crate::model::tree_data::NodeLabel;

/// How a node label is drawn at one place in the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelLook {
    /// The text colour of the surrounding widget: an unselected tree row.
    Plain,
    /// The strong text colour: the selected tree row, the attributes panel header.
    Strong,
    /// The hyperlink colour: a node result in the `XPath` result list.
    Link,
    /// A tree row whose node is gone: grey and struck through, prefix included.
    Invalid,
}

/// Colour of a tree row whose node is no longer valid.
pub const INVALID_LABEL_COLOR: Color32 = Color32::from_gray(150);

/// The text layout for `label` drawn with `look`: the namespace prefix in the
/// weak text colour (except for an invalid row, which is grey throughout), the
/// rest in the colour of the place. `Color32::PLACEHOLDER` lets the widget fill
/// in its own text colour, as an unstyled `RichText` does.
pub fn node_label_job(label: &NodeLabel, look: LabelLook, style: &Style, valign: Align) -> LayoutJob {
    let visuals = &style.visuals;
    let (color, strikethrough) = match look {
        LabelLook::Plain => (Color32::PLACEHOLDER, Stroke::NONE),
        LabelLook::Strong => (visuals.strong_text_color(), Stroke::NONE),
        LabelLook::Link => (visuals.hyperlink_color, Stroke::NONE),
        LabelLook::Invalid => (INVALID_LABEL_COLOR, Stroke::new(1.0, INVALID_LABEL_COLOR)),
    };
    let prefix_color = if look == LabelLook::Invalid { color } else { visuals.weak_text_color() };
    let format = TextFormat {
        font_id: FontSelection::Default.resolve(style),
        color,
        strikethrough,
        valign,
        ..Default::default()
    };

    let mut job = LayoutJob::default();
    if !label.prefix().is_empty() {
        job.append(label.prefix(), 0.0, TextFormat { color: prefix_color, ..format.clone() });
    }
    job.append(label.rest(), 0.0, format);
    job
}

#[cfg(test)]
mod tests {
    use super::{INVALID_LABEL_COLOR, LabelLook, node_label_job};
    use crate::model::tree_data::test_mock::MockNode;
    use crate::model::tree_data::{NodeLabel, format_node_label};
    use eframe::egui::{Align, Color32, Stroke, Style};
    use platynui_core::ui::Namespace;

    fn label(namespace: Namespace, role: &'static str, name: &str) -> NodeLabel {
        format_node_label(MockNode::with_role("node", namespace, role, name).as_ref())
    }

    fn colors(job: &eframe::egui::text::LayoutJob) -> Vec<Color32> {
        job.sections.iter().map(|section| section.format.color).collect()
    }

    fn section_text(job: &eframe::egui::text::LayoutJob, index: usize) -> &str {
        let range = &job.sections[index].byte_range;
        &job.text[range.start.0..range.end.0]
    }

    #[test]
    fn the_item_prefix_is_drawn_in_the_weak_text_colour() {
        let style = Style::default();
        let job =
            node_label_job(&label(Namespace::Item, "ListItem", "Item 1"), LabelLook::Plain, &style, Align::Center);

        assert_eq!(job.text, r#"item:ListItem "Item 1""#);
        assert_eq!(job.sections.len(), 2);
        assert_eq!(section_text(&job, 0), "item:");
        assert_eq!(section_text(&job, 1), r#"ListItem "Item 1""#);
        assert_eq!(colors(&job), vec![style.visuals.weak_text_color(), Color32::PLACEHOLDER]);
    }

    #[test]
    fn a_label_without_prefix_has_no_dimmed_part() {
        let style = Style::default();
        let job = node_label_job(&label(Namespace::Control, "Button", "OK"), LabelLook::Plain, &style, Align::Center);

        assert_eq!(job.text, r#"Button "OK""#);
        assert_eq!(colors(&job), vec![Color32::PLACEHOLDER]);
    }

    #[test]
    fn the_rest_takes_the_colour_of_the_place() {
        let style = Style::default();
        let item = label(Namespace::App, "Application", "MyApp");
        let weak = style.visuals.weak_text_color();

        let strong = node_label_job(&item, LabelLook::Strong, &style, Align::Center);
        let link = node_label_job(&item, LabelLook::Link, &style, Align::Center);

        assert_eq!(colors(&strong), vec![weak, style.visuals.strong_text_color()]);
        assert_eq!(colors(&link), vec![weak, style.visuals.hyperlink_color]);
    }

    #[test]
    fn an_invalid_row_is_grey_and_struck_through_including_its_prefix() {
        let style = Style::default();
        let job =
            node_label_job(&label(Namespace::Item, "ListItem", "Gone"), LabelLook::Invalid, &style, Align::Center);

        // Prefix and rest share one format here, so egui may merge them into
        // one section; what matters is that every section looks the same.
        assert_eq!(job.text, r#"item:ListItem "Gone""#);
        for section in &job.sections {
            assert_eq!(section.format.color, INVALID_LABEL_COLOR);
            assert_eq!(section.format.strikethrough, Stroke::new(1.0, INVALID_LABEL_COLOR));
        }
    }

    #[test]
    fn the_job_text_is_the_full_label() {
        let item = label(Namespace::Native, "Widget", "Line 1\nLine 2");
        let job = node_label_job(&item, LabelLook::Plain, &Style::default(), Align::Center);

        assert_eq!(job.text, item.text());
    }
}
