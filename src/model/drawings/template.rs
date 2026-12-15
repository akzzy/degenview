//! Reusable drawing styles. A template is a named copy of one drawing's [`DrawingStyle`] for one
//! tool (its colours, thickness, fill, text style and the like) plus an optional label for shapes
//! and lines that carry text (`Caps::TEXT`, excluding standalone note tools), never its coordinates
//! or visibility, so applying it restyles a drawing and moves nothing.
//!
//! These are not chart appearance templates ([`crate::model::chart::template`]) and share only their
//! naming rules. Pure: no egui types, no storage.

use super::Drawing;
use super::style::DrawingStyle;
use super::tool::{Caps, Tool, ToolGroup};
use crate::model::chart::template::{TemplateError, TemplateId, clean_name};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct DrawingTemplate {
    pub id: TemplateId,
    pub name: String,
    pub tool: Tool,
    pub style: DrawingStyle,
    /// Optional label saved with the style for tools that carry text on a shape or line. Absent
    /// when saved with no text or by an older build, so applying a style-only template leaves an
    /// existing drawing's text untouched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

impl DrawingTemplate {
    /// Applies this template's style and, when it saved a label for `self.tool`, its text.
    pub fn apply_to(&self, drawing: &mut Drawing) {
        drawing.set_style(self.style);
        if let Some(text) = self
            .text
            .as_deref()
            .and_then(|value| template_text(self.tool, value))
        {
            drawing.set_text(&text);
        }
    }
}

/// Whether `tool` carries optional label text in its templates (shapes, lines and arrows, never
/// standalone note tools whose text is the drawing itself).
pub fn carries_template_text(tool: Tool) -> bool {
    tool.caps().has(Caps::TEXT) && tool.spec().group != ToolGroup::TextNotes
}

/// Normalizes `text` for storage in a template of `tool`: `None` when the tool carries no template
/// text or `text` is blank, otherwise truncated to `tool.max_text()` characters.
pub fn template_text(tool: Tool, text: &str) -> Option<String> {
    if !carries_template_text(tool) || text.trim().is_empty() {
        return None;
    }
    Some(text.chars().take(tool.max_text()).collect())
}

/// The user's saved drawing templates, in the order they were made, and every rule about
/// changing them. Names are unique per tool, ignoring case.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TemplateBook {
    templates: Vec<DrawingTemplate>,
}

impl TemplateBook {
    pub fn new(templates: Vec<DrawingTemplate>) -> Self {
        Self { templates }
    }

    pub fn saved(&self) -> &[DrawingTemplate] {
        &self.templates
    }

    /// The templates of `tool`, in the order they were made.
    pub fn for_tool(&self, tool: Tool) -> Vec<&DrawingTemplate> {
        self.templates
            .iter()
            .filter(|template| template.tool == tool)
            .collect()
    }

    pub fn get(&self, id: TemplateId) -> Option<&DrawingTemplate> {
        self.templates.iter().find(|template| template.id == id)
    }

    fn name_taken(&self, tool: Tool, name: &str, except: Option<TemplateId>) -> bool {
        let lowered = name.to_lowercase();
        self.templates.iter().any(|template| {
            template.tool == tool
                && Some(template.id) != except
                && template.name.to_lowercase() == lowered
        })
    }

    /// Saves `style` (and optional `text` where `tool` carries it) as a template of `tool`.
    pub fn save(
        &mut self,
        id: TemplateId,
        name: &str,
        tool: Tool,
        style: DrawingStyle,
        text: Option<&str>,
        now: i64,
    ) -> Result<TemplateId, TemplateError> {
        let name = clean_name(name)?;
        if self.name_taken(tool, &name, None) || self.get(id).is_some() {
            return Err(TemplateError::DuplicateName);
        }
        self.templates.push(DrawingTemplate {
            id,
            name,
            tool,
            style: style.sanitized(),
            text: text.and_then(|value| template_text(tool, value)),
            created_at: now,
            updated_at: now,
        });
        Ok(id)
    }

    pub fn rename(&mut self, id: TemplateId, name: &str, now: i64) -> Result<(), TemplateError> {
        let name = clean_name(name)?;
        let tool = self.get(id).ok_or(TemplateError::Missing)?.tool;
        if self.name_taken(tool, &name, Some(id)) {
            return Err(TemplateError::DuplicateName);
        }
        let template = self
            .templates
            .iter_mut()
            .find(|template| template.id == id)
            .ok_or(TemplateError::Missing)?;
        template.name = name;
        template.updated_at = now;
        Ok(())
    }

    pub fn delete(&mut self, id: TemplateId) -> Result<(), TemplateError> {
        let before = self.templates.len();
        self.templates.retain(|template| template.id != id);
        if self.templates.len() == before {
            return Err(TemplateError::Missing);
        }
        Ok(())
    }

    /// `base`, or `base 2`, `base 3`… the first free name for `tool`.
    pub fn free_name(&self, tool: Tool, base: &str) -> String {
        let base = base.trim();
        if !self.name_taken(tool, base, None) {
            return base.to_owned();
        }
        (2..)
            .map(|number| format!("{base} {number}"))
            .find(|name| !self.name_taken(tool, name, None))
            .unwrap_or_else(|| base.to_owned())
    }
}

/// The style a new drawing of `tool` starts with: the user's default for it, else the built-in.
pub fn style_for(
    tool: Tool,
    defaults: &std::collections::HashMap<Tool, DrawingStyle>,
) -> DrawingStyle {
    defaults
        .get(&tool)
        .copied()
        .unwrap_or_else(|| tool.default_style())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::chart::template::{FIRST_USER_ID, MAX_NAME_CHARS};

    fn style(width: f32) -> DrawingStyle {
        let mut style = Tool::Rectangle.default_style();
        style.stroke.width = width;
        style
    }

    #[test]
    fn templates_are_named_per_tool_and_unique_ignoring_case() {
        let mut book = TemplateBook::default();
        let a = FIRST_USER_ID;
        book.save(a, "  Support zone ", Tool::Rectangle, style(2.0), None, 5)
            .unwrap();
        assert_eq!(book.get(a).unwrap().name, "Support zone");
        assert_eq!(
            book.save(a + 1, "support ZONE", Tool::Rectangle, style(3.0), None, 6),
            Err(TemplateError::DuplicateName)
        );
        // The same name on another tool is fine.
        book.save(a + 1, "Support zone", Tool::Ellipse, style(3.0), None, 6)
            .unwrap();
        assert_eq!(book.for_tool(Tool::Rectangle).len(), 1);
        assert_eq!(book.for_tool(Tool::Ellipse).len(), 1);
        assert!(book.for_tool(Tool::Arc).is_empty());
        // An id in use is not reused.
        assert_eq!(
            book.save(a, "Other", Tool::Rectangle, style(1.0), None, 7),
            Err(TemplateError::DuplicateName)
        );
    }

    #[test]
    fn bad_names_are_refused() {
        let mut book = TemplateBook::default();
        assert_eq!(
            book.save(1, "  ", Tool::Arc, style(1.0), None, 0),
            Err(TemplateError::EmptyName)
        );
        assert_eq!(
            book.save(1, "a\nb", Tool::Arc, style(1.0), None, 0),
            Err(TemplateError::ControlCharacters)
        );
        assert_eq!(
            book.save(
                1,
                &"x".repeat(MAX_NAME_CHARS + 1),
                Tool::Arc,
                style(1.0),
                None,
                0
            ),
            Err(TemplateError::NameTooLong)
        );
        assert!(book.saved().is_empty());
    }

    #[test]
    fn rename_and_delete_follow_the_same_rules() {
        let mut book = TemplateBook::default();
        book.save(1, "One", Tool::Triangle, style(1.0), None, 0)
            .unwrap();
        book.save(2, "Two", Tool::Triangle, style(2.0), None, 0)
            .unwrap();
        assert_eq!(book.rename(2, "one", 9), Err(TemplateError::DuplicateName));
        assert_eq!(
            book.rename(2, "Two", 9),
            Ok(()),
            "keeping its own name is no clash"
        );
        book.rename(2, "Three", 9).unwrap();
        assert_eq!(book.get(2).unwrap().name, "Three");
        assert_eq!(book.get(2).unwrap().updated_at, 9);
        assert_eq!(book.rename(99, "Nope", 9), Err(TemplateError::Missing));
        book.delete(1).unwrap();
        assert_eq!(book.delete(1), Err(TemplateError::Missing));
        assert_eq!(book.saved().len(), 1);
    }

    #[test]
    fn a_template_holds_a_sanitized_style_and_no_coordinates() {
        let mut book = TemplateBook::default();
        let mut wild = style(2.0);
        wild.stroke.width = f32::NAN;
        book.save(1, "Wild", Tool::Rectangle, wild, None, 0)
            .unwrap();
        assert_eq!(book.get(1).unwrap().style.stroke.width, 2.0);
        let json = serde_json::to_string(book.get(1).unwrap()).unwrap();
        assert!(
            !json.contains("time_ms") && !json.contains("\"price\""),
            "{json}"
        );
        assert!(!json.contains("\"text\":\""), "{json}");
    }

    #[test]
    fn free_names_count_up() {
        let mut book = TemplateBook::default();
        assert_eq!(book.free_name(Tool::Arc, "My arc"), "My arc");
        book.save(1, "My arc", Tool::Arc, style(1.0), None, 0)
            .unwrap();
        assert_eq!(book.free_name(Tool::Arc, "My arc"), "My arc 2");
        book.save(2, "My arc 2", Tool::Arc, style(1.0), None, 0)
            .unwrap();
        assert_eq!(book.free_name(Tool::Arc, "my ARC"), "my ARC 3");
        assert_eq!(book.free_name(Tool::Curve, "My arc"), "My arc");
    }

    #[test]
    fn templates_save_and_apply_optional_text_for_shapes_and_lines() {
        use crate::model::Anchor;
        let anchors = [
            Anchor {
                time_ms: 1_700_000_000_000,
                price: 100.0,
            },
            Anchor {
                time_ms: 1_700_003_600_000,
                price: 110.0,
            },
        ];
        let mut book = TemplateBook::default();
        book.save(
            1,
            "4H Bullish FVG",
            Tool::Rectangle,
            style(4.0),
            Some("4H Bullish FVG"),
            0,
        )
        .unwrap();
        book.save(2, "Blank", Tool::Rectangle, style(3.0), Some("   "), 0)
            .unwrap();
        book.save(
            3,
            "Note style",
            Tool::Note,
            Tool::Note.default_style(),
            Some("secret note"),
            0,
        )
        .unwrap();
        book.save(
            4,
            "Triangle",
            Tool::Triangle,
            Tool::Triangle.default_style(),
            Some("ignored"),
            0,
        )
        .unwrap();

        assert_eq!(book.get(1).unwrap().text.as_deref(), Some("4H Bullish FVG"));
        assert_eq!(book.get(2).unwrap().text, None);
        assert_eq!(book.get(3).unwrap().text, None);
        assert_eq!(book.get(4).unwrap().text, None);

        let mut target = Drawing::sample(Tool::Rectangle, 1, &anchors, style(1.0)).unwrap();
        book.get(1).unwrap().apply_to(&mut target);
        assert_eq!(target.style().unwrap().stroke.width, 4.0);
        assert_eq!(target.text(), "4H Bullish FVG");

        // A template saved without text keeps an existing drawing's label intact.
        book.get(2).unwrap().apply_to(&mut target);
        assert_eq!(target.style().unwrap().stroke.width, 3.0);
        assert_eq!(target.text(), "4H Bullish FVG");

        // Older stored templates without a `text` key decode cleanly.
        let legacy_json = serde_json::json!({
            "id": 9,
            "name": "Legacy",
            "tool": "Rectangle",
            "style": style(2.0),
        })
        .to_string();
        let legacy: DrawingTemplate = serde_json::from_str(&legacy_json).unwrap();
        assert_eq!(legacy.text, None);
    }

    #[test]
    fn a_tools_style_is_its_default_unless_the_user_chose_one() {
        let mut defaults = std::collections::HashMap::new();
        assert_eq!(
            style_for(Tool::Rectangle, &defaults),
            Tool::Rectangle.default_style()
        );
        defaults.insert(Tool::Rectangle, style(7.0));
        assert_eq!(style_for(Tool::Rectangle, &defaults).stroke.width, 7.0);
        assert_eq!(style_for(Tool::Arc, &defaults), Tool::Arc.default_style());
    }
}
